//! Tests du lissage de l'altitude sous les tunnels.

use std::collections::BTreeMap;

use crate::gpx_audit::types::AuditPoint;
use crate::gpx_tunnels::elevation::{
    apply_plan, backup_from, plan_span, recompute, restore_backup, rewrite_ele_text,
    validated_envelopes, TraceAxis,
};
use crate::gpx_tunnels::types::Tunnel;

fn point(index: usize, ele: Option<f64>) -> AuditPoint {
    AuditPoint {
        id: index as u32,
        lat: 45.0,
        lon: 6.0 + index as f64 * 0.001,
        ele,
    }
}

/// Axe artificiel : un point tous les `step_m` mètres, distances connues.
fn trace_axis(elevations: &[Option<f64>], step_m: f64) -> TraceAxis {
    let points = elevations
        .iter()
        .enumerate()
        .map(|(index, ele)| point(index, *ele))
        .collect();
    let distances = (0..elevations.len())
        .map(|index| Some(index as f64 * step_m))
        .collect();
    TraceAxis { points, distances }
}

fn tunnel(
    id: &str,
    start_km: f64,
    end_km: f64,
    group: Option<&str>,
    valide: bool,
) -> Tunnel {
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
        group_id: group.map(|value| value.to_string()),
        valide,
        origin_key: None,
    }
}

#[test]
fn plan_interpolates_between_anchors() {
    let mut elevations = vec![Some(150.0); 11];
    elevations[3] = Some(100.0);
    elevations[7] = Some(300.0);
    let axis = trace_axis(&elevations, 100.0);

    let plan = plan_span(&axis, 0.3, 0.7).expect("plan attendu");
    assert_eq!(plan.first_index, 4);
    assert_eq!(
        plan.eles,
        vec![Some(150.0), Some(150.0), Some(150.0)]
    );
    assert_eq!(
        plan.smoothed,
        vec![Some(150.0), Some(200.0), Some(250.0)]
    );

    let mut points = axis.points.clone();
    apply_plan(&mut points, &plan);
    assert_eq!(points[3].ele, Some(100.0), "ancre d'entrée intacte");
    assert_eq!(points[7].ele, Some(300.0), "ancre de sortie intacte");
    assert_eq!(points[4].ele, Some(150.0));
}

#[test]
fn envelope_smooths_the_gap_between_troncons() {
    let mut elevations = vec![Some(500.0); 11];
    elevations[3] = Some(100.0);
    elevations[8] = Some(200.0);
    let axis = trace_axis(&elevations, 100.0);
    let tunnels = vec![
        tunnel("t-1", 0.3, 0.4, Some("g"), true),
        tunnel("t-2", 0.7, 0.8, Some("g"), true),
    ];

    let envelopes = validated_envelopes(&tunnels);
    assert_eq!(envelopes.len(), 1);
    assert_eq!(envelopes[0].tunnel_id, "t-1");
    assert!((envelopes[0].start_km - 0.3).abs() < 1e-9);
    assert!((envelopes[0].end_km - 0.8).abs() < 1e-9);

    let plan = plan_span(&axis, envelopes[0].start_km, envelopes[0].end_km)
        .expect("plan attendu");
    assert_eq!(plan.first_index, 4);
    assert_eq!(
        plan.smoothed,
        vec![Some(120.0), Some(140.0), Some(160.0), Some(180.0)]
    );
}

#[test]
fn partial_group_is_not_smoothed() {
    let tunnels = vec![
        tunnel("t-1", 0.3, 0.4, Some("g"), true),
        tunnel("t-2", 0.7, 0.8, Some("g"), false),
    ];
    assert!(validated_envelopes(&tunnels).is_empty());
}

#[test]
fn isolated_tunnels_are_separate_groups() {
    // Deux tunnels sans `groupId` ne forment pas un groupe : valider le premier
    // ne dépend pas de l'état du second.
    let tunnels = vec![
        tunnel("t-1", 0.3, 0.7, None, true),
        tunnel("t-2", 2.0, 2.5, None, false),
    ];
    let envelopes = validated_envelopes(&tunnels);
    assert_eq!(envelopes.len(), 1);
    assert_eq!(envelopes[0].tunnel_id, "t-1");
    assert!((envelopes[0].start_km - 0.3).abs() < 1e-9);
    assert!((envelopes[0].end_km - 0.7).abs() < 1e-9);
}

