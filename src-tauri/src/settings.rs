use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tauri::{AppHandle, Manager};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use rand::RngCore;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SettingDefinition {
    pub path: String,
    pub description: String,
    #[serde(rename = "documentation")] // anciennement "doc"
    pub documentation: String,
    #[serde(rename = "type")]
    pub setting_type: String,
    pub default: serde_json::Value,
    pub value: serde_json::Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    #[serde(rename = "critical")] // anciennement "critique"
    pub critical: Option<bool>,
    pub unit: Option<String>,
    pub choices: Option<Vec<serde_json::Value>>,
    /// Icône MDI optionnelle pour le drawer (défaut = icône par type côté frontend).
    pub icon: Option<String>,
    pub is_overridden: bool,
}

// --- Métadonnées d'organisation du drawer (table `_meta` du TOML) ----------

/// Métadonnées d'une entrée d'action (non-paramètre) en section système.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ActionEntry {
    pub label: String,
    pub icon: String,
    /// Nom du handler frontend à invoquer (ex: "openModes").
    pub action: String,
}

/// Paramètres communs à toutes les vues (section système du drawer).
#[derive(Debug, Clone, serde::Serialize)]
pub struct SystemMeta {
    /// Groupes racine toujours visibles (ex: "Systeme", "Affichage").
    pub groups: Vec<String>,
    /// Entrées d'action affichées en tête de la section système.
    pub actions: BTreeMap<String, ActionEntry>,
    /// Groupes utilisant un handler spécial au lieu de ParameterCard individuel
    /// (ex: "Affichage.moniteurs" -> "monitors").
    pub handlers: BTreeMap<String, String>,
}

/// Métadonnées d'une vue applicative.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ViewMeta {
    pub label: String,
    pub icon: String,
    /// Catégories (groupes) exposées par cette vue.
    pub groups: Vec<String>,
}

/// Métadonnées d'affichage d'une catégorie (libellé / icône optionnels).
#[derive(Debug, Clone, serde::Serialize)]
pub struct GroupMeta {
    pub label: Option<String>,
    pub icon: Option<String>,
}

/// Organisation complète du drawer, lue depuis la table `_meta` du TOML.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SettingsMeta {
    pub system: SystemMeta,
    /// Clé = nom de la vue (ex: "accueil", "carte"), aligné sur les noms de route.
    pub views: BTreeMap<String, ViewMeta>,
    /// Clé = identifiant de groupe (ex: "Carte.Traces").
    pub groups: BTreeMap<String, GroupMeta>,
}

pub struct SettingsState {
    pub default_toml: toml::Table,
    pub user_overrides: toml::Table,
    pub config_path: PathBuf,
    pub master_key: [u8; 32],
}

// Récupère ou génère la clé maîtresse de chiffrement.
// En mode dev, pour éviter les popups intempestifs du keyring OS sur macOS non-signé,
// on utilise une clé statique de développement. En prod, on utilise le trousseau système.
fn get_or_create_master_key() -> Result<[u8; 32], String> {
    if cfg!(debug_assertions) {
        let key = b"dev_master_key_32_bytes_long_!!!";
        return Ok(*key);
    }

    let entry = keyring::Entry::new("visugps2_master_key", "system")
        .map_err(|e| format!("Erreur keyring : {}", e))?;
    
    match entry.get_password() {
        Ok(password_b64) => {
            let bytes = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, &password_b64)
                .map_err(|e| format!("Erreur décodage clé maîtresse : {}", e))?;
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                Ok(key)
            } else {
                Err("Clé maîtresse corrompue dans le keyring".to_string())
            }
        }
        Err(keyring::Error::NoEntry) => {
            let mut key = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut key);
            let password_b64 = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, &key);
            entry.set_password(&password_b64)
                .map_err(|e| format!("Erreur écriture keyring : {}", e))?;
            Ok(key)
        }
        Err(e) => Err(format!("Erreur lecture keyring : {}", e)),
    }
}

// Chiffre un secret avec AES-256-GCM et renvoie une chaîne Base64 combinant le nonce et le texte chiffré
fn encrypt_secret(plaintext: &str, master_key: &[u8; 32]) -> Result<String, String> {
    let cipher = Aes256Gcm::new(master_key.into());
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|e| format!("Erreur de chiffrement : {}", e))?;
        
    let mut combined = Vec::with_capacity(nonce_bytes.len() + ciphertext.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&ciphertext);
    
    Ok(base64::Engine::encode(&base64::prelude::BASE64_STANDARD, &combined))
}

// Déchiffre un secret à partir de sa représentation Base64
fn decrypt_secret(ciphertext_b64: &str, master_key: &[u8; 32]) -> Result<String, String> {
    let combined = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, ciphertext_b64)
        .map_err(|e| format!("Erreur décodage base64 : {}", e))?;
        
    if combined.len() < 12 {
        return Err("Données chiffrées invalides".to_string());
    }
    
    let (nonce_bytes, ciphertext) = combined.split_at(12);
    let cipher = Aes256Gcm::new(master_key.into());
    let nonce = Nonce::from_slice(nonce_bytes);
    
    let plaintext_bytes = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| format!("Erreur de déchiffrement : {}", e))?;
        
    String::from_utf8(plaintext_bytes)
        .map_err(|e| format!("Erreur encodage UTF-8 : {}", e))
}

// Convertit une valeur TOML en valeur JSON équivalente
fn toml_to_json(val: &toml::Value) -> serde_json::Value {
    match val {
        toml::Value::String(s) => serde_json::Value::String(s.clone()),
        toml::Value::Integer(i) => serde_json::Value::Number((*i).into()),
        toml::Value::Float(f) => {
            if let Some(n) = serde_json::Number::from_f64(*f) {
                serde_json::Value::Number(n)
            } else {
                serde_json::Value::Null
            }
        }
        toml::Value::Boolean(b) => serde_json::Value::Bool(*b),
        toml::Value::Datetime(d) => serde_json::Value::String(d.to_string()),
        toml::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(toml_to_json).collect())
        }
        toml::Value::Table(tbl) => {
            let mut map = serde_json::Map::new();
            for (k, v) in tbl {
                map.insert(k.clone(), toml_to_json(v));
            }
            serde_json::Value::Object(map)
        }
    }
}

// Convertit une valeur JSON en valeur TOML équivalente
fn json_to_toml(val: &serde_json::Value) -> Option<toml::Value> {
    match val {
        serde_json::Value::Null => None,
        serde_json::Value::Bool(b) => Some(toml::Value::Boolean(*b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(toml::Value::Integer(i))
            } else if let Some(f) = n.as_f64() {
                Some(toml::Value::Float(f))
            } else {
                None
            }
        }
        serde_json::Value::String(s) => Some(toml::Value::String(s.clone())),
        serde_json::Value::Array(arr) => {
            let toml_arr: Vec<toml::Value> = arr.iter().filter_map(json_to_toml).collect();
            Some(toml::Value::Array(toml_arr))
        }
        serde_json::Value::Object(obj) => {
            let mut table = toml::Table::new();
            for (k, v) in obj {
                if let Some(toml_v) = json_to_toml(v) {
                    table.insert(k.clone(), toml_v);
                }
            }
            Some(toml::Value::Table(table))
        }
    }
}

// Lit une valeur TOML comme f64, en acceptant indifféremment un entier ou un flottant.
// Nécessaire car `min = 0.5` est un Float et `min = 1` un Integer en TOML, et que l'on
// doit supporter à la fois `int` et `float` côté paramètres.
fn toml_as_f64(val: &toml::Value) -> Option<f64> {
    match val {
        toml::Value::Integer(i) => Some(*i as f64),
        toml::Value::Float(f) => Some(*f),
        _ => None,
    }
}

