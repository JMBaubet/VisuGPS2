//! Commandes Tauri du module Altimétrie.
//!
//! Quatre commandes publiques, appelées par le store Pinia `useAltimetrieStore` :
//! chargement (`altimetrie_load`), détection (`altimetrie_detect`), aperçu
//! d'édition (`altimetrie_preview`) et sauvegarde (`altimetrie_save`).
//!
//! Le fichier `traces/{trace_id}/altimetrie.json` est la seule persistance :
//! - `detect` le réécrit intégralement à partir du GPX et des paramètres ;
//! - `preview` reconstruit profil, segments et métriques avec des montées
//!   éditées, **sans écrire** ;
//! - `save` fait la même reconstruction puis écrit atomiquement.
//!
//! Le module expose aussi `generate_status`, le point d'entrée des chaînes
//! automatiques : import d'une trace déjà propre et validation d'audit. Comme
//! pour Multiride, la génération est best-effort et ne bloque jamais l'opération
//! déclenchante.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::gpx_audit::export::iso_now;
use crate::import_gpx::{
    get_mode_dir, get_trace_gpx_path, get_traces_path, load_registry, update_registry,
    validate_variant, variant_gpx_path,
};

use super::file;
use super::identity;
use super::params::read_altimetrie_params;
use super::pipeline::{self, RawPoint};
use super::types::{AltimetrieClimbEdit, AltimetrieFile, AltimetrieParams, AltimetrieProfilePoint};

// ─── Résolution de la trace et lecture du GPX ────────────────────────

/// Retrouve le nom du GPX et son chemin, dans la source demandée.
fn resolve_trace(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<(String, PathBuf), String> {
    validate_variant(variant)?;
    match variant {
        None => {
            let traces_path = get_traces_path(mode_dir);
            let registry = load_registry(&traces_path);
            let trace = registry
                .iter()
                .find(|trace| trace.id == trace_id)
                .ok_or_else(|| format!("Trace introuvable : {}.", trace_id))?;
            let gpx_path = get_trace_gpx_path(mode_dir, trace_id, &trace.filename);
            Ok((trace.filename.clone(), gpx_path))
        }
        Some(_) => {
            let traces_path = get_traces_path(mode_dir);
            let registry = load_registry(&traces_path);
            if !registry.iter().any(|trace| trace.id == trace_id) {
                return Err(format!("Trace introuvable : {}.", trace_id));
            }
            let gpx_path = variant_gpx_path(mode_dir, trace_id, variant)?;
            if !gpx_path.exists() {
                return Err(format!(
                    "GPX alternatif introuvable pour la trace (id={}).",
                    trace_id
                ));
            }
            Ok(("alternative.gpx".to_string(), gpx_path))
        }
    }
}

/// Lit les points GPX porteurs d'une altitude, dans l'ordre du fichier.
///
/// Les points sans `<ele>` sont ignorés, comme dans le prototype. Le pipeline
/// refuse ensuite une trace de moins de deux points exploitables.
pub fn read_raw_points(gpx_path: &Path) -> Result<Vec<RawPoint>, String> {
    if !gpx_path.exists() {
        return Err(format!(
            "Fichier GPX introuvable : {}.",
            gpx_path.display()
        ));
    }
    let file = std::fs::File::open(gpx_path)
        .map_err(|e| format!("Ouverture du GPX ({}): {}", gpx_path.display(), e))?;
    let gpx = gpx::read(std::io::BufReader::new(file))
        .map_err(|e| format!("GPX illisible ({}): {}", gpx_path.display(), e))?;

    let mut points = Vec::new();
    for track in &gpx.tracks {
        for segment in &track.segments {
            for waypoint in &segment.points {
                let Some(ele) = waypoint.elevation else {
                    continue;
                };
                if !ele.is_finite() {
                    continue;
                }
                let point = waypoint.point();
                if !point.y().is_finite() || !point.x().is_finite() {
                    continue;
                }
                points.push(RawPoint {
                    lat: point.y(),
                    lon: point.x(),
                    ele,
                });
            }
        }
    }

    if points.len() < 2 {
        return Err(
            "Profil altimétrique indisponible : moins de 2 points avec altitude.".to_string(),
        );
    }
    Ok(points)
}

// ─── Validation de l'analyse par l'opérateur ─────────────────────────

/// Gain de dénivelé positif cumulé d'un profil lissé, en mètres.
///
/// C'est le « D+ lissé » affiché par la carte du circuit : la somme des écarts
/// positifs entre échantillons consécutifs du profil, indépendante du seuil de
/// détection des montées (une route vallonnée sans « montée » détectée a quand
/// même un D+).
pub fn positive_gain(profile: &[AltimetrieProfilePoint]) -> f64 {
    profile
        .windows(2)
        .map(|window| (window[1].ele - window[0].ele).max(0.0))
        .sum()
}

/// Pose l'état de validation, le nombre de montées, la somme des validations
/// individuelles et le D+ lissé du registre.
///
/// La mutation passe par `update_registry` : chargement, modification et
/// écriture forment une section critique, sans quoi une écriture concurrente
/// (détection des communes en tâche de fond) pourrait effacer ces champs.
/// Une trace absente du registre (import d'une trace neuve, enregistrée après
/// la génération) est ignorée.
fn set_validation_state(
    mode_dir: &Path,
    trace_id: &str,
    validated: bool,
    climb_count: Option<u32>,
    validated_climb_count: Option<u32>,
    dplus_m: Option<f64>,
) -> Result<(), String> {
    update_registry(&get_traces_path(mode_dir), |registry| {
        if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
            entry.altimetrie_validated = validated;
            if let Some(count) = climb_count {
                entry.altimetrie_climb_count = Some(count);
            }
            if let Some(count) = validated_climb_count {
                entry.altimetrie_validated_climb_count = Some(count);
            }
            entry.altimetrie_dplus_m = dplus_m;
        }
        Ok(())
    })
}

