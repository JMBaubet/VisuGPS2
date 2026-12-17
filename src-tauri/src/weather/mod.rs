//! Module Météo.
//!
//! Il conserve, dans `traces/{trace_id}/weather.json`, les groupes de
//! préparation et les prévisions récupérées pour la trace principale et son
//! alternative. Les groupes décrivent un horaire de passage ; les prévisions
//! sont stockées pour la source et la date, indépendamment des groupes.
//!
//! Le module suit le découpage des autres modules métier :
//! - `types` — contrats IPC et fichier ;
//! - `file` — lecture/écriture atomique et protection contre les fichiers
//!   inexploitables ;
//! - `sampling` — échantillonnage du parcours pour la préparation météo ;
//! - `commands` — adaptateurs Tauri.

pub mod commands;
pub mod file;
pub mod open_meteo;
pub mod profile;
pub mod sampling;
pub mod types;

#[cfg(test)]
mod tests;
