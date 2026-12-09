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
mod types;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

use crate::remote::server::{ServerHandle, ServerShared};
use crate::remote::types::{
    MAX_AUTHORIZED_IPS, QrPayload, RemoteConfig, RemoteStatus, coded, codes, validate_port,
};

pub use commands::*;

/// Runtime courant de la télécommande.
pub struct RemoteRuntime {
    pub config: RemoteConfig,
    pub handle: Option<ServerHandle>,
    pub shared: Option<Arc<ServerShared>>,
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
    start_locked(manager, &mut runtime, app, config).await
}

/// Démarre le serveur depuis la commande `remote_start`.
pub async fn start_server(manager: &Arc<RemoteManager>, app: &AppHandle) -> Result<(), String> {
    let mut runtime = manager.inner.lock().await;
    if runtime.handle.is_some() {
        return Ok(());
    }
    let config = runtime.config.clone();
    start_locked(manager, &mut runtime, app, config).await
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
        Some(shared) => server::status(shared).await,
        None => RemoteStatus {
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
        },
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
    match start_locked(manager, &mut runtime, app, next).await {
        Ok(()) => Ok(()),
        Err(error) => {
            // Le nouveau port est inutilisable : on remet l'ancien service en
            // route pour ne pas laisser la télécommande muette.
            if was_running {
                let previous = runtime.config.clone();
                let _ = start_locked(manager, &mut runtime, app, previous).await;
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

/// Construit le QR d'appairage (résout l'IP Tailscale du poste).
pub async fn qr_payload(manager: &Arc<RemoteManager>) -> Result<QrPayload, String> {
    let (port, shared) = {
        let runtime = manager.inner.lock().await;
        (runtime.config.port, runtime.shared.clone())
    };
    let payload = crate::tailscale::peers::peers().await;
    let ip = payload.self_ip.ok_or_else(|| {
        coded(
            codes::NO_TAILSCALE_IP,
            "Tailscale n'est pas connecté ou ne fournit pas d'adresse : impossible de générer le QR code.",
        )
    })?;
    if let Some(shared) = &shared {
        *shared.server_ip.write().await = Some(ip.clone());
    }
    let url = qr::build_url(&ip, port);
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
) -> Result<(), String> {
    let (handle, shared) = server::start(app.clone(), config.clone()).await?;
    runtime.handle = Some(handle);
    runtime.shared = Some(shared);
    runtime.config = config.clone();
    let path = config::config_path(&manager.mode_dir);
    let _ = config::save(&path, &config);
    Ok(())
}

async fn stop_locked(runtime: &mut RemoteRuntime) {
    runtime.shared = None;
    if let Some(handle) = runtime.handle.take() {
        handle.stop().await;
    }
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
