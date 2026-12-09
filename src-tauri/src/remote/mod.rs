//! Module « Télécommande » : serveur HTTP, QR d'appairage et liste blanche.
//!
//! Le serveur est démarré au lancement (sauf `auto_start = false`) et sert une
//! page device statique ainsi qu'un flux SSE. Les commandes Tauri exposées au
//! frontend sont définies dans `commands.rs`.

mod commands;
mod config;
mod qr;
mod server;
#[cfg(test)]
mod tests;
mod tls;
mod types;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use serde_json::Value;
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

use crate::remote::server::{ServerHandle, ServerShared, TlsFiles};
use crate::remote::tls::CertInfo;
use crate::remote::types::{
    MAX_AUTHORIZED_IPS, QrPayload, RemoteConfig, RemoteStatus, coded, codes, validate_port,
};

pub use commands::*;

/// Runtime courant de la télécommande.
pub struct RemoteRuntime {
    pub config: RemoteConfig,
    pub handle: Option<ServerHandle>,
    pub shared: Option<Arc<ServerShared>>,
    /// Le serveur courant écoute en TLS.
    pub https: bool,
    /// Certificat utilisé par le serveur (s'il est en TLS).
    pub cert: Option<CertInfo>,
    /// Dernière erreur d'émission (le serveur peut rester en HTTP).
    pub cert_error: Option<String>,
}

/// État géré par Tauri, partagé par toutes les commandes.
pub struct RemoteManager {
    /// Dossier du mode actif (où vit `remote.json`).
    pub mode_dir: PathBuf,
    pub inner: Mutex<RemoteRuntime>,
}

/// Initialise le manager (lecture de la configuration, sans démarrer le serveur).
pub fn init(app: &AppHandle) -> Result<Arc<RemoteManager>, String> {
    let is_dev = cfg!(debug_assertions);
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Dossier app_data introuvable : {error}"))?;
    let active_mode = crate::gestionMode::read_active_mode(&app_data_dir, is_dev);
    let mode_dir = app_data_dir.join(active_mode);
    let config = config::load(&config::config_path(&mode_dir));
    Ok(Arc::new(RemoteManager {
        mode_dir,
        inner: Mutex::new(RemoteRuntime {
            config,
            handle: None,
            shared: None,
            https: false,
            cert: None,
            cert_error: None,
        }),
    }))
}

/// Démarre le serveur au lancement si `auto_start` est actif.
pub async fn start_auto(manager: &Arc<RemoteManager>, app: &AppHandle) -> Result<(), String> {
    let mut runtime = manager.inner.lock().await;
    if runtime.handle.is_some() || !runtime.config.auto_start {
        return Ok(());
    }
    let config = runtime.config.clone();
    start_locked(manager, &mut runtime, app, config, false).await
}

/// Démarre le serveur depuis la commande `remote_start`.
pub async fn start_server(manager: &Arc<RemoteManager>, app: &AppHandle) -> Result<(), String> {
    let mut runtime = manager.inner.lock().await;
    if runtime.handle.is_some() {
        return Ok(());
    }
    let config = runtime.config.clone();
    start_locked(manager, &mut runtime, app, config, false).await
}

/// Arrête le serveur (la configuration est conservée).
pub async fn stop_server(manager: &Arc<RemoteManager>) {
    let mut runtime = manager.inner.lock().await;
    stop_locked(&mut runtime).await;
}

/// Instantané de l'état de la liaison (icône toolbar).
pub async fn status(manager: &Arc<RemoteManager>) -> RemoteStatus {
    let runtime = manager.inner.lock().await;
    match &runtime.shared {
        Some(shared) => {
            let mut status = server::status(shared).await;
            status.https = runtime.https;
            status.https_enabled = runtime.config.https;
            status.url = running_url(&runtime, status.server_ip.as_deref());
            status.cert_expires_at = runtime
                .cert
                .as_ref()
                .and_then(|cert| rfc3339(cert.expires_at));
            status.cert_error = runtime.cert_error.clone();
            status
        }
        None => stopped_status(&runtime),
    }
}

fn rfc3339(time: SystemTime) -> Option<String> {
    let date: DateTime<Utc> = time.into();
    Some(date.to_rfc3339())
}

fn running_url(runtime: &RemoteRuntime, server_ip: Option<&str>) -> Option<String> {
    if runtime.https {
        runtime
            .cert
            .as_ref()
            .map(|cert| qr::build_url_with_scheme("https", &cert.dns_name, runtime.config.port))
    } else {
        server_ip.map(|ip| qr::build_url_with_scheme("http", ip, runtime.config.port))
    }
}

