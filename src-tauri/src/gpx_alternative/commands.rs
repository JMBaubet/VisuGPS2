//! Commandes Tauri de la **trace alternative**.
//!
//! Elles ne manipulent que l'état éditable et le registre : la publication du
//! GPX et les analyses suivent dans les étapes suivantes du module.

use crate::gpx_audit::types::{AuditPoint, TraceEdit};

use super::export;
use super::state;
use super::types::{AlternativeStateView, AlternativeWriteResult};

/// Ouvre le mode alternative d'une trace : relit l'état, ou construit la base
/// depuis le GPX principal. Aucune écriture.
#[tauri::command]
pub async fn alternative_open(
    app: tauri::AppHandle,
    trace_id: String,
) -> Result<AlternativeStateView, String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    state::open(&mode_dir, &trace_id)
}

/// Persiste la trace de travail et les éditions de l'alternative.
#[tauri::command]
pub async fn alternative_save_state(
    app: tauri::AppHandle,
    trace_id: String,
    points: Vec<AuditPoint>,
    edits: Vec<TraceEdit>,
) -> Result<AlternativeStateView, String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    state::save(&mode_dir, &trace_id, points, edits)
}

/// Supprime l'alternative entière : état, GPX, analyses, keyframes et méta.
#[tauri::command]
pub async fn alternative_delete(
    app: tauri::AppHandle,
    trace_id: String,
) -> Result<(), String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    state::remove_all(&mode_dir, &trace_id)
}

/// Publie le GPX alternatif depuis l'état persisté et invalide les analyses et
/// keyframes alternatifs.
#[tauri::command]
pub async fn alternative_write_gpx(
    app: tauri::AppHandle,
    trace_id: String,
) -> Result<AlternativeWriteResult, String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    export::publish(&mode_dir, &trace_id)
}
