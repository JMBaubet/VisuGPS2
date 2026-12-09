//! Construction de l'URL d'appairage et du QR code SVG.
//!
//! Le device ouvre `http://{ip tailscale}:{port}/` ou
//! `https://{nom magicdns}:{port}/` : le serveur Axum sert la page et accepte
//! ensuite les échanges SSE/POST depuis cette même origine.

use qrcode::QrCode;
use qrcode::render::svg;

/// Construit une URL avec un schéma explicite (`http` ou `https`).
///
/// Le port est omis quand il s'agit du port par défaut du schéma (80 / 443).
pub fn build_url_with_scheme(scheme: &str, host: &str, port: u16) -> String {
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let is_default_port = (scheme == "http" && port == 80) || (scheme == "https" && port == 443);
    if is_default_port {
        format!("{scheme}://{host}/")
    } else {
        format!("{scheme}://{host}:{port}/")
    }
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
