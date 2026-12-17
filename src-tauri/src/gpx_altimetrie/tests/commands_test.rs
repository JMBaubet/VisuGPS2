//! Tests des implémentations de commandes Altimétrie : détection, aperçu sans
//! écriture, sauvegarde et génération automatique best-effort.

use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::gpx_altimetrie::commands::{
    backfill_climb_count, backfill_dplus, detect_impl, detect_impl_variant, generate_status,
    generate_status_variant, positive_gain, read_raw_points, rebuild_impl,
    save_examination_impl_variant, save_impl, save_impl_variant,
};
use crate::gpx_altimetrie::file;
use crate::gpx_altimetrie::types::{
    AltimetrieClimbEdit, AltimetrieMergedPartEdit, AltimetrieParams,
};
use crate::gpx_audit::export::iso_now;
use crate::import_gpx::{
    get_traces_path, load_registry, save_registry, Point3D, TraceMetadata, TraceStats,
};

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/gpx_multiride/tests/fixtures/poggio.gpx")
}

fn temp_mode_dir() -> PathBuf {
    std::env::temp_dir().join(format!("visugps2-altimetrie-commandes-{}", Uuid::new_v4()))
}

fn copy_fixture(mode_dir: &Path, trace_id: &str) -> PathBuf {
    let trace_dir = mode_dir.join("traces").join(trace_id);
    std::fs::create_dir_all(&trace_dir).expect("dossier de trace");
    let destination = trace_dir.join("poggio.gpx");
    std::fs::copy(fixture_path(), &destination).expect("copie de la fixture");
    destination
}

fn cleanup(mode_dir: &Path) {
    let _ = std::fs::remove_dir_all(mode_dir);
}

fn manual_climb(id: u32, start_km: f64, end_km: f64) -> AltimetrieClimbEdit {
    AltimetrieClimbEdit {
        id,
        start_km,
        end_km,
        is_merged: false,
        is_separated: false,
        group_id: None,
        merged_parts: None,
        fallback: false,
        valide: false,
        origin_key: None,
    }
}

/// Écrit une entrée de registre minimale pour la trace, avec l'état de
/// validation demandé.
fn seed_registry(mode_dir: &Path, trace_id: &str, validated: bool) {
    let trace = TraceMetadata {
        id: trace_id.to_string(),
        name: "Trace de test".to_string(),
        source: "Test".to_string(),
        source_url: None,
        activity_type: None,
        filename: "poggio.gpx".to_string(),
        import_date: "2026-01-01T00:00:00Z".to_string(),
        stats: TraceStats {
            start_point: Point3D {
                lat: 45.0,
                lon: 2.0,
                alt: None,
            },
            end_point: Point3D {
                lat: 45.0,
                lon: 2.1,
                alt: None,
            },
            distance_m: 1000.0,
            positive_elevation_m: 0.0,
            negative_elevation_m: 0.0,
            alt_min_m: None,
            alt_max_m: None,
            points_count: 2,
            duration_s: None,
        },
        hash: "sha256:test".to_string(),
        favorite: false,
        is_displayed: false,
        audit_status: "clean".to_string(),
        audit_archived: false,
        multiride_status: None,
        multiride_complete: None,
        communes_completed: false,
        communes_status: None,
        altimetrie_validated: validated,
        altimetrie_climb_count: None,
        altimetrie_validated_climb_count: None,
        altimetrie_dplus_m: None,
        tunnels_status: None,
        tunnels_count: None,
        tunnels_validated_count: None,
        alternative: None,
        weather_updated_at: None,
    };
    save_registry(&get_traces_path(mode_dir), &[trace]).expect("écriture du registre");
}

fn registry_validated(mode_dir: &Path) -> bool {
    load_registry(&get_traces_path(mode_dir))[0].altimetrie_validated
}

fn registry_climb_count(mode_dir: &Path) -> Option<u32> {
    load_registry(&get_traces_path(mode_dir))[0].altimetrie_climb_count
}

fn registry_validated_climb_count(mode_dir: &Path) -> Option<u32> {
    load_registry(&get_traces_path(mode_dir))[0].altimetrie_validated_climb_count
}

fn registry_dplus(mode_dir: &Path) -> Option<f64> {
    load_registry(&get_traces_path(mode_dir))[0].altimetrie_dplus_m
}

