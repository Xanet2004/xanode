use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tower::ServiceExt;
use uuid::Uuid;
use xanode_core::{
    config::RemoteConfig,
    devices::{Scope, random_token},
    provider::{Profile, Providers},
    store::Store,
};
use xanode_server::{
    auth::{Auth, admin_routes},
    chat::Chat,
    remote,
};

struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn config(port: u16) -> RemoteConfig {
    RemoteConfig {
        bind: format!("127.0.0.1:{port}").parse().unwrap(),
        origin: format!("https://localhost:{port}"),
        cert_file: PathBuf::new(),
        key_file: PathBuf::new(),
        web_root: None,
    }
}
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
                .header("host", "localhost:4321")
                .header("content-type", "application/json")
                .header(
                    "x-xanode-worker-session",
                    "11111111-1111-4111-8111-111111111111",
                )
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(data.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn pairing_requires_admin_approval_and_revocation_survives() {
    let store = Store::memory().unwrap();
    let token = random_token();
    let auth = Auth::new(store.clone(), Some(&token)).unwrap();
    let admin = admin_routes(auth.clone());
    let app = remote::router(
        Chat::new(store.clone(), vec![Profile::mock()]).unwrap(),
        auth,
        &config(4321),
    );
    for (host, origin) in [
        ("untrusted.example:4321", "https://localhost:4321"),
        ("localhost:4321", "https://untrusted.example"),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/health")
                    .header("host", host)
                    .header("origin", origin)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    assert_eq!(
        request(
            &admin,
            "POST",
            "/v1/pair/start",
            "bad",
            json!({"scope":"client"})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let (_, code) = request(
        &admin,
        "POST",
        "/v1/pair/start",
        &token,
        json!({"scope":"client"}),
    )
    .await;
    assert_eq!(
        request(
            &app,
            "POST",
            "/v1/pair/finish",
            "",
            json!({"code":"wrong","label":"Fixture"})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (_, pending) = request(
        &app,
        "POST",
        "/v1/pair/finish",
        "",
        json!({"code":code["code"],"label":"Fixture"}),
    )
    .await;
    let id = pending["id"].as_str().unwrap();
    let claim = format!("/v1/pair/{id}/claim");
    let input = json!({"claim_token":pending["claim_token"]});
    assert_eq!(
        request(&app, "POST", &claim, "", input.clone()).await.1["status"],
        "pending"
    );
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("/v1/pair/{id}/approve"),
            &token,
            json!({})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &admin,
            "POST",
            &format!("/v1/pair/{id}/approve"),
            &token,
            json!({})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let (_, session) = request(&app, "POST", &claim, "", input.clone()).await;
    let device = session["device"]["id"].as_str().unwrap();
    let key = session["token"].as_str().unwrap();
    assert_eq!(
        request(&app, "POST", &claim, "", input).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        request(&app, "GET", "/v1/conversations", "", Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&app, "GET", "/v1/conversations", key, Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&app, "GET", "/v1/settings/providers", key, Value::Null)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(&app, "POST", "/v1/worker/heartbeat", key, json!([]))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(&admin, "GET", "/v1/devices", key, Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &admin,
            "POST",
            &format!("/v1/devices/{device}/revoke"),
            &token,
            json!({})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, "GET", "/v1/conversations", key, Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn concurrent_clients_and_worker_disconnect_preserve_local_chat() {
    let store = Store::memory().unwrap();
    let worker = store.issue_device("Worker", Scope::Worker).unwrap();
    let a = store.issue_device("A", Scope::Client).unwrap();
    let b = store.issue_device("B", Scope::Client).unwrap();
    let mut profile = Profile::mock();
    profile.id = "remote".into();
    profile.worker_id = Some(worker.device.id.clone());
    profile.worker_profile = Some("mock".into());
    let chat = Chat::new(store.clone(), vec![Profile::mock(), profile]).unwrap();
    let app = remote::router(chat, Auth::new(store.clone(), None).unwrap(), &config(4321));
    let info = Providers::new().unwrap().info(&Profile::mock()).await;
    assert_eq!(
        request(
            &app,
            "POST",
            "/v1/worker/heartbeat",
            &worker.token,
            json!([info])
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, "GET", "/v1/conversations", &worker.token, Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (_, conversation) = request(
        &app,
        "POST",
        "/v1/conversations",
        &a.token,
        json!({"title":"Synthetic","profile_id":"remote"}),
    )
    .await;
    let path = format!(
        "/v1/conversations/{}/turns",
        conversation["id"].as_str().unwrap()
    );
    let turn = Uuid::new_v4().to_string();
    let input = json!({"client_message_id":turn,"profile_id":"remote","text":"Synthetic"});
    let (a_result, b_result) = tokio::join!(
        request(&app, "POST", &path, &a.token, input.clone()),
        request(&app, "POST", &path, &b.token, input)
    );
    assert_eq!(a_result.0, StatusCode::ACCEPTED);
    assert_eq!(a_result.1["id"], b_result.1["id"]);
    let other = json!({"client_message_id":Uuid::new_v4().to_string(),"profile_id":"remote","text":"Other"});
    assert_eq!(
        request(&app, "POST", &path, &b.token, other).await.0,
        StatusCode::CONFLICT
    );
    let job = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let (_, job) =
                request(&app, "GET", "/v1/worker/jobs", &worker.token, Value::Null).await;
            if !job.is_null() {
                break job;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let job_path = format!("/v1/worker/jobs/{}", job["id"].as_str().unwrap());
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/v1/turns/{turn}/stream"))
                .header("host", "localhost:4321")
                .header("authorization", format!("Bearer {}", b.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.into_body().into_data_stream();
    assert!(
        String::from_utf8_lossy(&stream.next().await.unwrap().unwrap()).contains("turn.snapshot")
    );
    assert!(store.revoke_device(&b.device.id).unwrap());
    assert!(
        tokio::time::timeout(Duration::from_secs(3), stream.next())
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        request(
            &app,
            "POST",
            &job_path,
            &worker.token,
            json!({"kind":"delta","sequence":0,"text":"Worker text"})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert!(store.revoke_device(&worker.device.id).unwrap());
    let turn_path = format!("/v1/turns/{turn}");
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let (_, state) = request(&app, "GET", &turn_path, &a.token, Value::Null).await;
            if state["status"] == "failed" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let (_, conversation) = request(
        &app,
        "POST",
        "/v1/conversations",
        &a.token,
        json!({"title":"Offline worker","profile_id":"mock"}),
    )
    .await;
    let id = conversation["id"].as_str().unwrap();
    let local_turn = Uuid::new_v4().to_string();
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("/v1/conversations/{id}/turns"),
            &a.token,
            json!({"client_message_id":local_turn,"profile_id":"mock","text":"Local"})
        )
        .await
        .0,
        StatusCode::ACCEPTED
    );
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let (_, state) = request(
                &app,
                "GET",
                &format!("/v1/turns/{local_turn}"),
                &a.token,
                Value::Null,
            )
            .await;
            if state["status"] == "committed" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(store.messages(id, i64::MAX, 10).unwrap().len(), 2);
}

#[tokio::test]
async fn verified_tls_remote_chat_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let certificate = cert.cert.pem();
    let cert_path = dir.path().join("cert.pem");
    let key_path = dir.path().join("key.pem");
    std::fs::write(&cert_path, &certificate).unwrap();
    std::fs::write(&key_path, cert.signing_key.serialize_pem()).unwrap();
    let local = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local_address = local.local_addr().unwrap();
    let reservation = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = reservation.local_addr().unwrap().port();
    drop(reservation);
    let mut settings = config(port);
    settings.cert_file = cert_path;
    settings.key_file = key_path;
    let store = Store::memory().unwrap();
    let device = store.issue_device("TLS fixture", Scope::Client).unwrap();
    let worker = store.issue_device("Worker fixture", Scope::Worker).unwrap();
    let file_agent = store
        .issue_device("File fixture", Scope::DeviceAgent)
        .unwrap();
    let mut remote_profile = Profile::mock();
    remote_profile.id = "worker-mock".into();
    remote_profile.worker_id = Some(worker.device.id);
    remote_profile.worker_profile = Some("mock".into());
    let chat = Chat::new(store.clone(), vec![Profile::mock(), remote_profile]).unwrap();
    let admin_token = random_token();
    let auth = Auth::new(store, Some(&admin_token)).unwrap();
    auth.device_jobs()
        .configure(vec![xanode_core::device_files::RemoteRootGrant {
            device_id: file_agent.device.id.clone(),
            workspace_id: "personal".into(),
            root_id: "fixture-root".into(),
        }])
        .unwrap();
    let (_stop, shutdown) = tokio::sync::oneshot::channel::<()>();
    let origin = settings.origin.clone();
    let task = tokio::spawn(remote::serve(local, chat, auth, Some(settings), async {
        let _ = shutdown.await;
    }));
    let trusted = reqwest::Client::builder()
        .no_proxy()
        .add_root_certificate(reqwest::Certificate::from_pem(certificate.as_bytes()).unwrap())
        .build()
        .unwrap();
    let ping = format!("{origin}/v1/health");
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if trusted
                .get(&ping)
                .send()
                .await
                .is_ok_and(|r| r.status().is_success())
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(&ping)
            .send()
            .await
            .is_err()
    );
    let client = trusted;
    let start = Instant::now();
    assert!(
        client
            .get(&ping)
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
    let rtt = start.elapsed();
    let created = client
        .post(format!("{origin}/v1/conversations"))
        .bearer_auth(&device.token)
        .json(&json!({"title":"TLS synthetic","profile_id":"mock"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let id = created["id"].as_str().unwrap();
    let turn = Uuid::new_v4().to_string();
    let start = Instant::now();
    client
        .post(format!("{origin}/v1/conversations/{id}/turns"))
        .bearer_auth(&device.token)
        .json(&json!({"client_message_id":turn,"profile_id":"mock","text":"Synthetic"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let mut response = client
        .get(format!("{origin}/v1/turns/{turn}/stream"))
        .bearer_auth(&device.token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let mut result = String::new();
    let mut ttft = None;
    while let Some(chunk) = response.chunk().await.unwrap() {
        let text = String::from_utf8_lossy(&chunk);
        result.push_str(&text);
        if ttft.is_none() && result.contains("turn.delta") {
            ttft = Some(start.elapsed());
            break;
        }
    }
    drop(response);
    let recovered = client
        .get(format!("{origin}/v1/turns/{turn}/stream"))
        .bearer_auth(&device.token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    result.push_str(&recovered);
    assert!(recovered.contains("turn.snapshot") || recovered.contains("turn.completed"));
    assert!(result.contains("turn.completed"));
    assert!(ttft.is_some());
    println!(
        "Synthetic TLS loopback RTT: {:.2} ms; first delta: {:.2} ms",
        rtt.as_secs_f64() * 1000.0,
        ttft.unwrap().as_secs_f64() * 1000.0
    );
    let worker_config = dir.path().join("worker.toml");
    std::fs::write(&worker_config, "").unwrap();
    let _worker_process = Child(
        std::process::Command::new(env!("CARGO_BIN_EXE_xanode-worker"))
            .env("XANODE_CONFIG", worker_config)
            .env("XANODE_CORE_URL", &origin)
            .env("XANODE_WORKER_TOKEN", &worker.token)
            .env("XANODE_CA_FILE", dir.path().join("cert.pem"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let models = client
                .get(format!("{origin}/v1/models"))
                .bearer_auth(&device.token)
                .send()
                .await
                .unwrap()
                .json::<Vec<Value>>()
                .await
                .unwrap();
            if models
                .iter()
                .any(|m| m["id"] == "worker-mock" && m["capabilities"]["available"] == true)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    let turn = Uuid::new_v4().to_string();
    client
        .post(format!("{origin}/v1/conversations/{id}/turns"))
        .bearer_auth(&device.token)
        .json(
            &json!({"client_message_id":turn,"profile_id":"worker-mock","text":"Synthetic worker"}),
        )
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let response = tokio::time::timeout(Duration::from_secs(8), async {
        client
            .get(format!("{origin}/v1/turns/{turn}/stream"))
            .bearer_auth(&device.token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap()
    })
    .await
    .unwrap();
    assert!(response.contains("turn.completed"));
    assert!(response.contains("deterministic local mock response"));
    drop(_worker_process);
    let file_root = dir.path().join("remote-files");
    let agent_data = dir.path().join("agent-data");
    std::fs::create_dir(&file_root).unwrap();
    std::fs::write(file_root.join("fixture.txt"), "Synthetic remote file").unwrap();
    let agent_config = dir.path().join("device.toml");
    std::fs::write(&agent_config,format!("[[device_roots]]\nid=\"fixture-root\"\nworkspace_id=\"personal\"\npath={}\nwritable=false\n",json!(file_root))).unwrap();
    let agent_process = Child(
        std::process::Command::new(env!("CARGO_BIN_EXE_xanode-device"))
            .env("XANODE_DEVICE_CONFIG", agent_config)
            .env("XANODE_DEVICE_DATA_DIR", agent_data)
            .env("XANODE_CORE_URL", &origin)
            .env("XANODE_DEVICE_TOKEN", &file_agent.token)
            .env("XANODE_CA_FILE", dir.path().join("cert.pem"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    let job=client.post(format!("http://{local_address}/v1/device-jobs")).bearer_auth(&admin_token).json(&json!({"device_id":file_agent.device.id,"workspace_id":"personal","name":"file_read","arguments":{"root":"fixture-root","path":"fixture.txt"}})).send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap();
    let job_id = job["id"].as_str().unwrap();
    let result = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let response = client
                .get(format!("http://{local_address}/v1/device-jobs/{job_id}"))
                .bearer_auth(&admin_token)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json::<Value>()
                .await
                .unwrap();
            if response["status"] == "completed" {
                break response;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(result["result"]["text"], "Synthetic remote file");
    drop(agent_process);
    assert_eq!(
        client
            .post(format!("{origin}/v1/admin/shutdown"))
            .bearer_auth(&admin_token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        client
            .post(format!("http://{local_address}/v1/admin/shutdown"))
            .bearer_auth(&device.token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client
            .post(format!("http://{local_address}/v1/admin/shutdown"))
            .bearer_auth(&admin_token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    tokio::time::timeout(Duration::from_secs(6), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
