//! Types du module Tunnels.
//!
//! Ils sont sérialisés en **camelCase** : `tunnels.json` est un contrat de
//! sortie consommé par la vue, et les commandes Tauri suivent la convention IPC
//! du reste de l'application.
//!
//! Le fichier est à la fois **état restaurable** et sortie d'analyse :
//! - `tunnels` porte les tronçons détectés ou créés manuellement ;
//! - `groupId` regroupe des tronçons fusionnés **sans les rendre continus** :
//!   la géométrie réelle de chaque tronçon est conservée, l'écart entre deux
//!   tronçons reste du terrain découvert ;
//! - `params` documente la détection qui a produit le fichier.
//!
//! Les statuts de validation (`waiting_validate` / `success`) ne sont **pas**
//! stockés ici : ils vivent dans le registre des traces, comme
//! `altimetrie_validated`, afin que l'icône du circuit puisse les lire sans
//! ouvrir le fichier.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Version du format du fichier. Une version inconnue est ignorée par
/// `file::load_file`, qui laisse l'appelant relancer la détection.
pub const FILE_VERSION: u32 = 1;

// ─── Statuts du registre ──────────────────────────────────────────────

/// Fichier présent avec au moins un tunnel, pas encore validé par l'opérateur.
pub const STATUS_WAITING_VALIDATE: &str = "waiting_validate";
/// Fichier validé par une sauvegarde opérateur, ou détection sans tunnel.
pub const STATUS_SUCCESS: &str = "success";
/// La trace sort de la couverture du dataset servi : `tunnels: []` ne dit rien
/// de la présence réelle d'un tunnel. Statut terminal pour le rattrapage, la
/// relance reste manuelle depuis l'onglet Tunnels.
pub const STATUS_OUTSIDE_COVERAGE: &str = "outside_coverage";

// ─── Paramètres ───────────────────────────────────────────────────────

/// Paramètres transmis à hermes. Le chemin de configuration est
/// `Tunnels.Detection.minLength` dans `settings.default.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelParams {
    /// Longueur minimale d'un tunnel détecté sur la trace (m).
    #[serde(default = "default_min_length_m")]
    pub min_length_m: f64,
}

fn default_min_length_m() -> f64 {
    25.0
}

impl Default for TunnelParams {
    fn default() -> Self {
        Self {
            min_length_m: default_min_length_m(),
        }
    }
}

/// Activation du module Tunnels.
#[derive(Debug, Clone, PartialEq)]
pub struct TunnelSupport {
    pub actif: bool,
}

impl Default for TunnelSupport {
    fn default() -> Self {
        Self {
            actif: true,
        }
    }
}

// ─── Fichier tunnels.json ─────────────────────────────────────────────

/// Racine du fichier `traces/{trace_id}/tunnels.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelFile {
    pub version: u32,
    pub trace_id: String,
    /// Date de la détection qui a créé le fichier ; `None` pour un fichier
    /// créé uniquement par des ajouts manuels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_at: Option<String>,
    /// Date de la dernière écriture (détection ou sauvegarde), ISO 8601.
    pub updated_at: String,
    pub params: TunnelParams,
    /// Tunnels triés par `startKm` croissant.
    #[serde(default)]
    pub tunnels: Vec<Tunnel>,
    /// Altitudes d'origine des points lissés sous les tunnels validés.
    ///
    /// Le relevé vit à la **racine** du fichier, et non dans `Tunnel` : il doit
    /// survivre à la réécriture du tableau `tunnels`, donc à la suppression d'un
    /// tunnel validé, dont les altitudes restent à rétablir.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elevation_backups: Vec<TunnelElevationBackup>,
    /// Clés d'origine des tunnels **supprimés** par l'utilisateur.
    ///
    /// Tombstones : la suppression ne change pas le GPX. Les conserver permet à
    /// l'alternative de retirer les tunnels correspondants même si elle est
    /// créée après la suppression. Une clé réapparue est retirée de la liste.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deleted_origin_keys: Vec<String>,
}

