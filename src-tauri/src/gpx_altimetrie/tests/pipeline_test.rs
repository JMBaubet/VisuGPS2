//! Tests du pipeline altimétrique : profils synthétiques, helpers de
//! prétraitement et trace réelle de fixture.

use std::f64::consts::PI;
use std::fs::File;
use std::io::BufReader;

use crate::gpx_altimetrie::pipeline::{
    anchored_moving_average, build_file, despike_altitude, detect, plateau_correct, RawPoint,
};
use crate::gpx_altimetrie::types::{
    AltimetrieClimb, AltimetrieClimbEdit, AltimetrieFile, AltimetrieMergedPartEdit,
    AltimetrieParams, FILE_VERSION,
};

const LAT0: f64 = 45.0;
const LON0: f64 = 6.0;
const EARTH_RADIUS_M: f64 = 6_371_000.0;

fn point_at(x_m: f64, ele: f64) -> RawPoint {
    let meters_per_degree = EARTH_RADIUS_M * LAT0.to_radians().cos() * PI / 180.0;
    RawPoint {
        lat: LAT0,
        lon: LON0 + x_m / meters_per_degree,
        ele,
    }
}

fn track(total_m: f64, step_m: f64, elevation: impl Fn(f64) -> f64) -> Vec<RawPoint> {
    let count = (total_m / step_m).floor() as usize;
    (0..=count)
        .map(|i| {
            let x = i as f64 * step_m;
            point_at(x, elevation(x))
        })
        .collect()
}

fn detect_with(points: &[RawPoint], params: &AltimetrieParams) -> AltimetrieFile {
    detect(
        points,
        params,
        "trace-test",
        "trace.gpx",
        "2026-10-19T12:00:00Z",
    )
    .expect("détection altimétrique")
}

fn detect_default(points: &[RawPoint]) -> AltimetrieFile {
    detect_with(points, &AltimetrieParams::default())
}

/// Passe d'une montée du fichier à la forme éditable envoyée au backend.
fn edit_of(climb: &AltimetrieClimb) -> AltimetrieClimbEdit {
    AltimetrieClimbEdit {
        id: climb.id,
        start_km: climb.start_km,
        end_km: climb.end_km,
        is_merged: climb.is_merged,
        is_separated: climb.is_separated,
        group_id: climb.group_id,
        merged_parts: climb.merged_parts.as_ref().map(|parts| {
            parts
                .iter()
                .map(|part| AltimetrieMergedPartEdit {
                    start_km: part.start_km,
                    end_km: part.end_km,
                    origin_key: part.origin_key.clone(),
                })
                .collect()
        }),
        fallback: climb.fallback,
        valide: climb.valide,
        origin_key: climb.origin_key.clone(),
    }
}

/// Une montée fusionnée est décrite par son enveloppe **et** ses sous-montées :
/// l'enveloppe doit être exactement l'union des parties, sinon la séparation
/// produit une étendue que la refusion ne redonne pas.
fn assert_merged_bounds_are_the_union(file: &AltimetrieFile) {
    for climb in &file.climbs {
        let Some(parts) = &climb.merged_parts else {
            assert!(
                !climb.is_merged,
                "montée marquée fusionnée sans sous-montées : {climb:?}"
            );
            continue;
        };
        assert!(climb.is_merged);
        assert!(
            parts.len() >= 2,
            "une fusion n'a pas deux parties : {climb:?}"
        );
        let first = &parts[0];
        let last = parts.last().expect("au moins deux parties");
        assert_eq!(
            first.start_km, climb.start_km,
            "le début de l'enveloppe doit être celui de la première partie"
        );
        assert_eq!(
            last.end_km, climb.end_km,
            "la fin de l'enveloppe doit être celle de la dernière partie"
        );
        for part in parts {
            assert!(
                part.start_km >= climb.start_km && part.end_km <= climb.end_km,
                "sous-montée {part:?} hors de l'enveloppe {:?}",
                (climb.start_km, climb.end_km)
            );
            assert!(part.end_km > part.start_km, "sous-montée vide : {part:?}");
        }
    }
}

/// Approche descendante, montée de 2 km à 5 %, puis descente : le sommet est
/// explicite et la montée ne se prolonge pas dans un replat.
fn single_climb_elevation(x: f64) -> f64 {
    if x < 1_000.0 {
        1_100.0 - x * 0.1
    } else if x < 3_000.0 {
        1_000.0 + (x - 1_000.0) * 0.05
    } else {
        1_100.0 - (x - 3_000.0) * 0.02
    }
}

