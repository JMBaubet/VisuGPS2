//! Référence altimétrique des profils météo.
//!
//! `altimetrie.json` est la référence : son profil est lissé et ancré pour
//! représenter le relief, et ses montées portent les sommets. Les profiles
//! météo reprennent cette élévation et ces sommets au lieu de recalculer le
//! relief depuis le GPX.
//!
//! Les bornes des montées et le profil altimétrique sont exprimés en distance
//! 2D. Les profiles météo restent en distance 3D : on retrouve le point de
//! trace correspondant en distance 2D, puis on retourne sa distance 3D. Ce
//! passage par la distance 2D évite de confondre deux passages d'un
//! aller-retour au même endroit.

use std::path::Path;

use serde::Serialize;

use crate::gpx_altimetrie::file as altimetrie_file;
use crate::gpx_altimetrie::types::AltimetrieFile;
use crate::import_gpx::{haversine, TracePoint};

use super::sampling::SampledPoint;

/// Point du profil altimétrique natif, exprimé sur l'axe de distance météo.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AltimetryElevationPoint {
    pub distance_m: f64,
    pub elevation_m: f64,
}

/// Analyse altimétrique chargée, avec les distances 2D du GPX.
pub(crate) struct AltimetryReference {
    file: AltimetrieFile,
    two_dimensional: Vec<f64>,
}

impl AltimetryReference {
    /// Charge la référence de la source demandée. Aucun fichier n'est écrit.
    pub(crate) fn load(
        mode_dir: &Path,
        trace_id: &str,
        variant: Option<&str>,
        points: &[TracePoint],
    ) -> Option<Self> {
        if points.is_empty() {
            return None;
        }
        let path = altimetrie_file::file_path_variant(mode_dir, trace_id, variant);
        let file = altimetrie_file::load_file(&path, trace_id)?;
        let mut two_dimensional = Vec::with_capacity(points.len());
        let mut distance = 0.0;
        two_dimensional.push(distance);
        for pair in points.windows(2) {
            distance += haversine(pair[0].lat, pair[0].lon, pair[1].lat, pair[1].lon);
            two_dimensional.push(distance);
        }
        Some(Self {
            file,
            two_dimensional,
        })
    }

    /// Distances cumulées 3D des fins de montée de l'analyse altimétrique.
    pub(crate) fn summit_distances(&self, points: &[TracePoint]) -> Vec<f64> {
        let mut distances = Vec::new();
        for climb in &self.file.climbs {
            let target_m = climb.end_km * 1000.0;
            let Some((index, _)) = self
                .two_dimensional
                .iter()
                .enumerate()
                .min_by(|(_, first), (_, second)| {
                    (*first - target_m)
                        .abs()
                        .total_cmp(&(*second - target_m).abs())
                })
            else {
                continue;
            };
            let Some(point) = points.get(index) else {
                continue;
            };
            distances.push(point.distance_m);
        }
        distances.sort_by(f64::total_cmp);
        distances.dedup_by(|first, second| (*first - *second).abs() < 1.0);
        distances
    }

    /// Remplace l'élévation des échantillons par celle du profil altimétrique.
    pub(crate) fn apply_elevations(
        &self,
        points: &[TracePoint],
        samples: &mut [SampledPoint],
    ) {
        for sample in samples {
            if let Some(elevation) = self.elevation_at_3d(points, sample.distance_m) {
                sample.elevation_m = Some(elevation);
            }
        }
    }

    /// Profil altimétrique natif de l'analyse, projeté sur la distance 3D.
    ///
    /// Les points gardent la résolution de `altimetrie.json` (50 m) et non celle
    /// du profil météo : les courbes disposent ainsi du relief lissé complet.
    pub(crate) fn elevation_profile(
        &self,
        points: &[TracePoint],
    ) -> Vec<AltimetryElevationPoint> {
        let mut profile = Vec::with_capacity(self.file.profile.len());
        for point in &self.file.profile {
            let Some(distance_3d) = self.three_dimensional_at_2d(points, point.d) else {
                continue;
            };
            profile.push(AltimetryElevationPoint {
                distance_m: distance_3d,
                elevation_m: point.ele,
            });
        }
        profile.sort_by(|first, second| first.distance_m.total_cmp(&second.distance_m));
        profile
    }

    fn elevation_at_3d(&self, points: &[TracePoint], distance_3d: f64) -> Option<f64> {
        let distance_2d = self.two_dimensional_at_3d(points, distance_3d)?;
        let profile = &self.file.profile;
        let first = profile.first()?;
        let last = profile.last()?;
        if distance_2d <= first.d {
            return Some(first.ele);
        }
        if distance_2d >= last.d {
            return Some(last.ele);
        }
        let index = profile.partition_point(|point| point.d < distance_2d);
        let previous = &profile[index - 1];
        let next = &profile[index];
        let span = next.d - previous.d;
        if span <= 0.0 {
            return Some(next.ele);
        }
        let ratio = ((distance_2d - previous.d) / span).clamp(0.0, 1.0);
        Some(previous.ele + (next.ele - previous.ele) * ratio)
    }

    fn two_dimensional_at_3d(
        &self,
        points: &[TracePoint],
        distance_3d: f64,
    ) -> Option<f64> {
        let first = points.first()?;
        let last = points.last()?;
        if distance_3d <= first.distance_m {
            return self.two_dimensional.first().copied();
        }
        if distance_3d >= last.distance_m {
            return self.two_dimensional.last().copied();
        }
        let index = points.partition_point(|point| point.distance_m < distance_3d);
        if index == 0 || index >= points.len() {
            return None;
        }
        let previous = &points[index - 1];
        let next = &points[index];
        let span = next.distance_m - previous.distance_m;
        let ratio = if span > 0.0 {
            ((distance_3d - previous.distance_m) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let previous_2d = *self.two_dimensional.get(index - 1)?;
        let next_2d = *self.two_dimensional.get(index)?;
        Some(previous_2d + (next_2d - previous_2d) * ratio)
    }

    fn three_dimensional_at_2d(
        &self,
        points: &[TracePoint],
        distance_2d: f64,
    ) -> Option<f64> {
        let first_2d = *self.two_dimensional.first()?;
        let last_2d = *self.two_dimensional.last()?;
        if distance_2d <= first_2d {
            return points.first().map(|point| point.distance_m);
        }
        if distance_2d >= last_2d {
            return points.last().map(|point| point.distance_m);
        }
        let index = self
            .two_dimensional
            .partition_point(|distance| *distance < distance_2d);
        if index == 0 || index >= points.len() {
            return None;
        }
        let previous = &points[index - 1];
        let next = &points[index];
        let span = self.two_dimensional[index] - self.two_dimensional[index - 1];
        let ratio = if span > 0.0 {
            ((distance_2d - self.two_dimensional[index - 1]) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Some(previous.distance_m + (next.distance_m - previous.distance_m) * ratio)
    }
}
