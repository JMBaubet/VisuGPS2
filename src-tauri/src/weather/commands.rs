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
use super::profile::{build_profile, sample_profile_route, WeatherProfile};
use super::sampling::{sample_weather_grid, SampledPoint, DEFAULT_STEP_M};
use super::altimetry::AltimetryReference;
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
    file::load_view(&mode_dir, &trace_id, &file::local_today())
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
    file::save_groups_files(&mode_dir, &trace_id, groups)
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

/// Données préparées pour interroger Open-Meteo sur une source-date.
struct PreparedSourceFetch {
    variant: String,
    samples: Vec<SampledPoint>,
    gpx_hash: String,
}

/// Prépare l'échantillonnage d'une source sans effectuer d'appel réseau.
fn prepare_day_variant(
    mode_dir: &std::path::Path,
    trace_id: &str,
    variant: &str,
    date: &str,
    timezone: &str,
) -> Result<PreparedSourceFetch, String> {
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
    let altimetry = AltimetryReference::load(mode_dir, trace_id, gpx_variant, &points);
    let summits = altimetry
        .as_ref()
        .map(|reference| reference.summit_distances(&points))
        .unwrap_or_default();
    let mut samples = sample_weather_grid(&points, DEFAULT_STEP_M, &summits);
    if let Some(reference) = &altimetry {
        reference.apply_elevations(&points, &mut samples);
    }
    if samples.is_empty() {
        return Err("La trace ne contient aucun échantillon exploitable.".to_string());
    }
    Ok(PreparedSourceFetch {
        variant: variant.to_string(),
        samples,
        gpx_hash,
    })
}

/// Sources à récupérer pour une date : principale, puis alternative si son GPX existe.
fn fetch_variants(
    mode_dir: &std::path::Path,
    trace_id: &str,
) -> Result<Vec<String>, String> {
    let mut variants = vec!["main".to_string()];
    let alternative = variant_gpx_path(mode_dir, trace_id, Some("alternative"))?;
    if alternative.exists() {
        variants.push("alternative".to_string());
    }
    Ok(variants)
}