/// Deux montées à 6 %, séparées par une descente de 1,6 km à −2 % : fusionnées,
/// elles restent sous les 3 % requis au-delà du kilomètre. C'est le cas de
/// **fallback** — la montée est ramenée à sa meilleure sous-montée.
fn two_climbs_elevation(x: f64) -> f64 {
    if x < 1_000.0 {
        1_000.0
    } else if x < 2_000.0 {
        1_000.0 + (x - 1_000.0) * 0.06
    } else if x < 3_600.0 {
        1_060.0 - (x - 2_000.0) * 0.02
    } else if x < 4_600.0 {
        1_028.0 + (x - 3_600.0) * 0.06
    } else {
        1_088.0
    }
}

/// Deux montées à 7 %, séparées par une courte descente de 600 m à −2 % :
/// fusionnées, elles restent au-dessus du seuil de signification.
fn two_close_climbs_elevation(x: f64) -> f64 {
    if x < 1_000.0 {
        1_000.0
    } else if x < 2_000.0 {
        1_000.0 + (x - 1_000.0) * 0.07
    } else if x < 2_600.0 {
        1_070.0 - (x - 2_000.0) * 0.02
    } else if x < 3_600.0 {
        1_058.0 + (x - 2_600.0) * 0.07
    } else {
        1_128.0
    }
}

#[test]
fn flat_profile_has_no_climb_and_one_plateau_segment() {
    let points = track(5_000.0, 10.0, |_| 1_000.0);
    let file = detect_default(&points);

    assert!(file.climbs.is_empty(), "aucune montée attendue : {:?}", file.climbs);
    assert!(!file.segments.is_empty());
    assert!(file.segments.iter().all(|segment| segment.category_id == "pl"));
    assert!(file.segments.iter().all(|segment| segment.d_plus_m == 0.0));
    assert_eq!(file.version, FILE_VERSION);
    assert_eq!(file.trace_id, "trace-test");
    assert!(file.profile.len() >= 2);
    assert!((file.trace.total_distance_m - 5_000.0).abs() < 20.0);
}

#[test]
fn single_climb_is_detected_with_coherent_metrics() {
    let points = track(5_000.0, 10.0, single_climb_elevation);
    let file = detect_default(&points);

    assert_eq!(file.climbs.len(), 1, "une montée attendue : {:?}", file.climbs);
    let climb = &file.climbs[0];
    let length = climb.end_km - climb.start_km;

    assert!(length > 1.5 && length < 2.5, "longueur {length}");
    assert!(
        climb.d_plus_m > 80.0 && climb.d_plus_m < 120.0,
        "D+ {}",
        climb.d_plus_m
    );
    assert!(
        climb.avg_slope_pct > 3.5 && climb.avg_slope_pct < 6.5,
        "pente {}",
        climb.avg_slope_pct
    );
    assert!(!climb.is_merged);
    assert!(!climb.is_separated);
    assert!(file
        .segments
        .iter()
        .any(|segment| segment.category_id == "up1" || segment.category_id == "up2"));
}

/// Un sommet étroit à l'arrivée d'une montée ne doit pas produire un pic
/// d'un point dans le profil affiché : les bornes ne sont plus ancrées sur
/// l'altitude brute.
#[test]
fn climb_boundaries_are_not_anchored_on_raw_altitude() {
    fn narrow_summit(x: f64) -> f64 {
        if x < 1_000.0 {
            900.0
        } else if x < 3_000.0 {
            900.0 + (x - 1_000.0) * 0.05
        } else if x < 3_150.0 {
            1_000.0 + (x - 3_000.0) * 0.4
        } else if x < 3_300.0 {
            1_060.0 - (x - 3_150.0) * 0.4
        } else {
            1_000.0 - (x - 3_300.0) * 0.05
        }
    }

    let points = track(6_000.0, 10.0, narrow_summit);
    let file = detect_default(&points);

    assert!(!file.climbs.is_empty(), "une montée attendue");
    for climb in &file.climbs {
        let start_m = climb.start_km * 1_000.0;
        let end_m = climb.end_km * 1_000.0;
        for pair in file.profile.windows(2) {
            if pair[1].d < start_m || pair[0].d > end_m + 50.0 {
                continue;
            }
            let jump = (pair[1].ele - pair[0].ele).abs();
            assert!(
                jump < 10.0,
                "saut de {jump:.1} m entre {} et {} m",
                pair[0].d,
                pair[1].d
            );
        }
    }
}

