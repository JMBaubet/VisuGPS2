//! Éditions manuelles de la trace (mini éditeur de la vue Audit).
//!
//! Trois opérations, toutes appliquées **immédiatement** à la trace de travail :
//! - **déport du départ** : le chemin routé remplace le début de la trace
//!   jusqu'à un point de reprise (ou le prolonge quand la reprise est le premier
//!   point) ;
//! - **déport de l'arrivée** : même principe en fin de trace ;
//! - **portion** : le chemin remplace les points strictement compris entre deux
//!   ancres conservées ; un chemin vide supprime la portion.
//!
//! Chaque édition conserve un instantané d'annulation (`EditUndo`) et décrit ses
//! segments (`EditSegment`) : bornes à ids stables, points internes et profil
//! (voiture, vélo, manuel). Ces enregistrements permettent de ré-routager un
//! segment à posteriori et de compter les modifications dans le volet Info.
//!
//! Les findings sont réalignés par identifiants stables après chaque opération :
//! la longueur de la trace change, jamais l'invariant C4. Une portion qui
//! recouvre une anomalie **encore à traiter** est refusée ; les faux positifs
//! recouverts sont absorbés (et restitués à l'annulation), comme pour les
//! corrections. Les corrections déjà appliquées sont laissées telles quelles :
//! leur annulation échoue proprement si une ancre a disparu (garde existante).

use std::collections::HashSet;

use super::corrections::{absorb_fp_findings, sync_indexes};
use super::types::{
    ApplyEditPayload, AuditEditState, AuditPoint, EditBoundary, EditKind, EditProfile,
    EditSegment, EditUndo, Finding, FindingStatus, RoutePoint, TraceEdit,
};

