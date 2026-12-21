//! Géométrie pure du module Tunnels.
//!
//! Aucune dépendance à Tauri, au disque ou à l'UI. Les coordonnées suivent la
//! convention GeoJSON `[lon, lat]` (degrés décimaux).

/// Rayon terrestre moyen (m) — même constante que `import_gpx::haversine`.
const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// Distance géodésique 2D (Haversine) entre deux points `[lon, lat]`, en mètres.
pub fn haversine_m(a: [f64; 2], b: [f64; 2]) -> f64 {
    let phi1 = a[1].to_radians();
    let phi2 = b[1].to_radians();
    let half_dphi = ((phi2 - phi1) / 2.0).sin();
    let half_dlambda = ((b[0] - a[0]).to_radians() / 2.0).sin();
    let h = half_dphi * half_dphi + phi1.cos() * phi2.cos() * half_dlambda * half_dlambda;
    EARTH_RADIUS_M * 2.0 * h.sqrt().atan2((1.0 - h).sqrt())
}

/// Distances cumulées (mètres) le long d'une polyligne : `out[0] == 0`.
pub fn cumulative_distances(line: &[[f64; 2]]) -> Vec<f64> {
    let mut out = Vec::with_capacity(line.len());
    if line.is_empty() {
        return out;
    }
    out.push(0.0);
    let mut total = 0.0;
    for window in line.windows(2) {
        total += haversine_m(window[0], window[1]);
        out.push(total);
    }
    out
}