// Valide qu'une chaîne est une couleur hexadécimale avec canal alpha : #RRGGBBAA.
fn is_hex_alpha(s: &str) -> bool {
    let bytes = s.as_bytes();
    s.len() == 9 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

// Parcourt récursivement le TOML par défaut pour extraire les définitions de paramètres
fn flatten_settings(table: &toml::Table, prefix: &str, acc: &mut Vec<SettingDefinition>) {
    if table.contains_key("type") {
        if let Some(setting_type) = table.get("type").and_then(|v| v.as_str()) {
            let description = table.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let documentation = table.get("documentation")
                .or_else(|| table.get("doc")) // rétro-compatibilité temporaire
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let default_val = if let Some(d) = table.get("default") {
                toml_to_json(d)
            } else {
                serde_json::Value::Null
            };

            let min = table.get("min").and_then(toml_as_f64);
            let max = table.get("max").and_then(toml_as_f64);
            let step = table.get("step").and_then(toml_as_f64);
            let critical = table.get("critical")
                .or_else(|| table.get("critique")) // rétro-compatibilité temporaire
                .and_then(|v| v.as_bool());
            let unit = table.get("unit").and_then(|v| v.as_str()).map(|s| s.to_string());
            let icon = table.get("icon").and_then(|v| v.as_str()).map(|s| s.to_string());
            let choices = table.get("choices").and_then(|v| v.as_array()).map(|arr| {
                arr.iter().map(toml_to_json).collect::<Vec<_>>()
            });

            acc.push(SettingDefinition {
                path: prefix.to_string(),
                description,
                documentation,
                setting_type: setting_type.to_string(),
                default: default_val.clone(),
                value: default_val,
                min,
                max,
                step,
                critical,
                unit,
                choices,
                icon,
                is_overridden: false,
            });
        }
    } else {
        for (k, v) in table {
            // La table `_meta` décrit l'organisation du drawer : ce n'est pas
            // un paramètre, on l'ignore lors du flatten (lue par extract_meta).
            if prefix.is_empty() && k == "_meta" {
                continue;
            }
            if let Some(sub_table) = v.as_table() {
                let next_prefix = if prefix.is_empty() { k.clone() } else { format!("{}.{}", prefix, k) };
                flatten_settings(sub_table, &next_prefix, acc);
            }
        }
    }
}

// Extrait les métadonnées d'organisation (_meta) du TOML par défaut.
// Renvoie une structure vide si la table `_meta` est absente ou mal formée,
// de façon à ne jamais bloquer le démarrage de l'application.
fn extract_meta(default_table: &toml::Table) -> SettingsMeta {
    let empty = SettingsMeta {
        system: SystemMeta {
            groups: Vec::new(),
            actions: BTreeMap::new(),
            handlers: BTreeMap::new(),
        },
        views: BTreeMap::new(),
        groups: BTreeMap::new(),
    };

    let meta = match default_table.get("_meta").and_then(|v| v.as_table()) {
        Some(t) => t,
        None => return empty,
    };

    // --- system ---
    let system = meta.get("system").and_then(|v| v.as_table());
    let system_meta = if let Some(sys) = system {
        let groups = sys.get("groups")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let mut actions = BTreeMap::new();
        if let Some(acts) = sys.get("actions").and_then(|v| v.as_table()) {
            for (key, val) in acts {
                if let Some(entry) = val.as_table() {
                    let label = entry.get("label").and_then(|v| v.as_str()).unwrap_or(key).to_string();
                    let icon = entry.get("icon").and_then(|v| v.as_str()).unwrap_or("mdi-cog").to_string();
                    let action = entry.get("action").and_then(|v| v.as_str()).unwrap_or(key).to_string();
                    actions.insert(key.clone(), ActionEntry { label, icon, action });
                }
            }
        }

        let mut handlers = BTreeMap::new();
        if let Some(hs) = sys.get("handlers").and_then(|v| v.as_table()) {
            for (key, val) in hs {
                if let Some(s) = val.as_str() {
                    handlers.insert(key.clone(), s.to_string());
                }
            }
        }

        SystemMeta { groups, actions, handlers }
    } else {
        empty.system.clone()
    };

    // --- views ---
    let mut views = BTreeMap::new();
    if let Some(views_tbl) = meta.get("views").and_then(|v| v.as_table()) {
        for (name, val) in views_tbl {
            if let Some(v) = val.as_table() {
                let label = v.get("label").and_then(|x| x.as_str()).unwrap_or(name).to_string();
                let icon = v.get("icon").and_then(|x| x.as_str()).unwrap_or("mdi-eye").to_string();
                let groups = v.get("groups")
                    .and_then(|x| x.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                views.insert(name.clone(), ViewMeta { label, icon, groups });
            }
        }
    }

    // --- groups (métadonnées d'affichage des catégories) ---
    let mut groups = BTreeMap::new();
    if let Some(groups_tbl) = meta.get("groups").and_then(|v| v.as_table()) {
        for (id, val) in groups_tbl {
            if let Some(g) = val.as_table() {
                let label = g.get("label").and_then(|x| x.as_str()).map(|s| s.to_string());
                let icon = g.get("icon").and_then(|x| x.as_str()).map(|s| s.to_string());
                groups.insert(id.clone(), GroupMeta { label, icon });
            }
        }
    }

    SettingsMeta { system: system_meta, views, groups }
}

// Lit une valeur TOML par son chemin pointé (ex: "Accueil.nbrCircuits.list")
pub(crate) fn get_toml_value_by_path<'a>(table: &'a toml::Table, path: &str) -> Option<&'a toml::Value> {
    let parts: Vec<&str> = path.split('.').collect();
    let mut current = table;
    for (i, part) in parts.iter().enumerate() {
        if i == parts.len() - 1 {
            return current.get(*part);
        } else {
            current = current.get(*part)?.as_table()?;
        }
    }
    None
}

// Définit une valeur TOML à un chemin pointé, en créant les tables parentes si nécessaire
fn set_toml_value_by_path(table: &mut toml::Table, path: &str, value: toml::Value) {
    let parts: Vec<&str> = path.split('.').collect();
    let mut current = table;
    for (i, part) in parts.iter().enumerate() {
        if i == parts.len() - 1 {
            current.insert(part.to_string(), value);
            return;
        } else {
            if !current.contains_key(*part) {
                current.insert(part.to_string(), toml::Value::Table(toml::Table::new()));
            }
            // Temporairement, on doit s'assurer que c'est bien une table.
            // Si c'était autre chose, on l'écrase avec une table vide.
            if !current.get(*part).unwrap().is_table() {
                current.insert(part.to_string(), toml::Value::Table(toml::Table::new()));
            }
            current = current.get_mut(*part).unwrap().as_table_mut().unwrap();
        }
    }
}

// Supprime une valeur TOML à un chemin pointé
fn remove_toml_value_by_path(table: &mut toml::Table, path: &str) -> bool {
    let parts: Vec<&str> = path.split('.').collect();
    let mut current = table;
    for (i, part) in parts.iter().enumerate() {
        if i == parts.len() - 1 {
            return current.remove(*part).is_some();
        } else {
            if let Some(sub_table) = current.get_mut(*part).and_then(|v| v.as_table_mut()) {
                current = sub_table;
            } else {
                return false;
            }
        }
    }
    false
}

/// Migre les surcharges historiques du support OSM (`Tunnels.Support.*`) vers
/// le namespace partagé `Osm.Fichiers.*`.
///
/// - clé historique seule : la valeur est copiée vers la nouvelle clé ;
/// - nouvelle clé déjà présente : l'ancienne surcharge, devenue morte, est
///   supprimée (la nouvelle clé est prioritaire, comme dans le lecteur) ;
/// - aucune clé : aucun changement.
///
/// Retourne `true` si la table a été modifiée.
fn migrate_legacy_osm_overrides(overrides: &mut toml::Table) -> bool {
    let mut changed = false;
    for (old_path, new_path) in [
        ("Tunnels.Support.dossierPbf", "Osm.Fichiers.dossierPbf"),
        ("Tunnels.Support.tailleMaxPbf", "Osm.Fichiers.tailleMaxPbf"),
    ] {
        let Some(old_value) = get_toml_value_by_path(overrides, old_path).cloned() else {
            continue;
        };
        if get_toml_value_by_path(overrides, new_path).is_none() {
            set_toml_value_by_path(overrides, new_path, old_value);
        }
        remove_toml_value_by_path(overrides, old_path);
        changed = true;
    }
    if changed {
        prune_empty_tables(overrides);
    }
    changed
}

/// Migre les anciennes échelles météo vers leurs sous-ensembles par paramètre.
///
/// Le vent et les rafales partagent désormais l'échelle `Vent` : les anciennes
/// clés `gust*` sont retirées, sans être reportées sur le vent (leurs bornes
/// étaient indépendantes).
fn migrate_legacy_weather_overrides(overrides: &mut toml::Table) -> bool {
    let mut changed = false;
    for (old_path, new_path) in [
        (
            "Weather.Visualisation.Echelles.temperaturePosition",
            "Weather.Visualisation.Echelles.Temperature.position",
        ),
        (
            "Weather.Visualisation.Echelles.temperatureEchelle",
            "Weather.Visualisation.Echelles.Temperature.echelle",
        ),
        (
            "Weather.Visualisation.Echelles.temperatureMin",
            "Weather.Visualisation.Echelles.Temperature.min",
        ),
        (
            "Weather.Visualisation.Echelles.temperatureMax",
            "Weather.Visualisation.Echelles.Temperature.max",
        ),
        (
            "Weather.Visualisation.Echelles.windPosition",
            "Weather.Visualisation.Echelles.Vent.position",
        ),
        (
            "Weather.Visualisation.Echelles.windEchelle",
            "Weather.Visualisation.Echelles.Vent.echelle",
        ),
        (
            "Weather.Visualisation.Echelles.windMin",
            "Weather.Visualisation.Echelles.Vent.min",
        ),
        (
            "Weather.Visualisation.Echelles.windMax",
            "Weather.Visualisation.Echelles.Vent.max",
        ),
        (
            "Weather.Visualisation.Echelles.precipPosition",
            "Weather.Visualisation.Echelles.Precipitations.position",
        ),
        (
            "Weather.Visualisation.Echelles.precipEchelle",
            "Weather.Visualisation.Echelles.Precipitations.echelle",
        ),
        (
            "Weather.Visualisation.Echelles.precipMin",
            "Weather.Visualisation.Echelles.Precipitations.min",
        ),
        (
            "Weather.Visualisation.Echelles.precipMax",
            "Weather.Visualisation.Echelles.Precipitations.max",
        ),
    ] {
        let Some(old_value) = get_toml_value_by_path(overrides, old_path).cloned() else {
            continue;
        };
        if get_toml_value_by_path(overrides, new_path).is_none() {
            set_toml_value_by_path(overrides, new_path, old_value);
        }
        remove_toml_value_by_path(overrides, old_path);
        changed = true;
    }
    for old_path in [
        "Weather.Visualisation.Echelles.gustPosition",
        "Weather.Visualisation.Echelles.gustEchelle",
        "Weather.Visualisation.Echelles.gustMin",
        "Weather.Visualisation.Echelles.gustMax",
    ] {
        if get_toml_value_by_path(overrides, old_path).is_some() {
            remove_toml_value_by_path(overrides, old_path);
            changed = true;
        }
    }
    if changed {
        prune_empty_tables(overrides);
    }
    changed
}

