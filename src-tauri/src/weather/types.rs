//! Contrats du module Météo.
//!
//! Les fichiers météo et les réponses IPC utilisent le camelCase. Les tableaux
//! de valeurs météo sont alignés sur `hours` ; une valeur absente est `None` et
//! n'est jamais extrapolée.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Version courante des formats météo.
pub const WEATHER_FILE_VERSION: u32 = 1;

/// Document persistant d'un circuit.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherDocument {
    pub version: u32,
    pub trace_id: String,
    #[serde(default)]
    pub groups: Vec<WeatherGroup>,
    #[serde(default)]
    pub days: BTreeMap<String, WeatherDay>,
}

impl WeatherDocument {
    /// Document vierge d'une trace, sans aucune donnée récupérée.
    #[cfg(test)]
    pub fn new(trace_id: &str) -> Self {
        Self {
            version: WEATHER_FILE_VERSION,
            trace_id: trace_id.to_string(),
            groups: Vec::new(),
            days: BTreeMap::new(),
        }
    }
}

/// Groupe de préparation d'une sortie.
///
/// `id` est le **cran** du groupe (1 à 10), stable et affiché à l'opérateur :
/// c'est lui que ciblent les raccourcis clavier. Supprimer un groupe libère
/// son cran, sans renuméroter les autres.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherGroup {
    pub id: u8,
    pub captain: String,
    /// Heure de départ locale, au format `HH:MM`.
    pub departure: String,
    /// Vitesse moyenne linéaire, en km/h.
    pub speed_kmh: f64,
    /// Trace utilisée : `main` ou `alternative`.
    pub variant: String,
}

/// Données d'une journée pour une source de trace.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherDay {
    #[serde(default)]
    pub main: Option<WeatherSourceDay>,
    #[serde(default)]
    pub alternative: Option<WeatherSourceDay>,
}

/// Grille météo d'une source pour une date.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSourceDay {
    /// Horodatage UTC de la récupération.
    pub fetched_at: String,
    /// Fuseau dans lequel les heures de la grille sont exprimées.
    pub timezone: String,
    /// Décalage UTC du fuseau pour cette date, en secondes.
    pub utc_offset_seconds: i32,
    /// Empreinte du GPX source au moment de la récupération.
    pub gpx_hash: String,
    /// Modèle demandé à Open-Meteo (`best_match` par défaut).
    pub model: String,
    /// Heures locales de la grille, de 07:00 à 19:00.
    pub hours: Vec<String>,
    /// Échantillons du parcours, triés par distance croissante.
    pub samples: Vec<WeatherSample>,
}

impl WeatherSourceDay {
    /// Résumé échangé avec le frontend : aucune donnée météo volumineuse.
    pub fn summary(&self) -> WeatherSourceSummary {
        WeatherSourceSummary {
            fetched_at: self.fetched_at.clone(),
            timezone: self.timezone.clone(),
            utc_offset_seconds: self.utc_offset_seconds,
            model: self.model.clone(),
            sample_count: self.samples.len(),
        }
    }
}

/// Échantillon du parcours et valeurs horaires associées.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSample {
    pub distance_m: f64,
    pub lat: f64,
    pub lon: f64,
    pub elevation_m: Option<f64>,
    /// Vrai pour les points affichés tous les 5 km (départ compris).
    pub marker: bool,
    /// Vrai pour un sommet issu de l'analyse altimétrique.
    #[serde(default)]
    pub summit: bool,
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
    /// Vent directionnel au niveau de pression le plus proche de l'altitude.
    #[serde(default)]
    pub wind_at_altitude: Vec<Option<WindAtAltitude>>,
}

/// Direction du vent sélectionnée à un niveau de pression.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WindAtAltitude {
    pub direction_deg: f64,
    pub level_hpa: u16,
    pub level_height_m: Option<f64>,
    pub gap_m: Option<f64>,
    /// Vrai lorsque l'altitude du niveau vient d'une valeur de repli.
    pub estimated: bool,
}

/// Résumé d'une source-date, sans les tableaux météo.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSourceSummary {
    pub fetched_at: String,
    pub timezone: String,
    pub utc_offset_seconds: i32,
    pub model: String,
    pub sample_count: usize,
}

/// Résumé d'une journée.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherDaySummary {
    pub date: String,
    pub main: Option<WeatherSourceSummary>,
    pub alternative: Option<WeatherSourceSummary>,
}

/// Réponse de `weather_load` et `weather_save_groups`.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WeatherDocumentView {
    pub version: u32,
    pub trace_id: String,
    pub groups: Vec<WeatherGroup>,
    pub days: Vec<WeatherDaySummary>,
}
