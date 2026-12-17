//! Adaptateurs Tauri du module Météo.

use tauri::AppHandle;

use crate::import_gpx::{get_mode_dir, get_traces_path, load_registry};

use super::file;
use super::types::{WeatherDocumentView, WeatherGroup};

fn ensure_trace_exists(mode_dir: &std::path::Path, trace_id: &str) -> Result<(), String> {
    let registry = load_registry(&get_traces_path(mode_dir));
    if registry.iter().any(|trace| trace.id == trace_id) {
        Ok(())
    } else {
        Err(format!("Trace introuvable : {}.", trace_id))
    }
}

/// Charge les groupes et le résumé des journées d'un circuit.
///
/// Ne renvoie jamais les tableaux météo : la vue les demande au profil.
#[tauri::command]
pub async fn weather_load(
    app: AppHandle,
    trace_id: String,
) -> Result<WeatherDocumentView, String> {
    let mode_dir = get_mode_dir(&app)?;
    ensure_trace_exists(&mode_dir, &trace_id)?;
    let path = file::file_path(&mode_dir, &trace_id);
    match file::load_document(&path, &trace_id)? {
        Some(document) => Ok(file::document_to_view(&document)),
        None => Ok(file::empty_view(&trace_id)),
    }
}

/// Enregistre les groupes d'un circuit.
///
/// Les journées déjà récupérées ne sont pas modifiées.
#[tauri::command]
pub async fn weather_save_groups(
    app: AppHandle,
    trace_id: String,
    groups: Vec<WeatherGroup>,
) -> Result<WeatherDocumentView, String> {
    let mode_dir = get_mode_dir(&app)?;
    ensure_trace_exists(&mode_dir, &trace_id)?;
    file::save_groups(&mode_dir, &trace_id, groups)
}