/// Applique une édition : remplace (ou insère) un bloc de points et enregistre
/// les segments du chemin.
pub fn apply_edit(
    mut points: Vec<AuditPoint>,
    mut findings: Vec<Finding>,
    mut edits: Vec<TraceEdit>,
    payload: ApplyEditPayload,
) -> Result<AuditEditState, String> {
    if points.len() < 2 {
        return Err("Trace trop courte pour une édition.".to_string());
    }
    if payload.segments.is_empty() {
        return Err("Aucun segment à insérer.".to_string());
    }

    // ─── 1. Plage remplacée ──────────────────────────────────────────
    if let Some(r) = &payload.removed {
        if r.start > r.end {
            return Err("Plage remplacée inversée.".to_string());
        }
        if r.end >= points.len() {
            return Err("Plage remplacée hors de la trace.".to_string());
        }
    }

    // ─── 2. Bloc inséré, avec des identifiants stables ───────────────
    let base = points
        .iter()
        .map(|p| p.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let inserted: Vec<AuditPoint> = payload
        .points
        .iter()
        .enumerate()
        .map(|(k, p)| AuditPoint {
            id: base.saturating_add(k as u32),
            lat: p.lat,
            lon: p.lon,
            ele: p.ele,
        })
        .collect();

    // ─── 3. Chaîne continue et bornes valides ────────────────────────
    validate_chain(&payload, &inserted)?;

    // ─── 4. Position d'insertion et ancres attendues, selon le mode ──
    let insert_at = insertion_index(&payload.kind, &payload, &points)?;

    // ─── 5. Garde d'imbrication et absorption des faux positifs ──────
    let mut absorbed_fp = Vec::new();
    if let Some(r) = &payload.removed {
        for f in &findings {
            if f.status != FindingStatus::Pending {
                continue;
            }
            if let Some(part) = f.parts.first() {
                if part.e >= r.start && part.s <= r.end {
                    return Err(format!(
                        "La portion recouvre « {} », encore à traiter.",
                        f.label
                    ));
                }
            }
        }
        absorbed_fp = absorb_fp_findings(&mut findings, "", r.start, r.end);
    }

    // ─── 6. Enregistrements de segments (bornes et points internes) ──
    let segments = payload
        .segments
        .iter()
        .map(|seg| {
            Ok(EditSegment {
                profile: seg.profile,
                start_id: boundary_id(&seg.start, &inserted)?,
                end_id: boundary_id(&seg.end, &inserted)?,
                point_ids: interior_ids(&seg.start, &seg.end, &inserted)?,
                reroutes: 0,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    // ─── 7. Instantané d'annulation, avant toute modification (C1) ───
    let (orig_pts, first_no) = match &payload.removed {
        Some(r) => (points[r.start..=r.end].to_vec(), r.start + 1),
        None => (Vec::new(), insert_at + 1),
    };

    // Ancres conservées de part et d'autre du bloc : elles servent à restituer
    // l'édition (suppression) même après d'autres modifications.
    let first_segment = &payload.segments[0];
    let last_segment = &payload.segments[payload.segments.len() - 1];
    let anchor_before_id = match payload.kind {
        EditKind::Start => None,
        EditKind::End | EditKind::Portion => {
            Some(boundary_id(&first_segment.start, &inserted)?)
        }
    };
    let anchor_after_id = match payload.kind {
        EditKind::End => None,
        EditKind::Start | EditKind::Portion => {
            Some(boundary_id(&last_segment.end, &inserted)?)
        }
    };

    // ─── 8. Remplacement, insertion et réalignement ──────────────────
    if let Some(r) = &payload.removed {
        points.drain(r.start..=r.end);
    }
    points.splice(insert_at..insert_at, inserted.iter().cloned());

    let inserted_ids: Vec<u32> = inserted.iter().map(|p| p.id).collect();
    let id = next_edit_id(&edits);
    edits.push(TraceEdit {
        id,
        kind: payload.kind,
        segments,
        inserted_ids,
        anchor_before_id,
        anchor_after_id,
        undo: EditUndo {
            orig_pts,
            first_no,
            absorbed_fp,
        },
    });

    sync_indexes(&points, &mut findings);

    Ok(AuditEditState {
        points,
        findings,
        edits,
    })
}

/// Ré-routage d'un segment : remplace ses points internes, met à jour son
/// profil et incrémente son compteur de ré-routages.
///
/// `coords` porte les points **internes** au segment (hors bornes) ; vide pour
/// un segment manuel, qui est une ligne droite entre ses deux bornes.
pub fn reroute_segment(
    mut points: Vec<AuditPoint>,
    mut findings: Vec<Finding>,
    mut edits: Vec<TraceEdit>,
    edit_id: &str,
    segment_index: usize,
    profile: EditProfile,
    coords: Vec<RoutePoint>,
) -> Result<AuditEditState, String> {
    let edit_pos = edits
        .iter()
        .position(|e| e.id == edit_id)
        .ok_or_else(|| "Édition introuvable.".to_string())?;
    let segment = edits[edit_pos]
        .segments
        .get(segment_index)
        .ok_or_else(|| "Segment introuvable.".to_string())?;
    let (start_id, end_id) = (segment.start_id, segment.end_id);

    // Les bornes doivent toujours être dans la trace (une correction
    // postérieure peut avoir élagué le segment : on refuse clairement).
    let start_index = points
        .iter()
        .position(|p| p.id == start_id)
        .ok_or_else(|| "Segment d'édition modifié par une opération ultérieure.".to_string())?;
    let end_index = points
        .iter()
        .position(|p| p.id == end_id)
        .ok_or_else(|| "Segment d'édition modifié par une opération ultérieure.".to_string())?;
    if start_index >= end_index {
        return Err("Segment d'édition inversé.".to_string());
    }

    // Retrait des points internes actuels.
    let old_ids: HashSet<u32> = edits[edit_pos].segments[segment_index]
        .point_ids
        .iter()
        .copied()
        .collect();
    points.retain(|p| !old_ids.contains(&p.id));

    // Insertion du nouveau tracé, ids attribués après le maximum courant.
    let start_index = points
        .iter()
        .position(|p| p.id == start_id)
        .ok_or_else(|| "Segment d'édition modifié par une opération ultérieure.".to_string())?;
    let base = points
        .iter()
        .map(|p| p.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let new_points: Vec<AuditPoint> = coords
        .iter()
        .enumerate()
        .map(|(k, c)| AuditPoint {
            id: base.saturating_add(k as u32),
            lat: c.lat,
            lon: c.lon,
            ele: c.ele,
        })
        .collect();
    let new_ids: Vec<u32> = new_points.iter().map(|p| p.id).collect();
    points.splice(start_index + 1..start_index + 1, new_points);

    // Mise à jour du record : points internes, profil, compteur, ids insérés.
    let segment = &mut edits[edit_pos].segments[segment_index];
    segment.point_ids = new_ids.clone();
    segment.profile = profile;
    // Un tracé manuel (points médians) n'est pas un reroutage : seul un
    // profil ORS incrémente le compteur.
    if profile != EditProfile::Manual {
        segment.reroutes = segment.reroutes.saturating_add(1);
    }
    edits[edit_pos].inserted_ids.retain(|id| !old_ids.contains(id));
    edits[edit_pos].inserted_ids.extend(new_ids);

    sync_indexes(&points, &mut findings);

    Ok(AuditEditState {
        points,
        findings,
        edits,
    })
}

/// Annule la dernière édition : retire les points insérés, restaure les points
/// remplacés et les faux positifs absorbés.
pub fn undo_edit(
    points: Vec<AuditPoint>,
    findings: Vec<Finding>,
    edits: Vec<TraceEdit>,
) -> Result<AuditEditState, String> {
    let mut edits = edits;
    let edit = edits
        .pop()
        .ok_or_else(|| "Aucune modification à annuler.".to_string())?;
    let (points, mut findings) = revert_edit(points, findings, &edit)?;
    sync_indexes(&points, &mut findings);
    Ok(AuditEditState {
        points,
        findings,
        edits,
    })
}

/// Supprime une édition appliquée, quelle que soit sa position dans la pile.
///
/// La trace est restaurée autour des **ancres conservées** de l'édition, ce qui
/// la rend indépendante des éditions voisines (leurs annulations s'appuient
/// aussi sur leurs ancres). Refusée si une autre édition s'appuie encore sur un
/// point inséré par celle-ci.
pub fn remove_edit(
    points: Vec<AuditPoint>,
    findings: Vec<Finding>,
    mut edits: Vec<TraceEdit>,
    edit_id: &str,
) -> Result<AuditEditState, String> {
    let position = edits
        .iter()
        .position(|edit| edit.id == edit_id)
        .ok_or_else(|| "Modification introuvable.".to_string())?;
    let edit = edits[position].clone();
    let removed: HashSet<u32> = edit.inserted_ids.iter().copied().collect();

    for (index, other) in edits.iter().enumerate() {
        if index == position {
            continue;
        }
        for segment in &other.segments {
            let depends = removed.contains(&segment.start_id)
                || removed.contains(&segment.end_id)
                || segment.point_ids.iter().any(|id| removed.contains(id));
            if depends {
                return Err(
                    "Une autre modification s'appuie sur celle-ci ; annulez-la d'abord."
                        .to_string(),
                );
            }
        }
    }

    let (points, mut findings) = revert_edit(points, findings, &edit)?;
    edits.remove(position);
    sync_indexes(&points, &mut findings);

    Ok(AuditEditState {
        points,
        findings,
        edits,
    })
}

/// Restaure la trace d'une édition : retire ses points insérés, réinsère les
/// points remplacés à hauteur de ses ancres et restitue les faux positifs.
fn revert_edit(
    mut points: Vec<AuditPoint>,
    mut findings: Vec<Finding>,
    edit: &TraceEdit,
) -> Result<(Vec<AuditPoint>, Vec<Finding>), String> {
    let inserted: HashSet<u32> = edit.inserted_ids.iter().copied().collect();
    points.retain(|point| !inserted.contains(&point.id));

    if !edit.undo.orig_pts.is_empty() {
        let (before, after) = edit_anchors(edit);
        let anchor_position = after
            .and_then(|id| points.iter().position(|point| point.id == id))
            .or_else(|| {
                before
                    .and_then(|id| points.iter().position(|point| point.id == id))
                    .map(|index| index + 1)
            });
        let position = anchor_position
            .unwrap_or_else(|| edit.undo.first_no.saturating_sub(1).min(points.len()));
        points.splice(position..position, edit.undo.orig_pts.clone());
    }

    for mut finding in edit.undo.absorbed_fp.clone() {
        finding.status = FindingStatus::Fp;
        finding.correction = None;
        findings.push(finding);
    }

    Ok((points, findings))
}

/// Ancres conservées d'une édition, avec repli sur ses segments (archives
/// antérieures à la publication des ancres).
fn edit_anchors(edit: &TraceEdit) -> (Option<u32>, Option<u32>) {
    if edit.anchor_before_id.is_some() || edit.anchor_after_id.is_some() {
        return (edit.anchor_before_id, edit.anchor_after_id);
    }
    match edit.kind {
        EditKind::Start => (None, edit.segments.last().map(|segment| segment.end_id)),
        EditKind::End => (edit.segments.first().map(|segment| segment.start_id), None),
        EditKind::Portion => (
            edit.segments.first().map(|segment| segment.start_id),
            edit.segments.last().map(|segment| segment.end_id),
        ),
    }
}

// ─── Validation du chemin ─────────────────────────────────────────────

/// Vérifie que les segments forment une chaîne continue et que les bornes
/// `Anchor` ne servent qu'aux extrémités du chemin.
fn validate_chain(
    payload: &ApplyEditPayload,
    inserted: &[AuditPoint],
) -> Result<(), String> {
    let mut previous: Option<u32> = None;
    let last = payload.segments.len() - 1;

    for (index, segment) in payload.segments.iter().enumerate() {
        if matches!(segment.start, EditBoundary::Anchor(_)) && index != 0 {
            return Err("Une ancre ne peut ouvrir que le premier segment.".to_string());
        }
        if matches!(segment.end, EditBoundary::Anchor(_)) && index != last {
            return Err("Une ancre ne peut fermer que le dernier segment.".to_string());
        }

        let start = boundary_id(&segment.start, inserted)?;
        if let Some(prev) = previous {
            if prev != start {
                return Err("Segments d'édition discontinus.".to_string());
            }
        }
        let end = boundary_id(&segment.end, inserted)?;
        if start == end {
            return Err("Segment d'édition vide.".to_string());
        }
        previous = Some(end);
    }

    // Les bornes `Point` doivent progresser : un chemin ne revient pas en
    // arrière dans le bloc.
    let mut previous_point: Option<usize> = None;
    for segment in &payload.segments {
        for boundary in [&segment.start, &segment.end] {
            if let EditBoundary::Point(index) = boundary {
                if let Some(prev) = previous_point {
                    if *index < prev {
                        return Err("Segments d'édition dans le désordre.".to_string());
                    }
                }
                previous_point = Some(*index);
            }
        }
    }

    Ok(())
}

/// Index d'insertion du bloc et contrôle des ancres, selon le mode.
fn insertion_index(
    kind: &EditKind,
    payload: &ApplyEditPayload,
    points: &[AuditPoint],
) -> Result<usize, String> {
    let removed = payload.removed.as_ref();
    let first = &payload.segments[0];
    let last = &payload.segments[payload.segments.len() - 1];

    match kind {
        EditKind::Start => {
            // Chemin : nouveau départ (point du bloc) → … → point de reprise.
            if !matches!(first.start, EditBoundary::Point(0)) {
                return Err("Le chemin du départ doit partir du nouveau départ.".to_string());
            }
            let after = match last.end {
                EditBoundary::Anchor(id) => id,
                EditBoundary::Point(_) => {
                    return Err("Le chemin du départ doit rejoindre la trace.".to_string())
                }
            };
            let expected = match removed {
                Some(r) => {
                    if r.start != 0 {
                        return Err("Un déport du départ commence au premier point.".to_string());
                    }
                    points
                        .get(r.end + 1)
                        .map(|p| p.id)
                        .ok_or_else(|| "Point de reprise hors de la trace.".to_string())?
                }
                None => points
                    .first()
                    .map(|p| p.id)
                    .ok_or_else(|| "Trace vide.".to_string())?,
            };
            if after != expected {
                return Err("Point de reprise incohérent avec la plage remplacée.".to_string());
            }
            Ok(0)
        }
        EditKind::End => {
            // Chemin : point de sortie → … → nouvelle arrivée (point du bloc).
            if !matches!(last.end, EditBoundary::Point(_)) {
                return Err("Le chemin de l'arrivée doit finir à la nouvelle arrivée.".to_string());
            }
            let before = match first.start {
                EditBoundary::Anchor(id) => id,
                EditBoundary::Point(_) => {
                    return Err("Le chemin de l'arrivée doit partir de la trace.".to_string())
                }
            };
            match removed {
                Some(r) => {
                    if r.end + 1 != points.len() {
                        return Err("Un déport de l'arrivée finit au dernier point.".to_string());
                    }
                    let expected = r
                        .start
                        .checked_sub(1)
                        .and_then(|i| points.get(i))
                        .map(|p| p.id)
                        .ok_or_else(|| "Point de sortie hors de la trace.".to_string())?;
                    if before != expected {
                        return Err(
                            "Point de sortie incohérent avec la plage remplacée.".to_string()
                        );
                    }
                    Ok(r.start)
                }
                None => {
                    let expected = points
                        .last()
                        .map(|p| p.id)
                        .ok_or_else(|| "Trace vide.".to_string())?;
                    if before != expected {
                        return Err("Le point de sortie doit être le dernier point.".to_string());
                    }
                    Ok(points.len())
                }
            }
        }
        EditKind::Portion => {
            let before = match first.start {
                EditBoundary::Anchor(id) => id,
                EditBoundary::Point(_) => {
                    return Err("La portion doit partir d'un point de la trace.".to_string())
                }
            };
            let after = match last.end {
                EditBoundary::Anchor(id) => id,
                EditBoundary::Point(_) => {
                    return Err("La portion doit finir sur un point de la trace.".to_string())
                }
            };
            match removed {
                Some(r) => {
                    let expected_before = r
                        .start
                        .checked_sub(1)
                        .and_then(|i| points.get(i))
                        .map(|p| p.id)
                        .ok_or_else(|| "Ancre de début hors de la trace.".to_string())?;
                    let expected_after = points
                        .get(r.end + 1)
                        .map(|p| p.id)
                        .ok_or_else(|| "Ancre de fin hors de la trace.".to_string())?;
                    if before != expected_before || after != expected_after {
                        return Err("Ancres incohérentes avec la plage remplacée.".to_string());
                    }
                    Ok(r.start)
                }
                None => {
                    let before_pos = points
                        .iter()
                        .position(|p| p.id == before)
                        .ok_or_else(|| "Ancre de début introuvable.".to_string())?;
                    let after_pos = points
                        .iter()
                        .position(|p| p.id == after)
                        .ok_or_else(|| "Ancre de fin introuvable.".to_string())?;
                    if after_pos != before_pos + 1 {
                        return Err(
                            "Sans plage remplacée, les deux bornes doivent être voisines."
                                .to_string(),
                        );
                    }
                    Ok(before_pos + 1)
                }
            }
        }
    }
}

/// Identifiant stable d'une borne de segment.
fn boundary_id(boundary: &EditBoundary, inserted: &[AuditPoint]) -> Result<u32, String> {
    match boundary {
        EditBoundary::Anchor(id) => Ok(*id),
        EditBoundary::Point(index) => inserted
            .get(*index)
            .map(|p| p.id)
            .ok_or_else(|| "Point de chemin hors du bloc inséré.".to_string()),
    }
}

/// Points internes d'un segment, bornes exclues.
fn interior_ids(
    start: &EditBoundary,
    end: &EditBoundary,
    inserted: &[AuditPoint],
) -> Result<Vec<u32>, String> {
    let from = match start {
        EditBoundary::Anchor(_) => 0,
        EditBoundary::Point(index) => index + 1,
    };
    let to = match end {
        EditBoundary::Anchor(_) => inserted.len(),
        EditBoundary::Point(index) => *index,
    };
    if from > to || to > inserted.len() {
        return Err("Segment d'édition dans le désordre.".to_string());
    }
    Ok(inserted[from..to].iter().map(|p| p.id).collect())
}

/// Prochain identifiant d'édition (`edit-N`).
fn next_edit_id(edits: &[TraceEdit]) -> String {
    let max = edits
        .iter()
        .filter_map(|e| e.id.strip_prefix("edit-")?.parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    format!("edit-{}", max + 1)
}
