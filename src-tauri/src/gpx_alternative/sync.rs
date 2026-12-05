//! Synchronisation principale → alternative des éléments équivalents.
//!
//! La principale fait foi : ses validations, ses bornes et ses suppressions
//! sont recopiées dans l'analyse alternative. L'appariement se fait par **clé
//! d'origine** ; les bornes sont projetées en **coordonnées** sur le GPX
//! alternatif, jamais recopiées en kilomètres.
//!
//! Le module écrit directement les fichiers de l'alternative — jamais par les
//! commandes Tauri — pour rester sans récursion. Toutes les fonctions sont
//! best-effort à l'appel : un échec est journalisé et ne remonte pas.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Serialize;

use crate::gpx_altimetrie::file as altimetrie_file;
use crate::gpx_altimetrie::identity as altimetrie_identity;
use crate::gpx_altimetrie::pipeline::{self, RawPoint};
use crate::gpx_altimetrie::types::{
    AltimetrieClimb, AltimetrieClimbEdit, AltimetrieFile, AltimetrieMergedPartEdit,
};
use crate::gpx_audit::export::iso_now;
use crate::import_gpx::{get_traces_path, update_registry, variant_gpx_path};

use super::identity::parse_composite;

/// Tolérance de projection d'une borne sur le GPX cible, en mètres.
const PROJECTION_TOLERANCE_M: f64 = 5.0;

/// Compteurs d'une synchronisation.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub climbs_updated: u32,
    pub climbs_removed: u32,
    pub tunnels_updated: u32,
    pub tunnels_removed: u32,
    pub multiride_updated: u32,
    pub multiride_removed: u32,
}

/// Compteurs de la synchronisation des montées.
#[derive(Debug, Clone, Default)]
pub(crate) struct ClimbSyncStats {
    pub updated: u32,
    pub removed: u32,
}

/// Coordonnées `(lat, lon)` des points bruts.
fn coords(points: &[RawPoint]) -> Vec<(f64, f64)> {
    points.iter().map(|point| (point.lat, point.lon)).collect()
}

/// Kilomètre et distance de la trace les plus proches d'une coordonnée.
///
/// La coordonnée est projetée sur le **segment** encadrant, puis le kilomètre
/// est interpolé : une borne identique retrouve sa position exacte, sans être
/// ramenée au point échantillonné voisin.
fn nearest_km(
    points: &[(f64, f64)],
    distances: &[f64],
    target: (f64, f64),
) -> Option<(f64, f64)> {
    if points.is_empty() || distances.len() != points.len() {
        return None;
    }
    if points.len() == 1 {
        return Some((
            distances[0] / 1000.0,
            crate::import_gpx::haversine(target.0, target.1, points[0].0, points[0].1),
        ));
    }

    let meters_per_deg_lat = 110_540.0;
    let meters_per_deg_lon = 111_320.0 * target.0.to_radians().cos().abs().max(0.01);
    let mut best: Option<(f64, f64)> = None;

    for index in 0..points.len() - 1 {
        let (lat0, lon0) = points[index];
        let (lat1, lon1) = points[index + 1];
        let ax = (lon0 - target.1) * meters_per_deg_lon;
        let ay = (lat0 - target.0) * meters_per_deg_lat;
        let bx = (lon1 - target.1) * meters_per_deg_lon;
        let by = (lat1 - target.0) * meters_per_deg_lat;
        let dx = bx - ax;
        let dy = by - ay;
        let length2 = dx * dx + dy * dy;
        let t = if length2 <= f64::EPSILON {
            0.0
        } else {
            (-(ax * dx + ay * dy) / length2).clamp(0.0, 1.0)
        };
        let px = ax + dx * t;
        let py = ay + dy * t;
        let distance = (px * px + py * py).sqrt();
        if best.is_none_or(|(_, current)| distance < current) {
            let km =
                (distances[index] + t * (distances[index + 1] - distances[index])) / 1000.0;
            best = Some((km, distance));
        }
    }
    best
}

