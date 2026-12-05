//! Clés d'origine des tunnels et tombstones de suppression.
//!
//! Un tunnel porte une clé calculée à la détection sur les coordonnées de son
//! enveloppe. Elle est conservée par les éditions (bornes, fusion, séparation) :
//! elle identifie le tunnel équivalent dans la trace alternative.
//!
//! La suppression ne change pas le GPX : la clé du tunnel supprimé est conservée
//! dans `deletedOriginKeys`, afin que l'alternative créée plus tard retire le
//! tunnel correspondant.

use std::collections::BTreeSet;

use super::types::{Tunnel, TunnelFile};
use crate::gpx_alternative::identity::{distances_2d, endpoint_key, interpolate_at_km};

/// Préfixe des clés de tunnel.
pub(crate) const TUNNEL_PREFIX: &str = "tn";

/// Coordonnées `[lon, lat]` converties en `(lat, lon)`.
fn latlon(points: &[[f64; 2]]) -> Vec<(f64, f64)> {
    points.iter().map(|point| (point[1], point[0])).collect()
}

/// Clé d'un tunnel, à partir de ses bornes kilométriques.
pub(crate) fn tunnel_key(
    coords: &[(f64, f64)],
    distances: &[f64],
    start_km: f64,
    end_km: f64,
) -> Option<String> {
    let start = interpolate_at_km(coords, distances, start_km)?;
    let end = interpolate_at_km(coords, distances, end_km)?;
    Some(endpoint_key(TUNNEL_PREFIX, start, end))
}

/// Complète les clés d'origine absentes, sans jamais recalculer une clé
/// existante. Une création manuelle reçoit sa clé à la première sauvegarde.
///
/// @returns `true` si un tunnel a été modifié.
pub(crate) fn assign_keys(tunnels: &mut [Tunnel], points: &[[f64; 2]]) -> bool {
    let coords = latlon(points);
    let distances = distances_2d(&coords);
    let mut changed = false;
    for tunnel in tunnels {
        if tunnel.origin_key.is_none() {
            tunnel.origin_key = tunnel_key(&coords, &distances, tunnel.start_km, tunnel.end_km);
            if tunnel.origin_key.is_some() {
                changed = true;
            }
        }
    }
    changed
}

/// Complète les clés d'un fichier (migration des fichiers antérieurs).
pub(crate) fn backfill_file(file: &mut TunnelFile, points: &[[f64; 2]]) -> bool {
    assign_keys(&mut file.tunnels, points)
}

/// Clés des tunnels d'un fichier.
fn file_keys(file: &TunnelFile) -> BTreeSet<String> {
    file.tunnels
        .iter()
        .filter_map(|tunnel| tunnel.origin_key.clone())
        .collect()
}

/// Réconcilie les tombstones après une sauvegarde.
///
/// Une clé réapparue et le membre d'un groupe fusionné ne sont pas supprimés ;
/// une clé présente avant et absente après devient un tombstone.
pub(crate) fn reconcile_tombstones(existing: &TunnelFile, file: &mut TunnelFile) {
    let new_keys = file_keys(file);
    let mut tombstones: BTreeSet<String> =
        existing.deleted_origin_keys.iter().cloned().collect();
    tombstones.retain(|key| !new_keys.contains(key));
    for old in &existing.tunnels {
        let Some(key) = old.origin_key.as_ref() else {
            continue;
        };
        if new_keys.contains(key) {
            continue;
        }
        tombstones.insert(key.clone());
    }
    file.deleted_origin_keys = tombstones.into_iter().collect();
}

/// Conserve les tombstones lors d'une détection : une clé redétectée est
/// retirée, une clé absente reste supprimée aux yeux de l'alternative.
pub(crate) fn carry_tombstones(existing: Option<&TunnelFile>, file: &mut TunnelFile) {
    let Some(existing) = existing else {
        return;
    };
    let new_keys = file_keys(file);
    let mut tombstones: BTreeSet<String> =
        existing.deleted_origin_keys.iter().cloned().collect();
    tombstones.retain(|key| !new_keys.contains(key));
    file.deleted_origin_keys = tombstones.into_iter().collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpx_tunnels::types::TunnelFile;

    fn points() -> Vec<[f64; 2]> {
        (0..=40)
            .map(|index| [6.0 + index as f64 * 0.000_1, 45.0])
            .collect()
    }

    fn tunnel(id: &str, start_km: f64, end_km: f64) -> Tunnel {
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
            group_id: None,
            valide: false,
            origin_key: None,
        }
    }

    fn file(tunnels: Vec<Tunnel>) -> TunnelFile {
        TunnelFile {
            version: 1,
            trace_id: "trace-test".to_string(),
            detected_at: None,
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            pbf_files: Vec::new(),
            params: Default::default(),
            tunnels,
            elevation_backups: Vec::new(),
            deleted_origin_keys: Vec::new(),
        }
    }

    #[test]
    fn keys_are_assigned_once_and_preserved() {
        let points = points();
        let mut tunnels = vec![tunnel("a", 0.05, 0.10), tunnel("b", 0.15, 0.20)];
        assert!(assign_keys(&mut tunnels, &points));
        let first = tunnels[0].origin_key.clone().expect("clé");
        assert!(first.starts_with("tn:"));
        assert!(!assign_keys(&mut tunnels, &points), "aucune clé recalculée");
        assert_eq!(tunnels[0].origin_key.as_deref(), Some(first.as_str()));
    }

    #[test]
    fn a_disappeared_key_becomes_a_tombstone() {
        let points = points();
        let mut existing = file(vec![tunnel("a", 0.05, 0.10), tunnel("b", 0.15, 0.20)]);
        assign_keys(&mut existing.tunnels, &points);
        let removed = existing.tunnels[1].origin_key.clone().expect("clé");

        let mut saved = existing.clone();
        saved.tunnels.truncate(1);
        reconcile_tombstones(&existing, &mut saved);
        assert_eq!(saved.deleted_origin_keys, vec![removed]);
    }

    #[test]
    fn a_reappeared_key_clears_its_tombstone() {
        let points = points();
        let mut existing = file(vec![tunnel("a", 0.05, 0.10)]);
        assign_keys(&mut existing.tunnels, &points);
        let key = existing.tunnels[0].origin_key.clone().expect("clé");
        existing.deleted_origin_keys = vec![key];
        let mut saved = file(vec![tunnel("a", 0.05, 0.10)]);
        assign_keys(&mut saved.tunnels, &points);
        reconcile_tombstones(&existing, &mut saved);
        assert!(saved.deleted_origin_keys.is_empty());
    }

    #[test]
    fn detection_clears_redetected_keys_and_keeps_absent_ones() {
        let points = points();
        let mut existing = file(vec![tunnel("a", 0.05, 0.10)]);
        assign_keys(&mut existing.tunnels, &points);
        let present = existing.tunnels[0].origin_key.clone().expect("clé");
        existing.deleted_origin_keys = vec![present, "tn:absent".to_string()];

        let mut detected = file(vec![tunnel("a", 0.05, 0.10)]);
        assign_keys(&mut detected.tunnels, &points);
        carry_tombstones(Some(&existing), &mut detected);
        assert_eq!(detected.deleted_origin_keys, vec!["tn:absent".to_string()]);
    }
}
