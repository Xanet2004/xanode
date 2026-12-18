use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::{Duration, timeout},
};
use tower::ServiceExt;

const FIXTURE: &str = include_str!("../../../tests/fixtures/health.json");

#[tokio::test]
async fn health_routes_match_the_shared_fixture() {
    let expected: Value = serde_json::from_str(FIXTURE).unwrap();
    for path in ["/health", "/v1/health"] {
        let response = xanode_server::router()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "application/json");
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), expected);
    }
}

#[tokio::test]
async fn errors_have_safe_bodies() {
    for (method, path, status, code, message) in [
        (
            "GET",
            "/synthetic-private-path",
            StatusCode::NOT_FOUND,
            "not_found",
            "Resource not found",
        ),
        (
            "POST",
            "/health",
            StatusCode::METHOD_NOT_ALLOWED,
            "method_not_allowed",
            "Method not allowed",
        ),
    ] {
        let response = xanode_server::router()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], code);
        assert_eq!(body["message"], message);
        assert_eq!(body["retryable"], false);
        assert!(body["details"].is_null());
        assert!(uuid::Uuid::parse_str(body["request_id"].as_str().unwrap()).is_ok());
        assert_eq!(body.as_object().unwrap().len(), 5);
        assert!(!body.to_string().contains("synthetic-private-path"));
    }
}

#[tokio::test]
async fn cors_allows_only_known_local_client_origins() {
    for (origin, allowed) in [
        ("http://127.0.0.1:5173", true),
        ("http://localhost:4173", true),
        ("http://tauri.localhost", true),
        ("tauri://localhost", true),
        ("https://example.invalid", false),
        ("null", false),
    ] {
        let response = xanode_server::router()
            .oneshot(
                Request::builder()
                    .uri("/v1/health")
                    .header("origin", origin)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let header = response.headers().get("access-control-allow-origin");
        assert_eq!(
            header.and_then(|value| value.to_str().ok()),
            allowed.then_some(origin)
        );
        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-credentials")
        );
    }
}

#[tokio::test]
async fn serves_real_http_and_stops_cleanly() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(xanode_server::serve(listener, async {
        let _ = stopped.await;
    }));

    let mut connection = TcpStream::connect(address).await.unwrap();
    connection
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut response = Vec::new();
    timeout(
        Duration::from_secs(5),
        connection.read_to_end(&mut response),
    )
    .await
    .unwrap()
    .unwrap();
    let response = String::from_utf8(response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 OK"));
    assert!(response.contains("\"status\":\"ok\""));

    stop.send(()).unwrap();
    timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(TcpStream::connect(address).await.is_err());
}

#[test]
fn startup_failure_logs_do_not_disclose_the_config_path() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("synthetic-private-missing-config.toml");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_xanode-server"))
        .env("XANODE_CONFIG", path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let logs = String::from_utf8_lossy(&output.stdout);
    assert!(logs.contains("Configuration could not be read"));
    assert!(!logs.contains("synthetic-private-missing-config"));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("synthetic-private-missing-config"));
}
