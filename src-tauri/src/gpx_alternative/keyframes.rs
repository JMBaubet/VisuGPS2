//! Héritage des keyframes de la trace principale vers l'alternative.
//!
//! Les keyframes de l'alternative sont une génération indépendante : même sur
//! une partie dont la géométrie est strictement identique, l'algorithme global
//! (frustum) peut placer ses points ailleurs. Ce module mesure d'abord les
//! portions **communes** en coordonnées, puis recopie sur l'alternative, hors
//! zones de raccord, les keyframes de la principale — caméra et verrou de
//! validation compris — aux distances cumulées de l'alternative.
//!
//! Autour de chaque séparation/jonction, une **zone de raccord** conserve les
//! keyframes propres à l'alternative, non verrouillés : la caméra de la
//! principale y a été pensée pour une autre suite. Les keyframes propres
//! remplacés sont conservés dans `displacedKeyframes`, de sorte qu'un
//! changement de distance de raccord reste réversible.
//!
//! Sur une partie commune, **la principale fait foi** : un verrou posé
//! localement sur un keyframe propre est remplacé par le keyframe et le verrou
//! de la principale. Seul un **détachement explicite** (`localOverride`) survit
//! à la synchronisation et n'est plus jamais réécrit.

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;
use serde_json::{json, Value};

use crate::gpx_audit::pipeline::{load_gpx_points, write_atomic};
use crate::import_gpx::{variant_gpx_path, variant_keyframes_path};

use super::identity::{distances_2d, interpolate_at_km};
use super::sync::nearest_km_after;

/// Tolérance d'identité d'un point commun, en mètres (même valeur que
/// `shared.rs` pour les montées et tunnels).
const COMMON_TOLERANCE_M: f64 = 1.0;

/// Pas d'échantillonnage d'un segment de keyframe lors de son appariement.
const SAMPLE_STEP_M: f64 = 25.0;

/// Tolérance sur la longueur d'un segment projeté (mètre absolu et relatif).
const LENGTH_TOLERANCE_M: f64 = 2.0;
const LENGTH_TOLERANCE_RATIO: f64 = 0.002;

/// Écart sous lequel deux plages ou deux positions sont considérées
/// confondues, en mètres.
const CONTIGUITY_M: f64 = 0.5;

/// Millisecondes par mètre du format de keyframes (`MS_PER_METER` frontend).
const MS_PER_METER: f64 = 4.0;

/// Précision des valeurs écrites pour un keyframe hérité : au millimètre pour
/// les distances, au centimètre pour les coordonnées et l'altitude. La
/// reprojection peut varier de quelques 1e-12 m d'une exécution à l'autre ;
/// figer la précision rend le fichier **idempotent** et reste très au-dessous
/// de la précision utile (le GPX publie 7 décimales et 2 décimales d'altitude).
const STORED_DISTANCE_DECIMALS: i32 = 3;
const STORED_COORD_DECIMALS: i32 = 7;
const STORED_ALTITUDE_DECIMALS: i32 = 2;

/// Ratios persistés de l'édition caméra, dans l'ordre de lecture.
pub(crate) const ASPECTS: [&str; 2] = ["16:9", "4:3"];

/// Plage commune entre les deux traces.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeRange {
    /// Début de la plage sur l'axe de la principale (m).
    pub main_start_m: f64,
    /// Fin de la plage sur l'axe de la principale (m).
    pub main_end_m: f64,
    /// Début correspondant sur l'axe de l'alternative (m).
    pub alt_start_m: f64,
    /// Fin correspondante sur l'axe de l'alternative (m).
    pub alt_end_m: f64,
}

/// Cartographie d'un ratio d'écran.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeAspectMapping {
    /// Ratio concerné (`16:9` / `4:3`).
    pub aspect: String,
    /// Vrai quand les deux GPX et les deux fichiers de keyframes existent.
    pub available: bool,
    /// Nombre de keyframes de la principale.
    pub main_keyframes: usize,
    /// Nombre de keyframes de l'alternative.
    pub alt_keyframes: usize,
    /// Plages de géométrie commune.
    pub common_ranges: Vec<KeyframeRange>,
    /// Plages réellement candidates à l'héritage (hors zones de raccord).
    pub retained_ranges: Vec<KeyframeRange>,
}

