use std::fs;
use std::path::PathBuf;

use crate::import_gpx::TracePoint;

use super::file;
use super::sampling::sample_route;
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
            heading_deg: 90.0,
            marker: true,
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
fn sampling_heading_follows_the_route() {
    let samples = sample_route(&sample_points(), 5_000.0);
    for sample in samples {
        assert!(
            (sample.heading_deg - 90.0).abs() < 0.5,
            "cap est attendu, obtenu {}",
            sample.heading_deg
        );
    }
}

#[test]
fn sampling_accepts_a_single_point_without_inventing_a_heading() {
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
    assert_eq!(samples[0].heading_deg, 0.0);
    assert!(samples[0].marker);
}
