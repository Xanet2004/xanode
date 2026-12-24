//! Read-only remote file jobs. A restart discards pending operations and results.
use crate::auth::Auth;
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::StatusCode,
    middleware,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};
use uuid::Uuid;
use xanode_core::{
    device_files::RemoteRootGrant,
    devices::{Device, Scope, now, random_token},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub device_id: String,
    pub workspace_id: String,
    pub name: String,
    pub arguments: Value,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub operation: Operation,
    pub lease: String,
    pub expires_at: i64,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Completion {
    pub lease: String,
    pub result: Value,
}
struct Entry {
    job: Job,
    claimed: bool,
    result: Option<Value>,
}
#[derive(Default)]
pub struct Broker {
    grants: Mutex<Vec<RemoteRootGrant>>,
    jobs: Mutex<HashMap<String, Entry>>,
}
type ApiResult<T> = Result<T, StatusCode>;
impl Broker {
    pub(crate) fn busy(&self) -> bool {
        self.jobs.lock().map_or(true, |jobs| {
            jobs.values()
                .any(|entry| entry.result.is_none() && entry.job.expires_at > now())
        })
    }
    pub fn configure(&self, grants: Vec<RemoteRootGrant>) -> ApiResult<()> {
        if grants.len() > 64
            || grants.iter().any(|g| {
                Uuid::parse_str(&g.device_id).is_err()
                    || g.workspace_id.is_empty()
                    || g.root_id.is_empty()
                    || g.root_id.len() > 200
            })
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        *self
            .grants
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)? = grants;
        Ok(())
    }
    fn permitted(&self, operation: &Operation) -> ApiResult<()> {
        let root = operation.arguments["root"]
            .as_str()
            .ok_or(StatusCode::BAD_REQUEST)?;
        if !matches!(
            operation.name.as_str(),
            "file_list" | "file_read" | "file_search"
        ) || operation.arguments.to_string().len() > 4096
            || !self
                .grants
                .lock()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                .iter()
                .any(|g| {
                    g.root_id == root
                        && g.workspace_id == operation.workspace_id
                        && g.device_id == operation.device_id
                })
        {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(())
    }
    fn jobs(&self) -> ApiResult<std::sync::MutexGuard<'_, HashMap<String, Entry>>> {
        let mut jobs = self
            .jobs
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        jobs.retain(|_, entry| entry.job.expires_at > now());
        Ok(jobs)
    }
}
async fn enqueue(
    State(auth): State<Auth>,
    Json(operation): Json<Operation>,
) -> ApiResult<Json<Value>> {
    auth.device_jobs().permitted(&operation)?;
    auth.store()
        .for_workspace(&operation.workspace_id)
        .map_err(|_| StatusCode::FORBIDDEN)?;
    if !auth
        .store()
        .devices()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .iter()
        .any(|d| {
            d.id == operation.device_id
                && d.scope == Scope::DeviceAgent
                && !d.revoked
                && d.expires_at > now()
        })
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut jobs = auth.device_jobs().jobs()?;
    if jobs.len() >= 32 {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    let id = Uuid::new_v4().to_string();
    let job = Job {
        id: id.clone(),
        operation,
        lease: random_token(),
        expires_at: now() + 120,
    };
    jobs.insert(
        id.clone(),
        Entry {
            job,
            claimed: false,
            result: None,
        },
    );
    Ok(Json(json!({"id":id})))
}
async fn claim(
    State(auth): State<Auth>,
    Extension(device): Extension<Device>,
) -> ApiResult<Json<Option<Job>>> {
    let mut jobs = auth.device_jobs().jobs()?;
    for entry in jobs.values_mut() {
        if entry.job.operation.device_id == device.id
            && !entry.claimed
            && auth.device_jobs().permitted(&entry.job.operation).is_ok()
            && auth
                .store()
                .for_workspace(&entry.job.operation.workspace_id)
                .is_ok()
        {
            entry.claimed = true;
            return Ok(Json(Some(entry.job.clone())));
        }
    }
    Ok(Json(None))
}
async fn complete(
    State(auth): State<Auth>,
    Extension(device): Extension<Device>,
    Path(id): Path<String>,
    Json(completion): Json<Completion>,
) -> ApiResult<StatusCode> {
    if completion.result.to_string().len() > 8192 {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let mut jobs = auth.device_jobs().jobs()?;
    let entry = jobs.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    if entry.job.operation.device_id != device.id
        || !entry.claimed
        || entry.result.is_some()
        || entry.job.lease != completion.lease
    {
        return Err(StatusCode::FORBIDDEN);
    }
    auth.device_jobs().permitted(&entry.job.operation)?;
    auth.store()
        .for_workspace(&entry.job.operation.workspace_id)
        .map_err(|_| StatusCode::FORBIDDEN)?;
    entry.job.lease.clear();
    entry.result = Some(completion.result);
    Ok(StatusCode::NO_CONTENT)
}
async fn result(State(auth): State<Auth>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let mut jobs = auth.device_jobs().jobs()?;
    let entry = jobs.get(&id).ok_or(StatusCode::NOT_FOUND)?;
    auth.device_jobs().permitted(&entry.job.operation)?;
    auth.store()
        .for_workspace(&entry.job.operation.workspace_id)
        .map_err(|_| StatusCode::FORBIDDEN)?;
    if !auth
        .store()
        .device_active(&entry.job.operation.device_id)
        .unwrap_or(false)
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if entry.result.is_none() {
        return Ok(Json(json!({"status":"pending"})));
    }
    let entry = jobs.remove(&id).ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({"status":"completed","result":entry.result})))
}
pub fn owner_routes(auth: Auth) -> Router {
    Router::new()
        .route("/v1/device-jobs", post(enqueue))
        .route("/v1/device-jobs/{id}", get(result))
        .route_layer(middleware::from_fn_with_state(
            auth.clone(),
            crate::auth::admin,
        ))
        .layer(middleware::from_fn(crate::chat::local_only))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(auth)
}
pub fn remote_routes(auth: Auth) -> Router {
    Router::new()
        .route("/v1/device-agent/jobs", post(claim))
        .route("/v1/device-agent/jobs/{id}", post(complete))
        .route_layer(middleware::from_fn_with_state(
            auth.clone(),
            crate::auth::device_agent,
        ))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(auth)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;
    async fn request(
        app: &Router,
        method: &str,
        path: &str,
        token: &str,
        data: Value,
    ) -> (StatusCode, Value) {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header("Authorization", format!("Bearer {token}"))
                    .header("Content-Type", "application/json")
                    .body(Body::from(data.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 16384).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    #[tokio::test]
    async fn remote_jobs_bind_device_workspace_root_and_single_use_lease() {
        let store = xanode_core::store::Store::memory().unwrap();
        let agent = store.issue_device("Fixture", Scope::DeviceAgent).unwrap();
        let other = store.issue_device("Other", Scope::DeviceAgent).unwrap();
        let worker = store.issue_device("Worker", Scope::Worker).unwrap();
        let admin = "fixture-only-token-at-least-thirty-two-characters";
        let auth = Auth::new(store.clone(), Some(admin)).unwrap();
        auth.device_jobs()
            .configure(vec![RemoteRootGrant {
                device_id: agent.device.id.clone(),
                workspace_id: "personal".into(),
                root_id: "fixture".into(),
            }])
            .unwrap();
        let owner = owner_routes(auth.clone());
        let remote = remote_routes(auth);
        let operation = json!({"device_id":agent.device.id,"workspace_id":"personal","name":"file_read","arguments":{"root":"fixture","path":"test.txt"}});
        assert_eq!(
            request(
                &owner,
                "POST",
                "/v1/device-jobs",
                &agent.token,
                operation.clone()
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
        let mut wrong = operation.clone();
        wrong["workspace_id"] = json!("global");
        assert_eq!(
            request(&owner, "POST", "/v1/device-jobs", admin, wrong)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        let (status, result) = request(&owner, "POST", "/v1/device-jobs", admin, operation).await;
        assert_eq!(status, StatusCode::OK);
        let id = result["id"].as_str().unwrap();
        assert_eq!(
            request(
                &remote,
                "POST",
                "/v1/device-agent/jobs",
                &worker.token,
                Value::Null
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert!(
            request(
                &remote,
                "POST",
                "/v1/device-agent/jobs",
                &other.token,
                Value::Null
            )
            .await
            .1
            .is_null()
        );
        let (_, job) = request(
            &remote,
            "POST",
            "/v1/device-agent/jobs",
            &agent.token,
            Value::Null,
        )
        .await;
        assert_eq!(job["id"], id);
        assert!(
            request(
                &remote,
                "POST",
                "/v1/device-agent/jobs",
                &agent.token,
                Value::Null
            )
            .await
            .1
            .is_null()
        );
        let route = format!("/v1/device-agent/jobs/{id}");
        let completion = json!({"lease":job["lease"],"result":{"text":"Synthetic"}});
        assert_eq!(
            request(&remote, "POST", &route, &other.token, completion.clone())
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            request(&remote, "POST", &route, &agent.token, completion.clone())
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            request(&remote, "POST", &route, &agent.token, completion)
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        let (_, result) = request(
            &owner,
            "GET",
            &format!("/v1/device-jobs/{id}"),
            admin,
            Value::Null,
        )
        .await;
        assert_eq!(result["result"]["text"], "Synthetic");
    }
}