/// Cartographie des deux ratios d'une trace.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeMappingReport {
    /// Distance de raccord appliquée de part et d'autre des divergences (m).
    pub raccord_m: u32,
    /// Cartographie par ratio.
    pub aspects: Vec<KeyframeAspectMapping>,
}

/// Résultat de la synchronisation d'un ratio.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeAspectSyncReport {
    /// Ratio concerné (`16:9` / `4:3`).
    pub aspect: String,
    /// Vrai quand les deux sources étaient exploitables.
    pub available: bool,
    /// Vrai quand le fichier alternatif a été modifié.
    pub changed: bool,
    /// Nombre de keyframes hérités écrits.
    pub inherited_keyframes: u32,
    /// Nombre de verrous hérités.
    pub inherited_locks: u32,
    /// Nombre de keyframes propres mis de côté dans les plages héritées.
    pub displaced_keyframes: u32,
}

/// Résultat de la synchronisation des deux ratios.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeSyncReport {
    /// Distance de raccord appliquée (m).
    pub raccord_m: u32,
    /// Un vrai quand au moins un ratio a été réécrit.
    pub changed: bool,
    /// Rapport par ratio.
    pub aspects: Vec<KeyframeAspectSyncReport>,
}

/// Axe d'une trace : coordonnées, altitudes et distances cumulées 2D.
pub(crate) struct KeyframeAxis {
    pub(crate) coords: Vec<(f64, f64)>,
    pub(crate) distances: Vec<f64>,
    altitudes: Vec<Option<f64>>,
}

impl KeyframeAxis {
    #[cfg(test)]
    pub(crate) fn from_coords(coords: Vec<(f64, f64)>) -> Self {
        let altitudes = vec![None; coords.len()];
        let distances = distances_2d(&coords);
        Self {
            coords,
            distances,
            altitudes,
        }
    }

    fn from_points(points: &[crate::gpx_audit::types::AuditPoint]) -> Self {
        let coords: Vec<(f64, f64)> = points.iter().map(|point| (point.lat, point.lon)).collect();
        let altitudes = points.iter().map(|point| point.ele).collect();
        let distances = distances_2d(&coords);
        Self {
            coords,
            distances,
            altitudes,
        }
    }

    /// Distance totale de l'axe (m).
    fn total_m(&self) -> f64 {
        self.distances.last().copied().unwrap_or(0.0)
    }

    /// Coordonnée interpolée à une distance donnée (m).
    fn point_at_m(&self, distance_m: f64) -> Option<(f64, f64)> {
        interpolate_at_km(&self.coords, &self.distances, distance_m / 1000.0)
    }

    /// Altitude interpolée à une distance donnée (m), quand les deux bornes en
    /// portent une.
    fn altitude_at_m(&self, distance_m: f64) -> Option<f64> {
        interpolate_optional(&self.distances, &self.altitudes, distance_m)
    }
}

/// Interpole une valeur optionnelle le long de l'axe, comme
/// `interpolate_at_km` le fait pour les coordonnées.
fn interpolate_optional(
    distances: &[f64],
    values: &[Option<f64>],
    target_m: f64,
) -> Option<f64> {
    if distances.len() != values.len() || distances.len() < 2 || !target_m.is_finite() {
        return None;
    }
    if target_m <= 0.0 {
        return values[0];
    }
    let total = *distances.last()?;
    if target_m >= total {
        return *values.last()?;
    }
    let mut low = 0usize;
    let mut high = distances.len() - 1;
    while high - low > 1 {
        let middle = (low + high) / 2;
        if distances[middle] <= target_m {
            low = middle;
        } else {
            high = middle;
        }
    }
    let span = distances[high] - distances[low];
    let ratio = if span <= f64::EPSILON {
        0.0
    } else {
        (target_m - distances[low]) / span
    };
    match (values[low], values[high]) {
        (Some(start), Some(end)) => Some(start + (end - start) * ratio),
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    }
}

