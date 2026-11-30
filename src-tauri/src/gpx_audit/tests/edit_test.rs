//! Tests du mini éditeur de trace — édition, ré-routage et annulation.
//!
//! Couvre les trois modes (déport du départ, de l'arrivée, portion), les
//! gardes (chevauchement d'une anomalie à traiter, chaîne discontinue), les
//! points manuels (bloc vide), le réalignement des findings et l'annulation.

use crate::gpx_audit::edit::{apply_edit, remove_edit, reroute_segment, undo_edit};
use crate::gpx_audit::types::{
    ApplyEditPayload, AuditPoint, EditBoundary, EditInputPoint, EditKind, EditProfile,
    EditSegmentInput, Finding, FindingContext, FindingContextIds, FindingKind, FindingPart,
    FindingStatus, PartRole,
};

// ─── Fabriques ────────────────────────────────────────────────────────

/// Trace de test : `n` points d'id `1..=n`, espacés d'environ 111 m.
fn make_points(n: usize) -> Vec<AuditPoint> {
    (1..=n)
        .map(|i| AuditPoint {
            id: i as u32,
            lat: 45.0 + (i as f64) * 0.001,
            lon: 3.0,
            ele: Some(100.0),
        })
        .collect()
}

fn point(index: usize) -> EditInputPoint {
    EditInputPoint {
        lat: 45.0 + (index as f64) * 0.001,
        lon: 3.0001,
        ele: None,
    }
}

fn anchor(id: u32) -> EditBoundary {
    EditBoundary::Anchor(id)
}

fn knot(index: usize) -> EditBoundary {
    EditBoundary::Point(index)
}

fn segment(profile: EditProfile, start: EditBoundary, end: EditBoundary) -> EditSegmentInput {
    EditSegmentInput {
        profile,
        start,
        end,
    }
}

fn payload(
    kind: EditKind,
    removed: Option<(usize, usize)>,
    points: Vec<EditInputPoint>,
    segments: Vec<EditSegmentInput>,
) -> ApplyEditPayload {
    ApplyEditPayload {
        kind,
        removed: removed.map(|(start, end)| crate::gpx_audit::types::RemovedRange { start, end }),
        points,
        segments,
    }
}

/// Finding AR minimal, réalignable par `sync_indexes`.
fn finding(id: &str, status: FindingStatus, zone_ids: Vec<u32>, s: usize, e: usize) -> Finding {
    Finding {
        id: id.to_string(),
        kind: FindingKind::Ar,
        label: id.to_string(),
        summary: String::new(),
        peak: s,
        peak_id: zone_ids.first().copied().unwrap_or(0),
        pairs: Vec::new(),
        pair_idx: Vec::new(),
        ecart: None,
        d1: None,
        d2: None,
        total_angle: None,
        turn_text: None,
        core_ids: Vec::new(),
        zone_ids,
        ctx_ids: FindingContextIds {
            up: None,
            dn: None,
        },
        ctx: FindingContext {
            up: None,
            dn: None,
        },
        parts: vec![FindingPart {
            s,
            e,
            role: PartRole::Warn,
            text: String::new(),
        }],
        status,
        correction: None,
        undo: None,
    }
}

fn ids(points: &[AuditPoint]) -> Vec<u32> {
    points.iter().map(|p| p.id).collect()
}

// ─── Déport du départ ─────────────────────────────────────────────────

