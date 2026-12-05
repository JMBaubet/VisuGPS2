//! Commandes Tauri du module Multiride.
//!
//! Les commandes publiques, appelées par le store Pinia `useMultirideStore` :
//! détection et relecture (`multiride_detect`, `multiride_load`), gestes sur un
//! segment (`multiride_validate_segment`, `multiride_toggle_fp`,
//! `multiride_merge_segment`, `multiride_undo_segment`), réinitialisation
//! (`multiride_reset`) et validation de la détection (`multiride_validate`).
//! Aucune n'entretient d'état côté Rust : le fichier de description
//! (`traces/{trace_id}/multiride.json`) est la seule persistance, et il est
//! réécrit par chaque commande qui modifie l'état.
//!
//! Les commandes de geste **reposent le statut** dans le registre, comme la
//! détection et la validation : un geste invalide la validation de la détection,
//! et la barrière de l'édition caméra doit se refermer dans la même passe — le
//! registre est ce que lisent la carte du circuit et le garde-fou de la vue
//! d'édition.
//!
//! Chaque commande est un **adaptateur mince** : la logique réside dans une
//! fonction interne (`detect_impl`, `validate_impl`, …) qui ne dépend pas de
//! Tauri et reste donc testable directement — même découpage que
//! `gpx_audit::commands`.
//!
//! Le module expose en outre le **point d'entrée des chaînes automatiques**
//! (`detect_status`), appelé par l'import d'une trace déjà valide et par la
//! validation d'un audit : la détection des passages multiples suit l'audit dans
//! le parcours d'une trace, et doit donc se déclencher sans que l'utilisateur
//! ouvre la vue.

use std::path::Path;
use std::sync::Arc;

use tokio::sync::RwLock;
use tauri::Manager;

use crate::gpx_audit::export::iso_now;
use crate::import_gpx::{
    get_mode_dir, get_trace_gpx_path, get_traces_path, load_registry, update_registry,
    validate_variant, variant_gpx_path,
};
use crate::settings::{get_toml_value_by_path, SettingsState};

use super::adjustments;
use super::detection;
use super::editing;
use super::file;
use super::identity;
use super::projection;
use super::types::{
    MultirideArchive, MultirideDetectionResult, MultirideParams, STATUS_PENDING, STATUS_VALIDATED,
};

// ─── Lecture des paramètres ───────────────────────────────────────────

/// Lit les paramètres du détecteur (`Multiride.Detection`) avec repli sur les
/// valeurs par défaut de la spécification.
///
/// Ne **panique jamais** (`try_state`) : les chaînes automatiques (import,
/// validation d'audit) s'appuient dessus, une défaillance du système de
/// paramètres ne doit pas les bloquer. Le verrou est celui de l'état géré
/// (`tokio::sync::RwLock`) : un `std::sync::RwLock` ferait échouer `try_state`
/// et ignorerait les surcharges.
pub async fn read_multiride_params(app: &tauri::AppHandle) -> MultirideParams {
    let Some(state) = app.try_state::<Arc<RwLock<SettingsState>>>() else {
        return default_multiride_params();
    };
    let state = state.inner().clone();
    let guard = state.read().await;
    multiride_params_from_settings(&guard.default_toml, &guard.user_overrides)
}

/// Valeurs par défaut des paramètres de détection — miroir de la section
/// `Multiride.Detection` de `settings.default.toml` (§6 de la spécification).
pub fn default_multiride_params() -> MultirideParams {
    MultirideParams {
        tolerance_m: 10.0,
        longueur_min_m: 100.0,
        pas_echantillonnage_m: 4.0,
        fusion_references_m: 100.0,
    }
}

/// Résout les paramètres depuis les tables TOML : surcharge utilisateur
/// prioritaire, puis valeur par défaut du schéma, puis repli. Pure et testable.
pub fn multiride_params_from_settings(
    default_toml: &toml::Table,
    user_overrides: &toml::Table,
) -> MultirideParams {
    let fallback = default_multiride_params();
    let number = |path: &str, default: f64| -> f64 {
        let value = get_toml_value_by_path(user_overrides, path)
            .or_else(|| get_toml_value_by_path(default_toml, path));
        match value {
            Some(toml::Value::Float(v)) => *v,
            Some(toml::Value::Integer(v)) => *v as f64,
            _ => default,
        }
    };

    MultirideParams {
        tolerance_m: number("Multiride.Detection.tolerance", fallback.tolerance_m),
        longueur_min_m: number("Multiride.Detection.longueurMin", fallback.longueur_min_m),
        pas_echantillonnage_m: number(
            "Multiride.Detection.pasEchantillonnage",
            fallback.pas_echantillonnage_m,
        ),
        fusion_references_m: number(
            "Multiride.Detection.fusionReferences",
            fallback.fusion_references_m,
        ),
    }
}