/// Cartographie les deux ratios d'une trace. Tolérante : une source absente
/// donne un ratio `available = false`, sans erreur.
pub(crate) fn mapping_report(
    mode_dir: &Path,
    trace_id: &str,
    raccord_m: u32,
) -> Result<KeyframeMappingReport, String> {
    Ok(KeyframeMappingReport {
        raccord_m,
        aspects: ASPECTS
            .iter()
            .map(|aspect| {
                let mapping = match load_context(mode_dir, trace_id, aspect, raccord_m) {
                    Some(context) => KeyframeAspectMapping {
                        aspect: aspect.to_string(),
                        available: true,
                        main_keyframes: context.main_keyframe_distances.len(),
                        alt_keyframes: context.alt_keyframe_distances.len(),
                        common_ranges: context.common_ranges.clone(),
                        retained_ranges: context.retained_ranges.clone(),
                    },
                    None => KeyframeAspectMapping {
                        aspect: aspect.to_string(),
                        ..Default::default()
                    },
                };
                mapping
            })
            .collect(),
    })
}

/// Synchronise les deux ratios : recopie les keyframes validés de la
/// principale hors zones de raccord.
pub(crate) fn sync_keyframes(
    mode_dir: &Path,
    trace_id: &str,
    raccord_m: u32,
) -> Result<KeyframeSyncReport, String> {
    let mut report = KeyframeSyncReport {
        raccord_m,
        changed: false,
        aspects: Vec::with_capacity(ASPECTS.len()),
    };
    for aspect in ASPECTS {
        let aspect_report = sync_aspect(mode_dir, trace_id, aspect, raccord_m)?;
        report.changed |= aspect_report.changed;
        report.aspects.push(aspect_report);
    }
    Ok(report)
}

/// Contexte chargé d'un ratio : axes, keyframes et plages retenues.
struct AspectContext {
    main_axis: KeyframeAxis,
    alt_axis: KeyframeAxis,
    main_keyframe_distances: Vec<f64>,
    alt_keyframe_distances: Vec<f64>,
    main_keyframes: Value,
    alt_keyframes: Value,
    alt_keyframe_path: std::path::PathBuf,
    common_ranges: Vec<KeyframeRange>,
    retained_ranges: Vec<KeyframeRange>,
}

/// Charge tout ce qu'il faut pour un ratio, ou `None` si une source manque.
fn load_context(
    mode_dir: &Path,
    trace_id: &str,
    aspect: &str,
    raccord_m: u32,
) -> Option<AspectContext> {
    let main_gpx = variant_gpx_path(mode_dir, trace_id, None).ok()?;
    let alt_gpx = variant_gpx_path(mode_dir, trace_id, Some("alternative")).ok()?;
    let main_keyframe_path = variant_keyframes_path(mode_dir, trace_id, aspect, None).ok()?;
    let alt_keyframe_path =
        variant_keyframes_path(mode_dir, trace_id, aspect, Some("alternative")).ok()?;

    if !main_gpx.exists() || !alt_gpx.exists() {
        return None;
    }
    let main_axis = load_axis(&main_gpx)?;
    let alt_axis = load_axis(&alt_gpx)?;
    let main_keyframes = read_value(&main_keyframe_path)?;
    let alt_keyframes = read_value(&alt_keyframe_path)?;
    let main_keyframe_distances = keyframe_distances(&main_keyframes)?;
    let alt_keyframe_distances = keyframe_distances(&alt_keyframes)?;
    if alt_keyframe_distances.len() < 2 {
        return None;
    }

    let common_ranges = common_ranges(&main_axis, &alt_axis, &main_keyframe_distances);
    let retained_ranges =
        retain_ranges(&common_ranges, alt_axis.total_m(), f64::from(raccord_m));

    Some(AspectContext {
        main_axis,
        alt_axis,
        main_keyframe_distances,
        alt_keyframe_distances,
        main_keyframes,
        alt_keyframes,
        alt_keyframe_path,
        common_ranges,
        retained_ranges,
    })
}

