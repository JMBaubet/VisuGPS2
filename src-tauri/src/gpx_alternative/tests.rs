//! Tests du socle de la trace alternative : chemins, état, mesures,
//! publication de l'état dans le registre, suppression et réconciliation.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use crate::gpx_altimetrie::types::AltimetrieClimb;
use crate::gpx_audit::export::iso_now;
use crate::gpx_audit::types::{AuditPoint, EditKind, EditUndo, TraceEdit};
use crate::gpx_multiride::types::{MultirideLatLon, MultiridePassage, MultirideSens};
use crate::gpx_tunnels::types::Tunnel;
use crate::import_gpx::{
    alternative_dir, get_traces_path, load_registry, save_registry, update_registry, variant_dir,
    variant_geojson_path, variant_gpx_path, variant_keyframes_path, Point3D, TraceMetadata,
    TraceStats,
};

use super::export;
use super::shared;
use super::state;
use super::types::{AlternativeState, STATE_VERSION};

const GPX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <trk>
    <name>Trace alternative de test</name>
    <trkseg>
      <trkpt lat="43.0000" lon="7.0000"><ele>10.0</ele></trkpt>
      <trkpt lat="43.0010" lon="7.0010"><ele>20.0</ele></trkpt>
      <trkpt lat="43.0020" lon="7.0020"><ele>15.0</ele></trkpt>
    </trkseg>
  </trk>
</gpx>"#;

fn test_mode_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vg2_alt_{}_{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dossier de test");
    dir
}

