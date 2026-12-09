//! Accès au CLI Tailscale local.
//!
//! L'application ne dialogue pas avec l'API réseau de Tailscale : elle délègue
//! au binaire du système, comme `hermes::system_ping` délègue au `ping` de
//! l'OS. `status --json` donne l'état de connexion (`BackendState`), `up`
//! connecte la machine et `down` la déconnecte.
//!
//! Le CLI n'est pas toujours dans le `PATH` d'une application graphique : les
//! emplacements d'installation connus sont essayés d'abord, le `PATH` en
//! dernier recours. Sur macOS, le binaire du bundle applicatif exige
//! `TAILSCALE_BE_CLI=1` pour se comporter comme un CLI.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::timeout;

use super::types::{coded, codes, TailscaleStatus};

/// Sonde d'état : le CLI répond en quelques dizaines de millisecondes.
const STATUS_TIMEOUT: Duration = Duration::from_secs(5);
/// `tailscale up` négocie avec le démon : marge plus large.
const UP_TIMEOUT: Duration = Duration::from_secs(30);
/// `tailscale down` déconnecte le nœud.
const DOWN_TIMEOUT: Duration = Duration::from_secs(15);
/// `tailscale cert` négocie avec l'ACME : marge large.
const CERT_TIMEOUT: Duration = Duration::from_secs(60);

#[cfg(target_os = "macos")]
const CANDIDATES: &[&str] = &[
    "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
    "/usr/local/bin/tailscale",
    "/opt/homebrew/bin/tailscale",
];
#[cfg(target_os = "macos")]
const PATH_FALLBACK: &str = "tailscale";

#[cfg(target_os = "windows")]
const CANDIDATES: &[&str] = &[
    r"C:\Program Files\Tailscale\tailscale.exe",
    r"C:\Program Files (x86)\Tailscale\tailscale.exe",
];
#[cfg(target_os = "windows")]
const PATH_FALLBACK: &str = "tailscale.exe";

#[cfg(all(unix, not(target_os = "macos")))]
const CANDIDATES: &[&str] = &["/usr/bin/tailscale", "/usr/local/bin/tailscale"];
#[cfg(all(unix, not(target_os = "macos")))]
const PATH_FALLBACK: &str = "tailscale";

/// Erreur d'exécution d'une commande du CLI.
enum RunError {
    /// Le binaire n'a pas pu être lancé.
    Spawn(String),
    /// Le binaire n'a pas rendu la main dans le délai imparti.
    Timeout,
}

/// Résultat d'une sonde : l'état lu et le binaire qui a répondu.
pub(crate) struct Probe {
    pub(crate) status: TailscaleStatus,
    pub(crate) binary: Option<PathBuf>,
}

/// Construit la liste ordonnée des binaires à essayer : emplacements connus
/// existants, puis repli `PATH`. Pure, testable avec une existence simulée.
pub(crate) fn resolve_candidates(
    candidates: &[&str],
    fallback: &str,
    exists: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut resolved: Vec<String> = candidates
        .iter()
        .filter(|candidate| exists(candidate))
        .map(|candidate| (*candidate).to_string())
        .collect();
    resolved.push(fallback.to_string());
    resolved
}

fn candidate_paths() -> Vec<PathBuf> {
    resolve_candidates(CANDIDATES, PATH_FALLBACK, |candidate| {
        Path::new(candidate).exists()
    })
    .into_iter()
    .map(PathBuf::from)
    .collect()
}

fn build_command(binary: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(binary);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(target_os = "macos")]
    if is_bundle_cli(binary) {
        command.env("TAILSCALE_BE_CLI", "1");
    }
    // L'exe release est en sous-système `windows`, sans console parente :
    // sans `CREATE_NO_WINDOW`, chaque `tailscale.exe` ouvre une console
    // éphémère. Les sorties sont déjà redirigées vers des pipes.
    #[cfg(target_os = "windows")]
    command.creation_flags(0x0800_0000);
    command
}

#[cfg(target_os = "macos")]
fn is_bundle_cli(binary: &Path) -> bool {
    binary
        .to_string_lossy()
        .contains("Tailscale.app/Contents/MacOS")
}

async fn run(
    binary: &Path,
    args: &[&str],
    budget: Duration,
) -> Result<std::process::Output, RunError> {
    let mut command = build_command(binary, args);
    match timeout(budget, command.output()).await {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(error)) => Err(RunError::Spawn(error.to_string())),
        Err(_) => Err(RunError::Timeout),
    }
}

/// Sonde le CLI : essaie les binaires candidats jusqu'au premier qui répond.
///
/// Ne panique jamais et ne rend pas d'erreur : un CLI introuvable donne un
/// état `installed = false`, que le frontend traduit en simple avertissement.
pub(crate) async fn probe() -> Probe {
    for binary in candidate_paths() {
        if let Some((backend_state, version)) = read_status(&binary).await {
            return Probe {
                status: TailscaleStatus::from_backend(true, backend_state, version),
                binary: Some(binary),
            };
        }
    }
    Probe {
        status: TailscaleStatus::not_installed(),
        binary: None,
    }
}

