//! Lissage de l'altitude sous les tunnels — réécriture des `<ele>` du GPX.
//!
//! Une trace produite par un éditeur d'itinéraire porte, sous un tunnel,
//! l'altitude du terrain **au-dessus** de l'ouvrage (modèle numérique de
//! terrain), d'où une « bosse » de plusieurs dizaines de mètres sur une route
//! plate. Quand l'opérateur valide un tunnel, les points de l'**enveloppe** du
//! groupe reçoivent une rampe linéaire entre l'altitude du point d'entrée et
//! celle du point de sortie ; quand il retire son marqueur d'examen, les
//! altitudes d'origine sont rétablies à l'identique.
//!
//! Deux règles structurent le module :
//! - les **ancres** (dernier point avant l'entrée, premier point après la
//!   sortie) ne sont jamais modifiées : elles sont hors de l'ouvrage, leur
//!   altitude est saine et borne la rampe ;
//! - le relevé des altitudes d'origine ([`TunnelElevationBackup`]) est persisté
//!   à la racine de `tunnels.json`, donc il survit à la réécriture du tableau
//!   `tunnels` — condition pour rétablir la trace après une suppression.
//!
//! La réécriture du GPX est **ciblée** : seul le contenu des `<ele>` visés
//! change, tout le reste du document — entête, `<metadata>`, bloc d'audit,
//! `<time>`, extensions — est copié octet pour octet.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::gpx_audit::pipeline::write_atomic;
use crate::gpx_audit::types::AuditPoint;
use crate::import_gpx::{
    compute_file_hash, compute_stats, get_traces_path, update_registry, validate_variant,
};

use super::geometry;
use super::types::{Tunnel, TunnelElevationBackup};

/// Précision d'écriture des altitudes, alignée sur `gpx_audit::export`.
const ELE_SCALE: f64 = 100.0;
/// Tolérance d'empreinte des coordonnées (degrés décimaux).
const COORD_EPSILON: f64 = 1e-6;
/// Tolérance d'arrondi des bornes kilométriques, en mètres.
const BOUND_EPSILON_M: f64 = 1e-6;

// ─── Axe de la trace ──────────────────────────────────────────────────

/// Points d'une trace et leur distance cumulée 2D — l'axe des bornes de tunnel.
///
/// Les bornes de `tunnels.json` sont exprimées sur la même Haversine 2D que
/// [`geometry::cumulative_distances`] : cet axe est donc celui du lissage.
#[derive(Debug, Clone)]
pub struct TraceAxis {
    pub points: Vec<AuditPoint>,
    /// Distance cumulée (m) de chaque point ; `None` pour un point aux
    /// coordonnées non finies, exclu de l'axe kilométrique.
    pub distances: Vec<Option<f64>>,
}

impl TraceAxis {
    /// Construit l'axe depuis les points du GPX, dans l'ordre du fichier.
    pub fn build(points: Vec<AuditPoint>) -> Self {
        let mut coords = Vec::with_capacity(points.len());
        let mut positions = Vec::with_capacity(points.len());
        for point in &points {
            if point.lat.is_finite() && point.lon.is_finite() {
                positions.push(Some(coords.len()));
                coords.push([point.lon, point.lat]);
            } else {
                positions.push(None);
            }
        }
        let cumulative = geometry::cumulative_distances(&coords);
        let distances = positions
            .into_iter()
            .map(|position| position.map(|index| cumulative[index]))
            .collect();
        Self { points, distances }
    }
}

// ─── Enveloppes des groupes validés ───────────────────────────────────

/// Enveloppe kilométrique d'un groupe examiné et accepté.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedEnvelope {
    /// Identifiant de sélection du groupe (celui de son premier tronçon).
    pub tunnel_id: String,
    pub start_km: f64,
    pub end_km: f64,
}

