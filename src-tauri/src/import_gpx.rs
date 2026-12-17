//! Module d'import de fichiers GPX pour VisuGPS2.
//!
//! Ce module expose les commandes Tauri suivantes :
//! - `import_gpx_file` : ouvre un sélecteur natif, parse le fichier, calcule les stats,
//!   stocke le fichier et les métadonnées dans le dossier du mode d'exécution actif.
//! - `get_traces` : retourne la liste des traces déjà importées pour le mode actif.
//! - `get_trace_points` : retourne les points d'une trace avec altitude et distance
//!   cumulée (re-parse le GPX original à la demande).
//! - `save_keyframes` / `get_keyframes` / `delete_keyframes` : persistance JSON des
//!   keyframes de la vue d'édition caméra (un fichier par trace).
//!
//! Les données sont stockées dans `{app_data_dir}/{active_mode}/traces/{trace_id}/` et
//! `{app_data_dir}/{active_mode}/traces.json`, conformément au pattern établi
//! par `settings.rs` et `gestionMode.rs`.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use tauri::Manager;

// ---------------------------------------------------------------------------
// Structures de données sérialisables (snake_case → miroir des interfaces TS)
// ---------------------------------------------------------------------------

/// Coordonnées géographiques d'un point (latitude, longitude, altitude).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Point3D {
    pub lat: f64,
    pub lon: f64,
    pub alt: Option<f64>,
}

/// Point de trace enrichi (latitude, longitude, altitude, distance cumulée).
///
/// Miroir exact de l'interface TS `TracePoint` (stores/traces.ts).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct TracePoint {
    pub lat: f64,
    pub lon: f64,
    pub alt: Option<f64>,
    /// Distance cumulée 3D depuis le départ (mètres).
    pub distance_m: f64,
}

/// Réponse de la commande `get_trace_points`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct TracePoints {
    pub id: String,
    pub points: Vec<TracePoint>,
}

/// Statistiques calculées à partir des points de la trace.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct TraceStats {
    pub start_point: Point3D,
    pub end_point: Point3D,
    pub distance_m: f64,
    pub positive_elevation_m: f64,
    pub negative_elevation_m: f64,
    pub alt_min_m: Option<f64>,
    pub alt_max_m: Option<f64>,
    pub points_count: usize,
    pub duration_s: Option<f64>,
}

/// État d'une **trace alternative** liée à une trace principale.
///
/// L'alternative vit dans `traces/{trace_id}/alternative/` et reste rattachée
/// à l'entrée du registre de la trace principale : supprimer celle-ci supprime
/// le dossier, donc l'alternative. La méta ne porte que ce que la carte du
/// circuit doit connaître sans lire de fichier (distance et D+ publiés, états
/// des analyses et de la barrière Multiride).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct AlternativeMeta {
    /// Distance 3D du GPX alternatif publié (m).
    #[serde(default)]
    pub distance_m: f64,
    /// Empreinte SHA256 du GPX alternatif publié (témoin des réécritures :
    /// publication et lissage d'altitude).
    #[serde(default)]
    pub gpx_hash: Option<String>,
    /// D+ lissé de l'analyse altimétrique alternative (m), `None` tant que
    /// l'analyse n'existe pas.
    #[serde(default)]
    pub dplus_m: Option<f64>,
    /// Date de publication du GPX alternatif ; `None` tant qu'il n'est pas
    /// généré.
    #[serde(default)]
    pub published_at: Option<String>,
    /// Horodatage de la dernière écriture de l'état alternatif.
    #[serde(default)]
    pub updated_at: String,
    /// L'opérateur a validé l'analyse altimétrique alternative.
    #[serde(default)]
    pub altimetrie_validated: bool,
    /// Nombre de montées de l'analyse altimétrique alternative.
    #[serde(default)]
    pub altimetrie_climb_count: Option<u32>,
    /// Montées alternatives dont le marqueur d'examen est posé.
    #[serde(default)]
    pub altimetrie_validated_climb_count: Option<u32>,
    /// Statut de la détection des tunnels alternatifs.
    #[serde(default)]
    pub tunnels_status: Option<String>,
    /// Nombre de tunnels logiques alternatifs.
    #[serde(default)]
    pub tunnels_count: Option<u32>,
    /// Groupes de tunnels alternatifs dont tous les tronçons sont validés.
    #[serde(default)]
    pub tunnels_validated_count: Option<u32>,
    /// Statut de la détection des communes de l'alternative.
    #[serde(default)]
    pub communes_status: Option<String>,
    /// Statut de la détection des passages multiples de l'alternative.
    #[serde(default)]
    pub multiride_status: Option<String>,
    /// Tous les segments alternatifs ont reçu un verdict.
    #[serde(default)]
    pub multiride_complete: Option<bool>,
}

/// Métadonnées complètes d'une trace importée.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct TraceMetadata {
    /// Identifiant unique (UUID v4).
    pub id: String,
    /// Nom de la trace (extrait du GPX ou du nom de fichier).
    pub name: String,
    /// Éditeur / plateforme source (Strava, Garmin Connect, etc.).
    pub source: String,
    /// URL source si détectée.
    pub source_url: Option<String>,
    /// Type d'activité (running, cycling, hiking…).
    pub activity_type: Option<String>,
    /// Nom du fichier GPX stocké dans le dossier de la trace.
    pub filename: String,
    /// Date et heure d'import (ISO 8601 UTC).
    pub import_date: String,
    /// Statistiques calculées.
    pub stats: TraceStats,
    /// Empreinte SHA256 du fichier original, préfixée "sha256:".
    pub hash: String,
    /// Indique si la trace est marquée comme favorite.
    #[serde(default)]
    pub favorite: bool,
    /// Indique si la trace est affichée sur la carte.
    #[serde(default)]
    pub is_displayed: bool,
    /// Statut d'audit de la trace (module Audit GPX) : `"clean"` (auditée sans
    /// anomalie, ou corrections appliquées), `"needs_review"` (anomalies
    /// détectées à l'import).
    ///
    /// Absent dans les registres antérieurs → `"needs_review"` (une trace
    /// jamais auditée doit l'être).
    #[serde(default = "default_audit_status")]
    pub audit_status: String,
    /// Indique qu'un audit **appliqué** est archivé dans le dossier de la trace
    /// (`audit.json`) : les anomalies détectées et leurs traitements sont
    /// consultables depuis la carte du circuit.
    ///
    /// Posé par `audit_validate`. Absent dans les registres antérieurs →
    /// `false` : ces audits n'ont pas laissé d'archive.
    #[serde(default)]
    pub audit_archived: bool,
    /// Statut de la détection des passages multiples (module Multiride) :
    /// `"none"` (aucun passage détecté), `"pending"` (au moins un passage
    /// reste à valider — l'édition caméra est fermée) ou `"validated"`
    /// (passages validés par l'utilisateur).
    ///
    /// Absent dans les registres antérieurs à la fonctionnalité → `None`, ce
    /// qui est **permissif** : la barrière ne s'applique qu'aux traces dont la
    /// détection a été jouée depuis.
    #[serde(default)]
    pub multiride_status: Option<String>,
    /// Tous les **segments** de la détection des passages multiples ont reçu un
    /// verdict — approuvé ou écarté. Distinct de `multiride_status` : une
    /// validation globale peut être posée alors que des segments restent à
    /// examiner.
    ///
    /// `None` pour un registre antérieur au champ : sa valeur est calculée par
    /// `gpx_multiride::commands::backfill_completion`, appelé par `get_traces`,
    /// puis persistée. C'est ce drapeau que lit la carte du circuit pour
    /// colorer l'icône `mdi-repeat` en vert (tout est jugé) ou en jaune.
    #[serde(default)]
    pub multiride_complete: Option<bool>,
    /// État de la détection des communes traversées (module Communes) : `true`
    /// quand le fichier `communes.json` de la trace est présent et à jour —
    /// la fonctionnalité a été menée à son terme pour cette trace.
    ///
    /// Absent dans les registres antérieurs → `false` : la détection n'a pas
    /// été réalisée, la tâche de fond la reprendra au lancement.
    #[serde(default)]
    pub communes_completed: bool,
    /// État de la détection des communes (module Communes) : `"none"`,
    /// `"partial"` — une description existe, mais une part significative de la
    /// trace n'est dans aucune commune du dataset — ou `"complete"`.
    ///
    /// Tri-état introduit avec le garde-fou de couverture : `communes_completed`
    /// reste le booléen hérité, aligné sur `"complete"`. Absent d'un registre
    /// antérieur, il est **dérivé** de `communes_completed` au chargement
    /// (`load_registry`), sans réécriture du fichier.
    #[serde(default)]
    pub communes_status: Option<String>,
    /// L'opérateur a **validé** l'analyse altimétrique de la trace : une
    /// sauvegarde utilisateur a été effectuée depuis la vue `/altimetrie`.
    ///
    /// La génération automatique du fichier n'est qu'une proposition : elle ne
    /// vaut pas validation. Ce drapeau, lu par la carte du circuit sans lire de
    /// fichier, colore l'icône `mdi-terrain` — jaune tant que l'analyse reste à
    /// valider, verte ensuite.
    ///
    /// Absent des registres antérieurs → `false` : ces traces n'ont jamais été
    /// validées par l'opérateur.
    #[serde(default)]
    pub altimetrie_validated: bool,
    /// Nombre de montées de l'analyse altimétrique (`altimetrie.json`).
    ///
    /// Permet à la carte du circuit de colorer l'icône `mdi-terrain` en blanc
    /// quand l'analyse est validée mais ne contient aucune montée, sans relire
    /// le fichier au montage de chaque carte.
    ///
    /// `None` sur un registre antérieur au champ : `get_traces` le calcule pour
    /// les analyses **validées** (rattrapage), puis le persiste. Une analyse
    /// régénérée ou sauvegardée le met à jour.
    #[serde(default)]
    pub altimetrie_climb_count: Option<u32>,
    /// Montées dont le marqueur d'examen est posé.
    ///
    /// L'icône combinée du circuit compare ce compteur au nombre de montées :
    /// une montée non validée bloque le passage à l'état final. Somme des
    /// validations **individuelles**, indépendante de `altimetrie_validated`.
    #[serde(default)]
    pub altimetrie_validated_climb_count: Option<u32>,
    /// « D+ lissé » de l'analyse altimétrique (`altimetrie.json`), en mètres.
    ///
    /// Somme des écarts positifs du profil lissé : c'est le dénivelé positif que
    /// la carte du circuit affiche, à la place des stats brutes d'import (qui
    /// additionnent le bruit altimétrique du GPX et doublent souvent le chiffre
    /// d'un outil de routage). `None` quand aucune analyse n'existe : la carte
    /// n'affiche alors **aucun** D+.
    ///
    /// `None` sur un registre antérieur au champ : `get_traces` le calcule pour
    /// les traces dont `altimetrie.json` existe (rattrapage), puis le persiste.
    /// Une analyse régénérée ou sauvegardée le met à jour.
    #[serde(default)]
    pub altimetrie_dplus_m: Option<f64>,
    /// Statut de la détection des tunnels (module Tunnels) : `waiting_validate`
    /// (fichier présent, pas encore validé par l'opérateur), `success`
    /// (validation opérateur, ou détection sans tunnel), `error`,
    /// `not_configured` ou `missing_pbf`.
    ///
    /// Absent des registres antérieurs → `None` : aucun état de tunnel n'est
    /// affiché, la trace conserve son icône altimétrique. `get_traces` fait un
    /// rattrapage pour les fichiers `tunnels.json` déjà présents.
    #[serde(default)]
    pub tunnels_status: Option<String>,
    /// Nombre de tunnels logiques (groupes fusionnés comptés une fois), pour
    /// l'infobulle de l'icône combinée.
    #[serde(default)]
    pub tunnels_count: Option<u32>,
    /// Groupes de tunnels dont **tous** les tronçons sont validés.
    ///
    /// Même rôle que `altimetrie_validated_climb_count` : l'icône combinée ne
    /// passe à l'étape suivante que lorsque ce compteur égale `tunnels_count`.
    #[serde(default)]
    pub tunnels_validated_count: Option<u32>,
    /// Trace alternative dérivée de celle-ci, dans son sous-dossier
    /// `alternative/`. Absent = aucune alternative (ni état, ni GPX publié).
    ///
    /// La trace alternative n'a **pas** d'entrée de registre propre : elle est
    /// un artefact de la trace principale, ce qui rend la suppression en
    /// cascade implicite (supprimer le dossier supprime l'alternative).
    #[serde(default)]
    pub alternative: Option<AlternativeMeta>,
    /// Date de la dernière récupération météo réussie, en ISO 8601 UTC.
    ///
    /// Résumé écrit par le module `weather` pour que la carte du circuit
    /// connaisse la fraîcheur sans relire `weather.json`. Absent des registres
    /// antérieurs au module → `None` : aucune donnée météo n'est affichée.
    #[serde(default)]
    pub weather_updated_at: Option<String>,
}