#[test]
fn two_validated_isolated_tunnels_keep_their_own_envelope() {
    let tunnels = vec![
        tunnel("t-1", 0.3, 0.7, None, true),
        tunnel("t-2", 2.0, 2.5, None, true),
    ];
    let envelopes = validated_envelopes(&tunnels);
    assert_eq!(envelopes.len(), 2);
    assert_eq!(envelopes[0].tunnel_id, "t-1");
    assert!((envelopes[0].end_km - 0.7).abs() < 1e-9);
    assert_eq!(envelopes[1].tunnel_id, "t-2");
    assert!((envelopes[1].start_km - 2.0).abs() < 1e-9);
}

#[test]
fn recompute_leaves_the_other_isolated_tunnel_untouched() {
    // Deux bosses ; seul le premier tunnel est validé.
    let mut elevations = vec![Some(100.0); 31];
    for slot in elevations.iter_mut().take(8).skip(4) {
        *slot = Some(180.0);
    }
    for slot in elevations.iter_mut().take(26).skip(22) {
        *slot = Some(260.0);
    }
    let axis = trace_axis(&elevations, 100.0);
    let tunnels = vec![
        tunnel("t-1", 0.3, 0.7, None, true),
        tunnel("t-2", 2.0, 2.5, None, false),
    ];

    let outcome = recompute(&axis, &[], &tunnels).expect("commit");
    assert_eq!(outcome.backups.len(), 1);
    assert_eq!(outcome.backups[0].tunnel_id, "t-1");

    let mut smoothed = axis.clone();
    for (index, value) in &outcome.updates {
        smoothed.points[*index].ele = *value;
    }
    let second: Vec<Option<f64>> = smoothed.points[20..27].iter().map(|p| p.ele).collect();
    assert_eq!(
        second,
        elevations[20..27].to_vec(),
        "la seconde bosse est intacte"
    );
}

#[test]
fn span_without_interior_points_is_skipped() {
    let axis = trace_axis(&[Some(0.0); 11], 100.0);
    assert!(plan_span(&axis, 0.3, 0.4).is_none());
}

#[test]
fn missing_exit_anchor_flattens_to_entry() {
    let mut elevations = vec![Some(150.0); 11];
    elevations[3] = Some(200.0);
    for slot in elevations.iter_mut().skip(7) {
        *slot = None;
    }
    let axis = trace_axis(&elevations, 100.0);

    let plan = plan_span(&axis, 0.3, 0.7).expect("plan attendu");
    assert_eq!(plan.smoothed, vec![Some(200.0); 3]);
}

#[test]
fn restore_returns_the_original_elevations() {
    let mut elevations = vec![Some(500.0); 11];
    elevations[3] = Some(100.0);
    elevations[5] = None;
    elevations[7] = Some(300.0);
    let axis = trace_axis(&elevations, 100.0);

    let plan = plan_span(&axis, 0.3, 0.7).expect("plan attendu");
    let backup = backup_from(&plan, "t-1", &axis).expect("relevé attendu");

    let mut points = axis.points.clone();
    apply_plan(&mut points, &plan);
    assert_eq!(points[5].ele, Some(200.0), "point sans <ele> comblé");

    restore_backup(&mut points, &backup).expect("rétablissement");
    let restored: Vec<Option<f64>> = points.iter().map(|p| p.ele).collect();
    assert_eq!(restored, elevations);
}

#[test]
fn restore_rejects_a_different_point_count() {
    let mut elevations = vec![Some(500.0); 11];
    elevations[3] = Some(100.0);
    elevations[7] = Some(300.0);
    let axis = trace_axis(&elevations, 100.0);
    let plan = plan_span(&axis, 0.3, 0.7).expect("plan attendu");
    let backup = backup_from(&plan, "t-1", &axis).expect("relevé attendu");

    let mut points = axis.points.clone();
    points.pop();
    assert!(restore_backup(&mut points, &backup).is_err());
}

