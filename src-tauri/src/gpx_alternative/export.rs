//! Publication du **GPX alternatif**.
//!
//! Le GPX est écrit depuis l'état éditable (`alternative.json`) avec l'entête du
//! GPX principal : attributs de `<gpx>`, `<metadata>` et nom de trace, ce
//! dernier suffixé « (alternative) ». Le bloc d'audit de la principale n'est
//! **pas** repris : un marqueur `<extensions><alternative>` mentionne la
//! dérivation. Le fichier est écrit de façon atomique, sans backup `.orig`.
//!
//! Une publication invalide les analyses, les keyframes et les pauses
//! alternatifs : la géométrie change, les fichiers dérivés ne décrivent plus
//! cette trace. Ils sont supprimés avant l'écriture du nouveau GPX.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use regex::Regex;

use crate::gpx_audit::export::{iso_now, xml_escape};
use crate::gpx_audit::pipeline::{read_source_context, write_atomic};
use crate::gpx_audit::types::AuditPoint;
use crate::import_gpx::{
    alternative_dir, build_geojson_feature, compute_file_hash, compute_stats,
    extract_line_coordinates, get_trace_gpx_path, get_traces_path, update_registry,
    AlternativeMeta,
};

use super::state;
use super::types::AlternativeWriteResult;

/// Namespace du marqueur de dérivation (URI d'identification, non résolue).
const GPX_ALTERNATIVE_NS: &str = "http://visugps2.example/gpx/alternative/1";

/// Attributs de repli de la balise `<gpx>` (source sans aucun attribut).
const GPX_HEADER_ATTRS_TAIL: &str = "xmlns=\"http://www.topografix.com/GPX/1/1\"";

const RE_DESC: &str = r"(?is)<desc\b.*?</desc\s*>";
const RE_EXTENSIONS: &str = r"(?is)<extensions\b.*?</extensions\s*>";
const RE_METADATA_OPEN: &str = r"(?i)^(<metadata\b[^>]*>)";
const RE_METADATA_CLOSE: &str = r"(?i)</metadata\s*>";

/// Fichiers dérivés invalidés par une publication.
const STALE_FILES: &[&str] = &[
    "altimetrie.json",
    "tunnels.json",
    "communes.json",
    "multiride.json",
    "keyframes_169.json",
    "keyframes_43.json",
    "pauses.json",
    "labels.json",
];

/// Publie le GPX alternatif depuis l'état persisté.
///
/// Refuse une trace principale non `clean`, une alternative sans état et une
/// alternative sans aucune modification. Après succès, `needs_publish` est faux
/// jusqu'à la prochaine édition.
pub(crate) fn publish(
    mode_dir: &Path,
    trace_id: &str,
) -> Result<AlternativeWriteResult, String> {
    let trace = state::clean_trace(mode_dir, trace_id)?;
    let current = state::load_state(mode_dir, trace_id)
        .ok_or_else(|| "Aucun état alternatif à publier.".to_string())?;
    if current.edits.is_empty() {
        return Err(
            "Aucune modification à publier : la trace alternative serait identique à la trace principale."
                .to_string(),
        );
    }

    let main_gpx = get_trace_gpx_path(mode_dir, trace_id, &trace.filename);
    let source = read_source_context(&main_gpx)?;
    let base_name = source
        .trk_name
        .clone()
        .unwrap_or_else(|| trace.name.clone());
    let trk_name = format!("{} (alternative)", base_name);
    let xml = build_gpx_xml(
        &current.points,
        &trk_name,
        source.attrs.as_deref(),
        source.meta_xml.as_deref(),
        &trace.name,
    )?;

    let gpx_path = state::alt_gpx_path(mode_dir, trace_id);
    if let Some(parent) = gpx_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Création du dossier de la trace alternative ({}): {}",
                parent.display(),
                e
            )
        })?;
    }

    // La géométrie change : les analyses et keyframes alternatifs sont périmés.
    remove_stale_analyses(mode_dir, trace_id)?;

    // Écriture atomique, sans backup `.orig` : l'alternative est un artefact
    // dérivé, pas la source de l'opérateur.
    write_atomic(&gpx_path, xml.as_bytes())?;

    let gpx = read_gpx(&gpx_path)?;
    let (stats, _) = compute_stats(&gpx)?;
    let coords = extract_line_coordinates(&gpx)?;
    let feature = build_geojson_feature(coords, trace_id, &trk_name);
    let geojson = serde_json::to_string_pretty(&feature)
        .map_err(|e| format!("Sérialisation du GeoJSON alternatif : {}", e))?;
    let geojson_path = alternative_dir(mode_dir, trace_id).join("trace.geojson");
    write_atomic(&geojson_path, geojson.as_bytes())?;
    let gpx_hash = compute_file_hash(&gpx_path)?;

    let published_at = iso_now();
    let published_state_hash = state::state_hash(&current.points, &current.edits)?;
    let published_state = state::mark_published(
        mode_dir,
        trace_id,
        &published_at,
        &published_state_hash,
    )?;
    let distance_m = stats.distance_m;

    // La géométrie alternative vient de changer : ses prévisions météo ne
    // décrivent plus le nouveau GPX. Les groupes restent conservés.
    let weather_updated_at =
        crate::weather::file::clear_sources(mode_dir, trace_id, &["alternative"])
            .map_err(|error| {
                eprintln!(
                    "[meteo] invalidation alternative impossible trace={}: {}",
                    trace_id, error
                );
                error
            })
            .ok();

    update_registry(&get_traces_path(mode_dir), |registry| {
        let entry = registry
            .iter_mut()
            .find(|t| t.id == trace_id)
            .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;
        let meta = entry.alternative.get_or_insert_with(AlternativeMeta::default);
        meta.distance_m = distance_m;
        meta.gpx_hash = Some(gpx_hash.clone());
        meta.dplus_m = None;
        meta.published_at = Some(published_at.clone());
        meta.updated_at = published_state.updated_at.clone();
        meta.altimetrie_validated = false;
        meta.altimetrie_climb_count = None;
        meta.altimetrie_validated_climb_count = None;
        meta.tunnels_status = None;
        meta.tunnels_count = None;
        meta.tunnels_validated_count = None;
        meta.communes_status = None;
        meta.multiride_status = None;
        meta.multiride_complete = None;
        if let Some(latest) = weather_updated_at {
            entry.weather_updated_at = latest;
        }
        Ok(())
    })?;

    Ok(AlternativeWriteResult {
        published_at,
        distance_m,
        dplus_m: None,
        needs_publish: false,
    })
}

