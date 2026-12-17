//! Persistance des fichiers météo d'une trace.
//!
//! `groupes.json` porte les groupes, `capitaines.json` la liste des prénoms
//! autorisés et `weather_YYYYMMDD.json` les prévisions de chaque date.
//! L'ancien `weather.json`, qui mélangeait groupes et cache, est migré au
//! chargement puis supprimé. L'écriture est atomique ; un fichier illisible,
//! d'une version inconnue ou rattaché à une autre trace n'est jamais écrasé.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::gpx_audit::pipeline::write_atomic;

use super::types::{
    WeatherDay, WeatherDaySummary, WeatherDocument, WeatherDocumentView, WeatherGroup,
    WeatherSourceDay, WeatherSourceSummary, WEATHER_FILE_VERSION,
};

/// Nom du fichier, dans le dossier de la trace principale.
pub const FILE_NAME: &str = "weather.json";

/// Fichier dédié aux groupes de préparation de la trace.
pub const GROUPS_FILE_NAME: &str = "groupes.json";

/// Préfixe des fichiers météo quotidiens (`weather_YYYYMMDD.json`).
pub const DAY_FILE_PREFIX: &str = "weather_";

/// Liste des prénoms de capitaine autorisés pour la trace.
pub const CAPTAINS_FILE_NAME: &str = "capitaines.json";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WeatherGroupsFile {
    version: u32,
    trace_id: String,
    #[serde(default)]
    groups: Vec<WeatherGroup>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WeatherDayFile {
    version: u32,
    trace_id: String,
    date: String,
    #[serde(default)]
    main: Option<WeatherSourceDay>,
    #[serde(default)]
    alternative: Option<WeatherSourceDay>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WeatherCaptainsFile {
    version: u32,
    trace_id: String,
    #[serde(default)]
    captains: Vec<String>,
}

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

/// Dossier de la trace dans le mode actif.
pub fn trace_dir(mode_dir: &Path, trace_id: &str) -> PathBuf {
    mode_dir.join("traces").join(trace_id)
}

/// Chemin du fichier `groupes.json`.
pub fn groups_path(mode_dir: &Path, trace_id: &str) -> PathBuf {
    trace_dir(mode_dir, trace_id).join(GROUPS_FILE_NAME)
}

/// Chemin du fichier météo quotidien, par exemple `weather_20261218.json`.
pub fn day_path(mode_dir: &Path, trace_id: &str, date: &str) -> PathBuf {
    trace_dir(mode_dir, trace_id).join(format!(
        "{}{}.json",
        DAY_FILE_PREFIX,
        date.replace('-', "")
    ))
}

/// Chemin du fichier `capitaines.json`.
pub fn captains_path(mode_dir: &Path, trace_id: &str) -> PathBuf {
    trace_dir(mode_dir, trace_id).join(CAPTAINS_FILE_NAME)
}

/// Date locale au format `YYYY-MM-DD`.
pub fn local_today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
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
#[cfg(test)]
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
#[cfg(test)]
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
#[cfg(test)]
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
    let new_storage = groups_path(mode_dir, trace_id).exists()
        || !list_day_files_unlocked(mode_dir, trace_id)?.is_empty();

    if !new_storage {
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
        return Ok(latest_fetched_at(&document));
    }

    migrate_legacy_storage_unlocked(mode_dir, trace_id)?;
    let files = list_day_files_unlocked(mode_dir, trace_id)?;
    for (date, path) in files {
        let Some(mut day) = load_day_file_unlocked(&path, trace_id, &date)? else {
            continue;
        };
        for source in sources {
            match *source {
                "main" => day.main = None,
                "alternative" => day.alternative = None,
                _ => {}
            }
        }
        if day.main.is_none() && day.alternative.is_none() {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(format!(
                        "Suppression du fichier météo ({}): {}",
                        path.display(),
                        error
                    ));
                }
            }
        } else {
            write_day_file_unlocked(&path, trace_id, &date, &day)?;
        }
    }
    latest_fetched_at_files_unlocked(mode_dir, trace_id)
}

fn date_from_day_file_name(name: &str) -> Option<String> {
    let stem = name
        .strip_prefix(DAY_FILE_PREFIX)?
        .strip_suffix(".json")?;
    if stem.len() != 8 || !stem.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    chrono::NaiveDate::parse_from_str(stem, "%Y%m%d")
        .ok()
        .map(|date| date.format("%Y-%m-%d").to_string())
}