#[test]
fn separated_climbs_are_merged_when_the_gap_is_below_the_threshold() {
    let points = track(6_000.0, 10.0, two_close_climbs_elevation);
    let params = AltimetrieParams {
        ecart_fusion: 2_000.0,
        ..AltimetrieParams::default()
    };
    let file = detect_with(&points, &params);

    let merged = file
        .climbs
        .iter()
        .find(|climb| climb.is_merged)
        .expect("une montée fusionnée attendue");
    let parts = merged
        .merged_parts
        .as_ref()
        .expect("les sous-montées doivent être conservées");

    assert!(parts.len() >= 2, "sous-montées : {parts:?}");
    assert_eq!(merged.merged_count as usize, parts.len() - 1);
    assert!(parts.iter().all(|part| part.end_km > part.start_km));
    // L'enveloppe est l'union des sous-montées : c'est ce qui rend séparation
    // et refusion idempotentes.
    assert_merged_bounds_are_the_union(&file);
}

/// Une enveloppe rétrécie rogne les sous-montées : la partie qui sort disparaît
/// (la montée cesse alors d'être fusionnée), celle qui déborde est ramenée aux
/// bornes demandées.
#[test]
fn rebuild_clips_merged_parts_to_the_requested_envelope() {
    let points = track(6_000.0, 10.0, two_close_climbs_elevation);
    let merged_params = AltimetrieParams {
        ecart_fusion: 2_000.0,
        ..AltimetrieParams::default()
    };
    let detected = detect_with(&points, &merged_params);
    let merged = detected
        .climbs
        .iter()
        .find(|climb| climb.is_merged)
        .expect("une montée fusionnée attendue")
        .clone();

    // Enveloppe ramenée dans la première sous-montée : la seconde est écartée,
    // il ne reste qu'une partie, donc plus de fusion.
    let mut single = edit_of(&merged);
    single.end_km = single.start_km + 0.5;
    let rebuilt = build_file(
        &points,
        &merged_params,
        "trace-test",
        "trace.gpx",
        "2026-10-19T12:00:00Z",
        &[single],
    )
    .expect("reconstruction");
    let climb = &rebuilt.climbs[0];
    assert_eq!(climb.start_km, merged.start_km);
    assert!((climb.end_km - (merged.start_km + 0.5)).abs() < 1e-6);
    assert!(!climb.is_merged, "une seule partie ne fait pas une fusion");
    assert!(climb.merged_parts.is_none());
    assert_merged_bounds_are_the_union(&rebuilt);

    // Enveloppe coupée dans la seconde sous-montée : deux parties survivent, la
    // dernière est rognée et l'union vaut exactement l'enveloppe.
    let last_part = merged
        .merged_parts
        .as_ref()
        .and_then(|parts| parts.last())
        .expect("une dernière partie");
    let cut = last_part.start_km + (last_part.end_km - last_part.start_km) / 2.0;
    let mut truncated = edit_of(&merged);
    truncated.end_km = cut;
    let rebuilt = build_file(
        &points,
        &merged_params,
        "trace-test",
        "trace.gpx",
        "2026-10-19T12:00:00Z",
        &[truncated],
    )
    .expect("reconstruction");
    let climb = &rebuilt.climbs[0];
    assert!(climb.is_merged);
    assert_eq!(
        climb.end_km,
        climb.merged_parts.as_ref().unwrap().last().unwrap().end_km
    );
    assert_merged_bounds_are_the_union(&rebuilt);
}

