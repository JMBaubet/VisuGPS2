//! Profils de passage d'un groupe.
//!
//! La grille météo est stockée par source et par date, indépendamment des
//! groupes. Un profil combine cette grille avec l'horaire d'un groupe (heure de
//! départ et vitesse linéaire) pour produire les valeurs le long du parcours.
//! Aucun appel réseau n'est effectué : modifier un groupe recalcule seulement
//! le profil à partir du cache.

use chrono::{Duration, NaiveDate, NaiveTime, Timelike};
use serde::Serialize;

use crate::import_gpx::TracePoint;

use super::altimetry::AltimetryElevationPoint;
use super::sampling::{
    apply_summits, sample_route_with_marker_interval, SampledPoint,
};
use super::types::{WeatherGroup, WeatherSample, WeatherSourceDay};

const PROFILE_STEP_M: f64 = 500.0;
const MAX_PROFILE_SAMPLES: f64 = 1_999.0;
const MARKER_STEP_M: f64 = 5_000.0;
const HOUR_START_MINUTES: f64 = 7.0 * 60.0;
const HOUR_END_MINUTES: f64 = 19.0 * 60.0;
const HOURS: usize = 13;

const EXPECTED_HOURS: [&str; HOURS] = [
    "07:00", "08:00", "09:00", "10:00", "11:00", "12:00", "13:00", "14:00", "15:00",
    "16:00", "17:00", "18:00", "19:00",
];

/// Point du profil de passage d'un groupe.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherProfilePoint {
    pub distance_m: f64,
    pub elapsed_seconds: i64,
    /// Date et heure locales de passage, format `YYYY-MM-DDTHH:MM:SS`.
    pub passage_local: String,
    pub passage_utc_ms: i64,
    /// Vrai tous les 5 km (départ compris), pour les widgets de carte.
    pub marker: bool,
    /// Vrai pour un sommet de montée.
    pub summit: bool,
    pub elevation_m: Option<f64>,
    pub temperature_c: Option<f64>,
    pub wind_kmh: Option<f64>,
    pub wind_gust_kmh: Option<f64>,
    pub wind_direction_deg: Option<f64>,
    pub precipitation_mm: Option<f64>,
    pub cloud_cover_pct: Option<f64>,
    pub weather_code: Option<u16>,
}

/// Profil complet d'un groupe pour une date.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherProfile {
    pub trace_id: String,
    pub group_id: u8,
    pub date: String,
    pub variant: String,
    pub departure_local: String,
    pub timezone: String,
    pub utc_offset_seconds: i32,
    pub departure_utc_ms: i64,
    pub total_distance_m: f64,
    pub points: Vec<WeatherProfilePoint>,
    /// Relief lissé de `altimetrie.json`, à sa résolution native.
    pub elevation_profile: Vec<AltimetryElevationPoint>,
}

#[derive(Clone, Copy)]
enum ScalarField {
    Temperature,
    Wind,
    Gust,
    Precipitation,
    Cloud,
}

impl ScalarField {
    fn values<'a>(self, sample: &'a WeatherSample) -> &'a [Option<f64>] {
        match self {
            Self::Temperature => &sample.temperature_c,
            Self::Wind => &sample.wind_kmh,
            Self::Gust => &sample.wind_gust_kmh,
            Self::Precipitation => &sample.precipitation_mm,
            Self::Cloud => &sample.cloud_cover_pct,
        }
    }
}

/// Échantillonne le parcours pour un profil.
///
/// Le pas est de 500 m et augmente sur les très longs parcours pour rester
/// sous 2 000 points ; les marqueurs restent espacés de 5 km, complétés par
/// les sommets de montée.
pub fn sample_profile_route(
    points: &[TracePoint],
    summit_distances_m: &[f64],
) -> Vec<SampledPoint> {
    let total = points
        .last()
        .map(|point| point.distance_m)
        .unwrap_or(0.0)
        .max(0.0);
    let step = if total > 0.0 {
        (total / MAX_PROFILE_SAMPLES).max(PROFILE_STEP_M)
    } else {
        PROFILE_STEP_M
    };
    let mut samples = sample_route_with_marker_interval(points, step, MARKER_STEP_M);
    apply_summits(&mut samples, points, summit_distances_m, false);
    samples
}

