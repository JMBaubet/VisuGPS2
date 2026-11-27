//! Aperçu d'une correction par suppression (IHM §8.2 pour l'AR, §9.2 pour le RP).
//!
//! L'aperçu est **prospectif** : il montre ce que la trace deviendra si la plage
//! courante est validée, sans jamais modifier la trace de travail. Il est
//! recalculé à chaque mouvement de curseur, comme `delUpdate` / `rpDelUpdate`
//! dans le HTML de référence.
//!
//! Deux modèles cohabitent, avec la même règle de plage : les deux curseurs
//! **restent** dans la trace, seule la plage strictement entre eux
//! (`[début+1 .. fin−1]`) est supprimée.
//! - **AR** (emprise courte) : pas d'ancre de routage ni d'étiquette de point ;
//! - **RP** (emprise longue) : ancres de routage de la boucle et étiquettes des
//!   points conservés.
//!
//! La plage réglée peut **dépasser l'emprise** de l'anomalie (correction
//! étendue) : les bornes ne sont donc clampées qu'à la trace, et les points
//! stylés couvrent l'emprise comme la plage réglée.
//!
//! Restent ici les seules parties qui dépendent de la géométrie métrique :
//! l'identification des ancres de routage d'une boucle et le placement radial
//! des étiquettes des points conservés. Le reste (couleurs, popups) est dérivé
//! côté front à partir des indicateurs sémantiques retournés.

use serde::{Deserialize, Serialize};

use super::geometry::{build_geometry, Projector};
use super::overlay::{radial_offsets, rp_anchors, LabelItem, CORE_SAMPLE_MAX};
use super::types::{AuditPoint, Finding, FindingKind, LatLon};

/// État de prévisualisation d'un point de l'emprise.
///
/// `kept` commande le bleu (« sera conservé ») ou le gris clair (« sera
/// supprimé ») ; `is_anchor` signale une ancre de routage RP, **destylisée**
/// pendant la vue (rayon et popup neutres).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewPointStyle {
    pub index: usize,
    pub kept: bool,
    pub is_anchor: bool,
}

/// Curseur de slider posé sur la carte (marqueur HTML).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewCursor {
    pub index: usize,
    pub lat: f64,
    pub lon: f64,
    /// Infobulle native : « conservé » ou « bord de trace » (AR aux extrémités).
    pub title: String,
}

/// Aperçu complet d'une suppression.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePreview {
    /// Bornes effectives après clampage (le front les réécrit dans les curseurs).
    pub start: usize,
    pub end: usize,
    /// État de chaque point de l'emprise.
    pub points: Vec<PreviewPointStyle>,
    /// Tronçons bleus des points conservés (`lyr-del-join`) : les pièces d'une
    /// même trace ne sont pas reliées par une corde, chacune est sa polyligne.
    pub join: Vec<Vec<LatLon>>,
    /// Trace grise des points supprimés (`lyr-del-removed`).
    pub removed: Vec<LatLon>,
    /// Vecteur jaune du substituant (`lyr-del-vector`) : du **premier au dernier
    /// point supprimé**. Vide quand la plage ne supprime qu'un point.
    pub vector: Vec<LatLon>,
    /// Curseurs de sliders à poser sur la carte.
    pub cursors: Vec<PreviewCursor>,
    /// Étiquettes des points conservés — RP seul (classe `keep`).
    pub labels: Vec<LabelItem>,
    /// Libellé du curseur Début (compteur AR ou intervalle conservé RP).
    pub count_start: String,
    /// Libellé du curseur Fin.
    pub count_end: String,
}

/// Calcule l'aperçu d'une suppression sur `[start..=end]`.
///
/// Les bornes ne sont **clampées qu'à la trace** : la plage réglée peut déborder
/// l'emprise de l'anomalie. Les règles de `updateDeleteSelUI` restent appliquées
/// (AR : `start ≤ end` ; RP : `fin ≥ début + 1`), puis les bornes effectives sont
/// retournées dans `start`/`end` — le front les réécrit dans les poignées.
pub fn delete_preview(
    points: &[AuditPoint],
    finding: &Finding,
    start: usize,
    end: usize,
    close_m: f64,
) -> Result<DeletePreview, String> {
    let part0 = finding
        .parts
        .first()
        .ok_or_else(|| "Anomalie sans emprise : aperçu impossible.".to_string())?;
    let (s0, e0) = (part0.s, part0.e);
    if points.is_empty() {
        return Err("Trace vide : aucun aperçu possible.".to_string());
    }
    if e0 >= points.len() {
        return Err("Emprise hors de la trace : aperçu impossible.".to_string());
    }

    if finding.kind == FindingKind::Rp {
        let part1 = finding
            .parts
            .get(1)
            .ok_or_else(|| "Anomalie RP sans cœur : aperçu impossible.".to_string())?;
        preview_rp(points, s0, e0, part1.s, part1.e, start, end, close_m)
    } else {
        preview_ar(points, s0, e0, start, end)
    }
}

