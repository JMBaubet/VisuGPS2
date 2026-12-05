//! Tests de `gpx_multiride::editing` — édition manuelle des bornes d'un emprunt.
//!
//! L'édition déplace les bornes d'**un** emprunt, sans toucher aux autres : les
//! tests vérifient les valeurs réécrites (indices, kilomètres, coordonnées),
//! l'instantané d'annulation et les refus de segment. La géométrie est simulée
//! par une fonction de métriques — le module reçoit les valeurs toutes faites et
//! n'a pas à connaître le GPX.
//!
//! Un second bloc couvre l'**ordre de la chaîne d'annulation** : verdict,
//! bornes, fusion. C'est là que l'édition croise les autres gestes, et le seul
//! point où une régression passerait inaperçue sur l'interface.

use crate::gpx_multiride::adjustments::{
    merge_segment, undo_segment, validate_segment,
};
use crate::gpx_multiride::editing::{
    has_bounds_edit, set_bounds, undo_bounds, PointMetrics,
};
use crate::gpx_multiride::file::build_archive;
use crate::gpx_multiride::types::{
    MultirideArchive, MultirideBornesAvant, MultirideLatLon, MultirideParams,
    MultiridePassage, MultirideSens,
};

// ─── Aides de test ────────────────────────────────────────────────────

fn params() -> MultirideParams {
    MultirideParams {
        tolerance_m: 10.0,
        longueur_min_m: 100.0,
        pas_echantillonnage_m: 4.0,
        fusion_references_m: 100.0,
    }
}

/// Emprunt de test : bornes de points `from → to`, le reste dérivé.
fn passage(
    segment: usize,
    passage: usize,
    sens: MultirideSens,
    from: usize,
    to: usize,
) -> MultiridePassage {
    let km = |p: usize| (p as f64) * 0.01;
    MultiridePassage {
        segment,
        passage,
        sens,
        faux_positif: false,
        point_entree: from,
        point_sortie: to,
        km_entree: km(from),
        km_sortie: km(to),
        longueur_km: km(to) - km(from),
        fusionne: false,
        valide: false,
        avant_fusion: None,
        bornes_avant: None,
        origin_key: None,
        segment_key: None,
        entree: MultirideLatLon {
            lat: 45.0 + (from as f64) * 1e-4,
            lon: 2.0,
        },
        sortie: MultirideLatLon {
            lat: 45.0 + (to as f64) * 1e-4,
            lon: 2.0,
        },
    }
}

/// État de test : un segment de deux emprunts, une trace de 1 000 points.
fn archive(passages: Vec<MultiridePassage>) -> MultirideArchive {
    build_archive(
        "trace-edit-1",
        "trace.gpx",
        params(),
        1_000,
        10.0,
        false,
        passages,
    )
}

/// Géométrie simulée : 0,01 km par point, latitude croissante de 1e-4.
fn measure(p: usize) -> Result<PointMetrics, String> {
    Ok(PointMetrics {
        km: (p as f64) * 0.01,
        lat: 45.0 + (p as f64) * 1e-4,
        lon: 2.0,
    })
}

/// Archive de référence : S1 = référence 10→20 + retour 30→40, S2 = 50→60.
fn reference_case() -> MultirideArchive {
    archive(vec![
        passage(1, 1, MultirideSens::Reference, 10, 20),
        passage(1, 2, MultirideSens::Retour, 30, 40),
        passage(2, 1, MultirideSens::Reference, 50, 60),
    ])
}

/// Emprunt `passage` du segment `segment`, tel qu'il est dans l'archive.
fn find(archive: &MultirideArchive, segment: usize, passage_no: usize) -> MultiridePassage {
    archive
        .passages
        .iter()
        .find(|p| p.segment == segment && p.passage == passage_no)
        .cloned()
        .expect("emprunt présent")
}

// ─── Édition ──────────────────────────────────────────────────────────

