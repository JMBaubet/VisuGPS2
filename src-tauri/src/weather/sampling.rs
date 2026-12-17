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

/// Point de la grille météo, avant association des valeurs horaires.
#[derive(Clone, Debug, PartialEq)]
pub struct SampledPoint {
    pub distance_m: f64,
    pub lat: f64,
    pub lon: f64,
    pub elevation_m: Option<f64>,
    pub marker: bool,
    pub summit: bool,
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
#[cfg(test)]
pub fn sample_route(points: &[TracePoint], step_m: f64) -> Vec<SampledPoint> {
    sample_route_with_marker_interval(points, step_m, step_m)
}

/// Échantillonne la grille météo en ajoutant les sommets.
///
/// Un sommet remplace le point de 5 km le plus proche s'il est à moins de
/// 1,5 km, sinon il est ajouté. Le point conservé est marqué `summit`.
pub fn sample_weather_grid(
    points: &[TracePoint],
    step_m: f64,
    summit_distances_m: &[f64],
) -> Vec<SampledPoint> {
    let mut samples = sample_route_with_marker_interval(points, step_m, step_m);
    apply_summits(&mut samples, points, summit_distances_m, true);
    samples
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
            marker: true,
            summit: false,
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
                marker: is_marker(target, marker_step),
                summit: false,
            }
        })
        .collect()
}

fn is_marker(distance_m: f64, step_m: f64) -> bool {
    let ratio = distance_m / step_m;
    (ratio - ratio.round()).abs() < 1e-6
}

/// Fusionne des sommets dans des points déjà échantillonnés.
///
/// `replace_near_marker` retire le point de 5 km proche (grille météo) ; sinon
/// il ne lui retire que son marqueur (profil dense, qui garde le point pour les
/// courbes).
pub fn apply_summits(
    samples: &mut Vec<SampledPoint>,
    points: &[TracePoint],
    summit_distances_m: &[f64],
    replace_near_marker: bool,
) {
    if samples.is_empty() || summit_distances_m.is_empty() || points.is_empty() {
        return;
    }
    let total = points.last().map(|point| point.distance_m).unwrap_or(0.0);
    const SUMMIT_REPLACE_DISTANCE_M: f64 = 1_500.0;

    for summit_m in summit_distances_m {
        if !summit_m.is_finite() || *summit_m < 0.0 || *summit_m > total + 1e-6 {
            continue;
        }
        let nearest_marker = samples
            .iter()
            .enumerate()
            .filter(|(_, sample)| sample.marker && !sample.summit)
            .min_by(|(_, first), (_, second)| {
                (first.distance_m - summit_m)
                    .abs()
                    .total_cmp(&(second.distance_m - summit_m).abs())
            })
            .map(|(index, sample)| (index, sample.distance_m));

        if let Some((index, distance_m)) = nearest_marker {
            if (distance_m - summit_m).abs() < SUMMIT_REPLACE_DISTANCE_M {
                if replace_near_marker {
                    samples.remove(index);
                } else {
                    samples[index].marker = false;
                }
            }
        }

        if let Some(existing) = samples
            .iter_mut()
            .find(|sample| (sample.distance_m - summit_m).abs() < 0.5)
        {
            existing.marker = true;
            existing.summit = true;
            continue;
        }

        let position = interpolate_position(points, *summit_m);
        samples.push(SampledPoint {
            distance_m: *summit_m,
            lat: position.lat,
            lon: position.lon,
            elevation_m: position.elevation_m,
            marker: true,
            summit: true,
        });
    }

    samples.sort_by(|first, second| first.distance_m.total_cmp(&second.distance_m));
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
