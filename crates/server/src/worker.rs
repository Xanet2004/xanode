use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    middleware,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use uuid::Uuid;
use xanode_core::{
    devices::Device,
    provider::{
        Capabilities, GenerationEvent, Kind, ModelInfo, Profile, ProviderError, Reasoning,
        TextStream,
    },
    store::{Message, Store},
};

const LEASE: Duration = Duration::from_secs(20);
#[derive(Clone, Default)]
pub struct Workers(Arc<Mutex<HashMap<String, Node>>>);
struct Node {
    session: Uuid,
    seen: Instant,
    models: Vec<ModelInfo>,
    job: Option<Active>,
}
struct Active {
    job: Job,
    delivered: bool,
    id: String,
    next: u64,
    output: mpsc::Sender<Update>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub profile_id: String,
    pub model: String,
    pub kind: Kind,
    pub max_output_tokens: usize,
    #[serde(default)]
    pub context_tokens: Option<usize>,
    pub messages: Vec<Message>,
    #[serde(default)]
    pub reasoning: Option<Reasoning>,
    #[serde(default)]
    pub progress: bool,
    #[serde(default)]
    pub report_usage: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Update {
    Delta {
        sequence: u64,
        text: String,
    },
    Reasoning {
        sequence: u64,
    },
    Usage {
        sequence: u64,
        usage: xanode_core::provider::TokenUsage,
    },
    Complete {
        sequence: u64,
    },
    Failed {
        sequence: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
}
impl Update {
    fn sequence(&self) -> u64 {
        match self {
            Self::Delta { sequence, .. }
            | Self::Reasoning { sequence }
            | Self::Usage { sequence, .. }
            | Self::Complete { sequence }
            | Self::Failed { sequence, .. } => *sequence,
        }
    }
}

impl Workers {
    pub fn info(&self, store: &Store, profile: &Profile) -> ModelInfo {
        let mut caps = Capabilities::unknown(profile);
        caps.available = false;
        if profile
            .worker_id
            .as_ref()
            .is_some_and(|id| store.device_active(id).unwrap_or(false))
            && let Ok(nodes) = self.0.lock()
            && let Some(node) = profile.worker_id.as_ref().and_then(|id| nodes.get(id))
            && node.seen.elapsed() < LEASE
            && let Some(model) = node.models.iter().find(|m| {
                Some(&m.id) == profile.worker_profile.as_ref()
                    && m.model == profile.model
                    && m.kind == profile.kind
            })
        {
            caps = model.capabilities.clone();
        }
        let error = (!caps.available).then(|| "worker_unavailable".into());
        ModelInfo {
            id: profile.id.clone(),
            label: profile.label.clone(),
            model: profile.model.clone(),
            kind: profile.kind,
            capabilities: caps,
            error,
        }
    }
    pub fn stream(
        &self,
        store: Store,
        profile: &Profile,
        context: Vec<Message>,
    ) -> Result<TextStream, ProviderError> {
        let node_id = profile
            .worker_id
            .clone()
            .ok_or(ProviderError::InvalidProfile)?;
        if !self.info(&store, profile).capabilities.available {
            return Err(ProviderError::Offline);
        }
        let mut nodes = self.0.lock().map_err(|_| ProviderError::Offline)?;
        let node = nodes.get_mut(&node_id).ok_or(ProviderError::Offline)?;
        if node.job.as_ref().is_some_and(|job| !job.output.is_closed()) {
            return Err(ProviderError::Rejected);
        }
        let id = Uuid::new_v4().to_string();
        let (output, mut receiver) = mpsc::channel(16);
        let job = Job {
            id: id.clone(),
            profile_id: profile
                .worker_profile
                .clone()
                .ok_or(ProviderError::InvalidProfile)?,
            model: profile.model.clone(),
            kind: profile.kind,
            max_output_tokens: profile.max_output_tokens,
            context_tokens: Some(profile.context_tokens),
            messages: context,
            reasoning: profile.reasoning.clone(),
            progress: true,
            report_usage: true,
        };
        node.job = Some(Active {
            job,
            delivered: false,
            id: id.clone(),
            next: 0,
            output,
        });
        drop(nodes);
        let workers = self.clone();
        Ok(Box::pin(async_stream::stream! {
            let _guard=JobGuard{workers:workers.clone(),node:node_id.clone(),id:id.clone()};
            let deadline=tokio::time::sleep(Duration::from_secs(620));tokio::pin!(deadline);
            let mut heartbeat=tokio::time::interval(Duration::from_secs(1));
            loop {
                tokio::select! {
                    biased;
                    _=&mut deadline=>{yield Err(ProviderError::Timeout);return;}
                    _=heartbeat.tick()=>{
                        let online=workers.0.lock().ok().and_then(|nodes|nodes.get(&node_id).map(|node|node.seen.elapsed()<LEASE)).unwrap_or(false);
                        if !online || !store.device_active(&node_id).unwrap_or(false){yield Err(ProviderError::Offline);return;}
                    }
                    received=receiver.recv()=>match received{
                        Some(Update::Delta{text,..})=>yield Ok(GenerationEvent::Text(text)),
                        Some(Update::Reasoning{..})=>yield Ok(GenerationEvent::Reasoning),
                        Some(Update::Usage{usage,..})=>yield Ok(GenerationEvent::Usage(usage)),
                        Some(Update::Complete{..})=>return,
                        Some(Update::Failed{code,..})=>{yield Err(ProviderError::from_code(code.as_deref().unwrap_or("provider_error")));return;}
                        None=>{yield Err(ProviderError::Offline);return;}
                    }
                }
            }
        }))
    }
}

fn session(headers: &HeaderMap) -> Result<Uuid, StatusCode> {
    headers
        .get("x-xanode-worker-session")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(StatusCode::BAD_REQUEST)
}
struct JobGuard {
    workers: Workers,
    node: String,
    id: String,
}
impl Drop for JobGuard {
    fn drop(&mut self) {
        if let Ok(mut nodes) = self.workers.0.lock()
            && let Some(node) = nodes.get_mut(&self.node)
            && node.job.as_ref().is_some_and(|job| job.id == self.id)
        {
            node.job = None;
        }
    }
}

async fn heartbeat(
    State(workers): State<Workers>,
    Extension(device): Extension<Device>,
    headers: HeaderMap,
    Json(models): Json<Vec<ModelInfo>>,
) -> Result<StatusCode, StatusCode> {
    let session = session(&headers)?;
    if models.len() > 16
        || models.iter().any(|m| {
            m.id.len() > 80
                || m.model.len() > 200
                || m.label.len() > 200
                || m.capabilities.context_tokens > 262144
        })
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut nodes = workers
        .0
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    nodes.retain(|_, node| {
        node.seen.elapsed() < LEASE || node.job.as_ref().is_some_and(|job| !job.output.is_closed())
    });
    let node = nodes.entry(device.id).or_insert_with(|| Node {
        session,
        seen: Instant::now(),
        models: Vec::new(),
        job: None,
    });
    if node.session != session {
        node.job = None;
        node.session = session;
    }
    node.seen = Instant::now();
    node.models = models;
    Ok(StatusCode::NO_CONTENT)
}
async fn poll(
    State(workers): State<Workers>,
    Extension(device): Extension<Device>,
    headers: HeaderMap,
) -> Result<Json<Option<Job>>, StatusCode> {
    let session = session(&headers)?;
    let mut nodes = workers
        .0
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let node = nodes
        .get_mut(&device.id)
        .filter(|n| n.session == session && n.seen.elapsed() < LEASE)
        .ok_or(StatusCode::CONFLICT)?;
    // A worker polls only after its current execution has ended. If a streamed
    // assignment is still present, release it instead of silently replaying it.
    if node.job.as_ref().is_some_and(|job| job.next > 0) {
        node.job = None;
    }
    let job = node
        .job
        .as_mut()
        .filter(|job| job.next == 0 && !job.output.is_closed())
        .map(|job| {
            job.delivered = true;
            job.job.clone()
        });
    Ok(Json(job))
}
async fn status(
    State(workers): State<Workers>,
    Extension(device): Extension<Device>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    let session = session(&headers)?;
    let nodes = workers
        .0
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if nodes
        .get(&device.id)
        .filter(|n| n.session == session && n.seen.elapsed() < LEASE)
        .and_then(|n| n.job.as_ref())
        .is_some_and(|j| j.id == id && !j.output.is_closed())
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}
async fn update(
    State(workers): State<Workers>,
    Extension(device): Extension<Device>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(update): Json<Update>,
) -> Result<StatusCode, StatusCode> {
    let session = session(&headers)?;
    if matches!(&update,Update::Delta{text,..} if text.is_empty()||text.len()>65536) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut nodes = workers
        .0
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let job = nodes
        .get_mut(&device.id)
        .filter(|n| n.session == session && n.seen.elapsed() < LEASE)
        .and_then(|n| n.job.as_mut())
        .filter(|j| j.id == id && j.delivered)
        .ok_or(StatusCode::NOT_FOUND)?;
    if update.sequence() < job.next {
        return Ok(StatusCode::NO_CONTENT);
    }
    if update.sequence() != job.next {
        return Err(StatusCode::CONFLICT);
    }
    job.output.try_send(update).map_err(|error| match error {
        mpsc::error::TrySendError::Full(_) => StatusCode::TOO_MANY_REQUESTS,
        mpsc::error::TrySendError::Closed(_) => StatusCode::NOT_FOUND,
    })?;
    job.next += 1;
    Ok(StatusCode::NO_CONTENT)
}
pub fn routes(workers: Workers, auth: crate::auth::Auth) -> Router {
    Router::new()
        .route("/v1/worker/heartbeat", post(heartbeat))
        .route("/v1/worker/jobs", get(poll))
        .route("/v1/worker/jobs/{id}", get(status).post(update))
        .route_layer(middleware::from_fn_with_state(auth, crate::auth::worker))
        .layer(DefaultBodyLimit::max(128 * 1024))
        .with_state(workers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;
    use xanode_core::{devices::Scope, provider::Providers};
    #[tokio::test]
    async fn expired_worker_lease_ends_stream_and_releases_assignment() {
        let store = Store::memory().unwrap();
        let device = store.issue_device("Fixture", Scope::Worker).unwrap().device;
        let mut profile = Profile::mock();
        profile.worker_id = Some(device.id.clone());
        profile.worker_profile = Some("mock".into());
        let info = Providers::new().unwrap().info(&Profile::mock()).await;
        let workers = Workers::default();
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-xanode-worker-session",
            Uuid::new_v4().to_string().parse().unwrap(),
        );
        heartbeat(
            State(workers.clone()),
            Extension(device.clone()),
            headers,
            Json(vec![info]),
        )
        .await
        .unwrap();
        let mut stream = workers
            .stream(store, &profile, Vec::new())
            .unwrap_or_else(|_| panic!("Worker assignment failed"));
        workers.0.lock().unwrap().get_mut(&device.id).unwrap().seen =
            Instant::now() - LEASE - Duration::from_secs(1);
        assert_eq!(stream.next().await.unwrap(), Err(ProviderError::Offline));
        drop(stream);
        assert!(workers.0.lock().unwrap()[&device.id].job.is_none());
    }
}