/// Regroupe les tronçons par `groupId`, en conservant l'ordre du fichier.
///
/// Un tunnel isolé (`groupId` absent) est **son propre groupe** : partager la
/// clé `None` les réunirait tous, et valider un tunnel exigerait alors que tous
/// les autres le soient — pire, l'enveloppe couvrirait toute la trace.
fn groups(tunnels: &[Tunnel]) -> Vec<Vec<&Tunnel>> {
    let mut buckets: Vec<(Option<&str>, Vec<&Tunnel>)> = Vec::new();
    for tunnel in tunnels {
        match tunnel.group_id.as_deref() {
            Some(group) => match buckets.iter_mut().find(|(key, _)| *key == Some(group)) {
                Some((_, members)) => members.push(tunnel),
                None => buckets.push((Some(group), vec![tunnel])),
            },
            None => buckets.push((None, vec![tunnel])),
        }
    }
    buckets.into_iter().map(|(_, members)| members).collect()
}

/// Enveloppes des groupes dont **tous** les tronçons sont validés.
///
/// Un groupe est un élément de l'IHM : le marqueur d'examen porte sur tous ses
/// tronçons, et l'édition passe par son enveloppe (début du premier, fin du
/// dernier). Le lissage suit la même règle : une rampe du début du premier
/// tronçon à la fin du dernier, l'écart compris.
pub fn validated_envelopes(tunnels: &[Tunnel]) -> Vec<ValidatedEnvelope> {
    let mut out = Vec::new();
    for members in groups(tunnels) {
        if members.is_empty() || !members.iter().all(|tunnel| tunnel.valide) {
            continue;
        }
        let Some(first) = members.first() else { continue };
        let start_km = members
            .iter()
            .map(|tunnel| tunnel.start_km)
            .fold(f64::INFINITY, f64::min);
        let end_km = members
            .iter()
            .map(|tunnel| tunnel.end_km)
            .fold(f64::NEG_INFINITY, f64::max);
        if !start_km.is_finite() || !end_km.is_finite() || end_km <= start_km {
            continue;
        }
        out.push(ValidatedEnvelope {
            tunnel_id: first.id.clone(),
            start_km,
            end_km,
        });
    }
    out
}

// ─── Plan de lissage ──────────────────────────────────────────────────

/// Points intérieurs d'une enveloppe et leurs altitudes.
#[derive(Debug, Clone, PartialEq)]
pub struct ElevationPlan {
    /// Index du premier point intérieur (l'ancre d'entrée est juste avant).
    pub first_index: usize,
    /// Altitudes d'origine, indexées à partir de `first_index`.
    pub eles: Vec<Option<f64>>,
    /// Altitudes lissées, même indexation ; `None` pour un point sans distance
    /// exploitable et sans altitude d'origine.
    pub smoothed: Vec<Option<f64>>,
}

/// Arrondit une altitude à la précision d'écriture du GPX.
fn round_ele(value: f64) -> f64 {
    (value * ELE_SCALE).round() / ELE_SCALE
}

/// Altitude d'ancrage à `index`, ou la première altitude finie rencontrée en
/// s'éloignant de l'ouvrage (donc hors du tunnel).
fn anchor_elevation(axis: &TraceAxis, index: usize, forward: bool) -> Option<f64> {
    if let Some(ele) = axis.points[index].ele.filter(|value| value.is_finite()) {
        return Some(ele);
    }
    if forward {
        axis.points[index + 1..]
            .iter()
            .find_map(|point| point.ele.filter(|value| value.is_finite()))
    } else {
        axis.points[..index]
            .iter()
            .rev()
            .find_map(|point| point.ele.filter(|value| value.is_finite()))
    }
}

