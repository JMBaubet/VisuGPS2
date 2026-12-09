//! Serveur HTTP de la télécommande (Axum).
//!
//! Il sert la page device embarquée, le flux SSE descendant et les commandes
//! montantes. Toutes les routes `/api/*` sont filtrées par la liste blanche
//! d'adresses (le loopback reste accepté en debug pour les tests locaux).
//!
//! Le serveur ne porte aucune logique métier : il relaie les messages au
//! frontend Tauri (`tailremote:message_received`) et diffuse les instantanés
//! d'état poussés par `remote_push_event`.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr, TcpListener as StdTcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{ConnectInfo, Path as AxumPath, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_server::tls_rustls::RustlsConfig;
use rust_embed::RustEmbed;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, RwLock, broadcast, oneshot};

use super::types::{
    BROADCAST_CAPACITY, CommunicationMessage, HEARTBEAT_INTERVAL_MS, RemoteConfig, RemoteDevice,
    RemoteStatePayload, RemoteStatus, STALE_DEVICE_TTL_MS, canonical_ip, coded, codes, ip_allowed,
};

/// Assets statiques de la page device (relus sur disque en debug).
#[derive(RustEmbed)]
#[folder = "remote/"]
struct RemoteAssets;

/// Session d'un device : nombre de flux SSE ouverts et dernier heartbeat.
pub struct DeviceSession {
    pub connected: u32,
    pub last_heartbeat: Option<Instant>,
}

/// État partagé entre le serveur Axum et les commandes Tauri.
pub struct ServerShared {
    /// Handle Tauri, absent dans les tests HTTP (aucune émission d'événement).
    pub app: Option<AppHandle>,
    pub broadcast: broadcast::Sender<String>,
    pub devices: Mutex<HashMap<IpAddr, DeviceSession>>,
    pub state_data: RwLock<HashMap<String, Value>>,
    pub config: RwLock<RemoteConfig>,
    pub server_ip: RwLock<Option<String>>,
}

/// Fichiers TLS utilisés pour servir la page en HTTPS.
#[derive(Debug, Clone)]
pub struct TlsFiles {
    pub cert: PathBuf,
    pub key: PathBuf,
}

/// Mécanisme d'arrêt du serveur selon le mode (HTTP ou TLS).
enum Shutdown {
    Axum(oneshot::Sender<()>),
    AxumServer(axum_server::Handle),
}

/// Poignée de vie du serveur (arrêt gracieux).
pub struct ServerHandle {
    shutdown: Option<Shutdown>,
    join: tauri::async_runtime::JoinHandle<()>,
}

impl ServerHandle {
    /// Arrête le serveur (au plus 2 s avant abandon de la tâche).
    pub async fn stop(mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            match shutdown {
                Shutdown::Axum(tx) => {
                    let _ = tx.send(());
                }
                Shutdown::AxumServer(handle) => handle.shutdown(),
            }
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), self.join).await;
    }
}

/// Démarre le serveur sur le port de la configuration, en TLS si demandé.
pub async fn start(
    app: AppHandle,
    config: RemoteConfig,
    tls: Option<TlsFiles>,
) -> Result<(ServerHandle, Arc<ServerShared>), String> {
    let config = config.sanitized();
    let port = config.port;
    let (broadcast, _) = broadcast::channel(BROADCAST_CAPACITY);
    let shared = Arc::new(ServerShared {
        app: Some(app),
        broadcast,
        devices: Mutex::new(HashMap::new()),
        state_data: RwLock::new(HashMap::new()),
        config: RwLock::new(config),
        server_ip: RwLock::new(None),
    });
    let router = router(shared.clone());
    let handle = match tls {
        Some(files) => start_tls(router, port, files).await?,
        None => start_http(router, port).await?,
    };
    Ok((handle, shared))
}

/// Erreur de bind commune aux deux modes.
fn bind_error(port: u16) -> impl Fn(std::io::Error) -> String {
    move |error| {
        if error.kind() == std::io::ErrorKind::AddrInUse {
            coded(
                codes::PORT_IN_USE,
                format!("Le port {port} est déjà utilisé : choisissez un autre port."),
            )
        } else {
            coded(
                codes::START_FAILED,
                format!("Impossible d'écouter sur le port {port} : {error}"),
            )
        }
    }
}

