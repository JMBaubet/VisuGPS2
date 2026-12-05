//! Types de la **trace alternative**.
//!
//! L'alternative est une trace dérivée d'une trace principale `clean` par les
//! éditions du mini-éditeur d'audit (déports, portions). Son état éditable est
//! écrit dans `traces/{trace_id}/alternative/alternative.json` : il réutilise
//! les types de l'audit (`AuditPoint`, `TraceEdit`) pour que les commandes
//! d'édition existantes s'appliquent sans traduction.

use serde::{Deserialize, Serialize};

use crate::gpx_audit::types::{AuditPoint, TraceEdit};

/// Version du format d'état alternatif. Un état d'une autre version est ignoré
/// par `load_state` (la base est reconstruite depuis le GPX principal).
pub const STATE_VERSION: u32 = 1;

/// État persisté de la trace alternative (`alternative.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlternativeState {
    /// Version du format (`STATE_VERSION`).
    pub version: u32,
    /// Trace principale à laquelle l'alternative est rattachée.
    pub trace_id: String,
    /// Empreinte du GPX principal au moment de la dérivation (traçabilité ;
    /// l'invalidation est portée par le cycle de vie, pas par ce champ).
    #[serde(default)]
    pub base_hash: String,
    /// Horodatage ISO 8601 UTC de la dernière écriture de l'état.
    pub updated_at: String,
    /// Date de publication du GPX alternatif ; `None` tant qu'il n'existe pas.
    #[serde(default)]
    pub published_at: Option<String>,
    /// Empreinte `points + edits` au moment de la publication. C'est elle qui
    /// décide si le GPX publié est encore à jour (`needs_publish`), sans
    /// dépendre de la précision de l'horloge.
    #[serde(default)]
    pub published_state_hash: Option<String>,
    /// Trace de travail alternative, avec ses identifiants stables.
    pub points: Vec<AuditPoint>,
    /// Éditions appliquées à l'alternative, dans l'ordre d'application.
    #[serde(default)]
    pub edits: Vec<TraceEdit>,
}

/// Vue IPC de l'état alternatif, enrichie des mesures affichées par la carte
/// alternative et de l'état de publication.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlternativeStateView {
    pub trace_id: String,
    pub points: Vec<AuditPoint>,
    pub edits: Vec<TraceEdit>,
    /// Distance 3D de la trace de travail alternative (m).
    pub distance_m: f64,
    /// D+ brut de la trace de travail alternative (m) — estimation affichée
    /// pendant la construction ; le D+ lissé publié vient de l'altimétrie.
    pub dplus_m: f64,
    /// Date de publication du GPX alternatif, `None` tant qu'il n'existe pas.
    pub published_at: Option<String>,
    /// `true` quand l'état diffère du GPX publié : le bouton « Recréer le GPX »
    /// doit être proposé.
    pub needs_publish: bool,
}

/// Résultat de la publication du GPX alternatif.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlternativeWriteResult {
    /// Date de la publication.
    pub published_at: String,
    /// Distance 3D du GPX publié (m).
    pub distance_m: f64,
    /// D+ lissé de l'altimétrie alternative, `None` tant qu'elle n'est pas
    /// générée.
    pub dplus_m: Option<f64>,
    /// Toujours `false` après une publication réussie.
    pub needs_publish: bool,
}

/// Éléments de l'alternative **identiques** à ceux de la trace principale.
///
/// L'identité repose sur la **clé d'origine** de chaque élément (calculée à la
/// détection et conservée par les éditions) ; les fichiers antérieurs, sans
/// clé, retombent sur l'appariement historique à **1 m près** sur les deux
/// extrémités. Ces éléments ne sont pas validables depuis l'alternative — leur
/// validation et leurs modifications sont héritées de la principale.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedElements {
    /// Identifiants des montées alternatives partagées.
    pub climb_ids: Vec<u32>,
    /// Clés des groupes de tunnels alternatifs partagés (`groupId`, ou `id`
    /// pour un tunnel isolé).
    pub tunnel_group_keys: Vec<String>,
    /// Clés des segments Multiride alternatifs partagés (`segmentKey`).
    pub multiride_segment_keys: Vec<String>,
}