/// Variante de `set_validation_state` : la principale met à jour ses champs
/// historiques, l'alternative sa méta `AlternativeMeta`.
fn set_validation_state_variant(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
    validated: bool,
    climb_count: Option<u32>,
    validated_climb_count: Option<u32>,
    dplus_m: Option<f64>,
) -> Result<(), String> {
    validate_variant(variant)?;
    match variant {
        None => set_validation_state(
            mode_dir,
            trace_id,
            validated,
            climb_count,
            validated_climb_count,
            dplus_m,
        ),
        Some(_) => update_registry(&get_traces_path(mode_dir), |registry| {
            let entry = registry
                .iter_mut()
                .find(|trace| trace.id == trace_id)
                .ok_or_else(|| format!("Trace introuvable : {}.", trace_id))?;
            let meta = entry
                .alternative
                .get_or_insert_with(crate::import_gpx::AlternativeMeta::default);
            meta.altimetrie_validated = validated;
            if let Some(count) = climb_count {
                meta.altimetrie_climb_count = Some(count);
            }
            if let Some(count) = validated_climb_count {
                meta.altimetrie_validated_climb_count = Some(count);
            }
            meta.dplus_m = dplus_m;
            Ok(())
        }),
    }
}

/// Met à jour les compteurs de montées (total et validées), sans toucher à la
/// validation globale de l'analyse ni au D+.
///
/// Appelé par l'enregistrement immédiat d'un marqueur d'examen : l'icône du
/// circuit avance sur les validations individuelles.
fn set_examination_counts_variant(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
    climb_count: u32,
    validated_climb_count: u32,
) {
    if validate_variant(variant).is_err() {
        return;
    }
    let traces_path = get_traces_path(mode_dir);
    if !traces_path.exists() {
        return;
    }
    let result = update_registry(&traces_path, |registry| {
        if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
            match variant {
                None => {
                    entry.altimetrie_climb_count = Some(climb_count);
                    entry.altimetrie_validated_climb_count = Some(validated_climb_count);
                }
                Some(_) => {
                    if let Some(meta) = entry.alternative.as_mut() {
                        meta.altimetrie_climb_count = Some(climb_count);
                        meta.altimetrie_validated_climb_count = Some(validated_climb_count);
                    }
                }
            }
        }
        Ok(())
    });
    if let Err(error) = result {
        eprintln!(
            "[altimetrie] compteurs de montées non mis à jour pour {} : {}",
            trace_id, error
        );
    }
}

