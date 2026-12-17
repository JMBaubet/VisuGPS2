//! Persistance du fichier `traces/{trace_id}/weather.json`.
//!
//! L'écriture est atomique. Un fichier présent mais illisible, d'une version
//! inconnue ou rattaché à une autre trace **n'est jamais écrasé** : les groupes
//! qu'il contient sont une saisie utilisateur, pas un cache jetable.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::gpx_audit::pipeline::write_atomic;

use super::types::{
    WeatherDay, WeatherDaySummary, WeatherDocument, WeatherDocumentView, WeatherGroup,
    WeatherSourceDay, WeatherSourceSummary, WEATHER_FILE_VERSION,
};

/// Nom du fichier, dans le dossier de la trace principale.
pub const FILE_NAME: &str = "weather.json";

/// Sérialise les mutations weather (groupes et, plus tard, récupérations).
///
/// Le verrou ne couvre que la lecture-modification-écriture : le réseau reste
/// hors section critique.
pub(crate) static WEATHER_WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Chemin du fichier weather d'une trace.
pub fn file_path(mode_dir: &Path, trace_id: &str) -> PathBuf {
    mode_dir
        .join("traces")
        .join(trace_id)
        .join(FILE_NAME)
}

/// Lit le document d'une trace.
///
/// `Ok(None)` signifie simplement que le fichier n'existe pas encore. Toute
/// autre anomalie est une erreur explicite.
pub fn load_document(
    path: &Path,
    trace_id: &str,
) -> Result<Option<WeatherDocument>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("Lecture du fichier météo ({}): {}", path.display(), e))?;
    let document: WeatherDocument = serde_json::from_str(&content)
        .map_err(|e| format!("Fichier météo illisible ({}): {}", path.display(), e))?;
    if document.version != WEATHER_FILE_VERSION {
        return Err(format!(
            "Version du fichier météo non prise en charge ({}).",
            document.version
        ));
    }
    if document.trace_id != trace_id {
        return Err(format!(
            "Le fichier météo appartient à une autre trace (attendu {}, trouvé {}).",
            trace_id, document.trace_id
        ));
    }
    Ok(Some(document))
}

/// Écrit le document atomiquement. Le dossier de la trace est créé au besoin.
pub fn save_document(path: &Path, document: &WeatherDocument) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Création du dossier du fichier météo ({}): {}",
                parent.display(),
                e
            )
        })?;
    }
    let json = serde_json::to_string_pretty(document)
        .map_err(|e| format!("Sérialisation du fichier météo : {}", e))?;
    write_atomic(path, json.as_bytes())
}

/// Projette le document vers l'IPC sans les tableaux météo.
pub fn document_to_view(document: &WeatherDocument) -> WeatherDocumentView {
    let mut groups = document.groups.clone();
    groups.sort_by_key(|group| group.id);
    let days = document
        .days
        .iter()
        .map(|(date, day)| day_summary(date, day))
        .collect();
    WeatherDocumentView {
        version: document.version,
        trace_id: document.trace_id.clone(),
        groups,
        days,
    }
}

/// Réponse d'une trace qui n'a encore aucun fichier weather.
pub fn empty_view(trace_id: &str) -> WeatherDocumentView {
    WeatherDocumentView {
        version: WEATHER_FILE_VERSION,
        trace_id: trace_id.to_string(),
        groups: Vec::new(),
        days: Vec::new(),
    }
}

fn day_summary(date: &str, day: &WeatherDay) -> WeatherDaySummary {
    WeatherDaySummary {
        date: date.to_string(),
        main: day.main.as_ref().map(summary_of),
        alternative: day.alternative.as_ref().map(summary_of),
    }
}

fn summary_of(source: &super::types::WeatherSourceDay) -> WeatherSourceSummary {
    source.summary()
}

/// Nettoie et valide les groupes reçus du frontend.
pub fn normalize_groups(mut groups: Vec<WeatherGroup>) -> Result<Vec<WeatherGroup>, String> {
    if groups.len() > 10 {
        return Err("Un circuit ne peut pas porter plus de 10 groupes météo.".to_string());
    }
    let mut seen = [false; 11];
    for group in &mut groups {
        if !(1..=10).contains(&group.id) {
            return Err(format!(
                "Numéro de groupe invalide : {} (attendu de 1 à 10).",
                group.id
            ));
        }
        if seen[group.id as usize] {
            return Err(format!("Le groupe numéro {} est défini deux fois.", group.id));
        }
        seen[group.id as usize] = true;

        group.captain = group.captain.trim().to_string();
        if group.captain.is_empty() {
            return Err(format!(
                "Le groupe numéro {} doit avoir un prénom de capitaine.",
                group.id
            ));
        }
        if group.captain.chars().count() > 80 {
            return Err(format!(
                "Le prénom du capitaine du groupe numéro {} est trop long (80 caractères maximum).",
                group.id
            ));
        }
        if !is_valid_departure(&group.departure) {
            return Err(format!(
                "Heure de départ invalide pour le groupe numéro {} (format HH:MM attendu).",
                group.id
            ));
        }
        if !group.speed_kmh.is_finite() || group.speed_kmh <= 0.0 {
            return Err(format!(
                "La vitesse du groupe numéro {} doit être strictement positive.",
                group.id
            ));
        }
        if group.variant != "main" && group.variant != "alternative" {
            return Err(format!(
                "Trace invalide pour le groupe numéro {} : « {} ».",
                group.id, group.variant
            ));
        }
    }
    groups.sort_by_key(|group| group.id);
    Ok(groups)
}

