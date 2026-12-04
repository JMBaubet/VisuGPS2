//! Fichier `traces/{trace_id}/tunnels.json`.
//!
//! Deux garanties, reprises de `gpx_altimetrie::file` :
//! - l'écriture est **atomique** (`gpx_audit::pipeline::write_atomic`, `.tmp` +
//!   `rename`) : un échec laisse le fichier précédent intact ;
//! - la lecture est **tolérante** : fichier absent, illisible, d'une version
//!   inconnue ou rattaché à une autre trace → `None`. L'appelant relance alors
//!   la détection ou repart d'un état vide.

use std::path::{Path, PathBuf};

use crate::gpx_audit::pipeline::write_atomic;
use crate::import_gpx::alternative_dir;

use super::types::{TunnelFile, FILE_VERSION};

/// Nom du fichier, dans le dossier de la trace.
pub const FILE_NAME: &str = "tunnels.json";

/// Chemin du fichier d'une source : `traces/{trace_id}/tunnels.json` pour la
/// principale, `traces/{trace_id}/alternative/tunnels.json` pour l'alternative.
pub fn file_path_variant(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> PathBuf {
    match variant {
        Some("alternative") => alternative_dir(mode_dir, trace_id).join(FILE_NAME),
        _ => mode_dir
            .join("traces")
            .join(trace_id)
            .join(FILE_NAME),
    }
}

/// Chemin du fichier d'une trace principale.
pub fn file_path(mode_dir: &Path, trace_id: &str) -> PathBuf {
    file_path_variant(mode_dir, trace_id, None)
}

/// Écrit le fichier des tunnels (écriture atomique). Le dossier de la trace est
/// créé au besoin.
pub fn save_file(path: &Path, file: &TunnelFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Création du dossier du fichier de tunnels ({}): {}",
                parent.display(),
                e
            )
        })?;
    }
    let json = serde_json::to_string_pretty(file)
        .map_err(|e| format!("Sérialisation des tunnels : {}", e))?;
    write_atomic(path, json.as_bytes())
}

/// Lit le fichier des tunnels d'une trace.
///
/// Retourne `None` si le fichier est absent, illisible, d'une version inconnue
/// ou rattaché à une autre trace.
pub fn load_file(path: &Path, trace_id: &str) -> Option<TunnelFile> {
    let content = std::fs::read_to_string(path).ok()?;
    let file: TunnelFile = serde_json::from_str(&content).ok()?;
    if file.version != FILE_VERSION || file.trace_id != trace_id {
        return None;
    }
    Some(file)
}

/// Supprime le fichier des tunnels d'une trace. Tolérant si le fichier est
/// absent ; une autre erreur est loggée sans être propagée (la suppression est
/// une invalidation best-effort avant régénération).
pub fn remove_file(mode_dir: &Path, trace_id: &str) {
    let path = file_path(mode_dir, trace_id);
    if let Err(error) = std::fs::remove_file(&path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            eprintln!(
                "[tunnels] suppression impossible ({}): {}",
                path.display(),
                error
            );
        }
    }
}