/// Aperçu d'une suppression AR (portage de `delUpdate`).
///
/// Comme pour la boucle, les deux curseurs **restent** dans la trace : seule la
/// plage strictement comprise entre eux est supprimée.
fn preview_ar(
    points: &[AuditPoint],
    s0: usize,
    e0: usize,
    start: usize,
    end: usize,
) -> Result<DeletePreview, String> {
    let m = points.len();
    let last = m.saturating_sub(1);

    // Clamp à la **trace**, et non à l'emprise : l'opérateur peut étendre la
    // correction avant le début ou après la fin détectés. Une plage inversée est
    // ramenée à un point isolé (`if (start > end) start = end` du prototype).
    let mut start = start.min(last);
    let end = end.min(last);
    if start > end {
        start = end;
    }

    // La plage stylée couvre l'emprise **et** les bornes réglées : les points
    // hors emprise doivent eux aussi se lire « conservé » / « à supprimer ».
    let from = s0.min(start);
    let to = e0.max(end);

    let mut styles = Vec::with_capacity(to - from + 1);
    for i in from..=to {
        styles.push(PreviewPointStyle {
            index: i,
            // Les curseurs eux-mêmes sont conservés.
            kept: i <= start || i >= end,
            is_anchor: false,
        });
    }

    // Tronçons bleus des points conservés **dans l'emprise**, curseurs compris :
    // chacun est une polyligne à part, sans corde de l'un à l'autre.
    let mut join: Vec<Vec<LatLon>> = Vec::new();
    if start > s0 {
        let mut seg: Vec<LatLon> = Vec::new();
        for i in s0..=start {
            push_point(&mut seg, points, i);
        }
        if seg.len() >= 2 {
            join.push(seg);
        }
    }
    if end < e0 {
        let mut seg: Vec<LatLon> = Vec::new();
        for i in end..=e0 {
            push_point(&mut seg, points, i);
        }
        if seg.len() >= 2 {
            join.push(seg);
        }
    }

    // Trace grise des points strictement entre les curseurs.
    let mut removed: Vec<LatLon> = Vec::new();
    if start + 1 <= end.saturating_sub(1) {
        for i in start + 1..=end - 1 {
            push_point(&mut removed, points, i);
        }
    }
    if removed.len() < 2 {
        removed.clear();
    }

    // Vecteur jaune : du premier au dernier point supprimé.
    let vector = straight_vector(points, start + 1, end.saturating_sub(1));

    // Repères posés sur les **bornes réglées** : ils coïncident avec les
    // curseurs du panneau et servent de poignées sur la carte.
    let cursors = vec![
        cursor_at(points, start, "début"),
        cursor_at(points, end, "fin"),
    ];

    Ok(DeletePreview {
        start,
        end,
        points: styles,
        join,
        removed,
        vector,
        cursors,
        labels: Vec::new(),
        count_start: format!("pt {}", start + 1),
        count_end: format!("pt {}", end + 1),
    })
}

/// Aperçu d'une suppression RP (portage de `rpDelUpdate` + `rpDelLabels`).
///
/// Les curseurs **épargnent** : tout l'intérieur de la plage réglée est supprimé
/// par défaut, seul ce qui précède le curseur Début et ce qui suit le curseur Fin
/// est conservé.
#[allow(clippy::too_many_arguments)]
fn preview_rp(
    points: &[AuditPoint],
    s0: usize,
    e0: usize,
    cs: usize,
    ce: usize,
    start: usize,
    end: usize,
    close_m: f64,
) -> Result<DeletePreview, String> {
    let m = points.len();
    let last = m.saturating_sub(1);

    // Même élargissement qu'AR : les curseurs sont bornés par la trace, non par
    // l'emprise, et ne se croisent jamais.
    let debut = start.min(last);
    let mut fin = end.min(last);
    let debut = if (debut as i64) > fin as i64 - 1 {
        (fin as i64 - 1).max(0) as usize
    } else {
        debut
    };
    if (fin as i64) < debut as i64 + 1 {
        fin = (debut + 1).min(last);
    }

    // Ancres de routage de la boucle (destylisées pendant l'aperçu).
    let geo = build_geometry(points);
    let proj = Projector::new(&points[0]);
    let anchors = rp_anchors(&geo.px, &geo.py, &proj, cs, ce, s0, e0, close_m);

    let from = s0.min(debut);
    let to = e0.max(fin);

    let mut styles = Vec::with_capacity(to - from + 1);
    for i in from..=to {
        styles.push(PreviewPointStyle {
            index: i,
            kept: i <= debut || i >= fin,
            is_anchor: i == anchors.up || i == anchors.dn,
        });
    }

    // Tronçons bleus des points conservés : deux polylignes distinctes, jamais
    // reliées par une corde (la corde serait le raccord, il est désormais
    // remplacé par le vecteur jaune de la plage supprimée).
    let mut join: Vec<Vec<LatLon>> = Vec::new();
    if debut > from {
        let mut seg: Vec<LatLon> = Vec::new();
        for i in from..=debut {
            push_point(&mut seg, points, i);
        }
        if seg.len() >= 2 {
            join.push(seg);
        }
    }
    if fin < to {
        let mut seg: Vec<LatLon> = Vec::new();
        for i in fin..=to {
            push_point(&mut seg, points, i);
        }
        if seg.len() >= 2 {
            join.push(seg);
        }
    }

    // Trace grise : la plage réellement supprimée, le long de la trace.
    let mut removed: Vec<LatLon> = Vec::new();
    if debut + 1 <= fin.saturating_sub(1) {
        for i in debut + 1..=fin - 1 {
            push_point(&mut removed, points, i);
        }
    }
    if removed.len() < 2 {
        removed.clear();
    }

    // Vecteur jaune : du premier au dernier point supprimé.
    let vector = if removed.is_empty() {
        Vec::new()
    } else {
        straight_vector(points, debut + 1, fin - 1)
    };

    let cursors = vec![
        cursor_at(points, debut, "conservé"),
        cursor_at(points, fin, "conservé"),
    ];

    // Étiquettes des points conservés **dans l'emprise** (l'extension n'en
    // ajoute pas : elle sortirait du cadrage de l'anomalie).
    let mut kept: Vec<usize> = Vec::new();
    for i in s0..=debut.min(e0) {
        kept.push(i);
    }
    for i in fin.max(s0)..=e0 {
        kept.push(i);
    }
    let labels = keep_labels(points, &geo.px, &geo.py, cs, ce, &kept);

    Ok(DeletePreview {
        start: debut,
        end: fin,
        points: styles,
        join,
        removed,
        vector,
        cursors,
        labels,
        count_start: format!("Points conservés : [{} – {}]", from + 1, debut + 1),
        count_end: format!("Points conservés : [{} – {}]", fin + 1, to + 1),
    })
}

