//! Informations de synthèse d'un circuit, pour le volet « Info » de la carte.
//!
//! La commande `get_trace_info` agrège, **en lecture seule**, les artefacts
//! déjà écrits par les modules :
//! - `audit.json` — compteurs d'aller-retours traités / non traités ;
//! - `multiride.json` — compteurs de segments traités / non traités ;
//! - `altimetrie.json` — montées simples / fusionnées / séparées et profil
//!   d'altitude sous-échantillonné ;
//! - `communes.json` — nombre de communes distinctes traversées.
//!
//! Elle évite à la carte de charger les archives complètes (points d'audit,
//! emprunts, profil de plusieurs milliers de points) pour n'afficher que des
//! compteurs et une sparkline. Chaque bloc est `None` quand le fichier
//! correspondant est absent ou illisible : ce n'est pas une erreur, la carte
//! affiche simplement l'information comme indisponible.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::gpx_altimetrie::types::{
    AltimetrieClimb, AltimetrieFile, AltimetrieProfilePoint,
};
use crate::gpx_audit::types::{EditKind, FindingKind, FindingStatus};
use crate::gpx_communes::types::CommunePassage;
use crate::gpx_multiride::types::MultiridePassage;
use crate::import_gpx::get_mode_dir;

/// Nombre maximal de points du profil renvoyés à la carte. Le volet Info
/// n'affiche qu'une sparkline : inutile de transférer les milliers de points
/// du profil complet.
const PROFILE_SAMPLE_MAX: usize = 120;

// ─── Contrats IPC ─────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditInfo {
    pub ar_total: usize,
    pub ar_treated: usize,
    pub ar_pending: usize,
    pub rp_total: usize,
    pub rp_treated: usize,
    pub rp_pending: usize,
    /// Modifications manuelles de la trace : déports du départ, de l'arrivée,
    /// et reroutages (portions remplacées + segments ré-routés).
    pub start_edits: usize,
    pub end_edits: usize,
    pub reroutes: usize,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MultirideInfo {
    pub segments_total: usize,
    pub segments_treated: usize,
    pub segments_pending: usize,
    pub updated_at: String,
}

/// Point allégé du profil : la carte n'a besoin que de la distance et de
/// l'altitude pour tracer la sparkline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProfilePoint {
    pub d: f64,
    pub ele: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClimbInfo {
    pub index: usize,
    pub start_km: f64,
    pub end_km: f64,
    pub avg_slope_pct: f64,
    pub is_merged: bool,
    pub is_separated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AltimetrieInfo {
    pub simple_climbs: usize,
    pub merged_climbs: usize,
    pub separated_climbs: usize,
    /// L'opérateur a validé l'analyse (sauvegarde depuis la vue Altimétrie).
    pub validated: bool,
    pub updated_at: String,
    pub profile: Vec<ProfilePoint>,
    pub climbs: Vec<ClimbInfo>,
    pub alt_min_m: f64,
    pub alt_max_m: f64,
    pub total_distance_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunesInfo {
    pub commune_count: usize,
}

/// Synthèse de la trace alternative : distance et D+ lissé du GPX publié,
/// lus dans la méta du registre. Absente tant qu'aucun GPX n'est publié.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlternativeInfo {
    pub distance_m: f64,
    /// D+ lissé issu de l'altimétrie alternative ; `None` tant qu'elle manque.
    pub dplus_m: Option<f64>,
    pub published_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceInfo {
    pub audit: Option<AuditInfo>,
    pub multiride: Option<MultirideInfo>,
    pub altimetrie: Option<AltimetrieInfo>,
    pub communes: Option<CommunesInfo>,
    pub alternative: Option<AlternativeInfo>,
}

// ─── Lecture allégée de l'archive d'audit ─────────────────────────────

/// Vue partielle d'un finding : seuls son type et son statut comptent.
#[derive(Debug, Serialize, Deserialize)]
struct FindingSummary {
    kind: FindingKind,
    status: FindingStatus,
}

/// Vue partielle d'un segment d'édition : seuls ses compteurs de ré-routage
/// comptent pour le volet Info.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditSegmentSummary {
    #[serde(default)]
    reroutes: usize,
}

/// Vue partielle d'une édition de trace : sa nature et le cumul de ses
/// ré-routages. Serde ignore les points insérés et l'instantané d'annulation.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditSummary {
    kind: EditKind,
    #[serde(default)]
    segments: Vec<EditSegmentSummary>,
}