impl TraceMetadata {
    /// Complète `communes_status` pour un registre écrit avant le tri-état :
    /// `"complete"` si la détection était marquée faite, `"none"` sinon.
    ///
    /// Migration **en mémoire** : `load_registry` l'appelle sur chaque entrée,
    /// et le fichier n'est réécrit qu'à la prochaine mutation du registre.
    pub fn normalize_communes_status(&mut self) {
        if self.communes_status.is_none() {
            self.communes_status = Some(
                if self.communes_completed { "complete" } else { "none" }.to_string(),
            );
        }
    }
}

/// Valeur par défaut du statut d'audit pour les registres antérieurs :
/// `"needs_review"` — aucune trace n'a été auditée avant la Phase 4.
fn default_audit_status() -> String {
    "needs_review".to_string()
}

// ---------------------------------------------------------------------------
// Résolution des chemins en fonction du mode d'exécution actif
// ---------------------------------------------------------------------------

/// Retourne le dossier racine du mode d'exécution actif.
/// Exemple : `{app_data_dir}/OPE` ou `{app_data_dir}/EVAL_essai`.
///
/// Point de passage unique de toutes les commandes : déclenche la **migration
/// du stockage** vers « un dossier par trace » au premier accès au mode
/// (idempotente — no-op si `{mode}/traces` existe déjà), puis la suppression
/// des artefacts obsolètes de l'ancien module de nettoyage (D2c — silencieux).
pub(crate) fn get_mode_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let is_dev = cfg!(debug_assertions);
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Dossier app_data introuvable : {}", e))?;
    let active_mode = crate::gestionMode::read_active_mode(&app_data_dir, is_dev);
    let mode_dir = app_data_dir.join(&active_mode);

    // Créer le répertoire du mode s'il n'existe pas (cohérent avec settings.rs)
    if !mode_dir.exists() {
        std::fs::create_dir_all(&mode_dir)
            .map_err(|e| format!("Impossible de créer le dossier du mode {:?} : {}", mode_dir, e))?;
    }

    migrate_mode_storage(&mode_dir)?;

    // D2c : suppression des fichiers de travail orphelins de l'ancien module
    // de nettoyage (`cleaning.*.json`) — idempotent et silencieux (D3b).
    crate::gpx_audit::migration::cleanup_obsolete_cleaning_files(&mode_dir);

    Ok(mode_dir)
}