/// Étiquettes des points conservés (portage de `rpDelLabels`).
///
/// Un label par point conservé, classe `keep`, placement radial autour du
/// centroïde du cœur — même règle que les callouts RP.
fn keep_labels(
    points: &[AuditPoint],
    px: &[f64],
    py: &[f64],
    cs: usize,
    ce: usize,
    kept: &[usize],
) -> Vec<LabelItem> {
    if kept.is_empty() {
        return Vec::new();
    }

    let cstep = (ce - cs + 1).div_ceil(CORE_SAMPLE_MAX).max(1);
    let mut cxm = 0.0;
    let mut cym = 0.0;
    let mut cnt = 0usize;
    let mut i = cs;
    while i <= ce {
        if let (Some(x), Some(y)) = (px.get(i), py.get(i)) {
            if x.is_finite() && y.is_finite() {
                cxm += x;
                cym += y;
                cnt += 1;
            }
        }
        i += cstep;
    }
    if cnt > 0 {
        cxm /= cnt as f64;
        cym /= cnt as f64;
    }

    let pts: Vec<(f64, f64)> = kept
        .iter()
        .map(|&k| {
            (
                px.get(k).copied().unwrap_or(f64::NAN),
                py.get(k).copied().unwrap_or(f64::NAN),
            )
        })
        .collect();
    let offs = radial_offsets(&pts, cxm, cym);

    kept.iter()
        .enumerate()
        .filter_map(|(r, &k)| {
            let p = points.get(k)?;
            Some(LabelItem {
                index: k,
                lat: p.lat,
                lon: p.lon,
                no: k + 1,
                cls: "keep".to_string(),
                dx: offs[r].0,
                dy: offs[r].1,
            })
        })
        .collect()
}

/// Ajoute le point `i` au chemin s'il existe (jamais de panic hors bornes).
fn push_point(path: &mut Vec<LatLon>, points: &[AuditPoint], i: usize) {
    if let Some(p) = points.get(i) {
        path.push(LatLon {
            lat: p.lat,
            lon: p.lon,
        });
    }
}

/// Vecteur droit entre les points `a` et `b` (deux points, ou rien).
///
/// Il matérialise la plage supprimée : d'un seul point, il n'y a pas de vecteur.
fn straight_vector(points: &[AuditPoint], a: usize, b: usize) -> Vec<LatLon> {
    if a >= b {
        return Vec::new();
    }
    match (points.get(a), points.get(b)) {
        (Some(pa), Some(pb)) => vec![
            LatLon {
                lat: pa.lat,
                lon: pa.lon,
            },
            LatLon {
                lat: pb.lat,
                lon: pb.lon,
            },
        ],
        _ => Vec::new(),
    }
}

/// Curseur de slider posé sur le point `i` (jamais de panic hors bornes).
fn cursor_at(points: &[AuditPoint], i: usize, title: &str) -> PreviewCursor {
    let p = points.get(i);
    PreviewCursor {
        index: i,
        lat: p.map(|p| p.lat).unwrap_or(f64::NAN),
        lon: p.map(|p| p.lon).unwrap_or(f64::NAN),
        title: title.to_string(),
    }
}
