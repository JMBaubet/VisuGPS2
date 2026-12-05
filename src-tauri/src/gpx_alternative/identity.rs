//! Identité stable des éléments entre la trace principale et son alternative.
//!
//! Chaque montée, tunnel ou segment Multiride possède une **clé d'origine**
//! calculée à la détection sur les coordonnées de ses extrémités et conservée
//! par toutes les éditions. Elle ne dépend ni des identifiants positionnels,
//! ni des kilomètres, ni d'un recalcul : deux éléments géométriquement
//! identiques dans la principale et l'alternative portent la même clé.
//!
//! Une fusion d'éléments produit une clé **composite** `{prefix}m:[k1|k2|…]`.
//! Ses composants sont des clés simples ; une séparation les restaure.

use sha2::{Digest, Sha256};

/// Nombre de caractères hexadécimaux conservés dans une clé simple.
const KEY_HEX_LEN: usize = 16;

/// Formate une coordonnée pour la clé : 6 décimales, soit ~0,1 m.
fn format_coord(value: f64) -> String {
    format!("{value:.6}")
}

/// Clé simple d'un élément, à partir de ses deux extrémités.
///
/// `prefix` distingue les modules (`cl` montée, `tn` tunnel, `mp` emprunt
/// Multiride). Le résultat est stable pour des coordonnées égales à 1e-6 près.
pub(crate) fn endpoint_key(
    prefix: &str,
    start: (f64, f64),
    end: (f64, f64),
) -> String {
    let payload = format!(
        "{}|{},{}|{},{}",
        prefix,
        format_coord(start.0),
        format_coord(start.1),
        format_coord(end.0),
        format_coord(end.1),
    );
    let mut hasher = Sha256::new();
    hasher.update(payload.as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("{prefix}:{}", &digest[..KEY_HEX_LEN])
}

/// Clé composite d'une fusion, à partir des clés des composants.
///
/// Les composants sont triés et dédupliqués ; moins de deux composants n'ont
/// pas de sens et donnent `None`. Une clé composite ne contient que des clés
/// simples (une fusion de fusion n'existe pas dans les vues).
pub(crate) fn composite_key(prefix: &str, children: &[String]) -> Option<String> {
    let mut unique: Vec<&String> = children
        .iter()
        .filter(|child| !child.is_empty() && parse_composite(child, prefix).is_none())
        .collect();
    unique.sort();
    unique.dedup();
    if unique.len() < 2 {
        return None;
    }
    let joined = unique
        .iter()
        .map(|child| child.as_str())
        .collect::<Vec<_>>()
        .join("|");
    Some(format!("{prefix}m:[{joined}]"))
}

/// Clé de **groupe** (segment Multiride) : hash de l'ensemble trié des clés de
/// ses composants. Contrairement à `composite_key`, le résultat est une clé
/// simple (`mr:…`) et non une liste lisible.
pub(crate) fn grouped_key(prefix: &str, children: &[String]) -> Option<String> {
    let mut unique: Vec<&String> = children.iter().filter(|child| !child.is_empty()).collect();
    unique.sort();
    unique.dedup();
    if unique.is_empty() {
        return None;
    }
    let payload = format!(
        "{}|{}",
        prefix,
        unique
            .iter()
            .map(|child| child.as_str())
            .collect::<Vec<_>>()
            .join("|")
    );
    let mut hasher = Sha256::new();
    hasher.update(payload.as_bytes());
    let digest = hex::encode(hasher.finalize());
    Some(format!("{prefix}:{}", &digest[..KEY_HEX_LEN]))
}

/// Composants d'une clé composite, ou `None` si la clé n'en est pas une.
pub(crate) fn parse_composite(key: &str, prefix: &str) -> Option<Vec<String>> {
    let head = format!("{prefix}m:[");
    if !key.starts_with(&head) || !key.ends_with(']') {
        return None;
    }
    let inner = &key[head.len()..key.len() - 1];
    if inner.is_empty() {
        return None;
    }
    let children: Vec<String> = inner.split('|').map(str::to_string).collect();
    if children.len() < 2 || children.iter().any(|child| child.is_empty()) {
        return None;
    }
    Some(children)
}

/// Distances cumulées 2D d'une liste de coordonnées.
pub(crate) fn distances_2d(points: &[(f64, f64)]) -> Vec<f64> {
    let mut distances = vec![0.0; points.len()];
    for index in 1..points.len() {
        let (lat0, lon0) = points[index - 1];
        let (lat1, lon1) = points[index];
        distances[index] =
            distances[index - 1] + crate::import_gpx::haversine(lat0, lon0, lat1, lon1);
    }
    distances
}

/// Coordonnée interpolée à un kilomètre donné le long de la trace.
///
/// Aux extrémités, la borne est ramenée au premier ou au dernier point ; une
/// borne hors trace n'a pas de coordonnée.
pub(crate) fn interpolate_at_km(
    points: &[(f64, f64)],
    distances: &[f64],
    km: f64,
) -> Option<(f64, f64)> {
    if points.is_empty() || distances.len() != points.len() || !km.is_finite() {
        return None;
    }
    let target = km * 1000.0;
    if target <= 0.0 {
        return Some(points[0]);
    }
    let total = *distances.last()?;
    if target >= total {
        return Some(points[points.len() - 1]);
    }

    // Recherche binaire du segment encadrant.
    let mut low = 0usize;
    let mut high = points.len() - 1;
    while high - low > 1 {
        let middle = (low + high) / 2;
        if distances[middle] <= target {
            low = middle;
        } else {
            high = middle;
        }
    }
    let span = distances[high] - distances[low];
    if span <= f64::EPSILON {
        return Some(points[low]);
    }
    let ratio = (target - distances[low]) / span;
    let (lat0, lon0) = points[low];
    let (lat1, lon1) = points[high];
    Some((lat0 + (lat1 - lat0) * ratio, lon0 + (lon1 - lon0) * ratio))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_key_is_deterministic_and_precise() {
        let a = endpoint_key("cl", (45.0, 6.0), (45.01, 6.01));
        let b = endpoint_key("cl", (45.0, 6.0), (45.01, 6.01));
        assert_eq!(a, b);
        assert!(a.starts_with("cl:"));
        // Un déplacement de 1e-6 degré change la clé.
        let c = endpoint_key("cl", (45.000001, 6.0), (45.01, 6.01));
        assert_ne!(a, c);
        // Un préfixe de module différent change la clé.
        assert_ne!(a, endpoint_key("tn", (45.0, 6.0), (45.01, 6.01)));
    }

    #[test]
    fn composite_key_sorts_and_round_trips() {
        let key = composite_key("cl", &["cl:bb".into(), "cl:aa".into()])
            .expect("clé composite");
        assert_eq!(key, "clm:[cl:aa|cl:bb]");
        assert_eq!(
            parse_composite(&key, "cl").expect("composants"),
            vec!["cl:aa".to_string(), "cl:bb".to_string()]
        );
        assert!(parse_composite("cl:abcdef", "cl").is_none());
    }

    #[test]
    fn composite_key_requires_two_children() {
        assert!(composite_key("cl", &[]).is_none());
        assert!(composite_key("cl", &["cl:aa".into()]).is_none());
        let dedup = composite_key("cl", &["cl:aa".into(), "cl:aa".into()]);
        assert!(dedup.is_none(), "un seul composant unique ne fait pas une fusion");
    }

    #[test]
    fn interpolation_clamps_and_interpolates() {
        let points = [(45.0, 6.0), (45.0, 6.001), (45.0, 6.002)];
        let distances = distances_2d(&points);
        let start = interpolate_at_km(&points, &distances, 0.0).unwrap();
        assert_eq!(start, points[0]);
        let end = interpolate_at_km(&points, &distances, 10.0).unwrap();
        assert_eq!(end, points[2]);
        // À mi-distance du premier segment, la coordonnée est interpolée.
        let middle = interpolate_at_km(&points, &distances, distances[1] / 2000.0).unwrap();
        let expected_lon = (points[0].1 + points[1].1) / 2.0;
        assert!((middle.1 - expected_lon).abs() < 1e-12);
    }
}