/// Calcule la rampe d'une enveloppe kilométrique sur l'axe fourni.
///
/// Les points d'ancrage (dernier point à l'entrée, premier à la sortie) sont
/// laissés intacts ; seuls les points strictement entre eux sont interpolés.
/// `None` quand l'enveloppe est trop courte pour contenir un point intérieur,
/// ou quand aucune altitude d'ancrage n'est disponible.
pub fn plan_span(axis: &TraceAxis, start_km: f64, end_km: f64) -> Option<ElevationPlan> {
    if !start_km.is_finite() || !end_km.is_finite() {
        return None;
    }
    let start_m = start_km * 1000.0;
    let end_m = end_km * 1000.0;
    if end_m <= start_m {
        return None;
    }

    let mut in_index = None;
    for (index, distance) in axis.distances.iter().enumerate() {
        if let Some(distance) = distance {
            if *distance <= start_m + BOUND_EPSILON_M {
                in_index = Some(index);
            }
        }
    }
    let in_index = in_index?;

    let mut out_index = None;
    for (index, distance) in axis.distances.iter().enumerate().skip(in_index + 1) {
        if let Some(distance) = distance {
            if *distance >= end_m - BOUND_EPSILON_M {
                out_index = Some(index);
                break;
            }
        }
    }
    let out_index = out_index?;
    if out_index <= in_index + 1 {
        return None;
    }

    let d_in = axis.distances[in_index]?;
    let d_out = axis.distances[out_index]?;
    if d_out <= d_in {
        return None;
    }

    let e_in = anchor_elevation(axis, in_index, false);
    let e_out = anchor_elevation(axis, out_index, true);
    if e_in.is_none() && e_out.is_none() {
        return None;
    }

    let mut eles = Vec::with_capacity(out_index - in_index - 1);
    let mut smoothed = Vec::with_capacity(out_index - in_index - 1);
    let mut last_value = e_in.or(e_out);
    for index in (in_index + 1)..out_index {
        let original = axis.points[index].ele;
        eles.push(original);
        let value = match axis.distances[index] {
            Some(distance) => {
                let ratio = ((distance - d_in) / (d_out - d_in)).clamp(0.0, 1.0);
                let raw = match (e_in, e_out) {
                    (Some(a), Some(b)) => a + (b - a) * ratio,
                    (Some(a), None) => a,
                    (None, Some(b)) => b,
                    (None, None) => unreachable!("aucune ancre altitude"),
                };
                Some(round_ele(raw))
            }
            None => original.or(last_value),
        };
        last_value = value;
        smoothed.push(value);
    }

    Some(ElevationPlan {
        first_index: in_index + 1,
        eles,
        smoothed,
    })
}

/// Applique un plan aux points d'une trace.
pub fn apply_plan(points: &mut [AuditPoint], plan: &ElevationPlan) {
    for (offset, value) in plan.smoothed.iter().enumerate() {
        if let Some(point) = points.get_mut(plan.first_index + offset) {
            point.ele = *value;
        }
    }
}

/// Construit le relevé des altitudes d'origine d'un plan.
pub fn backup_from(
    plan: &ElevationPlan,
    tunnel_id: &str,
    axis: &TraceAxis,
) -> Option<TunnelElevationBackup> {
    if plan.eles.is_empty() {
        return None;
    }
    let first = axis.points.get(plan.first_index)?;
    let last = axis
        .points
        .get(plan.first_index + plan.eles.len() - 1)?;
    Some(TunnelElevationBackup {
        tunnel_id: tunnel_id.to_string(),
        first_index: plan.first_index,
        eles: plan.eles.clone(),
        point_count: axis.points.len(),
        first_lat: first.lat,
        first_lon: first.lon,
        last_lat: last.lat,
        last_lon: last.lon,
    })
}

/// Rétablit les altitudes d'origine d'un relevé.
///
/// La garde d'empreinte (nombre de points et coordonnées des bornes de plage)
/// protège d'une réécriture extérieure du GPX : mieux vaut échouer que de
/// corrompre une autre trace.
pub fn restore_backup(
    points: &mut [AuditPoint],
    backup: &TunnelElevationBackup,
) -> Result<(), String> {
    if points.len() != backup.point_count {
        return Err(format!(
            "Le GPX compte {} points, le relevé d'altitude du tunnel {} en attend {} : relancez la détection des tunnels.",
            points.len(),
            backup.tunnel_id,
            backup.point_count
        ));
    }
    let end = backup
        .first_index
        .checked_add(backup.eles.len())
        .filter(|end| *end <= points.len())
        .ok_or_else(|| {
            format!(
                "Relevé d'altitude hors de la trace pour le tunnel {}.",
                backup.tunnel_id
            )
        })?;

    let first = &points[backup.first_index];
    let last = &points[end - 1];
    let same_first = (first.lat - backup.first_lat).abs() <= COORD_EPSILON
        && (first.lon - backup.first_lon).abs() <= COORD_EPSILON;
    let same_last = (last.lat - backup.last_lat).abs() <= COORD_EPSILON
        && (last.lon - backup.last_lon).abs() <= COORD_EPSILON;
    if !same_first || !same_last {
        return Err(format!(
            "Les points du tunnel {} ne correspondent plus au relevé d'altitude : relancez la détection des tunnels.",
            backup.tunnel_id
        ));
    }

    for (offset, original) in backup.eles.iter().enumerate() {
        points[backup.first_index + offset].ele = *original;
    }
    Ok(())
}