/// Construit le profil d'un groupe à partir de sa grille météo.
pub fn build_profile(
    trace_id: &str,
    group: &WeatherGroup,
    date: &str,
    source: &WeatherSourceDay,
    route: &[SampledPoint],
    elevation_profile: Vec<AltimetryElevationPoint>,
) -> Result<WeatherProfile, String> {
    let parsed_date =
        NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| {
            format!(
                "Date météo invalide : « {} » (format YYYY-MM-DD attendu).",
                date
            )
        })?;
    let departure_time =
        NaiveTime::parse_from_str(&group.departure, "%H:%M").map_err(|_| {
            format!(
                "Heure de départ invalide pour le groupe numéro {}.",
                group.id
            )
        })?;
    if !group.speed_kmh.is_finite() || group.speed_kmh <= 0.0 {
        return Err(format!(
            "La vitesse du groupe numéro {} doit être strictement positive.",
            group.id
        ));
    }
    if source.hours.len() != HOURS
        || source
            .hours
            .iter()
            .map(String::as_str)
            .ne(EXPECTED_HOURS)
    {
        return Err(
            "Les heures météo de la source ne couvrent pas la plage 07:00–19:00."
                .to_string(),
        );
    }

    let departure_local = parsed_date.and_time(departure_time);
    let departure_utc_ms = departure_local
        .and_utc()
        .timestamp_millis()
        .saturating_sub(i64::from(source.utc_offset_seconds) * 1_000);
    let total_distance_m = route
        .last()
        .map(|point| point.distance_m)
        .unwrap_or(0.0)
        .max(0.0);

    let mut points = Vec::with_capacity(route.len());
    for sample in route {
        let elapsed_ms = sample.distance_m * 3_600_000.0 / (group.speed_kmh * 1_000.0);
        let elapsed_seconds = (elapsed_ms / 1_000.0).round() as i64;
        let passage = departure_local
            + Duration::milliseconds(elapsed_ms.round() as i64);
        let passage_utc_ms = departure_utc_ms + elapsed_ms.round() as i64;
        let passage_local = passage.format("%Y-%m-%dT%H:%M:%S").to_string();
        let minutes = f64::from(passage.time().num_seconds_from_midnight()) / 60.0;
        let in_window = passage.date() == parsed_date
            && (HOUR_START_MINUTES..=HOUR_END_MINUTES).contains(&minutes);
        let values = if in_window {
            Some((minutes, source))
        } else {
            None
        };

        let value = |field: ScalarField| {
            values.and_then(|(minutes, source)| {
                scalar_at(&source.samples, sample.distance_m, minutes, field)
            })
        };
        let wind_direction_deg = values.and_then(|(minutes, source)| {
            direction_at(&source.samples, sample.distance_m, minutes)
        });
        let weather_code = values.and_then(|(minutes, source)| {
            code_at(&source.samples, sample.distance_m, minutes)
        });

        points.push(WeatherProfilePoint {
            distance_m: sample.distance_m,
            elapsed_seconds,
            passage_local,
            passage_utc_ms,
            marker: sample.marker,
            summit: sample.summit,
            elevation_m: sample.elevation_m,
            temperature_c: value(ScalarField::Temperature),
            wind_kmh: value(ScalarField::Wind),
            wind_gust_kmh: value(ScalarField::Gust),
            wind_direction_deg,
            precipitation_mm: value(ScalarField::Precipitation),
            cloud_cover_pct: value(ScalarField::Cloud),
            weather_code,
        });
    }

    Ok(WeatherProfile {
        trace_id: trace_id.to_string(),
        group_id: group.id,
        date: date.to_string(),
        variant: group.variant.clone(),
        departure_local: departure_local.format("%Y-%m-%dT%H:%M").to_string(),
        timezone: source.timezone.clone(),
        utc_offset_seconds: source.utc_offset_seconds,
        departure_utc_ms,
        total_distance_m,
        points,
        elevation_profile,
    })
}

