use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::import_gpx::{
    compute_file_hash, get_traces_path, load_registry, save_registry, TraceMetadata,
    TracePoint,
};

use super::commands::{
    fetch_all_day_impl, fetch_day_impl, profile_impl,
};
use super::altimetry::AltimetryReference;
use super::file;
use super::open_meteo::{
    build_query, compose_source_day, hourly_variables, parse_forecast_response,
    select_wind_at_altitude, BATCH_SIZE,
};
use super::profile::{build_profile, sample_profile_route};
use super::sampling::{sample_route, sample_weather_grid, SampledPoint};
use super::types::{
    WeatherDay, WeatherDocument, WeatherGroup, WeatherSample, WeatherSourceDay,
    WEATHER_FILE_VERSION,
};

fn temp_mode(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "visugps2-weather-{}-{}",
        name,
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn group(id: u8, captain: &str, departure: &str, speed: f64, variant: &str) -> WeatherGroup {
    WeatherGroup {
        id,
        captain: captain.to_string(),
        departure: departure.to_string(),
        speed_kmh: speed,
        variant: variant.to_string(),
    }
}

fn source_day() -> WeatherSourceDay {
    WeatherSourceDay {
        fetched_at: "2026-12-17T12:00:00Z".to_string(),
        timezone: "Europe/Paris".to_string(),
        utc_offset_seconds: 3600,
        gpx_hash: "sha256:test".to_string(),
        model: "best_match".to_string(),
        hours: vec!["07:00".to_string(), "08:00".to_string()],
        samples: vec![WeatherSample {
            distance_m: 0.0,
            lat: 45.0,
            lon: 2.0,
            elevation_m: Some(850.0),
            marker: true,
            summit: false,
            temperature_c: vec![Some(4.0), None],
            wind_kmh: vec![Some(12.0), Some(14.0)],
            wind_gust_kmh: vec![Some(20.0), Some(22.0)],
            wind_direction_deg: vec![Some(220.0), Some(230.0)],
            precipitation_mm: vec![Some(0.0), Some(0.2)],
            cloud_cover_pct: vec![Some(50.0), Some(70.0)],
            weather_code: vec![Some(2), Some(61)],
            snowfall_cm: vec![Some(0.0), Some(0.0)],
            sunshine_duration_s: vec![Some(1800.0), Some(0.0)],
            freezing_level_m: vec![Some(1800.0), Some(1700.0)],
            wind_at_altitude: vec![None, None],
        }],
    }
}

fn source_day_at(fetched_at: &str) -> WeatherSourceDay {
    let mut source = source_day();
    source.fetched_at = fetched_at.to_string();
    source
}

fn document(trace_id: &str) -> WeatherDocument {
    let mut document = WeatherDocument::new(trace_id);
    document.groups = vec![group(1, "Jean", "08:30", 22.5, "main")];
    document.days.insert(
        "2026-12-18".to_string(),
        WeatherDay {
            main: Some(source_day()),
            alternative: None,
        },
    );
    document
}

#[test]
fn document_roundtrip_preserves_groups_days_and_samples() {
    let mode = temp_mode("roundtrip");
    let path = file::file_path(&mode, "trace-1");
    let original = document("trace-1");

    file::save_document(&path, &original).unwrap();
    assert_eq!(file::load_document(&path, "trace-1").unwrap(), Some(original));

    let _ = fs::remove_dir_all(&mode);
}

#[test]
fn legacy_weather_file_is_migrated_and_old_days_are_pruned() {
    let mode = temp_mode("migration");
    let mut original = document("trace-1");
    original.days.insert(
        "2026-12-19".to_string(),
        WeatherDay {
            main: Some(source_day_at("2026-12-17T13:00:00Z")),
            alternative: None,
        },
    );
    let legacy_path = file::file_path(&mode, "trace-1");
    file::save_document(&legacy_path, &original).unwrap();

    let view = file::load_view(&mode, "trace-1", "2026-12-19").unwrap();
    assert!(!legacy_path.exists(), "l'ancien weather.json doit être retiré");
    assert!(file::groups_path(&mode, "trace-1").exists());
    assert!(!file::day_path(&mode, "trace-1", "2026-12-18").exists());
    assert!(file::day_path(&mode, "trace-1", "2026-12-19").exists());
    assert_eq!(view.days.len(), 1);
    assert_eq!(view.days[0].date, "2026-12-19");
    assert_eq!(view.groups[0].captain, "Jean");
    let day = file::load_day_file(&mode, "trace-1", "2026-12-19")
        .unwrap()
        .expect("fichier quotidien migré");
    assert!(day.main.is_some());
    let _ = fs::remove_dir_all(&mode);
}

#[test]
fn view_exposes_summaries_without_weather_arrays() {
    let document = document("trace-1");
    let view = file::document_to_view(&document);

    assert_eq!(view.version, WEATHER_FILE_VERSION);
    assert_eq!(view.groups, vec![group(1, "Jean", "08:30", 22.5, "main")]);
    assert_eq!(view.days.len(), 1);
    let summary = view.days[0].main.as_ref().unwrap();
    assert_eq!(summary.fetched_at, "2026-12-17T12:00:00Z");
    assert_eq!(summary.sample_count, 1);
    let json = serde_json::to_string(&view).unwrap();
    assert!(!json.contains("samples"));
    assert!(!json.contains("temperatureC"));
}

#[test]
fn save_groups_creates_the_file_and_sorts_groups() {
    let mode = temp_mode("create");
    let view = file::save_groups(
        &mode,
        "trace-1",
        vec![
            group(3, " Ana ", "09:00", 18.0, "alternative"),
            group(1, "Jean", "08:30", 22.5, "main"),
        ],
    )
    .unwrap();

    assert_eq!(view.groups.len(), 2);
    assert_eq!(view.groups[0].id, 1);
    assert_eq!(view.groups[0].captain, "Jean");
    assert_eq!(view.groups[1].captain, "Ana");
    let loaded = file::load_document(&file::file_path(&mode, "trace-1"), "trace-1")
        .unwrap()
        .unwrap();
    assert_eq!(loaded.groups.len(), 2);

    let _ = fs::remove_dir_all(&mode);
}

#[test]
fn save_groups_keeps_existing_days() {
    let mode = temp_mode("keep-days");
    let path = file::file_path(&mode, "trace-1");
    let original = document("trace-1");
    file::save_document(&path, &original).unwrap();

    file::save_groups(
        &mode,
        "trace-1",
        vec![group(2, "Paul", "10:00", 20.0, "main")],
    )
    .unwrap();

    let loaded = file::load_document(&path, "trace-1").unwrap().unwrap();
    assert_eq!(loaded.days, original.days);
    assert_eq!(loaded.groups[0].id, 2);

    let _ = fs::remove_dir_all(&mode);
}

#[test]
fn groups_are_validated() {
    let invalid = vec![
        vec![group(0, "Jean", "08:30", 20.0, "main")],
        vec![group(11, "Jean", "08:30", 20.0, "main")],
        vec![
            group(1, "Jean", "08:30", 20.0, "main"),
            group(1, "Paul", "09:00", 20.0, "alternative"),
        ],
        vec![group(1, " ", "08:30", 20.0, "main")],
        vec![group(1, "Jean", "8:30", 20.0, "main")],
        vec![group(1, "Jean", "24:00", 20.0, "main")],
        vec![group(1, "Jean", "08:30", 0.0, "main")],
        vec![group(1, "Jean", "08:30", f64::NAN, "main")],
        vec![group(1, "Jean", "08:30", 20.0, "autre")],
    ];
    for candidate in invalid {
        assert!(
            file::normalize_groups(candidate).is_err(),
            "un groupe invalide a été accepté"
        );
    }
    let too_many: Vec<WeatherGroup> = (1..=11)
        .map(|id| group(id, "Capitaine", "08:30", 20.0, "main"))
        .collect();
    assert!(file::normalize_groups(too_many).is_err());
}

#[test]
fn invalid_existing_document_is_not_overwritten_by_group_save() {
    let mode = temp_mode("corrupt");
    let path = file::file_path(&mode, "trace-1");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{ ceci n'est pas du JSON").unwrap();

    let outcome = file::save_groups(
        &mode,
        "trace-1",
        vec![group(1, "Jean", "08:30", 20.0, "main")],
    );
    assert!(outcome.is_err());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "{ ceci n'est pas du JSON"
    );

    let _ = fs::remove_dir_all(&mode);
}

#[test]
fn a_foreign_or_unknown_version_document_is_refused() {
    let mode = temp_mode("foreign");
    let path = file::file_path(&mode, "trace-1");
    let mut document = document("autre-trace");
    file::save_document(&path, &document).unwrap();
    assert!(file::load_document(&path, "trace-1").is_err());

    document.trace_id = "trace-1".to_string();
    document.version = WEATHER_FILE_VERSION + 1;
    file::save_document(&path, &document).unwrap();
    assert!(file::load_document(&path, "trace-1").is_err());

    let _ = fs::remove_dir_all(&mode);
}

#[test]
fn absent_file_is_not_an_error() {
    let mode = temp_mode("absent");
    let path = file::file_path(&mode, "trace-1");
    assert_eq!(file::load_document(&path, "trace-1").unwrap(), None);
    let _ = fs::remove_dir_all(&mode);
}

#[test]
fn latest_fetch_uses_all_days_and_both_sources() {
    let mut document = document("trace-1");
    document.days.insert(
        "2026-12-19".to_string(),
        WeatherDay {
            main: Some(source_day_at("2026-12-17T15:00:00Z")),
            alternative: Some(source_day_at("2026-12-17T14:00:00Z")),
        },
    );
    assert_eq!(
        file::latest_fetched_at(&document).as_deref(),
        Some("2026-12-17T15:00:00Z")
    );
}

#[test]
fn storing_a_source_day_preserves_groups_and_the_other_source() {
    let mode = temp_mode("store-day");
    let mut original = document("trace-1");
    original.days.get_mut("2026-12-18").unwrap().alternative = Some(source_day_at("2026-12-17T11:00:00Z"));
    file::save_document(&file::file_path(&mode, "trace-1"), &original).unwrap();

    let replacement = source_day_at("2026-12-17T16:00:00Z");
    let (view, latest) = file::store_source_day(
        &mode,
        "trace-1",
        "2026-12-18",
        "main",
        replacement,
    )
    .unwrap();
    let loaded = file::load_document(&file::file_path(&mode, "trace-1"), "trace-1")
        .unwrap()
        .unwrap();
    assert_eq!(loaded.groups, original.groups);
    assert_eq!(
        loaded.days["2026-12-18"].alternative.as_ref().unwrap().fetched_at,
        "2026-12-17T11:00:00Z"
    );
    assert_eq!(
        loaded.days["2026-12-18"].main.as_ref().unwrap().fetched_at,
        "2026-12-17T16:00:00Z"
    );
    assert_eq!(view.days[0].date, "2026-12-18");
    assert_eq!(latest.as_deref(), Some("2026-12-17T16:00:00Z"));
}

#[test]
fn clearing_one_source_keeps_groups_and_the_other_source() {
    let mode = temp_mode("clear-one");
    let mut original = document("trace-1");
    original.days.get_mut("2026-12-18").unwrap().alternative = Some(source_day_at("2026-12-17T11:00:00Z"));
    file::save_document(&file::file_path(&mode, "trace-1"), &original).unwrap();

    let latest = file::clear_sources(&mode, "trace-1", &["alternative"]).unwrap();
    let loaded = file::load_document(&file::file_path(&mode, "trace-1"), "trace-1")
        .unwrap()
        .unwrap();
    assert_eq!(loaded.groups, original.groups);
    assert!(loaded.days["2026-12-18"].alternative.is_none());
    assert!(loaded.days["2026-12-18"].main.is_some());
    assert_eq!(latest.as_deref(), Some("2026-12-17T12:00:00Z"));
}

#[test]
fn clearing_all_sources_removes_empty_days_but_keeps_groups() {
    let mode = temp_mode("clear-all");
    let original = document("trace-1");
    file::save_document(&file::file_path(&mode, "trace-1"), &original).unwrap();

    let latest = file::clear_sources(&mode, "trace-1", &["main"]).unwrap();
    let loaded = file::load_document(&file::file_path(&mode, "trace-1"), "trace-1")
        .unwrap()
        .unwrap();
    assert!(loaded.days.is_empty());
    assert_eq!(loaded.groups, original.groups);
    assert_eq!(latest, None);
}

#[test]
fn clearing_sources_is_tolerant_when_no_weather_file_exists() {
    let mode = temp_mode("clear-absent");
    assert_eq!(
        file::clear_sources(&mode, "trace-1", &["main"]).unwrap(),
        None
    );
    assert!(file::clear_sources(&mode, "trace-1", &["autre"]).is_err());
    let _ = fs::remove_dir_all(&mode);
}

fn sample_points() -> Vec<TracePoint> {
    vec![
        TracePoint {
            lat: 45.0,
            lon: 2.0,
            alt: Some(100.0),
            distance_m: 0.0,
        },
        TracePoint {
            lat: 45.0,
            lon: 2.05,
            alt: Some(200.0),
            distance_m: 5_000.0,
        },
        TracePoint {
            lat: 45.0,
            lon: 2.1,
            alt: Some(300.0),
            distance_m: 12_000.0,
        },
    ]
}

#[test]
fn sampling_uses_five_km_steps_and_keeps_the_end() {
    let samples = sample_route(&sample_points(), 5_000.0);
    let distances: Vec<f64> = samples.iter().map(|sample| sample.distance_m).collect();
    assert_eq!(distances, vec![0.0, 5_000.0, 10_000.0, 12_000.0]);
    let markers: Vec<bool> = samples.iter().map(|sample| sample.marker).collect();
    assert_eq!(markers, vec![true, true, true, false]);
    assert!((samples[2].lon - 2.085_714_285_714_286).abs() < 1e-6);
    assert!(
        (samples[2].elevation_m.unwrap() - 271.428_571_428_571_4).abs() < 1e-6
    );
}

#[test]
fn sampling_does_not_duplicate_an_end_on_a_step() {
    let mut points = sample_points();
    points[2].distance_m = 10_000.0;
    let samples = sample_route(&points, 5_000.0);
    let distances: Vec<f64> = samples.iter().map(|sample| sample.distance_m).collect();
    assert_eq!(distances, vec![0.0, 5_000.0, 10_000.0]);
    assert!(samples.iter().all(|sample| sample.marker));
}

#[test]
fn sampling_accepts_a_single_point() {
    let samples = sample_route(
        &[TracePoint {
            lat: 45.0,
            lon: 2.0,
            alt: None,
            distance_m: 0.0,
        }],
        5_000.0,
    );
    assert_eq!(samples.len(), 1);
    assert!(samples[0].marker);
}

#[test]
fn weather_grid_replaces_a_nearby_five_km_point_by_a_summit() {
    let samples = sample_weather_grid(&sample_points(), 5_000.0, &[6_000.0]);
    let distances: Vec<f64> = samples.iter().map(|sample| sample.distance_m).collect();
    assert_eq!(distances, vec![0.0, 6_000.0, 10_000.0, 12_000.0]);
    let markers: Vec<bool> = samples.iter().map(|sample| sample.marker).collect();
    assert_eq!(markers, vec![true, true, true, false]);
    assert!(samples[1].summit);
    assert!(!samples[0].summit);
    assert!(!samples[2].summit);
}

#[test]
fn weather_grid_adds_a_summit_too_far_from_the_nearest_five_km_point() {
    let samples = sample_weather_grid(&sample_points(), 5_000.0, &[7_600.0]);
    let distances: Vec<f64> = samples.iter().map(|sample| sample.distance_m).collect();
    assert_eq!(distances, vec![0.0, 5_000.0, 7_600.0, 10_000.0, 12_000.0]);
    assert!(samples.iter().any(|sample| sample.summit));
    assert!(samples.iter().any(|sample| sample.marker && !sample.summit && sample.distance_m == 5_000.0));
}

#[test]
fn profile_keeps_curve_points_and_marks_the_summit() {
    let route = sample_profile_route(&sample_points(), &[6_000.0]);
    let markers: Vec<f64> = route
        .iter()
        .filter(|sample| sample.marker)
        .map(|sample| sample.distance_m)
        .collect();
    assert_eq!(markers, vec![0.0, 6_000.0, 10_000.0]);
    assert!(route.iter().any(|sample| sample.summit && sample.distance_m == 6_000.0));
    assert!(route.iter().any(|sample| !sample.marker && sample.distance_m == 5_000.0));
}

#[test]
fn altimetry_reference_uses_climb_end_and_smoothed_elevation() {
    let mode = temp_mode("summit");
    let trace_id = "trace-summit";
    let trace_dir = mode.join("traces").join(trace_id);
    fs::create_dir_all(&trace_dir).unwrap();
    let altimetry = json!({
        "version": 1,
        "traceId": trace_id,
        "source": "trace.gpx",
        "updatedAt": "2026-01-01T00:00:00Z",
        "params": {
            "pasEchantillonnage": 50.0,
            "correctionPlateaux": 6,
            "fenetreAntiPic": 200.0,
            "seuilAntiPic": 15.0,
            "fenetreAltitude": 500.0,
            "fenetrePente": 150.0,
            "sigmaGaussien": 75.0,
            "fenetreMediane": 0.0,
            "lissageRenforce": true,
            "seuilMontee": 0.5,
            "ecartFusion": 250.0,
            "rechercheExtrema": 60.0,
            "fenetreCalcul": 100.0,
            "longueurMin": 200.0
        },
        "trace": {
            "totalDistanceM": 12_000.0,
            "totalDistanceSampledM": 12_000.0,
            "trailingGapM": 0.0,
            "stepM": 50.0,
            "totalPoints": 241
        },
        "profile": [
            { "d": 0.0, "ele": 100.0, "lat": 45.0, "lon": 2.0 },
            { "d": 5_000.0, "ele": 200.0, "lat": 45.0, "lon": 2.05 }
            , { "d": 12_000.0, "ele": 350.0, "lat": 45.0, "lon": 2.1 }
        ],
        "segments": [],
        "climbs": [
            {
                "id": 1,
                "index": 0,
                "startKm": 4.0,
                "endKm": 5.0,
                "startProgress": 0.3333,
                "endProgress": 0.4167,
                "dPlusM": 100.0,
                "avgSlopePct": 10.0,
                "altStartM": 100.0,
                "altEndM": 200.0,
                "mergedCount": 0,
                "fallback": false,
                "valide": false,
                "isMerged": false,
                "isSeparated": false,
                "originKey": "cl:test"
            }
        ],
        "legend": {
            "note": "test",
            "fenetreCalcul": 100.0,
            "longueurMin": 200.0,
            "categories": []
        }
    });
    fs::write(
        trace_dir.join("altimetrie.json"),
        serde_json::to_string(&altimetry).unwrap(),
    )
    .unwrap();

    let reference = AltimetryReference::load(&mode, trace_id, None, &sample_points())
        .expect("référence altimétrique de test");
    let distances = reference.summit_distances(&sample_points());
    assert_eq!(distances, vec![5_000.0]);

    let mut samples = sample_weather_grid(&sample_points(), 5_000.0, &[]);
    reference.apply_elevations(&sample_points(), &mut samples);
    let at_five_km = samples
        .iter()
        .find(|sample| sample.distance_m == 5_000.0)
        .expect("échantillon à 5 km");
    let elevation = at_five_km.elevation_m.expect("élévation altimétrique");
    assert!(
        (elevation - 178.54).abs() < 0.5,
        "élévation lissée attendue vers 178,5 m, obtenue {elevation}"
    );

    let elevation_profile = reference.elevation_profile(&sample_points());
    assert_eq!(elevation_profile.len(), 3);
    assert_eq!(elevation_profile[0].elevation_m, 100.0);
}

fn sampled(count: usize) -> Vec<SampledPoint> {
    (0..count)
        .map(|index| SampledPoint {
            distance_m: index as f64 * 5_000.0,
            lat: 45.0 + index as f64 * 0.001,
            lon: 2.0,
            elevation_m: Some(800.0),
            marker: true,
            summit: false,
        })
        .collect()
}

fn test_trace_metadata() -> TraceMetadata {
    serde_json::from_value(json!({
        "id": "trace-1",
        "name": "Trace météo de test",
        "source": "test",
        "source_url": null,
        "activity_type": null,
        "filename": "trace.gpx",
        "import_date": "2026-01-01T00:00:00Z",
        "stats": {
            "start_point": { "lat": 45.0, "lon": 2.0, "alt": 100.0 },
            "end_point": { "lat": 45.001, "lon": 2.001, "alt": 101.0 },
            "distance_m": 150.0,
            "positive_elevation_m": 1.0,
            "negative_elevation_m": 0.0,
            "alt_min_m": 100.0,
            "alt_max_m": 101.0,
            "points_count": 2,
            "duration_s": null
        },
        "hash": "sha256:test"
    }))
    .expect("TraceMetadata de test")
}

fn setup_fetch_mode(name: &str) -> PathBuf {
    let mode = temp_mode(name);
    save_registry(
        &get_traces_path(&mode),
        &[test_trace_metadata()],
    )
    .expect("registre de test");
    let gpx_path = mode.join("traces").join("trace-1").join("trace.gpx");
    fs::create_dir_all(gpx_path.parent().unwrap()).unwrap();
    fs::write(
        &gpx_path,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<gpx version=\"1.1\" creator=\"test\" xmlns=\"http://www.topografix.com/GPX/1/1\">\n\
<trk><trkseg>\n\
<trkpt lat=\"45.0000\" lon=\"2.0000\"><ele>100</ele></trkpt>\n\
<trkpt lat=\"45.0010\" lon=\"2.0010\"><ele>101</ele></trkpt>\n\
</trkseg></trk></gpx>\n",
    )
    .unwrap();
    mode
}

fn fetched_source_day(fetched_at: &str) -> WeatherSourceDay {
    WeatherSourceDay {
        fetched_at: fetched_at.to_string(),
        timezone: "Europe/Paris".to_string(),
        utc_offset_seconds: 3600,
        gpx_hash: "sha256:test".to_string(),
        model: "best_match".to_string(),
        hours: vec!["07:00".to_string(), "19:00".to_string()],
        samples: Vec::new(),
    }
}

#[tokio::test]
async fn fetch_day_stores_the_source_and_updates_registry_freshness() {
    let mode = setup_fetch_mode("fetch-success");
    let fetched = fetched_source_day("2026-12-17T16:00:00Z");
    let view = fetch_day_impl(
        &mode,
        "trace-1",
        "main",
        "2026-12-18",
        "Europe/Paris",
        |_samples, _date, _timezone, _hash| async move {
            Ok::<WeatherSourceDay, String>(fetched)
        },
    )
    .await
    .expect("récupération simulée");

    assert_eq!(view.days.len(), 1);
    let stored = file::load_day_file(&mode, "trace-1", "2026-12-18")
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.main.as_ref().unwrap().fetched_at,
        "2026-12-17T16:00:00Z"
    );
    let entry = load_registry(&get_traces_path(&mode))
        .into_iter()
        .find(|trace| trace.id == "trace-1")
        .unwrap();
    assert_eq!(
        entry.weather_updated_at.as_deref(),
        Some("2026-12-17T16:00:00Z")
    );
    let _ = fs::remove_dir_all(&mode);
}

