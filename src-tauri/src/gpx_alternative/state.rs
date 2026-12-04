//! État éditable et cycle de vie de la **trace alternative**.
//!
//! L'état (`alternative.json`) est la source de vérité des modifications : il
//! porte la trace de travail et les éditions appliquées, exactement comme
//! l'archive d'audit porte celles de la trace principale. Il est écrit de
//! façon atomique après chaque geste, et relu de façon tolérante.
//!
//! La base d'une alternative qui n'a pas encore d'état est construite depuis le
//! **GPX principal sur disque** : les modifications non appliquées de la
//! session d'audit ne sont pas capturées dans la dérivation.

use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::gpx_audit::export::iso_now;
use crate::gpx_audit::pipeline::{load_gpx_points, write_atomic};
use crate::gpx_audit::types::{AuditPoint, TraceEdit};
use crate::import_gpx::{
    compute_file_hash, get_traces_path, haversine, load_registry, update_registry, AlternativeMeta,
    TraceMetadata, ALTERNATIVE_GPX_NAME,
};

use super::types::{AlternativeState, AlternativeStateView, STATE_VERSION};

/// Nom du fichier d'état, dans le sous-dossier de l'alternative.
pub(crate) const STATE_FILE_NAME: &str = "alternative.json";

/// Chemin de l'état alternatif d'une trace :
/// `{mode}/traces/{trace_id}/alternative/alternative.json`.
pub(crate) fn state_path(mode_dir: &Path, trace_id: &str) -> PathBuf {
    crate::import_gpx::alternative_dir(mode_dir, trace_id).join(STATE_FILE_NAME)
}

/// Chemin du GPX publié de l'alternative.
pub(crate) fn alt_gpx_path(mode_dir: &Path, trace_id: &str) -> PathBuf {
    crate::import_gpx::alternative_dir(mode_dir, trace_id).join(ALTERNATIVE_GPX_NAME)
}

/// Lit l'état alternatif d'une trace.
///
/// Retourne `None` si le fichier est absent, illisible, d'une version inconnue
/// ou rattaché à une autre trace : l'appelant repart alors de la base
/// principale.
pub(crate) fn load_state(mode_dir: &Path, trace_id: &str) -> Option<AlternativeState> {
    let content = std::fs::read_to_string(state_path(mode_dir, trace_id)).ok()?;
    let mut state: AlternativeState = serde_json::from_str(&content).ok()?;
    if state.version != STATE_VERSION || state.trace_id != trace_id {
        return None;
    }
    // Un état qui se déclare publié sans GPX n'a plus de trace alternative
    // publiable : les champs de publication sont ignorés jusqu'à la prochaine
    // publication (l'état éditable, lui, est conservé).
    if state.published_at.is_some() && !alt_gpx_path(mode_dir, trace_id).exists() {
        state.published_at = None;
        state.published_state_hash = None;
    }
    Some(state)
}

/// Écrit l'état alternatif (écriture atomique). Le dossier de l'alternative est
/// créé au besoin.
fn save_state_file(path: &Path, state: &AlternativeState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Création du dossier de la trace alternative ({}): {}",
                parent.display(),
                e
            )
        })?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Sérialisation de l'état alternatif : {}", e))?;
    write_atomic(path, json.as_bytes())
}

/// Supprime l'état alternatif (tolérant si absent), sans toucher au GPX ni aux
/// analyses.
fn remove_state_file(mode_dir: &Path, trace_id: &str) {
    let path = state_path(mode_dir, trace_id);
    if let Err(error) = std::fs::remove_file(&path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            eprintln!(
                "[alternative] suppression de l'état impossible ({}): {}",
                path.display(),
                error
            );
        }
    }
}

/// Empreinte de l'état éditable : points et éditions, sans horodatage. Elle
/// permet de savoir si le GPX publié correspond encore à l'état courant.
pub(crate) fn state_hash(
    points: &[AuditPoint],
    edits: &[TraceEdit],
) -> Result<String, String> {
    #[derive(Serialize)]
    struct Fingerprint<'a> {
        points: &'a [AuditPoint],
        edits: &'a [TraceEdit],
    }

    let payload = serde_json::to_vec(&Fingerprint { points, edits })
        .map_err(|e| format!("Sérialisation de l'empreinte alternative : {}", e))?;
    let mut hasher = Sha256::new();
    hasher.update(&payload);
    Ok(format!("sha256:{}", hex::encode(hasher.finalize())))
}

/// Mesure la trace de travail alternative : distance 3D cumulée et D+ brut
/// (somme des écarts positifs), dans la même métrique que `compute_stats`.
pub(crate) fn measure(points: &[AuditPoint]) -> (f64, f64) {
    let mut distance_m = 0.0_f64;
    let mut dplus_m = 0.0_f64;

    for pair in points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let dist_2d = haversine(a.lat, a.lon, b.lat, b.lon);
        let delta_alt = match (a.ele, b.ele) {
            (Some(from), Some(to)) => to - from,
            _ => 0.0,
        };
        distance_m += (dist_2d.powi(2) + delta_alt.powi(2)).sqrt();
        if delta_alt > 0.0 {
            dplus_m += delta_alt;
        }
    }

    (distance_m, dplus_m)
}

