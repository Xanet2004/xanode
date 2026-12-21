use crate::chat::{ApiError, Chat};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewWorkspace {
    kind: String,
    title: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateWorkspace {
    title: String,
    archived: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    target_id: String,
    enabled: bool,
}

async fn list(State(chat): State<Chat>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(chat.store().workspaces()?)))
}
async fn create(
    State(chat): State<Chat>,
    Json(input): Json<NewWorkspace>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(
        chat.store().create_workspace(&input.kind, &input.title)?
    )))
}
async fn update(
    State(chat): State<Chat>,
    Path(id): Path<String>,
    Json(input): Json<UpdateWorkspace>,
) -> Result<StatusCode, ApiError> {
    chat.store()
        .update_workspace(&id, &input.title, input.archived)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn grants(State(chat): State<Chat>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(
        chat.store().for_workspace(&id)?.granted_workspaces()?
    )))
}
async fn grant(
    State(chat): State<Chat>,
    Path(id): Path<String>,
    Json(input): Json<Grant>,
) -> Result<StatusCode, ApiError> {
    chat.store()
        .set_grant(&id, &input.target_id, input.enabled)?;
    Ok(StatusCode::NO_CONTENT)
}
pub fn routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/workspaces", get(list).post(create))
        .route("/v1/workspaces/{id}", post(update))
        .route("/v1/workspaces/{id}/grants", get(grants).post(grant))
        .with_state(chat)
}