/// Repose la validation et met à jour le nombre de montées et le D+ lissé après
/// une régénération, en **best-effort**, pour la variante demandée.
///
/// L'analyse produite n'a pas été relue par l'opérateur. Tolérant à une trace
/// absente du registre (import en cours) et à un registre absent ; une erreur
/// d'écriture est loggée sans faire échouer la génération.
fn clear_validated_variant(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
    climb_count: usize,
    validated_climb_count: usize,
    dplus_m: f64,
) {
    let traces_path = get_traces_path(mode_dir);
    if !traces_path.exists() {
        return;
    }
    if let Err(error) = set_validation_state_variant(
        mode_dir,
        trace_id,
        variant,
        false,
        Some(climb_count as u32),
        Some(validated_climb_count as u32),
        Some(dplus_m),
    ) {
        eprintln!(
            "[altimetrie] invalidation de la validation impossible pour {} : {}",
            trace_id, error
        );
    }
}

/// Efface du registre toute trace de l'analyse (validation, montées, D+ lissé)
/// pour la variante demandée.
///
/// Appelé avant une régénération : si elle échoue, le fichier n'existe plus et
/// la carte ne doit ni annoncer une analyse validée ni afficher un D+ périmé.
fn clear_analysis_state_variant(mode_dir: &Path, trace_id: &str, variant: Option<&str>) {
    if validate_variant(variant).is_err() {
        return;
    }
    let traces_path = get_traces_path(mode_dir);
    if !traces_path.exists() {
        return;
    }
    if let Err(error) = update_registry(&traces_path, |registry| {
        if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
            match variant {
                None => {
                    entry.altimetrie_validated = false;
                    entry.altimetrie_climb_count = None;
                    entry.altimetrie_validated_climb_count = None;
                    entry.altimetrie_dplus_m = None;
                }
                Some(_) => {
                    let meta = entry
                        .alternative
                        .get_or_insert_with(crate::import_gpx::AlternativeMeta::default);
                    meta.altimetrie_validated = false;
                    meta.altimetrie_climb_count = None;
                    meta.altimetrie_validated_climb_count = None;
                    meta.dplus_m = None;
                }
            }
        }
        Ok(())
    }) {
        eprintln!(
            "[altimetrie] effacement de l'analyse impossible pour {} : {}",
            trace_id, error
        );
    }
}

/// Rattrapage des compteurs de montées (total et validées) sur les registres
/// antérieurs aux champs, pour la principale **et** l'alternative.
///
/// Appelé par `get_traces` : dès qu'un des deux compteurs est inconnu et qu'une
/// analyse existe, relit `altimetrie.json` et persiste les deux. **Idempotent**
/// — une fois les champs renseignés, plus aucun fichier n'est lu. Best-effort :
/// un échec est loggé sans empêcher la liste des traces de se charger.
pub fn backfill_climb_count(mode_dir: &Path) {
    let traces_path = get_traces_path(mode_dir);
    let registry = load_registry(&traces_path);
    // (trace, alternative, nombre de montées, montées validées)
    let mut pending: Vec<(String, bool, u32, u32)> = Vec::new();

    for trace in &registry {
        if trace.altimetrie_climb_count.is_none()
            || trace.altimetrie_validated_climb_count.is_none()
        {
            if let Some(file) = file::load_file(
                &file::file_path(mode_dir, &trace.id),
                &trace.id,
            ) {
                pending.push((
                    trace.id.clone(),
                    false,
                    file.climbs.len() as u32,
                    file.climbs.iter().filter(|climb| climb.valide).count() as u32,
                ));
            }
        }

        let alternative_incomplete = trace.alternative.as_ref().is_some_and(|meta| {
            meta.altimetrie_climb_count.is_none()
                || meta.altimetrie_validated_climb_count.is_none()
        });
        if alternative_incomplete {
            let path = file::file_path_variant(mode_dir, &trace.id, Some("alternative"));
            if let Some(file) = file::load_file(&path, &trace.id) {
                pending.push((
                    trace.id.clone(),
                    true,
                    file.climbs.len() as u32,
                    file.climbs.iter().filter(|climb| climb.valide).count() as u32,
                ));
            }
        }
    }

    if pending.is_empty() {
        return;
    }

    if let Err(error) = update_registry(&traces_path, |registry| {
        for (trace_id, alternative, count, validated) in &pending {
            let Some(entry) = registry.iter_mut().find(|t| t.id == *trace_id) else {
                continue;
            };
            if *alternative {
                if let Some(meta) = entry.alternative.as_mut() {
                    meta.altimetrie_climb_count = Some(*count);
                    meta.altimetrie_validated_climb_count = Some(*validated);
                }
            } else {
                entry.altimetrie_climb_count = Some(*count);
                entry.altimetrie_validated_climb_count = Some(*validated);
            }
        }
        Ok(())
    }) {
        eprintln!(
            "[altimetrie] rattrapage du nombre de montées impossible : {}",
            error
        );
    }
}

