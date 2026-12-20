use axum::{
    Json, Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    routing::{get, post},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;
use xanode_core::{
    provider::{Kind, Profile},
    store::Store,
};
use xanode_server::{chat::Chat, router_with_chat};

async fn request(app: &Router, method: &str, path: &str, data: Value) -> (StatusCode, Vec<u8>) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(data.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (status, body.to_vec())
}
async fn json_request(app: &Router, method: &str, path: &str, data: Value) -> Value {
    let (status, body) = request(app, method, path, data).await;
    assert!(
        status.is_success(),
        "{status}: {}",
        String::from_utf8_lossy(&body)
    );
    serde_json::from_slice(&body).unwrap()
}
async fn create(app: &Router, profile: &str) -> String {
    json_request(
        app,
        "POST",
        "/v1/conversations",
        json!({"title":"Synthetic chat","profile_id":profile}),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .into()
}
async fn start_turn(
    app: &Router,
    id: &str,
    profile: &str,
    text: &str,
    retry: Option<String>,
) -> String {
    let turn = Uuid::new_v4().to_string();
    let value = json!({"client_message_id":turn,"profile_id":profile,"text":text,"retry_of":retry});
    let path = format!("/v1/conversations/{id}/turns");
    let created = json_request(app, "POST", &path, value.clone()).await;
    assert_eq!(created["id"], turn);
    let duplicate = json_request(app, "POST", &path, value).await;
    assert_eq!(duplicate["id"], turn);
    turn
}
async fn stream(app: &Router, id: &str) -> String {
    let (status, bytes) = request(app, "GET", &format!("/v1/turns/{id}/stream"), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    String::from_utf8(bytes).unwrap()
}

#[tokio::test]
async fn cancellation_retry_stream_and_history_are_consistent() {
    let app = router_with_chat(Chat::new(Store::memory().unwrap(), vec![Profile::mock()]).unwrap());
    let a = create(&app, "mock").await;
    let b = create(&app, "mock").await;
    let first = start_turn(&app, &a, "mock", "User request", None).await;
    json_request(
        &app,
        "POST",
        &format!("/v1/turns/{first}/cancel"),
        json!({}),
    )
    .await;
    let events = stream(&app, &first).await;
    assert!(events.contains("turn.cancelled"));
    let attempt = start_turn(&app, &a, "mock", "", Some(first)).await;
    let events = stream(&app, &attempt).await;
    assert!(events.contains("turn.completed"));
    assert!(events.contains("deterministic local mock response"));
    let history = json_request(
        &app,
        "GET",
        &format!("/v1/conversations/{a}/messages"),
        Value::Null,
    )
    .await;
    let messages = history["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages.iter().filter(|m| m["role"] == "user").count(), 1);
    assert_eq!(messages[2]["status"], "committed");
    assert!(
        json_request(
            &app,
            "GET",
            &format!("/v1/conversations/{b}/messages"),
            Value::Null
        )
        .await["messages"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let page = json_request(
        &app,
        "GET",
        &format!("/v1/conversations/{a}/messages?limit=1"),
        Value::Null,
    )
    .await;
    assert_eq!(page["messages"].as_array().unwrap().len(), 1);
    assert!(page["next_before"].is_i64());
    assert_eq!(
        request(
            &app,
            "DELETE",
            &format!("/v1/conversations/{a}"),
            Value::Null
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &app,
            "GET",
            &format!("/v1/conversations/{a}/messages"),
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn rejects_untrusted_browser_origins_and_hosts() {
    let app = router_with_chat(Chat::new(Store::memory().unwrap(), vec![Profile::mock()]).unwrap());
    for (header, value) in [
        ("origin", "https://example.invalid"),
        ("host", "evil.example:3210"),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/conversations")
                    .header(header, value)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn real_http_adapters_and_unavailable_provider() {
    let fake=Router::new()
        .route("/v1/models",get(||async{Json(json!({"data":[{"id":"local","context_length":4096,"supports_streaming":true}]}))}))
        .route("/v1/chat/completions",post(|Json(body):Json<Value>|async move{
            assert_eq!(body["model"],"local");assert_eq!(body["stream"],true);assert!(body.get("tools").is_none());
            ([("content-type","text/event-stream")],"data: {\"choices\":[{\"delta\":{\"content\":\"Strata fixture\"},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n")
        }))
        .route("/api/tags",get(||async{Json(json!({"models":[{"name":"local"}]}))}))
        .route("/api/show",post(|Json(body):Json<Value>|async move{
            assert_eq!(body["model"],"local");Json(json!({"capabilities":["completion","tools"],"model_info":{"local.context_length":4096}}))
        }))
        .route("/api/chat",post(|Json(body):Json<Value>|async move{
            assert_eq!(body["options"]["num_ctx"],4096);assert_eq!(body["model"],"local");
            ([("content-type","application/x-ndjson")],"{\"message\":{\"content\":\"Ollama fixture\"},\"done\":false}\n{\"done\":true}\n")
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });
    let mut strata = Profile::mock();
    strata.id = "strata".into();
    strata.kind = Kind::Strata;
    strata.model = "local".into();
    strata.endpoint = format!("{endpoint}/v1");
    let mut ollama = strata.clone();
    ollama.kind = Kind::Ollama;
    ollama.id = "ollama".into();
    ollama.endpoint = endpoint;
    let app = router_with_chat(Chat::new(Store::memory().unwrap(), vec![strata, ollama]).unwrap());
    let models = json_request(&app, "GET", "/v1/models", Value::Null).await;
    assert_eq!(models[0]["capabilities"]["available"], true);
    assert_eq!(models[1]["capabilities"]["tools"], true);
    for (profile, expected) in [("strata", "Strata fixture"), ("ollama", "Ollama fixture")] {
        let conversation = create(&app, profile).await;
        let id = start_turn(&app, &conversation, profile, "hello", None).await;
        let events = stream(&app, &id).await;
        assert!(events.contains(expected));
        assert!(events.contains("turn.completed"));
    }
    task.abort();
    let _ = task.await;
    let conversation = create(&app, "ollama").await;
    let id = start_turn(&app, &conversation, "ollama", "offline", None).await;
    let events = stream(&app, &id).await;
    assert!(events.contains("provider_offline"));
    assert!(events.contains("turn.failed"));
}