fn is_valid_departure(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    let hours: u8 = match value[0..2].parse() {
        Ok(hours) => hours,
        Err(_) => return false,
    };
    let minutes: u8 = match value[3..5].parse() {
        Ok(minutes) => minutes,
        Err(_) => return false,
    };
    hours < 24 && minutes < 60
}

/// Enregistre les groupes sans toucher aux journées déjà récupérées.
pub fn save_groups(
    mode_dir: &Path,
    trace_id: &str,
    groups: Vec<WeatherGroup>,
) -> Result<WeatherDocumentView, String> {
    let normalized = normalize_groups(groups)?;
    let _guard = WEATHER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = file_path(mode_dir, trace_id);
    let mut document =
        load_document(&path, trace_id)?.unwrap_or_else(|| WeatherDocument::new(trace_id));
    document.groups = normalized;
    save_document(&path, &document)?;
    Ok(document_to_view(&document))
}

/// Date de récupération la plus récente du document, toutes sources/dates
/// confondues. Une date illisible est ignorée.
pub fn latest_fetched_at(document: &WeatherDocument) -> Option<String> {
    let mut best: Option<(chrono::DateTime<chrono::FixedOffset>, String)> = None;
    for day in document.days.values() {
        for source in [day.main.as_ref(), day.alternative.as_ref()]
            .into_iter()
            .flatten()
        {
            if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(&source.fetched_at) {
                let replace = best
                    .as_ref()
                    .map(|(current, _)| parsed > *current)
                    .unwrap_or(true);
                if replace {
                    best = Some((parsed, source.fetched_at.clone()));
                }
            }
        }
    }
    best.map(|(_, value)| value)
}

/// Enregistre les données d'une source pour une date, sans toucher aux
/// groupes ni à l'autre source.
///
/// Retourne la vue à renvoyer au frontend et la date de récupération la plus
/// récente du document, destinée au résumé du registre.
pub fn store_source_day(
    mode_dir: &Path,
    trace_id: &str,
    date: &str,
    variant: &str,
    source: WeatherSourceDay,
) -> Result<(WeatherDocumentView, Option<String>), String> {
    if variant != "main" && variant != "alternative" {
        return Err(format!(
            "Source météo invalide : « {} » (main ou alternative attendu).",
            variant
        ));
    }
    let _guard = WEATHER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = file_path(mode_dir, trace_id);
    let mut document =
        load_document(&path, trace_id)?.unwrap_or_else(|| WeatherDocument::new(trace_id));
    let day = document.days.entry(date.to_string()).or_insert(WeatherDay {
        main: None,
        alternative: None,
    });
    if variant == "main" {
        day.main = Some(source);
    } else {
        day.alternative = Some(source);
    }
    save_document(&path, &document)?;
    Ok((
        document_to_view(&document),
        latest_fetched_at(&document),
    ))
}

/// Efface les données météo des sources indiquées, sur toutes les dates.
///
/// Les groupes restent intacts ; une journée qui n'a plus aucune source est
/// retirée. Retourne la date de récupération la plus récente encore présente.
pub fn clear_sources(
    mode_dir: &Path,
    trace_id: &str,
    sources: &[&str],
) -> Result<Option<String>, String> {
    for source in sources {
        if *source != "main" && *source != "alternative" {
            return Err(format!(
                "Source météo invalide : « {} » (main ou alternative attendu).",
                source
            ));
        }
    }
    let _guard = WEATHER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = file_path(mode_dir, trace_id);
    let Some(mut document) = load_document(&path, trace_id)? else {
        return Ok(None);
    };
    let before = document.clone();
    for day in document.days.values_mut() {
        for source in sources {
            match *source {
                "main" => day.main = None,
                "alternative" => day.alternative = None,
                _ => {}
            }
        }
    }
    document
        .days
        .retain(|_, day| day.main.is_some() || day.alternative.is_some());
    if document != before {
        save_document(&path, &document)?;
    }
    Ok(latest_fetched_at(&document))
}