/// Séparer une montée fusionnée puis refusionner ses membres redonne exactement
/// la même enveloppe : c'est l'invariant qui manquait.
#[test]
fn split_then_merge_gives_back_the_same_envelope() {
    let points = track(6_000.0, 10.0, two_close_climbs_elevation);
    let params = AltimetrieParams {
        ecart_fusion: 2_000.0,
        ..AltimetrieParams::default()
    };
    let detected = detect_with(&points, &params);
    let merged = detected
        .climbs
        .iter()
        .find(|climb| climb.is_merged)
        .expect("une montée fusionnée attendue")
        .clone();
    let parts = merged
        .merged_parts
        .as_ref()
        .expect("sous-montées")
        .clone();

    // Séparation : chaque sous-montée devient un membre du groupe.
    let mut next_id = detected.climbs.iter().map(|c| c.id).max().unwrap_or(0) + 1;
    let group_id = 900;
    let mut edits: Vec<AltimetrieClimbEdit> = detected
        .climbs
        .iter()
        .filter(|climb| climb.id != merged.id)
        .map(edit_of)
        .collect();
    for part in &parts {
        edits.push(AltimetrieClimbEdit {
            id: next_id,
            start_km: part.start_km,
            end_km: part.end_km,
            is_merged: false,
            is_separated: true,
            group_id: Some(group_id),
            merged_parts: None,
            fallback: false,
            valide: false,
            origin_key: part.origin_key.clone(),
        });
        next_id += 1;
    }
    let separated = build_file(
        &points,
        &params,
        "trace-test",
        "trace.gpx",
        "2026-10-19T12:00:00Z",
        &edits,
    )
    .expect("séparation");
    assert_merged_bounds_are_the_union(&separated);

    // Refusion des membres : l'union de leurs bornes courantes.
    let members: Vec<&AltimetrieClimb> = separated
        .climbs
        .iter()
        .filter(|climb| climb.group_id == Some(group_id))
        .collect();
    assert_eq!(members.len(), parts.len(), "les membres séparés");
    let mut edits: Vec<AltimetrieClimbEdit> = separated
        .climbs
        .iter()
        .filter(|climb| climb.group_id != Some(group_id))
        .map(edit_of)
        .collect();
    edits.push(AltimetrieClimbEdit {
        id: members[0].id,
        start_km: members[0].start_km,
        end_km: members[members.len() - 1].end_km,
        is_merged: true,
        is_separated: false,
        group_id: None,
        merged_parts: Some(
            members
                .iter()
                .map(|member| AltimetrieMergedPartEdit {
                    start_km: member.start_km,
                    end_km: member.end_km,
                    origin_key: member.origin_key.clone(),
                })
                .collect(),
        ),
        fallback: false,
        valide: false,
        origin_key: None,
    });
    let remerged = build_file(
        &points,
        &params,
        "trace-test",
        "trace.gpx",
        "2026-10-19T12:00:00Z",
        &edits,
    )
    .expect("refusion");
    assert_merged_bounds_are_the_union(&remerged);

    let climb = remerged
        .climbs
        .iter()
        .find(|climb| climb.is_merged)
        .expect("la montée refusionnée");
    assert!(
        (climb.start_km - merged.start_km).abs() < 1e-6,
        "début {} contre {}",
        climb.start_km,
        merged.start_km
    );
    assert!(
        (climb.end_km - merged.end_km).abs() < 1e-6,
        "fin {} contre {}",
        climb.end_km,
        merged.end_km
    );
}

/// Une montée fusionnée trop faible pour la règle de signification est ramenée
/// à sa meilleure sous-montée : les parties restées hors de l'enveloppe
/// retenue sont écartées, et la montée cesse d'être fusionnée.
#[test]
fn fallback_drops_the_parts_that_leave_the_envelope() {
    let points = track(6_000.0, 10.0, two_climbs_elevation);
    let params = AltimetrieParams {
        ecart_fusion: 2_000.0,
        ..AltimetrieParams::default()
    };
    let file = detect_with(&points, &params);

    assert_merged_bounds_are_the_union(&file);
    let climb = file.climbs.first().expect("une montée attendue");
    assert!(climb.fallback, "la sous-montée retenue doit être signalée");
    assert!(!climb.is_merged, "plus de fusion : {climb:?}");
    assert!(
        climb.merged_parts.is_none(),
        "aucune partie ne survit hors de l'enveloppe"
    );
    // La seconde rampe (à 3,6 km) sort de la sous-montée retenue : elle n'est
    // plus décrite par la montée.
    assert!(
        climb.end_km < 3.6,
        "fin {} : la seconde rampe est exclue",
        climb.end_km
    );
}