fn list_day_files_unlocked(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<Vec<(String, PathBuf)>, String> {
    let directory = trace_dir(mode_dir, trace_id);
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!(
                "Lecture du dossier météo ({}): {}",
                directory.display(),
                error
            ));
        }
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "Lecture du dossier météo ({}): {}",
                directory.display(),
                error
            )
        })?;
        if !entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false)
        {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(date) = date_from_day_file_name(&name) {
            files.push((date, entry.path()));
        }
    }
    files.sort_by(|first, second| first.0.cmp(&second.0));
    Ok(files)
}

fn write_groups_file_unlocked(
    path: &Path,
    trace_id: &str,
    groups: &[WeatherGroup],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            format!(
                "Création du dossier du fichier météo ({}): {}",
                parent.display(),
                error
            )
        })?;
    }
    let file = WeatherGroupsFile {
        version: WEATHER_FILE_VERSION,
        trace_id: trace_id.to_string(),
        groups: groups.to_vec(),
    };
    let json = serde_json::to_string_pretty(&file)
        .map_err(|error| format!("Sérialisation des groupes météo : {}", error))?;
    write_atomic(path, json.as_bytes())
}

fn write_day_file_unlocked(
    path: &Path,
    trace_id: &str,
    date: &str,
    day: &WeatherDay,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            format!(
                "Création du dossier du fichier météo ({}): {}",
                parent.display(),
                error
            )
        })?;
    }
    let file = WeatherDayFile {
        version: WEATHER_FILE_VERSION,
        trace_id: trace_id.to_string(),
        date: date.to_string(),
        main: day.main.clone(),
        alternative: day.alternative.clone(),
    };
    let json = serde_json::to_string_pretty(&file)
        .map_err(|error| format!("Sérialisation du fichier météo : {}", error))?;
    write_atomic(path, json.as_bytes())
}

fn load_day_file_unlocked(
    path: &Path,
    trace_id: &str,
    date: &str,
) -> Result<Option<WeatherDay>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let content = std::fs::read_to_string(path)
        .map_err(|error| format!("Lecture du fichier météo ({}): {}", path.display(), error))?;
    let file: WeatherDayFile = serde_json::from_str(&content)
        .map_err(|error| format!("Fichier météo illisible ({}): {}", path.display(), error))?;
    if file.version != WEATHER_FILE_VERSION {
        return Err(format!(
            "Version du fichier météo non prise en charge ({}).",
            file.version
        ));
    }
    if file.trace_id != trace_id {
        return Err(format!(
            "Le fichier météo appartient à une autre trace (attendu {}, trouvé {}).",
            trace_id, file.trace_id
        ));
    }
    if file.date != date {
        return Err(format!(
            "Date météo incohérente (attendu {}, trouvé {}).",
            date, file.date
        ));
    }
    Ok(Some(WeatherDay {
        main: file.main,
        alternative: file.alternative,
    }))
}

fn read_all_days_unlocked(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<BTreeMap<String, WeatherDay>, String> {
    let mut days = BTreeMap::new();
    for (date, path) in list_day_files_unlocked(mode_dir, trace_id)? {
        if let Some(day) = load_day_file_unlocked(&path, trace_id, &date)? {
            days.insert(date, day);
        }
    }
    Ok(days)
}

/// Lit le fichier `groupes.json`. Absent, il retourne une liste vide.
pub fn load_groups_file(mode_dir: &Path, trace_id: &str) -> Result<Vec<WeatherGroup>, String> {
    let path = groups_path(mode_dir, trace_id);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|error| format!("Lecture du fichier groupes ({}): {}", path.display(), error))?;
    let file: WeatherGroupsFile = serde_json::from_str(&content)
        .map_err(|error| format!("Fichier groupes illisible ({}): {}", path.display(), error))?;
    if file.version != WEATHER_FILE_VERSION {
        return Err(format!(
            "Version du fichier groupes non prise en charge ({}).",
            file.version
        ));
    }
    if file.trace_id != trace_id {
        return Err(format!(
            "Le fichier groupes appartient à une autre trace (attendu {}, trouvé {}).",
            trace_id, file.trace_id
        ));
    }
    Ok(file.groups)
}

/// Lit le fichier météo d'une date. Absent, il retourne `None`.
pub fn load_day_file(
    mode_dir: &Path,
    trace_id: &str,
    date: &str,
) -> Result<Option<WeatherDay>, String> {
    load_day_file_unlocked(&day_path(mode_dir, trace_id, date), trace_id, date)
}

fn view_from_parts(
    trace_id: &str,
    groups: Vec<WeatherGroup>,
    days: BTreeMap<String, WeatherDay>,
) -> WeatherDocumentView {
    let mut groups = groups;
    groups.sort_by_key(|group| group.id);
    WeatherDocumentView {
        version: WEATHER_FILE_VERSION,
        trace_id: trace_id.to_string(),
        groups,
        days: days
            .iter()
            .map(|(date, day)| day_summary(date, day))
            .collect(),
    }
}

