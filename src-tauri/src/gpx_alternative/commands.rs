//! Commandes Tauri de la **trace alternative**.
//!
//! Elles ne manipulent que l'état éditable et le registre : la publication du
//! GPX et les analyses suivent dans les étapes suivantes du module.

use crate::gpx_audit::types::{AuditPoint, TraceEdit};

use super::export;
use super::keyframes::{self, KeyframeMappingReport, KeyframeSyncReport};
use super::shared;
use super::state;
use super::sync;
use super::sync::SyncReport;
use super::types::{AlternativeStateView, AlternativeWriteResult, SharedElements};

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
    state::remove_all(&mode_dir, &trace_id)?;
    match crate::weather::file::clear_sources(&mode_dir, &trace_id, &["alternative"]) {
        Ok(latest) => {
            crate::import_gpx::update_registry(
                &crate::import_gpx::get_traces_path(&mode_dir),
                |registry| {
                    if let Some(entry) =
                        registry.iter_mut().find(|trace| trace.id == trace_id)
                    {
                        entry.weather_updated_at = latest;
                    }
                    Ok(())
                },
            )?;
        }
        Err(error) => {
            eprintln!(
                "[meteo] invalidation alternative impossible trace={}: {}",
                trace_id, error
            );
        }
    }
    Ok(())
}

/// Publie le GPX alternatif depuis l'état persisté et invalide les analyses et
/// keyframes alternatifs. L'altimétrie alternative est régénérée en best-effort.
#[tauri::command]
pub async fn alternative_write_gpx(
    app: tauri::AppHandle,
    trace_id: String,
) -> Result<AlternativeWriteResult, String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    let mut result = export::publish(&mode_dir, &trace_id)?;

    // Altimétrie alternative : même chaîne best-effort qu'après une validation
    // d'audit. Elle renseigne le D+ lissé et le nombre de montées de la méta.
    let params = crate::gpx_altimetrie::commands::read_params(&app).await;
    let gpx_path =
        crate::import_gpx::variant_gpx_path(&mode_dir, &trace_id, Some("alternative"))?;
    crate::gpx_altimetrie::commands::generate_status_variant(
        &mode_dir,
        &trace_id,
        &gpx_path,
        "alternative.gpx",
        params,
        Some("alternative"),
    );

    let altimetrie_path = crate::gpx_altimetrie::file::file_path_variant(
        &mode_dir,
        &trace_id,
        Some("alternative"),
    );
    if let Some(file) =
        crate::gpx_altimetrie::file::load_file(&altimetrie_path, &trace_id)
    {
        result.dplus_m =
            Some(crate::gpx_altimetrie::commands::positive_gain(&file.profile));
    }

    // Passages multiples alternatifs : même chaîne best-effort que l'altimétrie.
    let multiride_params =
        crate::gpx_multiride::commands::read_multiride_params(&app).await;
    crate::gpx_multiride::commands::detect_status_variant(
        &mode_dir,
        &trace_id,
        "alternative.gpx",
        &gpx_path,
        multiride_params,
        Some("alternative"),
    );

    // Les analyses viennent d'être régénérées : l'état de la principale est
    // réappliqué (validations, bornes, structures, lissage des tunnels). C'est
    // ce qui rattrape une modification faite **avant** la création de
    // l'alternative.
    let report = sync::push_all(&mode_dir, &trace_id);
    println!(
        "[alternative] synchronisation après publication trace={} : {:?}",
        trace_id, report
    );

    Ok(result)
}

/// Montées et groupes de tunnels de l'alternative identiques à ceux de la
/// principale (extrémités à 1 m près, en coordonnées).
#[tauri::command]
pub async fn alternative_shared_elements(
    app: tauri::AppHandle,
    trace_id: String,
) -> Result<SharedElements, String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    shared::shared_elements(&mode_dir, &trace_id)
}

/// Rejoue la synchronisation principale → alternative.
///
/// Commande défensive, appelée à l'ouverture des vues de l'alternative : elle
/// rattrape les modifications de la principale faites analyse alternative
/// fermée. Best-effort par module ; le rapport donne les compteurs.
#[tauri::command]
pub async fn alternative_sync(
    app: tauri::AppHandle,
    trace_id: String,
) -> Result<SyncReport, String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    Ok(sync::push_all(&mode_dir, &trace_id))
}

/// Cartographie (lecture seule) les portions de trace communes à la principale
/// et à l'alternative, à l'échelle des keyframes.
///
/// Chaque segment de keyframe principal est apparié en coordonnées sur le GPX
/// alternatif ; les plages de raccord autour des divergences sont retirées.
/// Sert de diagnostic pour l'héritage des keyframes, sans aucune écriture.
#[tauri::command]
pub async fn alternative_keyframe_mapping(
    app: tauri::AppHandle,
    trace_id: String,
    raccord_m: u32,
) -> Result<KeyframeMappingReport, String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    keyframes::mapping_report(&mode_dir, &trace_id, raccord_m)
}

/// Aligne les keyframes de l'alternative sur ceux de la principale, hors zones
/// de raccord, et hérite de leurs verrous de validation.
///
/// La caméra et le verrou des keyframes principaux sont recopiés aux distances
/// cumulées de l'alternative. Les keyframes propres remplacés sont conservés
/// dans `displacedKeyframes` ; ceux détachés par l'opérateur (`localOverride`)
/// sont préservés. Idempotente : relancer avec la même distance de raccord ne
/// réécrit rien.
#[tauri::command]
pub async fn alternative_sync_keyframes(
    app: tauri::AppHandle,
    trace_id: String,
    raccord_m: u32,
) -> Result<KeyframeSyncReport, String> {
    let mode_dir = crate::import_gpx::get_mode_dir(&app)?;
    keyframes::sync_keyframes(&mode_dir, &trace_id, raccord_m)
}