async fn start_http(router: Router, port: u16) -> Result<ServerHandle, String> {
    let listener = TcpListener::bind(("0.0.0.0", port))
        .await
        .map_err(bind_error(port))?;
    let bound = listener
        .local_addr()
        .map_err(|error| {
            coded(
                codes::START_FAILED,
                format!("Port local illisible : {error}"),
            )
        })?
        .port();
    if bound != port {
        return Err(coded(
            codes::START_FAILED,
            format!("Port inattendu à l'écoute : {bound} (attendu {port})"),
        ));
    }
    let (shutdown, receiver) = oneshot::channel::<()>();
    let join = tauri::async_runtime::spawn(async move {
        let service = router.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service)
            .with_graceful_shutdown(async {
                let _ = receiver.await;
            })
            .await;
    });
    Ok(ServerHandle {
        shutdown: Some(Shutdown::Axum(shutdown)),
        join,
    })
}

async fn start_tls(router: Router, port: u16, files: TlsFiles) -> Result<ServerHandle, String> {
    let tls_config = RustlsConfig::from_pem_file(&files.cert, &files.key)
        .await
        .map_err(|error| {
            coded(
                codes::START_FAILED,
                format!("Certificat TLS illisible : {error}"),
            )
        })?;
    let listener = StdTcpListener::bind(("0.0.0.0", port)).map_err(bind_error(port))?;
    listener.set_nonblocking(true).map_err(|error| {
        coded(
            codes::START_FAILED,
            format!("Configuration du listener TLS impossible : {error}"),
        )
    })?;
    let bound = listener
        .local_addr()
        .map_err(|error| {
            coded(
                codes::START_FAILED,
                format!("Port local illisible : {error}"),
            )
        })?
        .port();
    if bound != port {
        return Err(coded(
            codes::START_FAILED,
            format!("Port inattendu à l'écoute : {bound} (attendu {port})"),
        ));
    }
    let handle = axum_server::Handle::new();
    let shutdown_handle = handle.clone();
    let join = tauri::async_runtime::spawn(async move {
        let service = router.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum_server::from_tcp_rustls(listener, tls_config)
            .handle(handle)
            .serve(service)
            .await;
    });
    Ok(ServerHandle {
        shutdown: Some(Shutdown::AxumServer(shutdown_handle)),
        join,
    })
}

fn router(shared: Arc<ServerShared>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/api/health", get(health))
        .route("/api/state", get(state))
        .route("/api/events", get(events))
        .route("/api/message", post(message))
        .route("/api/disconnect", post(disconnect))
        .route("/{*path}", get(asset))
        .with_state(shared)
}

// --- Assets statiques -------------------------------------------------------

async fn index() -> Response {
    serve_asset("index.html")
}

async fn asset(AxumPath(path): AxumPath<String>) -> Response {
    let path = path.trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    serve_asset(path)
}

fn serve_asset(path: &str) -> Response {
    match RemoteAssets::get(path) {
        Some(file) => {
            let mut response = Response::new(Body::from(file.data.into_owned()));
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(content_type(path)),
            );
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
        None => (StatusCode::NOT_FOUND, "Ressource introuvable").into_response(),
    }
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}

// --- Autorisation -----------------------------------------------------------

/// Vérifie l'adresse de la connexion contre la liste blanche.
async fn allow(shared: &Arc<ServerShared>, addr: SocketAddr) -> Result<IpAddr, Response> {
    let ip = canonical_ip(addr.ip());
    let config = shared.config.read().await;
    if ip_allowed(&config, ip) {
        Ok(ip)
    } else {
        Err((StatusCode::FORBIDDEN, "Adresse non autorisée").into_response())
    }
}

// --- Handlers ---------------------------------------------------------------

async fn health() -> &'static str {
    "ok"
}

