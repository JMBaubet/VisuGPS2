//! Édition manuelle des bornes d'un emprunt (extension du contrat §F-17).
//!
//! La détection borne chaque emprunt à ses deux extrémités, mais un raté de
//! quelques dizaines de mètres sur une borne ne justifie pas de relancer la
//! détection — une relance effacerait fusions, faux positifs et approbations.
//! Ce module déplace donc les bornes d'**un** emprunt, la référence comme une
//! répétition, sans toucher aux autres : l'utilisateur corrige exactement ce
//! qu'il voit.
//!
//! Le déplacement est **au point** : les nouvelles bornes sont des numéros de
//! `<trkpt>` du GPX, jamais des coordonnées libres. Les valeurs qui en dérivent
//! — distances cumulées, coordonnées géographiques — sont fournies par
//! l'appelant ([`PointMetrics`]), qui seul connaît la géométrie de la trace :
//! ce module reste pur et testable sans fichier.
//!
//! Deux règles de segment, comme pour les autres gestes :
//! - un segment **approuvé** se refuse : il faut d'abord annuler l'approbation ;
//! - un segment **écarté** se refuse aussi : un emprunt exclu de l'export n'a
//!   rien à corriger.
//!
//! Une édition se défait par [`undo_bounds`], appelée par la chaîne
//! d'annulation d'`adjustments::undo_segment` (verdict, puis bornes, puis
//! fusion). Les bornes d'avant sont enregistrées à la **première** édition de
//! l'emprunt : deux glissements successifs reviennent donc à l'état détecté,
//! pas à l'état intermédiaire.

use super::types::{
    MultirideArchive, MultirideBornesAvant, MultirideLatLon, MultiridePassage,
};

/// Valeurs dérivées d'un point de trace, calculées par l'appelant.
///
/// `km` est la distance cumulée **le long de la trace** — la même métrique que
/// `km_entree` / `km_sortie` de la détection, et non la distance euclidienne
/// entre les deux bornes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointMetrics {
    pub km: f64,
    pub lat: f64,
    pub lon: f64,
}

/// Emprunts d'un segment, triés par numéro d'emprunt.
fn segment_passages(passages: &[MultiridePassage], segment: usize) -> Vec<MultiridePassage> {
    let mut found: Vec<MultiridePassage> = passages
        .iter()
        .filter(|p| p.segment == segment)
        .cloned()
        .collect();
    found.sort_by_key(|p| p.passage);
    found
}

/// Invalide la validation de la **détection** : un geste porte sur un état qui
/// n'est plus celui qui avait été relu.
fn invalidate(archive: MultirideArchive) -> MultirideArchive {
    MultirideArchive {
        valide: false,
        ..archive
    }
}

/// `true` quand au moins un emprunt du segment porte une édition de bornes.
pub fn has_bounds_edit(archive: &MultirideArchive, segment: usize) -> bool {
    archive
        .passages
        .iter()
        .any(|p| p.segment == segment && p.bornes_avant.is_some())
}

