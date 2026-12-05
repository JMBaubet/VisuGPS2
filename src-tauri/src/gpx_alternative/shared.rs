//! Éléments de l'alternative **identiques** à ceux de la trace principale.
//!
//! L'identité est stricte : les deux extrémités d'une montée ou d'une enveloppe
//! de tunnel coïncident à **1 m près**, en coordonnées résolues sur les traces.
//! La comparaison ne porte donc jamais sur les kilomètres : un déport en amont
//! décale les bornes kilométriques sans déplacer l'élément sur le terrain.
//!
//! Ces éléments ne sont pas validables depuis l'alternative : leur validation
//! est héritée de la trace principale. Le calcul est **en lecture seule** et
//! tolérant : une analyse absente ou un GPX illisible donne simplement un
//! ensemble vide (tous les éléments de l'alternative restent validables).

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use crate::gpx_altimetrie::file as altimetrie_file;
use crate::gpx_altimetrie::types::AltimetrieClimb;
use crate::gpx_audit::pipeline::load_gpx_points;
use crate::gpx_audit::types::AuditPoint;
use crate::gpx_multiride::file as multiride_file;
use crate::gpx_multiride::identity as multiride_identity;
use crate::gpx_multiride::types::{MultiridePassage, MultirideSens};
use crate::gpx_tunnels::file as tunnels_file;
use crate::gpx_tunnels::types::Tunnel;
use crate::import_gpx::{haversine, variant_gpx_path};

use super::types::SharedElements;

/// Tolérance d'identité entre extrémités, en mètres.
pub(crate) const SHARED_TOLERANCE_M: f64 = 1.0;

