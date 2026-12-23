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
        json!({"preferences":preferences,"roots":roots,"tasks":store.project_tasks()?,"decisions":store.project_decisions()?,"commands":chat.project_commands(),"runs":store.project_runs()?}),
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

async fn preview_test(
    ScopedChat(chat): ScopedChat,
    Json(request): Json<xanode_core::project::ProjectRunRequest>,
) -> Result<Json<Value>, ApiError> {
    let preview = tokio::task::spawn_blocking(move || chat.preview_project_run(request))
        .await
        .map_err(|_| StoreError::Database)??;
    Ok(Json(json!(preview)))
}

async fn run_test(
    ScopedChat(chat): ScopedChat,
    Json(preview): Json<xanode_core::project::ProjectRunPreview>,
) -> Result<Json<Value>, ApiError> {
    let run=chat.execute_project_run(&preview,&chat.project_cancellation()).await.map_err(|code|ApiError(StatusCode::CONFLICT,code,"The project test could not be started or its result could not be recorded. Refresh the preview and review the current task."))?;
    Ok(Json(json!(run)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenRoot {
    root: String,
}

async fn open_root(
    ScopedChat(chat): ScopedChat,
    Json(input): Json<OpenRoot>,
) -> Result<StatusCode, ApiError> {
    let path = chat
        .project_files()
        .ok_or(StoreError::NotFound)?
        .authorized_project_directory(chat.store(), &input.root)?;
    #[cfg(windows)]
    let (executable, path) = {
        let value = path.to_str().ok_or(StoreError::Invalid)?;
        let path = if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
            std::path::PathBuf::from(format!(r"\\{unc}"))
        } else {
            std::path::PathBuf::from(value.strip_prefix(r"\\?\").unwrap_or(value))
        };
        if !path.is_absolute() {
            return Err(StoreError::Invalid.into());
        }
        let system = std::env::var_os("SystemRoot")
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or(StoreError::Invalid)?;
        (system.join("explorer.exe"), path)
    };
    #[cfg(not(windows))]
    let executable = "xdg-open";
    let mut child = tokio::process::Command::new(executable)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| {
            ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "file_manager_unavailable",
                "The native file manager could not be started on the Core device.",
            )
        })?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(StatusCode::NO_CONTENT)
}

pub fn routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/project", get(project).post(preferences))
        .route("/v1/project/tasks", post(create_task))
        .route("/v1/project/tasks/{id}", post(update_task))
        .route("/v1/project/decisions", post(decision))
        .route("/v1/project/source", post(source))
        .route("/v1/project/tests/preview", post(preview_test))
        .route("/v1/project/tests/run", post(run_test))
        .route("/v1/project/open-root", post(open_root))
        .with_state(chat)
}
