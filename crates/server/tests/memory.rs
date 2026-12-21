use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;
use xanode_core::{provider::Profile, store::Store};
use xanode_server::{chat::Chat, router_with_chat};

async fn request(app: &Router, method: &str, path: &str, data: Value) -> (StatusCode, Value) {
    scoped_request(app, "personal", method, path, data).await
}
async fn scoped_request(
    app: &Router,
    workspace: &str,
    method: &str,
    path: &str,
    data: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .header("x-xanode-workspace", workspace)
                .body(Body::from(data.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn workspace_access_and_revocable_grants() {
    let store = Store::memory().unwrap();
    let project = store
        .create_workspace("project", "Synthetic project")
        .unwrap();
    let story = store.create_workspace("story", "Synthetic story").unwrap();
    let story_store = store.for_workspace(&story.id).unwrap();
    let item = story_store
        .workspace_memory()
        .create("The fictional artifact is violet.")
        .unwrap();
    let conversation = story_store.create_conversation("Story", "mock").unwrap();
    let app = router_with_chat(Chat::new(store.clone(), vec![Profile::mock()]).unwrap());
    let (_, found) = scoped_request(
        &app,
        &project.id,
        "POST",
        "/v1/memory/search",
        json!({"query":"artifact violet"}),
    )
    .await;
    assert_eq!(found, json!([]));
    assert_eq!(
        scoped_request(
            &app,
            &project.id,
            "GET",
            &format!("/v1/conversations/{}/messages", conversation.id),
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (_, own) = scoped_request(
        &app,
        &story.id,
        "POST",
        "/v1/memory/search",
        json!({"query":"artifact violet"}),
    )
    .await;
    assert_eq!(own[0]["id"], item.id);
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("/v1/workspaces/{}/grants", project.id),
            json!({"target_id":story.id,"enabled":true})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let (_, shared) = scoped_request(
        &app,
        &project.id,
        "POST",
        "/v1/memory/search",
        json!({"query":"artifact violet"}),
    )
    .await;
    assert_eq!(shared[0]["scope_id"], story.id);
    assert_eq!(
        scoped_request(
            &app,
            &project.id,
            "DELETE",
            &format!("/v1/memory/{}", item.id),
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    store.set_grant(&project.id, &story.id, false).unwrap();
    let (_, revoked) = scoped_request(
        &app,
        &project.id,
        "POST",
        "/v1/memory/search",
        json!({"query":"artifact violet"}),
    )
    .await;
    assert_eq!(revoked, json!([]));
}
async fn turn(app: &Router, conversation: &str, text: &str) -> String {
    let id = Uuid::new_v4().to_string();
    let path = format!("/v1/conversations/{conversation}/turns");
    assert_eq!(
        request(
            app,
            "POST",
            &path,
            json!({"client_message_id":id,"profile_id":"mock","text":text})
        )
        .await
        .0,
        StatusCode::ACCEPTED
    );
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/v1/turns/{id}/stream"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("turn.completed"));
    id
}
#[tokio::test]
async fn memory_api_approval_recall_disable_and_scope_rejection() {
    let store = Store::memory().unwrap();
    let chat = Chat::new(store.clone(), vec![Profile::mock()]).unwrap();
    let app = router_with_chat(chat);
    let (status, result) = request(
        &app,
        "POST",
        "/v1/memory",
        json!({"text":"The fictional bicycle is green."}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let memory_id = result["id"].as_str().unwrap();
    assert_eq!(
        request(
            &app,
            "POST",
            "/v1/memory/search",
            json!({"query":"bicycle","scope_id":"private"})
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (_, result) = request(
        &app,
        "POST",
        "/v1/memory/search",
        json!({"query":"bicycle"}),
    )
    .await;
    assert_eq!(result[0]["id"], memory_id);
    let (_, conversation) = request(
        &app,
        "POST",
        "/v1/conversations",
        json!({"title":"Synthetic","profile_id":"mock"}),
    )
    .await;
    let conversation = conversation["id"].as_str().unwrap();
    let id = turn(&app, conversation, "Hello").await;
    let (_, diagnostic) =
        request(&app, "GET", &format!("/v1/turns/{id}/memory"), Value::Null).await;
    assert_eq!(diagnostic["decision"], "not_requested");
    let id = turn(&app, conversation, "Recall the bicycle color").await;
    let (_, diagnostic) =
        request(&app, "GET", &format!("/v1/turns/{id}/memory"), Value::Null).await;
    assert_eq!(diagnostic["decision"], "searched");
    assert_eq!(diagnostic["hits"], 1);
    assert_eq!(diagnostic["references"][0]["id"], memory_id);
    assert_eq!(diagnostic["references"][0]["version"], 1);
    let _ = turn(
        &app,
        conversation,
        "Remember that the synthetic cat is named Nori",
    )
    .await;
    let (_, list) = request(&app, "GET", "/v1/memory", Value::Null).await;
    let candidate = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["state"] == "candidate")
        .unwrap();
    assert_eq!(candidate["sources"][0]["kind"], "message");
    assert_eq!(
        request(&app, "POST", "/v1/memory/search", json!({"query":"Nori"}))
            .await
            .1,
        json!([])
    );
    assert_eq!(request(&app,"POST",&format!("/v1/memory/{}",candidate["id"].as_str().unwrap()),json!({"text":candidate["text"],"state":"active","pinned":true,"version":candidate["version"]})).await.0,StatusCode::OK);
    assert_eq!(
        request(
            &app,
            "POST",
            "/v1/memory/settings",
            json!({"enabled":false})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let id = turn(&app, conversation, "Recall Nori").await;
    let (_, diagnostic) =
        request(&app, "GET", &format!("/v1/turns/{id}/memory"), Value::Null).await;
    assert_eq!(diagnostic["decision"], "disabled");
    assert_eq!(diagnostic["hits"], 0);
    assert_eq!(
        store.messages(conversation, i64::MAX, 100).unwrap().len(),
        8
    );
}

#[tokio::test]
async fn personal_age_recall_uses_only_active_revisions() {
    let store = Store::memory().unwrap();
    let memory = store.personal_memory();
    let item = memory.create("user has 22 years").unwrap();
    memory.create("The bicycle is 27 years old").unwrap();
    let chat = Chat::new(store, vec![Profile::mock()]).unwrap();
    let app = router_with_chat(chat);
    let (_, conversation) = request(
        &app,
        "POST",
        "/v1/conversations",
        json!({"title":"Synthetic age","profile_id":"mock"}),
    )
    .await;
    let conversation = conversation["id"].as_str().unwrap();
    let id = turn(&app, conversation, "How old am I?").await;
    let (_, diagnostic) =
        request(&app, "GET", &format!("/v1/turns/{id}/memory"), Value::Null).await;
    assert_eq!(
        diagnostic["references"],
        json!([{"id":item.id,"version":item.version}])
    );
    let (_, updated) = request(
        &app,
        "POST",
        &format!("/v1/memory/{}", item.id),
        json!({"text":"user has 23 years","state":"active","pinned":false,"version":item.version}),
    )
    .await;
    let id = turn(&app, conversation, "Check your memory again").await;
    let (_, diagnostic) =
        request(&app, "GET", &format!("/v1/turns/{id}/memory"), Value::Null).await;
    assert_eq!(
        diagnostic["references"],
        json!([{"id":item.id,"version":updated["version"]}])
    );
    let (status, _) = request(&app, "POST", &format!("/v1/memory/{}",item.id), json!({"text":"user has 23 years","state":"disabled","pinned":false,"version":updated["version"]})).await;
    assert_eq!(status, StatusCode::OK);
    let id = turn(&app, conversation, "How old am I?").await;
    let (_, diagnostic) =
        request(&app, "GET", &format!("/v1/turns/{id}/memory"), Value::Null).await;
    assert_eq!(diagnostic["decision"], "no_match");
    assert_eq!(diagnostic["references"], json!([]));
}