#[test]
fn segments_cover_the_whole_sampled_trace() {
    let points = track(5_000.0, 10.0, single_climb_elevation);
    let file = detect_default(&points);

    assert!(!file.segments.is_empty());
    assert_eq!(file.segments[0].start_km, 0.0);

    let last = file.segments.last().expect("au moins un segment");
    let sampled_km = file.trace.total_distance_sampled_m / 1_000.0;
    assert!(
        (last.end_km - sampled_km).abs() < 1e-3,
        "fin {} vs {}",
        last.end_km,
        sampled_km
    );

    for pair in file.segments.windows(2) {
        assert!(
            (pair[0].end_km - pair[1].start_km).abs() < 1e-6,
            "trou entre {:?} et {:?}",
            pair[0],
            pair[1]
        );
        assert!(pair[1].end_km >= pair[0].end_km);
    }
    assert!(file
        .segments
        .iter()
        .all(|segment| segment.end_km >= segment.start_km));
}

#[test]
fn anchored_smoothing_preserves_anchor_values() {
    let raw: Vec<f64> = (0..100)
        .map(|i| {
            let x = i as f64;
            1_000.0 + (x * 0.5).sin() * 10.0 + x * 0.2
        })
        .collect();
    let anchors = vec![10usize, 50, 90];
    let out = anchored_moving_average(&raw, &anchors, 10.0, 100.0, 20.0, true);

    for &anchor in &[0usize, 10, 50, 90, 99] {
        assert!(
            (out[anchor] - raw[anchor]).abs() < 1e-9,
            "ancre {anchor} : {} vs {}",
            out[anchor],
            raw[anchor]
        );
    }
}

#[test]
fn plateau_correction_interpolates_an_internal_flat_run() {
    let ele = vec![
        1_000.0, 1_002.0, 1_002.0, 1_002.0, 1_002.0, 1_002.0, 1_002.0, 1_002.0, 1_004.0,
    ];
    let (out, count) = plateau_correct(&ele, 6, 1.0);

    assert_eq!(count, 1);
    assert!((out[1] - 1_000.5).abs() < 1e-9);
    assert!((out[7] - 1_003.5).abs() < 1e-9);
}

#[test]
fn despike_replaces_an_isolated_altitude_pic() {
    let mut ele = vec![1_000.0; 20];
    ele[10] = 1_050.0;

    let (out, count) = despike_altitude(&ele, 5, 15.0);

    assert!(count >= 1);
    assert!((out[10] - 1_000.0).abs() < 1e-9);
    assert!(out.iter().all(|value| (value - 1_000.0).abs() < 1e-9));
}

