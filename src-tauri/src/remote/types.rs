//! Contrats IPC et HTTP du module « Télécommande ».
//!
//! Le frontend desktop (Tauri) et la page device (HTTP/SSE) partagent les
//! mêmes structures sérialisées :
//!
//! - `CommunicationMessage` : message montant device → serveur ;
//! - `RemoteStatus` / `RemoteDevice` : état de la liaison (icône toolbar) ;
//! - `QrPayload` : URL + SVG du QR d'appairage ;
//! - `RemoteStatePayload` : état initial renvoyé à la page device.
//!
//! Les erreurs des commandes commencent par un **code machine** (`REMOTE_*`),
//! comme le module `tailscale`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

/// Port d'écoute par défaut (au-dessus de 1024, hors ports usuels).
pub const DEFAULT_PORT: u16 = 17890;
/// Nombre maximal d'adresses autorisées (liste blanche).
pub const MAX_AUTHORIZED_IPS: usize = 5;
/// Période du heartbeat device (ms) — 3 manqués ≈ 6 s.
pub const HEARTBEAT_INTERVAL_MS: u64 = 2000;
/// Capacité du canal de diffusion SSE (messages perdus au-delà → resync).
pub const BROADCAST_CAPACITY: usize = 100;
/// Au-delà de ce délai sans heartbeat, un device déconnecté est oublié (ms).
pub const STALE_DEVICE_TTL_MS: u64 = 60_000;

/// Codes machine préfixant les erreurs du module.
pub mod codes {
    /// Le port demandé est hors bornes.
    pub const PORT_INVALID: &str = "REMOTE_PORT_INVALID";
    /// Le port est déjà utilisé (bind impossible).
    pub const PORT_IN_USE: &str = "REMOTE_PORT_IN_USE";
    /// La liste blanche est pleine (5 adresses).
    pub const WHITELIST_FULL: &str = "REMOTE_WHITELIST_FULL";
    /// L'adresse fournie n'est pas une IP valide.
    pub const INVALID_IP: &str = "REMOTE_INVALID_IP";
    /// Tailscale n'est pas connecté ou ne fournit pas d'adresse.
    pub const NO_TAILSCALE_IP: &str = "REMOTE_NO_TAILSCALE_IP";
    /// Le nom MagicDNS du poste est indisponible (HTTPS impossible).
    pub const NO_TAILSCALE_DNS: &str = "REMOTE_NO_TAILSCALE_DNS";
    /// HTTPS Certificates n'est pas activé dans la console Tailscale.
    pub const TLS_DISABLED: &str = "REMOTE_TLS_DISABLED";
    /// Le certificat TLS n'a pas pu être émis.
    pub const TLS_ISSUE: &str = "REMOTE_TLS_ISSUE";
    /// Le serveur n'a pas pu démarrer.
    pub const START_FAILED: &str = "REMOTE_START_FAILED";
}

/// Compose une erreur préfixée par son code machine.
pub fn coded(code: &str, message: impl Into<String>) -> String {
    format!("{}: {}", code, message.into())
}

/// Configuration persistée dans `remote.json` (dossier du mode actif).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteConfig {
    /// Port d'écoute du serveur Axum.
    pub port: u16,
    /// Adresses Tailscale (ou LAN) autorisées, au plus `MAX_AUTHORIZED_IPS`.
    pub authorized_ips: Vec<IpAddr>,
    /// Démarrage automatique du serveur au lancement de l'application.
    #[serde(default = "default_auto_start")]
    pub auto_start: bool,
    /// Tenter de servir en HTTPS (certificat Tailscale). Repli HTTP sinon.
    #[serde(default = "default_https")]
    pub https: bool,
}

fn default_auto_start() -> bool {
    true
}

fn default_https() -> bool {
    true
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            authorized_ips: Vec::new(),
            auto_start: true,
            https: true,
        }
    }
}

impl RemoteConfig {
    /// Nettoie une configuration lue sur disque : port dans les bornes,
    /// adresses canonisées, doublons supprimés, liste tronquée à 5 entrées.
    pub fn sanitized(mut self) -> Self {
        if !(1024..=65535).contains(&self.port) {
            self.port = DEFAULT_PORT;
        }
        let mut canonical = Vec::new();
        for ip in self.authorized_ips.drain(..) {
            let ip = canonical_ip(ip);
            if !canonical.contains(&ip) {
                canonical.push(ip);
            }
        }
        canonical.truncate(MAX_AUTHORIZED_IPS);
        self.authorized_ips = canonical;
        self
    }

