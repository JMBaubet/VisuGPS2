//! Catalogue des **étiquettes SVG** disponibles pour la vue d'édition.
//!
//! Deux sources sont lues en fusion :
//!   - le dossier livré avec l'application, en lecture seule
//!     (`{resource_dir}/etiquettes/`) ;
//!   - le dossier utilisateur, en lecture/écriture
//!     (`{app_data_dir}/../com.jean-marc.baubet.visugps2/etiquettes/`), créé
//!     au premier accès.
//!
//! À **chemin relatif identique**, le fichier utilisateur gagne : il peut
//! surcharger une étiquette livrée sans la supprimer. Les sous-dossiers sont
//! parcourus récursivement ; le frontend s'en sert pour naviguer dans le
//! catalogue.
//!
//! Seules les variantes `*__center.svg` sont listées comme étiquettes du
//! catalogue (les variantes `left`/`right` sont résolues à la demande via
//! `get_etiquette_svg`). Les bases `km-*` y figurent : l'éditeur manuel les
//! filtre, mais le paramétrage des étiquettes de distance doit pouvoir les
//! choisir comme modèle.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::Manager;

/// Nom du dossier d'étiquettes dans les ressources livrées et le dossier
/// utilisateur.
pub(crate) const ETIQUETTES_DIR_NAME: &str = "etiquettes";

/// Identifiant de l'application, utilisé pour construire le dossier utilisateur
/// (l'`app_data_dir()` pointe vers `.../geotag` à cause de l'identifiant de
/// GeoTag, d'où la reconstruction explicite du chemin).
const USER_APP_DIR_NAME: &str = "com.jean-marc.baubet.visugps2";

/// Suffixe des variantes présentées comme étiquettes posables.
const CENTER_SUFFIX: &str = "__center.svg";

/// Orientations acceptées.
const KNOWN_ORIENTATIONS: [&str; 3] = ["center", "left", "right"];

/// Une étiquette du catalogue : sa source (sous-dossier + base) et le SVG de
/// sa variante `center`, utilisé pour l'aperçu de la liste.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EtiquetteEntry {
    /// Sous-dossier relatif (`""` pour la racine).
    pub folder: String,
    /// Nom de fichier sans `__<orientation>.svg` (ex. `start__green__500`).
    pub base: String,
    /// Contenu SVG de la variante `center`.
    pub svg: String,
}

/// Catalogue fusionné : dossiers (navigation) et étiquettes posables.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EtiquettesCatalog {
    /// Tous les sous-dossiers (relatifs, triés), racine vide comprise.
    pub folders: Vec<String>,
    /// Étiquettes `*__center.svg` (hors bases `km*`), triées.
    pub labels: Vec<EtiquetteEntry>,
}

/// Parcourt récursivement `root` et indexe chaque fichier `.svg` par son chemin
/// relatif (séparateurs `/`).
fn collect_svg_files(root: &Path, prefix: &Path, out: &mut BTreeMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.as_os_str().is_empty() {
            PathBuf::from(&name)
        } else {
            prefix.join(&name)
        };
        if path.is_dir() {
            collect_svg_files(&path, &rel, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
        {
            out.insert(rel.to_string_lossy().replace('\\', "/"), path);
        }
    }
}

/// Construit le catalogue fusionné. Le dossier utilisateur est parcouru après
/// le bundle : à clé identique, sa version écrase celle du bundle.
fn collect_catalog_impl(bundle_root: Option<&Path>, user_root: &Path) -> EtiquettesCatalog {
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    if let Some(bundle) = bundle_root {
        collect_svg_files(bundle, Path::new(""), &mut files);
    }
    collect_svg_files(user_root, Path::new(""), &mut files);

    let mut folders: BTreeSet<String> = BTreeSet::new();
    folders.insert(String::new());

    let mut labels: Vec<EtiquetteEntry> = Vec::new();
    for (rel, absolute) in &files {
        let name = rel.rsplit('/').next().unwrap_or(rel.as_str());
        let Some(base) = name.strip_suffix(CENTER_SUFFIX) else {
            continue;
        };
        if base.is_empty() {
            continue;
        }

        let folder = rel
            .rsplit_once('/')
            .map(|(dir, _)| dir.to_string())
            .unwrap_or_default();

        // Enregistre le dossier et tous ses ancêtres pour la navigation.
        let mut acc = String::new();
        for segment in folder.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(segment);
            folders.insert(acc.clone());
        }

        let Ok(svg) = std::fs::read_to_string(absolute) else {
            continue;
        };
        labels.push(EtiquetteEntry {
            folder,
            base: base.to_string(),
            svg,
        });
    }

    labels.sort_by(|a, b| {
        (a.folder.as_str(), a.base.as_str()).cmp(&(b.folder.as_str(), b.base.as_str()))
    });

    EtiquettesCatalog {
        folders: folders.into_iter().collect(),
        labels,
    }
}