fn current_view_unlocked(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<WeatherDocumentView, String> {
    let groups = load_groups_file(mode_dir, trace_id)?;
    let days = read_all_days_unlocked(mode_dir, trace_id)?;
    Ok(view_from_parts(trace_id, groups, days))
}

fn migrate_legacy_storage_unlocked(mode_dir: &Path, trace_id: &str) -> Result<bool, String> {
    let legacy_path = file_path(mode_dir, trace_id);
    if !legacy_path.exists() {
        return Ok(false);
    }
    let Some(document) = load_document(&legacy_path, trace_id)? else {
        return Ok(false);
    };
    let groups_file = groups_path(mode_dir, trace_id);
    if !groups_file.exists() {
        write_groups_file_unlocked(&groups_file, trace_id, &document.groups)?;
    }
    for (date, day) in &document.days {
        let path = day_path(mode_dir, trace_id, date);
        if !path.exists() {
            write_day_file_unlocked(&path, trace_id, date, day)?;
        }
    }
    match std::fs::remove_file(&legacy_path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Suppression de l'ancien fichier météo ({}): {}",
                legacy_path.display(),
                error
            ));
        }
    }
    Ok(true)
}

fn prune_old_day_files_unlocked(
    mode_dir: &Path,
    trace_id: &str,
    today: &str,
) -> Result<usize, String> {
    let today = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d")
        .map_err(|_| format!("Date de référence invalide : « {} ».", today))?;
    let mut removed = 0;
    for (date, path) in list_day_files_unlocked(mode_dir, trace_id)? {
        let date = chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d")
            .map_err(|_| format!("Date météo invalide : « {} ».", date))?;
        if date >= today {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Suppression du fichier météo ({}): {}",
                    path.display(),
                    error
                ));
            }
        }
    }
    Ok(removed)
}

/// Supprime les fichiers météo dont la date est antérieure à `today`.
pub fn prune_old_day_files(
    mode_dir: &Path,
    trace_id: &str,
    today: &str,
) -> Result<usize, String> {
    let _guard = WEATHER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    prune_old_day_files_unlocked(mode_dir, trace_id, today)
}

fn latest_fetched_at_files_unlocked(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<Option<String>, String> {
    let days = read_all_days_unlocked(mode_dir, trace_id)?;
    let document = WeatherDocument {
        version: WEATHER_FILE_VERSION,
        trace_id: trace_id.to_string(),
        groups: Vec::new(),
        days,
    };
    Ok(latest_fetched_at(&document))
}

/// Charge la vue météo : migration éventuelle de `weather.json`, purge des
/// journées antérieures à `today`, groupes et résumés quotidiens.
pub fn load_view(
    mode_dir: &Path,
    trace_id: &str,
    today: &str,
) -> Result<WeatherDocumentView, String> {
    let _guard = WEATHER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    migrate_legacy_storage_unlocked(mode_dir, trace_id)?;
    prune_old_day_files_unlocked(mode_dir, trace_id, today)?;
    current_view_unlocked(mode_dir, trace_id)
}

/// Enregistre les groupes dans `groupes.json`.
pub fn save_groups_files(
    mode_dir: &Path,
    trace_id: &str,
    groups: Vec<WeatherGroup>,
) -> Result<WeatherDocumentView, String> {
    let normalized = normalize_groups(groups)?;
    let _guard = WEATHER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    migrate_legacy_storage_unlocked(mode_dir, trace_id)?;
    write_groups_file_unlocked(&groups_path(mode_dir, trace_id), trace_id, &normalized)?;
    current_view_unlocked(mode_dir, trace_id)
}

/// Enregistre une source météo dans le fichier quotidien correspondant.
pub fn store_source_day_files(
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
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| format!("Date météo invalide : « {} ».", date))?;
    let _guard = WEATHER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    migrate_legacy_storage_unlocked(mode_dir, trace_id)?;
    let path = day_path(mode_dir, trace_id, date);
    let mut day = load_day_file_unlocked(&path, trace_id, date)?.unwrap_or(WeatherDay {
        main: None,
        alternative: None,
    });
    if variant == "main" {
        day.main = Some(source);
    } else {
        day.alternative = Some(source);
    }
    write_day_file_unlocked(&path, trace_id, date, &day)?;
    let view = current_view_unlocked(mode_dir, trace_id)?;
    let latest = latest_fetched_at_files_unlocked(mode_dir, trace_id)?;
    Ok((view, latest))
}