/// Vue partielle de `audit.json` : le volet Info n'a besoin que des findings,
/// des éditions et de l'horodatage. Serde ignore les champs non déclarés, en
/// particulier `points` et les enregistrements d'annulation — la trace de
/// travail peut peser plusieurs mégaoctets et n'a aucune raison d'être
/// désérialisée pour compter des anomalies.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuditSummaryFile {
    version: u32,
    trace_id: String,
    updated_at: String,
    findings: Vec<FindingSummary>,
    #[serde(default)]
    edits: Vec<EditSummary>,
}

fn load_audit_summary(mode_dir: &Path, trace_id: &str) -> Option<AuditInfo> {
    let path = crate::gpx_audit::archive::archive_path(mode_dir, trace_id);
    let content = std::fs::read_to_string(path).ok()?;
    let file: AuditSummaryFile = serde_json::from_str(&content).ok()?;
    // Même tolérance que `archive::load_archive` : version inconnue ou archive
    // rattachée à une autre trace → pas d'information.
    if file.version != crate::gpx_audit::archive::ARCHIVE_VERSION
        || file.trace_id != trace_id
    {
        return None;
    }
    Some(audit_info(&file.findings, &file.edits, &file.updated_at))
}

// ─── Agrégations pures ────────────────────────────────────────────────

/// Compteurs d'une famille de findings (AR ou RP).
///
/// Un finding est traité dès qu'il n'est plus `pending` : corrigé (suppression
/// ou routage) ou marqué faux positif.
fn count_findings(
    findings: &[FindingSummary],
    kind: FindingKind,
) -> (usize, usize, usize) {
    let total = findings
        .iter()
        .filter(|finding| finding.kind == kind)
        .count();
    let treated = findings
        .iter()
        .filter(|finding| {
            finding.kind == kind && finding.status != FindingStatus::Pending
        })
        .count();
    (total, treated, total - treated)
}

/// Compteurs des **aller-retours**, des **rond-points** et des **modifications
/// manuelles** d'un audit.
///
/// Les modifications ne comptent pas dans AR/RP : elles ont leurs propres
/// compteurs. Un **reroutage** est une portion remplacée ou un segment
/// ré-routé après sa création (compteur porté par le segment).
fn audit_info(
    findings: &[FindingSummary],
    edits: &[EditSummary],
    updated_at: &str,
) -> AuditInfo {
    let (ar_total, ar_treated, ar_pending) =
        count_findings(findings, FindingKind::Ar);
    let (rp_total, rp_treated, rp_pending) =
        count_findings(findings, FindingKind::Rp);

    let start_edits = edits
        .iter()
        .filter(|edit| edit.kind == EditKind::Start)
        .count();
    let end_edits = edits
        .iter()
        .filter(|edit| edit.kind == EditKind::End)
        .count();
    let reroutes = edits
        .iter()
        .filter(|edit| edit.kind == EditKind::Portion)
        .count()
        + edits
            .iter()
            .flat_map(|edit| edit.segments.iter())
            .map(|segment| segment.reroutes)
            .sum::<usize>();

    AuditInfo {
        ar_total,
        ar_treated,
        ar_pending,
        rp_total,
        rp_treated,
        rp_pending,
        start_edits,
        end_edits,
        reroutes,
        updated_at: updated_at.to_string(),
    }
}

/// Compteurs des **segments** de passages multiples.
///
/// Un segment est traité quand un de ses emprunts porte un verdict —
/// approuvé (`valide`) ou écarté (`faux_positif`). Un segment fusionné sans
/// verdict reste à examiner, comme dans la vue Multiride.
fn multiride_info(passages: &[MultiridePassage], updated_at: &str) -> MultirideInfo {
    let mut segments: BTreeMap<usize, bool> = BTreeMap::new();
    for passage in passages {
        let treated = segments.entry(passage.segment).or_insert(false);
        *treated = *treated || passage.valide || passage.faux_positif;
    }

    let total = segments.len();
    let treated = segments.values().filter(|value| **value).count();

    MultirideInfo {
        segments_total: total,
        segments_treated: treated,
        segments_pending: total - treated,
        updated_at: updated_at.to_string(),
    }
}