/// Projette un kilomètre d'une trace sur l'autre, par coordonnée.
///
/// `None` quand la borne cible sort de la tolérance : la borne alternative est
/// alors laissée telle quelle.
fn project_km(
    source_coords: &[(f64, f64)],
    source_distances: &[f64],
    target_coords: &[(f64, f64)],
    target_distances: &[f64],
    km: f64,
) -> Option<f64> {
    let coordinate = crate::gpx_alternative::identity::interpolate_at_km(
        source_coords,
        source_distances,
        km,
    )?;
    let (target_km, distance) = nearest_km(target_coords, target_distances, coordinate)?;
    if distance <= PROJECTION_TOLERANCE_M {
        Some(target_km)
    } else {
        None
    }
}

/// Convertit une montée persistée en forme éditable, clés comprises.
fn climb_to_edit(climb: &AltimetrieClimb) -> AltimetrieClimbEdit {
    AltimetrieClimbEdit {
        id: climb.id,
        start_km: climb.start_km,
        end_km: climb.end_km,
        is_merged: climb.is_merged,
        is_separated: climb.is_separated,
        group_id: climb.group_id,
        merged_parts: climb.merged_parts.as_ref().map(|parts| {
            parts
                .iter()
                .map(|part| AltimetrieMergedPartEdit {
                    start_km: part.start_km,
                    end_km: part.end_km,
                    origin_key: part.origin_key.clone(),
                })
                .collect()
        }),
        fallback: climb.fallback,
        valide: climb.valide,
        origin_key: climb.origin_key.clone(),
    }
}

/// Projection des bornes d'une montée principale sur l'alternative.
fn projected_bounds(
    main: &AltimetrieClimb,
    source: (&[(f64, f64)], &[f64]),
    target: (&[(f64, f64)], &[f64]),
) -> Option<(f64, f64)> {
    let start = project_km(source.0, source.1, target.0, target.1, main.start_km)?;
    let end = project_km(source.0, source.1, target.0, target.1, main.end_km)?;
    if end > start {
        Some((start, end))
    } else {
        None
    }
}

