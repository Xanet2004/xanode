use crate::chat::{ApiError, Chat};
use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use xanode_core::{catalog::DiscoverySettings, provider::Reasoning};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditProfile {
    endpoint: String,
    context_tokens: usize,
    max_output_tokens: usize,
    reasoning: Option<Reasoning>,
    show_reasoning: Option<bool>,
}
async fn settings(State(chat): State<Chat>) -> Result<Json<Value>, ApiError> {
    let profiles = chat.profiles()?;
    Ok(Json(
        json!({"discovery":chat.store().discovery_settings()?,"profiles":profiles.iter().map(|p|json!({"id":p.id,"kind":p.kind,"model":p.model,"label":p.label,"endpoint":p.endpoint,"context_tokens":p.context_tokens,"max_output_tokens":p.max_output_tokens,"reasoning":p.reasoning,"show_reasoning":p.show_reasoning,"worker":p.worker_id.is_some()})).collect::<Vec<_>>()}),
    ))
}
async fn discovery(
    State(chat): State<Chat>,
    Json(settings): Json<DiscoverySettings>,
) -> Result<Json<Value>, ApiError> {
    chat.store().save_discovery(&settings, true)?;
    Ok(Json(chat.refresh_discovery().await?))
}
async fn refresh(State(chat): State<Chat>) -> Result<Json<Value>, ApiError> {
    Ok(Json(chat.refresh_discovery().await?))
}
async fn update(
    State(chat): State<Chat>,
    Path(id): Path<String>,
    Json(settings): Json<EditProfile>,
) -> Result<Json<Value>, ApiError> {
    let mut profile = chat.profile(&id)?;
    profile.endpoint = settings.endpoint;
    profile.context_tokens = settings.context_tokens;
    profile.max_output_tokens = settings.max_output_tokens;
    profile.reasoning = settings.reasoning;
    if let Some(show) = settings.show_reasoning {
        profile.show_reasoning = show;
    }
    chat.store().edit_profile(&profile).map_err(|error|if error==xanode_core::store::StoreError::Invalid{ApiError(axum::http::StatusCode::BAD_REQUEST,"invalid_profile","Use a valid loopback endpoint and context/output limits, with compatible reasoning settings.")}else{error.into()})?;
    Ok(Json(json!({"id":profile.id})))
}
pub fn routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/settings/providers", get(settings))
        .route("/v1/settings/discovery", post(discovery))
        .route("/v1/settings/discovery/refresh", post(refresh))
        .route("/v1/settings/profiles/{id}", post(update))
        .with_state(chat)
}