    /// Adresses canonisées (IPv4-mapped IPv6 déplié).
    pub fn canonical_ips(&self) -> Vec<IpAddr> {
        self.authorized_ips
            .iter()
            .map(|ip| canonical_ip(*ip))
            .collect()
    }
}

/// Vérifie les bornes du port d'écoute.
pub fn validate_port(port: u16) -> Result<u16, String> {
    if (1024..=65535).contains(&port) {
        Ok(port)
    } else {
        Err(coded(
            codes::PORT_INVALID,
            format!("Port {port} invalide : choisissez une valeur entre 1024 et 65535."),
        ))
    }
}

/// Déplie une adresse IPv4-mapped IPv6 (`::ffff:100.64.0.1`) vers IPv4.
pub fn canonical_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(v6),
        },
        IpAddr::V4(v4) => IpAddr::V4(v4),
    }
}

/// Adresse IPv4 de loopback (test local en mode debug).
pub fn is_loopback(ip: IpAddr) -> bool {
    match canonical_ip(ip) {
        IpAddr::V4(v4) => v4 == Ipv4Addr::LOCALHOST,
        IpAddr::V6(v6) => v6 == Ipv6Addr::LOCALHOST,
    }
}

/// `true` si l'adresse est autorisée à parler au serveur.
///
/// En debug, le loopback est toujours accepté pour permettre d'ouvrir la page
/// device depuis un navigateur du poste ; en release, seule la liste blanche
/// compte.
pub fn ip_allowed(config: &RemoteConfig, ip: IpAddr) -> bool {
    let ip = canonical_ip(ip);
    if cfg!(debug_assertions) && is_loopback(ip) {
        return true;
    }
    config.canonical_ips().iter().any(|allowed| *allowed == ip)
}

/// Message générique échangé avec le device (spec Tailremote §6).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunicationMessage {
    /// `set_value`, `action`, `heartbeat`, etc.
    #[serde(rename = "type")]
    pub message_type: String,
    /// Nom de la variable ou de l'action.
    pub key: String,
    /// Donnée typée (nombre, booléen, chaîne, objet).
    pub value: serde_json::Value,
}

/// État d'un device connu du serveur.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDevice {
    /// Adresse du device.
    pub ip: String,
    /// Au moins une connexion SSE est ouverte.
    pub connected: bool,
    /// Âge du dernier heartbeat (ms), `null` si aucun heartbeat reçu.
    pub last_heartbeat_ago_ms: Option<u64>,
}

/// État complet de la télécommande, consommé par l'icône de la toolbar.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    /// Le serveur Axum écoute.
    pub running: bool,
    /// Port effectivement écouté (ou configuré si arrêté).
    pub port: u16,
    /// Adresse Tailscale du poste, quand elle a été résolue.
    pub server_ip: Option<String>,
    /// Adresses autorisées.
    pub authorized_ips: Vec<String>,
    /// Période du heartbeat (ms) — la règle « 3 non-réponses » s'appuie dessus.
    pub heartbeat_interval_ms: u64,
    /// Devices vus récemment (connectés ou en attente).
    pub devices: Vec<RemoteDevice>,
    /// Le serveur écoute en TLS.
    pub https: bool,
    /// HTTPS demandé dans la configuration.
    pub https_enabled: bool,
    /// URL d'accès réelle (schéma + nom DNS ou IP + port), si connue.
    pub url: Option<String>,
    /// Date d'expiration approximative du certificat (RFC 3339).
    pub cert_expires_at: Option<String>,
    /// Dernière erreur d'émission du certificat.
    pub cert_error: Option<String>,
}

/// QR d'appairage : SVG généré côté Rust + URL encodée.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QrPayload {
    pub svg: String,
    pub url: String,
}

/// État initial renvoyé à la page device.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatePayload {
    /// Adresse du device (résolue depuis la connexion TCP).
    pub ip: String,
    /// Période du heartbeat à respecter.
    pub heartbeat_interval_ms: u64,
    /// Magasin d'état central (clé `app_state` pour l'instantané d'édition).
    pub state: serde_json::Value,
}
