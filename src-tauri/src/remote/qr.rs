//! Construction de l'URL d'appairage et du QR code SVG.
//!
//! Le device ouvre `http://{ip tailscale}:{port}/` : le serveur Axum sert la
//! page et accepte ensuite les échanges SSE/POST depuis cette même origine.

use qrcode::QrCode;
use qrcode::render::svg;

/// Construit l'URL servie au device (IPv6 entre crochets au besoin).
pub fn build_url(ip: &str, port: u16) -> String {
    let host = if ip.contains(':') {
        format!("[{ip}]")
    } else {
        ip.to_string()
    };
    format!("http://{host}:{port}/")
}

/// Rend l'URL sous forme de QR code SVG (carré, marge blanche).
pub fn render_svg(url: &str) -> Result<String, String> {
    let code = QrCode::new(url.as_bytes())
        .map_err(|error| format!("Génération du QR code impossible : {error}"))?;
    Ok(code
        .render::<svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .build())
}