/// Applique l'état des montées principales à l'analyse alternative.
///
/// @returns Le nouveau fichier alternatif s'il a changé, et les compteurs.
pub(crate) fn sync_climbs(
    main: &AltimetrieFile,
    alt: &AltimetrieFile,
    main_points: &[RawPoint],
    alt_points: &[RawPoint],
) -> Result<(Option<AltimetrieFile>, ClimbSyncStats), String> {
    let main_coords = coords(main_points);
    let alt_coords = coords(alt_points);
    let main_distances = altimetrie_identity::raw_distances(main_points);
    let alt_distances = altimetrie_identity::raw_distances(alt_points);

    let main_map: HashMap<String, AltimetrieClimb> = main
        .climbs
        .iter()
        .filter_map(|climb| climb.origin_key.clone().map(|key| (key, climb.clone())))
        .collect();
    let tombstones: HashSet<String> = main.deleted_origin_keys.iter().cloned().collect();
    let main_keys: HashSet<String> = main_map.keys().cloned().collect();

    let mut edits: Vec<AltimetrieClimbEdit> = alt.climbs.iter().map(climb_to_edit).collect();
    let mut changed = false;
    let mut removed = 0_u32;

    // 1. Séparations : un composite alt dont les composants existent dans la
    //    principale redevient une suite de montées.
    let mut next_group = edits.iter().filter_map(|edit| edit.group_id).max().unwrap_or(0) + 1;
    let mut next_id = edits.iter().map(|edit| edit.id).max().unwrap_or(0) + 1;
    let mut rebuilt: Vec<AltimetrieClimbEdit> = Vec::new();
    for edit in edits.drain(..) {
        let key = edit.origin_key.clone();
        let children = key
            .as_deref()
            .and_then(|key| parse_composite(key, "cl"));
        if let (Some(key), Some(children)) = (key.as_deref(), children) {
            if !main_keys.contains(key) {
                if tombstones.contains(key) {
                    removed += 1;
                    changed = true;
                    continue;
                }
                if children.iter().all(|child| main_keys.contains(child)) {
                    if let Some(parts) = &edit.merged_parts {
                        for (index, part) in parts.iter().enumerate() {
                            let mut child = edit.clone();
                            child.id = next_id;
                            next_id += 1;
                            child.start_km = part.start_km;
                            child.end_km = part.end_km;
                            child.is_merged = false;
                            child.is_separated = true;
                            child.group_id = Some(next_group);
                            child.merged_parts = None;
                            child.origin_key = part
                                .origin_key
                                .clone()
                                .or_else(|| children.get(index).cloned());
                            child.valide = false;
                            rebuilt.push(child);
                        }
                        next_group += 1;
                        changed = true;
                        continue;
                    }
                }
            }
        }
        rebuilt.push(edit);
    }
    edits = rebuilt;

    // 2. Fusions : un composite principal absent de l'alternative, dont tous
    //    les composants y figurent, fusionne ces composants.
    let alt_keys: HashSet<String> = edits
        .iter()
        .filter_map(|edit| edit.origin_key.clone())
        .collect();
    let mut merges: Vec<(String, AltimetrieClimb)> = main_map
        .iter()
        .filter(|(key, _)| {
            parse_composite(key, "cl").is_some() && !alt_keys.contains(*key)
        })
        .map(|(key, climb)| (key.clone(), climb.clone()))
        .collect();
    merges.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, main_climb) in merges {
        let children = parse_composite(&key, "cl").unwrap_or_default();
        let positions: Vec<usize> = children
            .iter()
            .filter_map(|child| {
                edits
                    .iter()
                    .position(|edit| edit.origin_key.as_deref() == Some(child.as_str()))
            })
            .collect();
        if positions.len() != children.len() {
            continue;
        }
        let mut members: Vec<AltimetrieClimbEdit> = positions
            .iter()
            .map(|index| edits[*index].clone())
            .collect();
        members.sort_by(|a, b| a.start_km.total_cmp(&b.start_km));
        let start_km = members
            .iter()
            .map(|member| member.start_km)
            .fold(f64::INFINITY, f64::min);
        let end_km = members
            .iter()
            .map(|member| member.end_km)
            .fold(f64::NEG_INFINITY, f64::max);
        let merged = AltimetrieClimbEdit {
            id: members[0].id,
            start_km,
            end_km,
            is_merged: true,
            is_separated: false,
            group_id: None,
            merged_parts: Some(
                members
                    .iter()
                    .map(|member| AltimetrieMergedPartEdit {
                        start_km: member.start_km,
                        end_km: member.end_km,
                        origin_key: member.origin_key.clone(),
                    })
                    .collect(),
            ),
            fallback: false,
            valide: main_climb.valide,
            origin_key: Some(key),
        };
        edits.retain(|edit| {
            !children
                .iter()
                .any(|child| edit.origin_key.as_deref() == Some(child.as_str()))
        });
        edits.push(merged);
        changed = true;
    }

    // 3. Éléments 1:1, suppressions et orphelins.
    let source = (main_coords.as_slice(), main_distances.as_slice());
    let target = (alt_coords.as_slice(), alt_distances.as_slice());
    let mut kept: Vec<AltimetrieClimbEdit> = Vec::new();
    for mut edit in edits {
        let Some(key) = edit.origin_key.clone() else {
            // Élément propre à l'alternative : jamais touché.
            kept.push(edit);
            continue;
        };
        if key.is_empty() {
            // Marqueur interne d'un orphelin déjà détaché.
            kept.push(edit);
            continue;
        }
        if let Some(main_climb) = main_map.get(&key) {
            if edit.valide != main_climb.valide {
                edit.valide = main_climb.valide;
                changed = true;
            }
            if let Some((start, end)) = projected_bounds(main_climb, source, target) {
                if (edit.start_km - start).abs() > 1e-6 || (edit.end_km - end).abs() > 1e-6 {
                    edit.start_km = start;
                    edit.end_km = end;
                    changed = true;
                }
            }
            // Sous-montées : bornes projetées par clé.
            if let (Some(parts), Some(main_parts)) =
                (&mut edit.merged_parts, main_climb.merged_parts.as_ref())
            {
                for part in parts {
                    let Some(part_key) = part.origin_key.as_deref() else {
                        continue;
                    };
                    let Some(main_part) = main_parts
                        .iter()
                        .find(|candidate| candidate.origin_key.as_deref() == Some(part_key))
                    else {
                        continue;
                    };
                    if let (Some(start), Some(end)) = (
                        project_km(
                            source.0,
                            source.1,
                            target.0,
                            target.1,
                            main_part.start_km,
                        ),
                        project_km(source.0, source.1, target.0, target.1, main_part.end_km),
                    ) {
                        if end > start
                            && ((part.start_km - start).abs() > 1e-6
                                || (part.end_km - end).abs() > 1e-6)
                        {
                            part.start_km = start;
                            part.end_km = end;
                            changed = true;
                        }
                    }
                }
            }
            kept.push(edit);
        } else if tombstones.contains(&key) {
            removed += 1;
            changed = true;
        } else {
            // Orphelin : rendu propre à l'alternative, donc éditable. La clé
            // vide est un marqueur interne : `fill_edit_keys` ne la recalcule
            // pas, et l'élément ne sera plus apparié.
            edit.origin_key = Some(String::new());
            if let Some(parts) = &mut edit.merged_parts {
                for part in parts {
                    part.origin_key = Some(String::new());
                }
            }
            changed = true;
            kept.push(edit);
        }
    }
    edits = kept;

    if !changed {
        return Ok((None, ClimbSyncStats { updated: 0, removed: 0 }));
    }

    let mut file = pipeline::build_file(
        alt_points,
        &alt.params,
        &alt.trace_id,
        &alt.source,
        &iso_now(),
        &edits,
    )?;
    file.deleted_origin_keys = alt.deleted_origin_keys.clone();
    let updated = file.climbs.len().min(u32::MAX as usize) as u32;
    Ok((Some(file), ClimbSyncStats { updated, removed }))
}