/// Synchronise un ratio et réécrit son fichier si nécessaire.
fn sync_aspect(
    mode_dir: &Path,
    trace_id: &str,
    aspect: &str,
    raccord_m: u32,
) -> Result<KeyframeAspectSyncReport, String> {
    let Some(context) = load_context(mode_dir, trace_id, aspect, raccord_m) else {
        return Ok(KeyframeAspectSyncReport {
            aspect: aspect.to_string(),
            ..Default::default()
        });
    };

    let mut report = KeyframeAspectSyncReport {
        aspect: aspect.to_string(),
        available: true,
        ..Default::default()
    };

    let old_root = context.alt_keyframes.clone();
    let new_root = build_inherited_root(&context, raccord_m, &mut report);

    if new_root != old_root {
        let content = serde_json::to_string_pretty(&new_root)
            .map_err(|error| format!("Sérialisation des keyframes : {error}"))?;
        write_atomic(&context.alt_keyframe_path, content.as_bytes())?;
        report.changed = true;
    }
    Ok(report)
}

/// Construit le fichier alternatif hybride (propres + hérités).
fn build_inherited_root(
    context: &AspectContext,
    raccord_m: u32,
    report: &mut KeyframeAspectSyncReport,
) -> Value {
    let mut root = context.alt_keyframes.clone();

    // 1. Reconstitue le pool des keyframes propres : les actifs non hérités et
    //    les keyframes mis de côté par une synchronisation précédente.
    let mut own_pool: Vec<Value> = Vec::new();
    if let Some(active) = root.get("keyframes").and_then(Value::as_array) {
        for keyframe in active {
            if !is_inherited(keyframe) {
                own_pool.push(clean_own_keyframe(keyframe.clone()));
            }
        }
    }
    if let Some(displaced) = root.get("displacedKeyframes").and_then(Value::as_array) {
        for keyframe in displaced {
            own_pool.push(clean_own_keyframe(keyframe.clone()));
        }
    }

    // 2. Les keyframes propres situés dans une plage héritée sont mis de côté.
    //    Seul un détachement explicite (`localOverride`) survit : sur une
    //    partie commune, la principale fait foi. Un verrou posé localement sur
    //    l'alternative est donc remplacé par le keyframe et le verrou de la
    //    principale.
    let mut displaced: Vec<Value> = Vec::new();
    let mut active_own: Vec<Value> = Vec::new();
    for keyframe in own_pool {
        let distance = keyframe_distance(&keyframe);
        let in_retained = distance.is_some_and(|distance| {
            context
                .retained_ranges
                .iter()
                .any(|range| in_range(range, distance, true))
        });
        if in_retained && !is_local_override(&keyframe) {
            displaced.push(keyframe);
        } else {
            active_own.push(keyframe);
        }
    }
    displaced.sort_by(|a, b| distance_order(a, b));
    active_own.sort_by(|a, b| distance_order(a, b));

    // 3. Recopie les keyframes de la principale aux extrémités des segments
    //    retenus, en respectant les trous créés par les keyframes protégés.
    let mut inherited: Vec<Value> = Vec::new();
    let mut inherited_locks = 0u32;
    let main_keyframes = context
        .main_keyframes
        .get("keyframes")
        .and_then(Value::as_array);

    if let Some(main_keyframes) = main_keyframes {
        let active_distances: Vec<f64> = active_own
            .iter()
            .filter_map(keyframe_distance)
            .collect();
        let protected_distances: Vec<f64> = active_own
            .iter()
            .filter(|keyframe| is_local_override(keyframe))
            .filter_map(keyframe_distance)
            .filter(|distance| {
                context
                    .retained_ranges
                    .iter()
                    .any(|range| in_range(range, *distance, true))
            })
            .collect();

        for range in &context.retained_ranges {
            let barriers =
                override_barriers(range, &protected_distances, &active_distances);

            // Sélectionne les keyframes principaux dans la plage retenue.
            // Le point projeté est celui de l'axe principal **à la distance du
            // keyframe** : le traceur stocké peut être hors trace (keyframes
            // ajoutés au milieu d'un long segment, interpolés en corde) et ne
            // doit pas empêcher l'héritage.
            let mut selected: Vec<(usize, f64)> = Vec::new();
            let mut previous_main_m: Option<f64> = None;
            let mut previous_alt_km: Option<f64> = None;
            for (index, distance) in context.main_keyframe_distances.iter().enumerate() {
                if *distance < range.main_start_m - CONTIGUITY_M
                    || *distance > range.main_end_m + CONTIGUITY_M
                {
                    continue;
                }
                let Some(coordinate) = context.main_axis.point_at_m(*distance) else {
                    continue;
                };
                let (preferred_km, min_alt_km) = match (previous_alt_km, previous_main_m) {
                    (Some(alt_km), Some(main_m)) => {
                        let expected = alt_km + (*distance - main_m) / 1000.0;
                        (Some(expected), expected - 0.002)
                    }
                    _ => (None, range.alt_start_m / 1000.0 - 0.0005),
                };
                let Some((km, projection_distance)) = nearest_km_after(
                    &context.alt_axis.coords,
                    &context.alt_axis.distances,
                    coordinate,
                    preferred_km,
                    min_alt_km,
                ) else {
                    continue;
                };
                if projection_distance > COMMON_TOLERANCE_M {
                    continue;
                }
                let alt_distance = km * 1000.0;
                if alt_distance < range.alt_start_m - CONTIGUITY_M
                    || alt_distance > range.alt_end_m + CONTIGUITY_M
                {
                    continue;
                }
                if barriers
                    .iter()
                    .any(|(start, end)| alt_distance >= *start - CONTIGUITY_M && alt_distance <= *end + CONTIGUITY_M)
                {
                    continue;
                }
                if active_distances
                    .iter()
                    .any(|own| (own - alt_distance).abs() < CONTIGUITY_M)
                {
                    continue;
                }
                previous_main_m = Some(*distance);
                previous_alt_km = Some(km);
                selected.push((index, alt_distance));
            }

            let selected_indices: HashSet<usize> =
                selected.iter().map(|(index, _)| *index).collect();

            for (index, alt_distance) in selected {
                let Some(main_keyframe) = main_keyframes.get(index) else {
                    continue;
                };
                let Some(main_distance) = keyframe_distance(main_keyframe) else {
                    continue;
                };
                let mut keyframe = main_keyframe.clone();
                let Some(object) = keyframe.as_object_mut() else {
                    continue;
                };
                object.remove("marks");
                object.remove("inherited");
                object.remove("localOverride");
                object.remove("inheritedFromDistance");
                let stored_distance = round_to(alt_distance, STORED_DISTANCE_DECIMALS);
                object.insert(
                    "distance_from_start_m".to_string(),
                    json!(stored_distance),
                );
                object.insert(
                    "time_ms".to_string(),
                    json!(round_to(stored_distance * MS_PER_METER, STORED_DISTANCE_DECIMALS)),
                );

                if let Some(traceur) = object.get_mut("traceur").and_then(Value::as_object_mut) {
                    if let Some((lat, lon)) = context.alt_axis.point_at_m(alt_distance) {
                        traceur.insert(
                            "lat".to_string(),
                            json!(round_to(lat, STORED_COORD_DECIMALS)),
                        );
                        traceur.insert(
                            "lng".to_string(),
                            json!(round_to(lon, STORED_COORD_DECIMALS)),
                        );
                    }
                    if let Some(altitude) = context.alt_axis.altitude_at_m(alt_distance) {
                        traceur.insert(
                            "altitude".to_string(),
                            json!(round_to(altitude, STORED_ALTITUDE_DECIMALS)),
                        );
                    }
                }

                let locked = main_keyframe
                    .get("locked")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    && selected_indices.contains(&(index + 1));
                if locked {
                    object.insert("locked".to_string(), json!(true));
                    inherited_locks += 1;
                } else {
                    object.remove("locked");
                }
                object.insert("inherited".to_string(), json!(true));
                object.insert("inheritedFromDistance".to_string(), json!(main_distance));
                inherited.push(keyframe);
            }
        }
    }

    report.inherited_keyframes = inherited.len() as u32;
    report.inherited_locks = inherited_locks;
    report.displaced_keyframes = displaced.len() as u32;

    // 4. Fusionne les propres actifs et les hérités, triés et dédoublonnés.
    let mut keyframes = active_own;
    keyframes.extend(inherited);
    keyframes.sort_by(|a, b| distance_order(a, b));
    let mut deduplicated: Vec<Value> = Vec::new();
    for keyframe in keyframes {
        if let Some(last) = deduplicated.last_mut() {
            if let (Some(last_distance), Some(distance)) =
                (keyframe_distance(last), keyframe_distance(&keyframe))
            {
                if (last_distance - distance).abs() < CONTIGUITY_M {
                    // Un keyframe propre prime sur un hérité à la même place.
                    if is_inherited(last) && !is_inherited(&keyframe) {
                        *last = keyframe;
                    }
                    continue;
                }
            }
        }
        deduplicated.push(keyframe);
    }

    // 5. Racine : totaux recalculés sur l'axe alternatif, provenance conservée.
    let total_m = context.alt_axis.total_m();
    if let Some(object) = root.as_object_mut() {
        object.insert("keyframes".to_string(), Value::Array(deduplicated));
        object.insert(
            "displacedKeyframes".to_string(),
            Value::Array(displaced),
        );
        object.insert("total_distance_m".to_string(), json!(total_m));
        object.insert(
            "total_duration_ms".to_string(),
            json!(total_m * MS_PER_METER),
        );
        object.insert("inheritanceRaccordM".to_string(), json!(raccord_m));
    }
    root
}