#[test]
fn start_edit_replaces_points_before_the_rejoin() {
    // Trace 1..=5 ; reprise au point 3 (index 2) ; nouveau départ et un point
    // de passage insérés avant lui.
    let points = make_points(5);
    let result = apply_edit(
        points.clone(),
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Start,
            Some((0, 1)),
            vec![point(10), point(11)],
            vec![segment(EditProfile::Car, knot(0), anchor(3))],
        ),
    )
    .expect("édition acceptée");

    // Les points 1 et 2 sont remplacés par le bloc inséré (ids 6 et 7).
    assert_eq!(ids(&result.points), vec![6, 7, 3, 4, 5]);
    assert_eq!(result.edits.len(), 1);
    let edit = &result.edits[0];
    assert_eq!(edit.kind, EditKind::Start);
    assert_eq!(edit.id, "edit-1");
    assert_eq!(edit.segments.len(), 1);
    assert_eq!(edit.segments[0].start_id, 6);
    assert_eq!(edit.segments[0].end_id, 3);
    // Le second point du bloc est intérieur au segment ; le premier est sa
    // borne de départ (le nouveau départ).
    assert_eq!(edit.segments[0].point_ids, vec![7]);
    assert_eq!(edit.inserted_ids, vec![6, 7]);
    assert_eq!(ids(&edit.undo.orig_pts), vec![1, 2]);
    assert_eq!(edit.undo.first_no, 1);
}

#[test]
fn start_edit_with_waypoints_and_interiors() {
    // Forme exacte produite par l'éditeur pour un départ : le bloc est dans
    // l'ordre de la trace (nouveau départ en tête), chaque point de passage
    // suivi de la géométrie du segment qui mène au suivant.
    let points = make_points(5);
    let result = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Start,
            Some((0, 1)),
            // F2 (nouveau départ), intérieur F2→F1, F1, intérieur F1→ancre.
            vec![point(10), point(11), point(12), point(13)],
            vec![
                segment(EditProfile::Car, knot(0), knot(2)),
                segment(EditProfile::Bike, knot(2), anchor(3)),
            ],
        ),
    )
    .expect("départ avec points de passage accepté");

    assert_eq!(ids(&result.points), vec![6, 7, 8, 9, 3, 4, 5]);
    let edit = &result.edits[0];
    assert_eq!(edit.segments.len(), 2);
    assert_eq!(edit.segments[0].profile, EditProfile::Car);
    assert_eq!(edit.segments[0].start_id, 6);
    assert_eq!(edit.segments[0].end_id, 8);
    assert_eq!(edit.segments[0].point_ids, vec![7]);
    assert_eq!(edit.segments[1].profile, EditProfile::Bike);
    assert_eq!(edit.segments[1].start_id, 8);
    assert_eq!(edit.segments[1].end_id, 3);
    assert_eq!(edit.segments[1].point_ids, vec![9]);
}

#[test]
fn start_edit_extends_when_the_rejoin_is_the_first_point() {
    // Reprise sur le premier point : rien n'est supprimé, la trace est
    // simplement prolongée vers l'amont.
    let points = make_points(3);
    let result = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Start,
            None,
            vec![point(10), point(11)],
            vec![segment(EditProfile::Bike, knot(0), anchor(1))],
        ),
    )
    .expect("prolongement accepté");

    assert_eq!(ids(&result.points), vec![4, 5, 1, 2, 3]);
    assert_eq!(result.edits[0].undo.orig_pts.len(), 0);
    assert_eq!(result.edits[0].undo.first_no, 1);
}

// ─── Déport de l'arrivée ──────────────────────────────────────────────

#[test]
fn end_edit_replaces_the_tail() {
    let points = make_points(5);
    let result = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::End,
            Some((4, 4)),
            vec![point(10), point(11)],
            vec![segment(EditProfile::Car, anchor(4), knot(1))],
        ),
    )
    .expect("édition acceptée");

    // Point 5 remplacé par le bloc : intérieur 6 puis nouvelle arrivée 7.
    assert_eq!(ids(&result.points), vec![1, 2, 3, 4, 6, 7]);
    let edit = &result.edits[0];
    assert_eq!(edit.segments[0].point_ids, vec![6]);
    assert_eq!(edit.segments[0].end_id, 7);
    assert_eq!(ids(&edit.undo.orig_pts), vec![5]);
}

// ─── Portion ──────────────────────────────────────────────────────────