/// Déplace les bornes d'un emprunt.
///
/// `start_point` et `end_point` sont des numéros de `<trkpt>` (1-based), dans
/// l'ordre de parcours : ils doivent encadrer au moins deux points. Le passage
/// est identifié par son numéro dans le segment, la référence étant le premier.
///
/// `metrics` résout les valeurs dérivées d'un numéro de point ; elle échoue
/// quand le point n'existe pas dans le GPX — un fichier de trace peut avoir été
/// remplacé depuis la détection.
///
/// Les bornes d'avant sont enregistrées si l'emprunt n'en portait pas encore ;
/// un emprunt déjà édité conserve l'instantané de sa **première** édition.
///
/// Une édition sans changement (mêmes bornes) retourne l'archive inchangée :
/// rien n'a été fait, il n'y a donc ni instantané ni invalidation à poser.
pub fn set_bounds(
    archive: &MultirideArchive,
    segment: usize,
    passage: usize,
    start_point: usize,
    end_point: usize,
    metrics: &impl Fn(usize) -> Result<PointMetrics, String>,
) -> Result<MultirideArchive, String> {
    let passages = segment_passages(&archive.passages, segment);
    if passages.is_empty() {
        return Err(format!("Segment introuvable : {}.", segment));
    }
    if passages.iter().any(|p| p.faux_positif) {
        return Err(format!(
            "Le segment {} est un faux positif : ses bornes ne se modifient pas.",
            segment
        ));
    }
    if passages.iter().any(|p| p.valide) {
        return Err(format!(
            "Le segment {} est approuvé : annulez l'approbation pour modifier ses bornes.",
            segment
        ));
    }
    let current = passages
        .iter()
        .find(|p| p.passage == passage)
        .ok_or_else(|| {
            format!(
                "Emprunt introuvable : {} dans le segment {}.",
                passage, segment
            )
        })?;

    if start_point == 0 || end_point == 0 {
        return Err("Les bornes d'un emprunt ne peuvent pas désigner le point 0.".to_string());
    }
    // `trace_point_count` peut être nul sur un fichier écrit à la main : on
    // n'impose alors que l'ordre des bornes, la géométrie tranchera.
    if archive.trace_point_count > 0
        && (start_point > archive.trace_point_count || end_point > archive.trace_point_count)
    {
        return Err(format!(
            "Bornes hors de la trace : {} → {} pour {} points.",
            start_point, end_point, archive.trace_point_count
        ));
    }
    if start_point >= end_point {
        return Err(format!(
            "Les bornes doivent encadrer au moins deux points ({} → {}).",
            start_point, end_point
        ));
    }
    if current.point_entree == start_point && current.point_sortie == end_point {
        return Ok(archive.clone());
    }

    let start = metrics(start_point)?;
    let end = metrics(end_point)?;
    let snapshot = current.bornes_avant.unwrap_or(MultirideBornesAvant {
        point_entree: current.point_entree,
        point_sortie: current.point_sortie,
        km_entree: current.km_entree,
        km_sortie: current.km_sortie,
        entree: current.entree,
        sortie: current.sortie,
    });

    let mut updated = archive.clone();
    for item in updated
        .passages
        .iter_mut()
        .filter(|p| p.segment == segment && p.passage == passage)
    {
        item.point_entree = start_point;
        item.point_sortie = end_point;
        item.km_entree = start.km;
        item.km_sortie = end.km;
        item.longueur_km = end.km - start.km;
        item.entree = MultirideLatLon {
            lat: start.lat,
            lon: start.lon,
        };
        item.sortie = MultirideLatLon {
            lat: end.lat,
            lon: end.lon,
        };
        item.bornes_avant = Some(snapshot);
    }

    Ok(invalidate(updated))
}

/// Rétablit les bornes d'avant édition de **tous** les emprunts édités du
/// segment.
///
/// L'annulation est un geste de segment, comme l'approbation ou la fusion : le
/// fichier ne dit rien de la chronologie des éditions d'un même segment, et
/// restaurer l'ensemble est le seul ordre qui ramène à l'état détecté.
pub fn undo_bounds(
    archive: &MultirideArchive,
    segment: usize,
) -> Result<MultirideArchive, String> {
    let passages = segment_passages(&archive.passages, segment);
    if passages.is_empty() {
        return Err(format!("Segment introuvable : {}.", segment));
    }
    if !passages.iter().any(|p| p.bornes_avant.is_some()) {
        return Err(format!(
            "Aucune édition de bornes à annuler sur le segment {}.",
            segment
        ));
    }

    let mut updated = archive.clone();
    for item in updated.passages.iter_mut().filter(|p| p.segment == segment) {
        if let Some(saved) = item.bornes_avant.take() {
            item.point_entree = saved.point_entree;
            item.point_sortie = saved.point_sortie;
            item.km_entree = saved.km_entree;
            item.km_sortie = saved.km_sortie;
            item.longueur_km = saved.km_sortie - saved.km_entree;
            item.entree = saved.entree;
            item.sortie = saved.sortie;
        }
    }

    Ok(invalidate(updated))
}
