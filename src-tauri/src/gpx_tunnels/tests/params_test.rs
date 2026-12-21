//! Tests de lecture des paramètres `Tunnels.*`.

use crate::gpx_tunnels::params::{
    default_tunnel_params, default_tunnel_support, params_from_settings, support_from_settings,
};
use crate::gpx_tunnels::types::{TunnelParams, TunnelSupport};

#[test]
fn defaults_match_the_prototype() {
    let params = default_tunnel_params();
    assert_eq!(params, TunnelParams::default());
    assert_eq!(params.min_length_m, 25.0);

    let support = default_tunnel_support();
    assert!(support.actif);
}

fn default_toml() -> toml::Table {
    toml::from_str(
        r#"
        [Tunnels.Detection]
        minLength = 25

        [Tunnels.Support]
        actif = true
        "#,
    )
    .expect("TOML de défauts")
}

#[test]
fn user_overrides_take_precedence() {
    let overrides: toml::Table = toml::from_str(
        r#"
        [Tunnels.Detection]
        minLength = 40

        [Tunnels.Support]
        actif = false
        "#,
    )
    .expect("TOML de surcharges");

    let (params, support) = (
        params_from_settings(&default_toml(), &overrides),
        support_from_settings(&default_toml(), &overrides),
    );

    assert_eq!(params.min_length_m, 40.0);
    assert!(!support.actif);
}

#[test]
fn unoverridden_values_fall_back_to_the_schema() {
    let defaults: toml::Table = toml::from_str(
        r#"
        [Tunnels.Detection]
        minLength = 30

        [Tunnels.Support]
        actif = false
        "#,
    )
    .expect("TOML partiel");
    let overrides = toml::Table::new();

    let params = params_from_settings(&defaults, &overrides);
    let support = support_from_settings(&defaults, &overrides);

    assert_eq!(params.min_length_m, 30.0);
    assert!(!support.actif);
}

#[test]
fn missing_paths_fall_back_to_defaults() {
    let empty = toml::Table::new();
    let params = params_from_settings(&empty, &empty);
    let support = support_from_settings(&empty, &empty);

    assert_eq!(params, TunnelParams::default());
    assert_eq!(support, TunnelSupport::default());
}

#[test]
fn legacy_tunnel_params_default_to_25_m() {
    let json = r#"{
        "distanceToleranceM": 20.0,
        "angleToleranceDeg": 25.0,
        "bboxMarginM": 500.0,
        "bearingWindowM": 30.0,
        "minRunLength": 2
    }"#;

    let params: TunnelParams =
        serde_json::from_str(json).expect("ancien fichier sans minLengthM");

    assert_eq!(params.min_length_m, 25.0);
}
