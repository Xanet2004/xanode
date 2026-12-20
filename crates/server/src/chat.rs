use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State, rejection::JsonRejection},
    http::{HeaderValue, Request, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures_util::{StreamExt, future::join_all};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, watch};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use xanode_core::{
    provider::{Profile, ProviderError, Providers},
    store::{Begin, NewTurn, Store, StoreError, Turn},
};

#[derive(Clone)]
pub struct Chat(Arc<Inner>);
struct Inner {
    store: Store,
    profiles: Vec<Profile>,
    providers: Providers,
    active: Mutex<HashMap<String, Active>>,
    shutdown: CancellationToken,
    workers: crate::worker::Workers,
}
struct Active {
    updates: watch::Receiver<Turn>,
    cancel: CancellationToken,
}

impl Chat {
    pub fn store(&self) -> &Store {
        &self.0.store
    }
    pub fn workers(&self) -> crate::worker::Workers {
        self.0.workers.clone()
    }
    pub fn new(store: Store, profiles: Vec<Profile>) -> Result<Self, ProviderError> {
        Ok(Self(Arc::new(Inner {
            store,
            profiles,
            providers: Providers::new()?,
            active: Mutex::new(HashMap::new()),
            shutdown: CancellationToken::new(),
            workers: crate::worker::Workers::default(),
        })))
    }
    pub async fn shutdown(&self) {
        self.0.shutdown.cancel();
        if tokio::time::timeout(Duration::from_secs(5), async {
            while !self.0.active.lock().await.is_empty() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .is_err()
        {
            tracing::warn!("Timed out waiting for cancelled turns to finish");
        }
    }
    fn profile(&self, id: &str) -> Result<&Profile, ApiError> {
        self.0.profiles.iter().find(|p| p.id == id).ok_or(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid_profile",
            "Unknown model profile.",
        ))
    }
    async fn start(&self, id: &str, input: NewTurn) -> Result<Turn, ApiError> {
        let profile = self.profile(&input.profile_id)?.clone();
        let mut active = self.0.active.lock().await;
        if self.0.shutdown.is_cancelled() {
            return Err(ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "shutting_down",
                "The Core is shutting down.",
            ));
        }
        match self.0.store.begin(id, &input)? {
            Begin::Existing(turn) => Ok(turn),
            Begin::Started(turn) => {
                let (sender, receiver) = watch::channel(turn.clone());
                let cancel = self.0.shutdown.child_token();
                active.insert(
                    turn.id.clone(),
                    Active {
                        updates: receiver,
                        cancel: cancel.clone(),
                    },
                );
                let chat = self.clone();
                let initial = turn.clone();
                tokio::spawn(async move {
                    chat.run(initial, profile, sender, cancel).await;
                });
                Ok(turn)
            }
        }
    }
    async fn run(
        &self,
        mut turn: Turn,
        mut profile: Profile,
        sender: watch::Sender<Turn>,
        cancel: CancellationToken,
    ) {
        let provider = self.0.providers.get(profile.kind);
        let result=async {
            let caps=if profile.worker_id.is_some(){let info=self.0.workers.info(&self.0.store,&profile);if !info.capabilities.available{return Err("worker_unavailable");}info.capabilities}else{tokio::select!{biased; _=cancel.cancelled()=>return Err("cancelled"), result=provider.probe(&profile)=>result.map_err(|e|e.code())?}};
            if caps.streaming==Some(false){return Err("model_unavailable");}
            profile.context_tokens=profile.context_tokens.min(caps.context_tokens);
            let budget=profile.context_tokens.checked_sub(profile.max_output_tokens+64).filter(|n|*n>0).ok_or("context_limit")?;
            let context=self.0.store.context(&turn.conversation_id,budget).map_err(|e|if e==StoreError::Invalid{"context_limit"}else{"storage_error"})?;
            let mut stream=if profile.worker_id.is_some(){self.0.workers.stream(self.0.store.clone(),&profile,context).map_err(|e|e.code())?}else{tokio::select!{biased;_=cancel.cancelled()=>return Err("cancelled"),result=provider.stream(&profile,&context)=>result.map_err(|e|e.code())?}};
            let mut checkpoint=Instant::now();
            loop {
                let result=tokio::select!{biased;_=cancel.cancelled()=>return Err("cancelled"),item=stream.next()=>item};
                let Some(chunk)=result else{break;};
                let chunk=chunk.map_err(|e|e.code())?;
                if turn.text.len()+chunk.len()>profile.max_output_tokens.saturating_mul(32){return Err("response_limit");}
                turn.text.push_str(&chunk);
                if checkpoint.elapsed()>=Duration::from_millis(250){
                    self.0.store.checkpoint(&turn.id,&turn.text).map_err(|_|"storage_error")?;
                    checkpoint=Instant::now();
                }
                sender.send_replace(turn.clone());
            }
            if cancel.is_cancelled(){return Err("cancelled");}
            if turn.text.trim().is_empty(){return Err("invalid_provider_response");}
            Ok(())
        }.await;
        let (status, error) = match result {
            Ok(()) => ("committed", None),
            Err("cancelled") => ("cancelled", None),
            Err(code) => ("failed", Some(code)),
        };
        match self.0.store.finish(&turn.id, status, &turn.text, error) {
            Ok(saved) => {
                sender.send_replace(saved);
            }
            Err(_) => {
                turn.status = "failed".into();
                turn.error = Some("storage_error".into());
                if let Ok(saved) =
                    self.0
                        .store
                        .finish(&turn.id, "failed", &turn.text, Some("storage_error"))
                {
                    turn = saved;
                }
                sender.send_replace(turn.clone());
            }
        }
        self.0.active.lock().await.remove(&turn.id);
    }
}

