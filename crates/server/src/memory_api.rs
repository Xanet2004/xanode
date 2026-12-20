use crate::chat::{ApiError, Chat};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use xanode_core::memory::Edit;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct New {
    text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    enabled: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reindex {
    #[serde(default)]
    reset: bool,
}

async fn list(State(chat): State<Chat>) -> Result<Json<Value>, ApiError> {
    let memory = chat.memory();
    memory.drain_candidates()?;
    Ok(Json(
        json!({"enabled":memory.enabled()?,"semantic_configured":chat.memory_configured(),"items":memory.list()?}),
    ))
}
async fn create(State(chat): State<Chat>, Json(input): Json<New>) -> Result<Json<Value>, ApiError> {
    let item = chat.memory().create(&input.text)?;
    chat.queue_memory_index();
    Ok(Json(json!(item)))
}
async fn edit(
    State(chat): State<Chat>,
    Path(id): Path<String>,
    Json(input): Json<Edit>,
) -> Result<Json<Value>, ApiError> {
    let item = chat.memory().edit(&id, input)?;
    chat.queue_memory_index();
    Ok(Json(json!(item)))
}
async fn versions(
    State(chat): State<Chat>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(chat.memory().versions(&id)?)))
}
async fn remove(State(chat): State<Chat>, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    chat.memory().delete(&id)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn settings(
    State(chat): State<Chat>,
    Json(input): Json<Settings>,
) -> Result<StatusCode, ApiError> {
    chat.memory().set_enabled(input.enabled)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn search(
    State(chat): State<Chat>,
    Json(input): Json<Search>,
) -> Result<Json<Value>, ApiError> {
    if input.query.trim().is_empty() || input.query.len() > 4000 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid_query",
            "A bounded search query is required.",
        ));
    }
    Ok(Json(json!(chat.search_memory(&input.query, 8000).await?)))
}
async fn reindex(
    State(chat): State<Chat>,
    Json(input): Json<Reindex>,
) -> Result<Json<Value>, ApiError> {
    let memory = chat.memory();
    if input.reset {
        memory.clear_index()?;
    }
    let indexed = chat.index_memory().await?;
    let pending = !memory.pending_index(1)?.is_empty();
    Ok(Json(
        json!({"indexed":indexed,"pending":pending,"semantic_configured":chat.memory_configured()}),
    ))
}
async fn diagnostic(
    State(chat): State<Chat>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(chat.memory().diagnostic(&id)?)))
}
pub fn routes() -> Router<Chat> {
    Router::new()
        .route("/v1/memory", get(list).post(create))
        .route("/v1/memory/settings", post(settings))
        .route("/v1/memory/search", post(search))
        .route("/v1/memory/reindex", post(reindex))
        .route("/v1/memory/{id}", post(edit).delete(remove))
        .route("/v1/memory/{id}/versions", get(versions))
        .route("/v1/turns/{id}/memory", get(diagnostic))
}
