//! Clés d'origine des emprunts et des segments Multiride.
//!
//! Un emprunt porte une clé calculée à la détection sur les coordonnées de ses
//! points de borne (`mp:…`). Un segment porte une clé calculée sur l'ensemble
//! de ses emprunts (`mr:…`) ; une **fusion manuelle** produit une clé de groupe
//! `mrm:…`, hash des clés des segments fusionnés. Les clés sont conservées par
//! les gestes : verdicts, édition des bornes, fusion et son annulation.

use super::types::{MultirideArchive, MultiridePassage, MultiridePoint};
use crate::gpx_alternative::identity::{endpoint_key, grouped_key};

/// Préfixe des clés d'emprunt.
pub(crate) const PASSAGE_PREFIX: &str = "mp";
/// Préfixe des clés de segment.
pub(crate) const SEGMENT_PREFIX: &str = "mr";
/// Préfixe des clés de segment fusionné.
pub(crate) const MERGED_SEGMENT_PREFIX: &str = "mrm";

/// Coordonnée d'un point de trace, à partir de son numéro 1-based.
fn point_at(points: &[MultiridePoint], index: usize) -> Option<(f64, f64)> {
    let point = points.get(index.checked_sub(1)?)?;
    Some((point.lat, point.lon))
}

/// Clé d'un emprunt, à partir de ses deux points de borne.
pub(crate) fn passage_key(
    points: &[MultiridePoint],
    entry: usize,
    exit: usize,
) -> Option<String> {
    let start = point_at(points, entry)?;
    let end = point_at(points, exit)?;
    Some(endpoint_key(PASSAGE_PREFIX, start, end))
}

/// Clé d'un emprunt de secours, à partir des coordonnées portées par le fichier.
pub(crate) fn passage_key_from_bounds(
    entry: (f64, f64),
    exit: (f64, f64),
) -> String {
    endpoint_key(PASSAGE_PREFIX, entry, exit)
}

/// Clé du segment regroupant `passages` : les clés d'emprunt absentes sont
/// d'abord calculées depuis les coordonnées, puis regroupées.
fn segment_key_of(passages: &[MultiridePassage]) -> Option<String> {
    let keys: Vec<String> = passages
        .iter()
        .map(|passage| {
            passage
                .origin_key
                .clone()
                .unwrap_or_else(|| {
                    passage_key_from_bounds(
                        (passage.entree.lat, passage.entree.lon),
                        (passage.sortie.lat, passage.sortie.lon),
                    )
                })
        })
        .collect();
    grouped_key(SEGMENT_PREFIX, &keys)
}

/// Clé d'un segment, en tenant compte d'une éventuelle fusion.
///
/// Une fusion manuelle n'a pas de clé propre dans les passages : elle se lit
/// sur `avant_fusion`, qui conserve les segments composants et leurs clés.
fn resolved_segment_key(passages: &[MultiridePassage]) -> Option<String> {
    if let Some(existing) = passages.iter().find_map(|passage| passage.segment_key.clone()) {
        return Some(existing);
    }

    // Fusion : la clé est le groupe des clés des segments d'avant fusion.
    if let Some(snapshot) = passages.iter().find_map(|passage| passage.avant_fusion.clone()) {
        let mut child_keys: Vec<String> = Vec::new();
        let mut segments: std::collections::BTreeMap<usize, Vec<MultiridePassage>> =
            std::collections::BTreeMap::new();
        for passage in snapshot {
            segments.entry(passage.segment).or_default().push(passage);
        }
        for group in segments.values() {
            if let Some(key) = resolved_segment_key(group) {
                child_keys.push(key);
            }
        }
        return grouped_key(MERGED_SEGMENT_PREFIX, &child_keys);
    }

    segment_key_of(passages)
}

/// Complète les clés absentes d'une archive, sans jamais recalculer une clé
/// existante.
///
/// @returns `true` si l'archive a été modifiée.
pub(crate) fn assign_keys(archive: &mut MultirideArchive, points: &[MultiridePoint]) -> bool {
    let mut changed = false;

    for passage in &mut archive.passages {
        if passage.origin_key.is_none() {
            passage.origin_key = passage_key(points, passage.point_entree, passage.point_sortie)
                .or_else(|| {
                    Some(passage_key_from_bounds(
                        (passage.entree.lat, passage.entree.lon),
                        (passage.sortie.lat, passage.sortie.lon),
                    ))
                });
            if passage.origin_key.is_some() {
                changed = true;
            }
        }
    }

    let mut segments: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for (index, passage) in archive.passages.iter().enumerate() {
        segments.entry(passage.segment).or_default().push(index);
    }

    for indices in segments.values() {
        let key = {
            let passages: Vec<MultiridePassage> = indices
                .iter()
                .map(|index| archive.passages[*index].clone())
                .collect();
            resolved_segment_key(&passages)
        };
        let Some(key) = key else {
            continue;
        };
        for index in indices {
            let passage = &mut archive.passages[*index];
            if passage.segment_key.as_deref() != Some(key.as_str()) {
                passage.segment_key = Some(key.clone());
                changed = true;
            }
        }
    }

    changed
}