/// Amorce la liste globale des capitaines avec les noms déjà utilisés dans les
/// anciens fichiers par trace (`groupes.json`, `capitaines.json`, `weather.json`).
fn seed_captains_from_legacy_storage(
    mode_dir: &std::path::Path,
    overrides: &mut toml::Table,
) -> bool {
    const PATH: &str = "Weather.Groupes.Capitaines";
    if get_toml_value_by_path(overrides, PATH).is_some() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(mode_dir.join("traces")) else {
        return false;
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let directory = entry.path();
        if !directory.is_dir() {
            continue;
        }
        for file_name in ["capitaines.json", "groupes.json", "weather.json"] {
            let Ok(content) = std::fs::read_to_string(directory.join(file_name)) else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&content) else {
                continue;
            };
            if file_name == "capitaines.json" {
                if let Some(captains) = value.get("captains").and_then(|v| v.as_array()) {
                    names.extend(
                        captains
                            .iter()
                            .filter_map(|item| item.as_str())
                            .map(str::to_string),
                    );
                }
            } else if let Some(groups) = value.get("groups").and_then(|v| v.as_array()) {
                names.extend(
                    groups
                        .iter()
                        .filter_map(|group| group.get("captain").and_then(|v| v.as_str()))
                        .map(str::to_string),
                );
            }
        }
    }
    names.retain(|name| !name.trim().is_empty());
    names.sort();
    names.dedup();
    if names.is_empty() {
        return false;
    }
    set_toml_value_by_path(
        overrides,
        PATH,
        toml::Value::Array(names.into_iter().map(toml::Value::String).collect()),
    );
    true
}

/// Supprime récursivement les tables TOML vides laissées par une migration.
fn prune_empty_tables(table: &mut toml::Table) -> bool {
    let mut changed = false;
    let keys: Vec<String> = table.keys().cloned().collect();
    for key in keys {
        let remove = if let Some(sub_table) = table
            .get_mut(&key)
            .and_then(|value| value.as_table_mut())
        {
            let child_changed = prune_empty_tables(sub_table);
            changed |= child_changed;
            sub_table.is_empty()
        } else {
            false
        };
        if remove {
            table.remove(&key);
            changed = true;
        }
    }
    changed
}

// Génère la liste des paramètres fusionnés (défaut + surcharges)
fn get_merged_settings(
    default_table: &toml::Table,
    overrides_table: &toml::Table,
) -> Vec<SettingDefinition> {
    let mut definitions = Vec::new();
    flatten_settings(default_table, "", &mut definitions);
    
    for def in &mut definitions {
        if let Some(user_val) = get_toml_value_by_path(overrides_table, &def.path) {
            def.is_overridden = true;
            if def.setting_type == "secret" {
                if let Some(ciphertext_b64) = user_val.as_str() {
                    if !ciphertext_b64.is_empty() {
                        def.value = serde_json::Value::String("********".to_string());
                    } else {
                        def.value = serde_json::Value::String("".to_string());
                    }
                }
            } else {
                def.value = toml_to_json(user_val);
            }
        } else {
            def.is_overridden = false;
            if def.setting_type == "secret" {
                if let Some(default_str) = def.default.as_str() {
                    if !default_str.is_empty() {
                        def.value = serde_json::Value::String("********".to_string());
                    } else {
                        def.value = serde_json::Value::String("".to_string());
                    }
                }
            } else {
                def.value = def.default.clone();
            }
        }
    }
    
    definitions
}

// Initialise le state de configuration
/// Résout le chemin du `settings.default.toml` livré.
///
/// En **développement**, le CLI Tauri peut laisser dans `target/debug` une
/// copie de resources obsolète (mise à jour irrégulière entre deux runs) :
/// lire directement la source du projet garantit que les paramètres ajoutés
/// sont visibles sans nettoyage manuel. En release, la ressource bundle est
/// utilisée normalement.
fn resolve_default_toml(app_handle: &AppHandle) -> Result<PathBuf, String> {
    if cfg!(debug_assertions) {
        let dev_path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("settings.default.toml");
        if dev_path.is_file() {
            return Ok(dev_path);
        }
    }
    Ok(app_handle
        .path()
        .resource_dir()
        .map_err(|e| format!("Dossier ressources introuvable : {}", e))?
        .join("settings.default.toml"))
}

pub fn init_settings_state(app_handle: &AppHandle) -> Result<Arc<RwLock<SettingsState>>, String> {
    let default_toml_path = resolve_default_toml(app_handle)?;
        
    let default_toml_str = std::fs::read_to_string(&default_toml_path)
        .map_err(|e| format!("Impossible de lire settings.default.toml dans {:?} : {}", default_toml_path, e))?;
        
    let default_toml: toml::Table = toml::from_str(&default_toml_str)
        .map_err(|e| format!("Erreur de parsing dans settings.default.toml : {}", e))?;

    let is_dev = cfg!(debug_assertions);
    let app_data_dir = app_handle.path().app_data_dir()
        .map_err(|e| format!("Dossier app_data introuvable : {}", e))?;
        
    let active_mode = crate::gestionMode::read_active_mode(&app_data_dir, is_dev);
    let mode_dir = app_data_dir.join(&active_mode);
    
    // Création du répertoire du mode si inexistant
    if !mode_dir.exists() {
        std::fs::create_dir_all(&mode_dir)
            .map_err(|e| format!("Impossible de créer le dossier du mode {:?} : {}", mode_dir, e))?;
    }

    let config_filename = if is_dev { "config-dev.toml" } else { "config.toml" };
    let config_path = mode_dir.join(config_filename);
    
    let mut user_overrides = if config_path.exists() {
        let content = std::fs::read_to_string(&config_path)
            .map_err(|e| format!("Impossible de lire {:?} : {}", config_path, e))?;
        toml::from_str(&content)
            .map_err(|e| format!("Erreur de parsing dans {:?} : {}", config_path, e))?
    } else {
        toml::Table::new()
    };

    // Le dossier et le plafond du support OSM sont passés de
    // `Tunnels.Support.*` à `Osm.Fichiers.*`. La migration est faite au
    // démarrage pour que le drawer affiche les valeurs réellement utilisées ;
    // un échec d'écriture n'empêche pas l'application de démarrer, la table en
    // mémoire étant déjà migrée.
    let migrated_osm = migrate_legacy_osm_overrides(&mut user_overrides);
    let migrated_weather = migrate_legacy_weather_overrides(&mut user_overrides);
    let migrated_captains =
        seed_captains_from_legacy_storage(&mode_dir, &mut user_overrides);
    if migrated_osm || migrated_weather || migrated_captains {
        match toml::to_string(&user_overrides) {
            Ok(toml_str) => {
                if let Err(error) = std::fs::write(&config_path, toml_str) {
                    eprintln!(
                        "[settings] migration des réglages non écrite ({}): {}",
                        config_path.display(),
                        error
                    );
                } else {
                    println!(
                        "[settings] surcharges migrées (OSM={}, météo={}, capitaines={}) dans {}",
                        migrated_osm,
                        migrated_weather,
                        migrated_captains,
                        config_path.display()
                    );
                }
            }
            Err(error) => {
                eprintln!("[settings] sérialisation de la migration : {}", error)
            }
        }
    }

    let master_key = get_or_create_master_key()?;

    Ok(Arc::new(RwLock::new(SettingsState {
        default_toml,
        user_overrides,
        config_path,
        master_key,
    })))
}

// Commande Tauri : Récupère tous les paramètres (avec les secrets masqués)
#[tauri::command]
pub async fn get_settings(
    state: tauri::State<'_, Arc<RwLock<SettingsState>>>,
) -> Result<Vec<SettingDefinition>, String> {
    let state_read = state.read().await;
    Ok(get_merged_settings(&state_read.default_toml, &state_read.user_overrides))
}

// Commande Tauri : Récupère les métadonnées d'organisation du drawer (table `_meta`).
#[tauri::command]
pub async fn get_settings_meta(
    state: tauri::State<'_, Arc<RwLock<SettingsState>>>,
) -> Result<SettingsMeta, String> {
    let state_read = state.read().await;
    Ok(extract_meta(&state_read.default_toml))
}

