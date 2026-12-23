use crate::chat::{ApiError, Chat, ScopedChat};
use axum::{
    Json, Router,
    extract::Path,
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use xanode_core::project::{ProjectPreferences, TaskInput};
use xanode_core::store::StoreError;

async fn project(ScopedChat(chat): ScopedChat) -> Result<Json<Value>, ApiError> {
    let store = chat.store();
    let preferences = store.project_preferences()?;
    let roots = match chat.project_files() {
        Some(files) => files.project_roots(store)?,
        None => Vec::new(),
    };
    Ok(Json(
        json!({"preferences":preferences,"roots":roots,"tasks":store.project_tasks()?,"decisions":store.project_decisions()?}),
    ))
}

async fn preferences(
    ScopedChat(chat): ScopedChat,
    Json(input): Json<ProjectPreferences>,
) -> Result<StatusCode, ApiError> {
    chat.store().set_project_preferences(&input)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_task(
    ScopedChat(chat): ScopedChat,
    Json(input): Json<TaskInput>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(chat.store().create_project_task(&input)?)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateTask {
    revision: i64,
    title: String,
    plan: String,
}

async fn update_task(
    ScopedChat(chat): ScopedChat,
    Path(id): Path<String>,
    Json(input): Json<UpdateTask>,
) -> Result<StatusCode, ApiError> {
    chat.store().update_project_task(
        &id,
        input.revision,
        &TaskInput {
            title: input.title,
            plan: input.plan,
        },
    )?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    text: String,
}

async fn decision(
    ScopedChat(chat): ScopedChat,
    Json(input): Json<Decision>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(
        chat.store().record_project_decision(&input.text)?
    )))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    root: String,
    query: xanode_core::project::SourceQuery,
}

async fn source(
    ScopedChat(chat): ScopedChat,
    Json(input): Json<Source>,
) -> Result<Json<Value>, ApiError> {
    let result = tokio::task::spawn_blocking(move || {
        let files = chat.project_files().ok_or(StoreError::NotFound)?;
        files.project_query(chat.store(), &input.root, input.query)
    })
    .await
    .map_err(|_| StoreError::Database)??;
    Ok(Json(result))
}

pub fn routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/project", get(project).post(preferences))
        .route("/v1/project/tasks", post(create_task))
        .route("/v1/project/tasks/{id}", post(update_task))
        .route("/v1/project/decisions", post(decision))
        .route("/v1/project/source", post(source))
        .with_state(chat)
}
