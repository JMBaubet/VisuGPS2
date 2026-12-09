//! Découverte de l'IP du poste et des pairs du tailnet.
//!
//! Le dialogue d'appairage propose les pairs détectés (`tailscale status
//! --json`) : l'utilisateur coche le téléphone plutôt que de recopier son IP.

use serde::Serialize;
use serde_json::Value;

use super::cli;

/// Pair Tailscale proposé à l'autorisation.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TailscalePeer {
    /// Première adresse IPv4 du pair (100.x.y.z).
    pub ip: String,
    pub hostname: String,
    pub dns_name: Option<String>,
    pub os: Option<String>,
    pub online: bool,
}

/// Adresse du poste + pairs du tailnet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TailscalePeersPayload {
    pub self_ip: Option<String>,
    pub self_hostname: Option<String>,
    /// Nom MagicDNS complet du poste, sans le point final.
    pub self_dns_name: Option<String>,
    pub peers: Vec<TailscalePeer>,
}

impl TailscalePeersPayload {
    fn empty() -> Self {
        Self {
            self_ip: None,
            self_hostname: None,
            self_dns_name: None,
            peers: Vec::new(),
        }
    }
}

/// Interroge le CLI ; sans réponse, rend une liste vide (jamais d'erreur).
pub async fn peers() -> TailscalePeersPayload {
    match cli::read_status_json().await {
        Some(text) => parse_peers_json(&text),
        None => TailscalePeersPayload::empty(),
    }
}

/// Extrait l'IP du poste et les pairs d'une sortie `status --json`.
pub(crate) fn parse_peers_json(text: &str) -> TailscalePeersPayload {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return TailscalePeersPayload::empty();
    };
    let self_block = value.get("Self");
    let self_ip = self_block.and_then(first_ipv4);
    let self_hostname = self_block
        .and_then(|block| block.get("HostName"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let self_dns_name = self_block
        .and_then(|block| block.get("DNSName"))
        .and_then(Value::as_str)
        .map(|name| name.trim_end_matches('.').to_string());

    let mut peers: Vec<TailscalePeer> = value
        .get("Peer")
        .and_then(Value::as_object)
        .map(|map| {
            map.values()
                .filter_map(|peer| {
                    let ip = first_ipv4(peer)?;
                    Some(TailscalePeer {
                        ip,
                        hostname: peer
                            .get("HostName")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        dns_name: peer
                            .get("DNSName")
                            .and_then(Value::as_str)
                            .map(|name| name.trim_end_matches('.').to_string()),
                        os: peer.get("OS").and_then(Value::as_str).map(str::to_string),
                        online: peer.get("Online").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    // Pairs en ligne d'abord, puis ordre alphabétique.
    peers.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then_with(|| a.hostname.cmp(&b.hostname))
    });

    TailscalePeersPayload {
        self_ip,
        self_hostname,
        self_dns_name,
        peers,
    }
}

/// Première adresse IPv4 du bloc `TailscaleIPs` (repli : la première entrée).
fn first_ipv4(value: &Value) -> Option<String> {
    let ips = value.get("TailscaleIPs")?.as_array()?;
    ips.iter()
        .filter_map(Value::as_str)
        .find(|ip| !ip.contains(':'))
        .or_else(|| ips.iter().filter_map(Value::as_str).next())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "BackendState": "Running",
        "Self": {
            "HostName": "desktop",
            "DNSName": "desktop.tailnet.ts.net.",
            "TailscaleIPs": ["100.64.0.1", "fd7a:115c::1"]
        },
        "Peer": {
            "node-a": {
                "HostName": "iphone",
                "DNSName": "iphone.tailnet.ts.net.",
                "OS": "iOS",
                "Online": true,
                "TailscaleIPs": ["100.64.0.2"]
            },
            "node-b": {
                "HostName": "laptop",
                "OS": "macOS",
                "Online": false,
                "TailscaleIPs": ["100.64.0.3"]
            }
        }
    }"#;

    #[test]
    fn parses_self_and_peers() {
        let payload = parse_peers_json(SAMPLE);
        assert_eq!(payload.self_ip.as_deref(), Some("100.64.0.1"));
        assert_eq!(payload.self_hostname.as_deref(), Some("desktop"));
        assert_eq!(
            payload.self_dns_name.as_deref(),
            Some("desktop.tailnet.ts.net")
        );
        assert_eq!(payload.peers.len(), 2);
        // En ligne d'abord.
        assert_eq!(payload.peers[0].ip, "100.64.0.2");
        assert_eq!(
            payload.peers[0].dns_name.as_deref(),
            Some("iphone.tailnet.ts.net")
        );
        assert!(payload.peers[0].online);
        assert!(!payload.peers[1].online);
    }

    #[test]
    fn invalid_json_yields_empty_payload() {
        let payload = parse_peers_json("not json");
        assert!(payload.self_ip.is_none());
        assert!(payload.peers.is_empty());
    }
}