/// Refuse un sous-dossier absolu ou contenant un segment de traversée.
fn validate_folder(folder: &str) -> Result<(), String> {
    if folder.is_empty() {
        return Ok(());
    }
    if folder.starts_with('/') || folder.contains('\\') || folder.contains(':') {
        return Err(format!("Sous-dossier d'étiquettes invalide : « {} ».", folder));
    }
    for segment in folder.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(format!("Sous-dossier d'étiquettes invalide : « {} ».", folder));
        }
    }
    Ok(())
}

/// Refuse une base contenant un séparateur ou une tentative de traversée.
fn validate_base(base: &str) -> Result<(), String> {
    if base.is_empty()
        || base.starts_with('.')
        || base.contains('/')
        || base.contains('\\')
        || base.contains(':')
        || base.contains('|')
        || base.contains("..")
    {
        return Err(format!("Nom d'étiquette invalide : « {} ».", base));
    }
    Ok(())
}

/**
 * Valide et découpe une référence de paramétrage `dossier|base`.
 *
 * - chaîne vide = non configuré (`("", "")`) ;
 * - `dossier` peut être vide (racine du catalogue) ;
 * - `base` ne doit pas contenir de séparateur ;
 * - `require_km` impose une base `km-*` (set Distance), et l'interdit sinon.
 */
pub(crate) fn parse_label_reference(
    value: &str,
    require_km: bool,
) -> Result<(String, String), String> {
    if value.is_empty() {
        return Ok((String::new(), String::new()));
    }
    let (folder, base) = value
        .split_once('|')
        .ok_or_else(|| "Format attendu : « dossier|base ».".to_string())?;
    if base.contains('|') {
        return Err("Format attendu : « dossier|base » (un seul séparateur).".to_string());
    }
    validate_folder(folder)?;
    validate_base(base)?;
    if require_km && !base.starts_with("km-") {
        return Err(format!(
            "Le set Distance exige une étiquette « km-… » (reçu : « {} »).",
            base
        ));
    }
    if !require_km && base.starts_with("km-") {
        return Err(format!(
            "Ce set n'accepte pas une étiquette de distance « {} ».",
            base
        ));
    }
    Ok((folder.to_string(), base.to_string()))
}

/**
 * Valide une référence `dossier|base` d'un paramètre de type `label` :
 * format, contrainte `km-*` selon le set, et **existence** de la variante
 * `center` dans le catalogue fusionné.
 */
pub(crate) fn validate_label_reference(
    app: &tauri::AppHandle,
    value: &str,
    require_km: bool,
) -> Result<(), String> {
    let (folder, base) = parse_label_reference(value, require_km)?;
    if base.is_empty() {
        return Ok(());
    }
    let user_root = user_etiquettes_root(app)?;
    let bundle_root = bundle_etiquettes_root(app)?;
    if read_variant(bundle_root.as_deref(), &user_root, &folder, &base, "center").is_none() {
        return Err(format!(
            "Étiquette introuvable : {}/{}__center.svg.",
            folder, base
        ));
    }
    Ok(())
}

/// Chemin candidat d'une variante dans une racine.
fn candidate_path(root: &Path, folder: &str, base: &str, orientation: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for segment in folder.split('/').filter(|s| !s.is_empty()) {
        path.push(segment);
    }
    path.push(format!("{base}__{orientation}.svg"));
    path
}

/// Lit une variante en privilégiant le dossier utilisateur, puis le bundle.
fn read_variant(
    bundle_root: Option<&Path>,
    user_root: &Path,
    folder: &str,
    base: &str,
    orientation: &str,
) -> Option<String> {
    if let Ok(content) = std::fs::read_to_string(candidate_path(user_root, folder, base, orientation))
    {
        return Some(content);
    }
    bundle_root
        .and_then(|root| std::fs::read_to_string(candidate_path(root, folder, base, orientation)).ok())
}

/// Lit le SVG d'une étiquette pour une orientation donnée, avec repli sur la
/// variante `center` si la variante demandée est absente.
fn read_etiquette_svg_impl(
    bundle_root: Option<&Path>,
    user_root: &Path,
    folder: &str,
    base: &str,
    orientation: &str,
) -> Result<String, String> {
    validate_folder(folder)?;
    validate_base(base)?;
    if !KNOWN_ORIENTATIONS.contains(&orientation) {
        return Err(format!("Orientation inconnue : « {} ».", orientation));
    }

    if let Some(svg) = read_variant(bundle_root, user_root, folder, base, orientation) {
        return Ok(svg);
    }
    if orientation != "center" {
        if let Some(svg) = read_variant(bundle_root, user_root, folder, base, "center") {
            return Ok(svg);
        }
    }
    Err(format!(
        "Étiquette introuvable : {}/{}__{}.svg.",
        folder, base, orientation
    ))
}

