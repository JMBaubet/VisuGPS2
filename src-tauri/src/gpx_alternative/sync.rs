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
use crate::gpx_audit::pipeline::load_gpx_points;
use crate::gpx_multiride::detection as multiride_detection;
use crate::gpx_multiride::file as multiride_file;
use crate::gpx_multiride::identity as multiride_identity;
use crate::gpx_multiride::types::{
    segments_all_treated, MultirideArchive, MultiridePassage, MultiridePoint,
};
use crate::gpx_tunnels::commands::normalize_tunnels;
use crate::gpx_tunnels::elevation::{self, TraceAxis};
use crate::gpx_tunnels::file as tunnels_file;
use crate::gpx_tunnels::identity as tunnels_identity;
use crate::gpx_tunnels::pipeline as tunnels_pipeline;
use crate::gpx_tunnels::types::{Tunnel, TunnelFile};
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

/// Compteurs de la synchronisation des tunnels.
#[derive(Debug, Clone, Default)]
pub(crate) struct TunnelSyncStats {
    pub updated: u32,
    pub removed: u32,
}

/// Compteurs de la synchronisation Multiride.
#[derive(Debug, Clone, Default)]
pub(crate) struct MultirideSyncStats {
    pub updated: u32,
    pub removed: u32,
}

/// Coordonnées `(lat, lon)` des points bruts.
fn coords(points: &[RawPoint]) -> Vec<(f64, f64)> {
    points.iter().map(|point| (point.lat, point.lon)).collect()
}

/// Écart de distance sous lequel deux candidats sont considérés comme
/// superposés. Au-delà, c'est le plus proche qui gagne : la préférence ne doit
/// jamais écarter une projection exacte au profit d'un point voisin.
const PROJECTION_TIE_M: f64 = 0.25;

/// Kilomètre et distance de la trace les plus proches d'une coordonnée.
///
/// La coordonnée est projetée sur le **segment** encadrant, puis le kilomètre
/// est interpolé : une borne identique retrouve sa position exacte, sans être
/// ramenée au point échantillonné voisin.
///
/// `preferred_km` départage les traces qui repassent au même endroit (aller-
/// retour) : parmi les segments à égale distance, celui dont le kilomètre est le
/// plus proche de la borne actuelle de l'emprunt est retenu. Sans cela, une
/// borne de référence peut être projetée sur la copie du retour, à des dizaines
/// de mètres de kilométrage.
fn nearest_km(
    points: &[(f64, f64)],
    distances: &[f64],
    target: (f64, f64),
    preferred_km: Option<f64>,
) -> Option<(f64, f64)> {
    nearest_km_bounded(points, distances, target, preferred_km, None)
}

/// Projette une coordonnée en n'acceptant que les kilomètres **au moins
/// égaux** à `min_km`.
///
/// Utilisée par l'héritage des keyframes : une portion commune de la trace
/// progresse toujours le long de l'axe, même quand la trace repasse au même
/// endroit (aller-retour). La borne écarte les copies antérieures et garde la
/// projection monotone.
pub(crate) fn nearest_km_after(
    points: &[(f64, f64)],
    distances: &[f64],
    target: (f64, f64),
    preferred_km: Option<f64>,
    min_km: f64,
) -> Option<(f64, f64)> {
    nearest_km_bounded(points, distances, target, preferred_km, Some(min_km))
}

fn nearest_km_bounded(
    points: &[(f64, f64)],
    distances: &[f64],
    target: (f64, f64),
    preferred_km: Option<f64>,
    min_km: Option<f64>,
) -> Option<(f64, f64)> {
    if points.is_empty() || distances.len() != points.len() {
        return None;
    }
    if points.len() == 1 {
        if min_km.is_some_and(|min| distances[0] / 1000.0 + 1e-9 < min) {
            return None;
        }
        return Some((
            distances[0] / 1000.0,
            crate::import_gpx::haversine(target.0, target.1, points[0].0, points[0].1),
        ));
    }

    let meters_per_deg_lat = 110_540.0;
    let meters_per_deg_lon = 111_320.0 * target.0.to_radians().cos().abs().max(0.01);
    let mut best: Option<(f64, f64)> = None;
    let mut candidates: Vec<(f64, f64)> = Vec::new();
    let accepted = |km: f64| min_km.is_none_or(|min| km + 1e-9 >= min);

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
        let km = (distances[index] + t * (distances[index + 1] - distances[index])) / 1000.0;
        if accepted(km) && best.is_none_or(|(_, current)| distance < current) {
            best = Some((km, distance));
        }
        if accepted(km) && distance <= PROJECTION_TOLERANCE_M {
            candidates.push((distance, km));
        }
    }

    if candidates.is_empty() {
        return best;
    }
    let closest = candidates
        .iter()
        .map(|(distance, _)| *distance)
        .fold(f64::INFINITY, f64::min);

    match preferred_km {
        Some(preferred_km) => candidates
            .into_iter()
            .filter(|(distance, _)| *distance <= closest + PROJECTION_TIE_M)
            .min_by(|(distance_a, km_a), (distance_b, km_b)| {
                (km_a - preferred_km)
                    .abs()
                    .total_cmp(&(km_b - preferred_km).abs())
                    .then_with(|| distance_a.total_cmp(distance_b))
            })
            .map(|(distance, km)| (km, distance)),
        None => candidates
            .into_iter()
            .min_by(|(distance_a, _), (distance_b, _)| distance_a.total_cmp(distance_b))
            .map(|(distance, km)| (km, distance)),
    }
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
    project_km_preferring(
        source_coords,
        source_distances,
        target_coords,
        target_distances,
        km,
        None,
    )
}