/// Prépare une alternative publiée : registre, GPX principal et GPX alternatif.
fn setup_alternative(mode_dir: &Path, trace_id: &str) -> PathBuf {
    copy_fixture(mode_dir, trace_id);
    seed_registry(mode_dir, trace_id, false);
    let alt_dir = crate::import_gpx::alternative_dir(mode_dir, trace_id);
    std::fs::create_dir_all(&alt_dir).expect("dossier alternatif");
    let alt_gpx = alt_dir.join("alternative.gpx");
    std::fs::copy(fixture_path(), &alt_gpx).expect("copie de la fixture alternative");
    alt_gpx
}

#[test]
fn positive_gain_sums_only_the_ascending_steps() {
    let profile: Vec<crate::gpx_altimetrie::types::AltimetrieProfilePoint> = [100.0, 110.0, 105.0, 130.0]
        .into_iter()
        .enumerate()
        .map(|(index, ele)| crate::gpx_altimetrie::types::AltimetrieProfilePoint {
            d: index as f64 * 50.0,
            ele,
            lat: 0.0,
            lon: 0.0,
        })
        .collect();

    assert!((positive_gain(&profile) - 35.0).abs() < 1e-9, "+10 puis +25");
    assert_eq!(positive_gain(&[]), 0.0);
}

#[test]
fn detect_persists_the_smoothed_dplus() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-dplus";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    seed_registry(&mode_dir, trace_id, false);

    let detected = detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-12-02T08:00:00Z",
    )
    .expect("détection");

    let expected = positive_gain(&detected.profile);
    assert!(expected > 0.0, "le profil de la fixture porte du dénivelé");
    let stored = registry_dplus(&mode_dir).expect("D+ persisté");
    assert!((stored - expected).abs() < 1e-9);

    cleanup(&mode_dir);
}

#[test]
fn backfill_fills_the_dplus_of_an_existing_analysis() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-backfill-dplus";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    seed_registry(&mode_dir, trace_id, false);

    let detected = detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-12-02T08:10:00Z",
    )
    .expect("détection");

    // Simule un registre antérieur au champ.
    let traces_path = get_traces_path(&mode_dir);
    let mut registry = load_registry(&traces_path);
    registry[0].altimetrie_dplus_m = None;
    save_registry(&traces_path, &registry).expect("écriture du registre");

    backfill_dplus(&mode_dir);

    let stored = registry_dplus(&mode_dir).expect("D+ rattrapé");
    assert!((stored - positive_gain(&detected.profile)).abs() < 1e-9);

    cleanup(&mode_dir);
}

#[test]
fn read_raw_points_extracts_elevations() {
    let points = read_raw_points(&fixture_path()).expect("lecture de la fixture");
    assert!(points.len() > 100);
    assert!(points.iter().all(|point| point.ele.is_finite()));

    assert!(
        read_raw_points(Path::new("/ce/fichier/nexiste/pas.gpx")).is_err(),
        "un GPX absent doit être refusé"
    );
}

#[test]
fn detect_writes_and_loads_the_file() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-detect";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();

    let detected = detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:00:00Z",
    )
    .expect("détection");

    let path = file::file_path(&mode_dir, trace_id);
    let loaded = file::load_file(&path, trace_id).expect("relecture");
    assert_eq!(loaded, detected);
    assert_eq!(loaded.updated_at, "2026-10-19T12:00:00Z");
    assert!(loaded.profile.len() >= 2);
    assert!(!loaded.segments.is_empty());

    cleanup(&mode_dir);
}

#[test]
fn preview_does_not_write_and_save_writes() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-save";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    let path = file::file_path(&mode_dir, trace_id);

    let detected = detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:00:00Z",
    )
    .expect("détection");
    let before = std::fs::read_to_string(&path).expect("contenu initial");

    let total_km = detected.trace.total_distance_m / 1_000.0;
    let climb = manual_climb(1, total_km * 0.1, total_km * 0.2);

    let preview = rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &detected.params,
        &detected.updated_at,
        &[climb.clone()],
        false,
    )
    .expect("aperçu");
    assert_eq!(preview.updated_at, detected.updated_at);
    assert_eq!(preview.climbs.len(), 1);
    assert!(
        std::fs::read_to_string(&path).expect("contenu après aperçu") == before,
        "l'aperçu ne doit rien écrire"
    );

    let saved = rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &detected.params,
        "2026-10-19T13:00:00Z",
        &[climb],
        true,
    )
    .expect("sauvegarde");
    assert_eq!(saved.updated_at, "2026-10-19T13:00:00Z");

    let reloaded = file::load_file(&path, trace_id).expect("relecture après sauvegarde");
    assert_eq!(reloaded.updated_at, "2026-10-19T13:00:00Z");
    assert_eq!(reloaded.climbs.len(), 1);
    assert!(reloaded.climbs[0].end_km > reloaded.climbs[0].start_km);

    cleanup(&mode_dir);
}

