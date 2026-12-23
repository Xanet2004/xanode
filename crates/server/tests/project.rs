use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use xanode_core::{provider::Profile, store::Store};
use xanode_server::{chat::Chat, router_with_chat};

#[tokio::test]
async fn project_workflow_executes_real_isolated_test_when_configured() {
    use xanode_core::{
        archive::checksum,
        config::TerminalConfig,
        device_files::{DeviceFiles, RootConfig},
        project::ProjectCommand,
        store::NewTurn,
        tools::Decision,
    };
    let Some(docker) = std::env::var_os("XANODE_TEST_DOCKER") else {
        eprintln!("Project Docker fixture skipped; XANODE_TEST_DOCKER is unset.");
        return;
    };
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("repo");
    let other_root = fixture.path().join("other-repo");
    let data = fixture.path().join("data");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&other_root).unwrap();
    std::fs::create_dir(&data).unwrap();
    std::fs::write(root.join("value.txt"), "broken\n").unwrap();
    std::fs::write(
        root.join("test.sh"),
        "test \"$(cat value.txt)\" = fixed && printf verified\n",
    )
    .unwrap();
    std::fs::write(root.join("unrelated.txt"), "Preserve this file.\n").unwrap();
    std::fs::write(
        other_root.join("AGENTS.md"),
        "Other project instructions.\n",
    )
    .unwrap();
    std::fs::write(other_root.join("other.txt"), "Unrelated workspace.\n").unwrap();
    let store = Store::open(&data.join("test.sqlite")).unwrap();
    let workspace = store
        .create_workspace("project", "Fixture project")
        .unwrap();
    let other = store.create_workspace("project", "Unrelated").unwrap();
    let scoped = store.for_workspace(&workspace.id).unwrap();
    let root_config = RootConfig {
        id: "repo".into(),
        workspace_id: workspace.id.clone(),
        path: root.clone(),
        writable: true,
    };
    let other_config = RootConfig {
        id: "other-repo".into(),
        workspace_id: other.id.clone(),
        path: other_root.clone(),
        writable: false,
    };
    let files = DeviceFiles::new(vec![root_config.clone(), other_config.clone()], &data).unwrap();
    let chat = Chat::new(store.clone(), vec![Profile::mock()]).unwrap();
    chat.configure_device_files(vec![root_config, other_config], &data)
        .unwrap();
    chat.configure_terminal(TerminalConfig {
        docker_executable: docker.into(),
        timeout_seconds: 15,
    })
    .await
    .unwrap();
    chat.configure_project_commands(vec![ProjectCommand {
        id: "test".into(),
        workspace_id: workspace.id.clone(),
        root: "repo".into(),
        image: "busybox@sha256:ab3c17bffe320906cb217e1ef8d840a2c188a4a133b53216f6f10acb6360981d"
            .into(),
        argv: vec!["/bin/sh".into(), "test.sh".into()],
    }])
    .unwrap();
    let app = router_with_chat(chat);
    let (_, own_root) = request(&app, &workspace.id, "GET", "/v1/project", Value::Null).await;
    let (_, separate_root) = request(&app, &other.id, "GET", "/v1/project", Value::Null).await;
    assert_eq!(own_root["roots"][0]["id"], "repo");
    assert_eq!(
        request(
            &app,
            &workspace.id,
            "POST",
            "/v1/project/open-root",
            json!({"root":"other-repo"})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        separate_root["roots"][0]["instructions"],
        "Other project instructions.\n"
    );
    assert_eq!(
        request(
            &app,
            &workspace.id,
            "POST",
            "/v1/project/source",
            json!({"root":"other-repo","query":{"action":"tree"}})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (status, task) = request(
        &app,
        &workspace.id,
        "POST",
        "/v1/project/tasks",
        json!({"title":"Fix fixture","plan":"Inspect failing test, review patch, rerun"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let run_request = json!({"task_id":task["id"],"revision":task["revision"],"command":"test"});
    let (status, preview) = request(
        &app,
        &workspace.id,
        "POST",
        "/v1/project/tests/preview",
        run_request.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        request(
            &app,
            &other.id,
            "POST",
            "/v1/project/tests/run",
            preview.clone()
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let (status, failed) = request(
        &app,
        &workspace.id,
        "POST",
        "/v1/project/tests/run",
        preview.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["exit_code"], 1);
    let conversation = scoped
        .create_conversation("Fixture coding", "mock")
        .unwrap();
    let turn = uuid::Uuid::new_v4().to_string();
    scoped
        .begin(
            &conversation.id,
            &NewTurn {
                client_message_id: turn.clone(),
                profile_id: "mock".into(),
                text: "Fix fixture".into(),
                retry_of: None,
                attachment_ids: vec![],
            },
        )
        .unwrap();
    let patch=files.preview(&scoped,"file_write",&json!({"root":"repo","path":"value.txt","expected":checksum("broken\n"),"text":"fixed\n"})).unwrap();
    assert!(patch.diff.contains("+fixed"));
    let approval = scoped
        .propose_tool(&turn, "file_write", &json!(patch))
        .unwrap();
    assert!(files.apply(&scoped, &approval.id, &patch).is_err());
    scoped
        .decide_tool(
            &approval.id,
            &Decision {
                approve: true,
                digest: approval.digest,
                nonce: approval.nonce,
            },
        )
        .unwrap();
    scoped.claim_tool(&approval.id).unwrap();
    std::fs::write(root.join("value.txt"), "concurrent edit\n").unwrap();
    assert!(files.apply(&scoped, &approval.id, &patch).is_err());
    scoped
        .finish_tool(&approval.id, "failed", "file_operation_failed")
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("value.txt")).unwrap(),
        "concurrent edit\n"
    );
    let patch=files.preview(&scoped,"file_write",&json!({"root":"repo","path":"value.txt","expected":checksum("concurrent edit\n"),"text":"fixed\n"})).unwrap();
    let approval = scoped
        .propose_tool(&turn, "file_write", &json!(patch))
        .unwrap();
    scoped
        .decide_tool(
            &approval.id,
            &Decision {
                approve: true,
                digest: approval.digest,
                nonce: approval.nonce,
            },
        )
        .unwrap();
    scoped.claim_tool(&approval.id).unwrap();
    files.apply(&scoped, &approval.id, &patch).unwrap();
    scoped
        .finish_tool(&approval.id, "completed", "completed")
        .unwrap();
    assert_eq!(
        request(
            &app,
            &workspace.id,
            "POST",
            "/v1/project/tests/run",
            preview
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let (_, preview) = request(
        &app,
        &workspace.id,
        "POST",
        "/v1/project/tests/preview",
        run_request,
    )
    .await;
    let (status, passed) = request(
        &app,
        &workspace.id,
        "POST",
        "/v1/project/tests/run",
        preview,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(passed["status"], "passed");
    assert_eq!(passed["stdout"], "verified");
    assert_eq!(
        std::fs::read_to_string(root.join("unrelated.txt")).unwrap(),
        "Preserve this file.\n"
    );
    assert_eq!(scoped.project_runs().unwrap().len(), 2);
    assert_eq!(
        std::fs::read_to_string(other_root.join("other.txt")).unwrap(),
        "Unrelated workspace.\n"
    );
    assert!(
        store
            .for_workspace(&other.id)
            .unwrap()
            .project_runs()
            .unwrap()
            .is_empty()
    );
    drop(app);
    drop(scoped);
    drop(store);
    let reopened = Store::open(&data.join("test.sqlite"))
        .unwrap()
        .for_workspace(&workspace.id)
        .unwrap();
    assert_eq!(reopened.project_runs().unwrap().len(), 2);
}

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
    assert_eq!(
        request(
            &app,
            &project.id,
            "POST",
            "/v1/project",
            json!({"icon":"R","color":"#55aa88"})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    let (_, items) = request(&app, "personal", "GET", "/v1/workspaces", Value::Null).await;
    let item = items
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == project.id)
        .unwrap();
    assert_eq!(item["icon"], "R");
    assert_eq!(item["color"], "#55aa88");
}
