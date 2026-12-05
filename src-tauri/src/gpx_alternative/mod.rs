//! Trace alternative dérivée d'une trace principale valide.
//!
//! Le module porte l'état éditable (`alternative.json`), la publication du GPX
//! alternatif et les analyses qui en dérivent. Il s'appuie sur les types de
//! l'audit pour les éditions, et sur le registre des traces pour la méta
//! `alternative`.

pub mod commands;
mod export;
pub(crate) mod identity;
pub(crate) mod keyframes;
mod shared;
pub(crate) mod sync;
pub(crate) mod state;
pub mod types;

#[cfg(test)]
mod tests;