#[tokio::test]
async fn fetch_all_day_fetches_main_and_alternative_even_without_groups() {
    let mode = setup_fetch_mode("fetch-all-sources");
    let alternative_path =
        crate::import_gpx::variant_gpx_path(&mode, "trace-1", Some("alternative"))
            .unwrap();
    fs::create_dir_all(alternative_path.parent().unwrap()).unwrap();
    fs::write(
        &alternative_path,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<gpx version=\"1.1\" creator=\"test\" xmlns=\"http://www.topografix.com/GPX/1/1\">\n\
<trk><trkseg>\n\
<trkpt lat=\"45.0000\" lon=\"2.0000\"><ele>100</ele></trkpt>\n\
<trkpt lat=\"45.0010\" lon=\"2.0010\"><ele>101</ele></trkpt>\n\
</trkseg></trk></gpx>\n",
    )
    .unwrap();

    fetch_all_day_impl(
        &mode,
        "trace-1",
        "2026-12-18",
        "Europe/Paris",
        |_samples, _date, _timezone, _hash| {
            async {
                Ok::<WeatherSourceDay, String>(fetched_source_day(
                    "2026-12-17T16:00:00Z",
                ))
            }
        },
    )
    .await
    .expect("récupération des deux sources");

    let stored = file::load_day_file(&mode, "trace-1", "2026-12-18")
        .unwrap()
        .unwrap();
    assert!(
        stored.main.is_some(),
        "la source principale doit être récupérée"
    );
    assert!(
        stored.alternative.is_some(),
        "la source alternative doit être récupérée même sans groupe"
    );
    let _ = fs::remove_dir_all(&mode);
}