fn stopped_status(runtime: &RemoteRuntime) -> RemoteStatus {
    RemoteStatus {
        running: false,
        port: runtime.config.port,
        server_ip: None,
        authorized_ips: runtime
            .config
            .authorized_ips
            .iter()
            .map(ToString::to_string)
            .collect(),
        heartbeat_interval_ms: types::HEARTBEAT_INTERVAL_MS,
        devices: Vec::new(),
        https: false,
        https_enabled: runtime.config.https,
        url: None,
        cert_expires_at: runtime
            .cert
            .as_ref()
            .and_then(|cert| rfc3339(cert.expires_at)),
        cert_error: runtime.cert_error.clone(),
    }
}

/// Change le port d'écoute en redémarrant le serveur.
pub async fn set_port(
    manager: &Arc<RemoteManager>,
    app: &AppHandle,
    port: u16,
) -> Result<(), String> {
    let port = validate_port(port)?;
    let mut runtime = manager.inner.lock().await;
    let mut next = runtime.config.clone();
    next.port = port;
    let was_running = runtime.handle.is_some();
    stop_locked(&mut runtime).await;
    match start_locked(manager, &mut runtime, app, next, false).await {
        Ok(()) => Ok(()),
        Err(error) => {
            // Le nouveau port est inutilisable : on remet l'ancien service en
            // route pour ne pas laisser la télécommande muette.
            if was_running {
                let previous = runtime.config.clone();
                let _ = start_locked(manager, &mut runtime, app, previous, false).await;
            }
            Err(error)
        }
    }
}

/// Autorise une adresse (idempotent, maximum 5).
pub async fn add_ip(manager: &Arc<RemoteManager>, ip: IpAddr) -> Result<Vec<String>, String> {
    let mut runtime = manager.inner.lock().await;
    let mut next = runtime.config.clone();
    if !next.authorized_ips.contains(&ip) {
        if next.authorized_ips.len() >= MAX_AUTHORIZED_IPS {
            return Err(coded(
                codes::WHITELIST_FULL,
                format!("Maximum {MAX_AUTHORIZED_IPS} adresses autorisées atteint."),
            ));
        }
        next.authorized_ips.push(ip);
    }
    commit_config(manager, &mut runtime, next).await
}

/// Retire une adresse et déconnecte le device associé.
pub async fn remove_ip(manager: &Arc<RemoteManager>, ip: IpAddr) -> Result<Vec<String>, String> {
    let mut runtime = manager.inner.lock().await;
    let mut next = runtime.config.clone();
    next.authorized_ips.retain(|candidate| *candidate != ip);
    let list = commit_config(manager, &mut runtime, next).await?;
    if let Some(shared) = &runtime.shared {
        server::kick(shared, ip).await;
    }
    Ok(list)
}

/// Déconnecte un device sans retirer son adresse de la liste blanche.
pub async fn kick_device(manager: &Arc<RemoteManager>, ip: IpAddr) -> Result<(), String> {
    let runtime = manager.inner.lock().await;
    if let Some(shared) = &runtime.shared {
        server::kick(shared, ip).await;
    }
    Ok(())
}

/// Construit le QR d'appairage (URL HTTPS via le nom MagicDNS si actif).
pub async fn qr_payload(manager: &Arc<RemoteManager>) -> Result<QrPayload, String> {
    let (port, shared, https, dns_name) = {
        let runtime = manager.inner.lock().await;
        (
            runtime.config.port,
            runtime.shared.clone(),
            runtime.https,
            runtime.cert.as_ref().map(|cert| cert.dns_name.clone()),
        )
    };
    let payload = crate::tailscale::peers::peers().await;
    let (url, server_ip) = if https {
        let dns = dns_name.or(payload.self_dns_name).ok_or_else(|| {
            coded(
                codes::NO_TAILSCALE_DNS,
                "Nom MagicDNS indisponible : impossible de générer l'URL HTTPS.",
            )
        })?;
        (
            qr::build_url_with_scheme("https", &dns, port),
            payload.self_ip,
        )
    } else {
        let ip = payload.self_ip.ok_or_else(|| {
            coded(
                codes::NO_TAILSCALE_IP,
                "Tailscale n'est pas connecté ou ne fournit pas d'adresse : impossible de générer le QR code.",
            )
        })?;
        (qr::build_url_with_scheme("http", &ip, port), Some(ip))
    };
    if let (Some(shared), Some(ip)) = (&shared, server_ip) {
        *shared.server_ip.write().await = Some(ip);
    }
    let svg = qr::render_svg(&url)?;
    Ok(QrPayload { svg, url })
}

/// Pousse une valeur vers les devices (instantané d'édition).
pub async fn push(manager: &Arc<RemoteManager>, key: &str, value: Value) -> Result<(), String> {
    let shared = {
        let runtime = manager.inner.lock().await;
        runtime.shared.clone()
    };
    if let Some(shared) = shared {
        server::push(&shared, key, value).await;
    }
    Ok(())
}

// --- Helpers internes -------------------------------------------------------

