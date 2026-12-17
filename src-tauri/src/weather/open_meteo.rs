//! Acquisition des prévisions auprès d'Open-Meteo.
//!
//! Une requête porte au plus 50 points ; les variables générales et les huit
//! niveaux de pression demandés par le PRD sont regroupés dans chaque lot. Le
//! transport vit dans ce module ; le parsing et la composition de la grille
//! sont des fonctions pures, testables sans réseau.

use std::sync::OnceLock;
use std::time::Duration;

use chrono::{SecondsFormat, Utc};
use reqwest::Client;
use serde_json::Value;

use super::sampling::SampledPoint;
use super::types::{WeatherSample, WeatherSourceDay, WindAtAltitude};

/// Endpoint de prévision Open-Meteo (sans authentification).
pub const FORECAST_ENDPOINT: &str = "https://api.open-meteo.com/v1/forecast";

/// Taille maximale d'un lot de points.
pub(crate) const BATCH_SIZE: usize = 50;

/// Modèle demandé : le choix par défaut d'Open-Meteo, qui combine les meilleurs
/// modèles disponibles pour la date.
const MODEL: &str = "best_match";
const HOUR_START: u8 = 7;
const HOUR_END: u8 = 19;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);

const GENERAL_VARIABLES: [&str; 10] = [
    "temperature_2m",
    "wind_speed_10m",
    "wind_direction_10m",
    "wind_gusts_10m",
    "precipitation",
    "sunshine_duration",
    "weather_code",
    "cloud_cover",
    "snowfall",
    "freezing_level_height",
];

#[derive(Clone, Copy)]
struct PressureLevel {
    hpa: u16,
    direction_variable: &'static str,
    height_variable: &'static str,
    fallback_height_m: f64,
}

/// Niveaux de pression demandés et repli d'altitude (atmosphère standard) si
/// le géopotentiel n'est pas fourni.
const PRESSURE_LEVELS: [PressureLevel; 8] = [
    PressureLevel {
        hpa: 1000,
        direction_variable: "wind_direction_1000hPa",
        height_variable: "geopotential_height_1000hPa",
        fallback_height_m: 110.0,
    },
    PressureLevel {
        hpa: 975,
        direction_variable: "wind_direction_975hPa",
        height_variable: "geopotential_height_975hPa",
        fallback_height_m: 320.0,
    },
    PressureLevel {
        hpa: 950,
        direction_variable: "wind_direction_950hPa",
        height_variable: "geopotential_height_950hPa",
        fallback_height_m: 540.0,
    },
    PressureLevel {
        hpa: 925,
        direction_variable: "wind_direction_925hPa",
        height_variable: "geopotential_height_925hPa",
        fallback_height_m: 760.0,
    },
    PressureLevel {
        hpa: 900,
        direction_variable: "wind_direction_900hPa",
        height_variable: "geopotential_height_900hPa",
        fallback_height_m: 990.0,
    },
    PressureLevel {
        hpa: 850,
        direction_variable: "wind_direction_850hPa",
        height_variable: "geopotential_height_850hPa",
        fallback_height_m: 1_460.0,
    },
    PressureLevel {
        hpa: 800,
        direction_variable: "wind_direction_800hPa",
        height_variable: "geopotential_height_800hPa",
        fallback_height_m: 1_950.0,
    },
    PressureLevel {
        hpa: 700,
        direction_variable: "wind_direction_700hPa",
        height_variable: "geopotential_height_700hPa",
        fallback_height_m: 3_010.0,
    },
];

/// Variables horaires demandées, dans l'ordre transmis à l'API.
pub(crate) fn hourly_variables() -> Vec<&'static str> {
    let mut variables = GENERAL_VARIABLES.to_vec();
    for level in PRESSURE_LEVELS {
        variables.push(level.direction_variable);
        variables.push(level.height_variable);
    }
    variables
}

/// Grille horaire de la journée demandée : 07:00 à 19:00 inclus.
pub(crate) fn hour_labels() -> Vec<String> {
    (HOUR_START..=HOUR_END)
        .map(|hour| format!("{:02}:00", hour))
        .collect()
}