#[tokio::test]
async fn a_failed_fetch_leaves_the_weather_cache_and_registry_untouched() {
    let mode = setup_fetch_mode("fetch-failure");
    let original = document("trace-1");
    file::save_document(&file::file_path(&mode, "trace-1"), &original).unwrap();
    let mut registry = load_registry(&get_traces_path(&mode));
    registry[0].weather_updated_at = Some("2026-12-17T12:00:00Z".to_string());
    save_registry(&get_traces_path(&mode), &registry).unwrap();

    let result = fetch_day_impl(
        &mode,
        "trace-1",
        "main",
        "2026-12-18",
        "Europe/Paris",
        |_samples, _date, _timezone, _hash| async move {
            Err::<WeatherSourceDay, String>("panne Open-Meteo simulée".to_string())
        },
    )
    .await;
    assert!(result.is_err());
    assert_eq!(
        file::load_document(&file::file_path(&mode, "trace-1"), "trace-1")
            .unwrap()
            .unwrap(),
        original
    );
    let entry = load_registry(&get_traces_path(&mode))
        .into_iter()
        .find(|trace| trace.id == "trace-1")
        .unwrap();
    assert_eq!(
        entry.weather_updated_at.as_deref(),
        Some("2026-12-17T12:00:00Z")
    );
    let _ = fs::remove_dir_all(&mode);
}