#[test]
fn separated_group_and_merged_edits_are_projected() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-groups";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();

    let detected = detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:00:00Z",
    )
    .expect("détection");
    let total_km = detected.trace.total_distance_m / 1_000.0;

    let member_a = AltimetrieClimbEdit {
        id: 101,
        start_km: total_km * 0.1,
        end_km: total_km * 0.2,
        is_merged: false,
        is_separated: true,
        group_id: Some(7),
        merged_parts: None,
        fallback: false,
        valide: false,
        origin_key: None,
    };
    let member_b = AltimetrieClimbEdit {
        id: 102,
        start_km: total_km * 0.3,
        end_km: total_km * 0.4,
        is_merged: false,
        is_separated: true,
        group_id: Some(7),
        merged_parts: None,
        fallback: false,
        valide: false,
        origin_key: None,
    };

    let separated = rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &detected.params,
        &detected.updated_at,
        &[member_a, member_b],
        false,
    )
    .expect("aperçu du groupe séparé");

    assert_eq!(separated.climbs.len(), 2);
    assert!(separated
        .climbs
        .iter()
        .all(|climb| climb.is_separated
            && !climb.is_merged
            && climb.group_id == Some(7)));

    let merged_edit = AltimetrieClimbEdit {
        id: 101,
        start_km: total_km * 0.1,
        end_km: total_km * 0.4,
        is_merged: true,
        is_separated: false,
        group_id: None,
        merged_parts: Some(vec![
            AltimetrieMergedPartEdit {
                start_km: total_km * 0.1,
                end_km: total_km * 0.2,
                origin_key: None,
            },
            AltimetrieMergedPartEdit {
                start_km: total_km * 0.3,
                end_km: total_km * 0.4,
                origin_key: None,
            },
        ]),
        fallback: false,
        valide: false,
        origin_key: None,
    };

    let merged = rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &detected.params,
        &detected.updated_at,
        &[merged_edit],
        false,
    )
    .expect("aperçu de la fusion");

    assert_eq!(merged.climbs.len(), 1);
    let climb = &merged.climbs[0];
    assert!(climb.is_merged);
    assert!(!climb.is_separated);
    assert_eq!(climb.group_id, None);
    assert_eq!(climb.merged_count, 1);
    let parts = climb.merged_parts.as_ref().expect("sous-montées");
    assert_eq!(parts.len(), 2);

    cleanup(&mode_dir);
}

#[test]
fn generate_status_is_best_effort_and_invalidates_a_stale_file() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-generate";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    let path = file::file_path(&mode_dir, trace_id);

    assert!(generate_status(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        params.clone()
    ));
    assert!(file::load_file(&path, trace_id).is_some());

    // GPX disparu : la génération échoue sans panique et retire le fichier
    // périmé, ce qui force une nouvelle tentative à l'ouverture de la vue.
    std::fs::remove_file(&gpx_path).expect("suppression du GPX");
    assert!(!generate_status(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        params
    ));
    assert!(file::load_file(&path, trace_id).is_none());

    cleanup(&mode_dir);
}

#[test]
fn save_marks_the_analysis_validated() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-save-validee";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    seed_registry(&mode_dir, trace_id, false);

    detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:00:00Z",
    )
    .expect("détection");
    assert!(
        !registry_validated(&mode_dir),
        "une détection ne vaut pas validation"
    );

    save_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:05:00Z",
        &[manual_climb(1, 1.0, 2.0)],
    )
    .expect("sauvegarde");

    assert!(
        registry_validated(&mode_dir),
        "une sauvegarde utilisateur doit valider l'altimétrie"
    );
    assert_eq!(
        registry_climb_count(&mode_dir),
        Some(1),
        "le nombre de montées sauvegardées doit être persisté"
    );

    cleanup(&mode_dir);
}