/// Construit la vue IPC d'un état : mesures, date de publication et empreinte.
fn view_of(state: AlternativeState) -> Result<AlternativeStateView, String> {
    let (distance_m, dplus_m) = measure(&state.points);
    let current_hash = state_hash(&state.points, &state.edits)?;
    let needs_publish = !state.edits.is_empty()
        && state.published_state_hash.as_deref() != Some(current_hash.as_str());

    Ok(AlternativeStateView {
        trace_id: state.trace_id,
        points: state.points,
        edits: state.edits,
        distance_m,
        dplus_m,
        published_at: state.published_at,
        needs_publish,
    })
}

/// Retrouve l'entrée du registre d'une trace et vérifie qu'elle est **propre**.
///
/// Créer ou modifier une alternative exige une trace principale auditée : une
/// alternative dérivée d'une trace à auditer n'aurait pas de base stable.
pub(crate) fn clean_trace(mode_dir: &Path, trace_id: &str) -> Result<TraceMetadata, String> {
    let registry = load_registry(&get_traces_path(mode_dir));
    let trace = registry
        .into_iter()
        .find(|t| t.id == trace_id)
        .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;
    if trace.audit_status != "clean" {
        return Err(
            "La trace principale doit être auditée (clean) pour créer ou modifier une trace alternative."
                .to_string(),
        );
    }
    Ok(trace)
}

/// Ouvre le mode alternative : relit l'état existant, ou construit la base
/// depuis le GPX principal sur disque.
///
/// Aucune écriture : l'état n'est persisté qu'au premier geste.
pub(crate) fn open(mode_dir: &Path, trace_id: &str) -> Result<AlternativeStateView, String> {
    let trace = clean_trace(mode_dir, trace_id)?;

    if let Some(state) = load_state(mode_dir, trace_id) {
        return view_of(state);
    }

    let gpx_path = crate::import_gpx::get_trace_gpx_path(mode_dir, trace_id, &trace.filename);
    let points = load_gpx_points(&gpx_path)?;
    if points.len() < 2 {
        return Err("La trace principale contient moins de 2 points.".to_string());
    }

    view_of(AlternativeState {
        version: STATE_VERSION,
        trace_id: trace.id,
        base_hash: trace.hash,
        updated_at: iso_now(),
        published_at: None,
        published_state_hash: None,
        points,
        edits: Vec::new(),
    })
}

/// Persiste éditions et trace de travail de l'alternative. Pose la méta du
/// registre (créée au premier geste) sans toucher aux champs de la principale.
pub(crate) fn save(
    mode_dir: &Path,
    trace_id: &str,
    points: Vec<AuditPoint>,
    edits: Vec<TraceEdit>,
) -> Result<AlternativeStateView, String> {
    let trace = clean_trace(mode_dir, trace_id)?;
    let existing = load_state(mode_dir, trace_id);

    // Plus aucune modification : un GPX publié ne peut pas rester sans
    // modification (le front demande sa suppression avant d'arriver ici).
    if edits.is_empty() {
        if existing
            .as_ref()
            .and_then(|state| state.published_at.as_ref())
            .is_some()
        {
            return Err(
                "La dernière modification ne peut pas être supprimée sans supprimer le GPX alternatif."
                    .to_string(),
            );
        }
        remove_state_file(mode_dir, trace_id);
        clear_meta(mode_dir, trace_id)?;
        return view_of(AlternativeState {
            version: STATE_VERSION,
            trace_id: trace.id,
            base_hash: trace.hash,
            updated_at: iso_now(),
            published_at: None,
            published_state_hash: None,
            points,
            edits,
        });
    }

    let published_at = existing
        .as_ref()
        .and_then(|state| state.published_at.clone());
    let published_state_hash = existing
        .as_ref()
        .and_then(|state| state.published_state_hash.clone());
    let updated_at = iso_now();

    let state = AlternativeState {
        version: STATE_VERSION,
        trace_id: trace.id.clone(),
        base_hash: trace.hash,
        updated_at: updated_at.clone(),
        published_at: published_at.clone(),
        published_state_hash,
        points: points.clone(),
        edits: edits.clone(),
    };
    save_state_file(&state_path(mode_dir, trace_id), &state)?;

    let (distance_m, _) = measure(&points);
    update_registry(&get_traces_path(mode_dir), |registry| {
        let entry = registry
            .iter_mut()
            .find(|t| t.id == trace_id)
            .ok_or_else(|| format!("Trace introuvable (id={})", trace_id))?;
        match &mut entry.alternative {
            Some(meta) => {
                meta.updated_at = updated_at.clone();
                if meta.published_at.is_none() {
                    meta.distance_m = distance_m;
                }
            }
            None => {
                entry.alternative = Some(AlternativeMeta {
                    distance_m,
                    published_at: published_at.clone(),
                    updated_at: updated_at.clone(),
                    ..Default::default()
                });
            }
        }
        Ok(())
    })?;

    view_of(state)
}