struct ApiError(StatusCode, &'static str, &'static str);
impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::NotFound => Self(StatusCode::NOT_FOUND, "not_found", "Resource not found."),
            StoreError::Conflict => Self(
                StatusCode::CONFLICT,
                "conflict",
                "The conversation or turn is already active or the request conflicts.",
            ),
            StoreError::Invalid => Self(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Invalid request or text length.",
            ),
            StoreError::Database => Self(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_error",
                "Local storage could not complete the request.",
            ),
        }
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0,Json(json!({"code":self.1,"message":self.2,"request_id":Uuid::new_v4().to_string(),"retryable":self.0.is_server_error(),"details":null}))).into_response()
    }
}
fn body<T>(value: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    value
        .map(|Json(v)| v)
        .map_err(|e| ApiError(e.status(), "invalid_request", "Invalid JSON request."))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    title: String,
    profile_id: String,
}
#[derive(Deserialize)]
struct Page {
    before: Option<i64>,
    limit: Option<u32>,
}

async fn capabilities() -> Json<Value> {
    Json(
        json!({"api_version":1,"chat":true,"memory":false,"tools":false,"voice":false,"vision":false}),
    )
}
async fn providers(State(chat): State<Chat>) -> Json<Value> {
    Json(json!(chat.0.profiles.iter().map(|p|json!({"id":p.id,"label":p.label,"kind":p.kind,"model":p.model,"context_tokens":p.context_tokens,"max_output_tokens":p.max_output_tokens})).collect::<Vec<_>>()))
}
async fn models(State(chat): State<Chat>) -> Json<Value> {
    Json(json!(
        join_all(chat.0.profiles.iter().map(|p| async {
            if p.worker_id.is_some() {
                chat.0.workers.info(&chat.0.store, p)
            } else {
                chat.0.providers.info(p).await
            }
        }))
        .await
    ))
}
async fn conversations(State(chat): State<Chat>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(chat.0.store.conversations()?)))
}
async fn create(
    State(chat): State<Chat>,
    input: Result<Json<Create>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let input = body(input)?;
    chat.profile(&input.profile_id)?;
    let title = input.title.trim();
    if title.is_empty() || title.len() > 200 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid_title",
            "Conversation title is required and must be at most 200 bytes.",
        ));
    }
    Ok((
        StatusCode::CREATED,
        Json(json!(
            chat.0.store.create_conversation(title, &input.profile_id)?
        )),
    ))
}
async fn delete(State(chat): State<Chat>, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    chat.0.store.delete_conversation(&id)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn messages(
    State(chat): State<Chat>,
    Path(id): Path<String>,
    Query(page): Query<Page>,
) -> Result<Json<Value>, ApiError> {
    let limit = page.limit.unwrap_or(20).clamp(1, 200);
    let messages = chat
        .0
        .store
        .messages(&id, page.before.unwrap_or(i64::MAX), limit + 1)?;
    let has_more = messages.len() > limit as usize;
    let messages = if has_more {
        messages[1..].to_vec()
    } else {
        messages
    };
    let before = if has_more {
        messages.first().map(|m| m.sequence)
    } else {
        None
    };
    Ok(Json(json!({"messages":messages,"next_before":before})))
}
async fn start(
    State(chat): State<Chat>,
    Path(id): Path<String>,
    input: Result<Json<NewTurn>, JsonRejection>,
) -> Result<(StatusCode, Json<Turn>), ApiError> {
    Ok((
        StatusCode::ACCEPTED,
        Json(chat.start(&id, body(input)?).await?),
    ))
}
async fn turn(State(chat): State<Chat>, Path(id): Path<String>) -> Result<Json<Turn>, ApiError> {
    Ok(Json(chat.0.store.turn(&id)?))
}
async fn cancel(State(chat): State<Chat>, Path(id): Path<String>) -> Result<Json<Turn>, ApiError> {
    let active = chat.0.active.lock().await;
    let turn = chat.0.store.turn(&id)?;
    if let Some(value) = active.get(&id) {
        value.cancel.cancel();
    }
    Ok(Json(turn))
}
fn event_name(status: &str) -> &'static str {
    match status {
        "committed" => "turn.completed",
        "cancelled" => "turn.cancelled",
        "failed" => "turn.failed",
        _ => "turn.snapshot",
    }
}
fn sse_event(name: &str, value: Value) -> Event {
    Event::default().event(name).data(value.to_string())
}
async fn stream(
    State(chat): State<Chat>,
    Path(id): Path<String>,
    device: Option<Extension<xanode_core::devices::Device>>,
) -> Result<impl IntoResponse, ApiError> {
    let active = chat.0.active.lock().await;
    let initial = chat.0.store.turn(&id)?;
    let mut receiver = active.get(&id).map(|a| a.updates.clone());
    drop(active);
    let events = async_stream::stream! {
        if let Some(Extension(device))=&device && !chat.store().device_active(&device.id).unwrap_or(false) { return; }
        let mut previous=initial;
        if let Some(rx)=&mut receiver{previous=rx.borrow_and_update().clone();}
        yield Ok::<_,std::convert::Infallible>(sse_event(event_name(&previous.status),json!(previous)));
        if previous.status!="partial"{return;}
        if let Some(mut rx)=receiver{
            loop {
                if let Some(Extension(device))=&device && !chat.store().device_active(&device.id).unwrap_or(false) { return; }
                tokio::select! {
                    result=rx.changed()=>if result.is_err(){return;},
                    _=tokio::time::sleep(Duration::from_secs(1))=>continue,
                }
                let current=rx.borrow_and_update().clone();
                if current.status!="partial"{
                    yield Ok(sse_event(event_name(&current.status),json!(current)));
                    return;
                }
                if let Some(delta)=current.text.strip_prefix(&previous.text){
                    if !delta.is_empty(){yield Ok(sse_event("turn.delta",json!({"id":current.id,"text":delta,"status":"partial"})));}
                }else{yield Ok(sse_event("turn.snapshot",json!(current)));}
                previous=current;
            }
        }
    };
    Ok(Sse::new(events).keep_alive(KeepAlive::new().interval(Duration::from_secs(10))))
}