fn join_values<T: std::fmt::Display>(values: impl Iterator<Item = T>) -> String {
    values
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// Construit la requête d'un lot de points.
///
/// L'altitude n'est transmise que si tous les points du lot en ont une : un
/// lot mixte laisse Open-Meteo utiliser son modèle de terrain pour tous, plutôt
/// que d'imposer une altitude fictive aux points sans `ele`.
pub(crate) fn build_query(
    batch: &[SampledPoint],
    date: &str,
    timezone: &str,
) -> Vec<(&'static str, String)> {
    let mut query: Vec<(&'static str, String)> = vec![
        (
            "latitude",
            join_values(batch.iter().map(|sample| sample.lat)),
        ),
        (
            "longitude",
            join_values(batch.iter().map(|sample| sample.lon)),
        ),
        ("hourly", hourly_variables().join(",")),
        ("start_date", date.to_string()),
        ("end_date", date.to_string()),
        ("timezone", timezone.to_string()),
        ("wind_speed_unit", "kmh".to_string()),
        ("precipitation_unit", "mm".to_string()),
        ("temperature_unit", "celsius".to_string()),
    ];
    if batch.iter().all(|sample| sample.elevation_m.is_some()) {
        query.push((
            "elevation",
            join_values(
                batch
                    .iter()
                    .filter_map(|sample| sample.elevation_m),
            ),
        ));
    }
    query
}

fn http_client() -> Result<Client, String> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = Client::builder()
        .user_agent(format!("VisuGPS2/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(5))
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|error| format!("Création du client Open-Meteo impossible : {}", error))?;
    let _ = CLIENT.set(client.clone());
    Ok(client)
}

/// Point issu de la réponse Open-Meteo, avant association au GPX.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ParsedPoint {
    pub elevation_m: Option<f64>,
    pub temperature_c: Vec<Option<f64>>,
    pub wind_kmh: Vec<Option<f64>>,
    pub wind_gust_kmh: Vec<Option<f64>>,
    pub wind_direction_deg: Vec<Option<f64>>,
    pub precipitation_mm: Vec<Option<f64>>,
    pub cloud_cover_pct: Vec<Option<f64>>,
    pub weather_code: Vec<Option<u16>>,
    pub snowfall_cm: Vec<Option<f64>>,
    pub sunshine_duration_s: Vec<Option<f64>>,
    pub freezing_level_m: Vec<Option<f64>>,
    pub levels: Vec<ParsedLevel>,
}

/// Données d'un niveau de pression pour les 13 heures retenues.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ParsedLevel {
    pub hpa: u16,
    pub direction_deg: Vec<Option<f64>>,
    pub height_m: Vec<Option<f64>>,
    pub fallback_height_m: f64,
}

/// Résultat du parsing d'un lot.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ParsedBatch {
    pub points: Vec<ParsedPoint>,
    pub timezone: String,
    pub utc_offset_seconds: i32,
}

fn numeric_series(hourly: &Value, name: &str, indices: &[usize]) -> Vec<Option<f64>> {
    let values = hourly.get(name).and_then(Value::as_array);
    indices
        .iter()
        .map(|index| {
            values
                .and_then(|array| array.get(*index))
                .and_then(Value::as_f64)
        })
        .collect()
}

fn code_series(hourly: &Value, name: &str, indices: &[usize]) -> Vec<Option<u16>> {
    let values = hourly.get(name).and_then(Value::as_array);
    indices
        .iter()
        .map(|index| {
            values
                .and_then(|array| array.get(*index))
                .and_then(Value::as_u64)
                .and_then(|value| u16::try_from(value).ok())
        })
        .collect()
}

fn select_hour_indices(hourly: &Value, date: &str) -> Result<Vec<usize>, String> {
    let times = hourly
        .get("time")
        .and_then(Value::as_array)
        .ok_or_else(|| "Réponse Open-Meteo sans tableau d'heures.".to_string())?;
    let mut indices = Vec::with_capacity((HOUR_END - HOUR_START + 1) as usize);
    for hour in HOUR_START..=HOUR_END {
        let wanted = format!("{}T{:02}:00", date, hour);
        let found = times
            .iter()
            .position(|time| time.as_str() == Some(wanted.as_str()));
        match found {
            Some(index) => indices.push(index),
            None => {
                return Err(format!(
                    "Réponse Open-Meteo incomplète : heure {} absente pour la date {}.",
                    wanted, date
                ));
            }
        }
    }
    Ok(indices)
}