/// Rattrapage du « D+ lissé » sur les registres antérieurs au champ.
///
/// Appelé par `get_traces` : pour chaque trace dont le registre ignore le D+
/// alors qu'`altimetrie.json` existe, relit l'analyse et persiste la valeur
/// (ainsi que le nombre de montées s'il manque). **Idempotent** — une fois le
/// champ renseigné, plus aucun fichier n'est lu pour cette trace.
///
/// Le D+ est disponible dès qu'une analyse existe, validée ou non : la carte du
/// circuit l'affiche sans en attendre la validation.
pub fn backfill_dplus(mode_dir: &Path) {
    let traces_path = get_traces_path(mode_dir);
    let registry = load_registry(&traces_path);
    let pending: Vec<(String, f64, u32, u32)> = registry
        .iter()
        .filter(|trace| trace.altimetrie_dplus_m.is_none())
        .filter_map(|trace| {
            let file = file::load_file(
                &file::file_path(mode_dir, &trace.id),
                &trace.id,
            )?;
            Some((
                trace.id.clone(),
                positive_gain(&file.profile),
                file.climbs.len() as u32,
                file.climbs.iter().filter(|climb| climb.valide).count() as u32,
            ))
        })
        .collect();

    if pending.is_empty() {
        return;
    }

    if let Err(error) = update_registry(&traces_path, |registry| {
        for (trace_id, dplus, count, validated) in &pending {
            if let Some(entry) = registry.iter_mut().find(|t| t.id == *trace_id) {
                if entry.altimetrie_dplus_m.is_none() {
                    entry.altimetrie_dplus_m = Some(*dplus);
                }
                if entry.altimetrie_climb_count.is_none() {
                    entry.altimetrie_climb_count = Some(*count);
                }
                if entry.altimetrie_validated_climb_count.is_none() {
                    entry.altimetrie_validated_climb_count = Some(*validated);
                }
            }
        }
        Ok(())
    }) {
        eprintln!("[altimetrie] rattrapage du D+ lissé impossible : {}", error);
    }
}

// ─── Implémentations testables ────────────────────────────────────────

/// Détecte l'altimétrie, écrit le fichier et retourne son contenu.
///
/// Une détection — automatique ou « Recalculer » — produit une analyse que
/// l'opérateur n'a pas encore validée : le drapeau du registre est reposé à
/// `false`. Une trace absente du registre (import en cours) est ignorée.
pub fn detect_impl(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: &AltimetrieParams,
    updated_at: &str,
) -> Result<AltimetrieFile, String> {
    detect_impl_variant(
        mode_dir,
        trace_id,
        gpx_path,
        source,
        params,
        updated_at,
        None,
    )
}

