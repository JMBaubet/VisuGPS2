//! Adaptateurs Tauri du module Météo.

use std::fs::File;
use std::io::BufReader;

use tauri::AppHandle;

use crate::import_gpx::{
    compute_file_hash, extract_points_with_distance, get_mode_dir, get_traces_path,
    load_registry, update_registry, variant_gpx_path,
};

use super::file;
use super::open_meteo;
use super::sampling::{sample_route, DEFAULT_STEP_M};
use super::types::{WeatherDocumentView, WeatherGroup, WeatherSourceDay};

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

fn read_trace_points(gpx_path: &std::path::Path) -> Result<Vec<crate::import_gpx::TracePoint>, String> {
    let file = File::open(gpx_path)
        .map_err(|e| format!("Ouverture du fichier GPX ({}): {}", gpx_path.display(), e))?;
    let gpx = gpx::read(BufReader::new(file))
        .map_err(|e| format!("Fichier GPX invalide ({}): {}", gpx_path.display(), e))?;
    extract_points_with_distance(&gpx)
}

fn validate_date(date: &str) -> Result<(), String> {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|_| ())
        .map_err(|_| format!("Date météo invalide : « {} » (format YYYY-MM-DD attendu).", date))
}

fn variant_argument(variant: &str) -> Result<Option<&str>, String> {
    match variant {
        "main" => Ok(None),
        "alternative" => Ok(Some("alternative")),
        other => Err(format!(
            "Source météo invalide : « {} » (main ou alternative attendu).",
            other
        )),
    }
}

/// Récupère, stocke puis résume une source-date.
///
/// Le fetcher est injecté pour que le parcours complet (validation, lecture du
/// GPX, échantillonnage, écriture, registre) soit testable sans réseau. Une
/// erreur du fetcher survient avant toute écriture et laisse le cache intact.
pub(crate) async fn fetch_day_impl<F, Fut>(
    mode_dir: &std::path::Path,
    trace_id: &str,
    variant: &str,
    date: &str,
    timezone: &str,
    fetch: F,
) -> Result<WeatherDocumentView, String>
where
    F: FnOnce(Vec<crate::weather::sampling::SampledPoint>, String, String, String) -> Fut,
    Fut: std::future::Future<Output = Result<WeatherSourceDay, String>>,
{
    ensure_trace_exists(mode_dir, trace_id)?;
    validate_date(date)?;
    let gpx_variant = variant_argument(variant)?;
    if timezone.trim().is_empty() {
        return Err("Fuseau horaire manquant pour la météo.".to_string());
    }
    let gpx_path = variant_gpx_path(mode_dir, trace_id, gpx_variant)?;
    if !gpx_path.exists() {
        return Err(format!(
            "GPX source introuvable pour la trace (id={}, source={}).",
            trace_id, variant
        ));
    }
    let gpx_hash = compute_file_hash(&gpx_path)?;
    let points = read_trace_points(&gpx_path)?;
    let samples = sample_route(&points, DEFAULT_STEP_M);
    if samples.is_empty() {
        return Err("La trace ne contient aucun échantillon exploitable.".to_string());
    }
    let source_day = fetch(
        samples,
        date.to_string(),
        timezone.to_string(),
        gpx_hash,
    )
    .await?;
    let (view, latest_fetched_at) =
        file::store_source_day(mode_dir, trace_id, date, variant, source_day)?;

    update_registry(&get_traces_path(mode_dir), |registry| {
        let entry = registry
            .iter_mut()
            .find(|trace| trace.id == trace_id)
            .ok_or_else(|| format!("Trace introuvable : {}.", trace_id))?;
        entry.weather_updated_at = latest_fetched_at;
        Ok(())
    })?;

    Ok(view)
}

/// Récupère les prévisions d'une date pour une source et met à jour le cache.
///
/// L'appel réseau est fait avant l'écriture ; le verrou du fichier ne couvre
/// que la fusion avec l'existant (groupes et autre source conservés).
#[tauri::command]
pub async fn weather_fetch_day(
    app: AppHandle,
    trace_id: String,
    variant: String,
    date: String,
    timezone: String,
) -> Result<WeatherDocumentView, String> {
    let mode_dir = get_mode_dir(&app)?;
    fetch_day_impl(
        &mode_dir,
        &trace_id,
        &variant,
        &date,
        &timezone,
        |samples, date, timezone, gpx_hash| async move {
            open_meteo::fetch_source_day(&samples, &date, &timezone, &gpx_hash).await
        },
    )
    .await
}