#[test]
fn portion_replaces_the_interior_between_two_anchors() {
    let points = make_points(6);
    let result = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Portion,
            Some((2, 3)),
            vec![point(10), point(11)],
            vec![segment(EditProfile::Car, anchor(2), anchor(5))],
        ),
    )
    .expect("portion acceptée");

    // Points 3 et 4 remplacés par 7 et 8 ; ancres 2 et 5 conservées.
    assert_eq!(ids(&result.points), vec![1, 2, 7, 8, 5, 6]);
    assert_eq!(result.edits[0].segments[0].point_ids, vec![7, 8]);
    assert_eq!(ids(&result.edits[0].undo.orig_pts), vec![3, 4]);
}

#[test]
fn portion_without_block_deletes_the_interior() {
    // Suppression de portion : les deux ancres restent, aucun point inséré.
    let points = make_points(6);
    let result = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Portion,
            Some((2, 3)),
            Vec::new(),
            vec![segment(EditProfile::Manual, anchor(2), anchor(5))],
        ),
    )
    .expect("suppression acceptée");

    assert_eq!(ids(&result.points), vec![1, 2, 5, 6]);
    assert!(result.edits[0].inserted_ids.is_empty());
}

#[test]
fn portion_refuses_a_pending_anomaly_in_the_replaced_span() {
    let points = make_points(6);
    let pending = finding("ar-1", FindingStatus::Pending, vec![4, 5], 3, 4);

    let error = apply_edit(
        points,
        vec![pending],
        Vec::new(),
        payload(
            EditKind::Portion,
            Some((2, 4)),
            vec![point(10)],
            vec![segment(EditProfile::Car, anchor(2), anchor(6))],
        ),
    )
    .expect_err("chevauchement refusé");

    assert!(error.contains("ar-1"), "message explicite attendu : {error}");
}

#[test]
fn discontinuous_chain_is_refused() {
    let points = make_points(6);
    let error = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Portion,
            Some((2, 3)),
            vec![point(10), point(11)],
            vec![
                segment(EditProfile::Car, anchor(2), knot(0)),
                segment(EditProfile::Car, knot(1), anchor(5)),
            ],
        ),
    )
    .expect_err("chaîne discontinue refusée");

    assert!(error.contains("discontinus"), "message attendu : {error}");
}