/// Retourne le dossier d'une trace : `{mode}/traces/{trace_id}/` (créé si
/// absent). Le dossier est le **discriminant** de la trace : tous les fichiers
/// qui la concernent y vivent (GPX, GeoJSON, keyframes, nettoyage).
pub(crate) fn get_trace_dir(mode_dir: &Path, trace_id: &str) -> Result<PathBuf, String> {
    let dir = mode_dir.join("traces").join(trace_id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Impossible de créer le dossier de la trace : {}", e))?;
    Ok(dir)
}

/// Nom du sous-dossier de la **trace alternative** dans le dossier de la trace
/// principale.
pub(crate) const ALTERNATIVE_DIR_NAME: &str = "alternative";

/// Nom du GPX publié de la trace alternative, dans son sous-dossier.
pub(crate) const ALTERNATIVE_GPX_NAME: &str = "alternative.gpx";

/// Dossier de la trace alternative : `{mode}/traces/{trace_id}/alternative/`.
///
/// Le dossier n'est **pas** créé ici : les commandes de sauvegarde créent leur
/// parent au besoin, et la lecture tolère son absence.
pub(crate) fn alternative_dir(mode_dir: &Path, trace_id: &str) -> PathBuf {
    mode_dir
        .join("traces")
        .join(trace_id)
        .join(ALTERNATIVE_DIR_NAME)
}

/// Valide une variante de source : `None` (principale) ou `"alternative"`.
///
/// Toute autre valeur est une erreur : une variante inconnue ne doit jamais
/// retomber silencieusement sur la trace principale.
pub(crate) fn validate_variant(variant: Option<&str>) -> Result<(), String> {
    match variant {
        None | Some("alternative") => Ok(()),
        Some(other) => Err(format!("Variante de trace inconnue : « {} ».", other)),
    }
}

/// Dossier d'une source de trace : la principale (`traces/{id}/`) ou son
/// alternative (`traces/{id}/alternative/`).
pub(crate) fn variant_dir(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<PathBuf, String> {
    validate_variant(variant)?;
    match variant {
        None => Ok(mode_dir.join("traces").join(trace_id)),
        Some(_) => Ok(alternative_dir(mode_dir, trace_id)),
    }
}

/// Chemin du GPX d'une source de trace.
///
/// La principale garde le nom d'origine stocké au registre ; l'alternative est
/// le fichier fixe `alternative.gpx` de son sous-dossier.
pub(crate) fn variant_gpx_path(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<PathBuf, String> {
    validate_variant(variant)?;
    match variant {
        None => {
            let registry = load_registry(&get_traces_path(mode_dir));
            let trace = registry
                .iter()
                .find(|t| t.id == trace_id)
                .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;
            Ok(get_trace_gpx_path(mode_dir, trace_id, &trace.filename))
        }
        Some(_) => Ok(alternative_dir(mode_dir, trace_id).join(ALTERNATIVE_GPX_NAME)),
    }
}

/// Chemin du GeoJSON d'une source de trace.
pub(crate) fn variant_geojson_path(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<PathBuf, String> {
    Ok(variant_dir(mode_dir, trace_id, variant)?.join("trace.geojson"))
}

/// Empreinte du GPX d'une source de trace.
///
/// La principale lit le hash du registre (témoin des réécritures) ;
/// l'alternative lit celui de sa méta, ou le calcule sur le fichier publié s'il
/// manque.
pub(crate) fn variant_gpx_hash(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<String, String> {
    validate_variant(variant)?;
    match variant {
        None => {
            let registry = load_registry(&get_traces_path(mode_dir));
            registry
                .iter()
                .find(|t| t.id == trace_id)
                .map(|t| t.hash.clone())
                .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))
        }
        Some(_) => {
            let registry = load_registry(&get_traces_path(mode_dir));
            let entry = registry
                .iter()
                .find(|t| t.id == trace_id)
                .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;
            if let Some(hash) = entry
                .alternative
                .as_ref()
                .and_then(|meta| meta.gpx_hash.clone())
            {
                return Ok(hash);
            }
            let path = variant_gpx_path(mode_dir, trace_id, variant)?;
            if !path.exists() {
                return Err(format!(
                    "GPX alternatif introuvable pour la trace (id={}, fichier={:?})",
                    trace_id, path
                ));
            }
            compute_file_hash(&path)
        }
    }
}

/// Chemin du fichier keyframes d'une source de trace, pour un ratio donné.
pub(crate) fn variant_keyframes_path(
    mode_dir: &Path,
    trace_id: &str,
    viewport_aspect: &str,
    variant: Option<&str>,
) -> Result<PathBuf, String> {
    Ok(variant_dir(mode_dir, trace_id, variant)?.join(keyframes_file_name(viewport_aspect)))
}

/// Chemin du fichier GPX d'une trace (nom d'origine sanitizé dans son dossier).
pub(crate) fn get_trace_gpx_path(mode_dir: &Path, trace_id: &str, filename: &str) -> PathBuf {
    mode_dir.join("traces").join(trace_id).join(filename)
}

/// Retourne le chemin du fichier LineString GeoJSON d'une trace, dans son
/// dossier (`traces/{trace_id}/trace.geojson`).
pub(crate) fn get_geojson_path(mode_dir: &Path, trace_id: &str) -> PathBuf {
    mode_dir.join("traces").join(trace_id).join("trace.geojson")
}

/// Retourne le chemin du registre traces.json du mode actif.
pub(crate) fn get_traces_path(mode_dir: &Path) -> PathBuf {
    mode_dir.join("traces.json")
}

/// Nom de fichier keyframes d'une trace pour un ratio d'écran donné.
///
/// Nommage **explicite par ratio** dans le dossier de la trace :
/// `keyframes_169.json` (16:9) et `keyframes_43.json` (4:3). Tout ratio
/// inconnu retombe sur le nom non suffixé (`keyframes.json`).
fn keyframes_file_name(viewport_aspect: &str) -> String {
    match viewport_aspect {
        "16:9" => "keyframes_169.json".to_string(),
        "4:3" => "keyframes_43.json".to_string(),
        _ => "keyframes.json".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Hash SHA256
// ---------------------------------------------------------------------------

/// Calcule le hash SHA256 du contenu binaire d'un fichier.
/// Retourne une chaîne préfixée "sha256:…".
pub(crate) fn compute_file_hash(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).map_err(|e| format!("Lecture du fichier : {}", e))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let result = hasher.finalize();
    Ok(format!("sha256:{}", hex::encode(result)))
}

// ---------------------------------------------------------------------------
// Utilitaires : nettoyage de nom de fichier
// ---------------------------------------------------------------------------

/// Remplace les espaces et caractères spéciaux par des underscores.
fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Migration vers l'agencement « un dossier par trace »
// ---------------------------------------------------------------------------

/// Migre le stockage d'un mode vers `{mode}/traces/{trace_id}/` (un dossier par
/// trace). **Idempotente** : ne fait rien si le dossier `{mode}/traces` existe
/// déjà.
///
/// Pour chaque trace du registre, déplace depuis l'ancien agencement plat
/// (`gpx/`, `geojson/`, `keyframes/`) vers son dossier :
/// - `gpx/{filename}` (+ `.gpx.orig`) → `traces/{id}/{filename}` ;
/// - `geojson/{id}.geojson` → `traces/{id}/trace.geojson` ;
/// - `keyframes/{id}_169|_43|.json` → `traces/{id}/keyframes_169|_43|.json`.
///
/// Les anciens dossiers, une fois vidés, sont supprimés.
///
/// Le dossier hérité `cleaning/` (ancien module de nettoyage) n'est **plus
/// migré** : ses fichiers de travail sont obsolètes (décision 10 — base vierge)
/// et supprimés avec lui.
pub(crate) fn migrate_mode_storage(mode_dir: &Path) -> Result<(), String> {
    let new_root = mode_dir.join("traces");
    if new_root.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(&new_root)
        .map_err(|e| format!("Création du dossier traces/ : {}", e))?;

    let traces_path = get_traces_path(mode_dir);
    let registry = load_registry(&traces_path);
    if registry.is_empty() {
        return Ok(());
    }

    let move_into = |old: &Path, new: &Path| -> Result<(), String> {
        if old.exists() {
            if let Some(parent) = new.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("Création du dossier : {}", e))?;
            }
            std::fs::rename(old, new)
                .map_err(|e| format!("Déplacement {} → {} : {}", old.display(), new.display(), e))?;
        }
        Ok(())
    };

    for trace in &registry {
        let id = &trace.id;
        let trace_dir = new_root.join(id);
        std::fs::create_dir_all(&trace_dir)
            .map_err(|e| format!("Création du dossier de la trace {} : {}", id, e))?;

        // GPX + backup `.orig`.
        move_into(
            &mode_dir.join("gpx").join(&trace.filename),
            &trace_dir.join(&trace.filename),
        )?;
        move_into(
            &mode_dir.join("gpx").join(format!("{}.gpx.orig", trace.filename)),
            &trace_dir.join(format!("{}.gpx.orig", trace.filename)),
        )?;

        // GeoJSON.
        move_into(
            &mode_dir.join("geojson").join(format!("{id}.geojson")),
            &trace_dir.join("trace.geojson"),
        )?;

        // Keyframes (16:9, 4:3, ancien nom non suffixé).
        for (old_suffix, new_name) in [
            ("_169", "keyframes_169.json"),
            ("_43", "keyframes_43.json"),
            ("", "keyframes.json"),
        ] {
            move_into(
                &mode_dir.join("keyframes").join(format!("{id}{old_suffix}.json")),
                &trace_dir.join(new_name),
            )?;
        }
    }

    // Retirer les anciens dossiers s'ils sont vides.
    for dir in ["gpx", "geojson", "keyframes"] {
        let p = mode_dir.join(dir);
        let empty = p
            .read_dir()
            .map(|mut it| it.next().is_none())
            .unwrap_or(false);
        if empty {
            let _ = std::fs::remove_dir(&p);
        }
    }

    // Dossier hérité de l'ancien module de nettoyage : supprimé intégralement
    // (ses fichiers de travail ne sont plus produits ni lus — décision 10).
    let legacy_work_dir = mode_dir.join("cleaning");
    if legacy_work_dir.is_dir() {
        let _ = std::fs::remove_dir_all(&legacy_work_dir);
    }

    println!("[storage] Migration vers « un dossier par trace » effectuée ({} trace(s)).", registry.len());
    Ok(())
}

// ---------------------------------------------------------------------------
// Détection de l'éditeur et URL source
// ---------------------------------------------------------------------------

/// Résultat de la détection heuristique de l'éditeur d'un fichier GPX.
struct EditorDetection {
    name: String,
    source_url: Option<String>,
}

/// Détecte l'éditeur à partir des métadonnées du GPX.
/// Priorité : <link href> → <author><name> → signature XML → "Inconnu".
fn detect_editor(gpx: &gpx::Gpx) -> EditorDetection {
    // 1. Priorité : balise <link href="…"> sur les tracks et dans les metadata
    let mut links: Vec<&gpx::Link> = gpx
        .tracks
        .iter()
        .flat_map(|t| t.links.iter())
        .collect();

    // Ajouter les liens du metadata (si présent)
    if let Some(ref metadata) = gpx.metadata {
        links.extend(metadata.links.iter());
    }

    for link in &links {
        let href = &link.href;
        if let Some(editor) = detect_editor_from_url(href) {
            return EditorDetection {
                name: editor,
                source_url: Some(href.clone()),
            };
        }
    }

    // 2. Fallback : <creator> (champ Gpx.creator)
    if let Some(creator) = &gpx.creator {
        if let Some(editor) = detect_editor_from_name(creator) {
            return EditorDetection {
                name: editor,
                source_url: None,
            };
        }
    }

    // 3. Fallback : nom de la première track comme indicateur
    if let Some(first_track) = gpx.tracks.first() {
        if let Some(track_name) = &first_track.name {
            if let Some(editor) = detect_editor_from_name(track_name) {
                return EditorDetection {
                    name: editor,
                    source_url: None,
                };
            }
        }
    }

    // 4. Fallback final
    EditorDetection {
        name: "Inconnu".to_string(),
        source_url: None,
    }
}

/// Identifie un éditeur connu à partir de l'URL.
fn detect_editor_from_url(url: &str) -> Option<String> {
    let lower = url.to_lowercase();
    if lower.contains("strava.com") {
        return Some("Strava".to_string());
    }
    if lower.contains("connect.garmin.com") {
        return Some("Garmin Connect".to_string());
    }
    if lower.contains("openrunner.com") {
        return Some("OpenRunner".to_string());
    }
    if lower.contains("ridewithgps.com") {
        return Some("RideWithGPS".to_string());
    }

    // Extraire le nom de domaine comme éditeur générique
    if let Some(domain) = url.split("://").nth(1).and_then(|rest| rest.split('/').next()) {
        if !domain.is_empty() {
            return Some(domain.to_string());
        }
    }

    None
}

/// Identifie un éditeur connu à partir d'un nom (creator, author, etc.).
fn detect_editor_from_name(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    if lower.contains("garmin") {
        return Some("Garmin Connect".to_string());
    }
    if lower.contains("strava") {
        return Some("Strava".to_string());
    }
    if lower.contains("openrunner") {
        return Some("OpenRunner".to_string());
    }
    if lower.contains("ridewithgps") {
        return Some("RideWithGPS".to_string());
    }
    None
}

// ---------------------------------------------------------------------------
// Formule de Haversine
// ---------------------------------------------------------------------------

/// Distance en mètres entre deux points géographiques (formule de Haversine).
pub(crate) fn haversine(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const R: f64 = 6_371_000.0; // Rayon terrestre moyen en mètres

    let lat1_rad = lat1.to_radians();
    let lat2_rad = lat2.to_radians();
    let delta_lat = (lat2 - lat1).to_radians();
    let delta_lon = (lon2 - lon1).to_radians();

    let a = (delta_lat / 2.0).sin().powi(2)
        + lat1_rad.cos() * lat2_rad.cos() * (delta_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());

    R * c
}

// ---------------------------------------------------------------------------
// Extraction des statistiques depuis un GPX
// ---------------------------------------------------------------------------

/// Nettoie le nom d'une trace en retirant les suffixes d'ID de plateforme.
///
/// OpenRunner ajoute un suffixe `-XXXXXXXX` (ou ` XXXXXXXX`) au nom de la trace.
/// Exemple : "2024 Santa susanna 122 col turo de home-18239499" → "2024 Santa susanna 122 col turo de home"
fn clean_trace_name(name: &str) -> String {
    // Regex : tiret ou espace suivi d'un ID numérique en fin de chaîne
    let re = regex::Regex::new(r"[-\s]\d{5,}\s*$").unwrap();
    let cleaned = re.replace(name, "").trim().to_string();
    if cleaned.is_empty() {
        name.to_string()
    } else {
        cleaned
    }
}

/// Extrait le nom de la trace (priorité : <name> de la première track, puis nom du fichier).
pub(crate) fn extract_name(gpx: &gpx::Gpx, fallback_filename: &str) -> String {
    // Priorité 1 : nom de la première track (nettoyé des ID de plateforme)
    if let Some(track) = gpx.tracks.first() {
        if let Some(name) = &track.name {
            if !name.is_empty() {
                return clean_trace_name(name);
            }
        }
    }

    // Priorité 2 : nom du GPX lui-même (champ metadata.name, nettoyé)
    if let Some(ref metadata) = gpx.metadata {
        if let Some(ref name) = metadata.name {
            if !name.is_empty() {
                return clean_trace_name(name);
            }
        }
    }

    // Fallback : nom du fichier sans extension (nettoyé)
    let raw = Path::new(fallback_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Trace sans nom");
    clean_trace_name(raw)
}

/// Extrait le type d'activité à partir du premier segment qui le définit.
fn extract_activity_type(gpx: &gpx::Gpx) -> Option<String> {
    for track in &gpx.tracks {
        if let Some(ref activity) = track.type_ {
            if !activity.is_empty() {
                return Some(activity.clone());
            }
        }
    }
    None
}

/// Calcul complet des statistiques d'un GPX.
/// Retourne un tuple (stats, nombre_total_de_points).
pub(crate) fn compute_stats(gpx: &gpx::Gpx) -> Result<(TraceStats, usize), String> {
    // Collecter tous les points dans l'ordre (coords, altitude, timestamp)
    let mut all_points: Vec<(f64, f64, Option<f64>, Option<time::OffsetDateTime>)> =
        Vec::new();

    for track in &gpx.tracks {
        for segment in &track.segments {
            for wp in &segment.points {
                let pt = wp.point();
                let lat = pt.y();
                let lon = pt.x();
                // Convertir gpx::Time en time::OffsetDateTime
                let time_opt = wp.time.map(|t| time::OffsetDateTime::from(t));
                all_points.push((lat, lon, wp.elevation, time_opt));
            }
        }
    }

    if all_points.is_empty() {
        return Err("Le fichier GPX ne contient aucun point.".to_string());
    }

    let points_count = all_points.len();

    // Point de départ et d'arrivée
    let (start_lat, start_lon, start_alt, _) = all_points[0];
    let (end_lat, end_lon, end_alt, _) = all_points[points_count - 1];

    let start_point = Point3D {
        lat: start_lat,
        lon: start_lon,
        alt: start_alt,
    };

    let end_point = Point3D {
        lat: end_lat,
        lon: end_lon,
        alt: end_alt,
    };

    // Calcul de la distance cumulée et des dénivelés
    let mut total_distance = 0.0_f64;
    let mut positive_elevation = 0.0_f64;
    let mut negative_elevation = 0.0_f64;
    let mut alt_min = f64::MAX;
    let mut alt_max = f64::MIN;
    let mut has_altitude = false;

    for window in all_points.windows(2) {
        let (lat1, lon1, alt1_opt, _) = window[0];
        let (lat2, lon2, alt2_opt, _) = window[1];

        // Distance 3D
        let dist_2d = haversine(lat1, lon1, lat2, lon2);
        let delta_alt = match (alt1_opt, alt2_opt) {
            (Some(a1), Some(a2)) => {
                let da = a2 - a1;
                // Dénivelés
                if da > 0.0 {
                    positive_elevation += da;
                } else {
                    negative_elevation += da.abs();
                }
                da
            }
            _ => 0.0, // altitude manquante → delta_alt = 0
        };
        let dist_3d = (dist_2d.powi(2) + delta_alt.powi(2)).sqrt();
        total_distance += dist_3d;
    }

    // Altitudes min / max
    for (_, _, alt_opt, _) in &all_points {
        if let Some(alt) = alt_opt {
            has_altitude = true;
            if *alt < alt_min {
                alt_min = *alt;
            }
            if *alt > alt_max {
                alt_max = *alt;
            }
        }
    }

    // Durée estimée (différence entre le premier et le dernier timestamp)
    let first_time = all_points.first().and_then(|p| p.3);
    let last_time = all_points.last().and_then(|p| p.3);
    let duration_s = match (first_time, last_time) {
        (Some(t_first), Some(t_last)) => {
            let delta = t_last - t_first;
            Some(delta.whole_seconds() as f64)
        }
        _ => None,
    };

    let stats = TraceStats {
        start_point: start_point.clone(),
        end_point: end_point.clone(),
        distance_m: total_distance,
        positive_elevation_m: positive_elevation,
        negative_elevation_m: negative_elevation,
        alt_min_m: if has_altitude { Some(alt_min) } else { None },
        alt_max_m: if has_altitude { Some(alt_max) } else { None },
        points_count,
        duration_s,
    };

    Ok((stats, points_count))
}

// ---------------------------------------------------------------------------
// Extraction des coordonnées LineString (au format Mapbox [lon, lat])
// ---------------------------------------------------------------------------

/// Extrait les coordonnées de tous les points du GPX au format Mapbox `[lon, lat]`.
///
/// Réutilise la même boucle d'itération que `compute_stats` (`tracks → segments → points`).
/// Le GPX fournit `lat = pt.y()` et `lon = pt.x()`, d'où `[lon, lat] = [pt.x(), pt.y()]`.
/// Lève une erreur explicite si le GPX contient strictement moins de 2 points
/// (une LineString valide en nécessite au moins 2).
pub(crate) fn extract_line_coordinates(gpx: &gpx::Gpx) -> Result<Vec<[f64; 2]>, String> {
    let mut coords: Vec<[f64; 2]> = Vec::new();

    for track in &gpx.tracks {
        for segment in &track.segments {
            for wp in &segment.points {
                let pt = wp.point();
                // Coordonnées Mapbox : [longitude, latitude] = [pt.x(), pt.y()]
                coords.push([pt.x(), pt.y()]);
            }
        }
    }

    if coords.len() < 2 {
        return Err(
            "Le fichier GPX contient moins de 2 points : impossible de créer une LineString."
                .to_string(),
        );
    }

    Ok(coords)
}

/// Construit une Feature GeoJSON (LineString) à partir des coordonnées et de la trace.
///
/// Le `properties.id` reprend l'UUID de la trace (clé de liaison avec `TraceMetadata`).
pub(crate) fn build_geojson_feature(coords: Vec<[f64; 2]>, id: &str, name: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "Feature",
        "geometry": {
            "type": "LineString",
            "coordinates": coords,
        },
        "properties": {
            "id": id,
            "name": name,
        }
    })
}

// ---------------------------------------------------------------------------
// Extraction des points avec distance cumulée (pour la vue d'édition caméra)
// ---------------------------------------------------------------------------

/// Extrait tous les points d'un GPX avec altitude et distance cumulée 3D.
///
/// Réutilise le même pattern d'itération et la formule Haversine que
/// `compute_stats`. Le premier point a `distance_m = 0`. La distance
/// cumulée est calculée en 3D (Haversine + delta_alt).
pub(crate) fn extract_points_with_distance(gpx: &gpx::Gpx) -> Result<Vec<TracePoint>, String> {
    let mut points: Vec<TracePoint> = Vec::new();
    let mut cumulated_distance = 0.0_f64;
    let mut prev: Option<(f64, f64, Option<f64>)> = None; // (lat, lon, alt)

    for track in &gpx.tracks {
        for segment in &track.segments {
            for wp in &segment.points {
                let pt = wp.point();
                let lat = pt.y();
                let lon = pt.x();
                let alt = wp.elevation;

                // Calculer la distance 3D par rapport au point précédent.
                if let Some((prev_lat, prev_lon, prev_alt)) = prev {
                    let dist_2d = haversine(prev_lat, prev_lon, lat, lon);
                    let delta_alt = match (prev_alt, alt) {
                        (Some(a1), Some(a2)) => a2 - a1,
                        _ => 0.0,
                    };
                    let dist_3d = (dist_2d.powi(2) + delta_alt.powi(2)).sqrt();
                    cumulated_distance += dist_3d;
                }

                points.push(TracePoint {
                    lat,
                    lon,
                    alt,
                    distance_m: cumulated_distance,
                });

                prev = Some((lat, lon, alt));
            }
        }
    }

    if points.is_empty() {
        return Err("Le fichier GPX ne contient aucun point.".to_string());
    }

    Ok(points)
}

// ---------------------------------------------------------------------------
// Gestion du registre traces.json
// ---------------------------------------------------------------------------

/// Charge le registre des traces depuis le fichier JSON.
/// Retourne un vecteur vide si le fichier n'existe pas ou est illisible.
///
/// **D1** : un registre au format pré-audit (contenant le champ
/// `"cleaning_status"`) est **ignoré** — la liste retournée est vide et le
/// fichier n'est **jamais écrasé par cette fonction**. Silencieux (D3b).
pub(crate) fn load_registry(traces_path: &Path) -> Vec<TraceMetadata> {
    if !traces_path.exists() {
        return Vec::new();
    }

    match std::fs::read_to_string(traces_path) {
        Ok(content) => {
            // D1 : registre obsolète (format pré-audit) → ignoré, sans log.
            if crate::gpx_audit::migration::is_obsolete_registry(&content) {
                return Vec::new();
            }
            match serde_json::from_str::<Vec<TraceMetadata>>(&content) {
                Ok(mut registry) => {
                    // Migration en mémoire du tri-état des communes : un
                    // registre antérieur n'a que le booléen.
                    for trace in &mut registry {
                        trace.normalize_communes_status();
                    }
                    registry
                }
                Err(e) => {
                    eprintln!("Erreur de lecture du registre traces.json : {}", e);
                    Vec::new()
                }
            }
        }
        Err(e) => {
            eprintln!("Impossible de lire traces.json : {}", e);
            Vec::new()
        }
    }
}

/// Sauvegarde le registre des traces avec une écriture atomique (fichier tmp + rename).
pub(crate) fn save_registry(traces_path: &Path, registry: &[TraceMetadata]) -> Result<(), String> {
    let tmp_path = traces_path.with_extension("json.tmp");
    let content =
        serde_json::to_string_pretty(registry).map_err(|e| format!("Sérialisation JSON : {}", e))?;
    std::fs::write(&tmp_path, content)
        .map_err(|e| format!("Écriture du registre temporaire : {}", e))?;
    std::fs::rename(&tmp_path, traces_path)
        .map_err(|e| format!("Renommage du registre : {}", e))?;
    Ok(())
}

/// Verrou des mutations du registre : **un seul écrivain à la fois**.
///
/// `save_registry` est atomique au niveau du fichier (tmp + rename), mais la
/// séquence `load → modifier → save` que fait chaque commande ne l'est pas :
/// deux commandes qui se chevauchent produisent une **mise à jour perdue** (la
/// dernière écriture écrase le champ modifié par l'autre). Le risque est réel
/// depuis que la détection des communes travaille en tâche de fond, pendant que
/// l'utilisateur agit.
static REGISTRY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Applique une mutation au registre des traces, **sous verrou** : le
/// chargement, la mutation et l'écriture forment une seule section critique.
///
/// La mutation reçoit le registre relu à la source et retourne ce que l'appelant
/// veut en tirer (l'entrée mise à jour, par exemple), ou une erreur qui annule
/// l'écriture.
///
/// À n'utiliser que pour la **mutation** : le calcul (analyse, réseau, écriture
/// du GPX) reste hors section critique, sans quoi une détection de plusieurs
/// dizaines de secondes gèlerait les gestes de l'interface. Les accès disque ici
/// sont synchrones, le verrou n'est donc jamais tenu à travers un `.await`.
pub(crate) fn update_registry<T, F>(traces_path: &Path, mutate: F) -> Result<T, String>
where
    F: FnOnce(&mut Vec<TraceMetadata>) -> Result<T, String>,
{
    // Un écrivain qui panique pendant la mutation ne doit pas condamner les
    // suivants : l'emprunt empoisonné est récupéré plutôt que propagé.
    let _guard = REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let mut registry = load_registry(traces_path);
    let outcome = mutate(&mut registry)?;
    save_registry(traces_path, &registry)?;
    Ok(outcome)
}

/// Écrit l'archive d'audit d'une trace « à auditer » à l'import.
///
/// Le résultat de détection est celui qui a servi à poser `needs_review` :
/// l'archiver évite de rejouer l'analyse à la première ouverture de `/audit`.
/// L'écriture est **best-effort** — un échec est loggé et l'import continue ;
/// la vue relancera la détection si l'archive manque.
fn write_import_audit_archive(
    mode_dir: &Path,
    trace_id: &str,
    params: &crate::gpx_audit::types::AuditParams,
    outcome: crate::gpx_audit::pipeline::DetectionOutcome,
) {
    let archive = crate::gpx_audit::archive::build_archive(
        trace_id,
        false,
        params.clone(),
        outcome.total_distance_m,
        outcome.points,
        outcome.findings,
    );

    if let Err(error) = crate::gpx_audit::archive::save_archive(
        &crate::gpx_audit::archive::archive_path(mode_dir, trace_id),
        &archive,
    ) {
        eprintln!(
            "[import_gpx] archive d'audit non écrite pour {} : {}",
            trace_id, error
        );
    }
}

// ---------------------------------------------------------------------------
// Commande Tauri : import_gpx_file
// ---------------------------------------------------------------------------

/// Importe un fichier GPX sélectionné par l'utilisateur via le sélecteur natif.
///
/// Le fichier est copié dans `{app_data_dir}/{active_mode}/gpx/` et les
/// métadonnées sont enregistrées dans `{app_data_dir}/{active_mode}/traces.json`.
#[tauri::command]
pub async fn import_gpx_file(app: tauri::AppHandle) -> Result<TraceMetadata, String> {
    // macOS : contournement d'un bug AppKit/ViewBridge connu — `+[NSOpenPanel
    // openPanel]` peut retourner NULL (voire rester bloqué avec la roue
    // colorée) quand un panneau précédent n'a pas fini d'être démonté par le
    // service système. Un court délai avant d'ouvrir le sélecteur laisse le
    // temps au service de se stabiliser (surtout pour les ouvertures
    // successives). Sans effet notable dans les autres cas.
    #[cfg(target_os = "macos")]
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    let start_time = std::time::Instant::now();

    // 1. Ouvrir le sélecteur de fichier natif (fichier unique, filtre .gpx)
    use tauri_plugin_dialog::DialogExt;

    let file_path = app
        .dialog()
        .file()
        .add_filter("Fichier GPX", &["gpx"])
        .set_title("Importer une trace GPX")
        .blocking_pick_file();

    let file_path = match file_path {
        Some(path) => path,
        None => return Err("Aucun fichier sélectionné.".to_string()),
    };
    let file_path: PathBuf = file_path.into_path().map_err(|e| e.to_string())?;

    // Sécurité : vérifier l'extension .gpx
    let extension = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if !extension.eq_ignore_ascii_case("gpx") {
        return Err("Le fichier sélectionné n'est pas un fichier .gpx.".to_string());
    }

    // 2. Résoudre les chemins du mode d'exécution actif
    let mode_dir = get_mode_dir(&app)?;
    let traces_path = get_traces_path(&mode_dir);

    // 3. Calculer le hash SHA256 (anti-doublon)
    let hash = compute_file_hash(&file_path)?;

    // 4. Charger le registre et vérifier les doublons
    //    (relecture de contrôle : la mutation, elle, passe par `update_registry`)
    let registry = load_registry(&traces_path);
    if registry.iter().any(|t| t.hash == hash) {
        return Err("Cette trace a déjà été importée.".to_string());
    }

    // 5. Parser le fichier GPX
    let file = std::fs::File::open(&file_path)
        .map_err(|e| format!("Ouverture du fichier : {}", e))?;
    let reader = BufReader::new(file);
    let gpx = gpx::read(reader).map_err(|e| format!("Fichier GPX invalide : {}", e))?;

    // 6. Extraire les métadonnées et calculer les statistiques
    let name = extract_name(&gpx, &file_path.to_string_lossy());
    let activity_type = extract_activity_type(&gpx);
    let detection = detect_editor(&gpx);
    let (stats, _) = compute_stats(&gpx)?;

    // 6bis. Audit GPX (module `gpx_audit`) : détection AR + RP sur les points
    //       du GPX, avec les paramètres `Audit.*`. La trace est « à auditer »
    //       dès qu'une anomalie est détectée.
    //
    //       La détection est **protégée contre tout panic imprévu** : un panic
    //       dans une commande async laisserait l'appelant (le frontend) bloqué
    //       sans réponse — l'import resterait muet après la sélection du
    //       fichier. En cas de défaillance, on replie sur « needs_review »
    //       (une trace non auditée doit l'être). La lecture des paramètres est
    //       asynchrone et sans panic (verrou tokio, repli sur les défauts).
    let audit_params = crate::gpx_audit::commands::read_audit_params(&app).await;
    // Le résultat complet est conservé : il servira à écrire l'archive
    // `audit.json` d'une trace « à auditer » sans rejouer l'analyse.
    let audit_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let raw = crate::gpx_audit::pipeline::raw_points_from_gpx(&gpx);
        crate::gpx_audit::pipeline::detect_all(raw, &audit_params)
    }))
    .ok();

    let audit_status = match &audit_result {
        // Détection réussie avec au moins une anomalie.
        Some(Ok(outcome)) if !outcome.findings.is_empty() => "needs_review".to_string(),
        // Détection réussie sans anomalie, ou trace trop courte après
        // consolidation : aucune anomalie AR/RP possible, la trace est réputée
        // propre.
        Some(Ok(_)) | Some(Err(_)) => "clean".to_string(),
        // Panique : repli « needs_review », sans résultat à archiver.
        None => "needs_review".to_string(),
    };

    // 7. Générer l'UUID de la trace et créer son dossier
    //    (`traces/{id}/` — le dossier est le discriminant de la trace).
    let id = uuid::Uuid::new_v4().to_string();
    let trace_dir = get_trace_dir(&mode_dir, &id)?;

    // 7bis. Copier le GPX dans le dossier de la trace (nom d'origine sanitizé ;
    //       pas de collision possible : le dossier est unique par trace).
    let raw_filename = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("trace.gpx");
    let stored_filename = sanitize_filename(raw_filename);
    let dest_path = trace_dir.join(&stored_filename);

    std::fs::copy(&file_path, &dest_path)
        .map_err(|e| format!("Copie du fichier GPX : {}", e))?;

    // 7ter. Archive d'audit d'une trace « à auditer ».
    //
    //       La détection a déjà été jouée pour décider du statut : son résultat
    //       complet (points consolidés, findings, paramètres) est archivé ici,
    //       sans relancer l'analyse. La vue `/audit` retrouve ainsi l'état dès
    //       sa première ouverture. Best-effort : un échec d'écriture n'empêche
    //       pas l'import — la vue relancera la détection si l'archive manque.
    if audit_status == "needs_review" {
        match audit_result {
            Some(Ok(outcome)) => {
                write_import_audit_archive(&mode_dir, &id, &audit_params, outcome);
            }
            Some(Err(_)) | None => {
                eprintln!(
                    "[import_gpx] archive d'audit non générée pour {} : détection indisponible",
                    id
                );
            }
        }
    }

    // 8. Construire la métadonnée
    let import_date = chrono::Utc::now().to_rfc3339();

    // 8bis. Générer la LineString GeoJSON et l'écrire dans `traces/{id}/trace.geojson`
    //       (après génération de l'UUID, avant la construction de TraceMetadata).
    let coords = extract_line_coordinates(&gpx)?;
    let feature = build_geojson_feature(coords, &id, &name);
    let geojson_path = get_geojson_path(&mode_dir, &id);
    // Écriture atomique (tmp + rename), cohérent avec save_registry.
    let geojson_tmp = geojson_path.with_extension("geojson.tmp");
    let geojson_content = serde_json::to_string_pretty(&feature)
        .map_err(|e| format!("Sérialisation GeoJSON : {}", e))?;
    std::fs::write(&geojson_tmp, geojson_content)
        .map_err(|e| format!("Écriture du fichier GeoJSON temporaire : {}", e))?;
    std::fs::rename(&geojson_tmp, &geojson_path)
        .map_err(|e| format!("Renommage du fichier GeoJSON : {}", e))?;

    // 8ter. Détection des passages multiples d'une trace **déjà valide**.
    //
    //       Une trace sans anomalie entre directement dans le parcours : la
    //       détection est jouée dans la foulée, sur le GPX qui vient d'être
    //       copié. Une trace à auditer attend `audit_validate` — la détection
    //       doit porter sur le GPX corrigé, pas sur la version fautive.
    //
    //       Best-effort : une défaillance laisse le statut vide, donc permissif,
    //       et n'empêche jamais l'import.
    let multiride = if audit_status == "clean" {
        let multiride_params =
            crate::gpx_multiride::commands::read_multiride_params(&app).await;
        crate::gpx_multiride::commands::detect_status(
            &mode_dir,
            &id,
            &stored_filename,
            &dest_path,
            multiride_params,
        )
    } else {
        None
    };

    // 8quater. Analyse altimétrique d'une trace déjà propre. Best-effort : un
    //          échec (absence d'altitude, trace dégénérée) ne bloque jamais
    //          l'import ; la vue relancera la détection à l'ouverture si le
    //          fichier manque.
    if audit_status == "clean" {
        let altimetrie_params =
            crate::gpx_altimetrie::commands::read_params(&app).await;
        crate::gpx_altimetrie::commands::generate_status(
            &mode_dir,
            &id,
            &dest_path,
            &stored_filename,
            altimetrie_params,
        );
    }

    let metadata = TraceMetadata {
        id,
        name,
        source: detection.name,
        source_url: detection.source_url,
        activity_type,
        filename: stored_filename,
        import_date,
        stats,
        hash,
        favorite: false,
        is_displayed: false,
        audit_status,
        audit_archived: false,
        // Renseignés ci-dessus pour une trace déjà valide ; `None` pour une trace
        // à auditer, dont la détection suivra la correction du GPX.
        multiride_status: multiride.as_ref().map(|(status, _)| status.clone()),
        multiride_complete: multiride.map(|(_, complete)| complete),
        // Nouvelle trace : la détection des communes reste à faire. Le front la
        // déclenchera aussitôt si la trace est déjà propre, à la validation de
        // l'audit sinon.
        communes_completed: false,
        communes_status: None,
        // L'analyse altimétrique générée automatiquement n'est qu'une
        // proposition : la validation appartient à l'opérateur.
        altimetrie_validated: false,
        altimetrie_climb_count: None,
        altimetrie_validated_climb_count: None,
        altimetrie_dplus_m: None,
        tunnels_status: None,
        tunnels_count: None,
        tunnels_validated_count: None,
        alternative: None,
        weather_updated_at: None,
    };

    // 9. Ajouter au registre et sauvegarder — registre relu sous le verrou :
    //    l'analyse d'audit qui précède a pu durer, une autre commande a pu
    //    écrire entre-temps.
    update_registry(&traces_path, |registry| {
        registry.push(metadata.clone());
        Ok(())
    })?;

    let elapsed = start_time.elapsed();
    println!(
        "[import_gpx] Trace « {} » importée en {} ms ({} points, {:.1} km).",
        metadata.name,
        elapsed.as_millis(),
        metadata.stats.points_count,
        metadata.stats.distance_m / 1000.0
    );

    Ok(metadata)
}