// ─── Détection ────────────────────────────────────────────────────────

/// Joue la détection et écrit le fichier de description, **sans toucher au
/// registre** : l'appelant décide du statut à y poser et l'écrit dans la même
/// passe que ses propres modifications (import d'une trace, validation d'audit).
pub fn detect_and_save(
    mode_dir: &Path,
    trace_id: &str,
    source: &str,
    gpx_path: &Path,
    params: MultirideParams,
) -> Result<MultirideArchive, String> {
    detect_and_save_variant(mode_dir, trace_id, source, gpx_path, params, None)
}

/// Variante de `detect_and_save` : le fichier est écrit dans le sous-dossier de
/// l'alternative quand `variant` le demande.
pub fn detect_and_save_variant(
    mode_dir: &Path,
    trace_id: &str,
    source: &str,
    gpx_path: &Path,
    params: MultirideParams,
    variant: Option<&str>,
) -> Result<MultirideArchive, String> {
    validate_variant(variant)?;
    let archive = detection::detect(trace_id, source, gpx_path, params)?;
    file::save_file(
        &file::file_path_variant(mode_dir, trace_id, variant),
        &archive,
    )?;
    // Une détection repose verdicts et structures : l'état de la principale est
    // réappliqué à l'alternative.
    crate::gpx_alternative::sync::push_multiride_best_effort(mode_dir, trace_id);
    Ok(archive)
}

/// Détection d'une **chaîne automatique** — import d'une trace déjà valide,
/// validation d'audit — : retourne le statut à poser dans le registre, ou `None`
/// si la détection n'a pas pu aboutir.
///
/// Best-effort assumé : ces chaînes ne doivent jamais échouer à cause de la
/// détection des passages multiples. Un échec — **y compris un panic**, la
/// détection manipulant des indices calculés — laisse la trace non détectée,
/// donc permissive : au pire l'étape des passages multiples reste à faire, jamais
/// l'opération déclenchante n'est bloquée. La détection lancée depuis la vue,
/// elle, remonte ses erreurs à l'utilisateur.
pub fn detect_status(
    mode_dir: &Path,
    trace_id: &str,
    source: &str,
    gpx_path: &Path,
    params: MultirideParams,
) -> Option<(String, bool)> {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        detect_and_save(mode_dir, trace_id, source, gpx_path, params)
    }));

    match outcome {
        Ok(Ok(archive)) => Some((
            archive.status().to_string(),
            archive.all_segments_treated(),
        )),
        Ok(Err(error)) => {
            eprintln!(
                "[multiride] détection non jouée pour {} : {}",
                trace_id, error
            );
            None
        }
        Err(_) => {
            eprintln!(
                "[multiride] détection interrompue pour {} : panique",
                trace_id
            );
            None
        }
    }
}

/// Variante de `detect_status` pour l'alternative : la détection best-effort
/// écrit le fichier **et** pose le statut dans la méta `alternative` (la
/// principale, elle, est laissée à l'appelant de la chaîne automatique).
pub fn detect_status_variant(
    mode_dir: &Path,
    trace_id: &str,
    source: &str,
    gpx_path: &Path,
    params: MultirideParams,
    variant: Option<&str>,
) -> Option<(String, bool)> {
    if variant.is_none() {
        return detect_status(mode_dir, trace_id, source, gpx_path, params);
    }
    if validate_variant(variant).is_err() {
        return None;
    }

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        detect_and_save_variant(mode_dir, trace_id, source, gpx_path, params, variant)
    }));

    match outcome {
        Ok(Ok(archive)) => {
            if let Err(error) = set_status_variant(mode_dir, trace_id, &archive, variant) {
                eprintln!(
                    "[multiride] statut alternatif non posé pour {} : {}",
                    trace_id, error
                );
                return None;
            }
            Some((
                archive.status().to_string(),
                archive.all_segments_treated(),
            ))
        }
        Ok(Err(error)) => {
            eprintln!(
                "[multiride] détection alternative non jouée pour {} : {}",
                trace_id, error
            );
            None
        }
        Err(_) => {
            eprintln!(
                "[multiride] détection alternative interrompue pour {} : panique",
                trace_id
            );
            None
        }
    }
}
/// Détecte les passages multiples d'une trace, écrit le fichier de description
/// et pose le statut de la trace (`none` ou `pending`).
#[tauri::command]
pub async fn multiride_detect(
    app: tauri::AppHandle,
    trace_id: String,
    params: MultirideParams,
    variant: Option<String>,
) -> Result<MultirideDetectionResult, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let result = match variant {
        None => detect_impl(&mode_dir, &trace_id, params)?,
        Some(_) => detect_impl_variant(&mode_dir, &trace_id, params, variant)?,
    };
    println!(
        "[multiride] detection trace={} passages={} statut={} durée={}ms",
        trace_id,
        result.archive.passages.len(),
        result.status,
        result.duration_ms
    );
    Ok(result)
}

