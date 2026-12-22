use axum::{
    Json, Router,
    extract::{Path, State},
    http::{Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use uuid::Uuid;
use xanode_core::{
    devices::{Device, Scope, digest, random_token},
    store::Store,
};

#[derive(Clone)]
pub struct Auth(Arc<Inner>);
struct Inner {
    store: Store,
    admin: Option<[u8; 32]>,
    pairing: Mutex<Pairing>,
    shutdown: tokio_util::sync::CancellationToken,
    device_jobs: crate::device_agent::Broker,
}
#[derive(Default)]
struct Pairing {
    code: Option<Code>,
    pending: Vec<Pending>,
}
struct Code {
    value: String,
    scope: Scope,
    expires: Instant,
    attempts: u8,
}
struct Pending {
    id: String,
    label: String,
    scope: Scope,
    claim: [u8; 32],
    expires: Instant,
    approved: bool,
}
#[derive(Serialize)]
struct PendingView {
    id: String,
    label: String,
    scope: Scope,
    approved: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    scope: Scope,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Finish {
    code: String,
    label: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    claim_token: String,
}

impl Auth {
    pub fn new(store: Store, admin: Option<&str>) -> Result<Self, &'static str> {
        if admin.is_some_and(|s| s.len() < 32 || s.len() > 256) {
            return Err("Admin token must contain at least 32 bytes.");
        }
        Ok(Self(Arc::new(Inner {
            store,
            admin: admin.map(digest),
            pairing: Mutex::new(Pairing::default()),
            shutdown: tokio_util::sync::CancellationToken::new(),
            device_jobs: crate::device_agent::Broker::default(),
        })))
    }
    pub fn store(&self) -> &Store {
        &self.0.store
    }
    pub fn shutdown_signal(&self) -> tokio_util::sync::CancellationToken {
        self.0.shutdown.clone()
    }
    pub fn device_jobs(&self) -> &crate::device_agent::Broker {
        &self.0.device_jobs
    }
}
#[derive(Clone, Copy)]
struct Denied(StatusCode, &'static str);
impl IntoResponse for Denied {
    fn into_response(self) -> Response {
        (
            self.0,
            Json(json!({"code":self.1,"message":match self.1{
        "pairing_denied"=>"Pairing code or request is invalid or expired.",
        "unauthorized"=>"A valid device or admin token is required.",
        "forbidden"=>"The token does not permit this operation.",
        "storage_error"=>"Local storage could not complete the request.",
        _=>"The request was denied."
    },"retryable":false,"details":null,"request_id":Uuid::new_v4().to_string()})),
        )
            .into_response()
    }
}
fn unauthorized() -> Denied {
    Denied(StatusCode::UNAUTHORIZED, "unauthorized")
}
fn expired() -> Denied {
    Denied(StatusCode::BAD_REQUEST, "pairing_denied")
}
fn storage() -> Denied {
    Denied(StatusCode::INTERNAL_SERVER_ERROR, "storage_error")
}
fn bearer(headers: &axum::http::HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .filter(|s| !s.is_empty() && s.len() <= 256)
}
pub(crate) async fn admin(
    State(auth): State<Auth>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let valid = auth
        .0
        .admin
        .as_ref()
        .zip(bearer(request.headers()))
        .is_some_and(|(hash, value)| bool::from(hash.ct_eq(&digest(value))));
    if !valid {
        return unauthorized().into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}
async fn authorize(
    auth: Auth,
    scope: Scope,
    mut request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let device =
        match bearer(request.headers()).map(|token| auth.store().authenticate_device(token)) {
            Some(Ok(Some(device))) => device,
            Some(Err(_)) => return storage().into_response(),
            _ => return unauthorized().into_response(),
        };
    if device.scope != scope {
        return Denied(StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    request.extensions_mut().insert(device);
    next.run(request).await
}
pub async fn client(
    State(auth): State<Auth>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    authorize(auth, Scope::Client, request, next).await
}
pub async fn worker(
    State(auth): State<Auth>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    authorize(auth, Scope::Worker, request, next).await
}
pub async fn device_agent(
    State(auth): State<Auth>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    authorize(auth, Scope::DeviceAgent, request, next).await
}

fn clear_expired(pairing: &mut Pairing) {
    let now = Instant::now();
    if pairing.code.as_ref().is_some_and(|c| c.expires <= now) {
        pairing.code = None;
    }
    pairing.pending.retain(|p| p.expires > now);
}
async fn start(State(auth): State<Auth>, Json(input): Json<Start>) -> Result<Json<Value>, Denied> {
    let mut pairing = auth.0.pairing.lock().map_err(|_| storage())?;
    clear_expired(&mut pairing);
    let code = Uuid::new_v4().simple().to_string()[..8].to_ascii_uppercase();
    pairing.code = Some(Code {
        value: code.clone(),
        scope: input.scope,
        expires: Instant::now() + Duration::from_secs(300),
        attempts: 5,
    });
    Ok(Json(
        json!({"code":code,"expires_in":300,"scope":input.scope}),
    ))
}
async fn finish(
    State(auth): State<Auth>,
    Json(input): Json<Finish>,
) -> Result<Json<Value>, Denied> {
    let label = input.label.trim();
    if label.is_empty() || label.len() > 100 {
        return Err(expired());
    }
    let mut pairing = auth.0.pairing.lock().map_err(|_| storage())?;
    clear_expired(&mut pairing);
    let code = pairing.code.as_mut().ok_or_else(expired)?;
    if code.value != input.code.trim().to_ascii_uppercase() {
        code.attempts = code.attempts.saturating_sub(1);
        if code.attempts == 0 {
            pairing.code = None;
        }
        return Err(expired());
    }
    let scope = code.scope;
    pairing.code = None;
    if pairing.pending.len() >= 16 {
        return Err(Denied(StatusCode::TOO_MANY_REQUESTS, "pairing_denied"));
    }
    let id = Uuid::new_v4().to_string();
    let secret = random_token();
    pairing.pending.push(Pending {
        id: id.clone(),
        label: label.into(),
        scope,
        claim: digest(&secret),
        expires: Instant::now() + Duration::from_secs(300),
        approved: false,
    });
    Ok(Json(
        json!({"id":id,"claim_token":secret,"status":"pending"}),
    ))
}
async fn pending(State(auth): State<Auth>) -> Result<Json<Vec<PendingView>>, Denied> {
    let mut pairing = auth.0.pairing.lock().map_err(|_| storage())?;
    clear_expired(&mut pairing);
    Ok(Json(
        pairing
            .pending
            .iter()
            .map(|p| PendingView {
                id: p.id.clone(),
                label: p.label.clone(),
                scope: p.scope,
                approved: p.approved,
            })
            .collect(),
    ))
}
async fn approve(State(auth): State<Auth>, Path(id): Path<String>) -> Result<StatusCode, Denied> {
    let mut pairing = auth.0.pairing.lock().map_err(|_| storage())?;
    clear_expired(&mut pairing);
    pairing
        .pending
        .iter_mut()
        .find(|p| p.id == id)
        .ok_or_else(expired)?
        .approved = true;
    Ok(StatusCode::NO_CONTENT)
}
async fn claim(
    State(auth): State<Auth>,
    Path(id): Path<String>,
    Json(input): Json<Claim>,
) -> Result<Json<Value>, Denied> {
    let mut pairing = auth.0.pairing.lock().map_err(|_| storage())?;
    clear_expired(&mut pairing);
    let index = pairing
        .pending
        .iter()
        .position(|p| p.id == id && bool::from(p.claim.ct_eq(&digest(&input.claim_token))))
        .ok_or_else(expired)?;
    if !pairing.pending[index].approved {
        return Ok(Json(json!({"status":"pending"})));
    }
    let p = &pairing.pending[index];
    let session = auth
        .store()
        .issue_device(&p.label, p.scope)
        .map_err(|_| storage())?;
    pairing.pending.remove(index);
    Ok(Json(
        json!({"status":"approved","token":session.token,"device":session.device}),
    ))
}
async fn devices(State(auth): State<Auth>) -> Result<Json<Vec<Device>>, Denied> {
    Ok(Json(auth.store().devices().map_err(|_| storage())?))
}
async fn revoke(State(auth): State<Auth>, Path(id): Path<String>) -> Result<StatusCode, Denied> {
    if auth.store().revoke_device(&id).map_err(|_| storage())? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Denied(StatusCode::NOT_FOUND, "forbidden"))
    }
}
async fn shutdown(State(auth): State<Auth>) -> StatusCode {
    auth.0.shutdown.cancel();
    StatusCode::NO_CONTENT
}
pub fn admin_routes(auth: Auth) -> Router {
    Router::new()
        .route("/v1/pair/start", post(start))
        .route("/v1/pair/pending", get(pending))
        .route("/v1/pair/{id}/approve", post(approve))
        .route("/v1/devices", get(devices))
        .route("/v1/devices/{id}/revoke", post(revoke))
        .route("/v1/admin/shutdown", post(shutdown))
        .route_layer(middleware::from_fn_with_state(auth.clone(), admin))
        .layer(middleware::from_fn(crate::chat::local_only))
        .with_state(auth)
}
pub fn pairing_routes(auth: Auth) -> Router {
    Router::new()
        .route("/v1/pair/finish", post(finish))
        .route("/v1/pair/{id}/claim", post(claim))
        .layer(axum::extract::DefaultBodyLimit::max(4096))
        .with_state(auth)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn pairing_codes_expire_and_wrong_guesses_are_limited() {
        let auth = Auth::new(Store::memory().unwrap(), None).unwrap();
        let _ = start(
            State(auth.clone()),
            Json(Start {
                scope: Scope::Client,
            }),
        )
        .await
        .unwrap_or_else(|_| panic!("Pairing start failed"));
        for _ in 0..5 {
            assert!(
                finish(
                    State(auth.clone()),
                    Json(Finish {
                        label: "Fixture".into(),
                        code: "wrong".into()
                    })
                )
                .await
                .is_err()
            );
        }
        assert!(auth.0.pairing.lock().unwrap().code.is_none());
        let result = start(
            State(auth.clone()),
            Json(Start {
                scope: Scope::Client,
            }),
        )
        .await
        .unwrap_or_else(|_| panic!("Pairing start failed"));
        auth.0
            .pairing
            .lock()
            .unwrap()
            .code
            .as_mut()
            .unwrap()
            .expires = Instant::now() - Duration::from_secs(1);
        assert!(
            finish(
                State(auth),
                Json(Finish {
                    label: "Fixture".into(),
                    code: result["code"].as_str().unwrap().into()
                })
            )
            .await
            .is_err()
        );
    }
}