/// Calcule les montées et groupes de tunnels de l'alternative identiques à ceux
/// de la principale.
pub(crate) fn shared_elements(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<SharedElements, String> {
    let main_gpx = variant_gpx_path(mode_dir, trace_id, None)?;
    let alt_gpx = variant_gpx_path(mode_dir, trace_id, Some("alternative"))?;
    if !main_gpx.exists() || !alt_gpx.exists() {
        return Ok(SharedElements::default());
    }

    let main_points = load_gpx_points(&main_gpx).unwrap_or_default();
    let alt_points = load_gpx_points(&alt_gpx).unwrap_or_default();
    if main_points.len() < 2 || alt_points.len() < 2 {
        return Ok(SharedElements::default());
    }

    let climb_ids = match (
        altimetrie_file::load_file(
            &altimetrie_file::file_path_variant(mode_dir, trace_id, Some("alternative")),
            trace_id,
        ),
        altimetrie_file::load_file(&altimetrie_file::file_path(mode_dir, trace_id), trace_id),
    ) {
        (Some(alt), Some(main)) => {
            shared_climb_ids(&alt.climbs, &main.climbs, &alt_points, &main_points)
        }
        _ => Vec::new(),
    };

    let tunnel_group_keys = match (
        tunnels_file::load_file(
            &tunnels_file::file_path_variant(mode_dir, trace_id, Some("alternative")),
            trace_id,
        ),
        tunnels_file::load_file(&tunnels_file::file_path(mode_dir, trace_id), trace_id),
    ) {
        (Some(alt), Some(main)) => {
            shared_tunnel_group_keys(&alt.tunnels, &main.tunnels, &alt_points, &main_points)
        }
        _ => Vec::new(),
    };

    let multiride_segment_keys = match (
        multiride_file::load_file(
            &multiride_file::file_path_variant(mode_dir, trace_id, Some("alternative")),
            trace_id,
        ),
        multiride_file::load_file(&multiride_file::file_path(mode_dir, trace_id), trace_id),
    ) {
        (Some(alt), Some(main)) => {
            shared_multiride_segment_keys(&alt.passages, &main.passages)
        }
        _ => Vec::new(),
    };

    Ok(SharedElements {
        climb_ids,
        tunnel_group_keys,
        multiride_segment_keys,
    })
}

/// Identifiants des montées alternatives dont les deux extrémités coïncident à
/// 1 m près avec celles d'une montée principale.
pub(crate) fn shared_climb_ids(
    alt_climbs: &[AltimetrieClimb],
    main_climbs: &[AltimetrieClimb],
    alt_points: &[AuditPoint],
    main_points: &[AuditPoint],
) -> Vec<u32> {
    let alt_distances = cumulative_2d(alt_points);
    let main_distances = cumulative_2d(main_points);
    let main_keys: HashSet<&str> = main_climbs
        .iter()
        .filter_map(|climb| climb.origin_key.as_deref())
        .collect();
    let mut ids = Vec::new();

    for alt in alt_climbs {
        // Un élément détaché (clé vide) reste propre à l'alternative.
        if alt.origin_key.as_deref() == Some("") {
            continue;
        }
        // La clé d'origine prime : elle survit aux modifications de bornes.
        if let Some(key) = alt.origin_key.as_deref() {
            if main_keys.contains(key) {
                ids.push(alt.id);
                continue;
            }
        }
        // Fichiers antérieurs sans clé : appariement géométrique historique.
        let Some(alt_start) = point_at_km(alt_points, &alt_distances, alt.start_km) else {
            continue;
        };
        let Some(alt_end) = point_at_km(alt_points, &alt_distances, alt.end_km) else {
            continue;
        };
        let matched = main_climbs.iter().any(|main| {
            let Some(main_start) = point_at_km(main_points, &main_distances, main.start_km)
            else {
                return false;
            };
            let Some(main_end) = point_at_km(main_points, &main_distances, main.end_km) else {
                return false;
            };
            endpoints_match(alt_start, alt_end, main_start, main_end)
        });
        if matched {
            ids.push(alt.id);
        }
    }

    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Clés des groupes de tunnels alternatifs dont l'enveloppe coïncide à 1 m près
/// avec celle d'un groupe principal.
pub(crate) fn shared_tunnel_group_keys(
    alt_tunnels: &[Tunnel],
    main_tunnels: &[Tunnel],
    alt_points: &[AuditPoint],
    main_points: &[AuditPoint],
) -> Vec<String> {
    let alt_distances = cumulative_2d(alt_points);
    let main_distances = cumulative_2d(main_points);
    let main_groups = tunnel_groups(main_tunnels);
    let main_members = tunnel_group_members(main_tunnels);
    let main_identities: HashSet<String> = main_groups
        .iter()
        .filter_map(|(key, _, _)| group_origin_identity(main_members.get(key)?))
        .collect();
    let alt_members = tunnel_group_members(alt_tunnels);
    let mut keys = Vec::new();

    for (key, start_km, end_km) in tunnel_groups(alt_tunnels) {
        // Un groupe contenant un membre détaché reste propre à l'alternative.
        if alt_members
            .get(&key)
            .is_some_and(|members| {
                members
                    .iter()
                    .any(|tunnel| tunnel.origin_key.as_deref() == Some(""))
            })
        {
            continue;
        }
        // La clé d'origine du groupe prime : elle survit aux modifications.
        if let Some(identity) = alt_members
            .get(&key)
            .and_then(|members| group_origin_identity(members))
        {
            if main_identities.contains(&identity) {
                keys.push(key);
                continue;
            }
        }
        // Fichiers antérieurs sans clé : enveloppe à 1 m près.
        let Some(alt_start) = point_at_km(alt_points, &alt_distances, start_km) else {
            continue;
        };
        let Some(alt_end) = point_at_km(alt_points, &alt_distances, end_km) else {
            continue;
        };
        let matched = main_groups.iter().any(|(_, main_start_km, main_end_km)| {
            let Some(main_start) =
                point_at_km(main_points, &main_distances, *main_start_km)
            else {
                return false;
            };
            let Some(main_end) = point_at_km(main_points, &main_distances, *main_end_km) else {
                return false;
            };
            endpoints_match(alt_start, alt_end, main_start, main_end)
        });
        if matched {
            keys.push(key);
        }
    }

    keys.sort();
    keys.dedup();
    keys
}

/// Clés des segments Multiride alternatifs identiques à un segment principal.
pub(crate) fn shared_multiride_segment_keys(
    alt_passages: &[MultiridePassage],
    main_passages: &[MultiridePassage],
) -> Vec<String> {
    let main_groups = passage_segments(main_passages);
    let main_identities: HashSet<String> = main_groups
        .values()
        .filter_map(|members| segment_identity(members))
        .collect();
    let alt_groups = passage_segments(alt_passages);
    let mut keys = Vec::new();

    for members in alt_groups.values() {
        // Un segment contenant un emprunt détaché reste propre à l'alternative.
        if members
            .iter()
            .any(|passage| passage.origin_key.as_deref() == Some(""))
        {
            continue;
        }
        let identity = segment_identity(members);
        // Clé d'origine : elle survit aux modifications de bornes.
        if let Some(key) = identity.as_deref() {
            if main_identities.contains(key) {
                keys.push(key.to_string());
                continue;
            }
        }
        // Fichiers antérieurs sans clé : comparaison géométrique.
        let matched = main_groups
            .values()
            .any(|main_members| segments_match(members, main_members));
        if matched {
            if let Some(key) = identity {
                keys.push(key);
            }
        }
    }

    keys.sort();
    keys.dedup();
    keys
}

/// Clé d'un segment à partir de ses emprunts empruntés.
fn segment_identity(members: &[&MultiridePassage]) -> Option<String> {
    let owned: Vec<MultiridePassage> = members.iter().map(|passage| (*passage).clone()).collect();
    multiride_identity::segment_key_from_bounds(&owned)
}

/// Emprunts groupés par numéro de segment, dans l'ordre.
fn passage_segments(
    passages: &[MultiridePassage],
) -> BTreeMap<usize, Vec<&MultiridePassage>> {
    let mut segments: BTreeMap<usize, Vec<&MultiridePassage>> = BTreeMap::new();
    for passage in passages {
        segments.entry(passage.segment).or_default().push(passage);
    }
    segments
}

/// Rang de lecture d'un sens, pour comparer deux segments indépendamment de
/// leur numérotation.
fn sens_rank(sens: MultirideSens) -> u8 {
    match sens {
        MultirideSens::Reference => 0,
        MultirideSens::Aller => 1,
        MultirideSens::Retour => 2,
    }
}

/// Emprunts triés par sens puis par ordre kilométrique.
fn ordered_passages<'a>(passages: &[&'a MultiridePassage]) -> Vec<&'a MultiridePassage> {
    let mut sorted = passages.to_vec();
    sorted.sort_by(|a, b| {
        sens_rank(a.sens)
            .cmp(&sens_rank(b.sens))
            .then(a.km_entree.total_cmp(&b.km_entree))
            .then(a.km_sortie.total_cmp(&b.km_sortie))
    });
    sorted
}