/// Détecte l'altimétrie pour la variante demandée, écrit le fichier et retourne
/// son contenu.
pub fn detect_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: &AltimetrieParams,
    updated_at: &str,
    variant: Option<&str>,
) -> Result<AltimetrieFile, String> {
    validate_variant(variant)?;
    let path = file::file_path_variant(mode_dir, trace_id, variant);
    // Les tombstones survivent à une redétection : une montée supprimée puis
    // non redétectée reste supprimée aux yeux de l'alternative.
    let existing = file::load_file(&path, trace_id);
    let points = read_raw_points(gpx_path)?;
    let mut file = pipeline::detect(&points, params, trace_id, source, updated_at)?;
    identity::carry_tombstones(existing.as_ref(), &mut file);
    file::save_file(&path, &file)?;
    let dplus = positive_gain(&file.profile);
    let validated_count = file.climbs.iter().filter(|climb| climb.valide).count();
    clear_validated_variant(
        mode_dir,
        trace_id,
        variant,
        file.climbs.len(),
        validated_count,
        dplus,
    );
    // Trace exploitable : paramètres effectifs et résultat, pour expliquer un
    // écart constaté entre deux analyses (valeurs hors bornes, surcharges…).
    println!(
        "[altimetrie] détection trace={} pas={}m longueurMin={}m fenetreAltitude={}m sigma={}m D+={}m montées={}",
        trace_id,
        params.pas_echantillonnage,
        params.longueur_min,
        params.fenetre_altitude,
        params.sigma_gaussien,
        dplus,
        file.climbs.len()
    );
    Ok(file)
}

/// Reconstruit le fichier avec des montées éditées, sans ou avec écriture.
pub fn rebuild_impl(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: &AltimetrieParams,
    updated_at: &str,
    climbs: &[AltimetrieClimbEdit],
    persist: bool,
) -> Result<AltimetrieFile, String> {
    rebuild_impl_variant(
        mode_dir,
        trace_id,
        gpx_path,
        source,
        params,
        updated_at,
        climbs,
        persist,
        None,
    )
}

/// Reconstruit le fichier de la variante demandée avec des montées éditées,
/// sans ou avec écriture.
pub fn rebuild_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: &AltimetrieParams,
    updated_at: &str,
    climbs: &[AltimetrieClimbEdit],
    persist: bool,
    variant: Option<&str>,
) -> Result<AltimetrieFile, String> {
    validate_variant(variant)?;
    let path = file::file_path_variant(mode_dir, trace_id, variant);
    let points = read_raw_points(gpx_path)?;
    let mut existing = file::load_file(&path, trace_id);
    // Migration des fichiers antérieurs : les clés manquantes sont calculées
    // avant toute comparaison, sans jamais recalculer les clés existantes.
    if let Some(file) = &mut existing {
        identity::backfill_file(file, &points);
    }
    let mut file = pipeline::build_file(&points, params, trace_id, source, updated_at, climbs)?;
    if let Some(existing) = &existing {
        identity::reconcile_tombstones(existing, &mut file);
    }
    if persist {
        file::save_file(&path, &file)?;
    }
    Ok(file)
}

/// Reconstruit l'analyse avec les montées éditées, l'écrit et **valide** le
/// résultat dans le registre.
///
/// C'est la seule opération qui pose `altimetrie_validated = true` : la vue
/// n'appelle `save` que sur un geste explicite de l'opérateur — bouton
/// « Valider » ou « Sauvegarder ». Une détection, elle, ne vaut pas validation.
pub fn save_impl(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: &AltimetrieParams,
    updated_at: &str,
    climbs: &[AltimetrieClimbEdit],
) -> Result<AltimetrieFile, String> {
    save_impl_variant(
        mode_dir,
        trace_id,
        gpx_path,
        source,
        params,
        updated_at,
        climbs,
        None,
    )
}