#[test]
fn recompute_applies_then_restores() {
    let mut elevations = vec![Some(500.0); 11];
    elevations[3] = Some(100.0);
    elevations[7] = Some(300.0);
    let axis = trace_axis(&elevations, 100.0);
    let validated = vec![tunnel("t-1", 0.3, 0.7, None, true)];

    let first = recompute(&axis, &[], &validated).expect("commit");
    assert_eq!(first.backups.len(), 1);
    assert_eq!(first.updates.len(), 3);

    let mut smoothed = axis.clone();
    for (index, value) in &first.updates {
        smoothed.points[*index].ele = *value;
    }

    // Second commit sur la même sélection : déjà lissé, rien à écrire.
    let again = recompute(&smoothed, &first.backups, &validated).expect("commit");
    assert!(again.updates.is_empty());
    assert_eq!(again.backups.len(), 1);

    // Tunnel décoché : les altitudes d'origine reviennent.
    let unvalidated = vec![tunnel("t-1", 0.3, 0.7, None, false)];
    let restored = recompute(&smoothed, &first.backups, &unvalidated).expect("commit");
    assert!(restored.backups.is_empty());

    let mut points = smoothed.points.clone();
    for (index, value) in &restored.updates {
        points[*index].ele = *value;
    }
    let eles: Vec<Option<f64>> = points.iter().map(|p| p.ele).collect();
    assert_eq!(eles, elevations);
}

// ─── Réécriture textuelle ─────────────────────────────────────────────

const GPX: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<gpx version=\"1.1\">\n\
  <metadata><name>trace</name></metadata>\n\
  <wpt lat=\"1\" lon=\"2\"><ele>77.00</ele></wpt>\n\
  <trk><name>trace</name><trkseg>\n\
    <trkpt lat=\"45.0\" lon=\"6.0\"><ele>100.00</ele><time>2026-01-01T00:00:00Z</time></trkpt>\n\
    <trkpt lat=\"45.1\" lon=\"6.1\"><time>2026-01-01T00:01:00Z</time></trkpt>\n\
    <trkpt lat=\"45.2\" lon=\"6.2\"/>\n\
    <trkpt lat=\"45.3\" lon=\"6.3\"><ele>400.00</ele></trkpt>\n\
  </trkseg></trk>\n\
</gpx>\n";

#[test]
fn rewrite_replaces_an_existing_ele() {
    let mut updates = BTreeMap::new();
    updates.insert(0, Some(150.25));

    let expected = GPX.replace("<ele>100.00</ele>", "<ele>150.25</ele>");
    assert_eq!(rewrite_ele_text(GPX, &updates).expect("réécriture"), expected);
    assert!(expected.contains("<ele>77.00</ele>"), "le <wpt> est intact");
}

#[test]
fn rewrite_inserts_a_missing_ele() {
    let mut updates = BTreeMap::new();
    updates.insert(1, Some(200.0));

    let rewritten = rewrite_ele_text(GPX, &updates).expect("réécriture");
    assert!(rewritten.contains(
        "<trkpt lat=\"45.1\" lon=\"6.1\"><ele>200.00</ele><time>2026-01-01T00:01:00Z</time></trkpt>"
    ));
}

#[test]
fn rewrite_expands_a_self_closing_trkpt() {
    let mut updates = BTreeMap::new();
    updates.insert(2, Some(250.5));

    let rewritten = rewrite_ele_text(GPX, &updates).expect("réécriture");
    assert!(rewritten.contains(
        "<trkpt lat=\"45.2\" lon=\"6.2\"><ele>250.50</ele></trkpt>"
    ));
}

#[test]
fn rewrite_removes_an_ele_restored_to_none() {
    let mut updates = BTreeMap::new();
    updates.insert(3, None);

    let rewritten = rewrite_ele_text(GPX, &updates).expect("réécriture");
    assert!(rewritten.contains("<trkpt lat=\"45.3\" lon=\"6.3\"></trkpt>"));
    assert!(!rewritten.contains("<ele>400.00</ele>"));
}