#[test]
fn set_bounds_rewrites_bounds_and_metrics() {
    let updated = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();
    let edited = find(&updated, 1, 1);

    assert_eq!(edited.point_entree, 8);
    assert_eq!(edited.point_sortie, 24);
    assert!((edited.km_entree - 0.08).abs() < 1e-9);
    assert!((edited.km_sortie - 0.24).abs() < 1e-9);
    assert!((edited.longueur_km - 0.16).abs() < 1e-9);
    assert!((edited.entree.lat - 45.0008).abs() < 1e-9);
    assert!((edited.sortie.lat - 45.0024).abs() < 1e-9);
}

#[test]
fn set_bounds_leaves_other_passages_untouched() {
    let updated = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();

    assert_eq!(find(&updated, 1, 2), find(&reference_case(), 1, 2));
    assert_eq!(find(&updated, 2, 1), find(&reference_case(), 2, 1));
}

#[test]
fn set_bounds_records_previous_bounds() {
    let updated = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();
    assert_eq!(
        find(&updated, 1, 1).bornes_avant,
        Some(MultirideBornesAvant {
            point_entree: 10,
            point_sortie: 20,
            km_entree: 0.10,
            km_sortie: 0.20,
            entree: MultirideLatLon {
                lat: 45.0010,
                lon: 2.0,
            },
            sortie: MultirideLatLon {
                lat: 45.0020,
                lon: 2.0,
            },
        })
    );
}

#[test]
fn set_bounds_keeps_the_first_snapshot_across_edits() {
    let once = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();
    let twice = set_bounds(&once, 1, 1, 6, 28, &measure).unwrap();

    let snapshot = find(&twice, 1, 1).bornes_avant.unwrap();
    assert_eq!(snapshot.point_entree, 10);
    assert_eq!(snapshot.point_sortie, 20);
}

#[test]
fn set_bounds_preserves_origin_and_segment_keys() {
    let mut base = reference_case();
    for (index, passage) in base.passages.iter_mut().enumerate() {
        passage.origin_key = Some(format!("mp:{index}"));
        passage.segment_key = Some("mr:segment".to_string());
    }

    let updated = set_bounds(&base, 1, 1, 8, 24, &measure).unwrap();
    assert_eq!(
        find(&updated, 1, 1).origin_key.as_deref(),
        Some("mp:0"),
        "l'édition des bornes conserve la clé d'origine"
    );
    assert_eq!(
        find(&updated, 1, 1).segment_key.as_deref(),
        Some("mr:segment"),
        "l'édition des bornes conserve la clé de segment"
    );

    let undone = undo_bounds(&updated, 1).unwrap();
    assert_eq!(find(&undone, 1, 1).origin_key.as_deref(), Some("mp:0"));
    assert_eq!(find(&undone, 1, 1).segment_key.as_deref(), Some("mr:segment"));
}

#[test]
fn set_bounds_without_change_is_a_no_op() {
    let updated = set_bounds(&reference_case(), 1, 1, 10, 20, &measure).unwrap();

    assert_eq!(updated.passages, reference_case().passages);
    assert!(updated.passages.iter().all(|p| p.bornes_avant.is_none()));
}

#[test]
fn set_bounds_invalidates_detection_validation() {
    let mut source = reference_case();
    source.valide = true;
    let updated = set_bounds(&source, 1, 1, 8, 24, &measure).unwrap();
    assert!(!updated.valide);
}

#[test]
fn set_bounds_refuses_validated_segment() {
    let approved = validate_segment(&reference_case(), 1).unwrap();
    let error = set_bounds(&approved, 1, 1, 8, 24, &measure).unwrap_err();
    assert!(error.contains("approuvé"), "message : {error}");
}

#[test]
fn set_bounds_refuses_false_positive_segment() {
    let mut source = reference_case();
    for passage in source.passages.iter_mut().filter(|p| p.segment == 1) {
        passage.faux_positif = true;
    }
    let error = set_bounds(&source, 1, 1, 8, 24, &measure).unwrap_err();
    assert!(error.contains("faux positif"), "message : {error}");
}

