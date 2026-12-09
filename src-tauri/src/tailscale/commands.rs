//! Commandes Tauri du pilotage Tailscale.
//!
//! Le frontend ne lance aucun processus : il demande l'état, le démarrage ou
//! l'arrêt, et le module `cli` exécute le binaire du système. `tailscale_status`
//! ne rend jamais d'erreur (un CLI absent donne `installed = false`) ; les
//! deux actions rendent une erreur préfixée `TAILSCALE_*`.

use super::cli;
use super::peers::{self, TailscalePeersPayload};
use super::types::TailscaleStatus;

/// Sonde `tailscale status --json` : état d'installation et de connexion.
#[tauri::command]
pub async fn tailscale_status() -> Result<TailscaleStatus, String> {
    Ok(cli::status().await)
}

/// Connecte Tailscale (`tailscale up`) et rend l'état résultant.
#[tauri::command]
pub async fn tailscale_start() -> Result<TailscaleStatus, String> {
    cli::start().await
}

/// Déconnecte Tailscale (`tailscale down`) et rend l'état résultant.
#[tauri::command]
pub async fn tailscale_stop() -> Result<TailscaleStatus, String> {
    cli::stop().await
}

/// Adresse du poste et pairs du tailnet (appairage de la télécommande).
#[tauri::command]
pub async fn tailscale_peers() -> Result<TailscalePeersPayload, String> {
    Ok(peers::peers().await)
}