#[test]
fn rewrite_ignores_non_trkpt_tags() {
    let xml = "<trkptx a=\"1\"><ele>1.00</ele></trkptx>\
<trkpt lat=\"1\" lon=\"2\"><ele>5.00</ele></trkpt>";
    let mut updates = BTreeMap::new();
    updates.insert(0, Some(9.5));

    let rewritten = rewrite_ele_text(xml, &updates).expect("réécriture");
    assert_eq!(
        rewritten,
        "<trkptx a=\"1\"><ele>1.00</ele></trkptx>\
<trkpt lat=\"1\" lon=\"2\"><ele>9.50</ele></trkpt>"
    );
}

#[test]
fn rewrite_without_updates_is_identity() {
    let rewritten = rewrite_ele_text(GPX, &BTreeMap::new()).expect("réécriture");
    assert_eq!(rewritten, GPX);
}

#[test]
fn rewrite_rejects_an_index_beyond_the_trace() {
    let mut updates = BTreeMap::new();
    updates.insert(9, Some(120.0));
    assert!(rewrite_ele_text(GPX, &updates).is_err());
}

// ─── Écriture du fichier et dérivés ───────────────────────────────────

use crate::gpx_tunnels::elevation::{
    write_gpx_elevations, write_gpx_elevations_variant,
};
use crate::import_gpx::{
    alternative_dir, get_trace_gpx_path, get_traces_path, load_registry, save_registry,
    AlternativeMeta,
};

#[test]
fn write_gpx_elevations_refreshes_stats_and_hash() {
    let mode_dir = super::temp_mode_dir();
    let trace_id = "trace-elevation";
    let gpx_path = get_trace_gpx_path(&mode_dir, trace_id, "trace.gpx");
    std::fs::create_dir_all(gpx_path.parent().unwrap()).unwrap();
    std::fs::write(
        &gpx_path,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<gpx version=\"1.1\"><trk><trkseg>\n\
<trkpt lat=\"45.000\" lon=\"6.000\"><ele>100.00</ele></trkpt>\n\
<trkpt lat=\"45.001\" lon=\"6.000\"></trkpt>\n\
<trkpt lat=\"45.002\" lon=\"6.000\"><ele>400.00</ele></trkpt>\n\
</trkseg></trk></gpx>\n",
    )
    .unwrap();
    save_registry(
        &get_traces_path(&mode_dir),
        &[super::trace_metadata(trace_id)],
    )
    .unwrap();

    let mut updates = BTreeMap::new();
    updates.insert(1, Some(200.0));
    assert!(write_gpx_elevations(&mode_dir, trace_id, &gpx_path, &updates).unwrap());

    let written = std::fs::read_to_string(&gpx_path).unwrap();
    assert!(written.contains("<trkpt lat=\"45.001\" lon=\"6.000\"><ele>200.00</ele></trkpt>"));

    let entry = load_registry(&get_traces_path(&mode_dir))
        .into_iter()
        .find(|trace| trace.id == trace_id)
        .expect("trace au registre");
    assert_ne!(entry.hash, "sha256:test", "empreinte recalculée");
    assert!(
        (entry.stats.positive_elevation_m - 300.0).abs() < 1e-6,
        "D+ recalculé depuis les nouvelles altitudes : {}",
        entry.stats.positive_elevation_m
    );

    super::cleanup(&mode_dir);
}

