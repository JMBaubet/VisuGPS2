//! Persistance de la configuration de la télécommande (`remote.json`).
//!
//! Le fichier vit dans le dossier du mode actif, à côté de `config.toml`.
//! Une lecture invalide retombe silencieusement sur les défauts : la
//! télécommande ne doit jamais empêcher l'application de démarrer.

use std::path::{Path, PathBuf};

use super::types::RemoteConfig;

/// Chemin du fichier de configuration pour un dossier de mode donné.
pub fn config_path(mode_dir: &Path) -> PathBuf {
    mode_dir.join("remote.json")
}

/// Lit la configuration, avec repli sur les défauts en cas d'absence/erreur.
pub fn load(path: &Path) -> RemoteConfig {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<RemoteConfig>(&text)
            .map(RemoteConfig::sanitized)
            .unwrap_or_default(),
        Err(_) => RemoteConfig::default(),
    }
}

/// Écrit la configuration (crée le dossier parent si nécessaire).
pub fn save(path: &Path, config: &RemoteConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Dossier de configuration inaccessible : {error}"))?;
    }
    let text = serde_json::to_string_pretty(config)
        .map_err(|error| format!("Sérialisation de remote.json impossible : {error}"))?;
    std::fs::write(path, text)
        .map_err(|error| format!("Écriture de remote.json impossible : {error}"))
}
