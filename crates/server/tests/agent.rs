use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tokio::time::{Duration, timeout};
use tower::ServiceExt;
use xanode_core::{agent::TaskState, provider::Profile, store::Store};
use xanode_server::{chat::Chat, router_with_chat};

async fn request(
    router: &Router,
    method: &str,
    path: &str,
    workspace: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = router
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
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
fn draft(conversation: &str, tool: Option<&str>) -> Value {
    json!({"title":"Synthetic report","objective":"Prepare a synthetic report","conversation_id":conversation,"profile_id":"mock","steps":[{"id":"group","title":"Report","instruction":"Prepare report"},{"id":"first","title":"First","instruction":"Draft a sentence","parent":"group","required_tool":tool},{"id":"second","title":"Second","instruction":"Draft another sentence","parent":"group","dependencies":["first"]}]})
}
async fn settled(store: &Store, id: &str) -> xanode_core::agent::AgentPlan {
    timeout(Duration::from_secs(10), async {
        loop {
            let plan = store.agent_plan(id).unwrap();
            if plan.state != TaskState::Running {
                return plan;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn actual_task_turns_dependencies_receipts_and_scope() {
    let store = Store::memory().unwrap();
    let chat = Chat::new(store.clone(), vec![Profile::mock()]).unwrap();
    let router = router_with_chat(chat.clone());
    let conversation = store.create_conversation("Synthetic", "mock").unwrap();
    let (status, plan) = request(
        &router,
        "POST",
        "/v1/agent/plans",
        "personal",
        draft(&conversation.id, None),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = plan["id"].as_str().unwrap();
    let path = format!("/v1/agent/plans/{id}");
    let other = store.create_workspace("project", "Other").unwrap();
    assert_eq!(
        request(&router, "GET", &path, &other.id, Value::Null)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{path}/run"),
            &other.id,
            json!({"revision":1})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{path}/run"),
            "personal",
            json!({"revision":1})
        )
        .await
        .0,
        StatusCode::ACCEPTED
    );
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{path}/run"),
            "personal",
            json!({"revision":1})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let finished = settled(&store, id).await;
    assert_eq!(finished.state, TaskState::Completed);
    for step in &finished.steps[1..] {
        assert_eq!(step.state, TaskState::Completed);
        let turn = store.turn(step.turn_id.as_deref().unwrap()).unwrap();
        assert_eq!(turn.status, "committed");
        assert!(turn.text.contains("deterministic local mock response"));
    }
    let events = store.agent_events(id, 0).unwrap();
    let first_done = events
        .iter()
        .position(|event| {
            event.kind == "step_finished" && event.step_id.as_deref() == Some("first")
        })
        .unwrap();
    let second_started = events
        .iter()
        .position(|event| {
            event.kind == "step_started" && event.step_id.as_deref() == Some("second")
        })
        .unwrap();
    assert!(first_done < second_started);
    assert_eq!(
        store
            .messages(&conversation.id, i64::MAX, 20)
            .unwrap()
            .len(),
        4
    );
    chat.shutdown().await;
}

#[tokio::test]
async fn missing_tool_blocks_dependents_and_cancellation_stops_turn() {
    let store = Store::memory().unwrap();
    let chat = Chat::new(store.clone(), vec![Profile::mock()]).unwrap();
    let router = router_with_chat(chat.clone());
    let conversation = store.create_conversation("Synthetic", "mock").unwrap();
    let (_, plan) = request(
        &router,
        "POST",
        "/v1/agent/plans",
        "personal",
        draft(&conversation.id, Some("memory_create")),
    )
    .await;
    let id = plan["id"].as_str().unwrap();
    let path = format!("/v1/agent/plans/{id}");
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{path}/run"),
            "personal",
            json!({"revision":1})
        )
        .await
        .0,
        StatusCode::ACCEPTED
    );
    let finished = settled(&store, id).await;
    assert_eq!(finished.state, TaskState::Blocked);
    assert_eq!(
        finished.steps[1].error.as_deref(),
        Some("task_tool_unavailable")
    );
    assert_eq!(finished.steps[2].attempts, 0);
    assert!(finished.steps[1].request_id.is_none());
    let (_, plan) = request(
        &router,
        "POST",
        "/v1/agent/plans",
        "personal",
        draft(&conversation.id, None),
    )
    .await;
    let id = plan["id"].as_str().unwrap();
    let path = format!("/v1/agent/plans/{id}");
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{path}/run"),
            "personal",
            json!({"revision":1})
        )
        .await
        .0,
        StatusCode::ACCEPTED
    );
    timeout(Duration::from_secs(2), async {
        loop {
            if let Some(turn_id) = store.agent_plan(id).unwrap().steps[1].turn_id.as_deref()
                && store
                    .turn(turn_id)
                    .is_ok_and(|turn| turn.status == "partial")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let current = store.agent_plan(id).unwrap();
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{path}/cancel"),
            "personal",
            json!({"revision":current.revision})
        )
        .await
        .0,
        StatusCode::OK
    );
    let finished = settled(&store, id).await;
    assert_eq!(finished.state, TaskState::Cancelled);
    assert_eq!(finished.steps[2].attempts, 0);
    chat.shutdown().await;
}

#[tokio::test]
async fn tool_receipt_is_required_and_actual_approval_controls_completion() {
    use axum::{
        Json,
        routing::{get, post},
    };
    use xanode_core::provider::Kind;
    let provider=Router::new()
        .route("/api/tags",get(||async{Json(json!({"models":[{"name":"fixture"}]}))}))
        .route("/api/show",post(||async{Json(json!({"capabilities":["completion","tools"]}))}))
        .route("/api/chat",post(|Json(body):Json<Value>|async move{
            let last=body["messages"].as_array().unwrap().last().unwrap();
            let message=if last["role"]=="tool"{json!({"content":"Fixture response after actual tool result"})}else{json!({"tool_calls":[{"function":{"name":"memory_create","arguments":{"text":"Synthetic agent fact"}}}]})};
            ([("content-type","application/x-ndjson")],format!("{}\n{}\n",json!({"message":message,"done":false}),json!({"done":true,"eval_count":3,"prompt_eval_count":100})))
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let provider = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let profile = Profile {
        kind: Kind::Ollama,
        endpoint,
        context_tokens: 16384,
        max_output_tokens: 4096,
        ..Profile::mock()
    };
    let store = Store::memory().unwrap();
    let chat = Chat::new(store.clone(), vec![profile]).unwrap();
    let router = router_with_chat(chat.clone());
    for approve in [false, true] {
        let conversation = store.create_conversation("Synthetic", "mock").unwrap();
        let mut input = draft(&conversation.id, Some("memory_create"));
        input["steps"].as_array_mut().unwrap().truncate(2);
        let (status, plan) = request(&router, "POST", "/v1/agent/plans", "personal", input).await;
        assert_eq!(status, StatusCode::CREATED);
        let id = plan["id"].as_str().unwrap();
        let path = format!("/v1/agent/plans/{id}");
        assert_eq!(
            request(
                &router,
                "POST",
                &format!("{path}/run"),
                "personal",
                json!({"revision":1})
            )
            .await
            .0,
            StatusCode::ACCEPTED
        );
        let proposal = timeout(Duration::from_secs(8), async {
            loop {
                let plan = store.agent_plan(id).unwrap();
                if let Some(turn) = &plan.steps[1].turn_id
                    && let Ok(turn) = store.turn(turn)
                    && let Some(activity) = turn.activities.iter().find(|activity| {
                        activity.kind == "permission" && activity.status == "pending"
                    })
                {
                    break activity.reference.clone().unwrap();
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let path = format!("/v1/tool-requests/{proposal}");
        let (_, view) = request(&router, "GET", &path, "personal", Value::Null).await;
        assert_eq!(store.workspace_memory().list().unwrap().len(), 0);
        assert!(
            request(
                &router,
                "POST",
                &path,
                "personal",
                json!({"approve":approve,"digest":view["digest"],"nonce":view["nonce"]})
            )
            .await
            .0
            .is_success()
        );
        let finished = settled(&store, id).await;
        if approve {
            assert_eq!(finished.state, TaskState::Completed);
            assert_eq!(
                finished.steps[1].request_id.as_deref(),
                Some(proposal.as_str())
            );
            assert_eq!(store.workspace_memory().list().unwrap().len(), 1);
        } else {
            assert_eq!(finished.state, TaskState::Blocked);
            assert!(finished.steps[1].request_id.is_none());
            assert!(store.workspace_memory().list().unwrap().is_empty());
        }
    }
    chat.shutdown().await;
    provider.abort();
}

#[tokio::test]
async fn transient_provider_retries_are_bounded_and_dependencies_remain_blocked() {
    use xanode_core::provider::Kind;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let profile = Profile {
        kind: Kind::Ollama,
        endpoint,
        ..Profile::mock()
    };
    let store = Store::memory().unwrap();
    let chat = Chat::new(store.clone(), vec![profile]).unwrap();
    let router = router_with_chat(chat.clone());
    let conversation = store.create_conversation("Synthetic", "mock").unwrap();
    let (_, plan) = request(
        &router,
        "POST",
        "/v1/agent/plans",
        "personal",
        draft(&conversation.id, None),
    )
    .await;
    let id = plan["id"].as_str().unwrap();
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("/v1/agent/plans/{id}/run"),
            "personal",
            json!({"revision":1})
        )
        .await
        .0,
        StatusCode::ACCEPTED
    );
    let finished = settled(&store, id).await;
    assert_eq!(finished.state, TaskState::Failed);
    assert_eq!(finished.steps[1].attempts, 2);
    assert_eq!(
        finished.steps[1].error.as_deref(),
        Some("retry_exhausted:provider_offline")
    );
    assert_eq!(finished.steps[2].attempts, 0);
    chat.shutdown().await;
}