// Commande Tauri : Met à jour un paramètre
#[tauri::command]
pub async fn update_setting(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<RwLock<SettingsState>>>,
    path: String,
    value: serde_json::Value,
) -> Result<(), String> {
    let mut state_write = state.write().await;
    
    let mut definitions = Vec::new();
    flatten_settings(&state_write.default_toml, "", &mut definitions);
    let def = definitions.iter().find(|d| d.path == path)
        .ok_or_else(|| format!("Paramètre inconnu : {}", path))?;
        
    let toml_val = match def.setting_type.as_str() {
        "int" => {
            let val_i64 = value.as_i64()
                .ok_or_else(|| format!("Valeur invalide pour un entier : {:?}", value))?;

            if let Some(min) = def.min {
                if (val_i64 as f64) < min {
                    return Err(format!("Valeur inférieure au minimum autorisé ({})", min));
                }
            }
            if let Some(max) = def.max {
                if (val_i64 as f64) > max {
                    return Err(format!("Valeur supérieure au maximum autorisé ({})", max));
                }
            }
            toml::Value::Integer(val_i64)
        }
        "float" => {
            let val_f64 = value.as_f64()
                .ok_or_else(|| format!("Valeur invalide pour un décimal : {:?}", value))?;

            // On conserve les bornes et le pas tels quels ; l'arrondi au pas est appliqué
            // côté UI. Ici on valide seulement l'intervalle.
            if let Some(min) = def.min {
                if val_f64 < min {
                    return Err(format!("Valeur inférieure au minimum autorisé ({})", min));
                }
            }
            if let Some(max) = def.max {
                if val_f64 > max {
                    return Err(format!("Valeur supérieure au maximum autorisé ({})", max));
                }
            }
            toml::Value::Float(val_f64)
        }
        "secret" => {
            let val_str = value.as_str()
                .ok_or_else(|| format!("Valeur invalide pour un secret : {:?}", value))?;

            if val_str.is_empty() {
                toml::Value::String("".to_string())
            } else {
                let encrypted = encrypt_secret(val_str, &state_write.master_key)?;
                toml::Value::String(encrypted)
            }
        }
        "bool" => {
            let val_bool = value.as_bool()
                .ok_or_else(|| format!("Valeur invalide pour un booléen : {:?}", value))?;
            toml::Value::Boolean(val_bool)
        }
        // Types `string` et `directory` : texte libre, non chiffré, sans borne
        // (décision 12). Le chemin du dossier est fourni par le sélecteur natif
        // côté frontend, mais reste éditable à la main.
        "string" | "directory" => {
            let val_str = value.as_str()
                .ok_or_else(|| format!("Valeur invalide pour un texte : {:?}", value))?;
            toml::Value::String(val_str.to_string())
        }
        "list" => {
            let val_str = value.as_str()
                .ok_or_else(|| format!("Valeur invalide pour une liste (chaîne attendue) : {:?}", value))?
                .to_string();
            // Si des choix sont définis, on restreint la valeur à cet ensemble.
            if let Some(choices) = &def.choices {
                let allowed = choices.iter().any(|c| c.as_str() == Some(val_str.as_str()));
                if !allowed {
                    return Err(format!("Valeur '{}' non autorisée pour cette liste", val_str));
                }
            }
            toml::Value::String(val_str)
        }
        "string_list" => {
            let items = value.as_array().ok_or_else(|| {
                format!(
                    "Valeur invalide pour une liste de noms (tableau attendu) : {:?}",
                    value
                )
            })?;
            if items.len() > 100 {
                return Err("La liste est limitée à 100 noms.".to_string());
            }
            let mut names = Vec::new();
            for item in items {
                let name = item
                    .as_str()
                    .ok_or_else(|| "Chaque entrée doit être un texte.".to_string())?
                    .trim();
                if name.is_empty() {
                    return Err("Un nom de la liste ne peut pas être vide.".to_string());
                }
                if name.chars().count() > 80 {
                    return Err(format!(
                        "Le nom « {} » est trop long (80 caractères maximum).",
                        name
                    ));
                }
                if !names.iter().any(|existing: &String| existing == name) {
                    names.push(name.to_string());
                }
            }
            names.sort();
            toml::Value::Array(
                names
                    .into_iter()
                    .map(toml::Value::String)
                    .collect(),
            )
        }
        "rgba" | "material_primary" | "material_extended" => {
            // Toutes les couleurs sont stockées au format hexadécimal avec alpha : #RRGGBBAA.
            let val_str = value.as_str()
                .ok_or_else(|| format!("Valeur couleur invalide (chaîne hex attendue) : {:?}", value))?;
            if !is_hex_alpha(val_str) {
                return Err("Couleur invalide : format attendu #RRGGBBAA".to_string());
            }
            toml::Value::String(val_str.to_string())
        }
        // Référence d'étiquette `dossier|base` (base sans suffixe d'orientation).
        // Le set Distance n'accepte que les bases `km-*`, les autres les refusent ;
        // la variante `center` doit exister dans le catalogue fusionné.
        "label" => {
            let val_str = value.as_str()
                .ok_or_else(|| format!("Valeur invalide pour une étiquette : {:?}", value))?;
            let require_km = def.path.contains(".Distance.");
            crate::etiquettes_catalog::validate_label_reference(&app, val_str, require_km)?;
            toml::Value::String(val_str.to_string())
        }
        _ => {
            // Fall-through générique pour les types non strictement validés (ex: "monitor").
            if let Some(toml_v) = json_to_toml(&value) {
                toml_v
            } else {
                return Err(format!("Type de valeur non supporté : {:?}", value));
            }
        }
    };
    
    set_toml_value_by_path(&mut state_write.user_overrides, &path, toml_val);
    
    let toml_str = toml::to_string(&state_write.user_overrides)
        .map_err(|e| format!("Erreur sérialisation TOML : {}", e))?;
    std::fs::write(&state_write.config_path, toml_str)
        .map_err(|e| format!("Erreur écriture fichier configuration : {}", e))?;
        
    Ok(())
}

// Commande Tauri : Réinitialise un paramètre à sa valeur par défaut (suppression de la surcharge)
#[tauri::command]
pub async fn reset_setting(
    state: tauri::State<'_, Arc<RwLock<SettingsState>>>,
    path: String,
) -> Result<(), String> {
    let mut state_write = state.write().await;
    
    remove_toml_value_by_path(&mut state_write.user_overrides, &path);
    
    let toml_str = toml::to_string(&state_write.user_overrides)
        .map_err(|e| format!("Erreur sérialisation TOML : {}", e))?;
    std::fs::write(&state_write.config_path, toml_str)
        .map_err(|e| format!("Erreur écriture fichier configuration : {}", e))?;
        
    Ok(())
}