/// Récupère, stocke puis résume une source-date.
///
/// Le fetcher est injecté pour que le parcours complet (validation, lecture du
/// GPX, échantillonnage, écriture, registre) soit testable sans réseau. Une
/// erreur du fetcher survient avant toute écriture et laisse le cache intact.
#[cfg(test)]
pub(crate) async fn fetch_day_impl<F, Fut>(
    mode_dir: &std::path::Path,
    trace_id: &str,
    variant: &str,
    date: &str,
    timezone: &str,
    fetch: F,
) -> Result<WeatherDocumentView, String>
where
    F: FnOnce(Vec<SampledPoint>, String, String, String) -> Fut,
    Fut: std::future::Future<Output = Result<WeatherSourceDay, String>>,
{
    let prepared = prepare_day_variant(mode_dir, trace_id, variant, date, timezone)?;
    let source_day = fetch(
        prepared.samples,
        date.to_string(),
        timezone.to_string(),
        prepared.gpx_hash,
    )
    .await?;
    let (view, latest_fetched_at) =
        file::store_source_day_files(mode_dir, trace_id, date, &prepared.variant, source_day)?;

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

/// Récupère toutes les sources d'une date avant de les stocker.
///
/// La source principale est toujours demandée. La source alternative l'est
/// aussi dès que son GPX existe, même si aucun groupe ne l'utilise. Les appels
/// réseau sont terminés avant la première écriture : une panne laisse le cache
/// précédent intact.
pub(crate) async fn fetch_all_day_impl<F, Fut>(
    mode_dir: &std::path::Path,
    trace_id: &str,
    date: &str,
    timezone: &str,
    mut fetch: F,
) -> Result<WeatherDocumentView, String>
where
    F: FnMut(Vec<SampledPoint>, String, String, String) -> Fut,
    Fut: std::future::Future<Output = Result<WeatherSourceDay, String>>,
{
    let variants = fetch_variants(mode_dir, trace_id)?;
    let mut prepared = Vec::new();
    for variant in variants {
        prepared.push(prepare_day_variant(
            mode_dir, trace_id, &variant, date, timezone,
        )?);
    }
    let mut fetched = Vec::new();
    for source in prepared {
        let source_day = fetch(
            source.samples,
            date.to_string(),
            timezone.to_string(),
            source.gpx_hash,
        )
        .await?;
        fetched.push((source.variant, source_day));
    }

    let mut view = None;
    let mut latest_fetched_at = None;
    for (variant, source_day) in fetched {
        let (next_view, next_latest) =
            file::store_source_day_files(mode_dir, trace_id, date, &variant, source_day)?;
        view = Some(next_view);
        latest_fetched_at = next_latest;
    }
    let view = view.ok_or_else(|| "Aucune source météo à récupérer.".to_string())?;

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

/// Récupère les prévisions d'une date pour toutes les sources disponibles.
///
/// Les appels réseau sont faits avant l'écriture ; le verrou du fichier ne
/// couvre que la fusion avec l'existant (groupes et autre source conservés).
#[tauri::command]
pub async fn weather_fetch_day(
    app: AppHandle,
    trace_id: String,
    date: String,
    timezone: String,
) -> Result<WeatherDocumentView, String> {
    let mode_dir = get_mode_dir(&app)?;
    file::prune_old_day_files(&mode_dir, &trace_id, &file::local_today())?;
    fetch_all_day_impl(
        &mode_dir,
        &trace_id,
        &date,
        &timezone,
        |samples, date, timezone, gpx_hash| async move {
            open_meteo::fetch_source_day(&samples, &date, &timezone, &gpx_hash).await
        },
    )
    .await
}

/// Construit le profil de passage d'un groupe à partir du cache météo.
///
/// Le GPX source est relu pour calculer les distances le long du parcours ; son
/// empreinte doit correspondre à celle enregistrée lors de la récupération. Un
/// profil ne déclenche aucun appel réseau et ne modifie aucun fichier.
pub(crate) fn profile_impl(
    mode_dir: &std::path::Path,
    trace_id: &str,
    date: &str,
    group_id: u8,
) -> Result<WeatherProfile, String> {
    validate_date(date)?;
    ensure_trace_exists(mode_dir, trace_id)?;
    let groups = file::load_groups_file(mode_dir, trace_id)?;
    let group = groups
        .iter()
        .find(|group| group.id == group_id)
        .ok_or_else(|| format!("Groupe météo introuvable : {}.", group_id))?;
    let day = file::load_day_file(mode_dir, trace_id, date)?
        .ok_or_else(|| format!("Prévisions météo non récupérées pour le {}.", date))?;
    let source = match group.variant.as_str() {
        "main" => day.main.as_ref(),
        "alternative" => day.alternative.as_ref(),
        other => {
            return Err(format!(
                "Source météo invalide : « {} » (main ou alternative attendu).",
                other
            ));
        }
    }
    .ok_or_else(|| {
        format!(
            "Prévisions météo non récupérées pour le {} (source {}).",
            date, group.variant
        )
    })?;

    let gpx_variant = variant_argument(&group.variant)?;
    let gpx_path = variant_gpx_path(mode_dir, trace_id, gpx_variant)?;
    if !gpx_path.exists() {
        return Err(format!(
            "GPX source introuvable pour la trace (id={}, source={}).",
            trace_id, group.variant
        ));
    }
    let current_hash = compute_file_hash(&gpx_path)?;
    if current_hash != source.gpx_hash {
        return Err(
            "Les prévisions de cette date ont été calculées sur une autre version de la trace ; rafraîchissez-les."
                .to_string(),
        );
    }
    let points = read_trace_points(&gpx_path)?;
    let altimetry = AltimetryReference::load(mode_dir, trace_id, gpx_variant, &points);
    let summits = altimetry
        .as_ref()
        .map(|reference| reference.summit_distances(&points))
        .unwrap_or_default();
    let mut route = sample_profile_route(&points, &summits);
    if let Some(reference) = &altimetry {
        reference.apply_elevations(&points, &mut route);
    }
    let elevation_profile = altimetry
        .as_ref()
        .map(|reference| reference.elevation_profile(&points))
        .unwrap_or_default();
    build_profile(trace_id, group, date, source, &route, elevation_profile)
}

/// Profil de passage d'un groupe : courbes et marqueurs.
#[tauri::command]
pub async fn weather_profile(
    app: AppHandle,
    trace_id: String,
    date: String,
    group_id: u8,
) -> Result<WeatherProfile, String> {
    let mode_dir = get_mode_dir(&app)?;
    profile_impl(&mode_dir, &trace_id, &date, group_id)
}