#[test]
fn set_bounds_refuses_unknown_targets() {
    let source = reference_case();
    assert!(set_bounds(&source, 9, 1, 8, 24, &measure).is_err());
    assert!(set_bounds(&source, 1, 9, 8, 24, &measure).is_err());
}

#[test]
fn set_bounds_refuses_invalid_points() {
    let source = reference_case();
    // Hors de la trace.
    assert!(set_bounds(&source, 1, 1, 8, 1_001, &measure).is_err());
    // Point 0 : les numéros du contrat sont 1-based.
    assert!(set_bounds(&source, 1, 1, 0, 24, &measure).is_err());
    // Bornes non ordonnées, ou réduites à un point.
    assert!(set_bounds(&source, 1, 1, 24, 8, &measure).is_err());
    assert!(set_bounds(&source, 1, 1, 12, 12, &measure).is_err());
}

// ─── Annulation ───────────────────────────────────────────────────────

#[test]
fn undo_bounds_restores_previous_bounds() {
    let edited = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();
    let restored = undo_bounds(&edited, 1).unwrap();

    assert_eq!(find(&restored, 1, 1), find(&reference_case(), 1, 1));
    assert!(!has_bounds_edit(&restored, 1));
}

#[test]
fn undo_bounds_restores_every_edited_passage_of_the_segment() {
    let once = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();
    let twice = set_bounds(&once, 1, 2, 28, 42, &measure).unwrap();
    let restored = undo_bounds(&twice, 1).unwrap();

    assert_eq!(find(&restored, 1, 1), find(&reference_case(), 1, 1));
    assert_eq!(find(&restored, 1, 2), find(&reference_case(), 1, 2));
}

#[test]
fn undo_bounds_refuses_without_edit() {
    let error = undo_bounds(&reference_case(), 1).unwrap_err();
    assert!(error.contains("Aucune édition"), "message : {error}");
    assert!(undo_bounds(&reference_case(), 9).is_err());
}

#[test]
fn has_bounds_edit_follows_the_segment() {
    let edited = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();
    assert!(has_bounds_edit(&edited, 1));
    assert!(!has_bounds_edit(&edited, 2));
}

// ─── Chaîne d'annulation ──────────────────────────────────────────────

#[test]
fn undo_removes_the_approval_before_the_bounds_edit() {
    let edited = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();
    let approved = validate_segment(&edited, 1).unwrap();

    // Premier coup : l'approbation tombe, les bornes éditées restent.
    let after_verdict = undo_segment(&approved, 1).unwrap();
    assert!(after_verdict.passages.iter().all(|p| !p.valide));
    assert_eq!(find(&after_verdict, 1, 1).point_entree, 8);
    assert!(has_bounds_edit(&after_verdict, 1));

    // Second coup : les bornes reviennent à la détection.
    let after_bounds = undo_segment(&after_verdict, 1).unwrap();
    assert_eq!(find(&after_bounds, 1, 1).point_entree, 10);
    assert!(!has_bounds_edit(&after_bounds, 1));
}

#[test]
fn merge_drops_the_edit_of_its_result_and_undo_restores_it() {
    let edited = set_bounds(&reference_case(), 1, 1, 8, 24, &measure).unwrap();
    let merged = merge_segment(&edited, 2).unwrap();

    // Le segment fusionné est un segment neuf : il ne porte pas l'édition de
    // bornes d'un camp renuméroté.
    assert!(merged.passages.iter().all(|p| p.bornes_avant.is_none()));

    // Annuler la fusion réinstalle l'instantané d'avant — édition comprise.
    let back = undo_segment(&merged, 1).unwrap();
    assert!(has_bounds_edit(&back, 1));
    assert_eq!(find(&back, 1, 1).point_entree, 8);

    // Et l'édition se défait alors à son tour.
    let restored = undo_segment(&back, 1).unwrap();
    assert_eq!(find(&restored, 1, 1).point_entree, 10);
    assert!(!has_bounds_edit(&restored, 1));
}
