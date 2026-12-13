//! Persistance des **étiquettes** de la vue d'édition caméra.
//!
//! Une étiquette est un panneau SVG posé à une distance donnée du parcours,
//! affiché du `pre_m` avant son ancre au `post_m` après, avec une orientation
//! de queue (`center`, `left`, `right`) et un zoom de rendu. Le frontend
//! produit le JSON complet ; ce module l'écrit tel quel, comme pour les
//! keyframes et les pauses (`serde_json::Value`, aucune validation structurelle
//! côté Rust).
//!
//! Le fichier vit dans le dossier de la source éditée :
//!   - principale : `{mode}/traces/{trace_id}/labels.json` ;
//!   - alternative : `{mode}/traces/{trace_id}/alternative/labels.json`.
//!
//! Il est **indépendant du ratio d'écran** (16:9 / 4:3). L'écriture est
//! atomique (tmp + rename), cohérente avec `save_keyframes` et `save_pauses`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::import_gpx::{get_mode_dir, validate_variant, variant_dir, variant_gpx_path};

/// Nom du fichier d'étiquettes, dans le dossier de la source de trace.
pub(crate) const LABELS_FILE_NAME: &str = "labels.json";

/// Chemin du fichier `labels.json` d'une source de trace.
fn labels_path(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<PathBuf, String> {
    Ok(variant_dir(mode_dir, trace_id, variant)?.join(LABELS_FILE_NAME))
}

/// Les étiquettes d'une alternative n'ont de sens qu'une fois son GPX publié.
/// Même garde que `save_keyframes` et `save_pauses`.
fn ensure_alternative_published(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<(), String> {
    if variant != Some("alternative") {
        return Ok(());
    }
    let gpx_path = variant_gpx_path(mode_dir, trace_id, variant)?;
    if !gpx_path.exists() {
        return Err(format!(
            "GPX alternatif introuvable pour la trace (id={}).",
            trace_id
        ));
    }
    Ok(())
}

/// Écrit le fichier d'étiquettes (écriture atomique tmp + rename).
fn save_labels_impl(
    mode_dir: &Path,
    trace_id: &str,
    labels_json: &Value,
    variant: Option<&str>,
) -> Result<(), String> {
    validate_variant(variant)?;
    ensure_alternative_published(mode_dir, trace_id, variant)?;
    let path = labels_path(mode_dir, trace_id, variant)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Création du dossier des étiquettes ({}): {}",
                parent.display(),
                e
            )
        })?;
    }

    let tmp_path = path.with_extension("json.tmp");
    let content = serde_json::to_string_pretty(labels_json)
        .map_err(|e| format!("Sérialisation étiquettes : {}", e))?;
    std::fs::write(&tmp_path, content)
        .map_err(|e| format!("Écriture du fichier étiquettes temporaire : {}", e))?;
    std::fs::rename(&tmp_path, &path)
        .map_err(|e| format!("Renommage du fichier étiquettes : {}", e))?;

    Ok(())
}

/// Lit le fichier d'étiquettes d'une source (`None` s'il est absent).
fn get_labels_impl(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<Option<Value>, String> {
    validate_variant(variant)?;
    let path = labels_path(mode_dir, trace_id, variant)?;
    if !path.exists() {
        return Ok(None);
    }

    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("Lecture du fichier étiquettes : {}", e))?;
    let value: Value = serde_json::from_str(&content)
        .map_err(|e| format!("Fichier étiquettes invalide : {}", e))?;

    Ok(Some(value))
}

/// Supprime le fichier d'étiquettes d'une source (tolérant si absent).
fn delete_labels_impl(
    mode_dir: &Path,
    trace_id: &str,
    variant: Option<&str>,
) -> Result<(), String> {
    validate_variant(variant)?;
    let path = labels_path(mode_dir, trace_id, variant)?;
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| format!("Suppression du fichier étiquettes : {}", e))?;
    }
    Ok(())
}

/// Sauvegarde les étiquettes d'une source de trace.
///
/// `labels_json` est le `LabelSet` complet sérialisé par le frontend. Pour la
/// variante `alternative`, un GPX publié doit exister.
#[tauri::command]
pub async fn save_labels(
    app: tauri::AppHandle,
    trace_id: String,
    labels_json: Value,
    variant: Option<String>,
) -> Result<(), String> {
    let mode_dir = get_mode_dir(&app)?;
    save_labels_impl(&mode_dir, &trace_id, &labels_json, variant.as_deref())
}

/// Charge les étiquettes persistées d'une source de trace.
///
/// Retourne `Some(Value)` si le fichier existe, `None` sinon. Le frontend est
/// responsable du typage (cast vers `LabelSet`).
#[tauri::command]
pub async fn get_labels(
    app: tauri::AppHandle,
    trace_id: String,
    variant: Option<String>,
) -> Result<Option<Value>, String> {
    let mode_dir = get_mode_dir(&app)?;
    get_labels_impl(&mode_dir, &trace_id, variant.as_deref())
}

