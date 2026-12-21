//! Tests de la géométrie pure du module Tunnels.

use crate::gpx_tunnels::geometry::{cumulative_distances, haversine_m};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "valeur {actual} attendue ≈ {expected} (±{tolerance})"
    );
}

#[test]
fn haversine_matches_one_degree_of_latitude() {
    // 1° de latitude vaut environ 111,195 km sur le rayon moyen.
    close(haversine_m([0.0, 0.0], [0.0, 1.0]), 111_194.9, 5.0);
    close(haversine_m([2.0, 45.0], [2.0, 45.001]), 111.19, 1.0);
}

#[test]
fn cumulative_distances_start_at_zero_and_accumulate() {
    let line = [[0.0, 0.0], [0.0, 0.001], [0.0, 0.002]];
    let cumul = cumulative_distances(&line);
    assert_eq!(cumul[0], 0.0);
    close(cumul[1], 111.19, 1.0);
    close(cumul[2], 222.39, 2.0);
    assert!(cumulative_distances(&[]).is_empty());
}