#[test]
fn examination_records_markers_without_validating_the_analysis() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-examen";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    seed_registry(&mode_dir, trace_id, false);

    detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:00:00Z",
    )
    .expect("détection");
    assert_eq!(
        registry_validated_climb_count(&mode_dir),
        Some(0),
        "une détection ne valide aucune montée"
    );

    let mut first = manual_climb(1, 1.0, 2.0);
    first.valide = true;
    let second = manual_climb(2, 3.0, 4.0);

    let file = save_examination_impl_variant(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:05:00Z",
        &[first, second],
        None,
    )
    .expect("enregistrement des marqueurs");

    assert!(
        !registry_validated(&mode_dir),
        "l'enregistrement d'un marqueur ne vaut pas validation globale"
    );
    assert_eq!(registry_climb_count(&mode_dir), Some(2));
    assert_eq!(
        registry_validated_climb_count(&mode_dir),
        Some(1),
        "la somme des validations individuelles est persistée"
    );
    assert_eq!(file.climbs.iter().filter(|climb| climb.valide).count(), 1);

    let persisted = file::load_file(
        &file::file_path(&mode_dir, trace_id),
        trace_id,
    )
    .expect("fichier persisté");
    assert_eq!(
        persisted.climbs.iter().filter(|climb| climb.valide).count(),
        1,
        "le marqueur doit survivre en disque"
    );

    cleanup(&mode_dir);
}

#[test]
fn backfill_restores_validated_climb_count() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-backfill-examen";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    seed_registry(&mode_dir, trace_id, false);

    detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:00:00Z",
    )
    .expect("détection");
    let mut first = manual_climb(1, 1.0, 2.0);
    first.valide = true;
    let second = manual_climb(2, 3.0, 4.0);
    save_examination_impl_variant(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:05:00Z",
        &[first, second],
        None,
    )
    .expect("enregistrement des marqueurs");

    // Simule un registre antérieur aux compteurs.
    let mut trace = load_registry(&get_traces_path(&mode_dir))[0].clone();
    trace.altimetrie_climb_count = None;
    trace.altimetrie_validated_climb_count = None;
    save_registry(&get_traces_path(&mode_dir), &[trace]).expect("registre");

    backfill_climb_count(&mode_dir);

    assert_eq!(registry_climb_count(&mode_dir), Some(2));
    assert_eq!(registry_validated_climb_count(&mode_dir), Some(1));

    cleanup(&mode_dir);
}

#[test]
fn detect_invalidates_a_previous_validation() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-recalcul";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    seed_registry(&mode_dir, trace_id, true);

    detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:10:00Z",
    )
    .expect("recalcul");

    assert!(
        !registry_validated(&mode_dir),
        "un recalcul produit une analyse que l'opérateur n'a pas validée"
    );
    assert!(
        registry_climb_count(&mode_dir).is_some(),
        "le recalcul doit mettre à jour le nombre de montées"
    );

    cleanup(&mode_dir);
}

#[test]
fn backfill_fills_the_climb_count_of_a_validated_analysis() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-backfill-montees";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();
    seed_registry(&mode_dir, trace_id, true);

    let detected = detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:20:00Z",
    )
    .expect("détection");

    // Simule un registre antérieur : validé, mais compteur inconnu.
    let traces_path = get_traces_path(&mode_dir);
    let mut registry = load_registry(&traces_path);
    registry[0].altimetrie_validated = true;
    registry[0].altimetrie_climb_count = None;
    save_registry(&traces_path, &registry).expect("écriture du registre");

    backfill_climb_count(&mode_dir);

    assert_eq!(
        registry_climb_count(&mode_dir),
        Some(detected.climbs.len() as u32),
        "le rattrapage doit persister le nombre de montées du fichier"
    );

    cleanup(&mode_dir);
}

