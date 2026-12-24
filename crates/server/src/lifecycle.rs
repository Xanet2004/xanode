use crate::{auth::Auth, chat::Chat};
use axum::{
    Router,
    extract::State,
    http::{Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use subtle::ConstantTimeEq;
use tokio::sync::RwLock;
use uuid::Uuid;

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn prepare_storage(data: &Path) -> Result<(), &'static str> {
    let marker = data.join("core-version");
    let previous = match fs::read_to_string(marker) {
        Ok(value) => Some(
            semver::Version::parse(value.trim())
                .map_err(|_| "Invalid local Core version marker")?,
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err("Unable to read local Core version marker"),
    };
    let current = semver::Version::parse(VERSION).expect("Package version");
    if previous.as_ref().is_some_and(|version| version > &current) {
        return Err("Downgrade refused: the local database was opened by a newer Core");
    }
    let database = data.join("xanode.sqlite");
    if database.is_file() && previous.as_ref() != Some(&current) {
        let backups = data.join("upgrade-backups");
        fs::create_dir_all(&backups).map_err(|_| "Unable to create upgrade backup directory")?;
        let destination = backups.join(format!("before-{VERSION}-{}.sqlite", Uuid::new_v4()));
        xanode_core::store::Store::snapshot_file(&database, &destination)
            .map_err(|_| "Upgrade stopped: SQLite snapshot could not be created and verified")?;
    }
    Ok(())
}

pub fn record_version(data: &Path) -> std::io::Result<()> {
    // The database writer lock is held when this is called.
    fs::write(data.join("core-version"), VERSION)
}

#[derive(Clone)]
pub struct Lifecycle(Arc<Inner>);
struct Inner {
    token: Option<String>,
    gate: RwLock<()>,
    closing: AtomicBool,
    chat: Chat,
    auth: Auth,
}

impl Lifecycle {
    pub fn new(data: &Path, managed: bool, chat: Chat, auth: Auth) -> Result<Self, &'static str> {
        let token = if managed {
            let file = data.join("core-management-token");
            let token = xanode_core::devices::random_token();
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            use std::io::Write;
            options
                .open(file)
                .and_then(|mut file| file.write_all(token.as_bytes()))
                .map_err(|_| "Unable to prepare local management credential")?;
            Some(token)
        } else {
            None
        };
        Ok(Self(Arc::new(Inner {
            token,
            gate: RwLock::new(()),
            closing: AtomicBool::new(false),
            chat,
            auth,
        })))
    }

    pub fn attach(self, router: Router) -> Router {
        router
            .layer(middleware::from_fn_with_state(self.clone(), admit))
            .merge(
                Router::new()
                    .route("/v1/build", get(build))
                    .route("/v1/local/stop", post(stop))
                    .layer(middleware::from_fn(crate::chat::local_only))
                    .with_state(self),
            )
    }
}

async fn admit(
    State(lifecycle): State<Lifecycle>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let _guard = lifecycle.0.gate.read().await;
    if lifecycle.0.closing.load(Ordering::Acquire) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    next.run(request).await
}

async fn build(State(lifecycle): State<Lifecycle>) -> axum::Json<serde_json::Value> {
    axum::Json(crate::build_info(lifecycle.0.token.is_some()))
}

async fn stop(State(lifecycle): State<Lifecycle>, headers: axum::http::HeaderMap) -> StatusCode {
    let supplied = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    if headers.contains_key(header::ORIGIN)
        || !matches!((supplied, lifecycle.0.token.as_deref()), (Some(a), Some(b)) if bool::from(a.as_bytes().ct_eq(b.as_bytes())))
    {
        return StatusCode::FORBIDDEN;
    }
    let Ok(_guard) = lifecycle.0.gate.try_write() else {
        return StatusCode::CONFLICT;
    };
    if lifecycle.0.chat.lifecycle_busy().await || lifecycle.0.auth.device_jobs().busy() {
        return StatusCode::CONFLICT;
    }
    lifecycle.0.closing.store(true, Ordering::Release);
    lifecycle.0.auth.shutdown_signal().cancel();
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;
    use xanode_core::{provider::Profile, store::Store};

    #[test]
    fn upgrade_verifies_snapshot_and_rejects_downgrade() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path();
        drop(Store::open(&data.join("xanode.sqlite")).unwrap());
        fs::write(data.join("core-version"), "0.7.0").unwrap();
        prepare_storage(data).unwrap();
        let backups = fs::read_dir(data.join("upgrade-backups"))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(backups.len(), 1);
        Store::verify_snapshot(&backups[0].path()).unwrap();
        record_version(data).unwrap();
        prepare_storage(data).unwrap();
        assert_eq!(
            fs::read_dir(data.join("upgrade-backups")).unwrap().count(),
            1
        );
        fs::write(data.join("core-version"), "99.0.0").unwrap();
        assert!(prepare_storage(data).is_err());
    }

    #[tokio::test]
    async fn managed_stop_requires_credential_and_defers_active_voice() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::memory().unwrap();
        let chat = Chat::new(store.clone(), vec![Profile::mock()]).unwrap();
        let auth = Auth::new(store, None).unwrap();
        let lifecycle = Lifecycle::new(directory.path(), true, chat.clone(), auth.clone()).unwrap();
        let token = fs::read_to_string(directory.path().join("core-management-token")).unwrap();
        let router = lifecycle.attach(Router::new());
        let request = |token: &str| {
            Request::builder()
                .method("POST")
                .uri("/v1/local/stop")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            router
                .clone()
                .oneshot(request("invalid"))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let voice = chat.voice_permit().ok().expect("Voice lease");
        assert_eq!(
            router
                .clone()
                .oneshot(request(&token))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        assert!(!auth.shutdown_signal().is_cancelled());
        drop(voice);
        assert_eq!(
            router.oneshot(request(&token)).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
        assert!(auth.shutdown_signal().is_cancelled());
    }
}