/// Dossier des étiquettes livrées avec l'application (lecture seule).
///
/// En **développement**, le CLI Tauri peut laisser une copie obsolète des
/// resources dans `target/debug` : on lit alors directement `src-tauri/
/// etiquettes/` pour que les SVG ajoutés au dépôt soient visibles sans
/// nettoyage manuel.
fn bundle_etiquettes_root(app: &tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    if cfg!(debug_assertions) {
        let dev_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(ETIQUETTES_DIR_NAME);
        if dev_root.is_dir() {
            return Ok(Some(dev_root));
        }
    }
    let root = app
        .path()
        .resource_dir()
        .map_err(|e| format!("Dossier ressources introuvable : {}", e))?
        .join(ETIQUETTES_DIR_NAME);
    Ok(root.is_dir().then_some(root))
}

/// Dossier des étiquettes de l'utilisateur (créé au besoin).
fn user_etiquettes_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Dossier app_data introuvable : {}", e))?;
    let parent = app_data_dir
        .parent()
        .ok_or_else(|| "Dossier app_data sans parent".to_string())?;
    let root = parent.join(USER_APP_DIR_NAME).join(ETIQUETTES_DIR_NAME);
    std::fs::create_dir_all(&root).map_err(|e| {
        format!(
            "Création du dossier d'étiquettes utilisateur ({}): {}",
            root.display(),
            e
        )
    })?;
    Ok(root)
}

/// Retourne le catalogue fusionné des étiquettes disponibles.
#[tauri::command]
pub async fn get_etiquettes_catalog(
    app: tauri::AppHandle,
) -> Result<EtiquettesCatalog, String> {
    let bundle_root = bundle_etiquettes_root(&app)?;
    let user_root = user_etiquettes_root(&app)?;
    Ok(collect_catalog_impl(bundle_root.as_deref(), &user_root))
}