async fn read_status(binary: &Path) -> Option<(String, Option<String>)> {
    let output = run(binary, &["status", "--json"], STATUS_TIMEOUT).await.ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if let Some(parsed) = parse_status_json(&stdout) {
        return Some(parsed);
    }
    // Le binaire existe (il a été exécuté) mais n'a pas rendu de JSON
    // exploitable : le démon est probablement arrêté.
    Some(("NoState".to_string(), None))
}

/// Lit la sortie brute de `status --json` (premier binaire qui rend un JSON).
///
/// Sert au module « Télécommande » pour découvrir l'IP du poste et les pairs
/// du tailnet sans dupliquer la résolution du binaire.
pub(crate) async fn read_status_json() -> Option<String> {
    for binary in candidate_paths() {
        let Ok(output) = run(&binary, &["status", "--json"], STATUS_TIMEOUT).await else {
            continue;
        };
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        if serde_json::from_str::<serde_json::Value>(stdout.trim()).is_ok() {
            return Some(stdout);
        }
    }
    None
}

/// Émet (ou renouvelle) un certificat TLS pour `domain` via `tailscale cert`.
///
/// Le CLI du bundle macOS est sandboxé et ne peut pas écrire hors de son
/// conteneur : on lui demande donc le certificat et la clé sur **stdout**
/// (`--cert-file - --key-file -`) puis on écrit les fichiers nous-mêmes.
/// La sortie contient la chaîne de certificats puis la clé privée.
pub(crate) async fn issue_certificate(
    domain: &str,
    cert_path: &Path,
    key_path: &Path,
) -> Result<(), String> {
    let probe = probe().await;
    let Some(binary) = probe.binary else {
        return Err(coded(
            codes::NOT_INSTALLED,
            "Le CLI Tailscale est introuvable : impossible d'émettre le certificat.",
        ));
    };
    let args = ["cert", "--cert-file", "-", "--key-file", "-", domain];
    let output = match run(&binary, &args, CERT_TIMEOUT).await {
        Ok(output) => output,
        Err(RunError::Timeout) => {
            return Err(coded(
                codes::TIMEOUT,
                "L'émission du certificat n'a pas abouti dans le délai imparti.",
            ));
        }
        Err(RunError::Spawn(error)) => {
            return Err(coded(
                codes::FAILED,
                format!("Émission du certificat impossible : {error}"),
            ));
        }
    };
    if !output.status.success() {
        return Err(action_failure(
            "émettre un certificat",
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        ));
    }

    let pem = String::from_utf8_lossy(&output.stdout);
    let (cert_pem, key_pem) = split_certificate_pem(&pem).ok_or_else(|| {
        coded(
            codes::FAILED,
            "Réponse du CLI Tailscale incomplète (certificat ou clé privée absente).",
        )
    })?;
    if let Some(parent) = cert_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            coded(
                codes::FAILED,
                format!("Dossier du certificat inaccessible : {error}"),
            )
        })?;
    }
    std::fs::write(cert_path, cert_pem.as_bytes()).map_err(|error| {
        coded(
            codes::FAILED,
            format!("Écriture du certificat impossible : {error}"),
        )
    })?;
    std::fs::write(key_path, key_pem.as_bytes()).map_err(|error| {
        coded(
            codes::FAILED,
            format!("Écriture de la clé privée impossible : {error}"),
        )
    })?;
    Ok(())
}

/// Sépare la sortie de `tailscale cert` : chaîne de certificats puis clé.
pub(crate) fn split_certificate_pem(pem: &str) -> Option<(String, String)> {
    let key_start = pem
        .find("-----BEGIN EC PRIVATE KEY-----")
        .or_else(|| pem.find("-----BEGIN PRIVATE KEY-----"))
        .or_else(|| pem.find("-----BEGIN RSA PRIVATE KEY-----"))?;
    let (cert, key) = pem.split_at(key_start);
    if !cert.contains("-----BEGIN CERTIFICATE-----") {
        return None;
    }
    let cert = cert.trim_start().to_string();
    let key = key.trim_start().to_string();
    if cert.is_empty() || key.is_empty() {
        return None;
    }
    Some((cert, key))
}

/// Lit `BackendState` et `Version` dans la sortie de `status --json`.
pub(crate) fn parse_status_json(stdout: &str) -> Option<(String, Option<String>)> {    let value: serde_json::Value = serde_json::from_str(stdout).ok()?;
    let backend_state = value.get("BackendState")?.as_str()?.trim().to_string();
    if backend_state.is_empty() {
        return None;
    }
    let version = value
        .get("Version")
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    Some((backend_state, version))
}