/// Implémentation testable de `multiride_detect` (sans `AppHandle`).
///
/// La trace est désignée par son identifiant : son GPX est relu pour mesurer la
/// trace d'origine, puis la détection produit l'état, qui est écrit et résumé
/// par le statut du registre.
pub fn detect_impl(
    mode_dir: &Path,
    trace_id: &str,
    params: MultirideParams,
) -> Result<MultirideDetectionResult, String> {
    detect_impl_variant(mode_dir, trace_id, params, None)
}

/// Variante de `detect_impl` : la source (principale ou alternative) est
/// résolue avant la détection, le fichier et le statut suivent la même variante.
pub fn detect_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    params: MultirideParams,
    variant: Option<&str>,
) -> Result<MultirideDetectionResult, String> {
    validate_variant(variant)?;
    let started = std::time::Instant::now();

    let (source, gpx_path) = match variant {
        None => {
            let traces_path = get_traces_path(mode_dir);
            let registry = load_registry(&traces_path);
            let trace = registry
                .iter()
                .find(|t| t.id == trace_id)
                .ok_or_else(|| format!("Trace introuvable : {}.", trace_id))?;
            (
                trace.filename.clone(),
                get_trace_gpx_path(mode_dir, trace_id, &trace.filename),
            )
        }
        Some(_) => {
            let traces_path = get_traces_path(mode_dir);
            let registry = load_registry(&traces_path);
            if !registry.iter().any(|t| t.id == trace_id) {
                return Err(format!("Trace introuvable : {}.", trace_id));
            }
            let gpx_path = variant_gpx_path(mode_dir, trace_id, variant)?;
            if !gpx_path.exists() {
                return Err(format!(
                    "GPX alternatif introuvable pour la trace (id={}).",
                    trace_id
                ));
            }
            ("alternative.gpx".to_string(), gpx_path)
        }
    };

    let archive =
        detect_and_save_variant(mode_dir, trace_id, &source, &gpx_path, params, variant)?;
    let status = set_status_variant(mode_dir, trace_id, &archive, variant)?;

    Ok(MultirideDetectionResult {
        archive,
        status,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

// ─── Ajustements ──────────────────────────────────────────────────────

/// Fusionne un segment avec le précédent (spécification §F-14) et réécrit le
/// fichier de description.
///
/// Le **registre n'est pas touché** : un ajustement n'a pas d'incidence sur
/// l'édition caméra, le statut de la trace reste donc celui de la détection ou
/// de la validation.
#[tauri::command]
pub async fn multiride_merge_segment(
    app: tauri::AppHandle,
    trace_id: String,
    archive: MultirideArchive,
    segment: usize,
    variant: Option<String>,
) -> Result<MultirideArchive, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let updated = match variant {
        None => merge_impl(&mode_dir, &trace_id, archive, segment)?,
        Some(_) => merge_impl_variant(&mode_dir, &trace_id, archive, segment, variant)?,
    };
    println!(
        "[multiride] fusion trace={} segment={} passages={}",
        trace_id,
        segment,
        updated.passages.len()
    );
    Ok(updated)
}

/// Marque ou démarque un segment en faux positif (spécification §F-15) et
/// réécrit le fichier de description.
#[tauri::command]
pub async fn multiride_toggle_fp(
    app: tauri::AppHandle,
    trace_id: String,
    archive: MultirideArchive,
    segment: usize,
    variant: Option<String>,
) -> Result<MultirideArchive, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let updated = match variant {
        None => toggle_fp_impl(&mode_dir, &trace_id, archive, segment)?,
        Some(_) => toggle_fp_impl_variant(&mode_dir, &trace_id, archive, segment, variant)?,
    };
    println!(
        "[multiride] faux positif trace={} segment={} écarté={}",
        trace_id,
        segment,
        updated
            .passages
            .iter()
            .filter(|p| p.segment == segment)
            .all(|p| p.faux_positif)
    );
    Ok(updated)
}

/// Approuve un segment — un vrai passage multiple, rien à changer — et réécrit
/// le fichier de description.
///
/// C'est le geste le plus fréquent de la vue, et le seul qui ne conserve aucune
/// donnée à restaurer : l'approbation se retire comme elle s'est posée.
///
/// Comme les autres ajustements, la commande **ne touche pas au registre** :
/// approuver les segments d'une détection ne vaut pas validation de la
/// détection.
#[tauri::command]
pub async fn multiride_validate_segment(
    app: tauri::AppHandle,
    trace_id: String,
    archive: MultirideArchive,
    segment: usize,
    variant: Option<String>,
) -> Result<MultirideArchive, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let updated = match variant {
        None => validate_segment_impl(&mode_dir, &trace_id, archive, segment)?,
        Some(_) => {
            validate_segment_impl_variant(&mode_dir, &trace_id, archive, segment, variant)?
        }
    };
    println!(
        "[multiride] segment approuvé trace={} segment={} passages={}",
        trace_id,
        segment,
        updated.passages.len()
    );
    Ok(updated)
}

