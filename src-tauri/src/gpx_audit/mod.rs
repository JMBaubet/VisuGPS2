//! Module Audit GPX — détection d'anomalies de trace (AR et RP).
//!
//! Remplace l'ancien module de nettoyage. Portage fidèle de l'application HTML
//! de référence, dont l'archive de conception a été retirée : cette
//! implémentation fait foi, et la `documentation` des paramètres `Audit.*` de
//! `settings.default.toml` décrit l'effet de chaque seuil.

pub mod anchor;
pub mod ar;
// Archive d'audit persistée (`traces/{trace_id}/audit.json`) : reprise d'une
// session interrompue et consultation d'un audit validé.
pub mod archive;
pub mod commands;
pub mod consolidation;
pub mod corrections;
// Éditions manuelles de la trace (déport du départ/arrivée, portion remplacée).
pub mod edit;
pub mod export;
pub mod geometry;
// D1 (registre obsolète) et D2c (fichiers de travail hérités) : câblés depuis
// `import_gpx.rs` (`load_registry` et `get_mode_dir`).
pub mod migration;
pub mod overlay;
pub mod pipeline;
pub mod preview;
pub mod rp;
pub mod routing;
pub mod types;

#[cfg(test)]
mod tests;
