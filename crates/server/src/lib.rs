use axum::{Json, Router, http::StatusCode, routing::get};
use serde::Serialize;
use std::{future::Future, io};
use tokio::net::TcpListener;
use uuid::Uuid;
mod agent_api;
mod agent_planning;
mod attachment_api;
pub mod auth;
pub mod chat;
pub mod device_agent;
pub mod lifecycle;
mod memory_api;
mod project_api;
pub mod remote;
mod settings_api;
mod speech_worker;
pub mod terminal;
mod voice_api;
mod voice_generation;
pub mod worker;
mod workspace_api;
use chat::Chat;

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

pub fn build_info(managed: bool) -> serde_json::Value {
    serde_json::json!({"service":"xanode-core","version":env!("CARGO_PKG_VERSION"),"build":env!("XANODE_BUILD_ID"),"managed":managed})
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
    let chat = Chat::new(
        xanode_core::store::Store::memory().expect("In-memory test storage"),
        vec![xanode_core::provider::Profile::mock()],
    )
    .expect("Mock provider");
    router_with_chat(chat)
}

pub fn router_with_chat(chat: Chat) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/health", get(health))
        .merge(chat::routes(chat))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(chat::cors())
}

pub async fn serve(
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let chat = Chat::new(
        xanode_core::store::Store::memory().map_err(|_| io::Error::other("Storage unavailable"))?,
        vec![xanode_core::provider::Profile::mock()],
    )
    .map_err(|_| io::Error::other("Provider unavailable"))?;
    serve_with_chat(listener, chat, shutdown).await
}

pub async fn serve_with_chat(
    listener: TcpListener,
    chat: Chat,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    if !listener.local_addr()?.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The server requires a loopback listener",
        ));
    }
    axum::serve(listener, router_with_chat(chat.clone()))
        .with_graceful_shutdown(async move {
            shutdown.await;
            chat.shutdown().await;
        })
        .await
}