/// Retourne le SVG d'une étiquette pour une orientation donnée.
///
/// Repli sur la variante `center` si la variante demandée n'existe pas dans
/// l'une des deux sources.
#[tauri::command]
pub async fn get_etiquette_svg(
    app: tauri::AppHandle,
    folder: String,
    base: String,
    orientation: String,
) -> Result<String, String> {
    let bundle_root = bundle_etiquettes_root(&app)?;
    let user_root = user_etiquettes_root(&app)?;
    read_etiquette_svg_impl(
        bundle_root.as_deref(),
        &user_root,
        &folder,
        &base,
        &orientation,
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Racine temporaire isolée, nettoyée avant le test.
    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vg2_etiquettes_{}_{}",
            std::process::id(),
            label
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("création du dossier temporaire");
        dir
    }

    fn write_svg(root: &Path, rel: &str, body: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("dossier parent");
        }
        std::fs::write(&path, body).expect("écriture SVG");
    }

    #[test]
    fn collects_center_variants_and_folders_including_km() {
        let bundle = temp_root("collect_bundle");
        write_svg(&bundle, "start__green__500__center.svg", "<svg>A</svg>");
        write_svg(&bundle, "cols/col__red__500__center.svg", "<svg>B</svg>");
        write_svg(&bundle, "km-10__blue-grey__500__center.svg", "<svg>KM</svg>");
        write_svg(&bundle, "start__green__500__left.svg", "<svg>L</svg>");

        let user = temp_root("collect_user");
        let catalog = collect_catalog_impl(Some(&bundle), &user);

        assert_eq!(
            catalog.folders,
            vec![String::new(), "cols".to_string()],
            "la racine et les sous-dossiers sont listés"
        );
        assert_eq!(catalog.labels.len(), 3, "les bases km-* sont incluses");
        assert_eq!(catalog.labels[0].base, "km-10__blue-grey__500");
        assert_eq!(catalog.labels[0].folder, "");
        assert_eq!(catalog.labels[1].base, "start__green__500");
        assert_eq!(catalog.labels[1].folder, "");
        assert_eq!(catalog.labels[1].svg, "<svg>A</svg>");
        assert_eq!(catalog.labels[2].base, "col__red__500");
        assert_eq!(catalog.labels[2].folder, "cols");

        std::fs::remove_dir_all(&bundle).ok();
        std::fs::remove_dir_all(&user).ok();
    }

    #[test]
    fn parse_label_reference_enforces_format_and_km_rule() {
        assert_eq!(
            parse_label_reference("", false).expect("vide accepté"),
            (String::new(), String::new())
        );
        assert_eq!(
            parse_label_reference("|start__green__500", false).expect("racine"),
            (String::new(), "start__green__500".to_string())
        );
        assert_eq!(
            parse_label_reference("cols|col__red__500", false).expect("dossier"),
            ("cols".to_string(), "col__red__500".to_string())
        );
        assert!(
            parse_label_reference("|km-10__blue-grey__900", false).is_err(),
            "km-* interdit hors du set Distance"
        );
        assert!(
            parse_label_reference("|start__green__500", true).is_err(),
            "le set Distance exige km-*"
        );
        assert!(
            parse_label_reference("|km-10__blue-grey__900", true).is_ok(),
            "km-* accepté pour le set Distance"
        );
        assert!(
            parse_label_reference("start__green__500", false).is_err(),
            "séparateur manquant"
        );
        assert!(
            parse_label_reference("a|b|c", true).is_err(),
            "séparateur multiple refusé"
        );
        assert!(
            parse_label_reference("../x|start", false).is_err(),
            "traversée refusée"
        );
    }

    #[test]
    fn user_folder_overrides_bundle_at_same_relative_path() {
        let bundle = temp_root("override_bundle");
        write_svg(&bundle, "start__green__500__center.svg", "<svg>BUNDLE</svg>");

        let user = temp_root("override_user");
        write_svg(&user, "start__green__500__center.svg", "<svg>USER</svg>");

        let catalog = collect_catalog_impl(Some(&bundle), &user);
        assert_eq!(catalog.labels.len(), 1);
        assert_eq!(catalog.labels[0].svg, "<svg>USER</svg>");

        std::fs::remove_dir_all(&bundle).ok();
        std::fs::remove_dir_all(&user).ok();
    }

    #[test]
    fn collects_nested_subfolders() {
        let bundle = temp_root("nested_bundle");
        write_svg(&bundle, "a/b/col__red__500__center.svg", "<svg>N</svg>");
        let user = temp_root("nested_user");

        let catalog = collect_catalog_impl(Some(&bundle), &user);
        assert_eq!(
            catalog.folders,
            vec![String::new(), "a".to_string(), "a/b".to_string()]
        );
        assert_eq!(catalog.labels[0].folder, "a/b");

        std::fs::remove_dir_all(&bundle).ok();
        std::fs::remove_dir_all(&user).ok();
    }

    #[test]
    fn read_variant_prefers_user_then_bundle_and_falls_back_to_center() {
        let bundle = temp_root("read_bundle");
        write_svg(&bundle, "start__green__500__center.svg", "<svg>CENTER</svg>");
        write_svg(&bundle, "start__green__500__left.svg", "<svg>BUNDLE-LEFT</svg>");

        let user = temp_root("read_user");
        write_svg(&user, "start__green__500__left.svg", "<svg>USER-LEFT</svg>");

        // Variante demandée présente dans le dossier utilisateur.
        assert_eq!(
            read_etiquette_svg_impl(Some(&bundle), &user, "", "start__green__500", "left")
                .expect("lecture left"),
            "<svg>USER-LEFT</svg>"
        );
        // Variante absente des deux sources → repli sur center du bundle.
        assert_eq!(
            read_etiquette_svg_impl(Some(&bundle), &user, "", "start__green__500", "right")
                .expect("repli center"),
            "<svg>CENTER</svg>"
        );

        std::fs::remove_dir_all(&bundle).ok();
        std::fs::remove_dir_all(&user).ok();
    }

    #[test]
    fn read_rejects_traversal_and_unknown_orientation() {
        let bundle = temp_root("safe_bundle");
        let user = temp_root("safe_user");

        assert!(
            read_etiquette_svg_impl(Some(&bundle), &user, "..", "start", "center").is_err(),
            "dossier .. refusé"
        );
        assert!(
            read_etiquette_svg_impl(Some(&bundle), &user, "a/../b", "start", "center").is_err(),
            "segment .. refusé"
        );
        assert!(
            read_etiquette_svg_impl(Some(&bundle), &user, "", "a/b", "center").is_err(),
            "base contenant un séparateur refusée"
        );
        assert!(
            read_etiquette_svg_impl(Some(&bundle), &user, "", "start", "up").is_err(),
            "orientation inconnue refusée"
        );
        assert!(
            read_etiquette_svg_impl(Some(&bundle), &user, "", "absent", "center").is_err(),
            "étiquette absente → erreur"
        );

        std::fs::remove_dir_all(&bundle).ok();
        std::fs::remove_dir_all(&user).ok();
    }
}