#[test]
fn poggio_fixture_produces_a_coherent_file() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/gpx_multiride/tests/fixtures/poggio.gpx"
    );
    let file = File::open(path).expect("fixture poggio.gpx");
    let gpx = gpx::read(BufReader::new(file)).expect("GPX poggio");

    let mut points = Vec::new();
    for track in &gpx.tracks {
        for segment in &track.segments {
            for waypoint in &segment.points {
                if let Some(ele) = waypoint.elevation {
                    let point = waypoint.point();
                    points.push(RawPoint {
                        lat: point.y(),
                        lon: point.x(),
                        ele,
                    });
                }
            }
        }
    }
    assert!(points.len() > 100, "fixture trop courte");

    let file = detect(
        &points,
        &AltimetrieParams::default(),
        "poggio",
        "poggio.gpx",
        "2026-10-19T12:00:00Z",
    )
    .expect("détection poggio");

    assert_eq!(file.version, FILE_VERSION);
    assert!(file.profile.len() >= 2);
    assert!(!file.segments.is_empty());
    assert_eq!(file.trace.total_points, file.profile.len());
    assert!(file.profile.windows(2).all(|pair| pair[1].d >= pair[0].d));

    for climb in &file.climbs {
        assert!(climb.end_km > climb.start_km);
        assert!(climb.d_plus_m >= 0.0);
        assert!(climb.avg_slope_pct.is_finite());
    }
    for pair in file.climbs.windows(2) {
        assert!(
            pair[1].start_km >= pair[0].end_km - 1e-6,
            "montées chevauchantes : {:?} et {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn detection_assigns_origin_keys_and_edits_preserve_them() {
    let points = track(5_000.0, 10.0, single_climb_elevation);
    let detected = detect_default(&points);
    assert!(!detected.climbs.is_empty(), "une montée attendue");
    for climb in &detected.climbs {
        let key = climb.origin_key.as_deref().expect("clé d'origine");
        assert!(key.starts_with("cl:"), "clé inattendue : {key}");
    }

    let original = detected.climbs[0].clone();
    let mut edit = edit_of(&original);
    let length = edit.end_km - edit.start_km;
    edit.end_km -= length * 0.5;
    let rebuilt = build_file(
        &points,
        &AltimetrieParams::default(),
        "trace-test",
        "trace.gpx",
        "2026-10-19T12:00:00Z",
        &[edit],
    )
    .expect("reconstruction");
    assert_eq!(
        rebuilt.climbs[0].origin_key, original.origin_key,
        "une édition de borne ne change pas la clé d'origine"
    );
}

#[test]
fn a_merged_climb_has_a_composite_key_and_split_restores_part_keys() {
    let points = track(6_000.0, 10.0, two_close_climbs_elevation);
    let params = AltimetrieParams {
        ecart_fusion: 2_000.0,
        ..AltimetrieParams::default()
    };
    let detected = detect_with(&points, &params);
    let merged = detected
        .climbs
        .iter()
        .find(|climb| climb.is_merged)
        .expect("une montée fusionnée");
    let parts = merged.merged_parts.as_ref().expect("sous-montées");
    let mut part_keys: Vec<String> = parts
        .iter()
        .map(|part| part.origin_key.clone().expect("clé de partie"))
        .collect();
    part_keys.sort();
    let expected = format!("clm:[{}]", part_keys.join("|"));
    assert_eq!(merged.origin_key.as_deref(), Some(expected.as_str()));

    // Séparation : chaque membre reprend la clé de sa partie.
    let mut members = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        members.push(AltimetrieClimbEdit {
            id: 100 + index as u32,
            start_km: part.start_km,
            end_km: part.end_km,
            is_merged: false,
            is_separated: true,
            group_id: Some(500),
            merged_parts: None,
            fallback: false,
            valide: false,
            origin_key: part.origin_key.clone(),
        });
    }
    let separated = build_file(
        &points,
        &params,
        "trace-test",
        "trace.gpx",
        "2026-10-19T12:00:00Z",
        &members,
    )
    .expect("séparation");
    let mut separated_keys: Vec<String> = separated
        .climbs
        .iter()
        .map(|climb| climb.origin_key.clone().expect("clé du membre"))
        .collect();
    separated_keys.sort();
    assert_eq!(separated_keys, part_keys);

    // Refusion : la clé composite d'origine est reconstituée.
    let merged_edit = AltimetrieClimbEdit {
        id: 200,
        start_km: merged.start_km,
        end_km: merged.end_km,
        is_merged: true,
        is_separated: false,
        group_id: None,
        merged_parts: Some(
            parts
                .iter()
                .map(|part| AltimetrieMergedPartEdit {
                    start_km: part.start_km,
                    end_km: part.end_km,
                    origin_key: part.origin_key.clone(),
                })
                .collect(),
        ),
        fallback: false,
        valide: false,
        origin_key: None,
    };
    let remerged = build_file(
        &points,
        &params,
        "trace-test",
        "trace.gpx",
        "2026-10-19T12:00:00Z",
        &[merged_edit],
    )
    .expect("refusion");
    assert_eq!(remerged.climbs[0].origin_key, merged.origin_key);
}

#[test]
fn invalid_inputs_are_rejected() {
    let params = AltimetrieParams::default();

    assert!(detect(&[], &params, "t", "t.gpx", "now").is_err());

    let one = vec![RawPoint {
        lat: LAT0,
        lon: LON0,
        ele: 1_000.0,
    }];
    assert!(detect(&one, &params, "t", "t.gpx", "now").is_err());

    let same = vec![
        RawPoint {
            lat: LAT0,
            lon: LON0,
            ele: 1_000.0,
        };
        3
    ];
    assert!(detect(&same, &params, "t", "t.gpx", "now").is_err());

    let nan = vec![
        RawPoint {
            lat: LAT0,
            lon: LON0,
            ele: f64::NAN,
        },
        RawPoint {
            lat: LAT0,
            lon: LON0 + 0.001,
            ele: 1_000.0,
        },
    ];
    assert!(detect(&nan, &params, "t", "t.gpx", "now").is_err());
}
