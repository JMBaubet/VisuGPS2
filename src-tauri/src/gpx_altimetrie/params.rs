//! Lecture des paramètres `Altimetrie.*`.
//!
//! Même découpage que `gpx_multiride::commands` : une fonction Tauri
//! (`read_altimetrie_params`) qui ne panique jamais, et une fonction pure
//! (`altimetrie_params_from_settings`) directement testable.

use std::sync::Arc;

use tokio::sync::RwLock;
use tauri::Manager;

use crate::settings::{get_toml_value_by_path, SettingsState};

use super::types::AltimetrieParams;

/// Lit les paramètres du pipeline (`Altimetrie.*`) avec repli sur les défauts.
///
/// Le verrou est celui de l'état géré par l'application (`tokio::sync::RwLock`).
/// Utiliser `std::sync::RwLock` ferait échouer `try_state` et retomberait
/// silencieusement sur les défauts, en ignorant toutes les surcharges.
/// Ne panique jamais : l'import et la validation d'audit s'appuient dessus, une
/// défaillance du système de paramètres ne doit pas les bloquer.
pub async fn read_altimetrie_params(app: &tauri::AppHandle) -> AltimetrieParams {
    let Some(state) = app.try_state::<Arc<RwLock<SettingsState>>>() else {
        return default_altimetrie_params();
    };
    // Cloner l'Arc évite de garder l'emprunt de `State` pendant l'await.
    let state = state.inner().clone();
    let guard = state.read().await;
    altimetrie_params_from_settings(&guard.default_toml, &guard.user_overrides)
}

/// Valeurs par défaut — miroir de la section `Altimetrie.*` de
/// `settings.default.toml` et des constantes du prototype validé.
pub fn default_altimetrie_params() -> AltimetrieParams {
    AltimetrieParams::default()
}

/// Résout les paramètres depuis les tables TOML : surcharge utilisateur
/// prioritaire, puis `default` du schéma, puis repli compilé.
///
/// Le schéma `settings.default.toml` déclare chaque réglage comme une **table**
/// (`[Altimetrie.Preparation.pasEchantillonnage] default = 50 …`) : la valeur
/// se lit donc au chemin `…default`, jamais au chemin nu. Les valeurs lues sont
/// recadrées sur les bornes `min`/`max` du schéma — une config éditée à la main
/// hors bornes ne peut plus fausser silencieusement l'analyse.
pub fn altimetrie_params_from_settings(
    default_toml: &toml::Table,
    user_overrides: &toml::Table,
) -> AltimetrieParams {
    let fallback = default_altimetrie_params();

    let number = |path: &str, default: f64| -> f64 {
        let value = number_of(schema_scalar(default_toml, user_overrides, path), default);
        clamp_to_schema(default_toml, path, value)
    };

    let boolean = |path: &str, default: bool| -> bool {
        schema_scalar(default_toml, user_overrides, path)
            .and_then(|value| value.as_bool())
            .unwrap_or(default)
    };

    AltimetrieParams {
        pas_echantillonnage: number(
            "Altimetrie.Preparation.pasEchantillonnage",
            fallback.pas_echantillonnage,
        ),
        correction_plateaux: number(
            "Altimetrie.Preparation.correctionPlateaux",
            fallback.correction_plateaux as f64,
        )
        .round() as i32,
        fenetre_anti_pic: number(
            "Altimetrie.Preparation.fenetreAntiPic",
            fallback.fenetre_anti_pic,
        ),
        seuil_anti_pic: number(
            "Altimetrie.Preparation.seuilAntiPic",
            fallback.seuil_anti_pic,
        ),
        fenetre_altitude: number(
            "Altimetrie.Lissage.fenetreAltitude",
            fallback.fenetre_altitude,
        ),
        fenetre_pente: number("Altimetrie.Lissage.fenetrePente", fallback.fenetre_pente),
        sigma_gaussien: number(
            "Altimetrie.Lissage.sigmaGaussien",
            fallback.sigma_gaussien,
        ),
        fenetre_mediane: number(
            "Altimetrie.Lissage.fenetreMediane",
            fallback.fenetre_mediane,
        ),
        lissage_renforce: boolean(
            "Altimetrie.Lissage.lissageRenforce",
            fallback.lissage_renforce,
        ),
        seuil_montee: number("Altimetrie.Detection.seuilMontee", fallback.seuil_montee),
        ecart_fusion: number("Altimetrie.Detection.ecartFusion", fallback.ecart_fusion),
        recherche_extrema: number(
            "Altimetrie.Detection.rechercheExtrema",
            fallback.recherche_extrema,
        ),
        fenetre_calcul: number(
            "Altimetrie.Segments.fenetreCalcul",
            fallback.fenetre_calcul,
        ),
        longueur_min: number("Altimetrie.Segments.longueurMin", fallback.longueur_min),
    }
}

/// Valeur d'un réglage : surcharge utilisateur (scalaire), sinon `default` du
/// schéma.
fn schema_scalar<'a>(
    default_toml: &'a toml::Table,
    user_overrides: &'a toml::Table,
    path: &str,
) -> Option<&'a toml::Value> {
    if let Some(value) = get_toml_value_by_path(user_overrides, path) {
        return Some(value);
    }
    get_toml_value_by_path(default_toml, &format!("{path}.default"))
}

/// Valeur numérique d'un scalaire TOML, ou repli.
fn number_of(value: Option<&toml::Value>, fallback: f64) -> f64 {
    match value {
        Some(toml::Value::Float(v)) => *v,
        Some(toml::Value::Integer(v)) => *v as f64,
        _ => fallback,
    }
}

/// Borne `min`/`max` déclarée par le schéma, si présente.
fn schema_bound(default_toml: &toml::Table, path: &str, bound: &str) -> Option<f64> {
    let bound_path = format!("{path}.{bound}");
    match get_toml_value_by_path(default_toml, &bound_path) {
        Some(toml::Value::Float(v)) => Some(*v),
        Some(toml::Value::Integer(v)) => Some(*v as f64),
        _ => None,
    }
}

/// Recadre une valeur sur les bornes du schéma.
fn clamp_to_schema(default_toml: &toml::Table, path: &str, value: f64) -> f64 {
    let mut result = value;
    if let Some(min) = schema_bound(default_toml, path, "min") {
        if result < min {
            result = min;
        }
    }
    if let Some(max) = schema_bound(default_toml, path, "max") {
        if result > max {
            result = max;
        }
    }
    result
}