fn constant_series(value: f64) -> Vec<Option<f64>> {
    vec![Some(value); 13]
}

fn series_at(entries: &[(usize, f64)]) -> Vec<Option<f64>> {
    let mut series = vec![None; 13];
    for (index, value) in entries {
        series[*index] = Some(*value);
    }
    series
}

fn profile_sample(distance_m: f64) -> WeatherSample {
    WeatherSample {
        distance_m,
        lat: 45.0,
        lon: 2.0,
        elevation_m: Some(800.0),
        marker: true,
        summit: false,
        temperature_c: constant_series(10.0),
        wind_kmh: constant_series(20.0),
        wind_gust_kmh: constant_series(30.0),
        wind_direction_deg: constant_series(90.0),
        precipitation_mm: constant_series(0.0),
        cloud_cover_pct: constant_series(50.0),
        weather_code: vec![Some(3); 13],
        snowfall_cm: constant_series(0.0),
        sunshine_duration_s: constant_series(0.0),
        freezing_level_m: constant_series(2000.0),
        wind_at_altitude: vec![None; 13],
    }
}

fn profile_source(samples: Vec<WeatherSample>) -> WeatherSourceDay {
    WeatherSourceDay {
        fetched_at: "2026-12-17T13:00:00Z".to_string(),
        timezone: "Europe/Paris".to_string(),
        utc_offset_seconds: 3600,
        gpx_hash: "sha256:test".to_string(),
        model: "best_match".to_string(),
        hours: (7..=19).map(|hour| format!("{:02}:00", hour)).collect(),
        samples,
    }
}