/// Zones interdites à la copie autour d'un keyframe **détaché** localement :
/// le segment de l'opérateur va jusqu'au keyframe actif suivant (ou à la fin de
/// la plage).
fn override_barriers(
    range: &KeyframeRange,
    override_distances: &[f64],
    active_own_distances: &[f64],
) -> Vec<(f64, f64)> {
    let mut barriers = Vec::new();
    for override_distance in override_distances {
        if *override_distance > range.alt_end_m + CONTIGUITY_M {
            continue;
        }
        let next_own = active_own_distances
            .iter()
            .copied()
            .filter(|distance| *distance > override_distance + CONTIGUITY_M)
            .min_by(|a, b| a.total_cmp(b));
        let end = next_own
            .map(|distance| distance.min(range.alt_end_m))
            .unwrap_or(range.alt_end_m);
        if end > *override_distance {
            barriers.push((*override_distance, end));
        }
    }
    barriers
}

/// Arrondit une valeur à un nombre de décimales fixé (les valeurs non finies
/// sont laissées intactes).
fn round_to(value: f64, decimals: i32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let factor = 10f64.powi(decimals);
    (value * factor).round() / factor
}

/// Lit un fichier JSON. `None` si absent ou illisible.
fn read_value(path: &Path) -> Option<Value> {
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

/// Distances cumulées d'un fichier de keyframes. `None` si la forme est
/// inexploitable.
fn keyframe_distances(root: &Value) -> Option<Vec<f64>> {
    let keyframes = root.get("keyframes")?.as_array()?;
    let mut distances = Vec::with_capacity(keyframes.len());
    for keyframe in keyframes {
        distances.push(keyframe_distance(keyframe)?);
    }
    if distances.len() < 2 || distances.windows(2).any(|pair| pair[1] < pair[0]) {
        return None;
    }
    Some(distances)
}

/// Distance cumulée d'un keyframe.
fn keyframe_distance(keyframe: &Value) -> Option<f64> {
    keyframe.get("distance_from_start_m")?.as_f64()
}

/// Ordre de tri par distance (les keyframes sans distance en fin).
fn distance_order(a: &Value, b: &Value) -> std::cmp::Ordering {
    let left = keyframe_distance(a).unwrap_or(f64::MAX);
    let right = keyframe_distance(b).unwrap_or(f64::MAX);
    left.total_cmp(&right)
}

fn is_inherited(keyframe: &Value) -> bool {
    keyframe
        .get("inherited")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn is_local_override(keyframe: &Value) -> bool {
    keyframe
        .get("localOverride")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Un keyframe propre réintégré au pool ne conserve pas de provenance
/// d'héritage.
fn clean_own_keyframe(mut keyframe: Value) -> Value {
    let local_override = is_local_override(&keyframe);
    if let Some(object) = keyframe.as_object_mut() {
        object.remove("inherited");
        object.remove("inheritedFromDistance");
        if !local_override {
            object.remove("localOverride");
        }
    }
    keyframe
}

/// Vrai quand `distance` est dans la plage, avec une tolérance optionnelle.
fn in_range(range: &KeyframeRange, distance: f64, tolerance: bool) -> bool {
    let epsilon = if tolerance { CONTIGUITY_M } else { 0.0 };
    distance >= range.alt_start_m - epsilon && distance <= range.alt_end_m + epsilon
}

/// Charge un GPX en axe. `None` si absent ou illisible.
fn load_axis(gpx_path: &Path) -> Option<KeyframeAxis> {
    if !gpx_path.exists() {
        return None;
    }
    let points = load_gpx_points(gpx_path).ok()?;
    if points.len() < 2 {
        return None;
    }
    Some(KeyframeAxis::from_points(&points))
}

/// Plages communes, fusionnées quand elles se suivent sur les deux axes.
///
/// Un segment de keyframe principal peut n'être **qu'en partie** commun (le
/// dernier segment avant une divergence) : on conserve alors son préfixe
/// commun, jusqu'au dernier point retrouvé, plutôt que de rejeter le segment
/// entier. Les keyframes situés avant la divergence restent ainsi héritables.
pub(crate) fn common_ranges(
    main: &KeyframeAxis,
    alt: &KeyframeAxis,
    main_keyframe_distances: &[f64],
) -> Vec<KeyframeRange> {
    let mut ranges: Vec<KeyframeRange> = Vec::new();
    let mut last_alt_km: Option<f64> = None;
    let mut previous_common = false;

    let main_total = main.total_m();
    for pair in main_keyframe_distances.windows(2) {
        let start_m = pair[0].clamp(0.0, main_total);
        let end_m = pair[1].clamp(0.0, main_total);
        if end_m - start_m < CONTIGUITY_M {
            previous_common = false;
            continue;
        }

        match map_segment(main, alt, start_m, end_m, last_alt_km, previous_common) {
            Some(mapping) => {
                let non_empty = mapping.main_end_m - start_m >= CONTIGUITY_M;
                if non_empty {
                    if let Some(last) = ranges.last_mut() {
                        if (last.main_end_m - start_m).abs() <= CONTIGUITY_M
                            && (last.alt_end_m - mapping.alt_start_m).abs() <= CONTIGUITY_M
                        {
                            last.main_end_m = mapping.main_end_m;
                            last.alt_end_m = mapping.alt_end_m;
                            last_alt_km = Some(mapping.alt_end_m / 1000.0);
                            previous_common = mapping.complete;
                            continue;
                        }
                    }
                    ranges.push(KeyframeRange {
                        main_start_m: start_m,
                        main_end_m: mapping.main_end_m,
                        alt_start_m: mapping.alt_start_m,
                        alt_end_m: mapping.alt_end_m,
                    });
                }
                last_alt_km = Some(mapping.alt_end_m / 1000.0);
                previous_common = mapping.complete;
            }
            None => previous_common = false,
        }
    }
    ranges
}

/// Correspondance d'un segment de keyframe principal sur l'axe alternatif.
struct SegmentMapping {
    alt_start_m: f64,
    alt_end_m: f64,
    /// Extrémité de la partie commune sur l'axe principal (le segment entier
    /// quand `complete` est vrai).
    main_end_m: f64,
    /// Vrai quand tout le segment est commun.
    complete: bool,
}

/// Projette un segment de keyframe principal sur l'axe alternatif.
///
/// Le **préfixe** commun est conservé si le segment cesse d'être commun en
/// cours de route (divergence) ; `None` seulement si le premier point n'est
/// pas retrouvé.
fn map_segment(
    main: &KeyframeAxis,
    alt: &KeyframeAxis,
    start_m: f64,
    end_m: f64,
    min_alt_km: Option<f64>,
    contiguous: bool,
) -> Option<SegmentMapping> {
    let samples = sample_segment(main, start_m, end_m);
    if samples.len() < 2 {
        return None;
    }

    let mut first_alt_m: Option<f64> = None;
    let mut last_alt_m = 0.0;
    let mut last_main_m = start_m;
    let mut progress_km = min_alt_km;
    let mut previous_main_m = start_m;
    let mut previous_alt_km: Option<f64> = None;
    let mut complete = true;

    for (index, (main_m, coordinate)) in samples.iter().enumerate() {
        // La projection suit le **pas local** attendu : plusieurs points
        // peuvent partager la même coordonnée (arrêt, gigue GPS) ; sans cette
        // contrainte, la première occurrence serait retenue, en arrière de la
        // progression réelle. Une tolérance de 2 m absorbe les écarts de
        // densité entre les deux GPX.
        let (preferred_km, min_km) = if index == 0 {
            match progress_km {
                Some(km) if contiguous => (Some(km), km - 0.0005),
                Some(km) => (None, km - 0.0005),
                None => (None, 0.0),
            }
        } else {
            let expected = previous_alt_km.unwrap_or(0.0)
                + (main_m - previous_main_m) / 1000.0;
            (Some(expected), expected - 0.002)
        };

        let projected = nearest_km_after(
            &alt.coords,
            &alt.distances,
            *coordinate,
            preferred_km,
            min_km,
        );
        let Some((km, distance)) = projected else {
            if index == 0 {
                return None;
            }
            complete = false;
            break;
        };
        if distance > COMMON_TOLERANCE_M {
            if index == 0 {
                return None;
            }
            complete = false;
            break;
        }
        let distance_m = km * 1000.0;
        if index == 0 {
            first_alt_m = Some(distance_m);
        }
        last_alt_m = distance_m;
        last_main_m = *main_m;
        previous_main_m = *main_m;
        previous_alt_km = Some(km);
        progress_km = Some(km);
    }

    let alt_start_m = first_alt_m?;
    let main_end_m = if complete { end_m } else { last_main_m };
    if complete {
        let main_length = end_m - start_m;
        let alt_length = last_alt_m - alt_start_m;
        let tolerance = LENGTH_TOLERANCE_M.max(main_length * LENGTH_TOLERANCE_RATIO);
        if alt_length < 0.0 || (alt_length - main_length).abs() > tolerance {
            return None;
        }
    }
    Some(SegmentMapping {
        alt_start_m,
        alt_end_m: last_alt_m,
        main_end_m,
        complete,
    })
}

/// Échantillonne un segment principal (extrémités comprises), avec la
/// distance cumulée de chaque échantillon.
fn sample_segment(axis: &KeyframeAxis, start_m: f64, end_m: f64) -> Vec<(f64, (f64, f64))> {
    let length = end_m - start_m;
    if length <= 0.0 {
        return Vec::new();
    }
    let steps = (length / SAMPLE_STEP_M).ceil().max(1.0) as usize;
    let mut samples = Vec::with_capacity(steps + 1);
    for index in 0..=steps {
        let distance_m = start_m + length * (index as f64 / steps as f64);
        if let Some(coordinate) = axis.point_at_m(distance_m) {
            if samples.last().map(|(_, previous)| previous) != Some(&coordinate) {
                samples.push((distance_m, coordinate));
            }
        }
    }
    samples
}

/// Retire la zone de raccord aux **extrémités intérieures** de chaque plage
/// commune. Les extrémités de la trace elle-même ne sont pas rognées.
pub(crate) fn retain_ranges(
    common: &[KeyframeRange],
    alt_total_m: f64,
    raccord_m: f64,
) -> Vec<KeyframeRange> {
    let mut retained = Vec::new();
    for range in common {
        let start_is_boundary = range.alt_start_m > CONTIGUITY_M;
        let end_is_boundary = range.alt_end_m < alt_total_m - CONTIGUITY_M;
        let start_alt = if start_is_boundary {
            range.alt_start_m + raccord_m
        } else {
            range.alt_start_m
        };
        let end_alt = if end_is_boundary {
            range.alt_end_m - raccord_m
        } else {
            range.alt_end_m
        };
        if end_alt - start_alt <= CONTIGUITY_M {
            continue;
        }

        let alt_span = range.alt_end_m - range.alt_start_m;
        let main_span = range.main_end_m - range.main_start_m;
        let start_ratio = if alt_span > 0.0 {
            (start_alt - range.alt_start_m) / alt_span
        } else {
            0.0
        };
        let end_ratio = if alt_span > 0.0 {
            (end_alt - range.alt_start_m) / alt_span
        } else {
            1.0
        };
        retained.push(KeyframeRange {
            main_start_m: range.main_start_m + main_span * start_ratio,
            main_end_m: range.main_start_m + main_span * end_ratio,
            alt_start_m: start_alt,
            alt_end_m: end_alt,
        });
    }
    retained
}
