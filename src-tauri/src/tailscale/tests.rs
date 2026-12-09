//! Tests du module `tailscale` : lecture de la sonde et classement des échecs.

use super::cli::{action_failure, parse_status_json, resolve_candidates, split_certificate_pem};
use super::types::{TailscaleStatus, codes};

#[test]
fn status_json_reads_backend_state_and_version() {
    let json = r#"{
        "Version": "1.78.1-t6c9dcd44d",
        "BackendState": "Running",
        "Self": {"Online": true}
    }"#;
    assert_eq!(
        parse_status_json(json),
        Some(("Running".to_string(), Some("1.78.1-t6c9dcd44d".to_string())))
    );
}

#[test]
fn status_json_accepts_missing_version() {
    let json = r#"{"BackendState":"Stopped"}"#;
    assert_eq!(parse_status_json(json), Some(("Stopped".to_string(), None)));
}

#[test]
fn status_json_rejects_unreadable_output() {
    assert_eq!(parse_status_json(""), None);
    assert_eq!(
        parse_status_json("failed to connect to local tailscaled"),
        None
    );
    assert_eq!(parse_status_json(r#"{"BackendState":""}"#), None);
    assert_eq!(parse_status_json(r#"{"Version":"1.78.1"}"#), None);
}

#[test]
fn running_flag_tracks_the_backend_state() {
    let running =
        TailscaleStatus::from_backend(true, "Running".to_string(), Some("1.78.1".to_string()));
    assert!(running.installed);
    assert!(running.running);
    assert_eq!(running.backend_state, "Running");

    for state in ["Stopped", "NeedsLogin", "NoState", "Starting"] {
        let status = TailscaleStatus::from_backend(true, state.to_string(), None);
        assert!(status.installed, "état `{state}` doit rester installé");
        assert!(!status.running, "état `{state}` ne doit pas être connecté");
    }
}

#[test]
fn not_installed_status_is_inert() {
    let status = TailscaleStatus::not_installed();
    assert!(!status.installed);
    assert!(!status.running);
    assert_eq!(status.backend_state, "Unknown");
    assert_eq!(status.version, None);
}

#[test]
fn candidates_keep_known_paths_then_path_fallback() {
    let candidates = [
        "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        "/opt/homebrew/bin/tailscale",
    ];
    let resolved = resolve_candidates(&candidates, "tailscale", |candidate| {
        candidate == "/opt/homebrew/bin/tailscale"
    });
    assert_eq!(
        resolved,
        vec![
            "/opt/homebrew/bin/tailscale".to_string(),
            "tailscale".to_string()
        ]
    );
}

#[test]
fn candidates_fall_back_to_path_when_nothing_exists() {
    let candidates = ["/Applications/Tailscale.app/Contents/MacOS/Tailscale"];
    let resolved = resolve_candidates(&candidates, "tailscale", |_| false);
    assert_eq!(resolved, vec!["tailscale".to_string()]);
}

#[test]
fn action_failure_detects_login_requirement() {
    let message = action_failure("démarrer", "", "Tailscale is not logged in");
    assert!(
        message.starts_with(&format!("{}:", codes::LOGIN_REQUIRED)),
        "message inattendu : {message}"
    );

    let message = action_failure("démarrer", "needslogin: visit the URL", "");
    assert!(message.starts_with(&format!("{}:", codes::LOGIN_REQUIRED)));
}

#[test]
fn action_failure_keeps_first_error_line() {
    let stderr = "failed to connect to local tailscaled\nsecond line ignored";
    let message = action_failure("arrêter", "", stderr);
    assert!(message.starts_with(&format!("{}:", codes::FAILED)));
    assert!(message.contains("failed to connect to local tailscaled"));
    assert!(!message.contains("second line ignored"));
}

#[test]
fn action_failure_mentions_privileges() {
    let message = action_failure("arrêter", "", "tailscale: permission denied");
    assert!(message.starts_with(&format!("{}:", codes::FAILED)));
    assert!(message.contains("Droits insuffisants"));
}

#[test]
fn splits_certificate_chain_and_key() {
    let pem = "-----BEGIN CERTIFICATE-----\nAAA\n-----END CERTIFICATE-----\n\
               -----BEGIN CERTIFICATE-----\nBBB\n-----END CERTIFICATE-----\n\
               -----BEGIN EC PRIVATE KEY-----\nCCC\n-----END EC PRIVATE KEY-----\n";
    let (cert, key) = split_certificate_pem(pem).expect("sortie complète");
    assert!(cert.starts_with("-----BEGIN CERTIFICATE-----"));
    assert!(cert.contains("END CERTIFICATE"));
    assert!(!cert.contains("PRIVATE KEY"));
    assert!(key.starts_with("-----BEGIN EC PRIVATE KEY-----"));
    assert!(key.contains("END EC PRIVATE KEY"));
}

#[test]
fn rejects_incomplete_certificate_pem() {
    assert!(split_certificate_pem("-----BEGIN EC PRIVATE KEY-----\nX\n").is_none());
    assert!(split_certificate_pem("-----BEGIN CERTIFICATE-----\nX\n").is_none());
}
