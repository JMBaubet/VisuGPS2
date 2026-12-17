//! Échantillonnage du parcours pour la préparation météo.
//!
//! La grille météo est indépendante des groupes : elle est construite à partir
//! des points de la trace, tous les 5 km, avec le départ et l'arrivée. Les
//! distances utilisées sont celles de la trace (distance cumulée 3D), afin que
//! les heures de passage des courbes et de la carte soient cohérentes avec les
//! distances affichées ailleurs dans l'application.

use crate::import_gpx::TracePoint;

/// Pas par défaut de la grille météo.
pub const DEFAULT_STEP_M: f64 = 5_000.0;

/// Demi-fenêtre du cap local (préconisation du PRD §4.3).
const HEADING_WINDOW_M: f64 = 500.0;

/// Point de la grille météo, avant association des valeurs horaires.
#[derive(Clone, Debug, PartialEq)]
pub struct SampledPoint {
    pub distance_m: f64,
    pub lat: f64,
    pub lon: f64,
    pub elevation_m: Option<f64>,
    pub heading_deg: f64,
    pub marker: bool,
}

#[derive(Clone, Debug)]
struct Position {
    lat: f64,
    lon: f64,
    elevation_m: Option<f64>,
}

/// Construit la grille météo d'un parcours.
///
/// Les points sont supposés triés par distance cumulée croissante. Un écart ou
/// une distance non monotone n'est pas corrigé silencieusement par un tri : la
/// grille suit l'ordre fourni.
pub fn sample_route(points: &[TracePoint], step_m: f64) -> Vec<SampledPoint> {
    sample_route_with_marker_interval(points, step_m, step_m)
}

/// Construit une grille de parcours à un pas donné, en marquant les points
/// tous les `marker_step_m` mètres.
///
/// Sert aux profils météo : le calcul suit le parcours tous les 500 m, tandis
/// que les widgets de carte restent espacés de 5 km.
pub fn sample_route_with_marker_interval(
    points: &[TracePoint],
    step_m: f64,
    marker_step_m: f64,
) -> Vec<SampledPoint> {
    if points.is_empty() {
        return Vec::new();
    }
    let step = if step_m.is_finite() && step_m > 0.0 {
        step_m
    } else {
        DEFAULT_STEP_M
    };
    let marker_step = if marker_step_m.is_finite() && marker_step_m > 0.0 {
        marker_step_m
    } else {
        step
    };
    let total = points
        .last()
        .map(|point| point.distance_m)
        .unwrap_or(0.0);
    if points.len() == 1 || total <= 0.0 {
        return vec![SampledPoint {
            distance_m: 0.0,
            lat: points[0].lat,
            lon: points[0].lon,
            elevation_m: points[0].alt,
            heading_deg: 0.0,
            marker: true,
        }];
    }

    let mut targets: Vec<f64> = Vec::new();
    let mut distance = 0.0;
    while distance < total - 1e-6 {
        targets.push(distance);
        distance += step;
    }
    targets.push(total);

    targets
        .into_iter()
        .map(|target| {
            let position = interpolate_position(points, target);
            SampledPoint {
                distance_m: target,
                lat: position.lat,
                lon: position.lon,
                elevation_m: position.elevation_m,
                heading_deg: heading_at(points, target, total),
                marker: is_marker(target, marker_step),
            }
        })
        .collect()
}

fn is_marker(distance_m: f64, step_m: f64) -> bool {
    let ratio = distance_m / step_m;
    (ratio - ratio.round()).abs() < 1e-6
}

fn heading_at(points: &[TracePoint], distance_m: f64, total_m: f64) -> f64 {
    let start = (distance_m - HEADING_WINDOW_M).max(0.0);
    let end = (distance_m + HEADING_WINDOW_M).min(total_m);
    if end - start < 1.0 {
        return 0.0;
    }
    let start_position = interpolate_position(points, start);
    let end_position = interpolate_position(points, end);
    bearing_deg(
        start_position.lat,
        start_position.lon,
        end_position.lat,
        end_position.lon,
    )
}

fn interpolate_position(points: &[TracePoint], target_m: f64) -> Position {
    if target_m <= points[0].distance_m {
        return position_of(&points[0]);
    }
    let last = points.last().expect("au moins un point");
    if target_m >= last.distance_m {
        return position_of(last);
    }
    let index = points.partition_point(|point| point.distance_m < target_m);
    if index == 0 {
        return position_of(&points[0]);
    }
    let previous = &points[index - 1];
    let next = &points[index];
    let span = next.distance_m - previous.distance_m;
    let ratio = if span > 0.0 {
        ((target_m - previous.distance_m) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Position {
        lat: previous.lat + (next.lat - previous.lat) * ratio,
        lon: previous.lon + (next.lon - previous.lon) * ratio,
        elevation_m: match (previous.alt, next.alt) {
            (Some(a), Some(b)) => Some(a + (b - a) * ratio),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        },
    }
}

fn position_of(point: &TracePoint) -> Position {
    Position {
        lat: point.lat,
        lon: point.lon,
        elevation_m: point.alt,
    }
}

fn bearing_deg(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    if (lat1 - lat2).abs() < f64::EPSILON && (lon1 - lon2).abs() < f64::EPSILON {
        return 0.0;
    }
    let phi1 = lat1.to_radians();
    let phi2 = lat2.to_radians();
    let delta_lon = (lon2 - lon1).to_radians();
    let y = delta_lon.sin() * phi2.cos();
    let x = phi1.cos() * phi2.sin() - phi1.sin() * phi2.cos() * delta_lon.cos();
    (y.atan2(x).to_degrees() + 360.0) % 360.0
}