/// Synchronise les montées de la principale vers l'alternative.
///
/// Sans alternative publiée ou sans analyse des deux côtés, ne fait rien.
pub(crate) fn push_climbs(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<ClimbSyncStats, String> {
    let alternative_path = altimetrie_file::file_path_variant(
        mode_dir,
        trace_id,
        Some("alternative"),
    );
    if !alternative_path.exists() {
        return Ok(ClimbSyncStats::default());
    }
    let Some(main_file) =
        altimetrie_file::load_file(&altimetrie_file::file_path(mode_dir, trace_id), trace_id)
    else {
        return Ok(ClimbSyncStats::default());
    };
    let Some(mut alt_file) =
        altimetrie_file::load_file(&alternative_path, trace_id)
    else {
        return Ok(ClimbSyncStats::default());
    };

    let main_gpx = variant_gpx_path(mode_dir, trace_id, None)?;
    let alt_gpx = variant_gpx_path(mode_dir, trace_id, Some("alternative"))?;
    if !main_gpx.exists() || !alt_gpx.exists() {
        return Ok(ClimbSyncStats::default());
    }
    let main_points = crate::gpx_altimetrie::commands::read_raw_points(&main_gpx)?;
    let alt_points = crate::gpx_altimetrie::commands::read_raw_points(&alt_gpx)?;

    // Les clés manquantes (fichiers antérieurs) sont complétées en mémoire.
    let mut main_file = main_file;
    altimetrie_identity::backfill_file(&mut main_file, &main_points);
    altimetrie_identity::backfill_file(&mut alt_file, &alt_points);

    let (next, stats) = sync_climbs(&main_file, &alt_file, &main_points, &alt_points)?;
    if let Some(file) = next {
        altimetrie_file::save_file(&alternative_path, &file)?;
        let climb_count = file.climbs.len() as u32;
        if let Err(error) = update_registry(&get_traces_path(mode_dir), |registry| {
            if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
                if let Some(meta) = entry.alternative.as_mut() {
                    meta.altimetrie_climb_count = Some(climb_count);
                }
            }
            Ok(())
        }) {
            eprintln!(
                "[alternative] compteur de montées alternatives non mis à jour ({}): {}",
                trace_id, error
            );
        }
        println!(
            "[alternative] montées synchronisées trace={} ({} conservées, {} supprimées)",
            trace_id, stats.updated, stats.removed
        );
    }
    Ok(stats)
}