/// Montées, profil sous-échantillonné et bornes d'altitude.
fn altimetrie_info(
    profile: &[AltimetrieProfilePoint],
    climbs: &[AltimetrieClimb],
    validated: bool,
    updated_at: &str,
    fallback_total_distance_m: f64,
) -> AltimetrieInfo {
    let simple = climbs
        .iter()
        .filter(|climb| !climb.is_merged && !climb.is_separated)
        .count();
    let merged = climbs.iter().filter(|climb| climb.is_merged).count();
    let separated = climbs.iter().filter(|climb| climb.is_separated).count();

    let (alt_min, alt_max) = profile.iter().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(min, max), point| (min.min(point.ele), max.max(point.ele)),
    );
    let has_profile = !profile.is_empty();

    AltimetrieInfo {
        simple_climbs: simple,
        merged_climbs: merged,
        separated_climbs: separated,
        validated,
        updated_at: updated_at.to_string(),
        profile: sample_profile(profile),
        climbs: climbs
            .iter()
            .map(|climb| ClimbInfo {
                index: climb.index,
                start_km: climb.start_km,
                end_km: climb.end_km,
                avg_slope_pct: climb.avg_slope_pct,
                is_merged: climb.is_merged,
                is_separated: climb.is_separated,
            })
            .collect(),
        alt_min_m: if has_profile { alt_min } else { 0.0 },
        alt_max_m: if has_profile { alt_max } else { 0.0 },
        total_distance_m: profile
            .last()
            .map(|point| point.d)
            .unwrap_or(fallback_total_distance_m),
    }
}

/// Sous-échantillonne le profil à `PROFILE_SAMPLE_MAX` points, en conservant
/// toujours le dernier point (la fin de la trace).
fn sample_profile(profile: &[AltimetrieProfilePoint]) -> Vec<ProfilePoint> {
    if profile.is_empty() {
        return Vec::new();
    }

    let step = profile.len().div_ceil(PROFILE_SAMPLE_MAX).max(1);
    let mut sampled: Vec<ProfilePoint> = profile
        .iter()
        .step_by(step)
        .map(|point| ProfilePoint {
            d: point.d,
            ele: point.ele,
        })
        .collect();

    if let Some(last) = profile.last() {
        if sampled.last().map(|point| point.d) != Some(last.d) {
            sampled.push(ProfilePoint {
                d: last.d,
                ele: last.ele,
            });
        }
    }
    sampled
}

/// Nombre de **communes distinctes** traversées. Le fichier décrit chaque
/// passage : une commune empruntée deux fois ne compte qu'une fois.
fn communes_info(passages: &[CommunePassage]) -> CommunesInfo {
    let names: BTreeSet<&str> = passages
        .iter()
        .map(|passage| passage.commune.as_str())
        .collect();
    CommunesInfo {
        commune_count: names.len(),
    }
}

// ─── Construction et commande ─────────────────────────────────────────