/// Marque l'état comme publié : date et empreinte du GPX publié.
///
/// Appelé par la publication après l'écriture réussie du GPX et du GeoJSON :
/// `needs_publish` retombe alors à `false` tant que l'état n'est pas modifié.
pub(crate) fn mark_published(
    mode_dir: &Path,
    trace_id: &str,
    published_at: &str,
    published_state_hash: &str,
) -> Result<AlternativeState, String> {
    let mut state = load_state(mode_dir, trace_id)
        .ok_or_else(|| "Aucun état alternatif à publier.".to_string())?;
    state.published_at = Some(published_at.to_string());
    state.published_state_hash = Some(published_state_hash.to_string());
    save_state_file(&state_path(mode_dir, trace_id), &state)?;
    Ok(state)
}

/// Retire la méta alternative du registre (sans toucher au dossier).
fn clear_meta(mode_dir: &Path, trace_id: &str) -> Result<(), String> {
    let traces_path = get_traces_path(mode_dir);
    if !traces_path.exists() {
        return Ok(());
    }
    update_registry(&traces_path, |registry| {
        if let Some(entry) = registry.iter_mut().find(|t| t.id == trace_id) {
            entry.alternative = None;
        }
        Ok(())
    })
}

/// Supprime entièrement l'alternative : dossier (GPX, analyses, keyframes) puis
/// méta du registre. Tolérant si le dossier est absent.
pub(crate) fn remove_all(mode_dir: &Path, trace_id: &str) -> Result<(), String> {
    let dir = crate::import_gpx::alternative_dir(mode_dir, trace_id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| format!("Suppression de la trace alternative : {}", e))?;
    }
    clear_meta(mode_dir, trace_id)
}

/// Réconcilie le registre avec le disque au chargement de la liste :
/// - une méta absente alors que le sous-dossier contient un état ou un GPX est
///   reconstruite (écriture de registre interrompue, dossier restauré) ;
/// - une méta orpheline (dossier disparu) est retirée.
///
/// Idempotent et sans écriture quand tout est cohérent.
pub(crate) fn reconcile(mode_dir: &Path) {
    let traces_path = get_traces_path(mode_dir);
    if !traces_path.exists() {
        return;
    }

    let registry = load_registry(&traces_path);
    let mut needs_write = false;
    for trace in &registry {
        let has_gpx = alt_gpx_path(mode_dir, &trace.id).exists();
        let has_content = state_path(mode_dir, &trace.id).exists() || has_gpx;
        let inconsistent = match (&trace.alternative, has_content) {
            (None, true) | (Some(_), false) => true,
            (Some(meta), true) => meta.published_at.is_some() != has_gpx,
            _ => false,
        };
        if inconsistent {
            needs_write = true;
            break;
        }
    }
    if !needs_write {
        return;
    }

    if let Err(error) = update_registry(&traces_path, |registry| {
        for trace in registry.iter_mut() {
            let state = load_state(mode_dir, &trace.id);
            let gpx_exists = alt_gpx_path(mode_dir, &trace.id).exists();
            let has_content = state.is_some() || gpx_exists;

            match (&trace.alternative, has_content) {
                (Some(_), false) => trace.alternative = None,
                (None, true) => {
                    let points = match &state {
                        Some(state) => state.points.clone(),
                        None => load_gpx_points(&alt_gpx_path(mode_dir, &trace.id))
                            .unwrap_or_default(),
                    };
                    let (distance_m, _) = measure(&points);
                    let published_at = if gpx_exists {
                        state
                            .as_ref()
                            .and_then(|state| state.published_at.clone())
                            .or_else(|| Some(iso_now()))
                    } else {
                        None
                    };
                    let updated_at = state
                        .as_ref()
                        .map(|state| state.updated_at.clone())
                        .unwrap_or_else(iso_now);
                    trace.alternative = Some(AlternativeMeta {
                        distance_m,
                        gpx_hash: if gpx_exists {
                            compute_file_hash(&alt_gpx_path(mode_dir, &trace.id)).ok()
                        } else {
                            None
                        },
                        published_at,
                        updated_at,
                        ..Default::default()
                    });
                }
                (Some(_), true) => {
                    if let Some(meta) = trace.alternative.as_mut() {
                        if gpx_exists {
                            if meta.published_at.is_none() {
                                meta.published_at = state
                                    .as_ref()
                                    .and_then(|state| state.published_at.clone())
                                    .or_else(|| Some(iso_now()));
                            }
                            if meta.gpx_hash.is_none() {
                                meta.gpx_hash =
                                    compute_file_hash(&alt_gpx_path(mode_dir, &trace.id)).ok();
                            }
                            if meta.distance_m <= 0.0 {
                                if let Some(state) = &state {
                                    let (distance_m, _) = measure(&state.points);
                                    meta.distance_m = distance_m;
                                }
                            }
                        } else if meta.published_at.is_some() {
                            meta.published_at = None;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }) {
        eprintln!("[alternative] réconciliation du registre impossible : {}", error);
    }
}