pub const ORIGINS: [&str; 6] = [
    "http://127.0.0.1:5173",
    "http://localhost:5173",
    "http://127.0.0.1:4173",
    "http://localhost:4173",
    "http://tauri.localhost",
    "tauri://localhost",
];

pub(crate) async fn local_only(request: Request<axum::body::Body>, next: Next) -> Response {
    if let Some(origin) = request.headers().get(header::ORIGIN)
        && !ORIGINS.iter().any(|allowed| origin == *allowed)
    {
        return ApiError(
            StatusCode::FORBIDDEN,
            "origin_denied",
            "Client origin is not allowed.",
        )
        .into_response();
    }
    if let Some(host) = request.headers().get(header::HOST) {
        let valid = host
            .to_str()
            .ok()
            .and_then(|h| h.parse::<axum::http::uri::Authority>().ok())
            .is_some_and(|a| {
                let host = a.host().trim_matches(['[', ']']);
                host == "localhost"
                    || host
                        .parse::<std::net::IpAddr>()
                        .is_ok_and(|ip| ip.is_loopback())
            });
        if !valid {
            return ApiError(
                StatusCode::FORBIDDEN,
                "host_denied",
                "Client host is not allowed.",
            )
            .into_response();
        }
    }
    next.run(request).await
}

pub fn routes(chat: Chat) -> Router {
    common_routes(chat).layer(middleware::from_fn(local_only))
}

pub fn remote_routes(chat: Chat, auth: crate::auth::Auth) -> Router {
    common_routes(chat).route_layer(middleware::from_fn_with_state(auth, crate::auth::client))
}

fn common_routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/capabilities", get(capabilities))
        .route("/v1/providers", get(providers))
        .route("/v1/models", get(models))
        .route("/v1/conversations", get(conversations).post(create))
        .route("/v1/conversations/{id}", axum::routing::delete(delete))
        .route("/v1/conversations/{id}/messages", get(messages))
        .route("/v1/conversations/{id}/turns", post(start))
        .route("/v1/turns/{id}", get(turn))
        .route("/v1/turns/{id}/stream", get(stream))
        .route("/v1/turns/{id}/cancel", post(cancel))
        .layer(DefaultBodyLimit::max(512 * 1024))
        .with_state(chat)
}

pub fn cors() -> tower_http::cors::CorsLayer {
    tower_http::cors::CorsLayer::new()
        .allow_origin(ORIGINS.map(HeaderValue::from_static))
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::DELETE,
        ])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
}