/// Agrège les quatre artefacts d'une trace. Tolérant : un fichier absent ou
/// illisible laisse simplement son bloc à `None`.
pub fn build_trace_info(mode_dir: &Path, trace_id: &str) -> TraceInfo {
    let audit = load_audit_summary(mode_dir, trace_id);

    let multiride = crate::gpx_multiride::commands::load_impl(mode_dir, trace_id)
        .map(|archive| multiride_info(&archive.passages, &archive.updated_at));

    let entry = crate::import_gpx::load_registry(&crate::import_gpx::get_traces_path(mode_dir))
        .into_iter()
        .find(|trace| trace.id == trace_id);
    let altimetrie_validated = entry
        .as_ref()
        .map(|trace| trace.altimetrie_validated)
        .unwrap_or(false);
    // Seule une alternative **publiée** (GPX sur disque) est une trace à part
    // entière : une alternative en cours d'édition n'a pas de synthèse.
    let alternative = entry
        .as_ref()
        .and_then(|trace| trace.alternative.as_ref())
        .and_then(|meta| {
            meta.published_at.as_ref().map(|published_at| AlternativeInfo {
                distance_m: meta.distance_m,
                dplus_m: meta.dplus_m,
                published_at: published_at.clone(),
            })
        });

    let altimetrie = crate::gpx_altimetrie::file::load_file(
        &crate::gpx_altimetrie::file::file_path(mode_dir, trace_id),
        trace_id,
    )
    .map(|file: AltimetrieFile| {
        altimetrie_info(
            &file.profile,
            &file.climbs,
            altimetrie_validated,
            &file.updated_at,
            file.trace.total_distance_m,
        )
    });

    let communes = crate::gpx_communes::file::load_file(mode_dir, trace_id)
        .map(|passages| communes_info(&passages));

    TraceInfo {
        audit,
        multiride,
        altimetrie,
        communes,
        alternative,
    }
}

/// Informations de synthèse d'un circuit (volet Info de la carte).
#[tauri::command]
pub async fn get_trace_info(
    app: tauri::AppHandle,
    trace_id: String,
) -> Result<TraceInfo, String> {
    let mode_dir = get_mode_dir(&app)?;
    Ok(build_trace_info(&mode_dir, &trace_id))
}

