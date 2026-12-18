use axum::{
    Json, Router,
    http::{HeaderValue, Method, StatusCode},
    routing::get,
};
use serde::Serialize;
use std::{future::Future, io};
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use uuid::Uuid;

#[derive(Serialize)]
struct Health {
    status: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
struct ApiError {
    code: &'static str,
    message: &'static str,
    request_id: String,
    retryable: bool,
    details: Option<()>,
}

async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

async fn not_found() -> (StatusCode, Json<ApiError>) {
    (
        StatusCode::NOT_FOUND,
        Json(ApiError {
            code: "not_found",
            message: "Resource not found",
            request_id: Uuid::new_v4().to_string(),
            retryable: false,
            details: None,
        }),
    )
}

async fn method_not_allowed() -> (StatusCode, Json<ApiError>) {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(ApiError {
            code: "method_not_allowed",
            message: "Method not allowed",
            request_id: Uuid::new_v4().to_string(),
            retryable: false,
            details: None,
        }),
    )
}

pub fn router() -> Router {
    let client_origins = [
        "http://127.0.0.1:5173",
        "http://localhost:5173",
        "http://127.0.0.1:4173",
        "http://localhost:4173",
        "http://tauri.localhost",
        "tauri://localhost",
    ];
    Router::new()
        .route("/health", get(health))
        .route("/v1/health", get(health))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(
            CorsLayer::new()
                .allow_origin(client_origins.map(HeaderValue::from_static))
                .allow_methods([Method::GET]),
        )
}

pub async fn serve(
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    if !listener.local_addr()?.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The server requires a loopback listener",
        ));
    }
    axum::serve(listener, router())
        .with_graceful_shutdown(shutdown)
        .await
}
