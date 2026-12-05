//! Clés d'origine des montées et tombstones de suppression.
//!
//! Une montée porte une clé calculée à la détection sur les coordonnées de son
//! enveloppe. La clé est conservée par la reconstruction (édition, fusion,
//! séparation) : elle identifie la montée équivalente dans la trace alternative.
//!
//! La suppression, elle, ne change pas le GPX : la clé de la montée supprimée
//! est conservée dans `deletedOriginKeys`, afin que l'alternative créée plus
//! tard retire l'élément correspondant.

use std::collections::BTreeSet;

use super::pipeline::RawPoint;
use super::types::{AltimetrieFile, AltimetrieMergedPartEdit};
use crate::gpx_alternative::identity::{
    composite_key, distances_2d, endpoint_key, interpolate_at_km, parse_composite,
};

/// Préfixe des clés de montée.
pub(crate) const CLIMB_PREFIX: &str = "cl";

/// Distances cumulées 2D des points bruts.
pub(crate) fn raw_distances(points: &[RawPoint]) -> Vec<f64> {
    let coords: Vec<(f64, f64)> = points.iter().map(|point| (point.lat, point.lon)).collect();
    distances_2d(&coords)
}

/// Clé simple d'une montée, à partir de ses bornes kilométriques.
pub(crate) fn climb_key(
    points: &[RawPoint],
    distances: &[f64],
    start_km: f64,
    end_km: f64,
) -> Option<String> {
    let coords: Vec<(f64, f64)> = points.iter().map(|point| (point.lat, point.lon)).collect();
    let start = interpolate_at_km(&coords, distances, start_km)?;
    let end = interpolate_at_km(&coords, distances, end_km)?;
    Some(endpoint_key(CLIMB_PREFIX, start, end))
}

/// Clé composite d'une fusion à partir des clés des sous-montées.
pub(crate) fn merged_key(parts: &[AltimetrieMergedPartEdit]) -> Option<String> {
    let keys: Vec<String> = parts
        .iter()
        .filter_map(|part| part.origin_key.clone())
        .collect();
    composite_key(CLIMB_PREFIX, &keys)
}

/// Complète les clés absentes d'un fichier (migration des fichiers antérieurs).
///
/// Les clés existantes ne sont **jamais** recalculées : après une édition, elles
/// représentent l'origine et non la géométrie courante. Seules les clés
/// manquantes sont calculées depuis les bornes courantes.
///
/// @returns `true` si le fichier a été modifié.
pub(crate) fn backfill_file(file: &mut AltimetrieFile, points: &[RawPoint]) -> bool {
    let distances = raw_distances(points);
    let mut changed = false;

    for climb in &mut file.climbs {
        let mut part_keys: Vec<String> = Vec::new();
        if let Some(parts) = &mut climb.merged_parts {
            for part in parts {
                if part.origin_key.is_none() {
                    if let Some(key) =
                        climb_key(points, &distances, part.start_km, part.end_km)
                    {
                        part.origin_key = Some(key);
                        changed = true;
                    }
                }
                if let Some(key) = &part.origin_key {
                    part_keys.push(key.clone());
                }
            }
        }

        if climb.origin_key.is_none() {
            let merged = if climb.is_merged && part_keys.len() >= 2 {
                composite_key(CLIMB_PREFIX, &part_keys)
            } else {
                None
            };
            climb.origin_key = merged
                .or_else(|| climb_key(points, &distances, climb.start_km, climb.end_km));
            if climb.origin_key.is_some() {
                changed = true;
            }
        }
    }

    changed
}

/// Clés des montées d'un fichier.
fn file_keys(file: &AltimetrieFile) -> BTreeSet<String> {
    file.climbs
        .iter()
        .filter_map(|climb| climb.origin_key.clone())
        .collect()
}

/// Composants des fusions présentes dans un fichier.
fn composite_children(file: &AltimetrieFile) -> Vec<Vec<String>> {
    file.climbs
        .iter()
        .filter_map(|climb| climb.origin_key.as_deref())
        .filter_map(|key| parse_composite(key, CLIMB_PREFIX))
        .collect()
}

/// Réconcilie les tombstones après une sauvegarde.
///
/// - une clé réapparue est retirée ;
/// - une clé absorbée par une fusion ou remplacée par une séparation n'est
///   **pas** une suppression ;
/// - une clé présente avant et absente après devient un tombstone.
pub(crate) fn reconcile_tombstones(existing: &AltimetrieFile, file: &mut AltimetrieFile) {
    let new_keys = file_keys(file);
    let new_composites = composite_children(file);
    let mut tombstones: BTreeSet<String> =
        existing.deleted_origin_keys.iter().cloned().collect();

    // Une clé qui réapparaît n'est plus supprimée.
    tombstones.retain(|key| !new_keys.contains(key));

    // Les composants d'une fusion ne sont pas supprimés.
    for children in &new_composites {
        for child in children {
            tombstones.remove(child);
        }
    }

    for old in &existing.climbs {
        let Some(key) = old.origin_key.as_ref() else {
            continue;
        };
        if new_keys.contains(key) {
            continue;
        }
        if let Some(children) = parse_composite(key, CLIMB_PREFIX) {
            // Séparation : le parent disparaît, ses composants apparaissent.
            if children.iter().all(|child| new_keys.contains(child)) {
                tombstones.remove(key);
                continue;
            }
        } else if new_composites.iter().any(|children| children.contains(key)) {
            // Fusion : la clé simple est absorbée par un composite.
            continue;
        }
        tombstones.insert(key.clone());
    }

    file.deleted_origin_keys = tombstones.into_iter().collect();
}

