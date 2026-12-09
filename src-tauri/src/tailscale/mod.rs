//! Pilotage du client Tailscale local.
//!
//! L'application dépend du réseau privé Tailscale pour joindre le serveur
//! `hermes`. Ce module permet de vérifier la connexion au lancement, de la
//! rétablir (`tailscale up`) et de la couper à la sortie (`tailscale down`),
//! silencieusement ou après confirmation selon les paramètres
//! `Hermes.Tailscale.demarrageAutomatique` / `arretAutomatique`.
//!
//! Découpage :
//! - `types` — contrat IPC `TailscaleStatus` et codes d'erreur ;
//! - `cli` — découverte du binaire, sonde `status --json`, `up` et `down` ;
//! - `commands` — les commandes Tauri.
//!
//! Tout processus est exécuté côté Rust ; la WebView ne lance aucune commande
//! système et aucune permission supplémentaire n'est déclarée.

pub mod cli;
pub mod commands;
pub mod peers;
pub mod types;

#[cfg(test)]
mod tests;
