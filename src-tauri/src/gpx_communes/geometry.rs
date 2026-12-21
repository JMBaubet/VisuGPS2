//! Géométrie pure du module Communes.
//!
//! Aucune dépendance à Tauri, au disque ou à l'UI : distances et appartenance
//! d'un point à un anneau, sur des coordonnées `[lon, lat]` (degrés décimaux) —
//! la convention GeoJSON.

/// Rayon terrestre moyen (m) — même constante que `import_gpx::haversine` et
/// `utils/geo.ts`.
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
    out.push(0.0);
    let mut total = 0.0;
    for w in line.windows(2) {
        total += haversine_m(w[0], w[1]);
        out.push(total);
    }
    out
}

/// Surface d'un anneau fermé (m²), formule sphérique du prototype.
/// Nulle pour un anneau dégénéré.
pub fn ring_area_m2(ring: &[[f64; 2]]) -> f64 {
    if ring.len() < 4 {
        return 0.0;
    }
    let mut total = 0.0;
    for w in ring.windows(2) {
        total += (w[1][0] - w[0][0]).to_radians()
            * (2.0 + w[0][1].to_radians().sin() + w[1][1].to_radians().sin());
    }
    (total * EARTH_RADIUS_M * EARTH_RADIUS_M / 2.0).abs()
}

/// Le point est-il dans l'anneau ? (lancer de rayon)
pub fn point_in_ring(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    if ring.len() < 4 {
        return false;
    }
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (xi, yi) = (ring[i][0], ring[i][1]);
        let (xj, yj) = (ring[j][0], ring[j][1]);
        if (yi > p[1]) != (yj > p[1]) {
            let crossing_x = (xj - xi) * (p[1] - yi) / (yj - yi) + xi;
            if p[0] < crossing_x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}