fn current_groups_unlocked(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<Vec<WeatherGroup>, String> {
    if groups_path(mode_dir, trace_id).exists() {
        return load_groups_file(mode_dir, trace_id);
    }
    let legacy_path = file_path(mode_dir, trace_id);
    match load_document(&legacy_path, trace_id)? {
        Some(document) => Ok(document.groups),
        None => Ok(Vec::new()),
    }
}

fn normalize_captains(captains: Vec<String>) -> Result<Vec<String>, String> {
    if captains.len() > 100 {
        return Err("La liste des capitaines est limitée à 100 prénoms.".to_string());
    }
    let mut normalized = Vec::new();
    for captain in captains {
        let captain = captain.trim().to_string();
        if captain.is_empty() {
            return Err("Un prénom de capitaine ne peut pas être vide.".to_string());
        }
        if captain.chars().count() > 80 {
            return Err(format!(
                "Le prénom « {} » est trop long (80 caractères maximum).",
                captain
            ));
        }
        if !normalized.contains(&captain) {
            normalized.push(captain);
        }
    }
    Ok(normalized)
}

fn write_captains_file_unlocked(
    path: &Path,
    trace_id: &str,
    captains: &[String],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            format!(
                "Création du dossier du fichier météo ({}): {}",
                parent.display(),
                error
            )
        })?;
    }
    let file = WeatherCaptainsFile {
        version: WEATHER_FILE_VERSION,
        trace_id: trace_id.to_string(),
        captains: captains.to_vec(),
    };
    let json = serde_json::to_string_pretty(&file)
        .map_err(|error| format!("Sérialisation des capitaines : {}", error))?;
    write_atomic(path, json.as_bytes())
}

/// Charge la liste des capitaines autorisés.
///
/// Si `capitaines.json` n'existe pas encore, la liste est amorcée avec les
/// prénoms actuellement portés par les groupes de la trace.
pub fn load_captains(mode_dir: &Path, trace_id: &str) -> Result<Vec<String>, String> {
    let path = captains_path(mode_dir, trace_id);
    if path.exists() {
        let content = std::fs::read_to_string(&path).map_err(|error| {
            format!("Lecture du fichier capitaines ({}): {}", path.display(), error)
        })?;
        let file: WeatherCaptainsFile = serde_json::from_str(&content).map_err(|error| {
            format!("Fichier capitaines illisible ({}): {}", path.display(), error)
        })?;
        if file.version != WEATHER_FILE_VERSION {
            return Err(format!(
                "Version du fichier capitaines non prise en charge ({}).",
                file.version
            ));
        }
        if file.trace_id != trace_id {
            return Err(format!(
                "Le fichier capitaines appartient à une autre trace (attendu {}, trouvé {}).",
                trace_id, file.trace_id
            ));
        }
        return Ok(file.captains);
    }

    let mut captains: Vec<String> = current_groups_unlocked(mode_dir, trace_id)?
        .into_iter()
        .map(|group| group.captain.trim().to_string())
        .filter(|captain| !captain.is_empty())
        .collect();
    captains.sort();
    captains.dedup();
    Ok(captains)
}

/// Enregistre la liste des capitaines autorisés.
///
/// Un prénom utilisé par un groupe ne peut pas être retiré de la liste.
pub fn save_captains(
    mode_dir: &Path,
    trace_id: &str,
    captains: Vec<String>,
) -> Result<Vec<String>, String> {
    let normalized = normalize_captains(captains)?;
    let _guard = WEATHER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    migrate_legacy_storage_unlocked(mode_dir, trace_id)?;
    for group in load_groups_file(mode_dir, trace_id)? {
        let captain = group.captain.trim();
        if !captain.is_empty() && !normalized.iter().any(|name| name == captain) {
            return Err(format!(
                "Le capitaine « {} » est utilisé par le groupe {} et ne peut pas être retiré.",
                captain, group.id
            ));
        }
    }
    write_captains_file_unlocked(&captains_path(mode_dir, trace_id), trace_id, &normalized)?;
    Ok(normalized)
}

/// Vérifie que tous les capitaines des groupes figurent dans la liste autorisée.
pub fn validate_group_captains(
    mode_dir: &Path,
    trace_id: &str,
    groups: &[WeatherGroup],
) -> Result<(), String> {
    let captains = load_captains(mode_dir, trace_id)?;
    for group in groups {
        let captain = group.captain.trim();
        if !captain.is_empty() && !captains.iter().any(|name| name == captain) {
            return Err(format!(
                "Le capitaine « {} » du groupe {} ne figure pas dans la liste des capitaines.",
                captain, group.id
            ));
        }
    }
    Ok(())
}