/// Variante de `project_km` qui départage les copies superposées par la borne
/// actuelle de l'emprunt (aller-retour).
fn project_km_preferring(
    source_coords: &[(f64, f64)],
    source_distances: &[f64],
    target_coords: &[(f64, f64)],
    target_distances: &[f64],
    km: f64,
    preferred_km: Option<f64>,
) -> Option<f64> {
    let coordinate = crate::gpx_alternative::identity::interpolate_at_km(
        source_coords,
        source_distances,
        km,
    )?;
    let (target_km, distance) =
        nearest_km(target_coords, target_distances, coordinate, preferred_km)?;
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
        let validated_count = file.climbs.iter().filter(|climb| climb.valide).count() as u32;
        if let Err(error) = update_registry(&get_traces_path(mode_dir), |registry| {
            if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
                if let Some(meta) = entry.alternative.as_mut() {
                    meta.altimetrie_climb_count = Some(climb_count);
                    meta.altimetrie_validated_climb_count = Some(validated_count);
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

/// Coordonnées `(lat, lon)` d'une liste de points `[lon, lat]` (module Tunnels).
fn latlon_from_tunnel_points(points: &[[f64; 2]]) -> Vec<(f64, f64)> {
    points.iter().map(|point| (point[1], point[0])).collect()
}

/// Applique l'état des tunnels principaux à la liste alternative.
///
/// @returns La nouvelle liste si elle a changé, et les compteurs.
pub(crate) fn sync_tunnels(
    main: &TunnelFile,
    alt: &TunnelFile,
    main_coords: &[(f64, f64)],
    main_distances: &[f64],
    alt_coords: &[(f64, f64)],
    alt_distances: &[f64],
) -> (Option<Vec<Tunnel>>, TunnelSyncStats) {
    let main_map: HashMap<String, &Tunnel> = main
        .tunnels
        .iter()
        .filter_map(|tunnel| tunnel.origin_key.clone().map(|key| (key, tunnel)))
        .collect();
    let tombstones: HashSet<String> = main.deleted_origin_keys.iter().cloned().collect();
    let mut tunnels = alt.tunnels.clone();
    let mut changed = false;
    let mut removed = 0_u32;

    let mut kept: Vec<Tunnel> = Vec::new();
    for mut tunnel in tunnels.drain(..) {
        let Some(key) = tunnel.origin_key.clone() else {
            kept.push(tunnel);
            continue;
        };
        if key.is_empty() {
            // Orphelin déjà détaché.
            kept.push(tunnel);
            continue;
        }
        if let Some(main_tunnel) = main_map.get(&key) {
            if tunnel.valide != main_tunnel.valide {
                tunnel.valide = main_tunnel.valide;
                changed = true;
            }
            if tunnel.group_id != main_tunnel.group_id {
                tunnel.group_id = main_tunnel.group_id.clone();
                changed = true;
            }
            if main_tunnel.end_km > main_tunnel.start_km {
                if let (Some(start), Some(end)) = (
                    project_km(
                        main_coords,
                        main_distances,
                        alt_coords,
                        alt_distances,
                        main_tunnel.start_km,
                    ),
                    project_km(
                        main_coords,
                        main_distances,
                        alt_coords,
                        alt_distances,
                        main_tunnel.end_km,
                    ),
                ) {
                    if end > start
                        && ((tunnel.start_km - start).abs() > 1e-6
                            || (tunnel.end_km - end).abs() > 1e-6)
                    {
                        tunnel.start_km = start;
                        tunnel.end_km = end;
                        changed = true;
                    }
                }
            }
            kept.push(tunnel);
        } else if tombstones.contains(&key) {
            removed += 1;
            changed = true;
        } else {
            // Orphelin : détaché, donc éditable dans l'alternative.
            tunnel.origin_key = Some(String::new());
            changed = true;
            kept.push(tunnel);
        }
    }
    tunnels = kept;

    // Un groupe qui tombe sous deux membres n'est plus une fusion.
    let mut counts: HashMap<String, usize> = HashMap::new();
    for tunnel in &tunnels {
        if let Some(group) = &tunnel.group_id {
            *counts.entry(group.clone()).or_insert(0) += 1;
        }
    }
    for tunnel in &mut tunnels {
        if let Some(group) = tunnel.group_id.as_deref() {
            if counts.get(group).copied().unwrap_or(0) < 2 {
                tunnel.group_id = None;
                changed = true;
            }
        }
    }

    if !changed {
        return (None, TunnelSyncStats::default());
    }
    let updated = tunnels.len().min(u32::MAX as usize) as u32;
    (Some(tunnels), TunnelSyncStats { updated, removed })
}

/// Synchronise les tunnels de la principale vers l'alternative.
///
/// Recopie validations, groupes et bornes, puis **rejoue le lissage
/// d'altitude** sur le GPX alternatif et régénère son analyse altimétrique.
pub(crate) fn push_tunnels(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<TunnelSyncStats, String> {
    let alt_path = tunnels_file::file_path_variant(mode_dir, trace_id, Some("alternative"));
    if !alt_path.exists() {
        return Ok(TunnelSyncStats::default());
    }
    let Some(main_file) =
        tunnels_file::load_file(&tunnels_file::file_path(mode_dir, trace_id), trace_id)
    else {
        return Ok(TunnelSyncStats::default());
    };
    let Some(alt_file) = tunnels_file::load_file(&alt_path, trace_id) else {
        return Ok(TunnelSyncStats::default());
    };

    let main_gpx = variant_gpx_path(mode_dir, trace_id, None)?;
    let alt_gpx = variant_gpx_path(mode_dir, trace_id, Some("alternative"))?;
    if !main_gpx.exists() || !alt_gpx.exists() {
        return Ok(TunnelSyncStats::default());
    }
    let main_points = tunnels_pipeline::load_points(&main_gpx)?;
    let alt_points = tunnels_pipeline::load_points(&alt_gpx)?;

    let mut main_file = main_file;
    let mut alt_file = alt_file;
    tunnels_identity::backfill_file(&mut main_file, &main_points);
    tunnels_identity::backfill_file(&mut alt_file, &alt_points);

    let main_coords = latlon_from_tunnel_points(&main_points);
    let alt_coords = latlon_from_tunnel_points(&alt_points);
    let main_distances = crate::gpx_alternative::identity::distances_2d(&main_coords);
    let alt_distances = crate::gpx_alternative::identity::distances_2d(&alt_coords);

    let (next, stats) = sync_tunnels(
        &main_file,
        &alt_file,
        &main_coords,
        &main_distances,
        &alt_coords,
        &alt_distances,
    );
    let Some(tunnels) = next else {
        return Ok(TunnelSyncStats::default());
    };

    let total_km = alt_distances.last().copied().unwrap_or(0.0) / 1000.0;
    let tunnels = normalize_tunnels(tunnels, total_km)?;
    let axis = TraceAxis::build(load_gpx_points(&alt_gpx)?);
    let outcome = elevation::recompute(&axis, &alt_file.elevation_backups, &tunnels)?;

    let wrote_gpx = elevation::write_gpx_elevations_variant(
        mode_dir,
        trace_id,
        &alt_gpx,
        &outcome.updates,
        Some("alternative"),
    )?;

    let file = TunnelFile {
        version: alt_file.version,
        trace_id: trace_id.to_string(),
        detected_at: alt_file.detected_at.clone(),
        updated_at: iso_now(),
        pbf_files: alt_file.pbf_files.clone(),
        params: alt_file.params.clone(),
        tunnels,
        elevation_backups: outcome.backups,
        deleted_origin_keys: alt_file.deleted_origin_keys.clone(),
    };
    if let Err(error) = tunnels_file::save_file(&alt_path, &file) {
        if wrote_gpx {
            let reverse: std::collections::BTreeMap<usize, Option<f64>> = outcome
                .updates
                .keys()
                .map(|index| (*index, axis.points[*index].ele))
                .collect();
            if let Err(rollback) = elevation::write_gpx_elevations_variant(
                mode_dir,
                trace_id,
                &alt_gpx,
                &reverse,
                Some("alternative"),
            ) {
                eprintln!(
                    "[alternative] rétablissement du GPX alternatif après échec impossible : {}",
                    rollback
                );
            }
        }
        return Err(error);
    }

    let count = crate::gpx_tunnels::types::group_count(&file.tunnels);
    let validated = crate::gpx_tunnels::types::validated_group_count(&file.tunnels);
    if let Err(error) = update_registry(&get_traces_path(mode_dir), |registry| {
        if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
            if let Some(meta) = entry.alternative.as_mut() {
                meta.tunnels_count = Some(count);
                meta.tunnels_validated_count = Some(validated);
            }
        }
        Ok(())
    }) {
        eprintln!(
            "[alternative] compteur de tunnels alternatifs non mis à jour ({}): {}",
            trace_id, error
        );
    }

    if wrote_gpx {
        // Le lissage d'altitude change le GPX : l'analyse altimétrique
        // alternative doit être régénérée (validations reposées), puis les
        // montées héritées réappliquées.
        let params = altimetrie_file::load_file(
            &altimetrie_file::file_path_variant(mode_dir, trace_id, Some("alternative")),
            trace_id,
        )
        .map(|file| file.params)
        .unwrap_or_default();
        crate::gpx_altimetrie::commands::generate_status_variant(
            mode_dir,
            trace_id,
            &alt_gpx,
            "alternative.gpx",
            params,
            Some("alternative"),
        );
        push_climbs_best_effort(mode_dir, trace_id);
    }

    println!(
        "[alternative] tunnels synchronisés trace={} ({} conservés, {} supprimés)",
        trace_id, stats.updated, stats.removed
    );
    Ok(stats)
}

/// Synchronise les tunnels, en absorbant les erreurs.
pub(crate) fn push_tunnels_best_effort(mode_dir: &Path, trace_id: &str) {
    if let Err(error) = push_tunnels(mode_dir, trace_id) {
        eprintln!(
            "[alternative] synchronisation des tunnels impossible ({}): {}",
            trace_id, error
        );
    }
}

/// Regroupe des emprunts par numéro de segment.
fn multiride_groups(
    passages: &[MultiridePassage],
) -> std::collections::BTreeMap<usize, Vec<MultiridePassage>> {
    let mut groups: std::collections::BTreeMap<usize, Vec<MultiridePassage>> =
        std::collections::BTreeMap::new();
    for passage in passages {
        groups.entry(passage.segment).or_default().push(passage.clone());
    }
    groups
}

/// Clé d'un segment à partir de ses emprunts.
fn multiride_group_key(group: &[MultiridePassage]) -> Option<String> {
    multiride_identity::segment_key_from_bounds(group)
}

/// Axe d'une trace Multiride : géométrie dédoublonnée, métrique de détection et
/// provenance de chaque point conservé.
///
/// `kmEntree` / `kmSortie` sont produits par le pipeline Multiride, qui cumule
/// les distances dans une projection équirectangulaire locale centrée sur le
/// premier point. Projeter ces bornes avec une autre métrique (haversine)
/// introduit un écart proportionnel à la distance — quelques dizaines de mètres
/// sur une trace de 30 km — et fait atterrir la borne sur le mauvais point.
struct MultirideAxis {
    /// Coordonnées des points **conservés** (dédoublonnage du pipeline).
    coords: Vec<(f64, f64)>,
    /// Distance cumulée de chaque point conservé (m), dans la métrique locale.
    distances: Vec<f64>,
    /// Index (0-based) du point brut d'origine de chaque point conservé.
    raw_index: Vec<usize>,
}

fn multiride_axis(points: &[MultiridePoint]) -> Option<MultirideAxis> {
    let geom = crate::gpx_multiride::projection::build_geometry(points).ok()?;
    Some(MultirideAxis {
        coords: geom
            .raw_index
            .iter()
            .map(|index| (points[*index].lat, points[*index].lon))
            .collect(),
        distances: geom.cum,
        raw_index: geom.raw_index,
    })
}

/// Numéro de `<trkpt>` (1-based) **précédant** un kilomètre le long de la trace.
///
/// Même convention que la détection : la borne kilométrique peut tomber entre
/// deux points, le point associé est celui qui la précède. Prendre le point le
/// plus proche raccourcirait l'emprunt de part et d'autre.
fn raw_point_at_km(axis: &MultirideAxis, km: f64) -> Option<usize> {
    if axis.distances.is_empty() {
        return None;
    }
    let target = km * 1000.0;
    let index = axis
        .distances
        .partition_point(|distance| *distance <= target)
        .saturating_sub(1);
    Some(axis.raw_index[index] + 1)
}

/// Projette les bornes d'un emprunt principal sur un emprunt alternatif.
fn apply_multiride_bounds(
    passage: &mut MultiridePassage,
    main: &MultiridePassage,
    source: (&[(f64, f64)], &[f64]),
    target: &MultirideAxis,
) -> bool {
    let Some(start_km) = project_km_preferring(
        source.0,
        source.1,
        &target.coords,
        &target.distances,
        main.km_entree,
        Some(passage.km_entree),
    ) else {
        return false;
    };
    let Some(end_km) = project_km_preferring(
        source.0,
        source.1,
        &target.coords,
        &target.distances,
        main.km_sortie,
        Some(passage.km_sortie),
    ) else {
        return false;
    };
    if end_km <= start_km {
        return false;
    }
    let Some(start_index) = raw_point_at_km(target, start_km) else {
        return false;
    };
    let Some(end_index) = raw_point_at_km(target, end_km) else {
        return false;
    };
    if end_index <= start_index {
        return false;
    }
    let Some(start_coord) = crate::gpx_alternative::identity::interpolate_at_km(
        &target.coords,
        &target.distances,
        start_km,
    ) else {
        return false;
    };
    let Some(end_coord) = crate::gpx_alternative::identity::interpolate_at_km(
        &target.coords,
        &target.distances,
        end_km,
    ) else {
        return false;
    };
    let changed = passage.point_entree != start_index
        || passage.point_sortie != end_index
        || (passage.km_entree - start_km).abs() > 1e-6
        || (passage.km_sortie - end_km).abs() > 1e-6
        || (passage.entree.lat - start_coord.0).abs() > 1e-9
        || (passage.entree.lon - start_coord.1).abs() > 1e-9
        || (passage.sortie.lat - end_coord.0).abs() > 1e-9
        || (passage.sortie.lon - end_coord.1).abs() > 1e-9;
    if changed {
        passage.point_entree = start_index;
        passage.point_sortie = end_index;
        passage.km_entree = start_km;
        passage.km_sortie = end_km;
        passage.longueur_km = end_km - start_km;
        passage.entree = crate::gpx_multiride::types::MultirideLatLon {
            lat: start_coord.0,
            lon: start_coord.1,
        };
        passage.sortie = crate::gpx_multiride::types::MultirideLatLon {
            lat: end_coord.0,
            lon: end_coord.1,
        };
    }
    changed
}

/// Applique l'état des segments principaux à l'analyse Multiride alternative.
pub(crate) fn sync_multiride(
    main: &MultirideArchive,
    alt: &MultirideArchive,
    main_points: &[MultiridePoint],
    alt_points: &[MultiridePoint],
) -> (Option<Vec<MultiridePassage>>, MultirideSyncStats) {
    let Some(main_axis) = multiride_axis(main_points) else {
        return (None, MultirideSyncStats::default());
    };
    let Some(alt_axis) = multiride_axis(alt_points) else {
        return (None, MultirideSyncStats::default());
    };

    let main_groups = multiride_groups(&main.passages);
    let main_keys: HashSet<String> =
        main_groups.values().filter_map(|group| multiride_group_key(group)).collect();

    let mut groups: Vec<Vec<MultiridePassage>> =
        multiride_groups(&alt.passages).into_values().collect();

    // 1. Séparations : un composite alt dont les composants existent dans la
    //    principale redevient les segments d'avant fusion.
    let mut split: Vec<Vec<MultiridePassage>> = Vec::new();
    for group in groups.drain(..) {
        let key = multiride_group_key(&group).unwrap_or_default();
        if !key.is_empty() && !main_keys.contains(&key) {
            if let Some(snapshot) = group.iter().find_map(|passage| passage.avant_fusion.clone())
            {
                let children = multiride_groups(&snapshot);
                let child_keys: Vec<String> =
                    children.values().filter_map(|child| multiride_group_key(child)).collect();
                if child_keys.len() == children.len()
                    && child_keys.iter().all(|child| main_keys.contains(child))
                {
                    split.extend(children.into_values());
                    continue;
                }
            }
        }
        split.push(group);
    }
    groups = split;

    // 2. Fusions : un composite principal absent de l'alternative, dont les
    //    composants y figurent, fusionne ces segments.
    let candidates: Vec<(String, Vec<String>)> = main_groups
        .values()
        .filter_map(|group| {
            let key = multiride_group_key(group)?;
            if !key.starts_with("mrm:") {
                return None;
            }
            let snapshot = group
                .iter()
                .find_map(|passage| passage.avant_fusion.clone())?;
            let children = multiride_groups(&snapshot);
            let child_keys: Vec<String> = children
                .values()
                .filter_map(|child| multiride_group_key(child))
                .collect();
            if child_keys.len() != children.len() {
                return None;
            }
            Some((key, child_keys))
        })
        .collect();

    for (merged_key, child_keys) in candidates {
        let current_keys: HashSet<String> =
            groups.iter().filter_map(|group| multiride_group_key(group)).collect();
        if !child_keys.iter().all(|child| current_keys.contains(child)) {
            continue;
        }
        let mut members: Vec<MultiridePassage> = Vec::new();
        for child in &child_keys {
            if let Some(index) = groups
                .iter()
                .position(|group| multiride_group_key(group).as_deref() == Some(child))
            {
                members.extend(groups.remove(index));
            }
        }
        if members.len() < 2 {
            continue;
        }
        members.sort_by(|a, b| a.km_entree.total_cmp(&b.km_entree));
        let segment = members.iter().map(|passage| passage.segment).min().unwrap_or(1);
        let valide = members.iter().any(|passage| passage.valide);
        let faux_positif = members.iter().any(|passage| passage.faux_positif);
        let snapshot = members.clone();
        let mut merged = Vec::new();
        for (index, mut passage) in members.into_iter().enumerate() {
            passage.segment = segment;
            passage.passage = index + 1;
            passage.fusionne = true;
            passage.valide = valide;
            passage.faux_positif = faux_positif;
            passage.bornes_avant = None;
            passage.avant_fusion = Some(snapshot.clone());
            passage.segment_key = Some(merged_key.clone());
            merged.push(passage);
        }
        groups.push(merged);
    }

    // 3. Éléments 1:1, orphelins.
    for group in &mut groups {
        let Some(key) = multiride_group_key(group) else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        let Some(main_group) = main_groups
            .values()
            .find(|candidate| multiride_group_key(candidate).as_deref() == Some(key.as_str()))
        else {
            // Orphelin : détaché, donc éditable.
            for passage in group.iter_mut() {
                passage.origin_key = Some(String::new());
                passage.segment_key = Some(String::new());
            }
            continue;
        };

        let valide = main_group.iter().any(|passage| passage.valide);
        let faux_positif = main_group.iter().any(|passage| passage.faux_positif);
        let fusionne = main_group.iter().any(|passage| passage.fusionne);
        let main_by_key: HashMap<&str, &MultiridePassage> = main_group
            .iter()
            .filter_map(|passage| passage.origin_key.as_deref().map(|k| (k, passage)))
            .collect();

        for passage in group.iter_mut() {
            if passage.valide != valide {
                passage.valide = valide;
            }
            if passage.faux_positif != faux_positif {
                passage.faux_positif = faux_positif;
            }
            if passage.fusionne != fusionne {
                passage.fusionne = fusionne;
            }
            if let Some(main_passage) = passage
                .origin_key
                .as_deref()
                .and_then(|key| main_by_key.get(key))
            {
                apply_multiride_bounds(
                    passage,
                    main_passage,
                    (main_axis.coords.as_slice(), main_axis.distances.as_slice()),
                    &alt_axis,
                );
            }
        }
    }

    // 4. Renumérotation canonique des segments et des emprunts.
    groups.sort_by(|a, b| {
        let a_km = a
            .iter()
            .map(|passage| passage.km_entree)
            .fold(f64::INFINITY, f64::min);
        let b_km = b
            .iter()
            .map(|passage| passage.km_entree)
            .fold(f64::INFINITY, f64::min);
        a_km.total_cmp(&b_km)
    });
    for (segment_index, group) in groups.iter_mut().enumerate() {
        group.sort_by(|a, b| a.km_entree.total_cmp(&b.km_entree));
        for (passage_index, passage) in group.iter_mut().enumerate() {
            passage.segment = segment_index + 1;
            passage.passage = passage_index + 1;
        }
    }
    let passages: Vec<MultiridePassage> = groups.into_iter().flatten().collect();

    if passages == alt.passages {
        return (None, MultirideSyncStats::default());
    }
    let updated = passages.len().min(u32::MAX as usize) as u32;
    (Some(passages), MultirideSyncStats { updated, removed: 0 })
}

/// Synchronise les segments Multiride de la principale vers l'alternative.
pub(crate) fn push_multiride(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<MultirideSyncStats, String> {
    let alt_path = multiride_file::file_path_variant(mode_dir, trace_id, Some("alternative"));
    if !alt_path.exists() {
        return Ok(MultirideSyncStats::default());
    }
    let Some(main_archive) =
        multiride_file::load_file(&multiride_file::file_path(mode_dir, trace_id), trace_id)
    else {
        return Ok(MultirideSyncStats::default());
    };
    let Some(mut alt_archive) = multiride_file::load_file(&alt_path, trace_id) else {
        return Ok(MultirideSyncStats::default());
    };

    let main_gpx = variant_gpx_path(mode_dir, trace_id, None)?;
    let alt_gpx = variant_gpx_path(mode_dir, trace_id, Some("alternative"))?;
    if !main_gpx.exists() || !alt_gpx.exists() {
        return Ok(MultirideSyncStats::default());
    }
    let main_points = multiride_detection::load_points(&main_gpx)?;
    let alt_points = multiride_detection::load_points(&alt_gpx)?;

    let mut main_archive = main_archive;
    multiride_identity::assign_keys(&mut main_archive, &main_points);
    multiride_identity::assign_keys(&mut alt_archive, &alt_points);

    let (next, stats) = sync_multiride(&main_archive, &alt_archive, &main_points, &alt_points);
    let unchanged = next.is_none();
    let passages = match next {
        Some(passages) => passages,
        None => alt_archive.passages.clone(),
    };
    let complete = segments_all_treated(&passages);
    // Même règle que les gestes de la vue : une détection dont tous les
    // segments ont un verdict est validée, y compris par héritage.
    let desired_valide = !passages.is_empty() && complete;
    if unchanged && alt_archive.valide == desired_valide {
        // Rien à réécrire : seule la méta du registre peut rester à aligner.
        let status = alt_archive.status().to_string();
        if let Err(error) = update_registry(&get_traces_path(mode_dir), |registry| {
            if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
                if let Some(meta) = entry.alternative.as_mut() {
                    if meta.multiride_status.as_deref() != Some(status.as_str()) {
                        meta.multiride_status = Some(status.clone());
                    }
                    if meta.multiride_complete != Some(complete) {
                        meta.multiride_complete = Some(complete);
                    }
                }
            }
            Ok(())
        }) {
            eprintln!(
                "[alternative] statut Multiride non aligné ({}): {}",
                trace_id, error
            );
        }
        return Ok(stats);
    }

    let file = MultirideArchive {
        updated_at: iso_now(),
        valide: desired_valide,
        passages,
        ..alt_archive
    };
    let status = file.status().to_string();
    multiride_file::save_file(&alt_path, &file)?;
    if let Err(error) = update_registry(&get_traces_path(mode_dir), |registry| {
        if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
            if let Some(meta) = entry.alternative.as_mut() {
                meta.multiride_status = Some(status.clone());
                meta.multiride_complete = Some(complete);
            }
        }
        Ok(())
    }) {
        eprintln!(
            "[alternative] statut Multiride non mis à jour ({}): {}",
            trace_id, error
        );
    }
    println!(
        "[alternative] multiride synchronisé trace={} ({} emprunts)",
        trace_id, stats.updated
    );
    Ok(stats)
}

/// Synchronise le Multiride, en absorbant les erreurs.
pub(crate) fn push_multiride_best_effort(mode_dir: &Path, trace_id: &str) {
    if let Err(error) = push_multiride(mode_dir, trace_id) {
        eprintln!(
            "[alternative] synchronisation du multiride impossible ({}): {}",
            trace_id, error
        );
    }
}

/// Synchronise tous les éléments hérités (montées pour l'instant).
pub(crate) fn push_all(mode_dir: &Path, trace_id: &str) -> SyncReport {
    let mut report = SyncReport::default();
    // Les tunnels d'abord : leur lissage régénère l'altimétrie alternative,
    // que la synchronisation des montées réapplique ensuite.
    match push_tunnels(mode_dir, trace_id) {
        Ok(stats) => {
            report.tunnels_updated = stats.updated;
            report.tunnels_removed = stats.removed;
        }
        Err(error) => eprintln!(
            "[alternative] synchronisation des tunnels impossible ({}): {}",
            trace_id, error
        ),
    }
    match push_multiride(mode_dir, trace_id) {
        Ok(stats) => {
            report.multiride_updated = stats.updated;
            report.multiride_removed = stats.removed;
        }
        Err(error) => eprintln!(
            "[alternative] synchronisation du multiride impossible ({}): {}",
            trace_id, error
        ),
    }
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
    fn applies_bounds_modified_before_alternative_creation() {
        // La principale a été modifiée avant la création : sa clé d'origine est
        // conservée, l'alternative détecte l'emplacement d'origine. La
        // synchronisation doit appliquer les bornes courantes de la principale.
        let main = build(&[manual(1, 0.05, 0.10, true)], "trace.gpx");
        let key = main.climbs[0].origin_key.clone().expect("clé d'origine");
        let mut alt = build(&[manual(1, 0.07, 0.12, false)], "alternative.gpx");
        alt.climbs[0].origin_key = Some(key);
        let points = points();

        let (next, _) =
            sync_climbs(&main, &alt, &points, &points).expect("synchronisation");
        let next = next.expect("fichier modifié");
        assert!(next.climbs[0].valide);
        assert!((next.climbs[0].start_km - 0.05).abs() < 1e-6);
        assert!((next.climbs[0].end_km - 0.10).abs() < 1e-6);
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

#[cfg(test)]
mod tunnel_tests {
    use super::*;
    use crate::gpx_tunnels::types::{TunnelFile, TunnelParams};

    fn coords() -> Vec<(f64, f64)> {
        (0..=40)
            .map(|index| (45.0, 6.0 + index as f64 * 0.000_1))
            .collect()
    }

    fn tunnel(
        id: &str,
        start_km: f64,
        end_km: f64,
        group: Option<&str>,
        valide: bool,
        key: Option<&str>,
    ) -> Tunnel {
        Tunnel {
            id: id.to_string(),
            way_id: None,
            way_ids: Vec::new(),
            name: None,
            highway: None,
            tunnel_type: None,
            start_km,
            end_km,
            length_m: (end_km - start_km) * 1000.0,
            detection_method: "manual".to_string(),
            max_distance_m: None,
            max_angle_diff_deg: None,
            group_id: group.map(str::to_string),
            valide,
            origin_key: key.map(str::to_string),
        }
    }

    fn file(tunnels: Vec<Tunnel>, tombstones: Vec<&str>) -> TunnelFile {
        TunnelFile {
            version: 1,
            trace_id: "trace-test".to_string(),
            detected_at: None,
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            pbf_files: Vec::new(),
            params: TunnelParams::default(),
            tunnels,
            elevation_backups: Vec::new(),
            deleted_origin_keys: tombstones.into_iter().map(str::to_string).collect(),
        }
    }

    #[test]
    fn copies_validation_group_and_bounds() {
        let main = file(
            vec![
                tunnel("a", 0.05, 0.10, Some("g"), true, Some("tn:a")),
                tunnel("b", 0.12, 0.18, Some("g"), true, Some("tn:b")),
            ],
            Vec::new(),
        );
        let alt = file(
            vec![
                tunnel("a", 0.06, 0.11, None, false, Some("tn:a")),
                tunnel("b", 0.13, 0.19, None, false, Some("tn:b")),
            ],
            Vec::new(),
        );
        let coords = coords();
        let distances = crate::gpx_alternative::identity::distances_2d(&coords);

        let (next, stats) = sync_tunnels(&main, &alt, &coords, &distances, &coords, &distances);
        let tunnels = next.expect("liste modifiée");
        assert_eq!(stats.updated, 2);
        assert!(tunnels.iter().all(|tunnel| tunnel.valide));
        assert!(tunnels
            .iter()
            .all(|tunnel| tunnel.group_id.as_deref() == Some("g")));
        assert!((tunnels[0].start_km - 0.05).abs() < 1e-6);
        assert!((tunnels[0].end_km - 0.10).abs() < 1e-6);

        // Idempotent.
        let alt = file(tunnels, Vec::new());
        let (again, _) = sync_tunnels(&main, &alt, &coords, &distances, &coords, &distances);
        assert!(again.is_none());
    }

    #[test]
    fn removes_tombstoned_and_detaches_orphans() {
        let main = file(
            vec![tunnel("a", 0.05, 0.10, None, false, Some("tn:a"))],
            vec!["tn:gone"],
        );
        let alt = file(
            vec![
                tunnel("a", 0.05, 0.10, None, false, Some("tn:a")),
                tunnel("gone", 0.12, 0.16, None, false, Some("tn:gone")),
                tunnel("own", 0.18, 0.22, None, false, Some("tn:orphan")),
            ],
            Vec::new(),
        );
        let coords = coords();
        let distances = crate::gpx_alternative::identity::distances_2d(&coords);

        let (next, stats) = sync_tunnels(&main, &alt, &coords, &distances, &coords, &distances);
        let tunnels = next.expect("liste modifiée");
        assert_eq!(stats.removed, 1);
        assert_eq!(tunnels.len(), 2, "le tunnel supprimé est retiré");
        assert!(tunnels
            .iter()
            .any(|tunnel| tunnel.origin_key.as_deref() == Some("")));
    }
}

#[cfg(test)]
mod multiride_tests {
    use super::*;
    use crate::gpx_multiride::types::{
        MultirideArchive, MultirideLatLon, MultiridePassage, MultiridePoint, MultirideSens,
    };

    fn points() -> Vec<MultiridePoint> {
        (0..=40)
            .map(|index| MultiridePoint {
                lat: 45.0,
                lon: 6.0 + index as f64 * 0.000_1,
            })
            .collect()
    }

    fn distances(points: &[MultiridePoint]) -> Vec<f64> {
        // Les archives réelles portent les distances de la projection locale
        // Multiride, pas une distance haversine.
        multiride_axis(points)
            .expect("axe Multiride")
            .distances
    }

    fn passage(
        points: &[MultiridePoint],
        distances: &[f64],
        segment: usize,
        passage: usize,
        sens: MultirideSens,
        entry: usize,
        exit: usize,
        origin_key: &str,
        segment_key: &str,
        valide: bool,
    ) -> MultiridePassage {
        let start = points[entry - 1];
        let end = points[exit - 1];
        MultiridePassage {
            segment,
            passage,
            sens,
            faux_positif: false,
            point_entree: entry,
            point_sortie: exit,
            km_entree: distances[entry - 1] / 1000.0,
            km_sortie: distances[exit - 1] / 1000.0,
            longueur_km: (distances[exit - 1] - distances[entry - 1]) / 1000.0,
            fusionne: false,
            valide,
            avant_fusion: None,
            bornes_avant: None,
            entree: MultirideLatLon {
                lat: start.lat,
                lon: start.lon,
            },
            sortie: MultirideLatLon { lat: end.lat, lon: end.lon },
            origin_key: Some(origin_key.to_string()),
            segment_key: Some(segment_key.to_string()),
        }
    }

    fn archive(passages: Vec<MultiridePassage>) -> MultirideArchive {
        MultirideArchive {
            version: 1,
            trace_id: "trace-test".to_string(),
            source: "trace.gpx".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            valide: false,
            params: crate::gpx_multiride::commands::default_multiride_params(),
            trace_point_count: 41,
            trace_length_km: 0.3,
            pas_plafonne: false,
            passages,
        }
    }

    #[test]
    fn copies_verdicts_and_bounds() {
        let points = points();
        let distances = distances(&points);
        let main = archive(vec![passage(
            &points,
            &distances,
            1,
            1,
            MultirideSens::Reference,
            5,
            15,
            "mp:a",
            "mr:s",
            true,
        )]);
        let alt = archive(vec![passage(
            &points,
            &distances,
            1,
            1,
            MultirideSens::Reference,
            7,
            17,
            "mp:a",
            "mr:s",
            false,
        )]);

        let (next, stats) = sync_multiride(&main, &alt, &points, &points);
        let passages = next.expect("passages modifiés");
        assert_eq!(stats.updated, 1);
        assert!(passages[0].valide);
        assert_eq!(passages[0].km_entree, main.passages[0].km_entree);
        assert_eq!(passages[0].km_sortie, main.passages[0].km_sortie);
        assert_eq!(passages[0].point_entree, 5);

        let alt = archive(passages);
        let (again, _) = sync_multiride(&main, &alt, &points, &points);
        assert!(again.is_none(), "synchronisation idempotente");
    }

    #[test]
    fn merges_children_into_the_main_composite() {
        let points = points();
        let distances = distances(&points);
        let first = passage(
            &points, &distances, 1, 1, MultirideSens::Reference, 5, 10, "mp:a", "mr:a", false,
        );
        let second = passage(
            &points, &distances, 2, 1, MultirideSens::Reference, 15, 20, "mp:b", "mr:b", false,
        );
        let alt = archive(vec![first.clone(), second.clone()]);

        let mut merged_first = first.clone();
        merged_first.segment = 1;
        merged_first.fusionne = true;
        merged_first.valide = true;
        merged_first.segment_key = Some("mrm:merged".to_string());
        merged_first.avant_fusion = Some(vec![first, second]);
        let mut merged_second = merged_first.clone();
        merged_second.passage = 2;
        let main = archive(vec![merged_first, merged_second]);

        let (next, _) = sync_multiride(&main, &alt, &points, &points);
        let passages = next.expect("passages modifiés");
        assert_eq!(passages.len(), 2);
        assert!(passages.iter().all(|p| p.segment == 1));
        assert!(passages.iter().all(|p| p.fusionne));
        assert!(passages.iter().all(|p| p.valide));
        assert!(passages
            .iter()
            .all(|p| p.segment_key.as_deref() == Some("mrm:merged")));
    }

    #[test]
    fn splits_a_composite_when_the_main_has_separate_segments() {
        let points = points();
        let distances = distances(&points);
        let first = passage(
            &points, &distances, 1, 1, MultirideSens::Reference, 5, 10, "mp:a", "mr:a", false,
        );
        let second = passage(
            &points, &distances, 2, 1, MultirideSens::Reference, 15, 20, "mp:b", "mr:b", false,
        );
        let main = archive(vec![first.clone(), second.clone()]);

        let mut merged_first = first.clone();
        merged_first.fusionne = true;
        merged_first.segment_key = Some("mrm:merged".to_string());
        merged_first.avant_fusion = Some(vec![first, second]);
        let mut merged_second = merged_first.clone();
        merged_second.passage = 2;
        let alt = archive(vec![merged_first, merged_second]);

        let (next, _) = sync_multiride(&main, &alt, &points, &points);
        let passages = next.expect("passages modifiés");
        assert_eq!(passages.len(), 2);
        assert!(passages.iter().all(|p| !p.fusionne));
        let keys: Vec<&str> = passages
            .iter()
            .filter_map(|p| p.segment_key.as_deref())
            .collect();
        assert!(keys.contains(&"mr:a"));
        assert!(keys.contains(&"mr:b"));
    }

    #[test]
    fn multiride_axis_uses_the_local_metric() {
        // La projection locale Multiride ne cumule pas les distances comme une
        // haversine : projeter des bornes avec une autre métrique les décale.
        let points: Vec<MultiridePoint> = (0..3000)
            .map(|index| MultiridePoint {
                lat: 43.7 + index as f64 * 0.000_01,
                lon: 7.28,
            })
            .collect();
        let axis = multiride_axis(&points).expect("axe");
        assert_eq!(axis.coords.len(), axis.distances.len());

        let coords: Vec<(f64, f64)> =
            points.iter().map(|point| (point.lat, point.lon)).collect();
        let haversine = crate::gpx_alternative::identity::distances_2d(&coords);
        let local_total = axis.distances.last().copied().expect("distance locale");
        let haversine_total = haversine.last().copied().expect("distance haversine");
        assert!(
            local_total < haversine_total * 0.995,
            "les deux métriques doivent diverger nettement sur cette trace"
        );
    }

    #[test]
    fn projection_keeps_bounds_when_the_traces_are_identical() {
        // Trace longue nord-sud : la métrique locale diffère de la haversine
        // de plusieurs mètres à cette distance. Une projection haversine
        // décalerait les bornes de plusieurs points.
        let points: Vec<MultiridePoint> = (0..3000)
            .map(|index| MultiridePoint {
                lat: 43.7 + index as f64 * 0.000_01,
                lon: 7.28,
            })
            .collect();
        let distances = multiride_axis(&points).expect("axe").distances;
        let main = archive(vec![passage(
            &points,
            &distances,
            1,
            1,
            MultirideSens::Reference,
            2010,
            2510,
            "mp:a",
            "mr:a",
            false,
        )]);
        let alt = main.clone();

        let (next, _) = sync_multiride(&main, &alt, &points, &points);
        assert!(
            next.is_none(),
            "des bornes identiques ne doivent pas bouger"
        );
    }

    #[test]
    fn projection_prefers_the_matching_copy_of_an_out_and_back() {
        // Aller-retour sur la même ligne : chaque coordonnée existe deux fois
        // dans la trace. La borne d'un emprunt du retour doit rester sur la
        // copie du retour, pas être ramenée sur l'aller.
        let mut points: Vec<MultiridePoint> = (0..100)
            .map(|index| MultiridePoint {
                lat: 43.7 + index as f64 * 0.000_05,
                lon: 7.28,
            })
            .collect();
        points.extend((0..100).rev().map(|index| MultiridePoint {
            lat: 43.7 + index as f64 * 0.000_05,
            lon: 7.28,
        }));
        let distances = multiride_axis(&points).expect("axe").distances;
        let main = archive(vec![passage(
            &points,
            &distances,
            1,
            1,
            MultirideSens::Retour,
            150,
            120,
            "mp:retour",
            "mr:retour",
            false,
        )]);
        let alt = main.clone();

        let (next, _) = sync_multiride(&main, &alt, &points, &points);
        assert!(
            next.is_none(),
            "les bornes du retour ne doivent pas glisser sur l'aller"
        );
    }

    #[test]
    fn detaches_orphan_segments() {
        let points = points();
        let distances = distances(&points);
        let main = archive(vec![passage(
            &points, &distances, 1, 1, MultirideSens::Reference, 5, 10, "mp:a", "mr:a", false,
        )]);
        let alt = archive(vec![
            passage(
                &points, &distances, 1, 1, MultirideSens::Reference, 5, 10, "mp:a", "mr:a", false,
            ),
            passage(
                &points, &distances, 2, 1, MultirideSens::Reference, 15, 20, "mp:x", "mr:x", false,
            ),
        ]);

        let (next, _) = sync_multiride(&main, &alt, &points, &points);
        let passages = next.expect("passages modifiés");
        let orphan = passages
            .iter()
            .find(|p| p.segment == 2)
            .expect("segment orphelin");
        assert_eq!(orphan.segment_key.as_deref(), Some(""));
        assert_eq!(orphan.origin_key.as_deref(), Some(""));
    }
}
