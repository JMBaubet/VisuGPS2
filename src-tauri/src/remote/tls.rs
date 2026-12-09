//! Certificat TLS de la télécommande, émis par Tailscale.
//!
//! `tailscale cert` écrit un certificat Let's Encrypt pour le nom MagicDNS du
//! poste (`<machine>.<tailnet>.ts.net`). Le certificat dure environ 90 jours :
//! on le renouvelle après 60 jours, ou à la demande.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::types::{coded, codes};
use crate::tailscale::cli;

/// Sous-dossier du mode contenant le certificat et la clé.
pub const CERT_DIR: &str = "remote-tls";
/// Renouvellement demandé au-delà de ce nombre de jours.
pub const RENEW_AFTER_DAYS: u64 = 60;
/// Durée de validité approximative d'un certificat Let's Encrypt.
pub const VALIDITY_DAYS: u64 = 90;
const DAY_SECS: u64 = 86_400;

/// Certificat courant.
#[derive(Debug, Clone)]
pub struct CertInfo {
    pub dns_name: String,
    pub issued_at: SystemTime,
    pub expires_at: SystemTime,
}

impl CertInfo {
    /// `true` si le certificat doit être renouvelé (âge ≥ 60 jours).
    pub fn needs_renewal(&self) -> bool {
        SystemTime::now()
            .duration_since(self.issued_at)
            .map(|age| age >= Duration::from_secs(RENEW_AFTER_DAYS * DAY_SECS))
            .unwrap_or(true)
    }
}

/// Chemins du certificat et de la clé pour un dossier de mode.
pub fn paths(mode_dir: &Path) -> (PathBuf, PathBuf) {
    let dir = mode_dir.join(CERT_DIR);
    (dir.join("remote.crt"), dir.join("remote.key"))
}

fn marker_path(mode_dir: &Path) -> PathBuf {
    mode_dir.join(CERT_DIR).join("remote.dns")
}

/// `true` si le certificat et la clé existent encore dans la fenêtre de
/// validité approximative (90 jours).
pub fn files_valid(cert: &Path, key: &Path) -> bool {
    cert.is_file()
        && key.is_file()
        && certificate_age(cert)
            .map(|age| age < Duration::from_secs(VALIDITY_DAYS * DAY_SECS))
            .unwrap_or(false)
}

/// `true` si les fichiers sont valides **et** émis pour `dns_name`.
pub fn is_reusable(mode_dir: &Path, dns_name: &str, cert: &Path, key: &Path) -> bool {
    files_valid(cert, key) && marker_matches(mode_dir, dns_name)
}

/// Âge du certificat (depuis sa date de modification = émission).
pub fn certificate_age(cert: &Path) -> Option<Duration> {
    let modified = std::fs::metadata(cert).ok()?.modified().ok()?;
    SystemTime::now().duration_since(modified).ok()
}

/// Lit l'information de validité depuis la date de modification du certificat.
pub fn info_from_cert(dns_name: &str, cert: &Path) -> Option<CertInfo> {
    let issued_at = std::fs::metadata(cert).ok()?.modified().ok()?;
    Some(CertInfo {
        dns_name: dns_name.to_string(),
        issued_at,
        expires_at: issued_at + Duration::from_secs(VALIDITY_DAYS * DAY_SECS),
    })
}

/// Vérifie/émet le certificat. `force` réémet même s'il est frais.
pub async fn ensure_certificate(
    mode_dir: &Path,
    dns_name: &str,
    force: bool,
) -> Result<CertInfo, String> {
    let (cert, key) = paths(mode_dir);
    if !force && is_reusable(mode_dir, dns_name, &cert, &key) {
        if let Some(info) = info_from_cert(dns_name, &cert) {
            return Ok(info);
        }
    }
    if let Some(parent) = cert.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            coded(
                codes::TLS_ISSUE,
                format!("Dossier du certificat inaccessible : {error}"),
            )
        })?;
    }
    cli::issue_certificate(dns_name, &cert, &key)
        .await
        .map_err(map_issue_error)?;
    if !cert.is_file() || !key.is_file() {
        return Err(coded(
            codes::TLS_ISSUE,
            "Le CLI Tailscale n'a pas écrit le certificat et la clé.",
        ));
    }
    restrict_key_permissions(&key)?;
    write_marker(mode_dir, dns_name)?;
    info_from_cert(dns_name, &cert).ok_or_else(|| {
        coded(
            codes::TLS_ISSUE,
            "Le certificat émis est illisible (date de modification).",
        )
    })
}

/// Traduit l'échec du CLI en code exploitable par l'UI.
pub fn map_issue_error(error: String) -> String {
    let lower = error.to_lowercase();
    if lower.contains("https")
        && (lower.contains("not enabled")
            || lower.contains("disabled")
            || lower.contains("unavailable")
            || lower.contains("not available"))
    {
        coded(
            codes::TLS_DISABLED,
            "HTTPS Certificates n'est pas activé dans la console Tailscale (DNS → Enable HTTPS).",
        )
    } else {
        coded(
            codes::TLS_ISSUE,
            format!("Émission du certificat impossible : {error}"),
        )
    }
}

fn marker_matches(mode_dir: &Path, dns_name: &str) -> bool {
    match std::fs::read_to_string(marker_path(mode_dir)) {
        Ok(content) => content.trim() == dns_name,
        Err(_) => false,
    }
}

fn write_marker(mode_dir: &Path, dns_name: &str) -> Result<(), String> {
    std::fs::write(marker_path(mode_dir), dns_name).map_err(|error| {
        coded(
            codes::TLS_ISSUE,
            format!("Écriture du marqueur de certificat impossible : {error}"),
        )
    })
}

#[cfg(unix)]
fn restrict_key_permissions(key: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(key, std::fs::Permissions::from_mode(0o600)).map_err(|error| {
        coded(
            codes::TLS_ISSUE,
            format!("Restriction des droits de la clé impossible : {error}"),
        )
    })
}

#[cfg(not(unix))]
fn restrict_key_permissions(_key: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renewal_window_is_sixty_days() {
        let fresh = CertInfo {
            dns_name: "x".into(),
            issued_at: SystemTime::now() - Duration::from_secs(59 * DAY_SECS),
            expires_at: SystemTime::now() + Duration::from_secs(31 * DAY_SECS),
        };
        assert!(!fresh.needs_renewal());
        let old = CertInfo {
            dns_name: "x".into(),
            issued_at: SystemTime::now() - Duration::from_secs(61 * DAY_SECS),
            expires_at: SystemTime::now() + Duration::from_secs(29 * DAY_SECS),
        };
        assert!(old.needs_renewal());
    }

    #[test]
    fn maps_disabled_https_error() {
        let message = map_issue_error(
            "TAILSCALE_FAILED: Impossible de émettre un certificat Tailscale : HTTPS is not enabled"
                .into(),
        );
        assert!(message.starts_with(codes::TLS_DISABLED));
    }

    #[test]
    fn maps_other_errors() {
        let message = map_issue_error("TAILSCALE_FAILED: timeout".into());
        assert!(message.starts_with(codes::TLS_ISSUE));
    }
}