/// Le marqueur d'examen est un fait de l'utilisateur : la reconstruction le
/// recopie et la sauvegarde le persiste. Sans cela, déplacer une borne d'une
/// autre montée obligerait à revalider celle-ci.
#[test]
fn the_validated_marker_survives_a_rebuild_and_a_save() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-valide";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();

    let detected = detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:00:00Z",
    )
    .expect("détection");
    let total_km = detected.trace.total_distance_m / 1_000.0;

    let mut approved = manual_climb(1, total_km * 0.1, total_km * 0.2);
    approved.valide = true;
    let pending = manual_climb(2, total_km * 0.4, total_km * 0.5);

    let preview = rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &detected.params,
        &detected.updated_at,
        &[approved.clone(), pending.clone()],
        false,
    )
    .expect("aperçu");
    let preview_flags: Vec<bool> = preview.climbs.iter().map(|climb| climb.valide).collect();
    assert_eq!(preview_flags, vec![true, false], "l'aperçu doit garder le marqueur");

    rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &detected.params,
        "2026-10-19T13:00:00Z",
        &[approved, pending],
        true,
    )
    .expect("sauvegarde");

    let loaded = file::load_file(&file::file_path(&mode_dir, trace_id), trace_id)
        .expect("relecture du fichier");
    let loaded_flags: Vec<bool> = loaded.climbs.iter().map(|climb| climb.valide).collect();
    assert_eq!(loaded_flags, vec![true, false], "la sauvegarde doit le persister");

    cleanup(&mode_dir);
}

/// Les bornes **demandées** sont conservées telles quelles, même entre deux
/// échantillons de l'analyse (50 m).
///
/// C'est le contrat de l'édition : le front accroche la borne aux points de la
/// trace, bien plus fins que la grille altimétrique ; l'aperçu ne doit pas la
/// ramener au point d'échantillon suivant. Les métriques (D+, pente, altitudes)
/// se lisent, elles, sur les échantillons encadrants.
#[test]
fn preview_preserves_the_requested_bounds_between_samples() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-bornes";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let params = AltimetrieParams::default();

    let detected = detect_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &params,
        "2026-10-19T12:00:00Z",
    )
    .expect("détection");
    let total_km = detected.trace.total_distance_m / 1_000.0;

    // Valeurs volontairement hors grille d'échantillonnage (pas de 50 m).
    let valley = (total_km * 0.1 + 0.003 * 1.37 * 10.0).min(total_km * 0.2);
    let summit = (total_km * 0.2 + 0.0041).min(total_km * 0.3);
    let climb = manual_climb(1, valley, summit);

    let preview = rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        "poggio.gpx",
        &detected.params,
        &detected.updated_at,
        &[climb.clone()],
        false,
    )
    .expect("aperçu");

    // Le fichier arrondit au décimètre : la borne n'est pas ramenée pour autant
    // à l'échantillon suivant (l'écart serait alors de plusieurs dizaines de m).
    let edited = &preview.climbs[0];
    assert!(
        (edited.start_km - valley).abs() < 1e-4,
        "borne de vallée : {:.4} au lieu de {:.4}",
        edited.start_km,
        valley
    );
    assert!(
        (edited.end_km - summit).abs() < 1e-4,
        "borne de sommet : {:.4} au lieu de {:.4}",
        edited.end_km,
        summit
    );
    assert!(edited.d_plus_m >= 0.0, "les métriques restent calculées");

    cleanup(&mode_dir);
}

#[test]
fn variant_detection_writes_the_alternative_file_and_meta() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-alt-detect";
    let alt_gpx = setup_alternative(&mode_dir, trace_id);

    let detected = detect_impl_variant(
        &mode_dir,
        trace_id,
        &alt_gpx,
        "alternative.gpx",
        &AltimetrieParams::default(),
        &iso_now(),
        Some("alternative"),
    )
    .expect("détection alternative");

    assert!(
        file::file_path_variant(&mode_dir, trace_id, Some("alternative")).exists(),
        "fichier alternatif écrit"
    );
    assert!(
        !file::file_path(&mode_dir, trace_id).exists(),
        "le fichier principal ne doit pas être créé"
    );

    let registry = load_registry(&get_traces_path(&mode_dir));
    let meta = registry[0]
        .alternative
        .as_ref()
        .expect("méta alternative créée");
    assert!(!meta.altimetrie_validated);
    assert_eq!(
        meta.altimetrie_climb_count,
        Some(detected.climbs.len() as u32)
    );
    assert!(meta.dplus_m.is_some());
    // La principale n'est pas touchée.
    assert!(!registry[0].altimetrie_validated);
    assert_eq!(registry[0].altimetrie_climb_count, None);
    assert_eq!(registry[0].altimetrie_dplus_m, None);

    cleanup(&mode_dir);
}