/// Formate l'échec d'une action à partir de ses sorties standard et d'erreur.
pub(crate) fn action_failure(action: &str, stdout: &str, stderr: &str) -> String {
    let stderr = stderr.trim();
    let detail = if stderr.is_empty() {
        stdout.trim()
    } else {
        stderr
    };
    let haystack = detail.to_lowercase();
    let needs_login = [
        "needslogin",
        "needs login",
        "not logged in",
        "authenticate",
        "login required",
        "log in",
    ]
    .iter()
    .any(|needle| haystack.contains(needle));
    if needs_login {
        return coded(
            codes::LOGIN_REQUIRED,
            "Tailscale demande une authentification : ouvrez l'application Tailscale et connectez-vous.",
        );
    }

    let mut message = detail
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if message.is_empty() {
        message = format!("Impossible de {action} Tailscale.");
    } else {
        message = format!("Impossible de {action} Tailscale : {message}");
    }
    if haystack.contains("permission denied") || haystack.contains("access is denied") {
        message.push_str(" Droits insuffisants : lancez Tailscale une première fois manuellement.");
    }
    coded(codes::FAILED, message)
}

/// État courant du client.
pub(crate) async fn status() -> TailscaleStatus {
    probe().await.status
}

/// Connecte Tailscale si nécessaire (`tailscale up`).
pub(crate) async fn start() -> Result<TailscaleStatus, String> {
    let initial = probe().await;
    if !initial.status.installed {
        return Err(coded(
            codes::NOT_INSTALLED,
            "Le CLI Tailscale est introuvable sur ce poste.",
        ));
    }
    if initial.status.running {
        return Ok(initial.status);
    }
    if initial.status.backend_state == "NeedsLogin" {
        return Err(coded(
            codes::LOGIN_REQUIRED,
            "Tailscale demande une authentification : ouvrez l'application Tailscale et connectez-vous.",
        ));
    }
    let Some(binary) = initial.binary.as_deref() else {
        return Err(coded(
            codes::NOT_INSTALLED,
            "Le CLI Tailscale est introuvable sur ce poste.",
        ));
    };

    match run(binary, &["up"], UP_TIMEOUT).await {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            return Err(action_failure(
                "démarrer",
                &String::from_utf8_lossy(&output.stdout),
                &String::from_utf8_lossy(&output.stderr),
            ));
        }
        Err(RunError::Timeout) => {
            return Err(coded(
                codes::TIMEOUT,
                "Le démarrage de Tailscale n'a pas abouti dans le délai imparti.",
            ));
        }
        Err(RunError::Spawn(error)) => {
            return Err(coded(
                codes::FAILED,
                format!("Démarrage de Tailscale impossible : {error}"),
            ));
        }
    }

    // `up` rend la main avant que le démon n'ait publié `Running`.
    for _ in 0..3 {
        let after = probe().await;
        if after.status.running {
            return Ok(after.status);
        }
        if after.status.backend_state == "NeedsLogin" {
            return Err(coded(
                codes::LOGIN_REQUIRED,
                "Tailscale demande une authentification : ouvrez l'application Tailscale et connectez-vous.",
            ));
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    let after = probe().await;
    if after.status.running {
        Ok(after.status)
    } else {
        Err(coded(
            codes::FAILED,
            format!(
                "Tailscale n'est pas connecté après le démarrage (état « {} »).",
                after.status.backend_state
            ),
        ))
    }
}

/// Déconnecte Tailscale (`tailscale down`).
pub(crate) async fn stop() -> Result<TailscaleStatus, String> {
    let initial = probe().await;
    if !initial.status.installed {
        return Err(coded(
            codes::NOT_INSTALLED,
            "Le CLI Tailscale est introuvable sur ce poste.",
        ));
    }
    if !initial.status.running {
        return Ok(initial.status);
    }
    let Some(binary) = initial.binary.as_deref() else {
        return Err(coded(
            codes::NOT_INSTALLED,
            "Le CLI Tailscale est introuvable sur ce poste.",
        ));
    };

    match run(binary, &["down"], DOWN_TIMEOUT).await {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            return Err(action_failure(
                "arrêter",
                &String::from_utf8_lossy(&output.stdout),
                &String::from_utf8_lossy(&output.stderr),
            ));
        }
        Err(RunError::Timeout) => {
            return Err(coded(
                codes::TIMEOUT,
                "L'arrêt de Tailscale n'a pas abouti dans le délai imparti.",
            ));
        }
        Err(RunError::Spawn(error)) => {
            return Err(coded(
                codes::FAILED,
                format!("Arrêt de Tailscale impossible : {error}"),
            ));
        }
    }

    let after = probe().await;
    if after.status.running {
        Err(coded(
            codes::FAILED,
            "Tailscale est resté connecté après l'arrêt.",
        ))
    } else {
        Ok(after.status)
    }
}