// ─── Tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpx_altimetrie::types::AltimetrieMergedPart;
    use crate::gpx_multiride::types::{MultirideLatLon, MultirideSens};

    fn finding(kind: FindingKind, status: FindingStatus) -> FindingSummary {
        FindingSummary { kind, status }
    }

    fn passage(segment: usize, valide: bool, faux_positif: bool) -> MultiridePassage {
        MultiridePassage {
            segment,
            passage: 1,
            sens: MultirideSens::Reference,
            faux_positif,
            point_entree: 1,
            point_sortie: 2,
            km_entree: 0.0,
            km_sortie: 1.0,
            longueur_km: 1.0,
            fusionne: false,
            valide,
            avant_fusion: None,
            bornes_avant: None,
            origin_key: None,
            segment_key: None,
            entree: MultirideLatLon {
                lat: 45.0,
                lon: 2.0,
            },
            sortie: MultirideLatLon {
                lat: 45.0,
                lon: 2.1,
            },
        }
    }

    fn climb(
        index: usize,
        is_merged: bool,
        is_separated: bool,
        avg_slope_pct: f64,
    ) -> AltimetrieClimb {
        AltimetrieClimb {
            id: index as u32 + 1,
            index,
            start_km: index as f64 * 2.0,
            end_km: index as f64 * 2.0 + 1.5,
            start_progress: 0.0,
            end_progress: 0.1,
            d_plus_m: 100.0,
            avg_slope_pct,
            alt_start_m: 100.0,
            alt_end_m: 200.0,
            merged_count: if is_merged { 1 } else { 0 },
            fallback: false,
            valide: false,
            is_merged,
            is_separated,
            group_id: if is_separated { Some(1) } else { None },
            origin_key: None,
            merged_parts: if is_merged {
                Some(vec![AltimetrieMergedPart {
                    part_index: 0,
                    start_km: 0.0,
                    end_km: 0.5,
                    start_progress: 0.0,
                    end_progress: 0.05,
                    d_plus_m: 50.0,
                    avg_slope_pct: 5.0,
                    alt_start_m: 100.0,
                    alt_end_m: 150.0,
                    origin_key: None,
                }])
            } else {
                None
            },
        }
    }

    fn profile_point(d: f64, ele: f64) -> AltimetrieProfilePoint {
        AltimetrieProfilePoint {
            d,
            ele,
            lat: 45.0,
            lon: 2.0,
        }
    }

    fn commune(name: &str) -> CommunePassage {
        CommunePassage {
            commune: name.to_string(),
            passage: 1,
            nb_passages_total: 1,
            km_entree: 0.0,
            km_sortie: 1.0,
            longueur_km: 1.0,
            ambiguous: false,
        }
    }

    #[test]
    fn audit_counts_aller_retours_and_roundabouts() {
        let findings = vec![
            finding(FindingKind::Ar, FindingStatus::Pending),
            finding(FindingKind::Ar, FindingStatus::Corrected),
            finding(FindingKind::Ar, FindingStatus::Fp),
            finding(FindingKind::Rp, FindingStatus::Pending),
            finding(FindingKind::Rp, FindingStatus::Corrected),
        ];

        let info = audit_info(&findings, &[], "2026-10-20T10:00:00Z");
        assert_eq!(info.ar_total, 3);
        assert_eq!(info.ar_treated, 2);
        assert_eq!(info.ar_pending, 1);
        assert_eq!(info.rp_total, 2);
        assert_eq!(info.rp_treated, 1);
        assert_eq!(info.rp_pending, 1);
        assert_eq!(info.start_edits, 0);
        assert_eq!(info.end_edits, 0);
        assert_eq!(info.reroutes, 0);
        assert_eq!(info.updated_at, "2026-10-20T10:00:00Z");
    }

    #[test]
    fn audit_counts_manual_edits_separately() {
        // Les modifications manuelles ne touchent pas AR/RP : elles ont leurs
        // propres compteurs, les reroutages cumulant portions et segments
        // ré-routés.
        let edits = vec![
            EditSummary {
                kind: EditKind::Start,
                segments: Vec::new(),
            },
            EditSummary {
                kind: EditKind::End,
                segments: Vec::new(),
            },
            EditSummary {
                kind: EditKind::Portion,
                segments: vec![EditSegmentSummary { reroutes: 2 }],
            },
        ];

        let info = audit_info(&[], &edits, "2026-10-20T10:00:00Z");
        assert_eq!(info.ar_total, 0);
        assert_eq!(info.rp_total, 0);
        assert_eq!(info.start_edits, 1);
        assert_eq!(info.end_edits, 1);
        assert_eq!(info.reroutes, 3, "une portion + deux ré-routages");
    }

    #[test]
    fn multiride_counts_segments_once() {
        let passages = vec![
            passage(1, true, false),
            passage(2, false, true),
            passage(3, false, false),
            // Un segment fusionné sans verdict reste à examiner.
            passage(4, false, false),
        ];

        let info = multiride_info(&passages, "2026-10-20T11:00:00Z");
        assert_eq!(info.segments_total, 4);
        assert_eq!(info.segments_treated, 2);
        assert_eq!(info.segments_pending, 2);
    }

    #[test]
    fn altimetrie_counts_climbs_and_samples_the_profile() {
        let climbs = vec![
            climb(0, false, false, 4.0),
            climb(1, false, false, 6.0),
            climb(2, true, false, 8.0),
            climb(3, false, true, 5.0),
        ];
        let profile: Vec<_> = (0..=1000)
            .map(|index| profile_point(index as f64 * 10.0, 100.0 + index as f64))
            .collect();

        let info = altimetrie_info(
            &profile,
            &climbs,
            true,
            "2026-10-20T12:00:00Z",
            9999.0,
        );
        assert_eq!(info.simple_climbs, 2);
        assert_eq!(info.merged_climbs, 1);
        assert_eq!(info.separated_climbs, 1);
        assert!(info.validated);
        assert_eq!(info.updated_at, "2026-10-20T12:00:00Z");
        assert!(info.profile.len() <= PROFILE_SAMPLE_MAX + 1);
        assert_eq!(info.profile.last().map(|point| point.d), Some(10_000.0));
        assert_eq!(info.alt_min_m, 100.0);
        assert_eq!(info.alt_max_m, 1100.0);
        assert_eq!(info.total_distance_m, 10_000.0);
    }

    #[test]
    fn communes_counts_distinct_names() {
        let passages = vec![commune("Toulouse"), commune("Toulouse"), commune("Blagnac")];
        let info = communes_info(&passages);
        assert_eq!(info.commune_count, 2);
    }

    #[test]
    fn audit_file_is_read_without_its_points() {
        let mode_dir = std::env::temp_dir().join(format!(
            "vg2-trace-info-{}",
            uuid::Uuid::new_v4()
        ));
        let trace_id = "t-audit";
        let trace_dir = mode_dir.join("traces").join(trace_id);
        std::fs::create_dir_all(&trace_dir).expect("dossier de trace");

        // Le fichier ne porte volontairement pas de `points` : la lecture
        // partielle doit suffire au volet Info.
        let file = AuditSummaryFile {
            version: crate::gpx_audit::archive::ARCHIVE_VERSION,
            trace_id: trace_id.to_string(),
            updated_at: "2026-10-20T10:00:00Z".to_string(),
            findings: vec![
                finding(FindingKind::Ar, FindingStatus::Corrected),
                finding(FindingKind::Ar, FindingStatus::Pending),
                finding(FindingKind::Rp, FindingStatus::Fp),
            ],
            edits: Vec::new(),
        };
        std::fs::write(
            crate::gpx_audit::archive::archive_path(&mode_dir, trace_id),
            serde_json::to_string(&file).expect("sérialisation"),
        )
        .expect("écriture de l'archive");

        let info = load_audit_summary(&mode_dir, trace_id).expect("archive lue");
        assert_eq!(info.ar_total, 2);
        assert_eq!(info.ar_treated, 1);
        assert_eq!(info.ar_pending, 1);
        assert_eq!(info.rp_total, 1);
        assert_eq!(info.rp_treated, 1);
        assert_eq!(info.rp_pending, 0);

        let _ = std::fs::remove_dir_all(&mode_dir);
    }

    fn trace_metadata(
        id: &str,
        alternative: Option<crate::import_gpx::AlternativeMeta>,
    ) -> crate::import_gpx::TraceMetadata {
        use crate::import_gpx::{Point3D, TraceMetadata, TraceStats};
        TraceMetadata {
            id: id.to_string(),
            name: "Trace de test".to_string(),
            source: "test".to_string(),
            source_url: None,
            activity_type: None,
            filename: "trace.gpx".to_string(),
            import_date: "2026-01-01T00:00:00Z".to_string(),
            stats: TraceStats {
                start_point: Point3D { lat: 45.0, lon: 2.0, alt: Some(100.0) },
                end_point: Point3D { lat: 45.1, lon: 2.1, alt: Some(100.0) },
                distance_m: 1000.0,
                positive_elevation_m: 100.0,
                negative_elevation_m: 100.0,
                alt_min_m: Some(100.0),
                alt_max_m: Some(200.0),
                points_count: 10,
                duration_s: None,
            },
            hash: "sha256:test".to_string(),
            favorite: false,
            is_displayed: false,
            audit_status: "clean".to_string(),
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
            alternative,
            weather_updated_at: None,
        }
    }

    #[test]
    fn alternative_info_requires_published_gpx() {
        let mode_dir =
            std::env::temp_dir().join(format!("vg2-trace-info-alt-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&mode_dir).expect("dossier temporaire");
        let trace_id = "t-alt";

        // Alternative seulement ébauchée (aucune publication) : pas de synthèse.
        let mut meta = crate::import_gpx::AlternativeMeta {
            distance_m: 1234.0,
            dplus_m: Some(210.0),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            ..Default::default()
        };
        crate::import_gpx::save_registry(
            &crate::import_gpx::get_traces_path(&mode_dir),
            &[trace_metadata(trace_id, Some(meta.clone()))],
        )
        .expect("écriture du registre");
        assert!(build_trace_info(&mode_dir, trace_id).alternative.is_none());

        // Publiée : distance et D+ lissé remontent au volet Info.
        meta.published_at = Some("2026-01-02T00:00:00Z".to_string());
        crate::import_gpx::save_registry(
            &crate::import_gpx::get_traces_path(&mode_dir),
            &[trace_metadata(trace_id, Some(meta))],
        )
        .expect("écriture du registre");
        let alternative = build_trace_info(&mode_dir, trace_id)
            .alternative
            .expect("l'alternative publiée doit être exposée");
        assert_eq!(alternative.distance_m, 1234.0);
        assert_eq!(alternative.dplus_m, Some(210.0));
        assert_eq!(alternative.published_at, "2026-01-02T00:00:00Z");

        let _ = std::fs::remove_dir_all(&mode_dir);
    }
}