/// Reconstruit l'analyse de la variante demandée, l'écrit et **valide** le
/// résultat dans la méta correspondante.
pub fn save_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: &AltimetrieParams,
    updated_at: &str,
    climbs: &[AltimetrieClimbEdit],
    variant: Option<&str>,
) -> Result<AltimetrieFile, String> {
    let file = rebuild_impl_variant(
        mode_dir,
        trace_id,
        gpx_path,
        source,
        params,
        updated_at,
        climbs,
        true,
        variant,
    )?;
    let validated_count = file.climbs.iter().filter(|climb| climb.valide).count() as u32;
    set_validation_state_variant(
        mode_dir,
        trace_id,
        variant,
        true,
        Some(file.climbs.len() as u32),
        Some(validated_count),
        Some(positive_gain(&file.profile)),
    )?;
    Ok(file)
}

/// Reconstruit l'analyse avec les montées éditées, l'écrit et met à jour la
/// **somme des validations individuelles** sans poser la validation globale.
///
/// Appelé à chaque bascule d'un marqueur d'examen : le marqueur est enregistré
/// immédiatement, mais l'analyse reste « à valider » au sens du registre — seule
/// la somme des marqueurs fait avancer l'icône du circuit.
pub fn save_examination_impl_variant(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: &AltimetrieParams,
    updated_at: &str,
    climbs: &[AltimetrieClimbEdit],
    variant: Option<&str>,
) -> Result<AltimetrieFile, String> {
    let file = rebuild_impl_variant(
        mode_dir,
        trace_id,
        gpx_path,
        source,
        params,
        updated_at,
        climbs,
        true,
        variant,
    )?;
    let validated_count = file.climbs.iter().filter(|climb| climb.valide).count() as u32;
    set_examination_counts_variant(
        mode_dir,
        trace_id,
        variant,
        file.climbs.len() as u32,
        validated_count,
    );
    Ok(file)
}

/// Génération d'une **chaîne automatique** — import d'une trace propre,
/// validation d'audit.
///
/// Best-effort assumé : un échec (altitude absente, trace dégénérée, panic) est
/// loggé et ne remonte jamais. Un éventuel fichier périmé est supprimé avant la
/// tentative : si le GPX vient d'être réécrit, l'ancienne analyse ne décrit plus
/// la trace courante. La vue relancera la détection si le fichier manque.
pub fn generate_status(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: AltimetrieParams,
) -> bool {
    generate_status_variant(mode_dir, trace_id, gpx_path, source, params, None)
}

/// Génération automatique pour la variante demandée (principale ou
/// alternative). Best-effort, comme `generate_status`.
pub fn generate_status_variant(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    source: &str,
    params: AltimetrieParams,
    variant: Option<&str>,
) -> bool {
    if validate_variant(variant).is_err() {
        return false;
    }
    // Les tombstones de l'analyse remplacée sont conservés.
    let existing = file::load_file(
        &file::file_path_variant(mode_dir, trace_id, variant),
        trace_id,
    );
    file::remove_file_variant(mode_dir, trace_id, variant);
    // L'ancienne analyse n'existe plus : le registre ne doit ni annoncer une
    // validation ni afficher un D+ lissé périmé si la régénération échoue.
    clear_analysis_state_variant(mode_dir, trace_id, variant);

    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        detect_impl_variant(
            mode_dir,
            trace_id,
            gpx_path,
            source,
            &params,
            &iso_now(),
            variant,
        )
    }));

    match outcome {
        Ok(Ok(mut file)) => {
            // La détection a été jouée après suppression du fichier : les
            // tombstones de l'analyse précédente sont réappliqués puis écrits.
            identity::carry_tombstones(existing.as_ref(), &mut file);
            if !file.deleted_origin_keys.is_empty() {
                let path = file::file_path_variant(mode_dir, trace_id, variant);
                if let Err(error) = file::save_file(&path, &file) {
                    eprintln!(
                        "[altimetrie] tombstones non persistés pour {} : {}",
                        trace_id, error
                    );
                }
            }
            println!(
                "[altimetrie] génération trace={} points={} montées={} segments={}",
                trace_id,
                file.trace.total_points,
                file.climbs.len(),
                file.segments.len()
            );
            if variant.is_none() {
                // Régénération de la principale (lissage de tunnels, audit) :
                // l'alternative hérite de l'état recalculé.
                crate::gpx_alternative::sync::push_climbs_best_effort(mode_dir, trace_id);
            }
            true
        }
        Ok(Err(error)) => {
            eprintln!(
                "[altimetrie] génération non jouée pour {} : {}",
                trace_id, error
            );
            false
        }
        Err(_) => {
            eprintln!(
                "[altimetrie] génération interrompue pour {} : panique",
                trace_id
            );
            false
        }
    }
}