/// Deux segments sont identiques si leurs emprunts, appariés par sens et par
/// ordre kilométrique, ont les mêmes bornes à 1 m près.
fn segments_match(
    alt: &[&MultiridePassage],
    main: &[&MultiridePassage],
) -> bool {
    if alt.len() != main.len() || alt.is_empty() {
        return false;
    }
    let alt = ordered_passages(alt);
    let main = ordered_passages(main);
    alt.iter().zip(main.iter()).all(|(alt, main)| {
        alt.sens == main.sens
            && endpoints_match(
                (alt.entree.lat, alt.entree.lon),
                (alt.sortie.lat, alt.sortie.lon),
                (main.entree.lat, main.entree.lon),
                (main.sortie.lat, main.sortie.lon),
            )
    })
}

/// Regroupe les tunnels par élément logique : `groupId` s'il existe, sinon `id`.
/// L'enveloppe d'un groupe est le début du premier tronçon et la fin du dernier.
pub(crate) fn tunnel_groups(tunnels: &[Tunnel]) -> Vec<(String, f64, f64)> {
    let mut groups: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for tunnel in tunnels {
        let key = tunnel
            .group_id
            .clone()
            .unwrap_or_else(|| tunnel.id.clone());
        let entry = groups
            .entry(key)
            .or_insert((tunnel.start_km, tunnel.end_km));
        entry.0 = entry.0.min(tunnel.start_km);
        entry.1 = entry.1.max(tunnel.end_km);
    }
    groups
        .into_iter()
        .map(|(key, (start, end))| (key, start, end))
        .collect()
}