// ---------------------------------------------------------------------------
// Commande Tauri : get_traces
// ---------------------------------------------------------------------------

/// Retourne la liste des traces importées pour le mode d'exécution actif.
#[tauri::command]
pub async fn get_traces(app: tauri::AppHandle) -> Result<Vec<TraceMetadata>, String> {
    let mode_dir = get_mode_dir(&app)?;
    let traces_path = get_traces_path(&mode_dir);
    // Rattrapage de `multiride_complete` sur les registres antérieurs : la
    // carte du circuit doit connaître la complétude sans relire les fichiers au
    // montage de chaque carte. Idempotent, une fois le champ renseigné.
    crate::gpx_multiride::commands::backfill_completion(&mode_dir);
    // Une détection entièrement examinée est validée d'office : les registres
    // antérieurs encore `pending` sont alignés sur cette règle (fichier
    // compris), pour que la barrière de l'édition caméra ne demande plus de
    // sauvegarde globale.
    crate::gpx_multiride::commands::settle_complete_validations(&mode_dir);
    // Même logique pour le nombre de montées : l'icône `mdi-terrain` doit
    // pouvoir être blanche sur une analyse validée sans montée, sans relire
    // `altimetrie.json` au montage de chaque carte.
    crate::gpx_altimetrie::commands::backfill_climb_count(&mode_dir);
    crate::gpx_altimetrie::commands::backfill_dplus(&mode_dir);
    // Et pour l'état des tunnels : une analyse `tunnels.json` antérieure au
    // champ doit apparaître à valider sans relire le fichier sur chaque carte.
    crate::gpx_tunnels::commands::backfill_state(&mode_dir);
    // Enfin, la trace alternative : une méta absente alors que son sous-dossier
    // existe est reconstruite, et une méta orpheline (dossier disparu) est
    // retirée. Idempotent et sans effet quand tout est cohérent.
    crate::gpx_alternative::state::reconcile(&mode_dir);
    Ok(load_registry(&traces_path))
}