/// Parse la réponse d'un lot et sélectionne les heures 07:00–19:00.
pub(crate) fn parse_forecast_response(
    value: &Value,
    expected_points: usize,
    date: &str,
) -> Result<ParsedBatch, String> {
    if expected_points == 0 {
        return Err("Lot Open-Meteo vide.".to_string());
    }
    let records: Vec<&Value> = match value {
        Value::Array(records) => records.iter().collect(),
        Value::Object(_) => vec![value],
        _ => return Err("Réponse Open-Meteo d'un type inattendu.".to_string()),
    };
    if records.len() != expected_points {
        return Err(format!(
            "Open-Meteo a renvoyé {} points au lieu de {}.",
            records.len(),
            expected_points
        ));
    }

    let mut timezone: Option<String> = None;
    let mut utc_offset_seconds: Option<i32> = None;
    let mut points = Vec::with_capacity(records.len());
    for record in records {
        let timezone_of_point = record
            .get("timezone")
            .and_then(Value::as_str)
            .ok_or_else(|| "Réponse Open-Meteo sans fuseau.".to_string())?
            .to_string();
        let offset = record
            .get("utc_offset_seconds")
            .and_then(Value::as_i64)
            .and_then(|value| i32::try_from(value).ok())
            .ok_or_else(|| "Réponse Open-Meteo sans décalage horaire.".to_string())?;
        if let Some(existing) = &timezone {
            if existing != &timezone_of_point {
                return Err("Réponse Open-Meteo avec plusieurs fuseaux dans un lot.".to_string());
            }
        } else {
            timezone = Some(timezone_of_point);
        }
        if let Some(existing) = utc_offset_seconds {
            if existing != offset {
                return Err(
                    "Réponse Open-Meteo avec plusieurs décalages horaires dans un lot."
                        .to_string(),
                );
            }
        } else {
            utc_offset_seconds = Some(offset);
        }

        let hourly = record
            .get("hourly")
            .ok_or_else(|| "Réponse Open-Meteo sans données horaires.".to_string())?;
        let indices = select_hour_indices(hourly, date)?;
        let levels = PRESSURE_LEVELS
            .iter()
            .map(|level| ParsedLevel {
                hpa: level.hpa,
                direction_deg: numeric_series(
                    hourly,
                    level.direction_variable,
                    &indices,
                ),
                height_m: numeric_series(hourly, level.height_variable, &indices),
                fallback_height_m: level.fallback_height_m,
            })
            .collect();
        points.push(ParsedPoint {
            elevation_m: record.get("elevation").and_then(Value::as_f64),
            temperature_c: numeric_series(hourly, "temperature_2m", &indices),
            wind_kmh: numeric_series(hourly, "wind_speed_10m", &indices),
            wind_gust_kmh: numeric_series(hourly, "wind_gusts_10m", &indices),
            wind_direction_deg: numeric_series(hourly, "wind_direction_10m", &indices),
            precipitation_mm: numeric_series(hourly, "precipitation", &indices),
            cloud_cover_pct: numeric_series(hourly, "cloud_cover", &indices),
            weather_code: code_series(hourly, "weather_code", &indices),
            snowfall_cm: numeric_series(hourly, "snowfall", &indices),
            sunshine_duration_s: numeric_series(hourly, "sunshine_duration", &indices),
            freezing_level_m: numeric_series(hourly, "freezing_level_height", &indices),
            levels,
        });
    }

    Ok(ParsedBatch {
        points,
        timezone: timezone.unwrap_or_default(),
        utc_offset_seconds: utc_offset_seconds.unwrap_or(0),
    })
}

/// Sélectionne le niveau de pression dont l'altitude réelle est la plus proche
/// de celle du point, pour une heure donnée.
///
/// Un niveau sans hauteur géopotentielle prend l'altitude de repli et est
/// marqué `estimated`. Sans altitude de point, aucun niveau n'est retenu.
pub(crate) fn select_wind_at_altitude(
    levels: &[ParsedLevel],
    elevation_m: Option<f64>,
    hour_index: usize,
) -> Option<WindAtAltitude> {
    let reference = elevation_m?;
    let mut best: Option<(f64, f64, u16, bool, f64)> = None;
    for level in levels {
        let Some(direction) = level
            .direction_deg
            .get(hour_index)
            .and_then(|value| *value)
        else {
            continue;
        };
        let from_api = level
            .height_m
            .get(hour_index)
            .and_then(|value| *value);
        let (height, estimated) = match from_api {
            Some(height) => (height, false),
            None => (level.fallback_height_m, true),
        };
        let gap = (height - reference).abs();
        if best
            .map(|(current_gap, _, _, _, _)| gap < current_gap)
            .unwrap_or(true)
        {
            best = Some((gap, height, level.hpa, estimated, direction));
        }
    }
    best.map(
        |(_gap, height, hpa, estimated, direction)| WindAtAltitude {
            direction_deg: direction,
            level_hpa: hpa,
            level_height_m: Some(height),
            gap_m: Some((height - reference).abs()),
            estimated,
        },
    )
}