// Commande Tauri : Récupère la valeur effective d'un paramètre (déchiffrée si c'est un secret) pour l'usage interne de l'app
#[tauri::command]
pub async fn get_setting_value(
    state: tauri::State<'_, Arc<RwLock<SettingsState>>>,
    path: String,
) -> Result<serde_json::Value, String> {
    let state_read = state.read().await;
    
    if let Some(user_val) = get_toml_value_by_path(&state_read.user_overrides, &path) {
        let mut definitions = Vec::new();
        flatten_settings(&state_read.default_toml, "", &mut definitions);
        if let Some(def) = definitions.iter().find(|d| d.path == path) {
            if def.setting_type == "secret" {
                if let Some(ciphertext_b64) = user_val.as_str() {
                    if ciphertext_b64.is_empty() {
                        return Ok(serde_json::Value::String("".to_string()));
                    }
                    let decrypted = decrypt_secret(ciphertext_b64, &state_read.master_key)?;
                    return Ok(serde_json::Value::String(decrypted));
                }
            }
        }
        return Ok(toml_to_json(user_val));
    }
    
    let mut definitions = Vec::new();
    flatten_settings(&state_read.default_toml, "", &mut definitions);
    if let Some(def) = definitions.iter().find(|d| d.path == path) {
        return Ok(def.default.clone());
    }

    Err(format!("Paramètre inconnu : {}", path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lit le vrai `settings.default.toml` livré avec l'application et valide
    /// que la table `_meta` est correctement extraite et correctement exclue
    /// du flatten des paramètres.
    #[test]
    fn meta_is_extracted_and_excluded_from_flatten() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        // 1. `_meta` ne doit pas générer de paramètres fantômes.
        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        assert!(
            !defs.iter().any(|d| d.path.starts_with("_meta")),
            "la table `_meta` ne doit pas produire de paramètres"
        );
        assert!(
            defs.iter().any(|d| d.path == "Systeme.Key.mapBox"),
            "les paramètres réels doivent toujours être présents"
        );
        // La clé MapBox doit être marquée critique (drapeau `critical = true`
        // du TOML), pour que le drawer l'affiche en orange.
        let mapbox = defs.iter().find(|d| d.path == "Systeme.Key.mapBox").unwrap();
        assert_eq!(mapbox.critical, Some(true), "Systeme.Key.mapBox doit être critique");
        // Les deux clés OpenRouteService ont migré de `Audit.OpenRouteService.*`
        // vers le groupe système `Systeme.Key` (regroupement des licences) :
        // elles y restent chiffrées et critiques.
        for path in [
            "Systeme.Key.openRouteServiceClePrimaire",
            "Systeme.Key.openRouteServiceCleSecondaire",
        ] {
            let def = defs
                .iter()
                .find(|d| d.path == path)
                .unwrap_or_else(|| panic!("paramètre `{path}` absent de settings.default.toml"));
            assert_eq!(def.setting_type, "secret", "`{path}` doit rester un secret");
            assert_eq!(def.critical, Some(true), "`{path}` doit être critique");
        }
        assert!(
            !defs.iter().any(|d| d.path.starts_with("Audit.OpenRouteService.")),
            "les clés OpenRouteService ne doivent plus vivre sous `Audit.*`"
        );

        // 2. Les métadonnées sont extraites.
        let meta = extract_meta(&table);
        // Les groupes système sont les catégories réellement affichées
        // (sous-groupes porteurs de paramètres, pas les racines nues).
        assert!(meta.system.groups.contains(&"Systeme.Key".to_string()));
        assert!(
            meta.system.groups.contains(&"Affichage.moniteurs".to_string()),
            "groups système = {:?}",
            meta.system.groups
        );
        // Action système « Modes d'exécution ».
        let modes = meta.system.actions.get("modes").expect("action 'modes' déclarée");
        assert_eq!(modes.action, "openModes");
        // Handler spécial pour les moniteurs (clé quotée contenant un point).
        assert_eq!(
            meta.system.handlers.get("Affichage.moniteurs"),
            Some(&"monitors".to_string())
        );
        // Métadonnée de catégorie pour une clé quotée.
        assert_eq!(
            meta.groups.get("Affichage.moniteurs").and_then(|g| g.label.as_deref()),
            Some("Configuration des fenêtres")
        );
        // Au moins la vue `accueil` est déclarée.
        assert!(meta.views.contains_key("accueil"));
    }

    /// Livrable 6 — le namespace `Audit.*` est déclaré, cohérent avec sa vue
    /// `_meta`, et le namespace `Nettoyage.*` de l'ancien module a disparu.
    #[test]
    fn audit_namespace_is_declared_and_consistent() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        let meta = extract_meta(&table);

        // 1. La vue `/audit` est déclarée, avec son libellé et son icône.
        let audit = meta.views.get("audit").expect("vue `audit` déclarée");
        assert_eq!(audit.label, "Audit GPX");

        // 2. Chaque groupe de la vue a sa métadonnée d'affichage — et
        //    réciproquement, aucun groupe `Audit.*` n'est orphelin.
        for group in &audit.groups {
            let g = meta
                .groups
                .get(group)
                .unwrap_or_else(|| panic!("groupe `{}` déclaré dans la vue audit sans métadonnée", group));
            assert!(g.label.is_some(), "groupe `{}` sans libellé", group);
        }

        // 3. Chaque paramètre `Audit.*` appartient à un groupe de la vue.
        //    Les 2 clés OpenRouteService n'en font plus partie : elles vivent
        //    dans le groupe système `Systeme.Key` (licences regroupées).
        let audit_defs: Vec<_> = defs.iter().filter(|d| d.path.starts_with("Audit.")).collect();
        assert_eq!(audit_defs.len(), 9, "9 paramètres `Audit.*` attendus");
        for def in &audit_defs {
            let group = def.path.split('.').take(2).collect::<Vec<_>>().join(".");
            assert!(
                audit.groups.contains(&group),
                "paramètre `{}` rattaché au groupe `{}`, absent de la vue audit",
                def.path,
                group
            );
        }

        // 4. Le type `string` (décision 12) est bien déclaré sur le nom d'export.
        let nom = audit_defs
            .iter()
            .find(|d| d.path == "Audit.Application.nom")
            .expect("paramètre `Audit.Application.nom` déclaré");
        assert_eq!(nom.setting_type, "string");

        // 5. Aucun reliquat du namespace de l'ancien module.
        assert!(
            !defs.iter().any(|d| d.path.starts_with("Nettoyage.")),
            "aucun paramètre `Nettoyage.*` ne doit subsister"
        );
        assert!(
            !meta.views.contains_key("nettoyage"),
            "la vue `nettoyage` ne doit plus être déclarée"
        );
    }

    /// Le namespace `Multiride.*` est déclaré et cohérent avec sa vue `_meta` :
    /// chaque groupe affiché a sa métadonnée, et chaque paramètre appartient à
    /// un groupe de la vue — un paramètre hors `_meta` serait invisible dans le
    /// drawer.
    #[test]
    fn multiride_namespace_is_declared_and_consistent() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        let meta = extract_meta(&table);

        // 1. La vue `/multiride` est déclarée, avec son libellé.
        let multiride = meta
            .views
            .get("multiride")
            .expect("vue `multiride` déclarée");
        assert_eq!(multiride.label, "Passages multiples");

        // 2. Chaque groupe de la vue a sa métadonnée d'affichage.
        for group in &multiride.groups {
            let g = meta.groups.get(group).unwrap_or_else(|| {
                panic!("groupe `{}` déclaré dans la vue multiride sans métadonnée", group)
            });
            assert!(g.label.is_some(), "groupe `{}` sans libellé", group);
        }

        // 3. Les 4 paramètres de détection de la spécification, tous rattachés
        //    à un groupe de la vue.
        let multiride_defs: Vec<_> = defs
            .iter()
            .filter(|d| d.path.starts_with("Multiride."))
            .collect();
        assert_eq!(
            multiride_defs.len(),
            4,
            "4 paramètres `Multiride.*` attendus : {:?}",
            multiride_defs.iter().map(|d| &d.path).collect::<Vec<_>>()
        );
        for def in &multiride_defs {
            let group = def.path.split('.').take(2).collect::<Vec<_>>().join(".");
            assert!(
                multiride.groups.contains(&group),
                "paramètre `{}` rattaché au groupe `{}`, absent de la vue multiride",
                def.path,
                group
            );
            assert_eq!(def.setting_type, "int", "`{}` doit être un entier", def.path);
            assert_eq!(def.unit.as_deref(), Some("m"), "`{}` s'exprime en mètres", def.path);
        }

        // 4. Bornes par défaut de la spécification.
        let tolerance = multiride_defs
            .iter()
            .find(|d| d.path == "Multiride.Detection.tolerance")
            .expect("paramètre `Multiride.Detection.tolerance` déclaré");
        assert_eq!(tolerance.default.as_i64(), Some(10));
        let fusion = multiride_defs
            .iter()
            .find(|d| d.path == "Multiride.Detection.fusionReferences")
            .expect("paramètre `Multiride.Detection.fusionReferences` déclaré");
        assert_eq!(fusion.default.as_i64(), Some(100));
        assert_eq!(
            fusion.min,
            Some(0.0),
            "0 doit être admis : il désactive les fusions automatiques"
        );
    }

    /// Le namespace `Altimetrie.*` est déclaré et cohérent avec sa vue `_meta`.
    ///
    /// La vue `/altimetrie` porte ses cinq groupes ; chaque paramètre doit
    /// être rattaché à l'un d'eux, sans quoi il serait invisible dans le drawer.
    #[test]
    fn altimetrie_namespace_is_declared_and_consistent() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        let meta = extract_meta(&table);

        // 1. La vue `/altimetrie` est déclarée, avec son libellé.
        let altimetrie = meta
            .views
            .get("altimetrie")
            .expect("vue `altimetrie` déclarée");
        assert_eq!(altimetrie.label, "Altimétrie");

        // 2. Chaque groupe de la vue a sa métadonnée d'affichage.
        for group in &altimetrie.groups {
            let g = meta.groups.get(group).unwrap_or_else(|| {
                panic!("groupe `{}` déclaré dans la vue altimetrie sans métadonnée", group)
            });
            assert!(g.label.is_some(), "groupe `{}` sans libellé", group);
        }

        // 3. Les 14 paramètres de traitement et les 2 de visualisation, tous
        //    rattachés à un groupe affiché. (Le pas de déplacement des bornes a
        //    disparu avec le glissement en pixels : la carte projette désormais
        //    le curseur sur la trace. La largeur du tracé sélectionné a suivi :
        //    la sélection reprend la largeur de la trace, le liseré en plus.)
        let altimetrie_defs: Vec<_> = defs
            .iter()
            .filter(|d| d.path.starts_with("Altimetrie."))
            .collect();
        assert_eq!(
            altimetrie_defs.len(),
            19,
            "19 paramètres `Altimetrie.*` attendus : {:?}",
            altimetrie_defs.iter().map(|d| &d.path).collect::<Vec<_>>()
        );
        for def in &altimetrie_defs {
            let group = def.path.split('.').take(2).collect::<Vec<_>>().join(".");
            assert!(
                altimetrie.groups.contains(&group),
                "paramètre `{}` rattaché au groupe `{}`, absent de la vue altimetrie",
                def.path,
                group
            );
        }

        // 4. Types et défauts structurants.
        let step = altimetrie_defs
            .iter()
            .find(|d| d.path == "Altimetrie.Preparation.pasEchantillonnage")
            .expect("paramètre `pasEchantillonnage` déclaré");
        assert_eq!(step.setting_type, "int");
        assert_eq!(step.default.as_i64(), Some(50));
        assert_eq!(step.min, Some(2.0));
        assert_eq!(step.max, Some(200.0));
        assert_eq!(step.unit.as_deref(), Some("m"));

        let seuil = altimetrie_defs
            .iter()
            .find(|d| d.path == "Altimetrie.Detection.seuilMontee")
            .expect("paramètre `seuilMontee` déclaré");
        assert_eq!(seuil.setting_type, "float");
        assert_eq!(seuil.default.as_f64(), Some(0.5));

        let renforce = altimetrie_defs
            .iter()
            .find(|d| d.path == "Altimetrie.Lissage.lissageRenforce")
            .expect("paramètre `lissageRenforce` déclaré");
        assert_eq!(renforce.setting_type, "bool");
        assert_eq!(renforce.default.as_bool(), Some(true));

        // 5. Les réglages de visualisation ont leurs bornes et leur couleur.
        let largeur = altimetrie_defs
            .iter()
            .find(|d| d.path == "Altimetrie.Visualisation.largeurTrace")
            .expect("paramètre `largeurTrace` déclaré");
        assert_eq!(largeur.setting_type, "int");
        assert_eq!(largeur.default.as_i64(), Some(5));
        assert_eq!(largeur.min, Some(2.0));
        assert_eq!(largeur.max, Some(10.0));
        assert_eq!(largeur.unit.as_deref(), Some("px"));

        let colorer_pentes = altimetrie_defs
            .iter()
            .find(|d| d.path == "Altimetrie.Visualisation.colorerPentes")
            .expect("paramètre `colorerPentes` déclaré");
        assert_eq!(colorer_pentes.setting_type, "bool");
        assert_eq!(colorer_pentes.default.as_bool(), Some(true));

        // 6. Les valeurs 0 qui désactivent une étape sont admises.
        for path in [
            "Altimetrie.Preparation.seuilAntiPic",
            "Altimetrie.Detection.ecartFusion",
            "Altimetrie.Segments.longueurMin",
        ] {
            let def = altimetrie_defs
                .iter()
                .find(|d| d.path == path)
                .unwrap_or_else(|| panic!("paramètre `{path}` déclaré"));
            assert_eq!(def.min, Some(0.0), "`{path}` doit admettre 0");
        }
    }

    /// Le namespace `Tunnels.*` est déclaré et cohérent avec `_meta`.
    ///
    /// Les réglages sont accessibles depuis la vue Altimétrie **et** depuis
    /// l'Accueil (l'icône grise de la carte ouvre le drawer Paramètres). Chaque
    /// paramètre doit être rattaché à l'un des deux groupes, sans quoi il serait
    /// invisible.
    #[test]
    fn tunnels_namespace_is_declared_and_consistent() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        let meta = extract_meta(&table);

        // 1. Les deux vues déclarent les deux groupes, avec leur métadonnée.
        for view_name in ["accueil", "altimetrie"] {
            let view = meta
                .views
                .get(view_name)
                .unwrap_or_else(|| panic!("vue `{}` déclarée", view_name));
            for group in ["Tunnels.Detection", "Tunnels.Support"] {
                assert!(
                    view.groups
                        .iter()
                        .any(|candidate| candidate.as_str() == group),
                    "vue `{}` sans groupe `{}`",
                    view_name,
                    group
                );
                let metadata = meta
                    .groups
                    .get(group)
                    .unwrap_or_else(|| panic!("groupe `{}` sans métadonnée", group));
                assert!(
                    metadata.label.is_some(),
                    "groupe `{}` sans libellé",
                    group
                );
            }
        }

        // 2. Huit paramètres, tous rattachés aux deux vues.
        let tunnel_defs: Vec<_> = defs
            .iter()
            .filter(|definition| definition.path.starts_with("Tunnels."))
            .collect();
        assert_eq!(
            tunnel_defs.len(),
            8,
            "8 paramètres `Tunnels.*` attendus : {:?}",
            tunnel_defs.iter().map(|d| &d.path).collect::<Vec<_>>()
        );
        for definition in &tunnel_defs {
            let group = definition
                .path
                .split('.')
                .take(2)
                .collect::<Vec<_>>()
                .join(".");
            assert!(
                meta.views["altimetrie"].groups.contains(&group),
                "paramètre `{}` absent de la vue altimetrie",
                definition.path
            );
            assert!(
                meta.views["accueil"].groups.contains(&group),
                "paramètre `{}` absent de la vue accueil",
                definition.path
            );
        }

        // 3. Types, bornes et défauts structurants.
        let distance = tunnel_defs
            .iter()
            .find(|definition| definition.path == "Tunnels.Detection.distanceTolerance")
            .expect("paramètre `distanceTolerance` déclaré");
        assert_eq!(distance.setting_type, "int");
        assert_eq!(distance.default.as_i64(), Some(20));
        assert_eq!(distance.min, Some(5.0));
        assert_eq!(distance.max, Some(50.0));
        assert_eq!(distance.unit.as_deref(), Some("m"));

        let min_length = tunnel_defs
            .iter()
            .find(|definition| definition.path == "Tunnels.Detection.minLength")
            .expect("paramètre `minLength` déclaré");
        assert_eq!(min_length.setting_type, "int");
        assert_eq!(min_length.default.as_i64(), Some(25));
        assert_eq!(min_length.min, Some(10.0));
        assert_eq!(min_length.max, Some(100.0));
        assert_eq!(min_length.unit.as_deref(), Some("m"));

        let merge = tunnel_defs
            .iter()
            .find(|definition| definition.path == "Tunnels.Detection.mergeGap")
            .expect("paramètre `mergeGap` déclaré");
        assert_eq!(merge.setting_type, "int");
        assert_eq!(merge.default.as_i64(), Some(100));
        assert_eq!(merge.min, Some(25.0));
        assert_eq!(merge.max, Some(250.0));

        let active = tunnel_defs
            .iter()
            .find(|definition| definition.path == "Tunnels.Support.actif")
            .expect("paramètre `actif` déclaré");
        assert_eq!(active.setting_type, "bool");
        assert_eq!(active.default.as_bool(), Some(true));
    }

    /// Le namespace `Osm.*` est déclaré et cohérent avec `_meta`.
    ///
    /// Les fichiers OSM sont partagés par les modules Tunnels et Communes : leur
    /// gestion vit dans les paramètres de la vue `accueil`, où se trouve
    /// l'icône d'état de la toolbar. Le dossier et le plafond ont migré depuis
    /// `Tunnels.Support.*` ; les anciennes surcharges restent lues par
    /// `gpx_tunnels::params::support_from_settings`.
    #[test]
    fn osm_namespace_is_declared_and_consistent() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        let meta = extract_meta(&table);

        // 1. Les deux groupes sont rattachés à l'accueil, avec leur métadonnée.
        let view = meta
            .views
            .get("accueil")
            .expect("vue `accueil` déclarée");
        for group in ["Osm.Fichiers", "Osm.Validite"] {
            assert!(
                view.groups.iter().any(|candidate| candidate.as_str() == group),
                "vue `accueil` sans groupe `{}`",
                group
            );
            let metadata = meta
                .groups
                .get(group)
                .unwrap_or_else(|| panic!("groupe `{}` sans métadonnée", group));
            assert!(metadata.label.is_some(), "groupe `{}` sans libellé", group);
            assert!(metadata.icon.is_some(), "groupe `{}` sans icône", group);
        }

        // 2. Les réglages OSM ne sont pas exposés dans l'Altimétrie : ils sont
        //    gérés depuis l'Accueil, aux côtés de l'icône d'état.
        let altimetrie = meta
            .views
            .get("altimetrie")
            .expect("vue `altimetrie` déclarée");
        assert!(
            !altimetrie
                .groups
                .iter()
                .any(|group| group.starts_with("Osm.")),
            "les groupes `Osm.*` ne doivent pas apparaître dans l'Altimétrie"
        );

        // 3. Quatre paramètres, tous rattachés à l'accueil.
        let osm_defs: Vec<_> = defs
            .iter()
            .filter(|definition| definition.path.starts_with("Osm."))
            .collect();
        assert_eq!(
            osm_defs.len(),
            4,
            "4 paramètres `Osm.*` attendus : {:?}",
            osm_defs.iter().map(|d| &d.path).collect::<Vec<_>>()
        );
        for definition in &osm_defs {
            let group = definition
                .path
                .split('.')
                .take(2)
                .collect::<Vec<_>>()
                .join(".");
            assert!(
                view.groups.contains(&group),
                "paramètre `{}` absent de la vue accueil",
                definition.path
            );
        }

        // 4. Types, bornes, unités et défauts structurants.
        let folder = osm_defs
            .iter()
            .find(|definition| definition.path == "Osm.Fichiers.dossierPbf")
            .expect("paramètre `dossierPbf` déclaré");
        assert_eq!(folder.setting_type, "directory");
        assert_eq!(folder.default.as_str(), Some(""));

        let max_size = osm_defs
            .iter()
            .find(|definition| definition.path == "Osm.Fichiers.tailleMaxPbf")
            .expect("paramètre `tailleMaxPbf` déclaré");
        assert_eq!(max_size.setting_type, "int");
        assert_eq!(max_size.default.as_i64(), Some(500));
        assert_eq!(max_size.min, Some(0.0));
        assert_eq!(max_size.max, Some(10000.0));
        assert_eq!(max_size.unit.as_deref(), Some("Mo"));

        let max_validity = osm_defs
            .iter()
            .find(|definition| definition.path == "Osm.Validite.dureeMaxMois")
            .expect("paramètre `dureeMaxMois` déclaré");
        assert_eq!(max_validity.setting_type, "int");
        assert_eq!(max_validity.default.as_i64(), Some(12));
        assert_eq!(max_validity.min, Some(6.0));
        assert_eq!(max_validity.max, Some(36.0));
        assert_eq!(max_validity.unit.as_deref(), Some("mois"));

        let renewal = osm_defs
            .iter()
            .find(|definition| {
                definition.path == "Osm.Validite.renouvellementSemaines"
            })
            .expect("paramètre `renouvellementSemaines` déclaré");
        assert_eq!(renewal.setting_type, "int");
        assert_eq!(renewal.default.as_i64(), Some(8));
        assert_eq!(renewal.min, Some(4.0));
        assert_eq!(renewal.max, Some(52.0));
        assert_eq!(renewal.unit.as_deref(), Some("semaines"));
    }

    #[test]
    fn legacy_osm_overrides_are_migrated_to_the_shared_namespace() {
        let mut overrides: toml::Table = toml::from_str(
            r#"
            [Tunnels.Support]
            dossierPbf = "/Volumes/USB/osm-data"
            tailleMaxPbf = 1200
            actif = false
            "#,
        )
        .expect("TOML historique");

        assert!(migrate_legacy_osm_overrides(&mut overrides));
        assert_eq!(
            get_toml_value_by_path(&overrides, "Osm.Fichiers.dossierPbf")
                .and_then(|value| value.as_str()),
            Some("/Volumes/USB/osm-data")
        );
        assert_eq!(
            get_toml_value_by_path(&overrides, "Osm.Fichiers.tailleMaxPbf")
                .and_then(|value| value.as_integer()),
            Some(1200)
        );
        assert!(
            get_toml_value_by_path(&overrides, "Tunnels.Support.dossierPbf").is_none()
        );
        assert!(
            get_toml_value_by_path(&overrides, "Tunnels.Support.tailleMaxPbf").is_none()
        );
        assert_eq!(
            get_toml_value_by_path(&overrides, "Tunnels.Support.actif")
                .and_then(|value| value.as_bool()),
            Some(false)
        );
        assert!(!migrate_legacy_osm_overrides(&mut overrides));
    }

    #[test]
    fn new_osm_overrides_supersede_legacy_values() {
        let mut overrides: toml::Table = toml::from_str(
            r#"
            [Osm.Fichiers]
            dossierPbf = "/Volumes/NEW/osm-data"
            tailleMaxPbf = 300

            [Tunnels.Support]
            dossierPbf = "/Volumes/OLD/osm-data"
            tailleMaxPbf = 1200
            "#,
        )
        .expect("TOML mixte");

        assert!(migrate_legacy_osm_overrides(&mut overrides));
        assert_eq!(
            get_toml_value_by_path(&overrides, "Osm.Fichiers.dossierPbf")
                .and_then(|value| value.as_str()),
            Some("/Volumes/NEW/osm-data")
        );
        assert_eq!(
            get_toml_value_by_path(&overrides, "Osm.Fichiers.tailleMaxPbf")
                .and_then(|value| value.as_integer()),
            Some(300)
        );
        assert!(
            get_toml_value_by_path(&overrides, "Tunnels.Support.dossierPbf").is_none()
        );
        assert!(
            overrides.get("Tunnels").is_none(),
            "la table `Tunnels` devenue vide doit être supprimée"
        );
    }

    #[test]
    fn legacy_weather_overrides_are_migrated_to_parameter_subgroups() {
        let mut overrides: toml::Table = toml::from_str(
            r#"
            [Weather.Visualisation.Echelles]
            temperatureMin = 2.0
            windMax = 100.0
            precipEchelle = "manuel"
            gustMax = 120.0
            "#,
        )
        .unwrap();

        assert!(migrate_legacy_weather_overrides(&mut overrides));
        assert_eq!(
            get_toml_value_by_path(
                &overrides,
                "Weather.Visualisation.Echelles.Temperature.min"
            )
            .and_then(|value| value.as_float()),
            Some(2.0)
        );
        assert_eq!(
            get_toml_value_by_path(
                &overrides,
                "Weather.Visualisation.Echelles.Vent.max"
            )
            .and_then(|value| value.as_float()),
            Some(100.0)
        );
        assert_eq!(
            get_toml_value_by_path(
                &overrides,
                "Weather.Visualisation.Echelles.Precipitations.echelle"
            )
            .and_then(|value| value.as_str()),
            Some("manuel")
        );
        for old_path in [
            "Weather.Visualisation.Echelles.temperatureMin",
            "Weather.Visualisation.Echelles.windMax",
            "Weather.Visualisation.Echelles.precipEchelle",
            "Weather.Visualisation.Echelles.gustMax",
        ] {
            assert!(
                get_toml_value_by_path(&overrides, old_path).is_none(),
                "ancienne clé `{old_path}` encore présente"
            );
        }
        assert!(!migrate_legacy_weather_overrides(&mut overrides));
    }

    /// Le namespace `Communes.*` est déclaré et cohérent avec `_meta`.
    ///
    /// La détection des communes n'a **pas de vue dédiée** : elle se déclenche
    /// depuis la carte d'un circuit, sur l'accueil — c'est donc le groupe de la
    /// vue `accueil` qui porte ses réglages. Chaque paramètre doit y être
    /// rattaché, sans quoi il serait invisible dans le drawer.
    #[test]
    fn communes_namespace_is_declared_and_consistent() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        let meta = extract_meta(&table);

        // 1. Les deux groupes du module sont rattachés à la vue `accueil` — la
        //    détection se déclenche depuis la carte d'un circuit, elle n'a pas
        //    de vue dédiée — et chacun a sa métadonnée d'affichage.
        let accueil = meta.views.get("accueil").expect("vue `accueil` déclarée");
        for group_id in ["Communes.Detection", "Communes.Overpass"] {
            assert!(
                accueil.groups.contains(&group_id.to_string()),
                "groupe `{group_id}` absent de la vue accueil : {:?}",
                accueil.groups
            );
            let group = meta
                .groups
                .get(group_id)
                .unwrap_or_else(|| panic!("groupe `{group_id}` affiché sans métadonnée"));
            assert!(group.label.is_some(), "groupe `{group_id}` sans libellé");
        }

        // 2. Les neuf réglages du module : huit seuils de détection, un délai
        //    réseau — chacun rattaché à un groupe affiché par la vue.
        let communes_defs: Vec<_> = defs
            .iter()
            .filter(|d| d.path.starts_with("Communes."))
            .collect();
        assert_eq!(
            communes_defs.len(),
            9,
            "9 paramètres `Communes.*` attendus : {:?}",
            communes_defs.iter().map(|d| &d.path).collect::<Vec<_>>()
        );
        for def in &communes_defs {
            let group_path = def.path.split('.').take(2).collect::<Vec<_>>().join(".");
            assert!(
                accueil.groups.contains(&group_path),
                "paramètre `{}` rattaché au groupe `{}`, absent de la vue accueil",
                def.path,
                group_path
            );
        }

        // 3. Types : le niveau administratif est un tag OSM (chaîne), les sept
        //    autres réglages sont numériques.
        let admin = communes_defs
            .iter()
            .find(|d| d.path == "Communes.Detection.adminLevel")
            .expect("paramètre `Communes.Detection.adminLevel` déclaré");
        assert_eq!(admin.setting_type, "string");
        assert_eq!(admin.default.as_str(), Some("8"));
        for name in [
            "bboxBufferDeg",
            "simplifyTolerance",
            "targetSamples",
            "minSampleStepKm",
            "maxAreaRatio",
            "minSegmentKm",
            "minKeepKm",
        ] {
            let def = communes_defs
                .iter()
                .find(|d| d.path.ends_with(name))
                .unwrap_or_else(|| panic!("paramètre `Communes.Detection.{name}` absent"));
            assert!(
                matches!(def.setting_type.as_str(), "float" | "int"),
                "`{name}` doit être numérique, vu `{}`",
                def.setting_type
            );
        }

        // 4. Valeurs par défaut du prototype validé.
        let default_of = |name: &str| -> f64 {
            let def = communes_defs
                .iter()
                .find(|d| d.path.ends_with(name))
                .unwrap_or_else(|| panic!("paramètre `{name}` absent"));
            def.default
                .as_f64()
                .unwrap_or_else(|| panic!("`{name}` n'a pas de défaut numérique"))
        };
        for (name, expected) in [
            ("bboxBufferDeg", 0.01),
            ("simplifyTolerance", 0.00005),
            ("targetSamples", 2000.0),
            ("minSampleStepKm", 0.1),
            ("maxAreaRatio", 10.0),
            ("minSegmentKm", 0.015),
            ("minKeepKm", 0.5),
        ] {
            let value = default_of(name);
            assert!(
                (value - expected).abs() < 1e-12,
                "défaut de `{name}` : {value} au lieu de {expected}"
            );
        }

        // 5. Le délai réseau : bornes de la spécification (30 à 300 s, 60 s par
        //    défaut). Ce n'est pas un seuil de détection, il vit donc dans son
        //    propre groupe.
        let delai = communes_defs
            .iter()
            .find(|d| d.path == "Communes.Overpass.delaiSec")
            .expect("paramètre `Communes.Overpass.delaiSec` déclaré");
        assert_eq!(delai.setting_type, "int");
        assert_eq!(delai.default.as_i64(), Some(60), "délai par défaut");
        assert_eq!(delai.min, Some(30.0), "borne basse du délai");
        assert_eq!(delai.max, Some(300.0), "borne haute du délai");
    }

    /// Le namespace `Hermes.*` est déclaré et cohérent avec la vue `_meta`.
    ///
    /// La vue `/hermes` porte ses trois groupes de réglages (connexion, réveil
    /// et limites). Les onze paramètres visibles sont rattachés à l'un d'eux.
    #[test]
    fn hermes_namespace_is_declared_and_consistent() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        let meta = extract_meta(&table);

        // 1. La vue `/hermes` est déclarée, avec ses quatre groupes et leurs
        //    métadonnées d'affichage.
        let hermes = meta.views.get("hermes").expect("vue `hermes` déclarée");
        assert_eq!(hermes.label, "Hermes");
        assert_eq!(hermes.icon, "mdi-server-network");
        assert_eq!(hermes.groups.len(), 4);
        for group_id in [
            "Hermes.Connexion",
            "Hermes.Tailscale",
            "Hermes.Reveil",
            "Hermes.Limites",
        ] {
            assert!(
                hermes.groups.contains(&group_id.to_string()),
                "groupe `{group_id}` absent de la vue hermes : {:?}",
                hermes.groups
            );
            let group = meta
                .groups
                .get(group_id)
                .unwrap_or_else(|| panic!("groupe `{group_id}` affiché sans métadonnée"));
            assert!(group.label.is_some(), "groupe `{group_id}` sans libellé");
            assert!(group.icon.is_some(), "groupe `{group_id}` sans icône");
        }

        // 2. Quatorze paramètres `Hermes.*`, tous visibles.
        let hermes_defs: Vec<_> = defs
            .iter()
            .filter(|d| d.path.starts_with("Hermes."))
            .collect();
        assert_eq!(
            hermes_defs.len(),
            14,
            "14 paramètres `Hermes.*` attendus : {:?}",
            hermes_defs.iter().map(|d| &d.path).collect::<Vec<_>>()
        );

        // 3. Chaque paramètre appartient à un groupe de la vue.
        for def in &hermes_defs {
            let group_path = def.path.split('.').take(2).collect::<Vec<_>>().join(".");
            assert!(
                hermes.groups.contains(&group_path),
                "paramètre `{}` rattaché au groupe `{}`, absent de la vue hermes",
                def.path,
                group_path
            );
        }

        // 4. Types, défauts et bornes structurants.
        let base_url = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Connexion.baseUrl")
            .expect("paramètre `Hermes.Connexion.baseUrl` déclaré");
        assert_eq!(base_url.setting_type, "string");
        assert_eq!(
            base_url.default.as_str(),
            Some("http://100.118.62.10:9000/api/v1")
        );

        let ors_url = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Connexion.orsBaseUrl")
            .expect("paramètre `Hermes.Connexion.orsBaseUrl` déclaré");
        assert_eq!(ors_url.setting_type, "string");
        assert_eq!(
            ors_url.default.as_str(),
            Some("http://100.118.62.10:8002/ors/v2")
        );

        let delai = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Connexion.delaiSec")
            .expect("paramètre `Hermes.Connexion.delaiSec` déclaré");
        assert_eq!(delai.setting_type, "int");
        assert_eq!(delai.default.as_i64(), Some(30));
        assert_eq!(delai.min, Some(2.0));
        assert_eq!(delai.max, Some(60.0));
        assert_eq!(delai.unit.as_deref(), Some("s"));

        let keep_alive = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Connexion.keepAliveSec")
            .expect("paramètre `Hermes.Connexion.keepAliveSec` déclaré");
        assert_eq!(keep_alive.setting_type, "int");
        assert_eq!(keep_alive.default.as_i64(), Some(30));
        assert_eq!(keep_alive.min, Some(0.0), "0 doit désactiver le keep-alive");
        assert_eq!(keep_alive.max, Some(300.0));

        let demarrage = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Tailscale.demarrageAutomatique")
            .expect("paramètre `Hermes.Tailscale.demarrageAutomatique` déclaré");
        assert_eq!(demarrage.setting_type, "bool");
        assert_eq!(demarrage.default.as_bool(), Some(false));
        assert_eq!(demarrage.min, None);
        assert_eq!(demarrage.max, None);

        let arret = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Tailscale.arretAutomatique")
            .expect("paramètre `Hermes.Tailscale.arretAutomatique` déclaré");
        assert_eq!(arret.setting_type, "bool");
        assert_eq!(arret.default.as_bool(), Some(false));
        assert_eq!(arret.min, None);
        assert_eq!(arret.max, None);

        let adresse = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Reveil.adresse")
            .expect("paramètre `Hermes.Reveil.adresse` déclaré");
        assert_eq!(adresse.setting_type, "string");
        assert_eq!(adresse.default.as_str(), Some("87.91.31.205"));

        let mac = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Reveil.mac")
            .expect("paramètre `Hermes.Reveil.mac` déclaré");
        assert_eq!(mac.setting_type, "string");
        assert_eq!(mac.default.as_str(), Some("68:5b:35:a8:5c:65"));

        let port = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Reveil.port")
            .expect("paramètre `Hermes.Reveil.port` déclaré");
        assert_eq!(port.setting_type, "int");
        assert_eq!(port.default.as_i64(), Some(9));
        assert_eq!(port.min, Some(1.0));
        assert_eq!(port.max, Some(65535.0));

        let delai_max = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Reveil.delaiMaxSec")
            .expect("paramètre `Hermes.Reveil.delaiMaxSec` déclaré");
        assert_eq!(delai_max.setting_type, "int");
        assert_eq!(delai_max.default.as_i64(), Some(120));
        assert_eq!(delai_max.min, Some(30.0));
        assert_eq!(delai_max.max, Some(300.0));

        let max_polygons = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Limites.maxPolygonesParDataset")
            .expect("paramètre `Hermes.Limites.maxPolygonesParDataset` déclaré");
        assert_eq!(max_polygons.setting_type, "int");
        assert_eq!(max_polygons.default.as_i64(), Some(2));
        assert_eq!(max_polygons.min, Some(1.0));
        assert_eq!(max_polygons.max, Some(10.0));
        assert_eq!(max_polygons.step, Some(1.0));

        let max_area = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Limites.surfaceMaxPolygoneKm2")
            .expect("paramètre `Hermes.Limites.surfaceMaxPolygoneKm2` déclaré");
        assert_eq!(max_area.setting_type, "int");
        assert_eq!(max_area.default.as_i64(), Some(10_000));
        assert_eq!(max_area.min, Some(1_000.0));
        assert_eq!(max_area.max, Some(100_000.0));
        assert_eq!(max_area.step, Some(500.0));
        assert_eq!(max_area.unit.as_deref(), Some("km²"));

        let max_dataset_area = hermes_defs
            .iter()
            .find(|d| d.path == "Hermes.Limites.surfaceMaxDatasetKm2")
            .expect("paramètre `Hermes.Limites.surfaceMaxDatasetKm2` déclaré");
        assert_eq!(max_dataset_area.setting_type, "int");
        assert_eq!(max_dataset_area.default.as_i64(), Some(50_000));
        assert_eq!(max_dataset_area.min, Some(1_000.0));
        assert_eq!(max_dataset_area.max, Some(100_000.0));
        assert_eq!(max_dataset_area.step, Some(500.0));
        assert_eq!(max_dataset_area.unit.as_deref(), Some("km²"));
    }

    #[test]
    fn weather_visualisation_namespace_is_declared_and_consistent() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let toml_str = std::fs::read_to_string(format!("{}/settings.default.toml", manifest_dir))
            .expect("settings.default.toml doit être lisible");
        let table: toml::Table = toml::from_str(&toml_str)
            .expect("settings.default.toml doit être du TOML valide");

        let mut defs = Vec::new();
        flatten_settings(&table, "", &mut defs);
        let meta = extract_meta(&table);

        let weather = meta.views.get("weather").expect("vue `weather` déclarée");
        assert_eq!(weather.label, "Météo");
        assert_eq!(weather.icon, "mdi-weather-partly-cloudy");
        assert_eq!(weather.groups.len(), 12);
        for group_id in [
            "Weather.Visualisation.Axe",
            "Weather.Visualisation.Echelles.Temperature",
            "Weather.Visualisation.Echelles.Vent",
            "Weather.Visualisation.Echelles.Precipitations",
            "Weather.Visualisation.CouleursTemperature",
            "Weather.Visualisation.CouleursVent",
            "Weather.Visualisation.Rafales",
            "Weather.Visualisation.CouleursPrecipitations",
            "Weather.Visualisation.CouleursProfil",
            "Weather.Visualisation.Marqueurs",
            "Weather.Groupes",
            "Carte.Style.weather",
        ] {
            assert!(
                weather.groups.contains(&group_id.to_string()),
                "groupe `{group_id}` absent de la vue weather"
            );
            let group = meta
                .groups
                .get(group_id)
                .unwrap_or_else(|| panic!("groupe `{group_id}` affiché sans métadonnée"));
            assert!(group.label.is_some(), "groupe `{group_id}` sans libellé");
            assert!(group.icon.is_some(), "groupe `{group_id}` sans icône");
        }

        let weather_defs: Vec<_> = defs
            .iter()
            .filter(|d| d.path.starts_with("Weather."))
            .collect();
        assert_eq!(
            weather_defs.len(),
            38,
            "38 paramètres `Weather.*` attendus : {:?}",
            weather_defs.iter().map(|d| &d.path).collect::<Vec<_>>()
        );
        for def in &weather_defs {
            let group_path = weather
                .groups
                .iter()
                .filter(|group| def.path.starts_with(&format!("{group}.")))
                .max_by_key(|group| group.len())
                .cloned()
                .unwrap_or_else(|| def.path.clone());
            assert!(
                weather.groups.contains(&group_path),
                "paramètre `{}` rattaché au groupe `{}`, absent de la vue weather",
                def.path,
                group_path
            );
        }

        let x_mode = weather_defs
            .iter()
            .find(|d| d.path == "Weather.Visualisation.Axe.axeAbscisses")
            .expect("paramètre `axeAbscisses` déclaré");
        assert_eq!(x_mode.setting_type, "list");
        assert_eq!(x_mode.default.as_str(), Some("distance"));

        let scale = weather_defs
            .iter()
            .find(|d| d.path == "Weather.Visualisation.Axe.kmParPixel")
            .expect("paramètre `kmParPixel` déclaré");
        assert_eq!(scale.setting_type, "float");
        assert_eq!(scale.default.as_f64(), Some(0.0625));
        assert_eq!(scale.min, Some(0.025));
        assert_eq!(scale.max, Some(0.0875));
        assert_eq!(scale.step, Some(0.00625));

        let high_temp = weather_defs
            .iter()
            .find(|d| d.path == "Weather.Visualisation.CouleursTemperature.jusqua40")
            .expect("couleur de température déclarée");
        assert_eq!(high_temp.setting_type, "rgba");
        assert_eq!(high_temp.default.as_str(), Some("#FF5722FF"));

        let map_style = defs
            .iter()
            .find(|d| d.path == "Carte.Style.weather.style")
            .expect("style de carte météo déclaré");
        assert_eq!(map_style.setting_type, "list");
        assert_eq!(map_style.default.as_str(), Some("outdoors"));

        let marker_content = defs
            .iter()
            .find(|d| d.path == "Weather.Visualisation.Marqueurs.contenu")
            .expect("contenu des marqueurs météo déclaré");
        assert_eq!(marker_content.setting_type, "list");
        assert_eq!(marker_content.default.as_str(), Some("complet"));

        let captains = defs
            .iter()
            .find(|d| d.path == "Weather.Groupes.Capitaines")
            .expect("liste des capitaines déclarée");
        assert_eq!(captains.setting_type, "string_list");
        assert_eq!(captains.default.as_array().map(Vec::len), Some(0));

        let precipitation_opacity = defs
            .iter()
            .find(|d| {
                d.path == "Weather.Visualisation.CouleursPrecipitations.opacite"
            })
            .expect("opacité des précipitations déclarée");
        assert_eq!(precipitation_opacity.setting_type, "float");
        assert_eq!(precipitation_opacity.default.as_f64(), Some(0.35));
        assert_eq!(precipitation_opacity.min, Some(0.0));
        assert_eq!(precipitation_opacity.max, Some(1.0));

        let gust_opacity = defs
            .iter()
            .find(|d| d.path == "Weather.Visualisation.Rafales.opacite")
            .expect("opacité des rafales déclarée");
        assert_eq!(gust_opacity.setting_type, "float");
        assert_eq!(gust_opacity.default.as_f64(), Some(1.0));

        let gust_line = defs
            .iter()
            .find(|d| d.path == "Weather.Visualisation.Rafales.typeTrait")
            .expect("type de trait des rafales déclaré");
        assert_eq!(gust_line.setting_type, "list");
        assert_eq!(gust_line.default.as_str(), Some("tirets"));
    }
}