// ---------------------------------------------------------------------------
// Commande Tauri : delete_trace
// ---------------------------------------------------------------------------

/// Supprime une trace (dossier entier + entrée du registre) par son identifiant.
///
/// Tous les fichiers d'une trace vivent dans son dossier `traces/{id}/` (GPX,
/// backup `.orig`, GeoJSON, keyframes, nettoyage) : la suppression du dossier
/// **est** la cascade complète.
#[tauri::command]
pub async fn delete_trace(app: tauri::AppHandle, trace_id: String) -> Result<(), String> {
    let mode_dir = get_mode_dir(&app)?;
    let traces_path = get_traces_path(&mode_dir);

    // La présence est vérifiée avant toute suppression : une trace inconnue ne
    // doit rien détruire.
    let registry = load_registry(&traces_path);
    let trace_id_owned = registry
        .iter()
        .find(|t| t.id == trace_id)
        .map(|t| t.id.clone())
        .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;

    // 1) Supprimer le dossier de la trace (tolérant si absent) — contient le
    //    GPX, le backup `.orig`, le GeoJSON, les keyframes et les fichiers de
    //    nettoyage.
    let trace_dir = mode_dir.join("traces").join(&trace_id_owned);
    if trace_dir.exists() {
        std::fs::remove_dir_all(&trace_dir)
            .map_err(|e| format!("Suppression du dossier de la trace : {}", e))?;
    }

    // 2) Retirer l'entrée du registre, sous le verrou (écriture atomique).
    update_registry(&traces_path, |registry| {
        registry.retain(|t| t.id != trace_id_owned);
        Ok(())
    })?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Commande Tauri : update_trace
// ---------------------------------------------------------------------------

/// Met à jour partiellement les métadonnées d'une trace (favori, affichage).
///
/// Seuls les champs fournis (non `None`) sont modifiés. Le registre est
/// sauvegardé de manière atomique après la mutation.
#[tauri::command]
pub async fn update_trace(
    app: tauri::AppHandle,
    trace_id: String,
    favorite: Option<bool>,
    is_displayed: Option<bool>,
) -> Result<(), String> {
    let mode_dir = get_mode_dir(&app)?;
    let traces_path = get_traces_path(&mode_dir);

    update_registry(&traces_path, |registry| {
        let trace = registry
            .iter_mut()
            .find(|t| t.id == trace_id)
            .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;

        if let Some(fav) = favorite {
            trace.favorite = fav;
        }
        if let Some(disp) = is_displayed {
            trace.is_displayed = disp;
        }
        Ok(())
    })?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Commande Tauri : get_trace_geometry
// ---------------------------------------------------------------------------

/// Géométrie (LineString GeoJSON) d'une trace, retournée par `get_trace_geometry`.
#[derive(serde::Serialize)]
pub struct TraceGeometry {
    /// Identifiant (UUID) de la trace.
    pub id: String,
    /// Feature GeoJSON (LineString) de la trace.
    pub geometry: serde_json::Value,
}

/// Régénère le fichier `geojson/{trace_id}.geojson` depuis le GPX original.
///
/// Utilisé pour migrer les traces importées avant l'existence du dossier
/// `geojson/` (le fichier LineString n'était pas créé à l'import à l'époque),
/// et comme repli du module Communes quand la géométrie d'une trace manque.
/// Retourne la Feature GeoJSON fraîchement écrite. Écriture atomique.
pub(crate) fn rebuild_geometry_from_gpx(
    mode_dir: &Path,
    registry: &[TraceMetadata],
    trace_id: &str,
) -> Result<serde_json::Value, String> {
    let trace = registry
        .iter()
        .find(|t| t.id == trace_id)
        .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;

    let gpx_file = get_trace_gpx_path(mode_dir, trace_id, &trace.filename);
    rebuild_geometry_from_path(
        trace_id,
        &gpx_file,
        &get_geojson_path(mode_dir, trace_id),
        &trace.name,
    )
}

/// Régénère une géométrie GeoJSON depuis un GPX et un chemin de sortie donnés.
///
/// Point commun de la trace principale et de son alternative : la source et la
/// destination sont résolues par l'appelant, le nom de la Feature aussi.
fn rebuild_geometry_from_path(
    trace_id: &str,
    gpx_file: &Path,
    geojson_path: &Path,
    name: &str,
) -> Result<serde_json::Value, String> {
    if !gpx_file.exists() {
        return Err(format!(
            "Fichier GPX source introuvable pour la trace (id={}, fichier={:?})",
            trace_id, gpx_file
        ));
    }

    let file = std::fs::File::open(gpx_file)
        .map_err(|e| format!("Ouverture du fichier GPX : {}", e))?;
    let reader = BufReader::new(file);
    let gpx = gpx::read(reader).map_err(|e| format!("Fichier GPX invalide : {}", e))?;

    let coords = extract_line_coordinates(&gpx)?;
    let feature = build_geojson_feature(coords, trace_id, name);

    let geojson_tmp = geojson_path.with_extension("geojson.tmp");
    let geojson_content = serde_json::to_string_pretty(&feature)
        .map_err(|e| format!("Sérialisation GeoJSON : {}", e))?;
    std::fs::write(&geojson_tmp, geojson_content)
        .map_err(|e| format!("Écriture du fichier GeoJSON temporaire : {}", e))?;
    std::fs::rename(&geojson_tmp, geojson_path)
        .map_err(|e| format!("Renommage du fichier GeoJSON : {}", e))?;

    Ok(feature)
}

/// Coordonnées `[lon, lat]` de la trace persistée (`trace.geojson`).
///
/// Utilisé par les détections hermes (communes, tunnels) : le front ne transmet
/// jamais la géométrie, le backend relit son propre stockage. Si le fichier
/// GeoJSON manque (trace importée avant ce cache), il est régénéré depuis le
/// GPX.
pub(crate) fn load_trace_coordinates(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<Vec<[f64; 2]>, String> {
    let geojson_path = get_geojson_path(mode_dir, trace_id);
    let geometry = if geojson_path.exists() {
        let content = std::fs::read_to_string(&geojson_path)
            .map_err(|e| format!("Lecture de la géométrie de trace : {}", e))?;
        serde_json::from_str::<serde_json::Value>(&content)
            .map_err(|e| format!("Géométrie de trace illisible : {}", e))?
    } else {
        let registry = load_registry(&get_traces_path(mode_dir));
        rebuild_geometry_from_gpx(mode_dir, &registry, trace_id)?
    };
    coordinates_of(&geometry)
}

/// Coordonnées `[lon, lat]` de la source demandée (principale ou alternative).
pub(crate) fn load_trace_coordinates_variant(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<Vec<[f64; 2]>, String> {
    validate_variant(variant)?;
    if variant.is_none() {
        return load_trace_coordinates(mode_dir, trace_id);
    }

    let geojson_path = variant_geojson_path(mode_dir, trace_id, variant)?;
    let geometry = if geojson_path.exists() {
        let content = std::fs::read_to_string(&geojson_path)
            .map_err(|e| format!("Lecture de la géométrie de trace : {}", e))?;
        serde_json::from_str::<serde_json::Value>(&content)
            .map_err(|e| format!("Géométrie de trace illisible : {}", e))?
    } else {
        let registry = load_registry(&get_traces_path(mode_dir));
        let trace = registry
            .iter()
            .find(|t| t.id == trace_id)
            .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;
        let gpx_path = variant_gpx_path(mode_dir, trace_id, variant)?;
        let name = format!("{} (alternative)", trace.name);
        rebuild_geometry_from_path(trace_id, &gpx_path, &geojson_path, &name)?
    };

    coordinates_of(&geometry)
}

/// Extrait les coordonnées d'une Feature GeoJSON LineString.
fn coordinates_of(geometry: &serde_json::Value) -> Result<Vec<[f64; 2]>, String> {
    let raw = geometry
        .get("geometry")
        .and_then(|g| g.get("coordinates"))
        .and_then(|c| c.as_array())
        .ok_or_else(|| "Géométrie de trace illisible (LineString attendu).".to_string())?;

    raw.iter()
        .map(|point| {
            let unreadable = || "Coordonnée de trace illisible.".to_string();
            let pair = point.as_array().filter(|p| p.len() >= 2).ok_or_else(unreadable)?;
            let lon = pair[0].as_f64().ok_or_else(unreadable)?;
            let lat = pair[1].as_f64().ok_or_else(unreadable)?;
            Ok([lon, lat])
        })
        .collect()
}

/// Empreinte du GPX d'une trace telle que le registre la connaît (`None` si la
/// trace n'y figure pas).
///
/// Sert de témoin aux détections hermes : une empreinte différente en fin
/// d'analyse signifie qu'un audit a réécrit la trace et que le résultat décrit
/// l'ancienne géométrie.
pub(crate) fn trace_hash(mode_dir: &Path, trace_id: &str) -> Option<String> {
    load_registry(&get_traces_path(mode_dir))
        .into_iter()
        .find(|t| t.id == trace_id)
        .map(|t| t.hash)
}

/// Retourne la Feature LineString GeoJSON d'une trace par son identifiant.
///
/// Lit le fichier `{mode_dir}/traces/{trace_id}/trace.geojson` généré à
/// l'import. Si ce fichier manque, il est régénéré automatiquement depuis le
/// GPX original, puis mis en cache.
/// Le `properties.id` de la Feature correspond à l'UUID de la trace.
#[tauri::command]
pub async fn get_trace_geometry(
    app: tauri::AppHandle,
    trace_id: String,
    variant: Option<String>,
) -> Result<TraceGeometry, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant_ref = variant.as_deref();
    validate_variant(variant_ref)?;
    let geojson_path = variant_geojson_path(&mode_dir, &trace_id, variant_ref)?;

    // Cas normal : le fichier GeoJSON existe déjà, on le lit.
    if geojson_path.exists() {
        let content = std::fs::read_to_string(&geojson_path)
            .map_err(|e| format!("Lecture du fichier GeoJSON : {}", e))?;
        let geometry: serde_json::Value = serde_json::from_str(&content)
            .map_err(|e| format!("Fichier GeoJSON invalide : {}", e))?;
        return Ok(TraceGeometry {
            id: trace_id,
            geometry,
        });
    }

    // Cas de migration : le fichier manque, on le régénère depuis le GPX de la
    // source demandée.
    let traces_path = get_traces_path(&mode_dir);
    let registry = load_registry(&traces_path);
    let geometry = match variant_ref {
        None => rebuild_geometry_from_gpx(&mode_dir, &registry, &trace_id)?,
        Some(_) => {
            let trace = registry
                .iter()
                .find(|t| t.id == trace_id)
                .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;
            let gpx_file = variant_gpx_path(&mode_dir, &trace_id, variant_ref)?;
            let name = format!("{} (alternative)", trace.name);
            rebuild_geometry_from_path(&trace_id, &gpx_file, &geojson_path, &name)?
        }
    };

    Ok(TraceGeometry {
        id: trace_id,
        geometry,
    })
}

// ---------------------------------------------------------------------------
// Commande Tauri : get_trace_points
// ---------------------------------------------------------------------------

/// Retourne les points d'une trace avec altitude et distance cumulée 3D.
///
/// Re-parse le fichier GPX original à la demande (pas de persistance
/// intermédiaire). La distance cumulée est calculée via Haversine + delta_alt,
/// cohérente avec `compute_stats`.
#[tauri::command]
pub async fn get_trace_points(
    app: tauri::AppHandle,
    trace_id: String,
    variant: Option<String>,
) -> Result<TracePoints, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant_ref = variant.as_deref();
    validate_variant(variant_ref)?;

    // Le GPX de la source demandée : nom d'origine pour la principale, fichier
    // fixe dans le sous-dossier pour l'alternative.
    let gpx_file = variant_gpx_path(&mode_dir, &trace_id, variant_ref)?;
    if !gpx_file.exists() {
        return Err(format!(
            "Fichier GPX source introuvable pour la trace (id={}, fichier={:?})",
            trace_id, gpx_file
        ));
    }

    let file = std::fs::File::open(&gpx_file)
        .map_err(|e| format!("Ouverture du fichier GPX : {}", e))?;
    let reader = BufReader::new(file);
    let gpx = gpx::read(reader).map_err(|e| format!("Fichier GPX invalide : {}", e))?;

    let points = extract_points_with_distance(&gpx)?;

    Ok(TracePoints {
        id: trace_id,
        points,
    })
}

// ---------------------------------------------------------------------------
// Commandes Tauri : persistance des keyframes
// ---------------------------------------------------------------------------

/// Sauvegarde un jeu de keyframes (sérialisé en JSON par le frontend).
///
/// Le JSON est écrit dans `{mode_dir}/traces/{trace_id}/keyframes_{ratio}.json`
/// avec une écriture atomique (fichier tmp + rename), cohérente avec
/// `save_registry`. Le dossier de la trace est créé si nécessaire.
#[tauri::command]
pub async fn save_keyframes(
    app: tauri::AppHandle,
    trace_id: String,
    viewport_aspect: String,
    keyframes_json: serde_json::Value,
    variant: Option<String>,
) -> Result<(), String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant_ref = variant.as_deref();
    validate_variant(variant_ref)?;
    if variant_ref.is_some() {
        // Les keyframes d'une alternative n'ont de sens qu'une fois son GPX
        // publié : le dossier et la trace existent alors.
        let gpx_path = variant_gpx_path(&mode_dir, &trace_id, variant_ref)?;
        if !gpx_path.exists() {
            return Err(format!(
                "GPX alternatif introuvable pour la trace (id={}).",
                trace_id
            ));
        }
    }
    let path = variant_keyframes_path(&mode_dir, &trace_id, &viewport_aspect, variant_ref)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Création du dossier des keyframes ({}): {}",
                parent.display(),
                e
            )
        })?;
    }

    let tmp_path = path.with_extension("json.tmp");
    let content = serde_json::to_string_pretty(&keyframes_json)
        .map_err(|e| format!("Sérialisation keyframes : {}", e))?;
    std::fs::write(&tmp_path, content)
        .map_err(|e| format!("Écriture du fichier keyframes temporaire : {}", e))?;
    std::fs::rename(&tmp_path, &path)
        .map_err(|e| format!("Renommage du fichier keyframes : {}", e))?;

    Ok(())
}