#[test]
fn variant_save_validates_only_the_alternative_meta() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-alt-save";
    let alt_gpx = setup_alternative(&mode_dir, trace_id);
    let params = AltimetrieParams::default();

    let detected = detect_impl_variant(
        &mode_dir,
        trace_id,
        &alt_gpx,
        "alternative.gpx",
        &params,
        &iso_now(),
        Some("alternative"),
    )
    .expect("détection alternative");
    let climbs: Vec<AltimetrieClimbEdit> = detected
        .climbs
        .iter()
        .map(|climb| manual_climb(climb.id, climb.start_km, climb.end_km))
        .collect();

    save_impl_variant(
        &mode_dir,
        trace_id,
        &alt_gpx,
        "alternative.gpx",
        &params,
        &iso_now(),
        &climbs,
        Some("alternative"),
    )
    .expect("sauvegarde alternative");

    let registry = load_registry(&get_traces_path(&mode_dir));
    let meta = registry[0]
        .alternative
        .as_ref()
        .expect("méta alternative");
    assert!(meta.altimetrie_validated);
    assert_eq!(meta.altimetrie_climb_count, Some(climbs.len() as u32));
    assert!(!registry[0].altimetrie_validated);
    assert_eq!(registry[0].altimetrie_climb_count, None);

    cleanup(&mode_dir);
}

#[test]
fn variant_generation_replaces_a_stale_alternative_file() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-alt-generate";
    let alt_gpx = setup_alternative(&mode_dir, trace_id);
    let path = file::file_path_variant(&mode_dir, trace_id, Some("alternative"));
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dossier");
    std::fs::write(&path, "{}").expect("fichier périmé");

    assert!(generate_status_variant(
        &mode_dir,
        trace_id,
        &alt_gpx,
        "alternative.gpx",
        AltimetrieParams::default(),
        Some("alternative"),
    ));

    let loaded = file::load_file(&path, trace_id).expect("fichier régénéré");
    assert!(!loaded.profile.is_empty(), "profil présent");

    cleanup(&mode_dir);
}

#[test]
fn saving_a_deleted_climb_records_a_tombstone() {
    let mode_dir = temp_mode_dir();
    let trace_id = "trace-tombstone";
    let gpx_path = copy_fixture(&mode_dir, trace_id);
    let (source, points) = ("poggio.gpx", read_raw_points(&gpx_path).expect("points"));
    let distances = crate::gpx_altimetrie::identity::raw_distances(&points);
    let total_km = distances[distances.len() - 1] / 1_000.0;
    let params = AltimetrieParams::default();

    let first = manual_climb(1, total_km * 0.1, total_km * 0.2);
    let second = manual_climb(2, total_km * 0.3, total_km * 0.4);
    rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        source,
        &params,
        "2026-10-19T12:00:00Z",
        &[first, second],
        true,
    )
    .expect("première sauvegarde");

    let path = file::file_path(&mode_dir, trace_id);
    let stored = file::load_file(&path, trace_id).expect("fichier relu");
    assert_eq!(stored.climbs.len(), 2);
    let kept = stored.climbs[0].clone();
    let removed_key = stored.climbs[1]
        .origin_key
        .clone()
        .expect("clé de la montée supprimée");

    rebuild_impl(
        &mode_dir,
        trace_id,
        &gpx_path,
        source,
        &params,
        "2026-10-19T13:00:00Z",
        &[AltimetrieClimbEdit {
            id: kept.id,
            start_km: kept.start_km,
            end_km: kept.end_km,
            is_merged: false,
            is_separated: false,
            group_id: None,
            merged_parts: None,
            fallback: false,
            valide: false,
            origin_key: kept.origin_key.clone(),
        }],
        true,
    )
    .expect("seconde sauvegarde");

    let saved = file::load_file(&path, trace_id).expect("fichier après suppression");
    assert_eq!(
        saved.deleted_origin_keys,
        vec![removed_key],
        "la montée supprimée est tombstonée"
    );

    cleanup(&mode_dir);
}