fn profile_group(departure: &str, speed_kmh: f64) -> WeatherGroup {
    WeatherGroup {
        id: 1,
        captain: "Jean".to_string(),
        departure: departure.to_string(),
        speed_kmh,
        variant: "main".to_string(),
    }
}

fn profile_route(distances: &[f64]) -> Vec<SampledPoint> {
    distances
        .iter()
        .map(|distance| SampledPoint {
            distance_m: *distance,
            lat: 45.0,
            lon: 2.0,
            elevation_m: Some(800.0),
            marker: true,
            summit: false,
        })
        .collect()
}

#[test]
fn profile_interpolates_time_and_direction_at_arrival() {
    let mut sample = profile_sample(0.0);
    sample.temperature_c = series_at(&[(1, 10.0), (2, 20.0)]);
    sample.wind_direction_deg = series_at(&[(1, 350.0), (2, 10.0)]);
    sample.weather_code = {
        let mut codes = vec![None; 13];
        codes[1] = Some(61);
        codes[2] = Some(3);
        codes
    };
    let source = profile_source(vec![sample]);
    let profile = build_profile(
        "trace-1",
        &profile_group("08:30", 20.0),
        "2026-12-18",
        &source,
        &profile_route(&[0.0]),
        Vec::new(),
    )
    .unwrap();

    let point = &profile.points[0];
    assert_eq!(point.temperature_c, Some(15.0));
    let direction = point.wind_direction_deg.unwrap();
    assert!(
        direction < 1.0 || direction > 359.0,
        "direction circulaire attendue autour de 0°, obtenue {}",
        direction
    );
    assert_eq!(point.weather_code, Some(3), "code le plus proche");
    assert_eq!(profile.departure_local, "2026-12-18T08:30");
    assert_eq!(profile.points[0].passage_local, "2026-12-18T08:30:00");
}