// ─── Commandes Tauri ──────────────────────────────────────────────────

/// Relit le fichier d'analyse d'une trace.
///
/// `None` si le fichier est absent, illisible, d'une version inconnue ou
/// rattaché à une autre trace : la vue relance alors la détection.
#[tauri::command]
pub async fn altimetrie_load(
    app: tauri::AppHandle,
    trace_id: String,
    variant: Option<String>,
) -> Result<Option<AltimetrieFile>, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    validate_variant(variant)?;
    let path = file::file_path_variant(&mode_dir, &trace_id, variant);
    let Some(mut file) = file::load_file(&path, &trace_id) else {
        return Ok(None);
    };
    // Migration : un fichier antérieur n'a pas de clés d'origine. Elles sont
    // calculées depuis le GPX et persistées, pour ne pas perdre l'origine
    // lorsqu'une édition ultérieure déplace une borne.
    if let Ok((_, gpx_path)) = resolve_trace(&mode_dir, &trace_id, variant) {
        if let Ok(points) = read_raw_points(&gpx_path) {
            if identity::backfill_file(&mut file, &points) {
                if let Err(error) = file::save_file(&path, &file) {
                    eprintln!(
                        "[altimetrie] clés d'origine non persistées pour {} : {}",
                        trace_id, error
                    );
                }
            }
        }
    }
    Ok(Some(file))
}

/// Détecte l'altimétrie avec les paramètres fournis et écrit le fichier.
///
/// Utilisée à l'ouverture de la vue quand le fichier manque, et par le bouton
/// « Recalculer » après modification des réglages.
#[tauri::command]
pub async fn altimetrie_detect(
    app: tauri::AppHandle,
    trace_id: String,
    params: AltimetrieParams,
    variant: Option<String>,
) -> Result<AltimetrieFile, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    let (source, gpx_path) = resolve_trace(&mode_dir, &trace_id, variant)?;
    let started = Instant::now();
    let file = match variant {
        None => detect_impl(
            &mode_dir,
            &trace_id,
            &gpx_path,
            &source,
            &params,
            &iso_now(),
        )?,
        Some(_) => detect_impl_variant(
            &mode_dir,
            &trace_id,
            &gpx_path,
            &source,
            &params,
            &iso_now(),
            variant,
        )?,
    };

    println!(
        "[altimetrie] detect trace={} points={} montées={} segments={} durée={}ms",
        trace_id,
        file.trace.total_points,
        file.climbs.len(),
        file.segments.len(),
        started.elapsed().as_millis()
    );
    if variant.is_none() {
        // Recalcul de la principale : les validations sont reposées, et
        // l'alternative doit suivre.
        crate::gpx_alternative::sync::push_climbs_best_effort(&mode_dir, &trace_id);
    }
    Ok(file)
}

/// Reconstruit l'analyse avec des montées éditées, **sans écrire**.
///
/// Les paramètres utilisés sont ceux du fichier existant : modifier les réglages
/// ne suffit pas à changer l'analyse courante, il faut passer par « Recalculer ».
#[tauri::command]
pub async fn altimetrie_preview(
    app: tauri::AppHandle,
    trace_id: String,
    climbs: Vec<AltimetrieClimbEdit>,
    variant: Option<String>,
) -> Result<AltimetrieFile, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    let existing = file::load_file(
        &file::file_path_variant(&mode_dir, &trace_id, variant),
        &trace_id,
    )
    .ok_or_else(|| {
        format!(
            "Altimétrie absente pour la trace {} : relancez la détection.",
            trace_id
        )
    })?;
    let (source, gpx_path) = resolve_trace(&mode_dir, &trace_id, variant)?;

    let file = match variant {
        None => rebuild_impl(
            &mode_dir,
            &trace_id,
            &gpx_path,
            &source,
            &existing.params,
            &existing.updated_at,
            &climbs,
            false,
        )?,
        Some(_) => rebuild_impl_variant(
            &mode_dir,
            &trace_id,
            &gpx_path,
            &source,
            &existing.params,
            &existing.updated_at,
            &climbs,
            false,
            variant,
        )?,
    };

    println!(
        "[altimetrie] preview trace={} montées={} (non persistée)",
        trace_id,
        file.climbs.len()
    );
    Ok(file)
}