/// Déplace les bornes d'un emprunt et réécrit le fichier de description.
///
/// `startPoint` / `endPoint` sont des numéros de `<trkpt>` (1-based) : la borne
/// vise **un point de la trace**, jamais une coordonnée libre. Les distances
/// cumulées et les coordonnées qui en dérivent sont recalculées ici, sur la
/// géométrie du GPX — la même que celle de la détection —, de sorte que le
/// fichier reste cohérent avec lui-même.
///
/// Refusé sur un segment approuvé (il faut d'abord annuler l'approbation), sur
/// un segment écarté, et sur un point absent de la trace. Comme les autres
/// gestes, la commande n'écrit du registre que le statut : elle invalide la
/// validation de la détection et la barrière de l'édition caméra se referme.
#[tauri::command]
pub async fn multiride_set_passage_bounds(
    app: tauri::AppHandle,
    trace_id: String,
    archive: MultirideArchive,
    segment: usize,
    passage: usize,
    start_point: usize,
    end_point: usize,
    variant: Option<String>,
) -> Result<MultirideArchive, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let updated = match variant {
        None => set_passage_bounds_impl(
            &mode_dir,
            &trace_id,
            archive,
            segment,
            passage,
            start_point,
            end_point,
        )?,
        Some(_) => set_passage_bounds_impl_variant(
            &mode_dir,
            &trace_id,
            archive,
            segment,
            passage,
            start_point,
            end_point,
            variant,
        )?,
    };
    println!(
        "[multiride] bornes trace={} segment={} emprunt={} points={}→{}",
        trace_id, segment, passage, start_point, end_point
    );
    Ok(updated)
}

/// Implémentation testable de `multiride_set_passage_bounds` (sans `AppHandle`).
///
/// Le GPX est relu à chaque édition : les métriques d'une borne ne se déduisent
/// pas du fichier de description, qui ne porte que les bornes de la détection.
pub fn set_passage_bounds_impl(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
    passage: usize,
    start_point: usize,
    end_point: usize,
) -> Result<MultirideArchive, String> {
    set_passage_bounds_impl_variant(
        mode_dir,
        trace_id,
        archive,
        segment,
        passage,
        start_point,
        end_point,
        None,
    )
}

/// Variante de `set_passage_bounds_impl` pour la source demandée.
pub fn set_passage_bounds_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
    passage: usize,
    start_point: usize,
    end_point: usize,
    variant: Option<&str>,
) -> Result<MultirideArchive, String> {
    validate_variant(variant)?;
    let gpx_path = match variant {
        None => get_trace_gpx_path(mode_dir, trace_id, &archive.source),
        Some(_) => variant_gpx_path(mode_dir, trace_id, variant)?,
    };
    let points = detection::load_points(&gpx_path)?;
    let geom = projection::build_geometry(&points)?;

    let updated = settle_validation(editing::set_bounds(
        &archive,
        segment,
        passage,
        start_point,
        end_point,
        &|raw| {
            projection::raw_point_measures(&geom, raw)
                .map(|measures| editing::PointMetrics {
                    km: measures.distance_m / 1000.0,
                    lat: measures.lat,
                    lon: measures.lon,
                })
                .ok_or_else(|| format!("Point {} introuvable dans la trace.", raw))
        },
    )?);

    save_adjusted_variant(mode_dir, trace_id, &updated, variant)?;
    set_status_variant(mode_dir, trace_id, &updated, variant)?;
    Ok(updated)
}

/// Annule l'ajustement d'un segment (spécification §F-14, §F-15) et réécrit le
/// fichier de description.
///
/// Un segment ne portant qu'un état à la fois, la commande n'a pas à savoir
/// lequel elle annule : l'état reçu le dit — approbation ou marqueur à retirer,
/// ou enregistrement d'avant fusion à réinstaller.
///
/// Le **registre n'est pas touché**, comme pour les autres ajustements.
#[tauri::command]
pub async fn multiride_undo_segment(
    app: tauri::AppHandle,
    trace_id: String,
    archive: MultirideArchive,
    segment: usize,
    variant: Option<String>,
) -> Result<MultirideArchive, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let updated = match variant {
        None => undo_impl(&mode_dir, &trace_id, archive, segment)?,
        Some(_) => undo_impl_variant(&mode_dir, &trace_id, archive, segment, variant)?,
    };
    println!(
        "[multiride] annulation trace={} segment={} passages={}",
        trace_id,
        segment,
        updated.passages.len()
    );
    Ok(updated)
}