async fn start_locked(
    manager: &RemoteManager,
    runtime: &mut RemoteRuntime,
    app: &AppHandle,
    config: RemoteConfig,
    force_cert: bool,
) -> Result<(), String> {
    let mut tls_files = None;
    let mut cert = None;
    let mut cert_error = None;

    if config.https {
        let (cert_path, key_path) = tls::paths(&manager.mode_dir);
        match crate::tailscale::peers::peers().await.self_dns_name {
            Some(dns) => match tls::ensure_certificate(&manager.mode_dir, &dns, force_cert).await {
                Ok(info) => {
                    cert = Some(info);
                    tls_files = Some(TlsFiles {
                        cert: cert_path,
                        key: key_path,
                    });
                }
                Err(error) => {
                    // Un certificat encore valide pour ce nom reste utilisable :
                    // on ne coupe pas le service à cause d'un renouvellement raté.
                    if tls::is_reusable(&manager.mode_dir, &dns, &cert_path, &key_path) {
                        if let Some(info) = tls::info_from_cert(&dns, &cert_path) {
                            cert = Some(info);
                            tls_files = Some(TlsFiles {
                                cert: cert_path,
                                key: key_path,
                            });
                        }
                    }
                    cert_error = Some(error);
                }
            },
            None => {
                cert_error = Some(coded(
                    codes::NO_TAILSCALE_DNS,
                    "Nom MagicDNS indisponible : Tailscale n'est pas connecté ou MagicDNS est désactivé.",
                ));
            }
        }
    }

    let (handle, shared) = server::start(app.clone(), config.clone(), tls_files).await?;
    runtime.handle = Some(handle);
    runtime.shared = Some(shared);
    runtime.config = config.clone();
    runtime.https = cert.is_some();
    runtime.cert = cert;
    runtime.cert_error = cert_error;
    let path = config::config_path(&manager.mode_dir);
    let _ = config::save(&path, &config);
    Ok(())
}

async fn stop_locked(runtime: &mut RemoteRuntime) {
    runtime.shared = None;
    runtime.https = false;
    runtime.cert = None;
    runtime.cert_error = None;
    if let Some(handle) = runtime.handle.take() {
        handle.stop().await;
    }
}

/// Réémet le certificat et redémarre le serveur en TLS.
///
/// `force` réémet même si le certificat est frais (bouton « Renouveler ») ;
/// sinon l'émission n'a lieu que si nécessaire (reprise après démarrage de
/// Tailscale).
pub async fn refresh_certificate(
    manager: &Arc<RemoteManager>,
    app: &AppHandle,
    force: bool,
) -> Result<RemoteStatus, String> {
    let mut runtime = manager.inner.lock().await;
    stop_locked(&mut runtime).await;
    let config = runtime.config.clone();
    start_locked(manager, &mut runtime, app, config, force).await?;
    match &runtime.shared {
        Some(shared) => {
            let mut status = server::status(shared).await;
            status.https = runtime.https;
            status.https_enabled = runtime.config.https;
            status.url = running_url(&runtime, status.server_ip.as_deref());
            status.cert_expires_at = runtime
                .cert
                .as_ref()
                .and_then(|cert| rfc3339(cert.expires_at));
            status.cert_error = runtime.cert_error.clone();
            Ok(status)
        }
        None => Ok(stopped_status(&runtime)),
    }
}

/// Contrôle périodique du certificat (renouvellement à 60 jours).
pub fn spawn_renewal_task(manager: Arc<RemoteManager>, app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(12 * 3_600)).await;
            if let Err(error) = renew_if_needed(&manager, &app).await {
                eprintln!("[télécommande] renouvellement du certificat : {error}");
            }
        }
    });
}

async fn renew_if_needed(manager: &Arc<RemoteManager>, app: &AppHandle) -> Result<(), String> {
    let mut runtime = manager.inner.lock().await;
    if runtime.handle.is_none() || !runtime.config.https {
        return Ok(());
    }
    let needs_renewal = runtime
        .cert
        .as_ref()
        .map(|cert| cert.needs_renewal())
        .unwrap_or(true);
    if !needs_renewal && runtime.https {
        return Ok(());
    }
    let config = runtime.config.clone();
    stop_locked(&mut runtime).await;
    start_locked(manager, &mut runtime, app, config, false).await
}

async fn commit_config(
    manager: &RemoteManager,
    runtime: &mut RemoteRuntime,
    next: RemoteConfig,
) -> Result<Vec<String>, String> {
    let path = config::config_path(&manager.mode_dir);
    config::save(&path, &next)?;
    runtime.config = next.clone();
    if let Some(shared) = &runtime.shared {
        *shared.config.write().await = next.clone();
    }
    Ok(next
        .authorized_ips
        .iter()
        .map(ToString::to_string)
        .collect())
}