/// Conserve les tombstones lors d'une détection.
///
/// Une nouvelle détection reconstruit les montées : les tombstones des clés
/// réapparues sont effacés, les autres sont conservés (une montée supprimée
/// puis non redétectée reste supprimée aux yeux de l'alternative).
pub(crate) fn carry_tombstones(existing: Option<&AltimetrieFile>, file: &mut AltimetrieFile) {
    let Some(existing) = existing else {
        return;
    };
    let new_keys = file_keys(file);
    let new_composites = composite_children(file);
    let mut tombstones: BTreeSet<String> =
        existing.deleted_origin_keys.iter().cloned().collect();
    tombstones.retain(|key| !new_keys.contains(key));
    for children in &new_composites {
        for child in children {
            tombstones.remove(child);
        }
    }
    file.deleted_origin_keys = tombstones.into_iter().collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpx_altimetrie::tests::sample_file;

    /// Fichier d'exemple dont les montées reçoivent les clés demandées.
    fn with_keys(keys: &[&str]) -> AltimetrieFile {
        let mut file = sample_file("trace-test");
        file.climbs.truncate(keys.len());
        for (climb, key) in file.climbs.iter_mut().zip(keys) {
            climb.origin_key = Some((*key).to_string());
        }
        file
    }

    fn straight_points() -> Vec<RawPoint> {
        (0..=40)
            .map(|index| RawPoint {
                lat: 45.0,
                lon: 6.0 + index as f64 * 0.000_1,
                ele: 100.0,
            })
            .collect()
    }

    #[test]
    fn backfill_computes_missing_keys_and_keeps_existing_ones() {
        let points = straight_points();
        let mut file = sample_file("trace-test");
        for climb in &mut file.climbs {
            climb.origin_key = None;
            if let Some(parts) = &mut climb.merged_parts {
                for part in parts {
                    part.origin_key = None;
                }
            }
        }

        assert!(backfill_file(&mut file, &points));
        assert!(
            file.climbs.iter().all(|climb| climb.origin_key.is_some()),
            "toutes les clés sont calculées"
        );
        let merged = file
            .climbs
            .iter()
            .find(|climb| climb.is_merged)
            .expect("montée fusionnée");
        assert!(
            merged
                .origin_key
                .as_deref()
                .is_some_and(|key| key.starts_with("clm:[")),
            "une fusion reçoit une clé composite"
        );
        assert!(
            merged
                .merged_parts
                .as_ref()
                .is_some_and(|parts| parts.iter().all(|part| part.origin_key.is_some())),
            "les sous-montées reçoivent leur clé"
        );

        // Une clé existante n'est jamais recalculée.
        file.climbs[0].origin_key = Some("cl:custom".to_string());
        backfill_file(&mut file, &points);
        assert_eq!(file.climbs[0].origin_key.as_deref(), Some("cl:custom"));
    }

    #[test]
    fn a_disappeared_key_becomes_a_tombstone() {
        let existing = with_keys(&["cl:aa", "cl:bb"]);
        let mut saved = with_keys(&["cl:aa"]);
        reconcile_tombstones(&existing, &mut saved);
        assert_eq!(saved.deleted_origin_keys, vec!["cl:bb".to_string()]);
    }

    #[test]
    fn a_reappeared_key_clears_its_tombstone() {
        let mut existing = with_keys(&["cl:aa"]);
        existing.deleted_origin_keys = vec!["cl:bb".to_string()];
        let mut saved = with_keys(&["cl:aa", "cl:bb"]);
        reconcile_tombstones(&existing, &mut saved);
        assert!(
            saved.deleted_origin_keys.is_empty(),
            "une clé réapparue n'est plus supprimée"
        );
    }

    #[test]
    fn a_merge_does_not_tombstone_its_components() {
        let existing = with_keys(&["cl:aa", "cl:bb"]);
        let composite = composite_key(CLIMB_PREFIX, &["cl:aa".into(), "cl:bb".into()])
            .expect("composite");
        let mut saved = with_keys(&[composite.as_str()]);
        reconcile_tombstones(&existing, &mut saved);
        assert!(
            saved.deleted_origin_keys.is_empty(),
            "les composants absorbés par une fusion ne sont pas supprimés"
        );
    }

    #[test]
    fn a_split_does_not_tombstone_the_parent() {
        let composite = composite_key(CLIMB_PREFIX, &["cl:aa".into(), "cl:bb".into()])
            .expect("composite");
        let existing = with_keys(&[composite.as_str()]);
        let mut saved = with_keys(&["cl:aa", "cl:bb"]);
        reconcile_tombstones(&existing, &mut saved);
        assert!(
            saved.deleted_origin_keys.is_empty(),
            "une séparation n'est pas une suppression"
        );
    }

    #[test]
    fn detection_keeps_tombstones_for_absent_keys_and_clears_reappeared_ones() {
        let mut existing = with_keys(&["cl:aa"]);
        existing.deleted_origin_keys = vec!["cl:aa".to_string(), "cl:zz".to_string()];
        let mut detected = with_keys(&["cl:aa"]);
        carry_tombstones(Some(&existing), &mut detected);
        assert_eq!(
            detected.deleted_origin_keys,
            vec!["cl:zz".to_string()],
            "la clé redétectée est retirée, l'absente est conservée"
        );
    }
}
