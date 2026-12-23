use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use xanode_core::{provider::Profile, store::Store};
use xanode_server::{chat::Chat, router_with_chat};

async fn request(
    app: &Router,
    workspace: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .header("x-xanode-workspace", workspace)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn project_metadata_routes_are_workspace_scoped() {
    let store = Store::memory().unwrap();
    let project = store
        .create_workspace("project", "Fixture project")
        .unwrap();
    let other = store.create_workspace("project", "Other project").unwrap();
    let app = router_with_chat(Chat::new(store, vec![Profile::mock()]).unwrap());
    assert_eq!(
        request(&app, "personal", "GET", "/v1/project", Value::Null)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (status, task) = request(
        &app,
        &project.id,
        "POST",
        "/v1/project/tasks",
        json!({"title":"Fix fixture","plan":"Inspect and test"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let path = format!("/v1/project/tasks/{}", task["id"].as_str().unwrap());
    assert_eq!(
        request(
            &app,
            &other.id,
            "POST",
            &path,
            json!({"revision":1,"title":"Wrong scope","plan":""})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(
            &app,
            &project.id,
            "POST",
            &path,
            json!({"revision":1,"title":"Fix fixture","plan":"Run regression"})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(
            &app,
            &project.id,
            "POST",
            &path,
            json!({"revision":1,"title":"Stale","plan":""})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let (_, own) = request(&app, &project.id, "GET", "/v1/project", Value::Null).await;
    let (_, isolated) = request(&app, &other.id, "GET", "/v1/project", Value::Null).await;
    assert_eq!(own["tasks"][0]["revision"], 2);
    assert_eq!(isolated["tasks"], json!([]));
}
