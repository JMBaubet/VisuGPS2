//! Module Météo.
//!
//! Il conserve les groupes dans `groupes.json` et les prévisions par date dans
//! `weather_YYYYMMDD.json`, pour la trace principale et son alternative. Les
//! groupes décrivent un horaire de passage ; les prévisions sont stockées pour
//! la source et la date, indépendamment des groupes. La liste des capitaines
//! est un paramètre d'application.
//!
//! Le module suit le découpage des autres modules métier :
//! - `types` — contrats IPC et fichier ;
//! - `file` — lecture/écriture atomique et protection contre les fichiers
//!   inexploitables ;
//! - `sampling` — échantillonnage du parcours pour la préparation météo ;
//! - `altimetry` — profil lissé et sommets de l'analyse altimétrique ;
//! - `commands` — adaptateurs Tauri.

pub mod commands;
pub mod file;
pub mod open_meteo;
pub mod profile;
pub mod sampling;
pub mod altimetry;
pub mod types;

#[cfg(test)]
mod tests;