// ─── Commit : rétablissement puis lissage ─────────────────────────────

/// Résultat d'un commit : altitudes à réécrire et relevés à persister.
#[derive(Debug, Default)]
pub struct ElevationOutcome {
    /// Relevés des groupes validés (nouveaux lissages).
    pub backups: Vec<TunnelElevationBackup>,
    /// Index de point → nouvelle valeur ; `None` = retirer l'`<ele>`.
    pub updates: BTreeMap<usize, Option<f64>>,
}

/// Recalcule l'état des altitudes : rétablit tous les relevés existants, puis
/// lisse les groupes validés.
///
/// L'opération est **idempotente** : un tunnel déjà lissé est d'abord rétabli,
/// puis lissé à l'identique, ce qui ne produit aucune écriture. Un tunnel
/// décoché ne figure plus parmi les groupes validés : son relevé est consommé
/// par le rétablissement et n'est pas reproduit.
pub fn recompute(
    axis: &TraceAxis,
    existing: &[TunnelElevationBackup],
    tunnels: &[Tunnel],
) -> Result<ElevationOutcome, String> {
    let original: Vec<Option<f64>> = axis.points.iter().map(|point| point.ele).collect();
    let mut working = axis.clone();
    for backup in existing {
        restore_backup(&mut working.points, backup)?;
    }

    let mut backups = Vec::new();
    for envelope in validated_envelopes(tunnels) {
        let Some(plan) = plan_span(&working, envelope.start_km, envelope.end_km) else {
            continue;
        };
        let Some(backup) = backup_from(&plan, &envelope.tunnel_id, &working) else {
            continue;
        };
        apply_plan(&mut working.points, &plan);
        backups.push(backup);
    }

    let mut updates = BTreeMap::new();
    for (index, point) in working.points.iter().enumerate() {
        if point.ele != original[index] {
            updates.insert(index, point.ele);
        }
    }

    Ok(ElevationOutcome { backups, updates })
}

// ─── Réécriture ciblée du GPX ─────────────────────────────────────────

/// Zone d'un élément `<ele>` dans un fragment de point.
struct EleSpan {
    start: usize,
    end: usize,
    value_start: usize,
    value_end: usize,
    self_closing: bool,
}

/// Index juste après le `>` de la balise ouvrante commençant à `from`.
fn find_tag_end(xml: &str, from: usize) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (offset, character) in xml[from..].char_indices() {
        match quote {
            Some(delimiter) if character == delimiter => quote = None,
            Some(_) => {}
            None if character == '"' || character == '\'' => quote = Some(character),
            None if character == '>' => return Some(from + offset + 1),
            None => {}
        }
    }
    None
}

/// Repère l'élément `<ele>` d'un fragment, s'il existe.
fn find_ele(inner: &str) -> Option<EleSpan> {
    let start = inner.find("<ele")?;
    let boundary_ok = inner[start + 4..]
        .chars()
        .next()
        .is_some_and(|character| character.is_whitespace() || character == '>' || character == '/');
    if !boundary_ok {
        return None;
    }
    let tag_end = find_tag_end(inner, start)?;
    let self_closing = inner[start..tag_end]
        .trim_end_matches('>')
        .trim_end()
        .ends_with('/');
    if self_closing {
        return Some(EleSpan {
            start,
            end: tag_end,
            value_start: tag_end,
            value_end: tag_end,
            self_closing: true,
        });
    }
    let close = inner[tag_end..].find("</ele").map(|offset| tag_end + offset)?;
    let end = inner[close..]
        .find('>')
        .map(|offset| close + offset + 1)?;
    Some(EleSpan {
        start,
        end,
        value_start: tag_end,
        value_end: close,
        self_closing: false,
    })
}

