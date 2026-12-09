//! Commandes Tauri du module « Télécommande ».

use std::net::IpAddr;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};

use super::RemoteManager;
use super::types::{QrPayload, RemoteStatus, canonical_ip, coded, codes};

/// État de la liaison (icône de la toolbar Accueil).
#[tauri::command]
pub async fn remote_status(manager: State<'_, Arc<RemoteManager>>) -> Result<RemoteStatus, String> {
    Ok(super::status(manager.inner()).await)
}

/// Démarre le serveur HTTP.
#[tauri::command]
pub async fn remote_start(
    app: AppHandle,
    manager: State<'_, Arc<RemoteManager>>,
) -> Result<(), String> {
    super::start_server(manager.inner(), &app).await
}

/// Arrête le serveur HTTP.
#[tauri::command]
pub async fn remote_stop(manager: State<'_, Arc<RemoteManager>>) -> Result<(), String> {
    super::stop_server(manager.inner()).await;
    Ok(())
}

/// Réémet le certificat TLS Tailscale et redémarre le serveur en HTTPS.
///
/// `force` réémet même si le certificat est frais ; à défaut, l'émission n'a
/// lieu que si nécessaire.
#[tauri::command]
pub async fn remote_refresh_certificate(
    app: AppHandle,
    manager: State<'_, Arc<RemoteManager>>,
    force: Option<bool>,
) -> Result<RemoteStatus, String> {
    super::refresh_certificate(manager.inner(), &app, force.unwrap_or(true)).await
}

/// Change le port d'écoute (redémarre le serveur).
#[tauri::command]
pub async fn remote_set_port(
    app: AppHandle,
    manager: State<'_, Arc<RemoteManager>>,
    port: u16,
) -> Result<(), String> {
    super::set_port(manager.inner(), &app, port).await
}

/// QR code + URL d'appairage.
#[tauri::command]
pub async fn remote_get_qr(manager: State<'_, Arc<RemoteManager>>) -> Result<QrPayload, String> {
    super::qr_payload(manager.inner()).await
}

/// Autorise une adresse (max 5) et rend la liste à jour.
#[tauri::command]
pub async fn remote_add_ip(
    manager: State<'_, Arc<RemoteManager>>,
    ip: String,
) -> Result<Vec<String>, String> {
    let parsed = parse_ip(&ip)?;
    super::add_ip(manager.inner(), parsed).await
}

/// Retire une adresse autorisée et déconnecte le device associé.
#[tauri::command]
pub async fn remote_remove_ip(
    manager: State<'_, Arc<RemoteManager>>,
    ip: String,
) -> Result<Vec<String>, String> {
    let parsed = parse_ip(&ip)?;
    super::remove_ip(manager.inner(), parsed).await
}

/// Déconnecte un device sans toucher à la liste blanche.
#[tauri::command]
pub async fn remote_kick_device(
    manager: State<'_, Arc<RemoteManager>>,
    ip: String,
) -> Result<(), String> {
    let parsed = parse_ip(&ip)?;
    super::kick_device(manager.inner(), parsed).await
}

/// Pousse une valeur vers les devices (SSE).
#[tauri::command]
pub async fn remote_push_event(
    manager: State<'_, Arc<RemoteManager>>,
    key: String,
    value: Value,
) -> Result<(), String> {
    super::push(manager.inner(), &key, value).await
}

fn parse_ip(raw: &str) -> Result<IpAddr, String> {
    raw.trim()
        .parse::<IpAddr>()
        .map(canonical_ip)
        .map_err(|_| coded(codes::INVALID_IP, format!("Adresse IP invalide : {raw}")))
}