/// Compose une source-date depuis les échantillons du GPX et les réponses API.
pub(crate) fn compose_source_day(
    samples: &[SampledPoint],
    parsed: &[ParsedPoint],
    timezone: &str,
    utc_offset_seconds: i32,
    gpx_hash: &str,
) -> Result<WeatherSourceDay, String> {
    if samples.len() != parsed.len() {
        return Err(format!(
            "Nombre d'échantillons incohérent : {} sur le GPX, {} dans la météo.",
            samples.len(),
            parsed.len()
        ));
    }
    let hour_count = hour_labels().len();
    let mut output = Vec::with_capacity(samples.len());
    for (sample, point) in samples.iter().zip(parsed) {
        let elevation = sample.elevation_m.or(point.elevation_m);
        let wind_at_altitude = (0..hour_count)
            .map(|hour| select_wind_at_altitude(&point.levels, elevation, hour))
            .collect();
        output.push(WeatherSample {
            distance_m: sample.distance_m,
            lat: sample.lat,
            lon: sample.lon,
            elevation_m: elevation,
            heading_deg: sample.heading_deg,
            marker: sample.marker,
            temperature_c: point.temperature_c.clone(),
            wind_kmh: point.wind_kmh.clone(),
            wind_gust_kmh: point.wind_gust_kmh.clone(),
            wind_direction_deg: point.wind_direction_deg.clone(),
            precipitation_mm: point.precipitation_mm.clone(),
            cloud_cover_pct: point.cloud_cover_pct.clone(),
            weather_code: point.weather_code.clone(),
            snowfall_cm: point.snowfall_cm.clone(),
            sunshine_duration_s: point.sunshine_duration_s.clone(),
            freezing_level_m: point.freezing_level_m.clone(),
            wind_at_altitude,
        });
    }
    if !has_any_data(parsed) {
        return Err(
            "Aucune donnée météo disponible pour cette date (réponse Open-Meteo vide)."
                .to_string(),
        );
    }
    Ok(WeatherSourceDay {
        fetched_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        timezone: timezone.to_string(),
        utc_offset_seconds,
        gpx_hash: gpx_hash.to_string(),
        model: MODEL.to_string(),
        hours: hour_labels(),
        samples: output,
    })
}

/// Vrai dès qu'une valeur générale exploitable est présente.
fn has_any_data(parsed: &[ParsedPoint]) -> bool {
    parsed
        .iter()
        .any(|point| {
            point.temperature_c.iter().any(|value| value.is_some())
                || point.wind_kmh.iter().any(|value| value.is_some())
                || point.precipitation_mm.iter().any(|value| value.is_some())
                || point.weather_code.iter().any(|value| value.is_some())
        })
}

/// Interroge Open-Meteo pour une source et compose sa grille.
pub(crate) async fn fetch_source_day(
    samples: &[SampledPoint],
    date: &str,
    timezone: &str,
    gpx_hash: &str,
) -> Result<WeatherSourceDay, String> {
    if samples.is_empty() {
        return Err("Aucun échantillon de parcours à interroger.".to_string());
    }
    if timezone.trim().is_empty() {
        return Err("Fuseau horaire manquant pour la météo.".to_string());
    }
    let client = http_client()?;
    let mut parsed = Vec::with_capacity(samples.len());
    let mut header: Option<(String, i32)> = None;
    for batch in samples.chunks(BATCH_SIZE) {
        let query = build_query(batch, date, timezone);
        let mut url = reqwest::Url::parse(FORECAST_ENDPOINT)
            .map_err(|error| format!("URL Open-Meteo invalide : {}", error))?;
        {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in &query {
                pairs.append_pair(key, value);
            }
        }
        let response = client
            .get(url)
            .send()
            .await
            .map_err(|error| format!("Open-Meteo indisponible : {}", error))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| format!("Lecture de la réponse Open-Meteo : {}", error))?;
        if !status.is_success() {
            return Err(format!(
                "Open-Meteo a refusé la requête (HTTP {}): {}",
                status,
                body.chars().take(300).collect::<String>()
            ));
        }
        let value: Value = serde_json::from_str(&body)
            .map_err(|error| format!("Réponse Open-Meteo illisible : {}", error))?;
        let batch_parsed = parse_forecast_response(&value, batch.len(), date)?;
        match &header {
            Some((known_timezone, known_offset)) => {
                if known_timezone != &batch_parsed.timezone
                    || *known_offset != batch_parsed.utc_offset_seconds
                {
                    return Err(
                        "Open-Meteo a renvoyé des fuseaux incohérents entre les lots."
                            .to_string(),
                    );
                }
            }
            None => {
                header = Some((
                    batch_parsed.timezone.clone(),
                    batch_parsed.utc_offset_seconds,
                ));
            }
        }
        parsed.extend(batch_parsed.points);
    }
    if !has_any_data(&parsed) {
        return Err(
            "Aucune donnée météo disponible pour cette date (réponse Open-Meteo vide)."
                .to_string(),
        );
    }
    let (timezone, utc_offset_seconds) = header
        .ok_or_else(|| "Réponse Open-Meteo sans en-tête de fuseau.".to_string())?;
    compose_source_day(
        samples,
        &parsed,
        &timezone,
        utc_offset_seconds,
        gpx_hash,
    )
}