/// Réécrit le contenu d'un fragment intérieur à un `<trkpt>`.
fn rewrite_inner(inner: &str, value: Option<f64>) -> String {
    match find_ele(inner) {
        Some(span) => match value {
            Some(number) => {
                if span.self_closing {
                    format!(
                        "{}<ele>{:.2}</ele>{}",
                        &inner[..span.start],
                        number,
                        &inner[span.end..]
                    )
                } else {
                    format!(
                        "{}{:.2}{}",
                        &inner[..span.value_start],
                        number,
                        &inner[span.value_end..]
                    )
                }
            }
            None => format!("{}{}", &inner[..span.start], &inner[span.end..]),
        },
        None => match value {
            Some(number) => format!("<ele>{:.2}</ele>{}", number, inner),
            None => inner.to_string(),
        },
    }
}

/// Réécrit un élément `<trkpt>` complet (ouvrant, contenu, fermant).
fn rewrite_point(element: &str, self_closing: bool, value: Option<f64>) -> Result<String, String> {
    if self_closing {
        return match value {
            Some(number) => {
                let head = element.trim_end_matches('>').trim_end();
                let head = head.strip_suffix('/').unwrap_or(head).trim_end();
                Ok(format!("{}><ele>{:.2}</ele></trkpt>", head, number))
            }
            None => Ok(element.to_string()),
        };
    }
    let tag_end = find_tag_end(element, 0)
        .ok_or_else(|| "GPX invalide : balise <trkpt> non terminée.".to_string())?;
    let (head, rest) = element.split_at(tag_end);
    let inner_end = rest
        .rfind("</trkpt")
        .ok_or_else(|| "GPX invalide : </trkpt> absent.".to_string())?;
    let (inner, tail) = rest.split_at(inner_end);
    Ok(format!("{}{}{}", head, rewrite_inner(inner, value), tail))
}

/// Réécrit les valeurs `<ele>` d'un document GPX, point par point.
///
/// Seul le contenu des `<ele>` des `<trkpt>` visés change : entête, `<metadata>`,
/// bloc d'audit, `<time>`, extensions et tout le reste du document sont copiés
/// octet pour octet. Une entrée `None` retire l'`<ele>` — cas d'un point qui
/// n'en portait pas avant le lissage.
pub fn rewrite_ele_text(
    xml: &str,
    updates: &BTreeMap<usize, Option<f64>>,
) -> Result<String, String> {
    let mut out = String::with_capacity(xml.len() + 32);
    let mut copied = 0;
    let mut search = 0;
    let mut index = 0;

    while let Some(relative) = xml[search..].find("<trkpt") {
        let open = search + relative;
        let boundary = xml[open + 6..]
            .chars()
            .next()
            .is_some_and(|character| {
                character.is_whitespace() || character == '>' || character == '/'
            });
        if !boundary {
            search = open + 6;
            continue;
        }

        let tag_end = find_tag_end(xml, open)
            .ok_or_else(|| "GPX invalide : balise <trkpt> non terminée.".to_string())?;
        let self_closing = xml[open..tag_end]
            .trim_end_matches('>')
            .trim_end()
            .ends_with('/');
        let element_end = if self_closing {
            tag_end
        } else {
            let close = xml[tag_end..]
                .find("</trkpt")
                .map(|offset| tag_end + offset)
                .ok_or_else(|| "GPX invalide : </trkpt> absent.".to_string())?;
            xml[close..]
                .find('>')
                .map(|offset| close + offset + 1)
                .ok_or_else(|| "GPX invalide : </trkpt> non terminé.".to_string())?
        };

        out.push_str(&xml[copied..open]);
        match updates.get(&index) {
            Some(value) => out.push_str(&rewrite_point(
                &xml[open..element_end],
                self_closing,
                *value,
            )?),
            None => out.push_str(&xml[open..element_end]),
        }
        copied = element_end;
        search = element_end;
        index += 1;
    }
    out.push_str(&xml[copied..]);

    // Un index demandé au-delà du dernier `<trkpt>` signale un désaccord entre
    // l'axe (lecture du GPX par le crate) et le texte : mieux vaut échouer que
    // laisser un trou dans la rampe.
    if let Some(highest) = updates.keys().next_back() {
        if *highest >= index {
            return Err(format!(
                "Le GPX ne contient que {} point(s) de trace, un point d'indice {} est attendu.",
                index, highest
            ));
        }
    }
    Ok(out)
}

