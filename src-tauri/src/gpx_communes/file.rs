//! Accès disque du module Communes : le fichier `communes.json` d'une trace.
//!
//! Un seul fichier par trace, dans son dossier — même contrat que les archives
//! des modules Audit (`audit.json`) et Multiride (`multiride.json`). La trace
//! alternative possède son propre fichier dans `alternative/`.

use std::path::{Path, PathBuf};

use crate::gpx_audit::pipeline::write_atomic;
use crate::import_gpx::alternative_dir;

use super::types::CommunePassage;

/// Nom du fichier de description des communes, dans le dossier de la trace.
const FILE_NAME: &str = "communes.json";

/// Chemin du fichier d'une trace principale : `traces/{trace_id}/communes.json`.
pub fn file_path(mode_dir: &Path, trace_id: &str) -> PathBuf {
    mode_dir.join("traces").join(trace_id).join(FILE_NAME)
}

/// Chemin du fichier de la source demandée.
pub fn file_path_variant(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> PathBuf {
    match variant {
        Some("alternative") => alternative_dir(mode_dir, trace_id).join(FILE_NAME),
        _ => file_path(mode_dir, trace_id),
    }
}

/// Écrit la description à un chemin donné (écriture atomique).
fn write_to_path(path: &Path, passages: &[CommunePassage]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Création du dossier de la trace ({}): {}",
                parent.display(),
                e
            )
        })?;
    }
    let content = serde_json::to_string_pretty(passages)
        .map_err(|e| format!("Sérialisation des communes : {}", e))?;

    write_atomic(path, content.as_bytes())
}

/// Écrit la description des communes d'une trace principale (écriture atomique).
pub fn save_file(
    mode_dir: &Path,
    trace_id: &str,
    passages: &[CommunePassage],
) -> Result<(), String> {
    write_to_path(&file_path(mode_dir, trace_id), passages)
}

/// Écrit la description des communes de la source demandée.
pub fn save_file_variant(
    mode_dir: &Path,
    trace_id: &str,
    passages: &[CommunePassage],
    variant: Option<&str>,
) -> Result<(), String> {
    match variant {
        Some("alternative") => write_to_path(
            &file_path_variant(mode_dir, trace_id, variant),
            passages,
        ),
        _ => save_file(mode_dir, trace_id, passages),
    }
}

/// Charge la description des communes d'une trace principale.
///
/// Tolérant : fichier absent, illisible ou de format inattendu → `None`. Un
/// tableau **vide** est un résultat à part entière.
pub fn load_file(mode_dir: &Path, trace_id: &str) -> Option<Vec<CommunePassage>> {
    let content = std::fs::read_to_string(file_path(mode_dir, trace_id)).ok()?;
    serde_json::from_str(&content).ok()
}

/// Charge la description des communes de la source demandée.
pub fn load_file_variant(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Option<Vec<CommunePassage>> {
    match variant {
        Some("alternative") => {
            let content =
                std::fs::read_to_string(file_path_variant(mode_dir, trace_id, variant)).ok()?;
            serde_json::from_str(&content).ok()
        }
        _ => load_file(mode_dir, trace_id),
    }
}

/// Supprime le fichier `communes.json` d'une trace principale, s'il existe.
///
/// Appelé par `audit_validate` : la réécriture du GPX change la géométrie de la
/// trace, la description des communes ne décrit donc plus cette trace.
pub fn remove_file(mode_dir: &Path, trace_id: &str) {
    let path = file_path(mode_dir, trace_id);
    if !path.exists() {
        return;
    }
    if let Err(e) = std::fs::remove_file(&path) {
        eprintln!("[communes] Suppression de {:?} impossible : {}", path, e);
    }
}

/// Supprime le fichier `communes.json` de la source demandée, s'il existe.
pub fn remove_file_variant(mode_dir: &Path, trace_id: &str, variant: Option<&str>) {
    match variant {
        Some("alternative") => {
            let path = file_path_variant(mode_dir, trace_id, variant);
            if !path.exists() {
                return;
            }
            if let Err(e) = std::fs::remove_file(&path) {
                eprintln!("[communes] Suppression de {:?} impossible : {}", path, e);
            }
        }
        _ => remove_file(mode_dir, trace_id),
    }
}