#[test]
fn profile_interpolates_space_between_weather_samples() {
    let mut first = profile_sample(0.0);
    first.temperature_c = constant_series(10.0);
    first.wind_direction_deg = constant_series(350.0);
    let mut second = profile_sample(5_000.0);
    second.temperature_c = constant_series(20.0);
    second.wind_direction_deg = constant_series(10.0);
    let source = profile_source(vec![first, second]);
    let profile = build_profile(
        "trace-1",
        &profile_group("08:00", 20.0),
        "2026-12-18",
        &source,
        &profile_route(&[0.0, 2_500.0, 5_000.0]),
        Vec::new(),
    )
    .unwrap();

    assert_eq!(profile.points[1].temperature_c, Some(15.0));
    let direction = profile.points[1].wind_direction_deg.unwrap();
    assert!(
        direction < 1.0 || direction > 359.0,
        "interpolation circulaire attendue autour de 0°, obtenue {}",
        direction
    );
}

#[test]
fn profile_clips_values_outside_the_local_07_to_19_window() {
    let source = profile_source(vec![
        profile_sample(0.0),
        profile_sample(5_000.0),
        profile_sample(20_000.0),
    ]);
    let profile = build_profile(
        "trace-1",
        &profile_group("18:30", 30.0),
        "2026-12-18",
        &source,
        &profile_route(&[0.0, 5_000.0, 20_000.0]),
        Vec::new(),
    )
    .unwrap();

    assert!(profile.points[0].temperature_c.is_some());
    assert!(profile.points[1].temperature_c.is_some());
    assert_eq!(profile.points[2].temperature_c, None);
    assert_eq!(profile.points[2].wind_kmh, None);
    assert_eq!(profile.points[2].weather_code, None);
    assert_eq!(profile.points[2].passage_local, "2026-12-18T19:10:00");
}