/// Rétablit la détection d'origine en la rejouant, et réécrit le fichier de
/// description (spécification §F-16).
#[tauri::command]
pub async fn multiride_reset(
    app: tauri::AppHandle,
    trace_id: String,
    archive: MultirideArchive,
    variant: Option<String>,
) -> Result<MultirideArchive, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let updated = match variant {
        None => reset_impl(&mode_dir, &trace_id, archive)?,
        Some(_) => reset_impl_variant(&mode_dir, &trace_id, archive, variant)?,
    };
    println!(
        "[multiride] réinitialisation trace={} passages={}",
        trace_id,
        updated.passages.len()
    );
    Ok(updated)
}

/// Implémentation testable de `multiride_merge_segment` (sans `AppHandle`).
pub fn merge_impl(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
) -> Result<MultirideArchive, String> {
    merge_impl_variant(mode_dir, trace_id, archive, segment, None)
}

/// Variante de `multiride_merge_segment` pour la source demandée.
pub fn merge_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
    variant: Option<&str>,
) -> Result<MultirideArchive, String> {
    validate_variant(variant)?;
    let updated = settle_validation(adjustments::merge_segment(&archive, segment)?);
    save_adjusted_variant(mode_dir, trace_id, &updated, variant)?;
    set_status_variant(mode_dir, trace_id, &updated, variant)?;
    Ok(updated)
}

/// Implémentation testable de `multiride_toggle_fp` (sans `AppHandle`).
pub fn toggle_fp_impl(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
) -> Result<MultirideArchive, String> {
    toggle_fp_impl_variant(mode_dir, trace_id, archive, segment, None)
}

/// Variante de `multiride_toggle_fp` pour la source demandée.
pub fn toggle_fp_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
    variant: Option<&str>,
) -> Result<MultirideArchive, String> {
    validate_variant(variant)?;
    let updated = settle_validation(adjustments::toggle_fp(&archive, segment)?);
    save_adjusted_variant(mode_dir, trace_id, &updated, variant)?;
    set_status_variant(mode_dir, trace_id, &updated, variant)?;
    Ok(updated)
}

/// Implémentation testable de `multiride_undo_segment` (sans `AppHandle`).
pub fn undo_impl(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
) -> Result<MultirideArchive, String> {
    undo_impl_variant(mode_dir, trace_id, archive, segment, None)
}

/// Variante de `multiride_undo_segment` pour la source demandée.
pub fn undo_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
    variant: Option<&str>,
) -> Result<MultirideArchive, String> {
    validate_variant(variant)?;
    let updated = settle_validation(adjustments::undo_segment(&archive, segment)?);
    save_adjusted_variant(mode_dir, trace_id, &updated, variant)?;
    set_status_variant(mode_dir, trace_id, &updated, variant)?;
    Ok(updated)
}

/// Implémentation testable de `multiride_validate_segment` (sans `AppHandle`).
pub fn validate_segment_impl(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
) -> Result<MultirideArchive, String> {
    validate_segment_impl_variant(mode_dir, trace_id, archive, segment, None)
}

/// Variante de `multiride_validate_segment` pour la source demandée.
pub fn validate_segment_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    segment: usize,
    variant: Option<&str>,
) -> Result<MultirideArchive, String> {
    validate_variant(variant)?;
    let updated = settle_validation(adjustments::validate_segment(&archive, segment)?);
    save_adjusted_variant(mode_dir, trace_id, &updated, variant)?;
    set_status_variant(mode_dir, trace_id, &updated, variant)?;
    Ok(updated)
}

/// Implémentation testable de `multiride_reset` (sans `AppHandle`).
///
/// La réinitialisation **rejoue la détection** avec les paramètres enregistrés
/// dans l'état, plutôt que de conserver une copie de la détection initiale : la
/// détection est déterministe, donc le résultat est le même, et le fichier ne
/// porte pas de baseline redondante. Le statut de validation est conservé — un
/// ajustement n'a pas d'incidence sur l'édition caméra.
pub fn reset_impl(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
) -> Result<MultirideArchive, String> {
    reset_impl_variant(mode_dir, trace_id, archive, None)
}