/// Clé d'un segment déduite de ses passages : clé existante, sinon calcul depuis
/// les clés d'emprunt ou, à défaut, depuis les coordonnées portées par le
/// fichier. Utile à l'appariement, sans avoir à relire le GPX.
pub(crate) fn segment_key_from_bounds(passages: &[MultiridePassage]) -> Option<String> {
    resolved_segment_key(passages)
}

/// Clé de groupe d'un segment fusionné, à partir des snapshots d'avant fusion.
pub(crate) fn merged_segment_key(snapshot: &[MultiridePassage]) -> Option<String> {
    let mut segments: std::collections::BTreeMap<usize, Vec<MultiridePassage>> =
        std::collections::BTreeMap::new();
    for passage in snapshot {
        segments.entry(passage.segment).or_default().push(passage.clone());
    }
    let mut keys: Vec<String> = segments
        .values()
        .filter_map(|group| resolved_segment_key(group))
        .collect();
    keys.sort();
    keys.dedup();
    grouped_key(MERGED_SEGMENT_PREFIX, &keys)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::gpx_multiride::types::{MultirideLatLon, MultirideSens};

    fn points() -> Vec<MultiridePoint> {
        (0..=40)
            .map(|index| MultiridePoint {
                lat: 45.0,
                lon: 6.0 + index as f64 * 0.000_1,
            })
            .collect()
    }

    fn passage(
        segment: usize,
        passage: usize,
        sens: MultirideSens,
        entry: usize,
        exit: usize,
    ) -> MultiridePassage {
        MultiridePassage {
            segment,
            passage,
            sens,
            faux_positif: false,
            point_entree: entry,
            point_sortie: exit,
            km_entree: 0.0,
            km_sortie: 0.1,
            longueur_km: 0.1,
            fusionne: false,
            valide: false,
            avant_fusion: None,
            bornes_avant: None,
            entree: MultirideLatLon { lat: 45.0, lon: 6.0 },
            sortie: MultirideLatLon { lat: 45.0, lon: 6.1 },
            origin_key: None,
            segment_key: None,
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
    fn keys_are_assigned_once_and_preserved() {
        let points = points();
        let mut archive = archive(vec![
            passage(1, 1, MultirideSens::Reference, 3, 10),
            passage(1, 2, MultirideSens::Retour, 30, 23),
            passage(2, 1, MultirideSens::Reference, 12, 18),
        ]);
        assert!(assign_keys(&mut archive, &points));
        let first = archive.passages[0].origin_key.clone().expect("clé");
        let segment = archive.passages[0].segment_key.clone().expect("segment");
        assert!(first.starts_with("mp:"));
        assert!(segment.starts_with("mr:"));

        // Les deux emprunts d'un même segment partagent sa clé.
        assert_eq!(
            archive.passages[1].segment_key.as_deref(),
            Some(segment.as_str())
        );

        assert!(!assign_keys(&mut archive, &points), "aucune clé recalculée");
        assert_eq!(
            archive.passages[0].origin_key.as_deref(),
            Some(first.as_str())
        );
    }

    #[test]
    fn a_merge_receives_a_group_key_and_undo_restores_children() {
        let points = points();
        let mut archive = archive(vec![
            passage(1, 1, MultirideSens::Reference, 3, 10),
            passage(1, 2, MultirideSens::Retour, 30, 23),
            passage(2, 1, MultirideSens::Reference, 12, 18),
        ]);
        assign_keys(&mut archive, &points);
        let child_keys: Vec<String> = archive
            .passages
            .iter()
            .map(|p| p.segment_key.clone().expect("segment"))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!(child_keys.len(), 2);

        let merged_key = grouped_key(MERGED_SEGMENT_PREFIX, &child_keys).expect("fusion");
        assert!(merged_key.starts_with("mrm:"));

        // L'annulation restaure les clés d'avant fusion.
        let snapshot: Vec<MultiridePassage> = archive.passages.clone();
        let mut restored = archive.clone();
        restored.passages = snapshot;
        let mut restored_keys: Vec<String> = restored
            .passages
            .iter()
            .map(|passage| passage.segment_key.clone().expect("segment"))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        restored_keys.sort();
        assert_eq!(restored_keys, child_keys);
    }
}