/// Supprime le fichier d'étiquettes d'une source de trace (tolérant si absent).
#[tauri::command]
pub async fn delete_labels(
    app: tauri::AppHandle,
    trace_id: String,
    variant: Option<String>,
) -> Result<(), String> {
    let mode_dir = get_mode_dir(&app)?;
    delete_labels_impl(&mode_dir, &trace_id, variant.as_deref())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Dossier de mode temporaire isolé, nettoyé avant le test.
    fn temp_mode_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vg2_labels_{}_{}",
            std::process::id(),
            label
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("création du dossier temporaire");
        dir
    }

    fn sample_labels() -> Value {
        serde_json::json!({
            "trace_id": "trace-1",
            "labels": [
                {
                    "id": "a1b2c3",
                    "distance_from_start_m": 1234.5,
                    "folder": "",
                    "base": "start__green__500",
                    "orientation": "center",
                    "pre_m": 300,
                    "post_m": 300,
                    "zoom_pct": 100
                },
                {
                    "id": "d4e5f6",
                    "distance_from_start_m": 4200.0,
                    "folder": "cols",
                    "base": "col__red__500",
                    "orientation": "left",
                    "pre_m": 500,
                    "post_m": 0,
                    "zoom_pct": 80
                }
            ]
        })
    }

    #[test]
    fn save_then_get_roundtrip_in_trace_dir() {
        let mode = temp_mode_dir("roundtrip");
        let value = sample_labels();

        save_labels_impl(&mode, "trace-1", &value, None).expect("sauvegarde");

        let path = mode.join("traces/trace-1/labels.json");
        assert!(path.exists(), "labels.json doit exister");
        assert!(
            !mode.join("traces/trace-1/labels.json.tmp").exists(),
            "le fichier temporaire doit avoir été renommé"
        );

        let on_disk: Value = serde_json::from_str(
            &std::fs::read_to_string(&path).expect("lecture du fichier"),
        )
        .expect("JSON valide");
        assert_eq!(on_disk, value, "le JSON écrit doit être identique");

        assert_eq!(
            get_labels_impl(&mode, "trace-1", None).expect("lecture"),
            Some(value),
            "get_labels doit relire le même contenu"
        );

        std::fs::remove_dir_all(&mode).ok();
    }

    #[test]
    fn save_writes_in_alternative_subdir() {
        let mode = temp_mode_dir("alternative");
        let alt_dir = mode.join("traces/trace-1/alternative");
        std::fs::create_dir_all(&alt_dir).expect("dossier alternative");
        std::fs::write(alt_dir.join("alternative.gpx"), "<gpx/>").expect("GPX publié");
        let value = sample_labels();

        save_labels_impl(&mode, "trace-1", &value, Some("alternative"))
            .expect("sauvegarde alternative");

        assert!(
            alt_dir.join("labels.json").exists(),
            "le fichier doit vivre dans alternative/"
        );
        assert_eq!(
            get_labels_impl(&mode, "trace-1", Some("alternative")).expect("lecture"),
            Some(value)
        );

        std::fs::remove_dir_all(&mode).ok();
    }

    #[test]
    fn save_alternative_requires_published_gpx() {
        let mode = temp_mode_dir("alt_missing_gpx");
        let value = sample_labels();

        let error = save_labels_impl(&mode, "trace-1", &value, Some("alternative"))
            .expect_err("un GPX publié est requis");
        assert!(
            error.contains("GPX alternatif introuvable"),
            "message inattendu : {error}"
        );

        std::fs::remove_dir_all(&mode).ok();
    }

    #[test]
    fn save_rejects_unknown_variant() {
        let mode = temp_mode_dir("bad_variant");
        let value = sample_labels();

        let error = save_labels_impl(&mode, "trace-1", &value, Some("other"))
            .expect_err("variante inconnue");
        assert!(
            error.contains("Variante de trace inconnue"),
            "message inattendu : {error}"
        );

        std::fs::remove_dir_all(&mode).ok();
    }

    #[test]
    fn delete_is_tolerant_and_removes_file() {
        let mode = temp_mode_dir("delete");
        let value = sample_labels();

        delete_labels_impl(&mode, "trace-1", None).expect("suppression tolérante");
        assert_eq!(
            get_labels_impl(&mode, "trace-1", None).expect("lecture"),
            None
        );

        save_labels_impl(&mode, "trace-1", &value, None).expect("sauvegarde");
        let path = mode.join("traces/trace-1/labels.json");
        assert!(path.exists());

        delete_labels_impl(&mode, "trace-1", None).expect("suppression");
        assert!(!path.exists(), "le fichier doit être supprimé");
        assert_eq!(
            get_labels_impl(&mode, "trace-1", None).expect("lecture"),
            None
        );

        std::fs::remove_dir_all(&mode).ok();
    }
}