#[test]
fn write_gpx_elevations_variant_updates_only_the_alternative_meta() {
    let mode_dir = super::temp_mode_dir();
    let trace_id = "trace-alt-elevation";
    let alt_dir = alternative_dir(&mode_dir, trace_id);
    std::fs::create_dir_all(&alt_dir).unwrap();
    let alt_gpx = alt_dir.join("alternative.gpx");
    std::fs::write(&alt_gpx, GPX).unwrap();

    let mut trace = super::trace_metadata(trace_id);
    trace.alternative = Some(AlternativeMeta {
        gpx_hash: Some("sha256:alt-original".to_string()),
        ..Default::default()
    });
    save_registry(&get_traces_path(&mode_dir), &[trace]).unwrap();

    let mut updates = BTreeMap::new();
    updates.insert(1, Some(200.0));
    assert!(write_gpx_elevations_variant(
        &mode_dir,
        trace_id,
        &alt_gpx,
        &updates,
        Some("alternative"),
    )
    .unwrap());

    let written = std::fs::read_to_string(&alt_gpx).unwrap();
    assert!(written.contains("<ele>200.00</ele>"));

    let entry = load_registry(&get_traces_path(&mode_dir))
        .into_iter()
        .find(|trace| trace.id == trace_id)
        .expect("trace au registre");
    assert_eq!(entry.hash, "sha256:test", "empreinte principale intacte");
    assert!(
        entry.stats.positive_elevation_m.abs() < 1e-9,
        "stats principales intactes"
    );

    let meta = entry.alternative.as_ref().expect("méta alternative");
    assert!(meta.gpx_hash.is_some());
    assert_ne!(
        meta.gpx_hash.as_deref(),
        Some("sha256:alt-original"),
        "empreinte alternative recalculée"
    );
    assert!(meta.distance_m > 0.0, "distance alternative recalculée");

    super::cleanup(&mode_dir);
}

#[test]
fn write_gpx_elevations_clears_only_the_weather_of_the_rewritten_source() {
    use crate::weather::file as weather_file;
    use crate::weather::types::{
        WeatherDay, WeatherDocument, WeatherGroup, WeatherSourceDay,
    };

    let mode_dir = super::temp_mode_dir();
    let trace_id = "trace-elevation-weather";
    let gpx_path = get_trace_gpx_path(&mode_dir, trace_id, "trace.gpx");
    std::fs::create_dir_all(gpx_path.parent().unwrap()).unwrap();
    std::fs::write(
        &gpx_path,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<gpx version=\"1.1\"><trk><trkseg>\n\
<trkpt lat=\"45.000\" lon=\"6.000\"><ele>100.00</ele></trkpt>\n\
<trkpt lat=\"45.001\" lon=\"6.000\"><ele>200.00</ele></trkpt>\n\
</trkseg></trk></gpx>\n",
    )
    .unwrap();
    let mut trace = super::trace_metadata(trace_id);
    trace.weather_updated_at = Some("2026-12-17T12:00:00Z".to_string());
    save_registry(&get_traces_path(&mode_dir), &[trace]).unwrap();

    let source = WeatherSourceDay {
        fetched_at: "2026-12-17T12:00:00Z".to_string(),
        timezone: "Europe/Paris".to_string(),
        utc_offset_seconds: 3600,
        gpx_hash: "sha256:test".to_string(),
        model: "best_match".to_string(),
        hours: Vec::new(),
        samples: Vec::new(),
    };
    let weather_path = weather_file::file_path(&mode_dir, trace_id);
    let original = WeatherDocument {
        version: 1,
        trace_id: trace_id.to_string(),
        groups: vec![WeatherGroup {
            id: 1,
            captain: "Jean".to_string(),
            departure: "08:30".to_string(),
            speed_kmh: 22.0,
            variant: "main".to_string(),
        }],
        days: std::collections::BTreeMap::from([(
            "2026-12-18".to_string(),
            WeatherDay {
                main: Some(source),
                alternative: None,
            },
        )]),
    };
    weather_file::save_document(&weather_path, &original).unwrap();

    let mut updates = BTreeMap::new();
    updates.insert(1, Some(300.0));
    assert!(write_gpx_elevations(&mode_dir, trace_id, &gpx_path, &updates).unwrap());

    let after = weather_file::load_document(&weather_path, trace_id)
        .unwrap()
        .unwrap();
    assert_eq!(after.groups, original.groups);
    assert!(after.days.is_empty());
    let entry = load_registry(&get_traces_path(&mode_dir))
        .into_iter()
        .find(|trace| trace.id == trace_id)
        .unwrap();
    assert_eq!(entry.weather_updated_at, None);
    super::cleanup(&mode_dir);
}