/// Supprime les analyses et keyframes alternatifs devenus périmés.
fn remove_stale_analyses(mode_dir: &Path, trace_id: &str) -> Result<(), String> {
    let dir = alternative_dir(mode_dir, trace_id);
    for name in STALE_FILES {
        let path = dir.join(name);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Suppression de l'analyse alternative ({}): {}",
                    path.display(),
                    error
                ))
            }
        }
    }
    Ok(())
}

/// Lit le GPX publié (contrôle de validité après écriture).
fn read_gpx(path: &Path) -> Result<gpx::Gpx, String> {
    let file =
        File::open(path).map_err(|e| format!("Ouverture du GPX alternatif ({}): {}", path.display(), e))?;
    gpx::read(BufReader::new(file))
        .map_err(|e| format!("GPX alternatif illisible ({}): {}", path.display(), e))
}

/// Sérialise le document GPX alternatif.
fn build_gpx_xml(
    points: &[AuditPoint],
    trk_name: &str,
    source_attrs: Option<&str>,
    source_meta: Option<&str>,
    main_name: &str,
) -> Result<String, String> {
    let attrs = match source_attrs {
        Some(attrs) if !attrs.is_empty() => attrs.to_string(),
        _ => format!(
            "version=\"1.1\" creator=\"VisuGPS2\" {}",
            GPX_HEADER_ATTRS_TAIL
        ),
    };

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str(&format!("<gpx {}>\n", attrs));
    xml.push_str(&build_metadata(main_name, trk_name, source_meta)?);
    xml.push_str(&format!(
        "  <trk><name>{}</name><trkseg>\n",
        xml_escape(trk_name)
    ));

    for point in points {
        xml.push_str(&format!(
            "    <trkpt lat=\"{:.7}\" lon=\"{:.7}\">",
            point.lat, point.lon
        ));
        if let Some(ele) = point.ele {
            if ele.is_finite() {
                xml.push_str(&format!("<ele>{:.2}</ele>", ele));
            }
        }
        xml.push_str("</trkpt>\n");
    }

    xml.push_str("  </trkseg></trk>\n</gpx>\n");
    Ok(xml)
}

/// Sérialise le `<metadata>` : celui du source (sans `<desc>` ni `<extensions>`)
/// ou un bloc minimal, avec le marqueur de dérivation.
fn build_metadata(
    main_name: &str,
    trk_name: &str,
    source_meta: Option<&str>,
) -> Result<String, String> {
    let desc = format!("Trace alternative dérivée de « {} » avec VisuGPS2", main_name);
    let alternative = format!(
        "  <extensions>\n    <alternative xmlns=\"{}\">\n      <derivedFrom>{}</derivedFrom>\n      <created>{}</created>\n    </alternative>\n  </extensions>\n",
        GPX_ALTERNATIVE_NS,
        xml_escape(main_name),
        iso_now()
    );

    if let Some(meta) = source_meta {
        let stripped = re(RE_DESC)?.replace_all(meta, "").to_string();
        let stripped = re(RE_EXTENSIONS)?.replace_all(&stripped, "").to_string();
        let with_desc = re(RE_METADATA_OPEN)?
            .replace(
                &stripped,
                format!("${{1}}\n    <desc>{}</desc>", xml_escape(&desc)),
            )
            .to_string();
        let with_alternative = re(RE_METADATA_CLOSE)?
            .replace(&with_desc, format!("{}</metadata>", alternative))
            .to_string();
        return Ok(format!("{}\n", with_alternative));
    }

    Ok(format!(
        "  <metadata>\n    <name>{}</name>\n    <desc>{}</desc>\n    <time>{}</time>\n{}  </metadata>\n",
        xml_escape(trk_name),
        xml_escape(&desc),
        iso_now(),
        alternative
    ))
}

/// Compile un motif regex littéral.
fn re(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|e| format!("Motif interne invalide : {}", e))
}