/// Relevé des altitudes d'origine d'un groupe de tunnels lissé.
///
/// Une validation de tunnel réécrit les `<ele>` des points de l'**enveloppe**
/// du groupe ; ce relevé permet de rétablir exactement la trace quand
/// l'opérateur retire son marqueur d'examen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelElevationBackup {
    /// Identifiant du groupe lissé (celui de son premier tronçon).
    pub tunnel_id: String,
    /// Index du premier point modifié, dans l'ordre du fichier GPX.
    pub first_index: usize,
    /// Altitudes d'origine des points modifiés ; `None` = point sans `<ele>`.
    pub eles: Vec<Option<f64>>,
    /// Nombre de points du GPX au moment du lissage (garde d'indice).
    pub point_count: usize,
    /// Empreinte du premier point modifié (garde d'indice).
    pub first_lat: f64,
    pub first_lon: f64,
    /// Empreinte du dernier point modifié (garde d'indice).
    pub last_lat: f64,
    pub last_lon: f64,
}

/// Un tunnel, tronçon réel de la trace.
///
/// `groupId` identifie un groupe de tronçons fusionnés : chaque tronçon garde
/// ses bornes propres. Une fusion ne crée donc jamais de tunnel continu sur
/// l'écart entre deux tronçons.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tunnel {
    /// Identifiant stable pour la sélection et les opérations de l'IHM.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub way_id: Option<String>,
    /// Ways OSM couvertes par le tunnel logique (détection hermes).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub way_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub start_km: f64,
    pub end_km: f64,
    /// Longueur dérivée, recalculée côté Rust à chaque sauvegarde.
    pub length_m: f64,
    /// `"osm"` pour une détection, `"manual"` pour une création opérateur.
    pub detection_method: String,
    /// Groupe de fusion ; absent pour un tunnel isolé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    /// L'élément a été **examiné et accepté** par l'utilisateur.
    ///
    /// Marqueur d'examen, indépendant du statut du registre (`tunnels_status`,
    /// posé par la sauvegarde) : il alimente le compteur d'avancement de la vue
    /// et fige les bornes jusqu'à son retrait. Les tronçons d'un groupe le
    /// portent tous — un groupe est un élément de la liste. Additif et facultatif
    /// à la lecture — un fichier antérieur se relit « à examiner ».
    #[serde(default)]
    pub valide: bool,
    /// Clé d'origine du tronçon (`tn:…`), calculée à la détection sur son
    /// enveloppe et conservée par toutes les éditions. Elle identifie le tunnel
    /// équivalent dans la trace alternative. Absente des fichiers antérieurs
    /// (backfill à la lecture) et d'une création manuelle (calculée à la
    /// première sauvegarde).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_key: Option<String>,
}

// ─── Compteurs ────────────────────────────────────────────────────────

/// Nombre de tunnels logiques : les membres d'un même `groupId` comptent une
/// fois. Partagé par le moteur hermes et les tests.
pub fn group_count(tunnels: &[Tunnel]) -> u32 {
    let mut groups: HashSet<&str> = HashSet::new();
    let mut singles = 0_u32;
    for tunnel in tunnels {
        match tunnel.group_id.as_deref() {
            Some(group) => {
                groups.insert(group);
            }
            None => singles += 1,
        }
    }
    groups.len() as u32 + singles
}

/// Nombre de tunnels logiques **entièrement validés**.
///
/// Un groupe ne compte que si tous ses tronçons portent le marqueur d'examen :
/// c'est la somme des validations individuelles qui fait avancer l'icône du
/// circuit, jamais la validation globale de l'analyse.
pub fn validated_group_count(tunnels: &[Tunnel]) -> u32 {
    let mut groups: HashMap<&str, bool> = HashMap::new();
    let mut singles = 0_u32;
    for tunnel in tunnels {
        match tunnel.group_id.as_deref() {
            Some(group) => {
                let complete = groups.entry(group).or_insert(true);
                *complete &= tunnel.valide;
            }
            None => {
                if tunnel.valide {
                    singles += 1;
                }
            }
        }
    }
    groups.values().filter(|complete| **complete).count() as u32 + singles
}

/// Résultat de `tunnels_detect_hermes` (camelCase côté IPC).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelDetection {
    pub file: TunnelFile,
    /// `waiting_validate`, `success` ou `outside_coverage`.
    pub status: String,
    /// Dataset servi qui a produit la détection.
    pub dataset_id: String,
    /// Vrai quand aucun point de la trace ne tombe dans la couverture du
    /// dataset — un résultat vide ne dit alors rien des tunnels réels.
    pub outside_coverage: bool,
}