#[test]
fn false_positive_is_absorbed_then_restored_by_undo() {
    let points = make_points(6);
    let fp = finding("ar-1", FindingStatus::Fp, vec![4], 3, 3);

    let result = apply_edit(
        points,
        vec![fp.clone()],
        Vec::new(),
        payload(
            EditKind::Portion,
            Some((2, 3)),
            vec![point(10)],
            vec![segment(EditProfile::Car, anchor(2), anchor(5))],
        ),
    )
    .expect("édition acceptée");

    assert!(result.findings.is_empty(), "faux positif absorbé");
    assert_eq!(result.edits[0].undo.absorbed_fp.len(), 1);

    let undone = undo_edit(result.points, result.findings, result.edits)
        .expect("annulation acceptée");
    assert_eq!(ids(&undone.points), vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(undone.findings.len(), 1);
    assert_eq!(undone.findings[0].status, FindingStatus::Fp);
    assert!(undone.edits.is_empty());
}

#[test]
fn pending_finding_after_the_edit_is_realigned() {
    // Le finding porte sur les points 4 et 5 ; l'édition déplace le début de la
    // trace : ses index doivent suivre, ses identifiants restent.
    let points = make_points(5);
    let pending = finding("ar-1", FindingStatus::Pending, vec![4, 5], 3, 4);

    let result = apply_edit(
        points,
        vec![pending],
        Vec::new(),
        payload(
            EditKind::Start,
            Some((0, 1)),
            vec![point(10), point(11), point(12)],
            vec![segment(EditProfile::Car, knot(0), anchor(3))],
        ),
    )
    .expect("édition acceptée");

    assert_eq!(ids(&result.points), vec![6, 7, 8, 3, 4, 5]);
    let realigned = &result.findings[0];
    assert_eq!(realigned.zone_ids, vec![4, 5]);
    assert_eq!(realigned.parts[0].s, 4);
    assert_eq!(realigned.parts[0].e, 5);
}

// ─── Ré-routage et annulation ─────────────────────────────────────────

#[test]
fn reroute_segment_replaces_interior_and_counts() {
    let points = make_points(5);
    let applied = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Portion,
            Some((1, 1)),
            vec![point(10)],
            vec![segment(EditProfile::Manual, anchor(1), anchor(3))],
        ),
    )
    .expect("portion acceptée");
    assert_eq!(ids(&applied.points), vec![1, 6, 3, 4, 5]);

    // Voiture : deux points internes insérés avant le nœud 6.
    let routed = reroute_segment(
        applied.points,
        applied.findings,
        applied.edits,
        "edit-1",
        0,
        EditProfile::Car,
        vec![
            crate::gpx_audit::types::RoutePoint {
                lat: 45.0001,
                lon: 3.0,
                ele: Some(101.0),
            },
            crate::gpx_audit::types::RoutePoint {
                lat: 45.0002,
                lon: 3.0,
                ele: Some(102.0),
            },
        ],
    )
    .expect("ré-routage accepté");

    // Le nœud manuel précédent appartenait au segment : il est remplacé par
    // les points de routage, dont les ids repartent après le maximum courant.
    assert_eq!(ids(&routed.points), vec![1, 6, 7, 3, 4, 5]);
    // Altitude ORS conservée sur les points insérés.
    assert_eq!(routed.points[1].ele, Some(101.0));
    assert_eq!(routed.points[2].ele, Some(102.0));

    let segment = &routed.edits[0].segments[0];
    assert_eq!(segment.profile, EditProfile::Car);
    assert_eq!(segment.point_ids, vec![6, 7]);
    assert_eq!(segment.reroutes, 1);

    // Manuel avec sommets : le tracé ORS est remplacé par la ligne brisée
    // saisie ; ce n'est pas un reroutage, le compteur ne bouge pas.
    let drawn = reroute_segment(
        routed.points,
        routed.findings,
        routed.edits,
        "edit-1",
        0,
        EditProfile::Manual,
        vec![crate::gpx_audit::types::RoutePoint {
            lat: 45.0005,
            lon: 3.0005,
            ele: Some(110.0),
        }],
    )
    .expect("tracé manuel accepté");

    assert_eq!(ids(&drawn.points), vec![1, 6, 3, 4, 5]);
    assert_eq!(drawn.points[1].ele, Some(110.0));
    assert_eq!(drawn.edits[0].segments[0].profile, EditProfile::Manual);
    assert_eq!(drawn.edits[0].segments[0].point_ids, vec![6]);
    assert_eq!(drawn.edits[0].segments[0].reroutes, 1);

    // Manuel sans sommet : ligne droite entre les bornes.
    let straight = reroute_segment(
        drawn.points,
        drawn.findings,
        drawn.edits,
        "edit-1",
        0,
        EditProfile::Manual,
        Vec::new(),
    )
    .expect("ligne droite acceptée");

    assert_eq!(ids(&straight.points), vec![1, 3, 4, 5]);
    assert_eq!(straight.edits[0].segments[0].reroutes, 1);

    // L'annulation de l'édition restaure la trace d'origine.
    let undone = undo_edit(straight.points, straight.findings, straight.edits)
        .expect("annulation acceptée");
    assert_eq!(ids(&undone.points), vec![1, 2, 3, 4, 5]);
}