async fn state(
    State(shared): State<Arc<ServerShared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Response {
    let ip = match allow(&shared, addr).await {
        Ok(ip) => ip,
        Err(response) => return response,
    };
    let data = shared.state_data.read().await;
    let object: Map<String, Value> = data
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    Json(RemoteStatePayload {
        ip: ip.to_string(),
        heartbeat_interval_ms: HEARTBEAT_INTERVAL_MS,
        state: Value::Object(object),
    })
    .into_response()
}

async fn events(
    State(shared): State<Arc<ServerShared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Response {
    let ip = match allow(&shared, addr).await {
        Ok(ip) => ip,
        Err(response) => return response,
    };

    // Abonnement avant la lecture de l'état : aucun instantané ne peut être
    // perdu entre les deux.
    let mut receiver = shared.broadcast.subscribe();
    let initial = shared.state_data.read().await.get("app_state").cloned();

    register(&shared, ip).await;
    let guard = DeviceGuard {
        shared: shared.clone(),
        ip,
    };
    let stream_shared = shared.clone();

    let stream = async_stream::stream! {
        // Le garde vit aussi longtemps que le flux : sa destruction (client
        // parti, écriture en échec) libère la session.
        let _guard = guard;
        yield Ok::<Event, Infallible>(
            Event::default().data(json!({"key": "app_state", "value": initial}).to_string()),
        );
        loop {
            match receiver.recv().await {
                Ok(text) => yield Ok(Event::default().data(text)),
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    // Device trop lent : on lui redonne l'état complet.
                    let held = stream_shared
                        .state_data
                        .read()
                        .await
                        .get("app_state")
                        .cloned();
                    yield Ok(Event::default()
                        .data(json!({"key": "app_state", "value": held}).to_string()));
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    };

    Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(5))
                .text("ping"),
        )
        .into_response()
}

async fn message(
    State(shared): State<Arc<ServerShared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(message): Json<CommunicationMessage>,
) -> Response {
    let ip = match allow(&shared, addr).await {
        Ok(ip) => ip,
        Err(response) => return response,
    };

    if message.message_type == "heartbeat" || message.key == "heartbeat" {
        touch_heartbeat(&shared, ip).await;
        return StatusCode::NO_CONTENT.into_response();
    }

    if message.message_type == "set_value" {
        shared
            .state_data
            .write()
            .await
            .insert(message.key.clone(), message.value.clone());
    }

    let _ = shared
        .app
        .as_ref()
        .map(|app| app.emit("tailremote:message_received", &message));
    StatusCode::NO_CONTENT.into_response()
}

async fn disconnect(
    State(shared): State<Arc<ServerShared>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> Response {
    let ip = match allow(&shared, addr).await {
        Ok(ip) => ip,
        Err(response) => return response,
    };
    kick(&shared, ip).await;
    StatusCode::NO_CONTENT.into_response()
}

// --- Sessions devices -------------------------------------------------------

struct DeviceGuard {
    shared: Arc<ServerShared>,
    ip: IpAddr,
}

impl Drop for DeviceGuard {
    fn drop(&mut self) {
        let shared = self.shared.clone();
        let ip = self.ip;
        tauri::async_runtime::spawn(async move {
            release(&shared, ip).await;
        });
    }
}

async fn register(shared: &Arc<ServerShared>, ip: IpAddr) {
    {
        let mut devices = shared.devices.lock().await;
        let entry = devices.entry(ip).or_insert_with(|| DeviceSession {
            connected: 0,
            last_heartbeat: None,
        });
        entry.connected += 1;
    }
    notify_devices(shared);
}

async fn release(shared: &Arc<ServerShared>, ip: IpAddr) {
    {
        let mut devices = shared.devices.lock().await;
        if let Some(entry) = devices.get_mut(&ip) {
            entry.connected = entry.connected.saturating_sub(1);
        }
        prune(&mut devices);
    }
    notify_devices(shared);
}

async fn touch_heartbeat(shared: &Arc<ServerShared>, ip: IpAddr) {
    let mut devices = shared.devices.lock().await;
    let entry = devices.entry(ip).or_insert_with(|| DeviceSession {
        connected: 0,
        last_heartbeat: None,
    });
    entry.last_heartbeat = Some(Instant::now());
}

/// Retire les devices déconnectés et silencieux depuis plus d'une minute.
fn prune(devices: &mut HashMap<IpAddr, DeviceSession>) {
    let now = Instant::now();
    devices.retain(|_, session| {
        if session.connected > 0 {
            return true;
        }
        match session.last_heartbeat {
            Some(last) => now.duration_since(last).as_millis() < STALE_DEVICE_TTL_MS as u128,
            None => false,
        }
    });
}

fn notify_devices(shared: &Arc<ServerShared>) {
    if let Some(app) = &shared.app {
        let _ = app.emit("tailremote:devices_changed", json!({}));
    }
}

/// Retire un device et lui demande de couper son flux SSE.
pub async fn kick(shared: &Arc<ServerShared>, ip: IpAddr) {
    {
        let mut devices = shared.devices.lock().await;
        devices.remove(&ip);
    }
    let payload = json!({"key": "disconnect", "value": ip.to_string()}).to_string();
    let _ = shared.broadcast.send(payload);
    notify_devices(shared);
}

/// Met à jour l'état miroir et diffuse `{key, value}` aux devices.
pub async fn push(shared: &Arc<ServerShared>, key: &str, value: Value) {
    shared
        .state_data
        .write()
        .await
        .insert(key.to_string(), value.clone());
    let payload = json!({"key": key, "value": value}).to_string();
    let _ = shared.broadcast.send(payload);
}

/// Instantané de l'état de la liaison pour les commandes Tauri.
pub async fn status(shared: &Arc<ServerShared>) -> RemoteStatus {
    let config = shared.config.read().await.clone();
    let server_ip = shared.server_ip.read().await.clone();
    let mut devices = shared.devices.lock().await;
    prune(&mut devices);
    let now = Instant::now();
    let devices: Vec<RemoteDevice> = devices
        .iter()
        .map(|(ip, session)| RemoteDevice {
            ip: ip.to_string(),
            connected: session.connected > 0,
            last_heartbeat_ago_ms: session
                .last_heartbeat
                .map(|last| now.duration_since(last).as_millis() as u64),
        })
        .collect();
    RemoteStatus {
        running: true,
        port: config.port,
        server_ip,
        authorized_ips: config
            .authorized_ips
            .iter()
            .map(ToString::to_string)
            .collect(),
        heartbeat_interval_ms: HEARTBEAT_INTERVAL_MS,
        devices,
        https: false,
        https_enabled: config.https,
        url: None,
        cert_expires_at: None,
        cert_error: None,
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;
    use crate::remote::types::DEFAULT_PORT;

    fn test_shared() -> Arc<ServerShared> {
        let (broadcast, _) = broadcast::channel(BROADCAST_CAPACITY);
        Arc::new(ServerShared {
            app: None,
            broadcast,
            devices: Mutex::new(HashMap::new()),
            state_data: RwLock::new(HashMap::new()),
            config: RwLock::new(RemoteConfig {
                port: DEFAULT_PORT,
                authorized_ips: vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
                auto_start: true,
                https: true,
            }),
            server_ip: RwLock::new(None),
        })
    }

    #[test]
    fn embeds_the_device_page() {
        for asset in ["index.html", "app.js", "styles.css"] {
            assert!(
                RemoteAssets::get(asset).is_some(),
                "asset embarqué manquant : {asset}"
            );
        }
    }

    #[tokio::test]
    async fn serves_assets_and_api_on_loopback() {
        let shared = test_shared();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
        let addr = listener.local_addr().expect("adresse");
        let router = router(shared.clone());
        let server = tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });

        let base = format!("http://{addr}");
        let client = reqwest::Client::new();

        let health = client
            .get(format!("{base}/api/health"))
            .send()
            .await
            .expect("health");
        assert_eq!(health.status(), StatusCode::OK);

        let index = client.get(format!("{base}/")).send().await.expect("index");
        assert_eq!(index.status(), StatusCode::OK);
        assert!(index.text().await.expect("html").contains("Télécommande"));

        let state = client
            .get(format!("{base}/api/state"))
            .send()
            .await
            .expect("state");
        assert_eq!(state.status(), StatusCode::OK);
        let body: Value =
            serde_json::from_str(&state.text().await.expect("json")).expect("payload");
        assert_eq!(body["ip"], "127.0.0.1");

        let beat = client
            .post(format!("{base}/api/message"))
            .header("content-type", "application/json")
            .body(r#"{"type":"heartbeat","key":"heartbeat","value":1}"#)
            .send()
            .await
            .expect("heartbeat");
        assert_eq!(beat.status(), StatusCode::NO_CONTENT);

        let events = client
            .get(format!("{base}/api/events"))
            .send()
            .await
            .expect("sse");
        assert_eq!(events.status(), StatusCode::OK);
        assert_eq!(
            events
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok()),
            Some("text/event-stream")
        );
        drop(events);

        server.abort();
    }

    #[tokio::test]
    async fn serves_api_over_tls_with_connect_info() {
        let dir = std::env::temp_dir().join(format!("visugps2-remote-tls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dossier");
        let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_string()])
            .expect("certificat de test");
        let cert_path = dir.join("cert.pem");
        let key_path = dir.join("key.pem");
        std::fs::write(&cert_path, certified.cert.pem()).expect("cert");
        std::fs::write(&key_path, certified.key_pair.serialize_pem()).expect("clé");

        let tls = RustlsConfig::from_pem_file(&cert_path, &key_path)
            .await
            .expect("config TLS");
        let listener = StdTcpListener::bind(("127.0.0.1", 0)).expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().expect("adresse");
        let shared = test_shared();
        let router = router(shared.clone());
        let handle = axum_server::Handle::new();
        let shutdown = handle.clone();
        let server = tokio::spawn(async move {
            let _ = axum_server::from_tcp_rustls(listener, tls)
                .handle(handle)
                .serve(router.into_make_service_with_connect_info::<SocketAddr>())
                .await;
        });

        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .build()
            .expect("client");
        let state = client
            .get(format!("https://127.0.0.1:{}/api/state", addr.port()))
            .send()
            .await
            .expect("state TLS");
        assert_eq!(state.status(), StatusCode::OK);
        let body: Value =
            serde_json::from_str(&state.text().await.expect("json")).expect("payload");
        // `ConnectInfo` est bien fourni malgré l'accepteur TLS.
        assert_eq!(body["ip"], "127.0.0.1");

        shutdown.shutdown();
        let _ = tokio::time::timeout(Duration::from_secs(2), server).await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