/// Reconstruit l'analyse avec des montées éditées et l'écrit.
#[tauri::command]
pub async fn altimetrie_save(
    app: tauri::AppHandle,
    trace_id: String,
    climbs: Vec<AltimetrieClimbEdit>,
    variant: Option<String>,
) -> Result<AltimetrieFile, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    let existing = file::load_file(
        &file::file_path_variant(&mode_dir, &trace_id, variant),
        &trace_id,
    )
    .ok_or_else(|| {
        format!(
            "Altimétrie absente pour la trace {} : relancez la détection.",
            trace_id
        )
    })?;
    let (source, gpx_path) = resolve_trace(&mode_dir, &trace_id, variant)?;
    let started = Instant::now();

    let file = match variant {
        None => save_impl(
            &mode_dir,
            &trace_id,
            &gpx_path,
            &source,
            &existing.params,
            &iso_now(),
            &climbs,
        )?,
        Some(_) => save_impl_variant(
            &mode_dir,
            &trace_id,
            &gpx_path,
            &source,
            &existing.params,
            &iso_now(),
            &climbs,
            variant,
        )?,
    };

    println!(
        "[altimetrie] save trace={} montées={} durée={}ms",
        trace_id,
        file.climbs.len(),
        started.elapsed().as_millis()
    );
    if variant.is_none() {
        // L'analyse principale vient de changer : l'alternative hérite de ses
        // validations et bornes.
        crate::gpx_alternative::sync::push_climbs_best_effort(&mode_dir, &trace_id);
    }
    Ok(file)
}

/// Enregistre les **marqueurs d'examen** des montées sans valider l'analyse.
///
/// Appelée à chaque bascule d'une montée : le marqueur est persisté tout de
/// suite (l'icône du circuit avance sans attendre « Valider »), et
/// `altimetrie_validated` reste inchangé. Les bornes éventuellement éditées
/// suivent, comme pour une sauvegarde ordinaire.
#[tauri::command]
pub async fn altimetrie_save_examination(
    app: tauri::AppHandle,
    trace_id: String,
    climbs: Vec<AltimetrieClimbEdit>,
    variant: Option<String>,
) -> Result<AltimetrieFile, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant = variant.as_deref();
    let existing = file::load_file(
        &file::file_path_variant(&mode_dir, &trace_id, variant),
        &trace_id,
    )
    .ok_or_else(|| {
        format!(
            "Altimétrie absente pour la trace {} : relancez la détection.",
            trace_id
        )
    })?;
    let (source, gpx_path) = resolve_trace(&mode_dir, &trace_id, variant)?;

    let file = save_examination_impl_variant(
        &mode_dir,
        &trace_id,
        &gpx_path,
        &source,
        &existing.params,
        &iso_now(),
        &climbs,
        variant,
    )?;

    println!(
        "[altimetrie] examen trace={} montées={} validées={}",
        trace_id,
        file.climbs.len(),
        file.climbs.iter().filter(|climb| climb.valide).count()
    );
    if variant.is_none() {
        // Une validation individuelle de la principale est héritée par
        // l'alternative.
        crate::gpx_alternative::sync::push_climbs_best_effort(&mode_dir, &trace_id);
    }
    Ok(file)
}

/// Lit les paramètres `Altimetrie.*` pour les chaînes automatiques.
///
/// Réexport utilitaire : l'import et la validation d'audit n'ont pas à connaître
/// le module `params`.
pub async fn read_params(app: &tauri::AppHandle) -> AltimetrieParams {
    read_altimetrie_params(app).await
}