fn trace_metadata(id: &str, filename: &str, audit_status: &str) -> TraceMetadata {
    TraceMetadata {
        id: id.to_string(),
        name: "Test trace".to_string(),
        source: "gpx".to_string(),
        source_url: None,
        activity_type: None,
        filename: filename.to_string(),
        import_date: "2026-01-01T00:00:00Z".to_string(),
        stats: TraceStats {
            start_point: Point3D { lat: 43.0, lon: 7.0, alt: Some(10.0) },
            end_point: Point3D { lat: 43.002, lon: 7.002, alt: Some(15.0) },
            distance_m: 274.0,
            positive_elevation_m: 10.0,
            negative_elevation_m: 5.0,
            alt_min_m: Some(10.0),
            alt_max_m: Some(20.0),
            points_count: 3,
            duration_s: None,
        },
        hash: "sha256:test".to_string(),
        favorite: false,
        is_displayed: false,
        audit_status: audit_status.to_string(),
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

/// Crée un mode avec une trace enregistrée et son GPX.
fn seed(mode: &Path, audit_status: &str) {
    let trace_dir = mode.join("traces").join("id-1");
    std::fs::create_dir_all(&trace_dir).expect("dossier de trace");
    std::fs::write(trace_dir.join("trace.gpx"), GPX).expect("GPX de test");
    save_registry(
        &get_traces_path(mode),
        &[trace_metadata("id-1", "trace.gpx", audit_status)],
    )
    .expect("registre de test");
}

fn sample_edit() -> TraceEdit {
    TraceEdit {
        id: "edit-1".to_string(),
        kind: EditKind::Portion,
        segments: Vec::new(),
        inserted_ids: Vec::new(),
        anchor_before_id: None,
        anchor_after_id: None,
        undo: EditUndo {
            orig_pts: Vec::new(),
            first_no: 1,
            absorbed_fp: Vec::new(),
        },
    }
}

fn sample_points() -> Vec<AuditPoint> {
    vec![
        AuditPoint { id: 0, lat: 43.0, lon: 7.0, ele: Some(10.0) },
        AuditPoint { id: 1, lat: 43.001, lon: 7.001, ele: Some(20.0) },
        AuditPoint { id: 2, lat: 43.002, lon: 7.002, ele: Some(15.0) },
    ]
}

/// Ouvre la base principale, décale le dernier point et persiste une édition.
fn save_modified(mode: &Path) -> Vec<AuditPoint> {
    let base = state::open(mode, "id-1").expect("ouverture");
    let mut points = base.points;
    points[2].lat += 0.0005;
    points[2].lon += 0.0005;
    state::save(mode, "id-1", points.clone(), vec![sample_edit()]).expect("sauvegarde");
    points
}

#[test]
fn measure_uses_3d_distance_and_positive_gain() {
    let points = vec![
        AuditPoint { id: 0, lat: 43.0, lon: 7.0, ele: Some(10.0) },
        AuditPoint { id: 1, lat: 43.0, lon: 7.001, ele: Some(20.0) },
    ];
    let (distance_m, dplus_m) = state::measure(&points);
    assert!(distance_m > 70.0, "distance 3D attendue, obtenue {distance_m}");
    assert!((dplus_m - 10.0).abs() < 1e-6);
}

#[test]
fn state_hash_is_stable_and_sensitive_to_edits() {
    let points = vec![AuditPoint { id: 0, lat: 43.0, lon: 7.0, ele: None }];
    let first = state::state_hash(&points, &[]).expect("empreinte");
    let second = state::state_hash(&points, &[]).expect("empreinte");
    assert_eq!(first, second);

    let with_edit = state::state_hash(&points, &[sample_edit()]).expect("empreinte");
    assert_ne!(first, with_edit);
}

#[test]
fn open_builds_a_base_from_the_main_gpx() {
    let mode = test_mode_dir("open_base");
    seed(&mode, "clean");

    let view = state::open(&mode, "id-1").expect("ouverture");
    assert_eq!(view.points.len(), 3);
    assert!(view.edits.is_empty());
    assert!(view.distance_m > 100.0);
    assert_eq!(view.published_at, None);
    assert!(!view.needs_publish);
    assert!(!state::state_path(&mode, "id-1").exists(), "aucune écriture à l'ouverture");
}

#[test]
fn open_refuses_a_trace_that_is_not_clean() {
    let mode = test_mode_dir("open_needs_review");
    seed(&mode, "needs_review");
    assert!(state::open(&mode, "id-1").is_err());
}

#[test]
fn save_persists_the_state_and_creates_the_registry_meta() {
    let mode = test_mode_dir("save_state");
    seed(&mode, "clean");
    let base = state::open(&mode, "id-1").expect("ouverture");

    let saved = state::save(&mode, "id-1", base.points.clone(), vec![sample_edit()])
        .expect("sauvegarde");
    assert_eq!(saved.edits.len(), 1);
    assert!(saved.needs_publish);
    assert_eq!(saved.published_at, None);

    let on_disk = state::load_state(&mode, "id-1").expect("état persisté");
    assert_eq!(on_disk.edits.len(), 1);
    assert_eq!(on_disk.trace_id, "id-1");

    let registry = load_registry(&get_traces_path(&mode));
    let meta = registry[0].alternative.as_ref().expect("méta créée");
    assert_eq!(meta.published_at, None);
    assert!(!meta.updated_at.is_empty(), "horodatage posé");
}

#[test]
fn removing_the_last_unpublished_edit_erases_the_state_and_meta() {
    let mode = test_mode_dir("save_empty_unpublished");
    seed(&mode, "clean");
    let base = state::open(&mode, "id-1").expect("ouverture");
    state::save(&mode, "id-1", base.points.clone(), vec![sample_edit()]).expect("sauvegarde");

    let view = state::save(&mode, "id-1", base.points, Vec::new()).expect("dernière suppression");
    assert!(view.edits.is_empty());
    assert_eq!(view.published_at, None);
    assert!(!state::state_path(&mode, "id-1").exists());
    assert!(load_registry(&get_traces_path(&mode))[0]
        .alternative
        .is_none());
}

#[test]
fn removing_the_last_edit_of_a_published_alternative_is_refused() {
    let mode = test_mode_dir("save_empty_published");
    seed(&mode, "clean");
    let base = state::open(&mode, "id-1").expect("ouverture");

    let state = AlternativeState {
        version: STATE_VERSION,
        trace_id: "id-1".to_string(),
        base_hash: "sha256:test".to_string(),
        updated_at: iso_now(),
        published_at: Some("2026-01-01T00:00:00Z".to_string()),
        published_state_hash: Some("sha256:published".to_string()),
        points: base.points.clone(),
        edits: vec![sample_edit()],
    };
    let path = state::state_path(&mode, "id-1");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dossier");
    std::fs::write(&path, serde_json::to_string(&state).expect("JSON")).expect("état");
    // Un état publié suppose un GPX publié : sans lui, les champs de
    // publication seraient ignorés.
    std::fs::write(state::alt_gpx_path(&mode, "id-1"), GPX).expect("GPX alternatif");

    let error = state::save(&mode, "id-1", base.points, Vec::new()).expect_err("refus attendu");
    assert!(error.contains("GPX alternatif"), "message obtenu : {error}");
}

#[test]
fn load_state_ignores_a_state_attached_to_another_trace() {
    let mode = test_mode_dir("load_other_trace");
    let path = state::state_path(&mode, "id-1");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dossier");
    let state = AlternativeState {
        version: STATE_VERSION,
        trace_id: "autre".to_string(),
        base_hash: "sha256:test".to_string(),
        updated_at: iso_now(),
        published_at: None,
        published_state_hash: None,
        points: Vec::new(),
        edits: Vec::new(),
    };
    std::fs::write(&path, serde_json::to_string(&state).expect("JSON")).expect("état");
    assert!(state::load_state(&mode, "id-1").is_none());
}

#[test]
fn remove_all_deletes_the_folder_and_the_meta() {
    let mode = test_mode_dir("remove_all");
    seed(&mode, "clean");
    let base = state::open(&mode, "id-1").expect("ouverture");
    state::save(&mode, "id-1", base.points, vec![sample_edit()]).expect("sauvegarde");

    state::remove_all(&mode, "id-1").expect("suppression");
    assert!(!crate::import_gpx::alternative_dir(&mode, "id-1").exists());
    assert!(load_registry(&get_traces_path(&mode))[0]
        .alternative
        .is_none());
}

#[test]
fn reconcile_rebuilds_a_missing_meta() {
    let mode = test_mode_dir("reconcile_create");
    seed(&mode, "clean");
    let base = state::open(&mode, "id-1").expect("ouverture");
    state::save(&mode, "id-1", base.points, vec![sample_edit()]).expect("sauvegarde");
    update_registry(&get_traces_path(&mode), |registry| {
        registry[0].alternative = None;
        Ok(())
    })
    .expect("méta retirée");

    state::reconcile(&mode);

    let registry = load_registry(&get_traces_path(&mode));
    let meta = registry[0].alternative.as_ref().expect("méta reconstruite");
    assert_eq!(meta.published_at, None);
}

#[test]
fn reconcile_removes_an_orphan_meta() {
    let mode = test_mode_dir("reconcile_clear");
    seed(&mode, "clean");
    update_registry(&get_traces_path(&mode), |registry| {
        registry[0].alternative = Some(Default::default());
        Ok(())
    })
    .expect("méta posée");

    state::reconcile(&mode);

    assert!(load_registry(&get_traces_path(&mode))[0]
        .alternative
        .is_none());
}

#[test]
fn publish_writes_the_gpx_geojson_and_meta() {
    let mode = test_mode_dir("publish");
    seed(&mode, "clean");
    let points = save_modified(&mode);

    let result = export::publish(&mode, "id-1").expect("publication");
    assert!(result.distance_m > 0.0);
    assert!(!result.published_at.is_empty());
    assert!(!result.needs_publish);
    assert_eq!(result.dplus_m, None);

    let gpx_path = state::alt_gpx_path(&mode, "id-1");
    assert!(gpx_path.exists());
    assert!(!gpx_path.with_extension("gpx.orig").exists());
    assert!(!gpx_path.with_extension("gpx.tmp").exists());

    let xml = std::fs::read_to_string(&gpx_path).expect("GPX");
    assert!(xml.contains("Trace alternative de test (alternative)"));
    assert!(xml.contains("Trace alternative dérivée de « Test trace »"));
    assert!(xml.contains("<alternative"));
    assert!(xml.contains("creator=\"test\""));
    assert!(!xml.contains("<audit"));
    assert!(!xml.contains("VérificationGPX"));
    assert!(xml.contains("lat=\"43.0025000\" lon=\"7.0025000\""));

    let gpx = gpx::read(BufReader::new(File::open(&gpx_path).expect("GPX"))).expect("GPX lisible");
    let count = gpx
        .tracks
        .iter()
        .flat_map(|track| track.segments.iter())
        .flat_map(|segment| segment.points.iter())
        .count();
    assert_eq!(count, points.len());

    let geojson_path = crate::import_gpx::alternative_dir(&mode, "id-1").join("trace.geojson");
    let geojson = std::fs::read_to_string(&geojson_path).expect("GeoJSON");
    assert!(geojson.contains("LineString"));

    let registry = load_registry(&get_traces_path(&mode));
    let meta = registry[0].alternative.as_ref().expect("méta");
    assert!(meta.published_at.is_some());
    assert!(meta.distance_m > 0.0);
    assert_eq!(meta.dplus_m, None);
    assert!(!meta.altimetrie_validated);
    assert_eq!(meta.altimetrie_climb_count, None);
    assert_eq!(meta.tunnels_status, None);
    assert_eq!(meta.communes_status, None);
    assert_eq!(meta.multiride_status, None);

    let reopened = state::open(&mode, "id-1").expect("réouverture");
    assert!(reopened.published_at.is_some());
    assert!(!reopened.needs_publish);
}

#[test]
fn publish_removes_stale_analyses_keyframes_pauses_and_labels() {
    let mode = test_mode_dir("publish_stale");
    seed(&mode, "clean");
    save_modified(&mode);

    let alt_dir = crate::import_gpx::alternative_dir(&mode, "id-1");
    let stale = [
        "altimetrie.json",
        "tunnels.json",
        "communes.json",
        "multiride.json",
        "keyframes_169.json",
        "keyframes_43.json",
        "pauses.json",
        "labels.json",
    ];
    for name in stale {
        std::fs::write(alt_dir.join(name), "{}").expect("fichier factice");
    }

    export::publish(&mode, "id-1").expect("publication");

    for name in stale {
        assert!(!alt_dir.join(name).exists(), "{name} devrait être supprimé");
    }
}

#[test]
fn publishing_an_alternative_clears_its_weather_cache_and_keeps_groups() {
    use crate::weather::file as weather_file;
    use crate::weather::types::{
        WeatherDay, WeatherDocument, WeatherGroup, WeatherSourceDay,
    };

    let mode = test_mode_dir("publish_weather");
    seed(&mode, "clean");
    save_modified(&mode);

    let mut document = WeatherDocument::new("id-1");
    document.groups = vec![WeatherGroup {
        id: 1,
        captain: "Jean".to_string(),
        departure: "08:30".to_string(),
        speed_kmh: 22.0,
        variant: "alternative".to_string(),
    }];
    document.days.insert(
        "2026-12-18".to_string(),
        WeatherDay {
            main: None,
            alternative: Some(WeatherSourceDay {
                fetched_at: "2026-12-17T13:00:00Z".to_string(),
                timezone: "Europe/Paris".to_string(),
                utc_offset_seconds: 3600,
                gpx_hash: "sha256:ancien".to_string(),
                model: "best_match".to_string(),
                hours: Vec::new(),
                samples: Vec::new(),
            }),
        },
    );
    let weather_path = weather_file::file_path(&mode, "id-1");
    weather_file::save_document(&weather_path, &document).expect("cache météo");
    let mut registry = load_registry(&get_traces_path(&mode));
    registry[0].weather_updated_at = Some("2026-12-17T13:00:00Z".to_string());
    save_registry(&get_traces_path(&mode), &registry).expect("registre");

    export::publish(&mode, "id-1").expect("publication");

    let after = weather_file::load_document(&weather_path, "id-1")
        .expect("lecture")
        .expect("document");
    assert_eq!(after.groups, document.groups, "les groupes sont conservés");
    assert!(after.days.is_empty(), "la source alternative est invalidée");
    let entry = load_registry(&get_traces_path(&mode))
        .into_iter()
        .find(|trace| trace.id == "id-1")
        .expect("trace");
    assert_eq!(entry.weather_updated_at, None);
}

#[test]
fn publish_refuses_an_alternative_without_modifications() {
    let mode = test_mode_dir("publish_empty");
    seed(&mode, "clean");
    let base = state::open(&mode, "id-1").expect("ouverture");
    let state = AlternativeState {
        version: STATE_VERSION,
        trace_id: "id-1".to_string(),
        base_hash: "sha256:test".to_string(),
        updated_at: iso_now(),
        published_at: None,
        published_state_hash: None,
        points: base.points,
        edits: Vec::new(),
    };
    let path = state::state_path(&mode, "id-1");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dossier");
    std::fs::write(&path, serde_json::to_string(&state).expect("JSON")).expect("état");

    let error = export::publish(&mode, "id-1").expect_err("refus attendu");
    assert!(error.contains("Aucune modification"), "message : {error}");
}

#[test]
fn publish_refuses_a_missing_state() {
    let mode = test_mode_dir("publish_missing_state");
    seed(&mode, "clean");
    let error = export::publish(&mode, "id-1").expect_err("refus attendu");
    assert!(error.contains("Aucun état alternatif"), "message : {error}");
}

#[test]
fn publish_refuses_a_non_clean_main_trace() {
    let mode = test_mode_dir("publish_needs_review");
    seed(&mode, "needs_review");
    let state = AlternativeState {
        version: STATE_VERSION,
        trace_id: "id-1".to_string(),
        base_hash: "sha256:test".to_string(),
        updated_at: iso_now(),
        published_at: None,
        published_state_hash: None,
        points: sample_points(),
        edits: vec![sample_edit()],
    };
    let path = state::state_path(&mode, "id-1");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dossier");
    std::fs::write(&path, serde_json::to_string(&state).expect("JSON")).expect("état");

    assert!(export::publish(&mode, "id-1").is_err());
}

#[test]
fn republishing_updates_the_published_state() {
    let mode = test_mode_dir("publish_again");
    seed(&mode, "clean");
    save_modified(&mode);
    export::publish(&mode, "id-1").expect("première publication");

    let alt_dir = crate::import_gpx::alternative_dir(&mode, "id-1");
    std::fs::write(alt_dir.join("keyframes_169.json"), "{}").expect("keyframes factices");

    let published = state::load_state(&mode, "id-1").expect("état publié");
    let mut points = published.points;
    points[1].lat += 0.0003;
    state::save(&mode, "id-1", points, vec![sample_edit()]).expect("seconde sauvegarde");
    assert!(state::open(&mode, "id-1").expect("ouverture").needs_publish);

    let result = export::publish(&mode, "id-1").expect("seconde publication");
    assert!(!result.needs_publish);
    assert!(!alt_dir.join("keyframes_169.json").exists());
    assert!(!state::open(&mode, "id-1").expect("ouverture").needs_publish);
}

#[test]
fn reconcile_repairs_a_missing_published_at() {
    let mode = test_mode_dir("reconcile_repair");
    seed(&mode, "clean");
    save_modified(&mode);
    export::publish(&mode, "id-1").expect("publication");

    update_registry(&get_traces_path(&mode), |registry| {
        registry[0]
            .alternative
            .as_mut()
            .expect("méta")
            .published_at = None;
        Ok(())
    })
    .expect("méta altérée");

    state::reconcile(&mode);

    let registry = load_registry(&get_traces_path(&mode));
    assert!(registry[0]
        .alternative
        .as_ref()
        .expect("méta")
        .published_at
        .is_some());
}

#[test]
fn reconcile_clears_published_at_when_the_gpx_is_missing() {
    let mode = test_mode_dir("reconcile_clear_published");
    seed(&mode, "clean");
    save_modified(&mode);
    export::publish(&mode, "id-1").expect("publication");

    std::fs::remove_file(state::alt_gpx_path(&mode, "id-1")).expect("suppression du GPX");
    state::reconcile(&mode);

    let registry = load_registry(&get_traces_path(&mode));
    assert_eq!(
        registry[0]
            .alternative
            .as_ref()
            .expect("méta")
            .published_at,
        None
    );
}

#[test]
fn variant_paths_resolve_the_main_and_the_alternative() {
    let mode = test_mode_dir("variant_paths");
    seed(&mode, "clean");
    let alt_dir = crate::import_gpx::alternative_dir(&mode, "id-1");
    std::fs::create_dir_all(&alt_dir).expect("dossier alternatif");
    std::fs::write(alt_dir.join("alternative.gpx"), GPX).expect("GPX alternatif");

    assert_eq!(
        variant_dir(&mode, "id-1", None).expect("principale"),
        mode.join("traces").join("id-1")
    );
    assert_eq!(
        variant_dir(&mode, "id-1", Some("alternative")).expect("alternative"),
        alt_dir
    );
    assert!(variant_dir(&mode, "id-1", Some("autre")).is_err());

    assert_eq!(
        variant_gpx_path(&mode, "id-1", None).expect("GPX principal"),
        mode.join("traces").join("id-1").join("trace.gpx")
    );
    assert_eq!(
        variant_gpx_path(&mode, "id-1", Some("alternative")).expect("GPX alternatif"),
        alt_dir.join("alternative.gpx")
    );
    assert_eq!(
        variant_geojson_path(&mode, "id-1", Some("alternative")).expect("GeoJSON alternatif"),
        alt_dir.join("trace.geojson")
    );
    assert_eq!(
        variant_keyframes_path(&mode, "id-1", "16:9", Some("alternative"))
            .expect("keyframes alternatifs"),
        alt_dir.join("keyframes_169.json")
    );
    assert!(variant_gpx_path(&mode, "id-1", Some("autre")).is_err());
}

fn climb(id: u32, start_km: f64, end_km: f64) -> AltimetrieClimb {
    AltimetrieClimb {
        id,
        index: 0,
        start_km,
        end_km,
        start_progress: 0.0,
        end_progress: 0.0,
        d_plus_m: 0.0,
        avg_slope_pct: 0.0,
        alt_start_m: 0.0,
        alt_end_m: 0.0,
        merged_count: 0,
        fallback: false,
        valide: false,
        is_merged: false,
        is_separated: false,
        group_id: None,
        merged_parts: None,
        origin_key: None,
    }
}

fn tunnel(id: &str, start_km: f64, end_km: f64, group: Option<&str>) -> Tunnel {
    Tunnel {
        id: id.to_string(),
        way_id: None,
        way_ids: Vec::new(),
        name: None,
        highway: None,
        tunnel_type: None,
        start_km,
        end_km,
        length_m: (end_km - start_km) * 1000.0,
        detection_method: "manual".to_string(),
        max_distance_m: None,
        max_angle_diff_deg: None,
        group_id: group.map(str::to_string),
        valide: false,
        origin_key: None,
    }
}

/// Quatre points alignés vers l'est (~78,6 m par pas à 45° de latitude).
fn points(offset_lon: f64) -> Vec<AuditPoint> {
    (0..4)
        .map(|index| AuditPoint {
            id: index,
            lat: 45.0,
            lon: 2.0 + offset_lon + index as f64 * 0.001,
            ele: Some(100.0),
        })
        .collect()
}

#[test]
fn point_at_km_interpolates_and_clamps_to_the_trace() {
    let points = points(0.0);
    let distances = shared::cumulative_2d(&points);

    assert_eq!(
        shared::point_at_km(&points, &distances, 0.0),
        Some((45.0, 2.0))
    );
    let second = shared::point_at_km(&points, &distances, distances[1] / 1000.0)
        .expect("point au deuxième sommet");
    assert!((second.0 - 45.0).abs() < 1e-12);
    assert!((second.1 - 2.001).abs() < 1e-12);
    let last = shared::point_at_km(&points, &distances, 999.0).expect("borne au-delà");
    assert!((last.1 - 2.003).abs() < 1e-12);
}

#[test]
fn endpoints_match_is_strict_to_one_meter() {
    let start = (45.0, 2.0);
    let end = (45.0, 2.001);
    assert!(shared::endpoints_match(start, end, start, end));

    let near = (45.0, 2.000_01);
    let near_end = (45.0, 2.001_01);
    assert!(
        shared::endpoints_match(start, end, near, near_end),
        "0,79 m d'écart : partagé"
    );

    let far = (45.0, 2.000_02);
    let far_end = (45.0, 2.001_02);
    assert!(
        !shared::endpoints_match(start, end, far, far_end),
        "1,57 m d'écart : non partagé"
    );
}

#[test]
fn shared_climb_ids_matches_identical_endpoints_only() {
    let main_points = points(0.0);
    let alt_points = points(0.0);
    let distances = shared::cumulative_2d(&main_points);
    let main_climbs = vec![climb(1, 0.0, distances[2] / 1000.0)];
    let alt_climbs = vec![climb(10, 0.0, distances[2] / 1000.0)];

    assert_eq!(
        shared::shared_climb_ids(&alt_climbs, &main_climbs, &alt_points, &main_points),
        vec![10]
    );

    let shifted_points = points(0.000_2);
    let shifted_distances = shared::cumulative_2d(&shifted_points);
    let shifted = vec![climb(11, 0.0, shifted_distances[2] / 1000.0)];
    assert!(shared::shared_climb_ids(
        &shifted,
        &main_climbs,
        &shifted_points,
        &main_points
    )
    .is_empty());
}

#[test]
fn shared_tunnel_group_keys_matches_identical_envelopes_only() {
    let main_points = points(0.0);
    let alt_points = points(0.0);
    let distances = shared::cumulative_2d(&main_points);
    let main_tunnels = vec![
        tunnel("t1", 0.0, distances[1] / 1000.0, None),
        tunnel("g1", distances[1] / 1000.0, distances[2] / 1000.0, Some("G")),
        tunnel("g2", distances[2] / 1000.0, distances[3] / 1000.0, Some("G")),
    ];
    let alt_tunnels = main_tunnels.clone();

    let mut keys = shared::shared_tunnel_group_keys(
        &alt_tunnels,
        &main_tunnels,
        &alt_points,
        &main_points,
    );
    keys.sort();
    assert_eq!(keys, vec!["G".to_string(), "t1".to_string()]);

    let shifted_points = points(0.000_2);
    let shifted_distances = shared::cumulative_2d(&shifted_points);
    let shifted = vec![tunnel("t1", 0.0, shifted_distances[1] / 1000.0, None)];
    assert!(shared::shared_tunnel_group_keys(
        &shifted,
        &main_tunnels,
        &shifted_points,
        &main_points
    )
    .is_empty());
}

#[test]
fn shared_elements_returns_empty_without_analyses() {
    let mode = test_mode_dir("shared_empty");
    seed(&mode, "clean");
    let alt_dir = alternative_dir(&mode, "id-1");
    std::fs::create_dir_all(&alt_dir).expect("dossier alternatif");
    std::fs::copy(
        mode.join("traces").join("id-1").join("trace.gpx"),
        alt_dir.join("alternative.gpx"),
    )
    .expect("GPX alternatif");

    let shared = shared::shared_elements(&mode, "id-1").expect("calcul");
    assert!(shared.climb_ids.is_empty());
    assert!(shared.tunnel_group_keys.is_empty());
}

fn mr_passage(
    segment: usize,
    sens: MultirideSens,
    entry: (f64, f64),
    exit: (f64, f64),
    origin_key: Option<&str>,
    segment_key: Option<&str>,
) -> MultiridePassage {
    MultiridePassage {
        segment,
        passage: 1,
        sens,
        faux_positif: false,
        point_entree: 1,
        point_sortie: 2,
        km_entree: 0.0,
        km_sortie: 1.0,
        longueur_km: 1.0,
        fusionne: false,
        valide: false,
        avant_fusion: None,
        bornes_avant: None,
        entree: MultirideLatLon {
            lat: entry.0,
            lon: entry.1,
        },
        sortie: MultirideLatLon {
            lat: exit.0,
            lon: exit.1,
        },
        origin_key: origin_key.map(str::to_string),
        segment_key: segment_key.map(str::to_string),
    }
}

#[test]
fn multiride_segments_are_shared_by_origin_key() {
    let alt = vec![mr_passage(
        1,
        MultirideSens::Reference,
        (45.0, 6.0),
        (45.0, 6.1),
        Some("mp:a"),
        Some("mr:same"),
    )];
    // Bornes déplacées : la géométrie ne coïncide plus, la clé reste égale.
    let main = vec![mr_passage(
        1,
        MultirideSens::Reference,
        (45.0, 6.001),
        (45.0, 6.101),
        Some("mp:a"),
        Some("mr:same"),
    )];

    assert_eq!(
        shared::shared_multiride_segment_keys(&alt, &main),
        vec!["mr:same".to_string()],
        "la clé d'origine prime sur la géométrie"
    );
}

#[test]
fn multiride_segments_without_keys_fall_back_to_geometry() {
    let alt = vec![mr_passage(
        1,
        MultirideSens::Reference,
        (45.0, 6.0),
        (45.0, 6.1),
        None,
        None,
    )];
    let main = vec![mr_passage(
        1,
        MultirideSens::Reference,
        (45.0, 6.0),
        (45.0, 6.1),
        None,
        None,
    )];

    let shared = shared::shared_multiride_segment_keys(&alt, &main);
    assert_eq!(shared.len(), 1, "appariement géométrique de secours");
    assert!(shared[0].starts_with("mr:"));
}

#[test]
fn multiride_segments_that_differ_are_not_shared() {
    let alt = vec![mr_passage(
        1,
        MultirideSens::Reference,
        (45.0, 6.0),
        (45.0, 6.1),
        Some("mp:a"),
        Some("mr:a"),
    )];
    let main = vec![mr_passage(
        1,
        MultirideSens::Reference,
        (45.5, 6.5),
        (45.5, 6.6),
        Some("mp:b"),
        Some("mr:b"),
    )];

    assert!(shared::shared_multiride_segment_keys(&alt, &main).is_empty());
}


// ─── Cartographie des portions communes (héritage des keyframes) ─────

use super::keyframes::{self, KeyframeAxis};

/// Ligne droite est-ouest, un point tous les `step_deg`.
fn straight_line(lat: f64, lon_start: f64, count: usize, step_deg: f64) -> Vec<(f64, f64)> {
    (0..count)
        .map(|index| (lat, lon_start + index as f64 * step_deg))
        .collect()
}

/// Distances des keyframes principales choisies aux indices donnés.
fn keyframe_distances_at(axis: &KeyframeAxis, indices: &[usize]) -> Vec<f64> {
    indices.iter().map(|&index| axis.distances[index]).collect()
}

#[test]
fn keyframe_mapping_finds_prefix_and_suffix_with_offset() {
    let main_coords = straight_line(45.0, 6.0, 21, 0.001);
    let mut alt_coords = straight_line(45.0, 6.0, 7, 0.001);
    alt_coords.extend([
        (45.002, 6.007),
        (45.002, 6.008),
        (45.002, 6.009),
        (45.002, 6.010),
        (45.002, 6.011),
    ]);
    alt_coords.extend(straight_line(45.0, 6.008, 13, 0.001));

    let main = KeyframeAxis::from_coords(main_coords);
    let alt = KeyframeAxis::from_coords(alt_coords);
    let distances = keyframe_distances_at(&main, &[0, 3, 6, 9, 12, 15, 18, 20]);
    let common = keyframes::common_ranges(&main, &alt, &distances);

    assert_eq!(common.len(), 2, "préfixe puis suffixe, séparés par le détour");

    // Préfixe : les six premiers points, communs des deux côtés.
    let prefix = &common[0];
    assert!(prefix.main_start_m.abs() < 0.01);
    assert!((prefix.main_end_m - main.distances[6]).abs() < 0.01);
    assert!(prefix.alt_start_m.abs() < 0.01);
    assert!((prefix.alt_end_m - alt.distances[6]).abs() < 0.01);

    // Suffixe : même géométrie, mais kilométrage décalé par le détour.
    let suffix = &common[1];
    assert!((suffix.main_start_m - main.distances[9]).abs() < 0.01);
    assert!((suffix.main_end_m - main.distances[20]).abs() < 0.01);
    assert!((suffix.alt_start_m - alt.distances[13]).abs() < 0.01);
    assert!((suffix.alt_end_m - alt.distances[24]).abs() < 0.01);
    assert!(
        suffix.alt_start_m > suffix.main_start_m + 300.0,
        "le détour décale le suffixe de plus de 300 m"
    );
}

#[test]
fn keyframe_retention_removes_only_interior_boundaries() {
    let common = vec![
        keyframes::KeyframeRange {
            main_start_m: 0.0,
            main_end_m: 500.0,
            alt_start_m: 0.0,
            alt_end_m: 500.0,
        },
        keyframes::KeyframeRange {
            main_start_m: 800.0,
            main_end_m: 1500.0,
            alt_start_m: 1000.0,
            alt_end_m: 1700.0,
        },
    ];

    let retained = keyframes::retain_ranges(&common, 1700.0, 100.0);
    assert_eq!(retained.len(), 2);

    // Début de trace : pas de rognage ; fin intérieure : rognage de 100 m.
    assert!((retained[0].alt_start_m - 0.0).abs() < 0.01);
    assert!((retained[0].alt_end_m - 400.0).abs() < 0.01);

    // Jonction intérieure : rognage de 100 m ; fin de trace : pas de rognage.
    assert!((retained[1].alt_start_m - 1100.0).abs() < 0.01);
    assert!((retained[1].alt_end_m - 1700.0).abs() < 0.01);
}

#[test]
fn keyframe_mapping_prefers_forward_copy_on_out_and_back() {
    let main_coords = straight_line(45.0, 6.0, 11, 0.001);
    let mut alt_coords = main_coords.clone();
    alt_coords.extend(main_coords.iter().rev().copied());

    let main = KeyframeAxis::from_coords(main_coords);
    let alt = KeyframeAxis::from_coords(alt_coords);
    let distances = keyframe_distances_at(&main, &[0, 5, 10]);
    let common = keyframes::common_ranges(&main, &alt, &distances);

    assert_eq!(common.len(), 1);
    assert!(
        (common[0].alt_end_m - alt.distances[10]).abs() < 1.0,
        "la projection doit rester sur la copie aller, pas sur le retour"
    );
    assert!(common[0].alt_end_m < alt.distances[21] * 0.6);
}

#[test]
fn keyframe_mapping_rejects_shifted_geometry() {
    let main_coords = straight_line(45.0, 6.0, 11, 0.001);
    let mut alt_coords = main_coords.clone();
    alt_coords[5].0 += 0.00002; // ~2,2 m au nord

    let main = KeyframeAxis::from_coords(main_coords);
    let alt = KeyframeAxis::from_coords(alt_coords);
    let distances = keyframe_distances_at(&main, &[0, 3, 7, 10]);
    let common = keyframes::common_ranges(&main, &alt, &distances);

    assert_eq!(
        common.len(),
        2,
        "préfixe commun jusqu'au point décalé, puis suffixe"
    );
    assert!(
        common[0].main_end_m > main.distances[3] + 1.0,
        "le préfixe commun du segment à cheval est conservé jusqu'au point décalé"
    );
    assert!(common[0].main_end_m < main.distances[5]);
    assert!((common[1].main_start_m - main.distances[7]).abs() < 0.01);
}

/// GPX minimal (sans métadonnées ni timestamps) pour les tests de fichiers.
fn gpx_xml(points: &[(f64, f64)]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><gpx version=\"1.1\" creator=\"test\" xmlns=\"http://www.topografix.com/GPX/1/1\"><trk><trkseg>",
    );
    for (lat, lon) in points {
        xml.push_str(&format!(
            "<trkpt lat=\"{lat:.7}\" lon=\"{lon:.7}\"><ele>10.0</ele></trkpt>"
        ));
    }
    xml.push_str("</trkseg></trk></gpx>");
    xml
}

#[test]
fn keyframe_mapping_report_reads_variant_files() {
    let mode = test_mode_dir("kf_report");
    seed(&mode, "clean");

    let main_coords = straight_line(45.0, 6.0, 11, 0.001);
    let mut alt_coords = main_coords.clone();
    alt_coords[5].0 += 0.00002;

    let main_axis = KeyframeAxis::from_coords(main_coords.clone());
    let alt_axis = KeyframeAxis::from_coords(alt_coords.clone());

    std::fs::write(mode.join("traces").join("id-1").join("trace.gpx"), gpx_xml(&main_coords))
        .expect("GPX principal");
    let alt_gpx = variant_gpx_path(&mode, "id-1", Some("alternative")).expect("chemin GPX alt");
    std::fs::create_dir_all(alt_gpx.parent().expect("parent")).expect("dossier alt");
    std::fs::write(&alt_gpx, gpx_xml(&alt_coords)).expect("GPX alternatif");

    let main_distances = keyframe_distances_at(&main_axis, &[0, 3, 7, 10]);
    let alt_distances = keyframe_distances_at(&alt_axis, &[0, 3, 7, 10]);
    let main_keyframes = serde_json::json!({
        "trace_id": "id-1",
        "total_distance_m": main_axis.distances[10],
        "total_duration_ms": main_axis.distances[10] * 4.0,
        "viewport": { "width": 1920, "height": 1080 },
        "sample_rate_m": 1000,
        "keyframes": main_distances
            .iter()
            .map(|distance| serde_json::json!({ "distance_from_start_m": distance }))
            .collect::<Vec<_>>(),
    });
    let alt_keyframes = serde_json::json!({
        "trace_id": "id-1",
        "total_distance_m": alt_axis.distances[10],
        "total_duration_ms": alt_axis.distances[10] * 4.0,
        "viewport": { "width": 1920, "height": 1080 },
        "sample_rate_m": 1000,
        "keyframes": alt_distances
            .iter()
            .map(|distance| serde_json::json!({ "distance_from_start_m": distance }))
            .collect::<Vec<_>>(),
    });

    let main_path =
        variant_keyframes_path(&mode, "id-1", "16:9", None).expect("chemin keyframes principal");
    let alt_path = variant_keyframes_path(&mode, "id-1", "16:9", Some("alternative"))
        .expect("chemin keyframes alternatif");
    std::fs::create_dir_all(alt_path.parent().expect("parent")).expect("dossier alt");
    std::fs::write(&main_path, serde_json::to_string(&main_keyframes).expect("JSON"))
        .expect("keyframes principal");
    std::fs::write(&alt_path, serde_json::to_string(&alt_keyframes).expect("JSON"))
        .expect("keyframes alternatif");

    let report = keyframes::mapping_report(&mode, "id-1", 100).expect("rapport");
    assert_eq!(report.raccord_m, 100);
    assert_eq!(report.aspects.len(), 2);

    let wide = &report.aspects[0];
    assert_eq!(wide.aspect, "16:9");
    assert!(wide.available);
    assert_eq!(wide.main_keyframes, 4);
    assert_eq!(wide.alt_keyframes, 4);
    assert_eq!(wide.common_ranges.len(), 2);
    assert_eq!(wide.retained_ranges.len(), 2);

    let narrow = &report.aspects[1];
    assert_eq!(narrow.aspect, "4:3");
    assert!(!narrow.available, "aucun fichier 4:3 écrit");
}

#[test]
fn keyframe_mapping_report_tolerates_missing_sources() {
    let mode = test_mode_dir("kf_missing");
    let report = keyframes::mapping_report(&mode, "id-1", 100).expect("rapport");
    assert_eq!(report.raccord_m, 100);
    assert_eq!(report.aspects.len(), 2);
    assert!(report.aspects.iter().all(|aspect| !aspect.available));
    assert!(report.aspects.iter().all(|aspect| aspect.common_ranges.is_empty()));
}

// ─── Héritage effectif des keyframes ────────────────────────────────

/// Écrit un mode de test avec une principale et une alternative : préfixe
/// commun, détour, suffixe commun. Retourne les axes et les distances des
/// keyframes principales.
fn build_keyframe_sync_scene(mode: &Path) -> (KeyframeAxis, KeyframeAxis) {
    let main_coords = straight_line(45.0, 6.0, 21, 0.001);
    let mut alt_coords = straight_line(45.0, 6.0, 7, 0.001);
    alt_coords.extend([
        (45.002, 6.007),
        (45.002, 6.008),
        (45.002, 6.009),
        (45.002, 6.010),
        (45.002, 6.011),
    ]);
    alt_coords.extend(straight_line(45.0, 6.008, 13, 0.001));

    let main = KeyframeAxis::from_coords(main_coords.clone());
    let alt = KeyframeAxis::from_coords(alt_coords.clone());

    // GPX des deux sources.
    let trace = mode.join("traces").join("id-1");
    std::fs::create_dir_all(&trace).expect("dossier de trace");
    std::fs::write(trace.join("trace.gpx"), gpx_xml(&main_coords)).expect("GPX principal");
    let alt_gpx = variant_gpx_path(mode, "id-1", Some("alternative")).expect("chemin GPX alt");
    std::fs::create_dir_all(alt_gpx.parent().expect("parent")).expect("dossier alt");
    std::fs::write(&alt_gpx, gpx_xml(&alt_coords)).expect("GPX alternatif");

    // Keyframes principales : 8 points, verrous sur le préfixe et le suffixe.
    let indices = [0usize, 3, 6, 9, 12, 15, 18, 20];
    let locked = [true, true, false, true, true, true, true, false];
    let main_keyframes = indices
        .iter()
        .zip(locked)
        .map(|(&index, locked)| {
            let distance = main.distances[index];
            serde_json::json!({
                "time_ms": distance * 4.0,
                "distance_from_start_m": distance,
                "cam": {
                    "lng": main.coords[index].1,
                    "lat": main.coords[index].0,
                    "zoom": 16.0,
                    "bearing": 100.0 + index as f64,
                    "pitch": 60.0,
                },
                "traceur": {
                    "lng": main.coords[index].1,
                    "lat": main.coords[index].0,
                    "altitude": 10.0 + index as f64,
                },
                "locked": locked,
                "marks": [distance],
            })
        })
        .collect::<Vec<_>>();
    let main_root = serde_json::json!({
        "trace_id": "id-1",
        "total_distance_m": main.distances[20],
        "total_duration_ms": main.distances[20] * 4.0,
        "viewport": { "width": 1920, "height": 1080 },
        "sample_rate_m": 1000,
        "keyframes": main_keyframes,
    });

    // Keyframes alternatives : un point tous les deux sommets, sans verrou.
    let alt_indices: Vec<usize> = (0..=24).step_by(2).collect();
    let alt_keyframes = alt_indices
        .iter()
        .map(|&index| {
            let distance = alt.distances[index];
            serde_json::json!({
                "time_ms": distance * 4.0,
                "distance_from_start_m": distance,
                "cam": {
                    "lng": alt.coords[index].1,
                    "lat": alt.coords[index].0,
                    "zoom": 16.0,
                    "bearing": 900.0 + index as f64,
                    "pitch": 60.0,
                },
                "traceur": {
                    "lng": alt.coords[index].1,
                    "lat": alt.coords[index].0,
                    "altitude": 10.0 + index as f64,
                },
            })
        })
        .collect::<Vec<_>>();
    let alt_root = serde_json::json!({
        "trace_id": "id-1",
        "total_distance_m": *alt.distances.last().expect("total alt"),
        "total_duration_ms": alt.distances.last().expect("total alt") * 4.0,
        "viewport": { "width": 1920, "height": 1080 },
        "sample_rate_m": 1000,
        "keyframes": alt_keyframes,
    });

    let main_path =
        variant_keyframes_path(mode, "id-1", "16:9", None).expect("chemin keyframes principal");
    let alt_path = variant_keyframes_path(mode, "id-1", "16:9", Some("alternative"))
        .expect("chemin keyframes alternatif");
    std::fs::create_dir_all(alt_path.parent().expect("parent")).expect("dossier alt");
    std::fs::write(&main_path, serde_json::to_string_pretty(&main_root).expect("JSON"))
        .expect("keyframes principal");
    std::fs::write(&alt_path, serde_json::to_string_pretty(&alt_root).expect("JSON"))
        .expect("keyframes alternatif");

    (main, alt)
}

fn alt_keyframes_root(mode: &Path) -> serde_json::Value {
    let path = variant_keyframes_path(mode, "id-1", "16:9", Some("alternative"))
        .expect("chemin keyframes alternatif");
    let content = std::fs::read_to_string(&path).expect("keyframes alternatifs");
    serde_json::from_str(&content).expect("JSON keyframes alternatifs")
}

fn write_alt_keyframes_root(mode: &Path, root: &serde_json::Value) {
    let path = variant_keyframes_path(mode, "id-1", "16:9", Some("alternative"))
        .expect("chemin keyframes alternatif");
    std::fs::write(&path, serde_json::to_string_pretty(root).expect("JSON"))
        .expect("écriture keyframes alternatifs");
}

fn find_inherited_from(root: &serde_json::Value, main_distance: f64) -> Option<serde_json::Value> {
    root.get("keyframes")?
        .as_array()?
        .iter()
        .find(|keyframe| {
            keyframe
                .get("inheritedFromDistance")
                .and_then(serde_json::Value::as_f64)
                .is_some_and(|distance| (distance - main_distance).abs() < 0.01)
        })
        .cloned()
}

fn keyframe_distance(keyframe: &serde_json::Value) -> f64 {
    keyframe
        .get("distance_from_start_m")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(f64::NAN)
}

#[test]
fn keyframe_sync_inherits_cameras_and_locks_outside_raccord() {
    let mode = test_mode_dir("kf_sync_inherit");
    seed(&mode, "clean");
    let (main, _alt) = build_keyframe_sync_scene(&mode);

    let report = keyframes::sync_keyframes(&mode, "id-1", 100).expect("synchronisation");
    assert!(report.changed);
    let wide = &report.aspects[0];
    assert_eq!(wide.aspect, "16:9");
    assert!(wide.available);
    assert!(wide.changed);
    assert!(wide.inherited_keyframes > 0);
    assert!(wide.displaced_keyframes > 0);
    assert!(!report.aspects[1].available, "aucun fichier 4:3");

    let root = alt_keyframes_root(&mode);
    assert_eq!(
        root.get("inheritanceRaccordM").and_then(serde_json::Value::as_u64),
        Some(100)
    );

    // Premier keyframe : caméra principale, verrou hérité (segment 0→3 retenu).
    let first = find_inherited_from(&root, main.distances[0]).expect("copie du km 0");
    assert_eq!(first.get("inherited").and_then(serde_json::Value::as_bool), Some(true));
    assert_eq!(first.get("locked").and_then(serde_json::Value::as_bool), Some(true));
    assert!(
        (first["cam"]["bearing"].as_f64().expect("bearing") - 100.0).abs() < 0.001,
        "la caméra de la principale est recopiée"
    );
    assert!(first.get("marks").is_none(), "les marques restent locales");

    // Keyframe terminal du préfixe : copié mais non verrouillé (zone tampon).
    let boundary = find_inherited_from(&root, main.distances[3]).expect("copie de frontière");
    assert_ne!(
        boundary.get("locked").and_then(serde_json::Value::as_bool),
        Some(true)
    );

    // Suffixe : même keyframe principal, distance alternative décalée et verrou.
    let suffix = find_inherited_from(&root, main.distances[12]).expect("copie du suffixe");
    assert_eq!(suffix.get("locked").and_then(serde_json::Value::as_bool), Some(true));
    let suffix_distance = keyframe_distance(&suffix);
    assert!(suffix_distance > main.distances[12] + 100.0);
    assert!(
        (suffix["time_ms"].as_f64().expect("time") - suffix_distance * 4.0).abs() < 0.001
    );

    // Les keyframes propres remplacés sont conservés, sans provenance d'héritage.
    let displaced = root["displacedKeyframes"]
        .as_array()
        .expect("displacedKeyframes");
    assert!(!displaced.is_empty());
    assert!(displaced.iter().all(|keyframe| keyframe.get("inherited").is_none()));

    // Idempotence stricte : aucun réécriture à paramètres constants.
    let before = std::fs::read_to_string(
        variant_keyframes_path(&mode, "id-1", "16:9", Some("alternative"))
            .expect("chemin"),
    )
    .expect("lecture");
    let second = keyframes::sync_keyframes(&mode, "id-1", 100).expect("seconde synchronisation");
    assert!(!second.changed);
    let after = std::fs::read_to_string(
        variant_keyframes_path(&mode, "id-1", "16:9", Some("alternative"))
            .expect("chemin"),
    )
    .expect("lecture");
    assert_eq!(before, after);
}

#[test]
fn keyframe_sync_preserves_a_local_override() {
    let mode = test_mode_dir("kf_sync_override");
    seed(&mode, "clean");
    let (main, _alt) = build_keyframe_sync_scene(&mode);
    keyframes::sync_keyframes(&mode, "id-1", 100).expect("première synchronisation");

    let mut root = alt_keyframes_root(&mode);
    let target = find_inherited_from(&root, main.distances[12]).expect("copie du suffixe");
    let target_distance = keyframe_distance(&target);
    for keyframe in root["keyframes"].as_array_mut().expect("keyframes") {
        if (keyframe_distance(keyframe) - target_distance).abs() < 0.01 {
            let object = keyframe.as_object_mut().expect("objet");
            object.remove("inherited");
            object.remove("inheritedFromDistance");
            object.remove("locked");
            object.insert("localOverride".to_string(), serde_json::json!(true));
        }
    }
    write_alt_keyframes_root(&mode, &root);

    keyframes::sync_keyframes(&mode, "id-1", 100).expect("seconde synchronisation");
    let root = alt_keyframes_root(&mode);

    let at_target: Vec<&serde_json::Value> = root["keyframes"]
        .as_array()
        .expect("keyframes")
        .iter()
        .filter(|keyframe| (keyframe_distance(keyframe) - target_distance).abs() < 0.5)
        .collect();
    assert_eq!(at_target.len(), 1, "aucun doublon au même endroit");
    assert_eq!(
        at_target[0]
            .get("localOverride")
            .and_then(serde_json::Value::as_bool),
        Some(true)
    );
    assert!(at_target[0].get("inherited").is_none());
    assert!(
        find_inherited_from(&root, main.distances[12]).is_none(),
        "le keyframe détaché n'est pas réhérité"
    );
}

#[test]
fn keyframe_sync_restores_displaced_when_raccord_grows() {
    let mode = test_mode_dir("kf_sync_raccord");
    seed(&mode, "clean");
    build_keyframe_sync_scene(&mode);

    keyframes::sync_keyframes(&mode, "id-1", 100).expect("raccord 100");
    let root_100 = alt_keyframes_root(&mode);
    let displaced_100 = root_100["displacedKeyframes"]
        .as_array()
        .expect("displaced 100")
        .clone();
    assert!(!displaced_100.is_empty());

    let report = keyframes::sync_keyframes(&mode, "id-1", 500).expect("raccord 500");
    assert!(report.changed, "changer le raccord réécrit le fichier");
    let root_500 = alt_keyframes_root(&mode);
    assert_eq!(
        root_500
            .get("inheritanceRaccordM")
            .and_then(serde_json::Value::as_u64),
        Some(500)
    );
    let displaced_500 = root_500["displacedKeyframes"]
        .as_array()
        .expect("displaced 500");
    assert!(
        displaced_500.len() < displaced_100.len(),
        "un tampon plus large restaure des keyframes propres"
    );

    // Une distance remise dans les keyframes actifs est bien un keyframe propre.
    let restored_distance = keyframe_distance(&displaced_100[0]);
    let restored = root_500["keyframes"]
        .as_array()
        .expect("keyframes")
        .iter()
        .find(|keyframe| (keyframe_distance(keyframe) - restored_distance).abs() < 0.5)
        .expect("keyframe restauré");
    assert!(restored.get("inherited").is_none());
}

#[test]
fn keyframe_sync_tolerates_missing_sources() {
    let mode = test_mode_dir("kf_sync_missing");
    let report = keyframes::sync_keyframes(&mode, "id-1", 100).expect("synchronisation");
    assert!(!report.changed);
    assert!(report.aspects.iter().all(|aspect| !aspect.available));
    assert!(report.aspects.iter().all(|aspect| !aspect.changed));
}

#[test]
fn keyframe_sync_supersedes_a_locked_own_keyframe_on_common_part() {
    let mode = test_mode_dir("kf_sync_locked_own");
    seed(&mode, "clean");
    let (main, _alt) = build_keyframe_sync_scene(&mode);

    // Un keyframe propre verrouillé sur une partie commune : la principale fait
    // foi, il est mis de côté et remplacé par les keyframes de la principale.
    let mut root = alt_keyframes_root(&mode);
    let mut superseded_distance = 0.0;
    for keyframe in root["keyframes"].as_array_mut().expect("keyframes") {
        let distance = keyframe_distance(keyframe);
        if (100.0..250.0).contains(&distance) {
            superseded_distance = distance;
            let object = keyframe.as_object_mut().expect("objet");
            object.insert("locked".to_string(), serde_json::json!(true));
            object.insert("marks".to_string(), serde_json::json!([distance]));
        }
    }
    assert!(superseded_distance > 0.0, "keyframe propre de test trouvé");
    write_alt_keyframes_root(&mode, &root);

    keyframes::sync_keyframes(&mode, "id-1", 100).expect("synchronisation");
    let root = alt_keyframes_root(&mode);

    let at_target: Vec<&serde_json::Value> = root["keyframes"]
        .as_array()
        .expect("keyframes")
        .iter()
        .filter(|keyframe| {
            (keyframe_distance(keyframe) - superseded_distance).abs() < 0.5
        })
        .collect();
    assert!(
        at_target.is_empty(),
        "le keyframe propre verrouillé est remplacé, pas conservé"
    );
    assert!(
        root["displacedKeyframes"]
            .as_array()
            .expect("displaced")
            .iter()
            .any(|keyframe| {
                (keyframe_distance(keyframe) - superseded_distance).abs() < 0.5
            }),
        "le keyframe remplacé est conservé dans displacedKeyframes"
    );

    // Le keyframe principal le plus proche dans la plage est, lui, hérité.
    let inherited = find_inherited_from(&root, main.distances[3]).expect("copie de la principale");
    assert!(keyframe_distance(&inherited) > 100.0);
}