/// Membres d'un groupe de tunnels, par clé de groupe (`groupId` ou `id`).
fn tunnel_group_members(tunnels: &[Tunnel]) -> BTreeMap<String, Vec<&Tunnel>> {
    let mut groups: BTreeMap<String, Vec<&Tunnel>> = BTreeMap::new();
    for tunnel in tunnels {
        let key = tunnel
            .group_id
            .clone()
            .unwrap_or_else(|| tunnel.id.clone());
        groups.entry(key).or_default().push(tunnel);
    }
    groups
}

/// Identité d'un groupe de tunnels : hash de l'ensemble de ses clés d'origine.
///
/// `None` si un membre n'a pas de clé (fichier antérieur) : l'appariement
/// retombe alors sur l'enveloppe géométrique.
fn group_origin_identity(members: &[&Tunnel]) -> Option<String> {
    let keys: Vec<String> = members
        .iter()
        .map(|tunnel| tunnel.origin_key.clone())
        .collect::<Option<Vec<_>>>()?;
    super::identity::grouped_key("tg", &keys)
}

/// Teste l'identité de deux tronçons : début ↔ début et fin ↔ fin à 1 m près.
pub(crate) fn endpoints_match(
    alt_start: (f64, f64),
    alt_end: (f64, f64),
    main_start: (f64, f64),
    main_end: (f64, f64),
) -> bool {
    haversine(alt_start.0, alt_start.1, main_start.0, main_start.1)
        <= SHARED_TOLERANCE_M
        && haversine(alt_end.0, alt_end.1, main_end.0, main_end.1)
            <= SHARED_TOLERANCE_M
}

/// Distances cumulées 2D (Haversine) le long d'une trace.
pub(crate) fn cumulative_2d(points: &[AuditPoint]) -> Vec<f64> {
    let mut distances = vec![0.0; points.len()];
    for index in 1..points.len() {
        let previous = &points[index - 1];
        let current = &points[index];
        distances[index] = distances[index - 1]
            + haversine(previous.lat, previous.lon, current.lat, current.lon);
    }
    distances
}

/// Coordonnée interpolée à un kilomètre donné le long de la trace.
///
/// Aux extrémités, la borne est ramenée au premier ou au dernier point ; une
/// borne hors trace n'a pas de coordonnée (elle ne peut pas être partagée).
pub(crate) fn point_at_km(
    points: &[AuditPoint],
    distances: &[f64],
    km: f64,
) -> Option<(f64, f64)> {
    if points.is_empty() || distances.len() != points.len() || !km.is_finite() {
        return None;
    }
    let target = km * 1000.0;
    if target <= 0.0 {
        return Some((points[0].lat, points[0].lon));
    }
    let last = *distances.last()?;
    if target >= last {
        return Some((points.last()?.lat, points.last()?.lon));
    }

    let mut low = 0usize;
    let mut high = distances.len() - 1;
    while low + 1 < high {
        let mid = (low + high) / 2;
        if distances[mid] <= target {
            low = mid;
        } else {
            high = mid;
        }
    }

    let span = distances[high] - distances[low];
    let ratio = if span > 0.0 {
        (target - distances[low]) / span
    } else {
        0.0
    };
    let a = &points[low];
    let b = &points[high];
    Some((
        a.lat + (b.lat - a.lat) * ratio,
        a.lon + (b.lon - a.lon) * ratio,
    ))
}