/// Synchronise les montées, en absorbant les erreurs (chaînes automatiques).
pub(crate) fn push_climbs_best_effort(mode_dir: &Path, trace_id: &str) {
    if let Err(error) = push_climbs(mode_dir, trace_id) {
        eprintln!(
            "[alternative] synchronisation des montées impossible ({}): {}",
            trace_id, error
        );
    }
}

/// Synchronise tous les éléments hérités (montées pour l'instant).
pub(crate) fn push_all(mode_dir: &Path, trace_id: &str) -> SyncReport {
    let mut report = SyncReport::default();
    match push_climbs(mode_dir, trace_id) {
        Ok(stats) => {
            report.climbs_updated = stats.updated;
            report.climbs_removed = stats.removed;
        }
        Err(error) => eprintln!(
            "[alternative] synchronisation des montées impossible ({}): {}",
            trace_id, error
        ),
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpx_altimetrie::types::AltimetrieParams;

    fn points() -> Vec<RawPoint> {
        (0..=40)
            .map(|index| RawPoint {
                lat: 45.0,
                lon: 6.0 + index as f64 * 0.000_1,
                ele: 100.0,
            })
            .collect()
    }

    fn manual(id: u32, start_km: f64, end_km: f64, valide: bool) -> AltimetrieClimbEdit {
        AltimetrieClimbEdit {
            id,
            start_km,
            end_km,
            is_merged: false,
            is_separated: false,
            group_id: None,
            merged_parts: None,
            fallback: false,
            valide,
            origin_key: None,
        }
    }

    fn build(edits: &[AltimetrieClimbEdit], source: &str) -> AltimetrieFile {
        let points = points();
        pipeline::build_file(
            &points,
            &AltimetrieParams::default(),
            "trace-test",
            source,
            "2026-01-01T00:00:00Z",
            edits,
        )
        .expect("fichier synthétique")
    }

    #[test]
    fn copies_validation_and_bounds() {
        let main = build(&[manual(1, 0.05, 0.10, true)], "trace.gpx");
        let alt = build(&[manual(1, 0.05, 0.10, false)], "alternative.gpx");
        let points = points();

        let (next, stats) =
            sync_climbs(&main, &alt, &points, &points).expect("synchronisation");
        let next = next.expect("fichier modifié");
        assert_eq!(next.climbs.len(), 1);
        assert!(next.climbs[0].valide, "validation recopiée");
        assert!((next.climbs[0].start_km - main.climbs[0].start_km).abs() < 1e-6);
        assert!((next.climbs[0].end_km - main.climbs[0].end_km).abs() < 1e-6);
        assert_eq!(stats.updated, 1);

        // Idempotent : une seconde passe ne réécrit rien.
        let (again, _) =
            sync_climbs(&main, &next, &points, &points).expect("seconde passe");
        assert!(again.is_none(), "aucune modification à rejouer");
    }

    #[test]
    fn removes_tombstoned_climbs_and_frees_orphans() {
        let alt = build(
            &[manual(1, 0.05, 0.10, false), manual(2, 0.15, 0.20, false)],
            "alternative.gpx",
        );
        let removed_key = alt.climbs[1].origin_key.clone().expect("clé");

        let mut main = build(&[manual(1, 0.05, 0.10, false)], "trace.gpx");
        main.deleted_origin_keys = vec![removed_key];
        let points = points();

        let (next, stats) =
            sync_climbs(&main, &alt, &points, &points).expect("synchronisation");
        let next = next.expect("fichier modifié");
        assert_eq!(next.climbs.len(), 1, "la montée supprimée est retirée");
        assert_eq!(stats.removed, 1);

        // Sans tombstone, la montée inconnue devient propre (clé effacée).
        main.deleted_origin_keys.clear();
        let (next, _) =
            sync_climbs(&main, &alt, &points, &points).expect("synchronisation");
        let next = next.expect("fichier modifié");
        assert_eq!(next.climbs.len(), 2, "un orphelin est conservé");
        assert!(
            next.climbs
                .iter()
                .any(|climb| climb.origin_key.as_deref() == Some("")),
            "l'orphelin est détaché par une clé vide"
        );
    }

    #[test]
    fn merges_children_when_the_main_has_a_composite() {
        let alt = build(
            &[manual(1, 0.05, 0.10, false), manual(2, 0.15, 0.20, false)],
            "alternative.gpx",
        );
        let first = alt.climbs[0].origin_key.clone().expect("clé 1");
        let second = alt.climbs[1].origin_key.clone().expect("clé 2");

        let merged = AltimetrieClimbEdit {
            id: 9,
            start_km: 0.05,
            end_km: 0.20,
            is_merged: true,
            is_separated: false,
            group_id: None,
            merged_parts: Some(vec![
                AltimetrieMergedPartEdit {
                    start_km: 0.05,
                    end_km: 0.10,
                    origin_key: Some(first),
                },
                AltimetrieMergedPartEdit {
                    start_km: 0.15,
                    end_km: 0.20,
                    origin_key: Some(second),
                },
            ]),
            fallback: false,
            valide: true,
            origin_key: None,
        };
        let main = build(&[merged], "trace.gpx");
        assert!(main.climbs[0]
            .origin_key
            .as_deref()
            .is_some_and(|key| key.starts_with("clm:[")));
        let points = points();

        let (next, _) =
            sync_climbs(&main, &alt, &points, &points).expect("synchronisation");
        let next = next.expect("fichier modifié");
        assert_eq!(next.climbs.len(), 1, "les composants sont fusionnés");
        assert!(next.climbs[0].is_merged);
        assert_eq!(
            next.climbs[0].origin_key, main.climbs[0].origin_key,
            "la clé composite est recopiée"
        );
    }

    #[test]
    fn splits_a_composite_when_the_main_has_separate_climbs() {
        let main = build(
            &[manual(1, 0.05, 0.10, false), manual(2, 0.15, 0.20, false)],
            "trace.gpx",
        );
        let first = main.climbs[0].origin_key.clone().expect("clé 1");
        let second = main.climbs[1].origin_key.clone().expect("clé 2");

        let merged = AltimetrieClimbEdit {
            id: 9,
            start_km: 0.05,
            end_km: 0.20,
            is_merged: true,
            is_separated: false,
            group_id: None,
            merged_parts: Some(vec![
                AltimetrieMergedPartEdit {
                    start_km: 0.05,
                    end_km: 0.10,
                    origin_key: Some(first),
                },
                AltimetrieMergedPartEdit {
                    start_km: 0.15,
                    end_km: 0.20,
                    origin_key: Some(second),
                },
            ]),
            fallback: false,
            valide: false,
            origin_key: None,
        };
        let alt = build(&[merged], "alternative.gpx");
        let points = points();

        let (next, _) =
            sync_climbs(&main, &alt, &points, &points).expect("synchronisation");
        let next = next.expect("fichier modifié");
        assert_eq!(next.climbs.len(), 2, "le composite est séparé");
        assert!(next.climbs.iter().all(|climb| !climb.is_merged));
    }
}