/// Variante de `multiride_reset` pour la source demandée.
pub fn reset_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    archive: MultirideArchive,
    variant: Option<&str>,
) -> Result<MultirideArchive, String> {
    validate_variant(variant)?;
    if archive.trace_id != trace_id {
        return Err(format!(
            "L'état à réinitialiser appartient à une autre trace ({} au lieu de {}).",
            archive.trace_id, trace_id
        ));
    }

    let gpx_path = match variant {
        None => get_trace_gpx_path(mode_dir, trace_id, &archive.source),
        Some(_) => variant_gpx_path(mode_dir, trace_id, variant)?,
    };
    let detected = detection::detect(trace_id, &archive.source, &gpx_path, archive.params.clone())?;
    // La détection rejouée remplace celle qui avait été validée : la
    // validation tombe, comme pour tout autre geste.
    let fresh = MultirideArchive {
        valide: false,
        ..detected
    };
    file::save_file(
        &file::file_path_variant(mode_dir, trace_id, variant),
        &fresh,
    )?;
    set_status_variant(mode_dir, trace_id, &fresh, variant)?;
    Ok(fresh)
}

/// Écrit l'état ajusté, après vérification de son rattachement à la trace.
fn save_adjusted(
    mode_dir: &Path,
    trace_id: &str,
    archive: &MultirideArchive,
) -> Result<(), String> {
    if archive.trace_id != trace_id {
        return Err(format!(
            "L'état ajusté appartient à une autre trace ({} au lieu de {}).",
            archive.trace_id, trace_id
        ));
    }
    file::save_file(&file::file_path(mode_dir, trace_id), archive)
}

/// Valide automatiquement une détection dont **tous** les segments ont reçu un
/// verdict.
///
/// La validation suit la somme des décisions individuelles, comme les montées
/// et les tunnels : aucun enregistrement global n'est plus demandé à la sortie
/// de la vue. Une détection vide reste `none` par `status()`, quel que soit le
/// drapeau.
fn settle_validation(archive: MultirideArchive) -> MultirideArchive {
    if !archive.passages.is_empty() && archive.all_segments_treated() {
        MultirideArchive {
            valide: true,
            ..archive
        }
    } else {
        archive
    }
}

/// Aligne les détections d'un registre antérieur sur la validation automatique.
///
/// Deux corrections symétriques, fichier compris :
/// - `pending` + `multiride_complete = true` → validé (`valide = true`) ;
/// - `validated` + `multiride_complete = false` → remis à valider.
///
/// Appelé par `get_traces`, idempotent. Une fois le statut aligné, plus aucun
/// fichier n'est relu.
pub fn settle_complete_validations(mode_dir: &Path) {
    let traces_path = get_traces_path(mode_dir);
    let registry = load_registry(&traces_path);
    // (trace, alternative, statut, complétude)
    let mut updates: Vec<(String, bool, String, bool)> = Vec::new();

    for trace in &registry {
        let main_status = trace.multiride_status.as_deref();
        let main_validated = main_status == Some(STATUS_VALIDATED);
        let main_complete = trace.multiride_complete == Some(true);
        if matches!(main_status, Some(STATUS_PENDING) | Some(STATUS_VALIDATED))
            && main_complete != main_validated
        {
            if let Some(mut archive) = load_impl(mode_dir, &trace.id) {
                let complete = !archive.passages.is_empty() && archive.all_segments_treated();
                let mut saved = true;
                if archive.valide != complete {
                    archive.valide = complete;
                    let path = file::file_path(mode_dir, &trace.id);
                    if let Err(error) = file::save_file(&path, &archive) {
                        eprintln!(
                            "[multiride] alignement du fichier impossible ({}): {}",
                            trace.id, error
                        );
                        saved = false;
                    }
                }
                if saved {
                    updates.push((
                        trace.id.clone(),
                        false,
                        archive.status().to_string(),
                        complete,
                    ));
                }
            }
        }

        let alternative = trace.alternative.as_ref();
        let alt_status = alternative.and_then(|meta| meta.multiride_status.as_deref());
        let alt_validated = alt_status == Some(STATUS_VALIDATED);
        let alt_complete = alternative.and_then(|meta| meta.multiride_complete) == Some(true);
        if matches!(alt_status, Some(STATUS_PENDING) | Some(STATUS_VALIDATED))
            && alt_complete != alt_validated
        {
            if let Some(mut archive) =
                load_impl_variant(mode_dir, &trace.id, Some("alternative"))
            {
                let complete = !archive.passages.is_empty() && archive.all_segments_treated();
                let mut saved = true;
                if archive.valide != complete {
                    archive.valide = complete;
                    let path =
                        file::file_path_variant(mode_dir, &trace.id, Some("alternative"));
                    if let Err(error) = file::save_file(&path, &archive) {
                        eprintln!(
                            "[multiride] alignement du fichier alternatif impossible ({}): {}",
                            trace.id, error
                        );
                        saved = false;
                    }
                }
                if saved {
                    updates.push((
                        trace.id.clone(),
                        true,
                        archive.status().to_string(),
                        complete,
                    ));
                }
            }
        }
    }

    if updates.is_empty() {
        return;
    }
    if let Err(error) = update_registry(&traces_path, |registry| {
        for (trace_id, alternative, status, complete) in &updates {
            let Some(entry) = registry.iter_mut().find(|trace| trace.id == *trace_id) else {
                continue;
            };
            if *alternative {
                if let Some(meta) = entry.alternative.as_mut() {
                    meta.multiride_status = Some(status.clone());
                    meta.multiride_complete = Some(*complete);
                }
            } else {
                entry.multiride_status = Some(status.clone());
                entry.multiride_complete = Some(*complete);
            }
        }
        Ok(())
    }) {
        eprintln!(
            "[multiride] alignement des validations complètes impossible : {}",
            error
        );
    }
}