/// Charge les keyframes persistés d'une trace pour un ratio d'écran donné.
///
/// Retourne `Some(serde_json::Value)` si le fichier existe, `None` sinon.
/// Le frontend est responsable du typage (cast vers `KeyframeSet`).
#[tauri::command]
pub async fn get_keyframes(
    app: tauri::AppHandle,
    trace_id: String,
    viewport_aspect: String,
    variant: Option<String>,
) -> Result<Option<serde_json::Value>, String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant_ref = variant.as_deref();
    validate_variant(variant_ref)?;
    let path = variant_keyframes_path(&mode_dir, &trace_id, &viewport_aspect, variant_ref)?;

    if !path.exists() {
        return Ok(None);
    }

    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("Lecture du fichier keyframes : {}", e))?;
    let value: serde_json::Value = serde_json::from_str(&content)
        .map_err(|e| format!("Fichier keyframes invalide : {}", e))?;

    Ok(Some(value))
}

/// Supprime le fichier keyframes d'une trace pour un ratio donné (tolérant si
/// absent).
#[tauri::command]
pub async fn delete_keyframes(
    app: tauri::AppHandle,
    trace_id: String,
    viewport_aspect: String,
    variant: Option<String>,
) -> Result<(), String> {
    let mode_dir = get_mode_dir(&app)?;
    let variant_ref = variant.as_deref();
    validate_variant(variant_ref)?;
    let path = variant_keyframes_path(&mode_dir, &trace_id, &viewport_aspect, variant_ref)?;

    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| format!("Suppression du fichier keyframes : {}", e))?;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Dossier temporaire isolé pour un test (nettoyé au préalable).
    fn test_mode_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vg2_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn make_trace(id: &str, filename: &str) -> TraceMetadata {
        TraceMetadata {
            id: id.to_string(),
            name: "Test trace".to_string(),
            source: "gpx".to_string(),
            source_url: None,
            activity_type: None,
            filename: filename.to_string(),
            import_date: "2026-01-01T00:00:00Z".to_string(),
            stats: TraceStats {
                start_point: Point3D { lat: 41.6, lon: 2.5, alt: None },
                end_point: Point3D { lat: 41.7, lon: 2.6, alt: None },
                distance_m: 1000.0,
                positive_elevation_m: 0.0,
                negative_elevation_m: 0.0,
                alt_min_m: None,
                alt_max_m: None,
                points_count: 2,
                duration_s: None,
            },
            hash: "sha256:test".to_string(),
            favorite: false,
            is_displayed: false,
            audit_status: "needs_review".to_string(),
            audit_archived: false,
            multiride_status: None,
            multiride_complete: None,
            communes_completed: false,
            communes_status: None,
            altimetrie_validated: false,
            altimetrie_climb_count: None,
            altimetrie_validated_climb_count: None,
            altimetrie_dplus_m: None,
            tunnels_status: None,
            tunnels_count: None,
            tunnels_validated_count: None,
            alternative: None,
            weather_updated_at: None,
        }
    }

    /// Un registre antérieur à l'archivage (sans `audit_archived`) se charge
    /// sans erreur : le champ retombe à `false`.
    #[test]
    fn load_registry_defaults_audit_archived_to_false() {
        let mode = test_mode_dir("audit_archived_absent");
        fs::create_dir_all(&mode).unwrap();
        let traces_path = mode.join("traces.json");

        // JSON d'un registre écrit avant l'apparition du champ.
        let mut value = serde_json::to_value(vec![make_trace("id-1", "a.gpx")]).unwrap();
        value[0]
            .as_object_mut()
            .unwrap()
            .remove("audit_archived");
        let legacy = serde_json::to_string(&value).unwrap();
        assert!(!legacy.contains("audit_archived"));
        fs::write(&traces_path, &legacy).unwrap();

        let loaded = load_registry(&traces_path);
        assert_eq!(loaded.len(), 1);
        assert!(!loaded[0].audit_archived);
    }

    /// Un registre antérieur au module météo se charge sans erreur : la date
    /// de mise à jour tombe à `None` et aucune fraîcheur n'est affichée.
    #[test]
    fn load_registry_defaults_weather_updated_at_to_none() {
        let mode = test_mode_dir("weather_updated_at_absent");
        fs::create_dir_all(&mode).unwrap();
        let traces_path = mode.join("traces.json");

        let mut value = serde_json::to_value(vec![make_trace("id-1", "a.gpx")]).unwrap();
        value[0]
            .as_object_mut()
            .unwrap()
            .remove("weather_updated_at");
        let legacy = serde_json::to_string(&value).unwrap();
        assert!(!legacy.contains("weather_updated_at"));
        fs::write(&traces_path, &legacy).unwrap();

        let loaded = load_registry(&traces_path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].weather_updated_at, None);
    }

    /// Un registre antérieur à la détection des passages multiples (sans
    /// `multiride_status`) se charge sans erreur : le champ retombe à `None`,
    /// valeur **permissive** — aucune trace existante n'est bloquée par le
    /// verrou Multiride.
    #[test]
    fn load_registry_defaults_multiride_status_to_none() {
        let mode = test_mode_dir("multiride_status_absent");
        fs::create_dir_all(&mode).unwrap();
        let traces_path = mode.join("traces.json");

        // JSON d'un registre écrit avant l'apparition du champ.
        let mut value = serde_json::to_value(vec![make_trace("id-1", "a.gpx")]).unwrap();
        value[0]
            .as_object_mut()
            .unwrap()
            .remove("multiride_status");
        let legacy = serde_json::to_string(&value).unwrap();
        assert!(!legacy.contains("multiride_status"));
        fs::write(&traces_path, &legacy).unwrap();

        let loaded = load_registry(&traces_path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].multiride_status, None);
    }

    /// Un registre antérieur à la détection des communes (sans
    /// `communes_completed` ni `communes_status`) se charge sans erreur : le
    /// booléen retombe à `false` — l'information absente vaut « détection non
    /// réalisée » — et le tri-état est dérivé à `"none"`. La tâche de fond
    /// rattrapera la trace au lancement.
    #[test]
    fn load_registry_defaults_communes_completed_to_false() {
        let mode = test_mode_dir("communes_absent");
        fs::create_dir_all(&mode).unwrap();
        let traces_path = mode.join("traces.json");

        // JSON d'un registre écrit avant l'apparition des champs.
        let mut value = serde_json::to_value(vec![make_trace("id-1", "a.gpx")]).unwrap();
        let object = value[0].as_object_mut().unwrap();
        object.remove("communes_completed");
        object.remove("communes_status");
        let legacy = serde_json::to_string(&value).unwrap();
        assert!(!legacy.contains("communes_completed"));
        assert!(!legacy.contains("communes_status"));
        fs::write(&traces_path, &legacy).unwrap();

        let loaded = load_registry(&traces_path);
        assert_eq!(loaded.len(), 1);
        assert!(!loaded[0].communes_completed);
        assert_eq!(loaded[0].communes_status.as_deref(), Some("none"));
    }

    /// Un registre antérieur où la détection était marquée faite prend le statut
    /// `"complete"` : le tri-état ne provoque pas de re-détection massive.
    #[test]
    fn load_registry_derives_a_complete_status_from_the_legacy_flag() {
        let mode = test_mode_dir("communes_derived");
        fs::create_dir_all(&mode).unwrap();
        let traces_path = mode.join("traces.json");

        let mut value = serde_json::to_value(vec![make_trace("id-1", "a.gpx")]).unwrap();
        let object = value[0].as_object_mut().unwrap();
        object.insert("communes_completed".to_string(), true.into());
        object.remove("communes_status");
        fs::write(&traces_path, serde_json::to_string(&value).unwrap()).unwrap();

        let loaded = load_registry(&traces_path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].communes_status.as_deref(), Some("complete"));
    }

    /// Deux mutations concurrentes du registre ne se perdent plus : le verrou de
    /// `update_registry` sérialise la séquence charger → modifier → écrire.
    ///
    /// Sans lui, la seconde écriture — chargée avant la première — écraserait le
    /// champ modifié par la première : c'est le défaut constaté en production,
    /// quand la détection des communes travaillait pendant une validation
    /// d'audit.
    #[test]
    fn concurrent_registry_updates_do_not_lose_each_other() {
        let mode = test_mode_dir("registry_lock");
        fs::create_dir_all(&mode).unwrap();
        let traces_path = mode.join("traces.json");
        save_registry(
            &traces_path,
            &[make_trace("id-1", "a.gpx"), make_trace("id-2", "b.gpx")],
        )
        .unwrap();

        // Le premier écrivain tient la section critique un instant (comme une
        // écriture de fichier) ; le second survient pendant ce temps.
        let writer_a = {
            let path = traces_path.clone();
            std::thread::spawn(move || {
                update_registry(&path, |registry| {
                    registry[0].favorite = true;
                    std::thread::sleep(std::time::Duration::from_millis(80));
                    Ok(())
                })
            })
        };
        let writer_b = {
            let path = traces_path.clone();
            std::thread::spawn(move || {
                update_registry(&path, |registry| {
                    registry[1].is_displayed = true;
                    Ok(())
                })
            })
        };

        writer_a.join().unwrap().unwrap();
        writer_b.join().unwrap().unwrap();

        let registry = load_registry(&traces_path);
        assert!(registry[0].favorite, "la modification du premier écrivain est conservée");
        assert!(registry[1].is_displayed, "celle du second l'est aussi");

        let _ = fs::remove_dir_all(&mode);
    }

    /// La migration déplace chaque fichier de l'ancien agencement plat vers le
    /// dossier de la trace, retire les anciens dossiers vides, et **supprime**
    /// le dossier hérité de l'ancien module de nettoyage (fichiers obsolètes).
    #[test]
    fn migrate_mode_storage_moves_files_to_trace_dir() {
        let mode = test_mode_dir("migrate");
        let id = "abc-123";
        let gpx_name = "2024_ma_route.gpx";

        // Ancien agencement.
        fs::create_dir_all(mode.join("gpx")).unwrap();
        fs::create_dir_all(mode.join("geojson")).unwrap();
        fs::create_dir_all(mode.join("keyframes")).unwrap();
        fs::create_dir_all(mode.join("cleaning")).unwrap();
        fs::write(mode.join("gpx").join(gpx_name), "gpx").unwrap();
        fs::write(mode.join("gpx").join(format!("{}.gpx.orig", gpx_name)), "orig").unwrap();
        fs::write(mode.join("geojson").join(format!("{}.geojson", id)), "geo").unwrap();
        fs::write(mode.join("keyframes").join(format!("{}_169.json", id)), "k169").unwrap();
        fs::write(mode.join("keyframes").join(format!("{}_43.json", id)), "k43").unwrap();
        // Fichiers de travail de l'ancien module : obsolètes (décision 10).
        fs::write(mode.join("cleaning").join(format!("{}.spike.json", id)), "w1").unwrap();
        fs::write(mode.join("cleaning").join(format!("{}.spike.decisions.json", id)), "d1").unwrap();

        // Registre.
        let registry = vec![make_trace(id, gpx_name)];
        let traces_path = mode.join("traces.json");
        fs::write(&traces_path, serde_json::to_string(&registry).unwrap()).unwrap();

        migrate_mode_storage(&mode).unwrap();

        let td = mode.join("traces").join(id);
        assert_eq!(fs::read_to_string(td.join(gpx_name)).unwrap(), "gpx");
        assert_eq!(fs::read_to_string(td.join(format!("{}.gpx.orig", gpx_name))).unwrap(), "orig");
        assert_eq!(fs::read_to_string(td.join("trace.geojson")).unwrap(), "geo");
        assert_eq!(fs::read_to_string(td.join("keyframes_169.json")).unwrap(), "k169");
        assert_eq!(fs::read_to_string(td.join("keyframes_43.json")).unwrap(), "k43");
        // Les fichiers de travail de l'ancien module ne sont plus migrés.
        assert!(!td.join("cleaning.spike.json").exists());
        assert!(!td.join("cleaning.spike.decisions.json").exists());
        // Anciens dossiers retirés (vides), dossier de travail hérité supprimé.
        for d in ["gpx", "geojson", "keyframes", "cleaning"] {
            assert!(!mode.join(d).exists(), "{} devrait avoir été retiré", d);
        }
        // traces.json reste au niveau du mode.
        assert!(traces_path.exists());
    }

    /// D1 — un registre au format pré-audit (contenant `"cleaning_status"`) est
    /// ignoré : liste vide, fichier jamais écrasé.
    #[test]
    fn load_registry_ignores_obsolete_registry() {
        let mode = test_mode_dir("obsolete");
        fs::create_dir_all(&mode).unwrap();
        let traces_path = mode.join("traces.json");
        let registry = vec![make_trace("id-1", "a.gpx")];

        // Registre au format pré-audit : on réinjecte le champ retiré dans le
        // JSON sérialisé, comme le produisaient les versions antérieures.
        let json = serde_json::to_string(&registry).unwrap();
        let obsolete = json.replace(
            "\"audit_status\"",
            "\"cleaning_status\":\"clean\",\"audit_status\"",
        );
        assert!(obsolete.contains("\"cleaning_status\""));
        fs::write(&traces_path, &obsolete).unwrap();

        assert!(load_registry(&traces_path).is_empty());
        // Le fichier n'est pas modifié (D1 : jamais écrasé par le chargement).
        assert_eq!(fs::read_to_string(&traces_path).unwrap(), obsolete);

        // Registre au format courant : chargé normalement.
        fs::write(&traces_path, &json).unwrap();
        let loaded = load_registry(&traces_path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "id-1");
    }

    /// Un registre absent ou illisible retourne une liste vide (pas de panic).
    #[test]
    fn load_registry_handles_missing_and_invalid_files() {
        let mode = test_mode_dir("invalid");
        fs::create_dir_all(&mode).unwrap();
        let traces_path = mode.join("traces.json");

        assert!(load_registry(&traces_path).is_empty());

        fs::write(&traces_path, "{ pas du json").unwrap();
        assert!(load_registry(&traces_path).is_empty());
    }

    /// La migration est **idempotente** : un second appel ne fait rien (et ne
    /// casse pas les fichiers déjà en place).
    #[test]
    fn migrate_mode_storage_is_idempotent() {
        let mode = test_mode_dir("migrate_idem");
        let id = "def-456";
        let gpx_name = "trace.gpx";

        fs::create_dir_all(mode.join("gpx")).unwrap();
        fs::create_dir_all(mode.join("geojson")).unwrap();
        fs::write(mode.join("gpx").join(gpx_name), "gpx").unwrap();
        fs::write(mode.join("geojson").join(format!("{}.geojson", id)), "geo").unwrap();
        let registry = vec![make_trace(id, gpx_name)];
        fs::write(mode.join("traces.json"), serde_json::to_string(&registry).unwrap()).unwrap();

        migrate_mode_storage(&mode).unwrap();
        migrate_mode_storage(&mode).unwrap();

        let td = mode.join("traces").join(id);
        assert_eq!(fs::read_to_string(td.join(gpx_name)).unwrap(), "gpx");
        assert_eq!(fs::read_to_string(td.join("trace.geojson")).unwrap(), "geo");
    }

    #[test]
    fn import_writes_an_audit_archive_for_a_non_clean_trace() {
        let mode = test_mode_dir("audit_archive_import");
        let trace_id = "trace-a-auditer";
        let params = crate::gpx_audit::commands::default_audit_params();
        let outcome = crate::gpx_audit::pipeline::DetectionOutcome {
            points: Vec::new(),
            total_distance_m: 1234.5,
            findings: Vec::new(),
        };

        write_import_audit_archive(&mode, trace_id, &params, outcome);

        let archive = crate::gpx_audit::archive::load_archive(
            &crate::gpx_audit::archive::archive_path(&mode, trace_id),
            trace_id,
        )
        .expect("archive d'audit écrite");
        assert!(!archive.validated, "l'archive d'import n'est pas validée");
        assert_eq!(archive.trace_id, trace_id);
        assert_eq!(archive.total_distance_m, 1234.5);

        let _ = fs::remove_dir_all(&mode);
    }
}