// ─── Écriture et dérivés ──────────────────────────────────────────────

/// Écrit les altitudes dans le GPX puis met à jour ses dérivés altitude.
///
/// Le document est réécrit de façon atomique (`.tmp` puis `rename`). Les
/// statistiques et l'empreinte du registre sont ensuite recalculées : elles
/// dérivent de l'altitude (`D+`, `D−`, min/max) et l'empreinte porte sur le
/// fichier entier. Le GeoJSON n'est **pas** touché — les coordonnées sont
/// inchangées.
///
/// Retourne `true` si le fichier a effectivement changé.
pub fn write_gpx_elevations(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    updates: &BTreeMap<usize, Option<f64>>,
) -> Result<bool, String> {
    write_gpx_elevations_variant(mode_dir, trace_id, gpx_path, updates, None)
}

/// Variante d'écriture : la principale met à jour ses stats et son empreinte
/// dans le registre, l'alternative sa méta (`gpxHash`, distance).
pub fn write_gpx_elevations_variant(
    mode_dir: &Path,
    trace_id: &str,
    gpx_path: &Path,
    updates: &BTreeMap<usize, Option<f64>>,
    variant: Option<&str>,
) -> Result<bool, String> {
    validate_variant(variant)?;
    if updates.is_empty() {
        return Ok(false);
    }

    let xml = fs::read_to_string(gpx_path)
        .map_err(|error| format!("Lecture du GPX ({}): {}", gpx_path.display(), error))?;
    let rewritten = rewrite_ele_text(&xml, updates)?;
    if rewritten == xml {
        return Ok(false);
    }
    write_atomic(gpx_path, rewritten.as_bytes())?;

    let file = fs::File::open(gpx_path)
        .map_err(|error| format!("Ouverture du GPX ({}): {}", gpx_path.display(), error))?;
    let gpx = gpx::read(std::io::BufReader::new(file))
        .map_err(|error| format!("GPX réécrit invalide ({}): {}", gpx_path.display(), error))?;
    let (stats, _) = compute_stats(&gpx)?;
    let hash = compute_file_hash(gpx_path)?;

    // L'altitude des points vient de changer : les prévisions météo, qui ont
    // utilisé l'altitude pour le downscaling, ne valent plus pour cette source.
    let weather_source = if variant.is_some() {
        "alternative"
    } else {
        "main"
    };
    let weather_updated_at =
        crate::weather::file::clear_sources(mode_dir, trace_id, &[weather_source])
            .map_err(|error| {
                eprintln!(
                    "[meteo] invalidation après lissage d'altitude impossible trace={}: {}",
                    trace_id, error
                );
                error
            })
            .ok();

    update_registry(&get_traces_path(mode_dir), |registry| {
        if let Some(entry) = registry.iter_mut().find(|trace| trace.id == trace_id) {
            match variant {
                None => {
                    entry.stats = stats;
                    entry.hash = hash;
                }
                Some(_) => {
                    let meta = entry
                        .alternative
                        .get_or_insert_with(Default::default);
                    meta.gpx_hash = Some(hash);
                    meta.distance_m = stats.distance_m;
                }
            }
            if let Some(latest) = weather_updated_at {
                entry.weather_updated_at = latest;
            }
        }
        Ok(())
    })?;

    Ok(true)
}
