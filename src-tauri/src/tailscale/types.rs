//! Contrats IPC du pilotage Tailscale.
//!
//! `TailscaleStatus` est sérialisé en **camelCase** pour le frontend, comme le
//! reste de l'IPC. Les commandes rendent `Result<T, String>` et les erreurs
//! commencent par un **code machine** (`TAILSCALE_*`) que le store exploite
//! pour choisir son message et son action, sur le modèle de `hermes::types`.

use serde::{Deserialize, Serialize};

/// Codes machine préfixant les erreurs des actions Tailscale.
pub mod codes {
    /// Le CLI Tailscale est introuvable sur le poste.
    pub const NOT_INSTALLED: &str = "TAILSCALE_NOT_INSTALLED";
    /// L'action a échoué pour une autre raison.
    pub const FAILED: &str = "TAILSCALE_FAILED";
    /// Le CLI n'a pas rendu la main dans le délai imparti.
    pub const TIMEOUT: &str = "TAILSCALE_TIMEOUT";
    /// Une authentification manuelle est nécessaire (`NeedsLogin`).
    pub const LOGIN_REQUIRED: &str = "TAILSCALE_LOGIN_REQUIRED";
}

/// Compose une erreur préfixée par son code machine.
pub fn coded(code: &str, message: impl Into<String>) -> String {
    format!("{}: {}", code, message.into())
}

/// État du client Tailscale, tel que lu par `tailscale status --json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TailscaleStatus {
    /// Un CLI exécutable a répondu à la sonde.
    pub installed: bool,
    /// La machine est connectée au tailnet (`BackendState == "Running"`).
    pub running: bool,
    /// État brut du démon : `Running`, `Stopped`, `NeedsLogin`, `NoState`…
    pub backend_state: String,
    /// Version du client, quand le CLI la fournit.
    pub version: Option<String>,
}

impl TailscaleStatus {
    /// CLI absent : aucune action n'est proposée.
    pub(crate) fn not_installed() -> Self {
        Self {
            installed: false,
            running: false,
            backend_state: "Unknown".to_string(),
            version: None,
        }
    }

    /// Construit l'état à partir du `BackendState` lu dans le CLI.
    pub(crate) fn from_backend(
        installed: bool,
        backend_state: String,
        version: Option<String>,
    ) -> Self {
        Self {
            running: backend_state == "Running",
            installed,
            backend_state,
            version,
        }
    }
}