/// Variante d'écriture de l'état ajusté pour la source demandée.
fn save_adjusted_variant(
    mode_dir: &Path,
    trace_id: &str,
    archive: &MultirideArchive,
    variant: Option<&str>,
) -> Result<(), String> {
    if variant.is_none() {
        save_adjusted(mode_dir, trace_id, archive)?;
        // Geste sur la principale : l'alternative hérite des verdicts, des
        // bornes et des fusions.
        crate::gpx_alternative::sync::push_multiride_best_effort(mode_dir, trace_id);
        return Ok(());
    }
    validate_variant(variant)?;
    if archive.trace_id != trace_id {
        return Err(format!(
            "L'état ajusté appartient à une autre trace ({} au lieu de {}).",
            archive.trace_id, trace_id
        ));
    }
    file::save_file(
        &file::file_path_variant(mode_dir, trace_id, variant),
        archive,
    )
}

// ─── Relecture ────────────────────────────────────────────────────────

/// Relit le fichier de description d'une trace (`null` si absent ou
/// inexploitable — l'appelant relance alors la détection).
#[tauri::command]
pub async fn multiride_load(
    app: tauri::AppHandle,
    trace_id: String,
    variant: Option<String>,
) -> Result<Option<MultirideArchive>, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let Some(mut archive) = load_impl_variant(&mode_dir, &trace_id, variant) else {
        return Ok(None);
    };
    let path = file::file_path_variant(&mode_dir, &trace_id, variant);
    // Migration : un fichier antérieur n'a pas de clés d'origine. Elles sont
    // calculées depuis le GPX et persistées, pour ne pas perdre l'origine
    // lorsqu'une édition ultérieure déplace une borne.
    if let Ok(gpx_path) = variant_gpx_path(&mode_dir, &trace_id, variant) {
        if let Ok(points) = detection::load_points(&gpx_path) {
            if identity::assign_keys(&mut archive, &points) {
                if let Err(error) = file::save_file(&path, &archive) {
                    eprintln!(
                        "[multiride] clés d'origine non persistées pour {} : {}",
                        trace_id, error
                    );
                }
            }
        }
    }
    Ok(Some(archive))
}

/// Implémentation testable de `multiride_load` (sans `AppHandle`).
pub fn load_impl(mode_dir: &Path, trace_id: &str) -> Option<MultirideArchive> {
    file::load_file(&file::file_path(mode_dir, trace_id), trace_id)
}

/// Variante de `load_impl` pour la source demandée.
pub fn load_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Option<MultirideArchive> {
    if variant.is_none() {
        return load_impl(mode_dir, trace_id);
    }
    validate_variant(variant).ok()?;
    file::load_file(
        &file::file_path_variant(mode_dir, trace_id, variant),
        trace_id,
    )
}

// ─── Validation ───────────────────────────────────────────────────────

/// Valide les passages multiples : marque l'état `valide`, réécrit le fichier
/// de description et lève la barrière de l'édition caméra.
///
/// Les ajustements ultérieurs (fusion, faux positif) restent possibles et
/// réécrivent le fichier : ils n'ont pas d'incidence sur l'édition caméra, et
/// le statut ne rebascule pas.
#[tauri::command]
pub async fn multiride_validate(
    app: tauri::AppHandle,
    trace_id: String,
    archive: MultirideArchive,
    variant: Option<String>,
) -> Result<MultirideArchive, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let updated = match variant {
        None => validate_impl(&mode_dir, &trace_id, archive)?,
        Some(_) => validate_impl_variant(&mode_dir, &trace_id, archive, variant)?,
    };
    println!(
        "[multiride] validate trace={} passages={} statut={}",
        trace_id,
        updated.passages.len(),
        updated.status()
    );
    Ok(updated)
}

