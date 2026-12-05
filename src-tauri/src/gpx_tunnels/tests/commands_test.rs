//! Tests de validation et de normalisation des tunnels sauvegardés.

use crate::gpx_tunnels::commands::{
    backfill_state, group_count, normalize_tunnels, validated_group_count,
};
use crate::gpx_tunnels::file;
use crate::gpx_tunnels::types::Tunnel;
use crate::import_gpx::{get_traces_path, load_registry, save_registry};

use super::{cleanup, sample_file, temp_mode_dir, trace_metadata};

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
        length_m: 0.0,
        detection_method: "manual".to_string(),
        max_distance_m: None,
        max_angle_diff_deg: None,
        group_id: group.map(str::to_string),
        valide: false,
        origin_key: None,
    }
}

#[test]
fn normalizes_sorts_and_recomputes_lengths() {
    let input = vec![
        tunnel("t-3", 2.4, 2.5, Some("g-1")),
        tunnel("t-1", 2.0, 2.1, None),
        tunnel("t-2", 2.2, 2.3, Some("g-1")),
    ];

    let result = normalize_tunnels(input, 10.0).expect("tunnels valides");

    let ids: Vec<&str> = result.iter().map(|tunnel| tunnel.id.as_str()).collect();
    assert_eq!(ids, vec!["t-1", "t-2", "t-3"]);
    assert!(result.iter().all(|tunnel| tunnel.length_m == 100.0));
    assert_eq!(group_count(&result), 2);
}

#[test]
fn rejects_overlapping_tunnels() {
    let input = vec![
        tunnel("t-1", 2.0, 2.1, None),
        tunnel("t-2", 2.05, 2.2, None),
    ];

    assert!(normalize_tunnels(input, 10.0).is_err());
}

#[test]
fn accepts_touching_tunnels() {
    let input = vec![
        tunnel("t-1", 2.0, 2.1, None),
        tunnel("t-2", 2.1, 2.2, None),
    ];

    let result = normalize_tunnels(input, 10.0).expect("bornes jointives admises");
    assert_eq!(result.len(), 2);
    assert_eq!(group_count(&result), 2);
}

#[test]
fn rejects_a_too_short_tunnel() {
    let input = vec![tunnel("t-1", 2.0, 2.005, None)];
    assert!(normalize_tunnels(input, 10.0).is_err());
}

#[test]
fn rejects_a_group_with_a_single_member() {
    let input = vec![tunnel("t-1", 2.0, 2.1, Some("g-1"))];
    assert!(normalize_tunnels(input, 10.0).is_err());
}

#[test]
fn rejects_duplicate_ids() {
    let input = vec![
        tunnel("t-1", 2.0, 2.1, None),
        tunnel("t-1", 2.2, 2.3, None),
    ];
    assert!(normalize_tunnels(input, 10.0).is_err());
}

#[test]
fn rejects_a_tunnel_beyond_the_trace() {
    let input = vec![tunnel("t-1", 9.0, 11.0, None)];
    assert!(normalize_tunnels(input, 10.0).is_err());
}

#[test]
fn rejects_negative_bounds() {
    let input = vec![tunnel("t-1", -0.1, 0.1, None)];
    assert!(normalize_tunnels(input, 10.0).is_err());
}

#[test]
fn normalizes_an_unknown_detection_method_to_manual() {
    let mut value = tunnel("t-1", 2.0, 2.1, None);
    value.detection_method = "imported".to_string();

    let result = normalize_tunnels(vec![value], 10.0).expect("tunnel valide");
    assert_eq!(result[0].detection_method, "manual");
}

#[test]
fn group_count_counts_groups_once_and_singles_separately() {
    assert_eq!(group_count(&[]), 0);
    assert_eq!(group_count(&[tunnel("a", 0.0, 0.1, None)]), 1);
    assert_eq!(
        group_count(&[
            tunnel("a", 0.0, 0.1, Some("g")),
            tunnel("b", 0.2, 0.3, Some("g")),
            tunnel("c", 0.4, 0.5, None),
        ]),
        2
    );
}

#[test]
fn validated_group_count_requires_every_group_member() {
    let mut single = tunnel("a", 0.0, 0.1, None);
    let mut first = tunnel("b", 0.2, 0.3, Some("g"));
    let mut second = tunnel("c", 0.4, 0.5, Some("g"));
    assert_eq!(
        validated_group_count(&[single.clone(), first.clone(), second.clone()]),
        0
    );

    // Un groupe partiellement validé ne compte pas.
    single.valide = true;
    first.valide = true;
    assert_eq!(
        validated_group_count(&[single.clone(), first.clone(), second.clone()]),
        1,
        "seul le tunnel isolé est entièrement validé"
    );

    second.valide = true;
    assert_eq!(
        validated_group_count(&[single, first, second]),
        2,
        "le groupe compte une fois tous ses tronçons validés"
    );
}

#[test]
fn backfill_restores_the_validated_tunnel_count() {
    let mode_dir = temp_mode_dir();
    let mut sample = sample_file("trace-a");
    // Un tunnel isolé validé, le groupe non validé : un seul groupe complet.
    sample.tunnels[0].valide = true;
    file::save_file(&file::file_path(&mode_dir, "trace-a"), &sample)
        .expect("écriture de tunnels.json");

    save_registry(
        &get_traces_path(&mode_dir),
        &[trace_metadata("trace-a")],
    )
    .expect("écriture du registre");

    backfill_state(&mode_dir);

    let registry = load_registry(&get_traces_path(&mode_dir));
    assert_eq!(
        registry[0].tunnels_validated_count,
        Some(1),
        "le rattrapage relit les marqueurs du fichier"
    );

    cleanup(&mode_dir);
}

#[test]
fn backfill_sets_state_for_existing_tunnel_files_only() {
    let mode_dir = temp_mode_dir();
    let sample = sample_file("trace-a");
    file::save_file(&file::file_path(&mode_dir, "trace-a"), &sample)
        .expect("écriture de tunnels.json");

    save_registry(
        &get_traces_path(&mode_dir),
        &[trace_metadata("trace-a"), trace_metadata("trace-b")],
    )
    .expect("écriture du registre");

    backfill_state(&mode_dir);

    let registry = load_registry(&get_traces_path(&mode_dir));
    let a = registry
        .iter()
        .find(|trace| trace.id == "trace-a")
        .expect("trace a");
    assert_eq!(a.tunnels_status.as_deref(), Some("waiting_validate"));
    assert_eq!(a.tunnels_count, Some(group_count(&sample.tunnels)));

    let b = registry
        .iter()
        .find(|trace| trace.id == "trace-b")
        .expect("trace b");
    assert_eq!(b.tunnels_status, None);
    assert_eq!(b.tunnels_count, None);

    cleanup(&mode_dir);
}

/// `normalize_tunnels` recompte longueurs et bornes mais **ne touche pas** aux
/// marqueurs d'examen : c'est la sauvegarde qui les persiste tels quels.
#[test]
fn normalize_preserves_the_validated_marker() {
    let mut first = tunnel("t-1", 2.0, 2.1, None);
    first.valide = true;
    let mut second = tunnel("t-2", 2.2, 2.3, Some("g-1"));
    second.valide = true;
    let third = tunnel("t-3", 2.4, 2.5, Some("g-1"));

    let result = normalize_tunnels(vec![first, second, third], 10.0)
        .expect("tunnels valides");

    let flags: Vec<bool> = result.iter().map(|tunnel| tunnel.valide).collect();
    assert_eq!(flags, vec![true, true, false]);
}
