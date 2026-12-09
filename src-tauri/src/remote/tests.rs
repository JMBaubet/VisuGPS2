//! Tests unitaires du module « Télécommande » (hors serveur HTTP).

use std::net::{IpAddr, Ipv4Addr};

use super::config;
use super::qr;
use super::types::{
    DEFAULT_PORT, MAX_AUTHORIZED_IPS, RemoteConfig, canonical_ip, ip_allowed, validate_port,
};

#[test]
fn ipv4_mapped_ipv6_is_unfolded() {
    let mapped: IpAddr = "::ffff:100.64.1.2".parse().unwrap();
    assert_eq!(
        canonical_ip(mapped),
        IpAddr::V4(Ipv4Addr::new(100, 64, 1, 2))
    );
}

#[test]
fn whitelist_accepts_only_listed_addresses() {
    let config = RemoteConfig {
        port: 17890,
        authorized_ips: vec!["100.64.1.2".parse().unwrap()],
        auto_start: true,
        https: true,
    };
    assert!(ip_allowed(&config, "100.64.1.2".parse().unwrap()));
    assert!(!ip_allowed(&config, "100.64.1.3".parse().unwrap()));
}

#[test]
fn empty_whitelist_rejects_everything_except_loopback_in_debug() {
    let config = RemoteConfig::default();
    let remote: IpAddr = "100.64.1.2".parse().unwrap();
    assert!(!ip_allowed(&config, remote));
    // En debug, le loopback reste ouvert pour tester la page sur le poste.
    assert_eq!(
        ip_allowed(&config, IpAddr::V4(Ipv4Addr::LOCALHOST)),
        cfg!(debug_assertions)
    );
}

#[test]
fn port_bounds_are_enforced() {
    assert!(validate_port(1024).is_ok());
    assert!(validate_port(65535).is_ok());
    assert!(validate_port(1023).is_err());
    assert!(validate_port(0).is_err());
}

#[test]
fn config_is_sanitized() {
    let config = RemoteConfig {
        port: 80,
        authorized_ips: vec![
            "::ffff:100.64.1.2".parse().unwrap(),
            "100.64.1.2".parse().unwrap(),
            "100.64.1.3".parse().unwrap(),
        ],
        auto_start: true,
        https: true,
    }
    .sanitized();
    assert_eq!(config.port, DEFAULT_PORT);
    assert_eq!(config.authorized_ips.len(), 2);
    assert_eq!(
        config.authorized_ips[0],
        IpAddr::V4(Ipv4Addr::new(100, 64, 1, 2))
    );
}

#[test]
fn config_roundtrip_on_disk() {
    let path =
        std::env::temp_dir().join(format!("visugps2-remote-test-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let config = RemoteConfig {
        port: 18000,
        authorized_ips: (1..=6)
            .map(|i| format!("100.64.0.{i}").parse().unwrap())
            .collect(),
        auto_start: false,
        https: false,
    };
    config::save(&path, &config).expect("écriture remote.json");
    let loaded = config::load(&path);
    assert_eq!(loaded.port, 18000);
    assert_eq!(loaded.authorized_ips.len(), MAX_AUTHORIZED_IPS);
    assert!(!loaded.auto_start);
    assert!(!loaded.https);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn missing_config_falls_back_to_defaults() {
    let path = std::env::temp_dir().join(format!(
        "visugps2-remote-missing-{}.json",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    assert_eq!(config::load(&path), RemoteConfig::default());
}

#[test]
fn qr_url_and_svg_are_built() {
    assert_eq!(
        qr::build_url_with_scheme("http", "100.64.1.2", 17890),
        "http://100.64.1.2:17890/"
    );
    assert_eq!(
        qr::build_url_with_scheme("http", "fd7a::1", 17890),
        "http://[fd7a::1]:17890/"
    );
    assert_eq!(
        qr::build_url_with_scheme("https", "mac.tail.ts.net", 17890),
        "https://mac.tail.ts.net:17890/"
    );
    assert_eq!(
        qr::build_url_with_scheme("https", "mac.tail.ts.net", 443),
        "https://mac.tail.ts.net/"
    );
    assert_eq!(
        qr::build_url_with_scheme("http", "100.64.1.2", 80),
        "http://100.64.1.2/"
    );
    let svg = qr::render_svg("http://100.64.1.2:17890/").expect("QR");
    assert!(svg.contains("<svg"));
}