fn time_bracket(minutes: f64) -> Option<(usize, usize, f64)> {
    if !(HOUR_START_MINUTES..=HOUR_END_MINUTES).contains(&minutes) {
        return None;
    }
    let position = (minutes - HOUR_START_MINUTES) / 60.0;
    if position >= (HOURS - 1) as f64 {
        return Some((HOURS - 1, HOURS - 1, 0.0));
    }
    let lower = position.floor() as usize;
    let fraction = position - lower as f64;
    if fraction < 1e-9 {
        Some((lower, lower, 0.0))
    } else {
        Some((lower, lower + 1, fraction))
    }
}

fn linear_at_time(values: &[Option<f64>], minutes: f64) -> Option<f64> {
    let (lower, upper, fraction) = time_bracket(minutes)?;
    let first = values.get(lower).copied().flatten()?;
    if lower == upper {
        return Some(first);
    }
    let second = values.get(upper).copied().flatten()?;
    Some(first + (second - first) * fraction)
}

fn direction_at_time(values: &[Option<f64>], minutes: f64) -> Option<f64> {
    let (lower, upper, fraction) = time_bracket(minutes)?;
    let first = values.get(lower).copied().flatten()?;
    if lower == upper {
        return Some(first.rem_euclid(360.0));
    }
    let second = values.get(upper).copied().flatten()?;
    Some(interpolate_angle(first, second, fraction))
}

fn interpolate_angle(first: f64, second: f64, fraction: f64) -> f64 {
    let delta = ((second - first + 540.0).rem_euclid(360.0)) - 180.0;
    (first + delta * fraction).rem_euclid(360.0)
}

fn bracket(samples: &[WeatherSample], distance: f64) -> Option<(usize, usize, f64)> {
    if samples.is_empty() {
        return None;
    }
    let last = samples.len() - 1;
    if distance <= samples[0].distance_m {
        return Some((0, 0, 0.0));
    }
    if distance >= samples[last].distance_m {
        return Some((last, last, 0.0));
    }
    let upper = samples.partition_point(|sample| sample.distance_m < distance);
    let lower = upper.checked_sub(1)?;
    let span = samples[upper].distance_m - samples[lower].distance_m;
    if span <= 0.0 {
        return Some((lower, lower, 0.0));
    }
    let fraction = ((distance - samples[lower].distance_m) / span).clamp(0.0, 1.0);
    if fraction < 1e-9 {
        Some((lower, lower, 0.0))
    } else if (1.0 - fraction) < 1e-9 {
        Some((upper, upper, 0.0))
    } else {
        Some((lower, upper, fraction))
    }
}

fn scalar_at(
    samples: &[WeatherSample],
    distance: f64,
    minutes: f64,
    field: ScalarField,
) -> Option<f64> {
    let (lower, upper, fraction) = bracket(samples, distance)?;
    let first = linear_at_time(field.values(&samples[lower]), minutes)?;
    if lower == upper {
        return Some(first);
    }
    let second = linear_at_time(field.values(&samples[upper]), minutes)?;
    Some(first + (second - first) * fraction)
}

fn direction_at(samples: &[WeatherSample], distance: f64, minutes: f64) -> Option<f64> {
    let (lower, upper, fraction) = bracket(samples, distance)?;
    let first = direction_at_time(&samples[lower].wind_direction_deg, minutes)?;
    if lower == upper {
        return Some(first);
    }
    let second = direction_at_time(&samples[upper].wind_direction_deg, minutes)?;
    Some(interpolate_angle(first, second, fraction))
}

fn code_at(samples: &[WeatherSample], distance: f64, minutes: f64) -> Option<u16> {
    let (lower, upper, fraction) = bracket(samples, distance)?;
    let sample = if fraction < 0.5 { &samples[lower] } else { &samples[upper] };
    let hour = ((minutes - HOUR_START_MINUTES) / 60.0)
        .round()
        .clamp(0.0, (HOURS - 1) as f64) as usize;
    sample.weather_code.get(hour).copied().flatten()
}