#[test]
fn profile_recomputes_for_a_new_schedule_without_touching_the_source() {
    let source = profile_source(vec![profile_sample(0.0), profile_sample(5_000.0)]);
    let route = profile_route(&[0.0, 5_000.0]);
    let slow = build_profile(
        "trace-1",
        &profile_group("08:30", 10.0),
        "2026-12-18",
        &source,
        &route,
        Vec::new(),
    )
    .unwrap();
    let fast = build_profile(
        "trace-1",
        &profile_group("08:00", 40.0),
        "2026-12-18",
        &source,
        &route,
        Vec::new(),
    )
    .unwrap();
    assert_ne!(
        slow.points[1].passage_local,
        fast.points[1].passage_local
    );
    assert_ne!(slow.departure_utc_ms, fast.departure_utc_ms);
}

#[test]
fn profile_sampling_marks_every_five_km() {
    let route = sample_profile_route(&sample_points(), &[]);
    let distances: Vec<f64> = route.iter().map(|point| point.distance_m).collect();
    assert_eq!(distances.first().copied(), Some(0.0));
    assert_eq!(distances.last().copied(), Some(12_000.0));
    assert_eq!(distances.len(), 25);
    let marker_distances: Vec<f64> = route
        .iter()
        .filter(|point| point.marker)
        .map(|point| point.distance_m)
        .collect();
    assert_eq!(marker_distances, vec![0.0, 5_000.0, 10_000.0]);
}

#[test]
fn profile_command_rejects_a_gpx_that_no_longer_matches_the_cache() {
    let mode = setup_fetch_mode("profile-stale");
    let gpx_path = mode.join("traces").join("trace-1").join("trace.gpx");
    let hash = compute_file_hash(&gpx_path).unwrap();
    let mut source = profile_source(vec![profile_sample(0.0)]);
    source.gpx_hash = hash.clone();
    file::save_groups_files(&mode, "trace-1", vec![profile_group("08:30", 20.0)])
        .unwrap();
    file::store_source_day_files(
        &mode,
        "trace-1",
        "2026-12-18",
        "main",
        source.clone(),
    )
    .unwrap();

    let profile = profile_impl(&mode, "trace-1", "2026-12-18", 1).unwrap();
    assert_eq!(profile.points.len(), 2);
    assert_eq!(profile.trace_id, "trace-1");

    source.gpx_hash = "sha256:autre".to_string();
    file::store_source_day_files(
        &mode,
        "trace-1",
        "2026-12-18",
        "main",
        source,
    )
    .unwrap();
    let error = profile_impl(&mode, "trace-1", "2026-12-18", 1).unwrap_err();
    assert!(error.contains("rafraîchissez"), "message : {}", error);
}

#[test]
fn query_contains_all_variables_and_an_explicit_elevation() {
    let samples = sampled(2);
    let query: HashMap<&str, String> =
        build_query(&samples, "2026-12-18", "Europe/Paris")
            .into_iter()
            .collect();
    assert_eq!(query["latitude"], "45,45.001");
    assert_eq!(query["longitude"], "2,2");
    assert_eq!(query["elevation"], "800,800");
    assert_eq!(query["start_date"], "2026-12-18");
    assert_eq!(query["timezone"], "Europe/Paris");
    assert_eq!(query["wind_speed_unit"], "kmh");
    assert!(query["hourly"].contains("temperature_2m"));
    assert!(query["hourly"].contains("wind_direction_850hPa"));
    assert!(query["hourly"].contains("geopotential_height_700hPa"));
    assert_eq!(hourly_variables().len(), 26);
}

#[test]
fn query_omits_elevation_when_a_point_has_no_altitude() {
    let mut samples = sampled(2);
    samples[0].elevation_m = None;
    let query: HashMap<&str, String> =
        build_query(&samples, "2026-12-18", "Europe/Paris")
            .into_iter()
            .collect();
    assert!(!query.contains_key("elevation"));
}

#[test]
fn requests_are_split_into_fifty_point_batches() {
    let samples = sampled(51);
    let batches: Vec<&[SampledPoint]> = samples.chunks(BATCH_SIZE).collect();
    assert_eq!(BATCH_SIZE, 50);
    assert_eq!(batches.len(), 2);
    assert_eq!(batches[0].len(), 50);
    assert_eq!(batches[1].len(), 1);
}

fn hourly_fixture(date: &str, all_null: bool) -> Value {
    let times: Vec<String> = (7..=19)
        .map(|hour| format!("{}T{:02}:00", date, hour))
        .collect();
    let numeric = if all_null {
        json!(vec![Value::Null; 13])
    } else {
        json!((0..13).map(|value| value as f64).collect::<Vec<_>>())
    };
    let code = if all_null {
        json!(vec![Value::Null; 13])
    } else {
        json!(vec![61; 13])
    };
    let mut hourly = serde_json::Map::new();
    hourly.insert("time".to_string(), json!(times));
    for name in [
        "temperature_2m",
        "wind_speed_10m",
        "wind_direction_10m",
        "wind_gusts_10m",
        "precipitation",
        "sunshine_duration",
        "cloud_cover",
        "snowfall",
        "freezing_level_height",
    ] {
        hourly.insert(name.to_string(), numeric.clone());
    }
    hourly.insert("weather_code".to_string(), code);
    for (hpa, direction, height) in [("1000", 200.0, 100.0), ("850", 270.0, 1480.0)] {
        hourly.insert(
            format!("wind_direction_{}hPa", hpa),
            json!(vec![direction; 13]),
        );
        hourly.insert(
            format!("geopotential_height_{}hPa", hpa),
            json!(vec![height; 13]),
        );
    }
    json!({
        "timezone": "Europe/Paris",
        "utc_offset_seconds": 3600,
        "elevation": 1490.0,
        "hourly": hourly,
    })
}

