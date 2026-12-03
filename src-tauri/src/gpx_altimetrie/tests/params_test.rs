//! Tests de lecture des paramètres `Altimetrie.*`.

use crate::gpx_altimetrie::params::{
    altimetrie_params_from_settings, default_altimetrie_params,
};
use crate::gpx_altimetrie::types::AltimetrieParams;

/// Schéma réellement empaqueté dans l'application.
fn packaged_settings() -> toml::Table {
    toml::from_str(include_str!("../../../settings.default.toml"))
        .expect("settings.default.toml invalide")
}

#[test]
fn defaults_match_the_prototype() {
    let params = default_altimetrie_params();
    assert_eq!(params, AltimetrieParams::default());
    assert_eq!(params.pas_echantillonnage, 50.0);
    assert_eq!(params.correction_plateaux, 6);
    assert_eq!(params.fenetre_altitude, 500.0);
    assert_eq!(params.seuil_montee, 0.5);
    assert_eq!(params.ecart_fusion, 250.0);
    assert_eq!(params.longueur_min, 200.0);
    assert!(params.lissage_renforce);
}

/// Les `default` du schéma empaqueté doivent rester alignés sur les constantes
/// compilées : sans ce test, une modification du TOML sans toucher
/// `AltimetrieParams::default()` ferait diverger la génération automatique et le
/// « Recalculer ».
#[test]
fn packaged_defaults_match_compiled_defaults() {
    let params =
        altimetrie_params_from_settings(&packaged_settings(), &toml::Table::new());
    assert_eq!(params, AltimetrieParams::default());
}

#[test]
fn user_overrides_take_precedence() {
    let default_toml: toml::Table = toml::from_str(
        r#"
        [Altimetrie.Preparation.fenetreAntiPic]
        default = 250
        min = 50
        max = 500

        [Altimetrie.Lissage.fenetrePente]
        default = 175
        min = 10
        max = 2000
        "#,
    )
    .expect("TOML de défauts");

    let overrides: toml::Table = toml::from_str(
        r#"
        [Altimetrie.Preparation]
        pasEchantillonnage = 25
        correctionPlateaux = 0
        seuilAntiPic = 0.0

        [Altimetrie.Lissage]
        fenetreAltitude = 750
        lissageRenforce = false

        [Altimetrie.Detection]
        seuilMontee = 1.2
        ecartFusion = 0

        [Altimetrie.Segments]
        longueurMin = 0
        "#,
    )
    .expect("TOML de surcharges");

    let params = altimetrie_params_from_settings(&default_toml, &overrides);

    assert_eq!(params.pas_echantillonnage, 25.0);
    assert_eq!(params.correction_plateaux, 0);
    assert_eq!(params.seuil_anti_pic, 0.0);
    assert_eq!(params.fenetre_altitude, 750.0);
    assert!(!params.lissage_renforce);
    assert_eq!(params.seuil_montee, 1.2);
    assert_eq!(params.ecart_fusion, 0.0);
    assert_eq!(params.longueur_min, 0.0);
    // Valeurs non surchargées : le `default` du schéma fait foi.
    assert_eq!(params.fenetre_anti_pic, 250.0);
    assert_eq!(params.fenetre_pente, 175.0);
    // Absente du schéma : repli sur la constante compilée.
    assert_eq!(params.sigma_gaussien, 75.0);
    assert_eq!(params.fenetre_calcul, 100.0);
}

#[test]
fn missing_paths_fall_back_to_defaults() {
    let default_toml: toml::Table = toml::from_str(
        r#"
        [Altimetrie.Preparation.pasEchantillonnage]
        default = 40
        "#,
    )
    .expect("TOML partiel");
    let overrides = toml::Table::new();

    let params = altimetrie_params_from_settings(&default_toml, &overrides);

    assert_eq!(params.pas_echantillonnage, 40.0);
    assert_eq!(params.correction_plateaux, 6);
    assert_eq!(params.fenetre_altitude, 500.0);
    assert!(params.lissage_renforce);
}

/// Une config éditée à la main hors bornes est recadrée sur le schéma : c'est
/// la parade aux recalculs produisant des analyses aberrantes.
#[test]
fn overrides_are_clamped_to_schema_bounds() {
    let overrides: toml::Table = toml::from_str(
        r#"
        [Altimetrie.Preparation]
        pasEchantillonnage = 1000
        correctionPlateaux = 100

        [Altimetrie.Lissage]
        fenetreAltitude = 9999
        fenetreMediane = 400

        [Altimetrie.Segments]
        longueurMin = -5
        "#,
    )
    .expect("TOML de surcharges hors bornes");

    let params = altimetrie_params_from_settings(&packaged_settings(), &overrides);

    assert_eq!(params.pas_echantillonnage, 200.0);
    assert_eq!(params.correction_plateaux, 20);
    assert_eq!(params.fenetre_altitude, 5000.0);
    assert_eq!(params.fenetre_mediane, 300.0);
    assert_eq!(params.longueur_min, 0.0);
}
