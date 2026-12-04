//! Fichier `traces/{trace_id}/altimetrie.json`.
//!
//! Deux garanties, reprises de `gpx_audit::archive` et `gpx_multiride::file` :
//! - l'écriture est **atomique** (`pipeline::write_atomic`, `.tmp` + `rename`) :
//!   un échec laisse le fichier précédent intact ;
//! - la lecture est **tolérante** : fichier absent, illisible, d'une version
//!   inconnue ou rattaché à une autre trace → `None`. L'appelant relance alors
//!   la détection, qui reste la source de vérité.

use std::path::{Path, PathBuf};

use crate::gpx_audit::pipeline::write_atomic;
use crate::import_gpx::alternative_dir;

use super::types::{AltimetrieFile, FILE_VERSION};

/// Nom du fichier, dans le dossier de la trace.
pub const FILE_NAME: &str = "altimetrie.json";

/// Chemin du fichier d'une trace : `{mode}/traces/{trace_id}/altimetrie.json`,
/// ou `{mode}/traces/{trace_id}/alternative/altimetrie.json` pour la variante.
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

/// Écrit le fichier d'analyse (écriture atomique). Le dossier de la trace est
/// créé au besoin.
pub fn save_file(path: &Path, file: &AltimetrieFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Création du dossier du fichier d'altimétrie ({}): {}",
                parent.display(),
                e
            )
        })?;
    }
    let json = serde_json::to_string_pretty(file)
        .map_err(|e| format!("Sérialisation de l'altimétrie : {}", e))?;
    write_atomic(path, json.as_bytes())
}

/// Lit le fichier d'analyse d'une trace.
///
/// Retourne `None` si le fichier est absent, illisible, d'une version inconnue
/// ou rattaché à une autre trace : l'appelant relance la détection.
pub fn load_file(path: &Path, trace_id: &str) -> Option<AltimetrieFile> {
    let content = std::fs::read_to_string(path).ok()?;
    let file: AltimetrieFile = serde_json::from_str(&content).ok()?;
    if file.version != FILE_VERSION || file.trace_id != trace_id {
        return None;
    }
    Some(file)
}

/// Supprime le fichier d'analyse d'une trace. Tolérant si le fichier est
/// absent ; une autre erreur est loggée sans être propagée (la suppression est
/// une invalidation best-effort avant régénération).
pub fn remove_file_variant(mode_dir: &Path, trace_id: &str, variant: Option<&str>) {
    let path = file_path_variant(mode_dir, trace_id, variant);
    if let Err(error) = std::fs::remove_file(&path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            eprintln!(
                "[altimetrie] suppression impossible ({}): {}",
                path.display(),
                error
            );
        }
    }
}

/// Supprime le fichier d'analyse de la trace principale.
pub fn remove_file(mode_dir: &Path, trace_id: &str) {
    remove_file_variant(mode_dir, trace_id, None);
}