#[test]
fn parser_selects_the_thirteen_local_hours_and_the_weather_code() {
    let response = hourly_fixture("2026-12-18", false);
    let parsed = parse_forecast_response(&response, 1, "2026-12-18").unwrap();
    assert_eq!(parsed.timezone, "Europe/Paris");
    assert_eq!(parsed.utc_offset_seconds, 3600);
    let point = &parsed.points[0];
    assert_eq!(point.temperature_c.len(), 13);
    assert_eq!(point.temperature_c[0], Some(0.0));
    assert_eq!(point.weather_code[0], Some(61));
    assert_eq!(point.elevation_m, Some(1490.0));
}

#[test]
fn parser_accepts_a_multi_point_array_and_rejects_a_count_mismatch() {
    let first = hourly_fixture("2026-12-18", false);
    let mut second = first.clone();
    second["elevation"] = json!(200.0);
    let parsed = parse_forecast_response(&json!([first, second]), 2, "2026-12-18").unwrap();
    assert_eq!(parsed.points.len(), 2);
    assert!(parse_forecast_response(&json!([second]), 2, "2026-12-18").is_err());
}

#[test]
fn parser_refuses_a_missing_hour() {
    let mut response = hourly_fixture("2026-12-18", false);
    let times = response["hourly"]["time"].as_array_mut().unwrap();
    times.retain(|time| time.as_str() != Some("2026-12-18T09:00"));
    assert!(parse_forecast_response(&response, 1, "2026-12-18").is_err());
}

#[test]
fn altitude_wind_picks_the_nearest_pressure_level() {
    let response = hourly_fixture("2026-12-18", false);
    let parsed = parse_forecast_response(&response, 1, "2026-12-18").unwrap();
    let high = select_wind_at_altitude(&parsed.points[0].levels, Some(1490.0), 0).unwrap();
    assert_eq!(high.level_hpa, 850);
    assert_eq!(high.direction_deg, 270.0);
    assert_eq!(high.level_height_m, Some(1480.0));
    assert_eq!(high.gap_m, Some(10.0));
    assert!(!high.estimated);

    let low = select_wind_at_altitude(&parsed.points[0].levels, Some(150.0), 0).unwrap();
    assert_eq!(low.level_hpa, 1000);
    assert_eq!(low.gap_m, Some(50.0));
}

#[test]
fn altitude_wind_marks_a_missing_geopotential_as_estimated() {
    let response = hourly_fixture("2026-12-18", false);
    let mut parsed = parse_forecast_response(&response, 1, "2026-12-18").unwrap();
    let level = parsed.points[0]
        .levels
        .iter_mut()
        .find(|level| level.hpa == 850)
        .unwrap();
    level.height_m = vec![None; 13];
    let selected =
        select_wind_at_altitude(&parsed.points[0].levels, Some(1490.0), 0).unwrap();
    assert_eq!(selected.level_hpa, 850);
    assert_eq!(selected.level_height_m, Some(1460.0));
    assert!(selected.estimated);
}

#[test]
fn composition_produces_the_thirteen_hour_arrays_and_uses_the_gpx_elevation() {
    let response = hourly_fixture("2026-12-18", false);
    let parsed = parse_forecast_response(&response, 1, "2026-12-18").unwrap();
    let samples = vec![SampledPoint {
        distance_m: 0.0,
        lat: 45.0,
        lon: 2.0,
        elevation_m: None,
        marker: true,
        summit: false,
    }];
    let day = compose_source_day(
        &samples,
        &parsed.points,
        &parsed.timezone,
        parsed.utc_offset_seconds,
        "sha256:test",
    )
    .unwrap();
    assert_eq!(day.hours.len(), 13);
    assert_eq!(day.hours[0], "07:00");
    assert_eq!(day.samples[0].temperature_c.len(), 13);
    assert_eq!(day.samples[0].elevation_m, Some(1490.0));
    assert_eq!(day.samples[0].wind_at_altitude.len(), 13);
    assert_eq!(
        day.samples[0].wind_at_altitude[0]
            .as_ref()
            .unwrap()
            .level_hpa,
        850
    );
    assert_eq!(day.gpx_hash, "sha256:test");
    assert!(day.fetched_at.ends_with('Z'));
}

#[test]
fn composition_refuses_a_day_without_any_value() {
    let response = hourly_fixture("2026-12-18", true);
    let parsed = parse_forecast_response(&response, 1, "2026-12-18").unwrap();
    let samples = vec![SampledPoint {
        distance_m: 0.0,
        lat: 45.0,
        lon: 2.0,
        elevation_m: Some(1490.0),
        marker: true,
        summit: false,
    }];
    assert!(compose_source_day(
        &samples,
        &parsed.points,
        &parsed.timezone,
        parsed.utc_offset_seconds,
        "sha256:test"
    )
    .is_err());
}