/// Implémentation testable de `multiride_validate` (sans `AppHandle`).
pub fn validate_impl(
    mode_dir: &Path,
    trace_id: &str,
    mut archive: MultirideArchive,
) -> Result<MultirideArchive, String> {
    if archive.trace_id != trace_id {
        return Err(format!(
            "L'état à valider appartient à une autre trace ({} au lieu de {}).",
            archive.trace_id, trace_id
        ));
    }

    archive.valide = true;
    archive.updated_at = iso_now();
    file::save_file(&file::file_path(mode_dir, trace_id), &archive)?;
    set_status(mode_dir, trace_id, &archive)?;

    Ok(archive)
}

/// Variante de `validate_impl` pour la source demandée.
pub fn validate_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    mut archive: MultirideArchive,
    variant: Option<&str>,
) -> Result<MultirideArchive, String> {
    if variant.is_none() {
        return validate_impl(mode_dir, trace_id, archive);
    }
    validate_variant(variant)?;
    if archive.trace_id != trace_id {
        return Err(format!(
            "L'état à valider appartient à une autre trace ({} au lieu de {}).",
            archive.trace_id, trace_id
        ));
    }

    archive.valide = true;
    archive.updated_at = iso_now();
    file::save_file(
        &file::file_path_variant(mode_dir, trace_id, variant),
        &archive,
    )?;
    set_status_variant(mode_dir, trace_id, &archive, variant)?;

    Ok(archive)
}

// ─── Registre ─────────────────────────────────────────────────────────

/// Pose `multiride_status` et `multiride_complete` dans le registre des traces,
/// et retourne le statut écrit.
///
/// La mutation passe par `update_registry` : chargement, modification et
/// écriture forment une section critique, sans quoi une écriture concurrente
/// (détection des communes en tâche de fond) pourrait effacer ce statut.
/// Une trace absente du registre est une incohérence d'appel, pas une panne :
/// elle est remontée à l'appelant.
fn set_status(
    mode_dir: &Path,
    trace_id: &str,
    archive: &MultirideArchive,
) -> Result<String, String> {
    let status = archive.status().to_string();
    let complete = archive.all_segments_treated();

    update_registry(&get_traces_path(mode_dir), |registry| {
        let entry = registry
            .iter_mut()
            .find(|t| t.id == trace_id)
            .ok_or_else(|| format!("Trace introuvable : {}.", trace_id))?;
        entry.multiride_status = Some(status.clone());
        entry.multiride_complete = Some(complete);
        Ok(status.clone())
    })
}

/// Variante de `set_status` : la principale met à jour ses champs, l'alternative
/// sa méta `AlternativeMeta`.
fn set_status_variant(
    mode_dir: &Path,
    trace_id: &str,
    archive: &MultirideArchive,
    variant: Option<&str>,
) -> Result<String, String> {
    if variant.is_none() {
        return set_status(mode_dir, trace_id, archive);
    }
    validate_variant(variant)?;
    let status = archive.status().to_string();
    let complete = archive.all_segments_treated();

    update_registry(&get_traces_path(mode_dir), |registry| {
        let entry = registry
            .iter_mut()
            .find(|t| t.id == trace_id)
            .ok_or_else(|| format!("Trace introuvable : {}.", trace_id))?;
        let meta = entry
            .alternative
            .get_or_insert_with(Default::default);
        meta.multiride_status = Some(status.clone());
        meta.multiride_complete = Some(complete);
        Ok(status.clone())
    })
}

/// Rattrapage des registres antérieurs à `multiride_complete`.
///
/// Appelé par `get_traces` : pour chaque trace dont le statut Multiride est
/// connu mais dont la complétude ne l'est pas (`None`), relit la description et
/// persiste le résultat. **Idempotent** — une fois le champ renseigné, plus
/// aucun fichier n'est lu. Best-effort : un échec est loggé sans empêcher la
/// liste des traces de se charger.
pub fn backfill_completion(mode_dir: &Path) {
    let traces_path = get_traces_path(mode_dir);
    let registry = load_registry(&traces_path);
    let pending: Vec<(String, bool)> = registry
        .iter()
        .filter(|trace| {
            trace.multiride_status.is_some() && trace.multiride_complete.is_none()
        })
        .map(|trace| {
            let complete = load_impl(mode_dir, &trace.id)
                .map(|archive| archive.all_segments_treated())
                .unwrap_or(false);
            (trace.id.clone(), complete)
        })
        .collect();

    if pending.is_empty() {
        return;
    }

    if let Err(error) = update_registry(&traces_path, |registry| {
        for (trace_id, complete) in &pending {
            if let Some(entry) = registry.iter_mut().find(|t| t.id == *trace_id) {
                if entry.multiride_complete.is_none() {
                    entry.multiride_complete = Some(*complete);
                }
            }
        }
        Ok(())
    }) {
        eprintln!("[multiride] rattrapage de complétude impossible : {}", error);
    }
}
