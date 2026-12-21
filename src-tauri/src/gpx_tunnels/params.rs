//! Lecture des paramètres `Tunnels.*`.
//!
//! Même découpage que `gpx_altimetrie::params` : une fonction Tauri
//! (`read_config`) qui ne panique jamais, et des fonctions pures
//! (`params_from_settings`, `support_from_settings`) directement testables.
//!
//! Contrairement aux lecteurs historiques qui demandent un
//! `std::sync::RwLock` alors que l'état est un `tokio::sync::RwLock`, ce
//! module utilise le **vrai** type managé : les surcharges utilisateur sont
//! donc réellement prises en compte.

use std::sync::Arc;

use tauri::Manager;
use tokio::sync::RwLock;

use crate::settings::{get_toml_value_by_path, SettingsState};

use super::types::{TunnelParams, TunnelSupport};

/// Lit les paramètres (`Tunnels.Detection.*` et `Tunnels.Support.actif`) avec
/// repli sur les défauts. Ne panique jamais : l'appelant est la file de
/// détection automatique.
pub async fn read_config(app: &tauri::AppHandle) -> (TunnelParams, TunnelSupport) {
    let Some(state) = app.try_state::<Arc<RwLock<SettingsState>>>() else {
        return (TunnelParams::default(), TunnelSupport::default());
    };
    // Cloner l'Arc évite de garder l'emprunt de `State` pendant l'await.
    let state = state.inner().clone();
    let guard = state.read().await;
    (
        params_from_settings(&guard.default_toml, &guard.user_overrides),
        support_from_settings(&guard.default_toml, &guard.user_overrides),
    )
}

/// Valeurs par défaut du pipeline — miroir de la section `Tunnels.Detection.*`
/// de `settings.default.toml`.
pub fn default_tunnel_params() -> TunnelParams {
    TunnelParams::default()
}

/// Valeurs par défaut de l'activation du module.
pub fn default_tunnel_support() -> TunnelSupport {
    TunnelSupport::default()
}

/// Résout les paramètres de détection depuis les tables TOML : surcharge
/// utilisateur prioritaire, puis schéma par défaut, puis repli. Pure et
/// testable.
pub fn params_from_settings(
    default_toml: &toml::Table,
    user_overrides: &toml::Table,
) -> TunnelParams {
    let fallback = default_tunnel_params();

    let number = |path: &str, default: f64| -> f64 {
        let value = get_toml_value_by_path(user_overrides, path)
            .or_else(|| get_toml_value_by_path(default_toml, path));
        match value {
            Some(toml::Value::Float(v)) => *v,
            Some(toml::Value::Integer(v)) => *v as f64,
            _ => default,
        }
    };

    TunnelParams {
        min_length_m: number(
            "Tunnels.Detection.minLength",
            fallback.min_length_m,
        ),
    }
}

/// Résout l'activation du module depuis les tables TOML : surcharge
/// `Tunnels.Support.actif`, puis schéma par défaut. Pure et testable.
pub fn support_from_settings(
    default_toml: &toml::Table,
    user_overrides: &toml::Table,
) -> TunnelSupport {
    let fallback = default_tunnel_support();

    let active = get_toml_value_by_path(user_overrides, "Tunnels.Support.actif")
        .or_else(|| get_toml_value_by_path(default_toml, "Tunnels.Support.actif"))
        .and_then(|value| value.as_bool())
        .unwrap_or(fallback.actif);

    TunnelSupport { actif: active }
}