#[test]
fn reroute_refuses_an_unknown_segment() {
    let points = make_points(5);
    let applied = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Portion,
            Some((1, 1)),
            vec![point(10)],
            vec![segment(EditProfile::Manual, anchor(1), anchor(3))],
        ),
    )
    .expect("portion acceptée");

    let error = reroute_segment(
        applied.points,
        applied.findings,
        applied.edits,
        "edit-9",
        0,
        EditProfile::Car,
        Vec::new(),
    )
    .expect_err("édition inconnue refusée");
    assert!(error.contains("introuvable"), "message attendu : {error}");
}

// ─── Suppression d'une édition ────────────────────────────────────────

#[test]
fn remove_start_edit_restores_prefix_even_after_later_edits() {
    // Départ déporté, puis arrivée déportée : supprimer le départ (qui n'est
    // plus la dernière édition) doit rendre le début d'origine et laisser
    // l'arrivée en place ; les annulations s'appuient sur les ancres.
    let points = make_points(6);
    let first = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Start,
            Some((0, 1)),
            vec![point(10), point(11)],
            vec![segment(EditProfile::Car, knot(0), anchor(3))],
        ),
    )
    .expect("départ accepté");
    assert_eq!(ids(&first.points), vec![7, 8, 3, 4, 5, 6]);

    let second = apply_edit(
        first.points,
        first.findings,
        first.edits,
        payload(
            EditKind::End,
            Some((5, 5)),
            vec![point(20), point(21)],
            vec![segment(EditProfile::Bike, anchor(5), knot(1))],
        ),
    )
    .expect("arrivée acceptée");
    assert_eq!(ids(&second.points), vec![7, 8, 3, 4, 5, 9, 10]);

    let removed = remove_edit(
        second.points,
        second.findings,
        second.edits,
        "edit-1",
    )
    .expect("départ supprimé");
    assert_eq!(ids(&removed.points), vec![1, 2, 3, 4, 5, 9, 10]);
    assert_eq!(removed.edits.len(), 1);
    assert_eq!(removed.edits[0].id, "edit-2");

    let undone = undo_edit(removed.points, removed.findings, removed.edits)
        .expect("annulation de l'arrivée");
    assert_eq!(ids(&undone.points), vec![1, 2, 3, 4, 5, 6]);
    assert!(undone.edits.is_empty());
}

#[test]
fn remove_portion_deletion_restores_the_interior() {
    let points = make_points(6);
    let applied = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Portion,
            Some((2, 3)),
            Vec::new(),
            vec![segment(EditProfile::Manual, anchor(2), anchor(5))],
        ),
    )
    .expect("suppression de portion acceptée");
    assert_eq!(ids(&applied.points), vec![1, 2, 5, 6]);

    let removed = remove_edit(
        applied.points,
        applied.findings,
        applied.edits,
        "edit-1",
    )
    .expect("portion restaurée");
    assert_eq!(ids(&removed.points), vec![1, 2, 3, 4, 5, 6]);
    assert!(removed.edits.is_empty());
}

#[test]
fn remove_edit_refuses_when_another_edit_depends_on_its_points() {
    // L'arrivée déportée s'accroche à un point inséré par le départ : le
    // départ ne peut pas être retiré avant elle.
    let points = make_points(6);
    let first = apply_edit(
        points,
        Vec::new(),
        Vec::new(),
        payload(
            EditKind::Start,
            Some((0, 1)),
            vec![point(10), point(11)],
            vec![segment(EditProfile::Car, knot(0), anchor(3))],
        ),
    )
    .expect("départ accepté");

    let second = apply_edit(
        first.points,
        first.findings,
        first.edits,
        payload(
            EditKind::End,
            Some((1, 5)),
            vec![point(20)],
            vec![segment(EditProfile::Car, anchor(7), knot(0))],
        ),
    )
    .expect("arrivée acceptée");

    let error = remove_edit(
        second.points,
        second.findings,
        second.edits,
        "edit-1",
    )
    .expect_err("dépendance refusée");
    assert!(
        error.contains("s'appuie"),
        "message de dépendance attendu : {error}"
    );
}
