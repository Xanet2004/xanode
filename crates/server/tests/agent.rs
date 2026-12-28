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
async fn scoped_owner_runs_stop_at_the_selected_leaf_and_group() {
    let store = Store::memory().unwrap();
    let chat = Chat::new(store.clone(), vec![Profile::mock()]).unwrap();
    let router = router_with_chat(chat.clone());
    let c = store.create_conversation("Synthetic", "mock").unwrap();
    let mut input = draft(&c.id, None);
    input["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"extra","title":"Other","instruction":"Return a line"}));
    let (_, plan) = request(&router, "POST", "/v1/agent/plans", "personal", input).await;
    let id = plan["id"].as_str().unwrap();
    let path = format!("/v1/agent/plans/{id}/run");
    for invalid in ["second", "unknown"] {
        assert_eq!(
            request(
                &router,
                "POST",
                &path,
                "personal",
                json!({"revision":1,"step_id":invalid})
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
    }
    let mut revision = 1;
    for (target, count) in [("first", 1), ("group", 2), ("extra", 3)] {
        assert_eq!(
            request(
                &router,
                "POST",
                &path,
                "personal",
                json!({"revision":revision,"step_id":target})
            )
            .await
            .0,
            StatusCode::ACCEPTED
        );
        let current = settled(&store, id).await;
        assert_eq!(
            current.state,
            if count < 3 {
                TaskState::Paused
            } else {
                TaskState::Completed
            }
        );
        assert_eq!(
            current.steps[0].state,
            if count < 2 {
                TaskState::Pending
            } else {
                TaskState::Completed
            }
        );
        assert_eq!(
            current.steps.iter().filter(|s| s.turn_id.is_some()).count(),
            count
        );
        revision = current.revision;
        assert_eq!(
            request(
                &router,
                "POST",
                &path,
                "personal",
                json!({"revision":revision,"step_id":target})
            )
            .await
            .0,
            StatusCode::CONFLICT
        );
    }
    chat.shutdown().await;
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
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("{path}/stream?after=1"))
                .header("x-xanode-workspace", "personal")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let stream = String::from_utf8(
        to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert_eq!(
        stream.matches("event: plan.revision").count(),
        events.len() - 1
    );
    assert!(stream.contains("turn_attached") && stream.contains("event: plan.idle"));
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("{path}/stream?after=1"),
            &other.id,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (_, filtered) = request(
        &router,
        "GET",
        &format!("/v1/agent/plans?conversation={}", conversation.id),
        "personal",
        Value::Null,
    )
    .await;
    assert_eq!(filtered[0]["revision"], finished.revision);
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
    let mut revision = draft(&conversation.id, None);
    revision["steps"][1]["instruction"] = json!("Change already executed evidence");
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{path}/replan"),
            "personal",
            json!({"revision":finished.revision,"draft":revision})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let mut revision = draft(&conversation.id, None);
    revision["steps"].as_array_mut().unwrap().push(json!({"id":"third","title":"Extra review","instruction":"Draft a review","parent":"group","dependencies":["second"]}));
    let (status, replanned) = request(
        &router,
        "POST",
        &format!("{path}/replan"),
        "personal",
        json!({"revision":finished.revision,"draft":revision}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replanned["state"], "pending");
    assert_eq!(
        replanned["steps"][1]["turn_id"],
        finished.steps[1].turn_id.as_deref().unwrap()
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
        assert_eq!(
            view["turn_id"],
            store.agent_plan(id).unwrap().steps[1]
                .turn_id
                .as_deref()
                .unwrap()
        );
        assert_eq!(view["status"], "pending");
        assert_eq!(view["id"], proposal);
        assert!(view["arguments"].is_object());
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

#[tokio::test]
async fn provider_plans_substantial_requests_and_replans_without_running_tasks() {
    use axum::{
        Json,
        routing::{get, post},
    };
    use std::sync::{Arc, Mutex};
    use xanode_core::provider::Kind;
    let plan_ref = Arc::new(Mutex::new(None::<(String, i64)>));
    let state = plan_ref.clone();
    let provider=Router::new()
        .route("/api/tags",get(||async{Json(json!({"models":[{"name":"fixture"}]}))}))
        .route("/api/show",post(||async{Json(json!({"capabilities":["completion","tools"]}))}))
        .route("/api/chat",post(move |Json(body):Json<Value>|{let state=state.clone();async move {
            let last=body["messages"].as_array().unwrap().last().unwrap();
            let tools=body["tools"].as_array().cloned().unwrap_or_default();
            let has_plan=tools.iter().any(|tool|tool["function"]["name"]=="agent_plan");
            let has_replan=tools.iter().any(|tool|tool["function"]["name"]=="agent_replan");
            let nested=tools.iter().any(|t|t["function"]["parameters"]["properties"]["steps"]["items"]["properties"]["subtasks"].is_object());
            let malformed=last["role"]!="tool" || body["messages"].as_array().unwrap().iter().any(|m|m["role"]=="user" && m["content"].as_str().is_some_and(|s|s.contains("Invalid outline")));
            let message=if last["content"].as_str().is_some_and(|s|s.contains("Checklist fixture")){
                let steps=(1..=6).map(|n|json!({"title":format!("Phase {n}"),"subtasks":[format!("Connect API {n}"),format!("Check API {n}")]})).collect::<Vec<_>>();
                let draft=json!({"title":"Gallery","steps":steps});
                json!({"content":format!("Draft:\n\x60\x60\x60json\n{draft}\n\x60\x60\x60\nShould I adjust anything?")})
            }else if nested{
                assert_eq!(tools.len(),1);
                let steps=if malformed{json!([{"id":"a","title":"Setup","parent":"a","dependencies":["a"]}])}else{json!([{"title":"Web","subtasks":["React setup","Connect API"]},{"title":"Service","subtasks":["Spring Boot setup"]}])};
                json!({"content":"discarded intermediate planning text","tool_calls":[{"function":{"name":"agent_plan","arguments":{"title":if last["role"]=="tool"{"Corrected"}else{"First"},"steps":steps}}}]})
            }else if last["content"].as_str().is_some_and(|s|s.contains("Inspect fixture")){
                assert!(tools.iter().any(|t|t["function"]["name"]=="agent_tasks"));
                let (id,_)=state.lock().unwrap().clone().unwrap();
                json!({"tool_calls":[{"function":{"name":"agent_tasks","arguments":{"plan_id":id}}}]})
            }else if last["role"]=="tool" && last["content"].as_str().is_some_and(|s|s.contains("Review draft")){
                let view:Value=serde_json::from_str(last["content"].as_str().unwrap()).unwrap();
                assert_eq!(view["steps"][1]["dependencies"],json!(["draft"]));
                json!({"tool_calls":[{"function":{"name":"agent_replan","arguments":{"plan_id":view["id"],"revision":view["revision"],"merge":true,"steps":[{"id":"checks","title":"Checks","instruction":"Check report"},{"id":"spell","parent":"checks","title":"Spell check","instruction":"Review spelling","dependencies":["review"]}]}}}]})
            }else if last["role"]=="tool"{let actual:Value=serde_json::from_str(last["content"].as_str().unwrap()).unwrap();assert_eq!(actual["success"],true);json!({"content":"A verified plan is ready for owner execution."})}
                else if last["content"].as_str().unwrap_or_default().contains("Hello") {assert!(!has_plan);json!({"content":"Hello fixture"})}
                else if last["content"].as_str().unwrap_or_default().contains("React") {json!({"content":"**Fase 1: Setup**\nPaso 1.1 - Initialize React\nPaso 1.2 - Connect Spring Boot"})}
                else if let Some((id,revision))=state.lock().unwrap().clone(){assert!(has_replan);json!({"tool_calls":[{"function":{"name":"agent_replan","arguments":{"plan_id":id,"revision":revision,"title":"Updated plan","objective":"Write and review report","steps":[{"id":"draft","title":"Draft","instruction":"Draft report"},{"id":"review","title":"Review","instruction":"Review draft","dependencies":["draft"]}]}}}]})}
                else {assert!(has_plan);json!({"tool_calls":[{"function":{"name":"agent_plan","arguments":{"title":"Synthetic report","objective":"Write report","steps":[{"id":"draft","title":"Draft","instruction":"Draft report"}]}}}]})};
            ([("content-type","application/x-ndjson")],format!("{}\n{}\n",json!({"message":message,"done":false}),json!({"done":true,"eval_count":3,"prompt_eval_count":100})))
        }}));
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
    let conversation = store.create_conversation("Synthetic", "mock").unwrap();
    for (topic, expected) in [("React and Spring Boot", 1), ("Invalid outline", 0)] {
        let thread = store
            .create_conversation("Synthetic groups", "mock")
            .unwrap();
        let key = uuid::Uuid::new_v4().to_string();
        let (status,_)=request(&router,"POST",&format!("/v1/conversations/{}/turns",thread.id),"personal",json!({"client_message_id":key,"profile_id":"mock","text":format!("{topic}. Tanto tareas como subtareas. Ponlo en los agent tasks de Xanode.")})).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let turn = timeout(Duration::from_secs(8), async {
            loop {
                let t = store.turn(&key).unwrap();
                if t.status != "partial" {
                    break t;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(turn.status, "committed", "{:?}", turn.error);
        assert_eq!(
            turn.activities
                .iter()
                .filter(|a| a.kind == "agent_plan")
                .count(),
            2
        );
        assert!(!turn.text.contains("discarded intermediate"));
        assert!(!turn.text.contains("plan_proposal_limit"));
        let plans = store.agent_plans_for_conversation(&thread.id).unwrap();
        assert_eq!(plans.len(), expected);
        if expected > 0 {
            assert_eq!(plans[0].steps.len(), 5);
            assert_eq!(plans[0].steps[1].spec.parent.as_deref(), Some("g1"));
            assert_eq!(plans[0].state, TaskState::Pending);
            assert!(plans[0].steps.iter().all(|s| s.attempts == 0));
            assert!(turn.text.contains("Connect API"));
        } else {
            assert!(turn.text.contains("no plan saved"));
        }
    }
    for direct in [true, false] {
        let thread = store
            .create_conversation("Synthetic checklist", "mock")
            .unwrap();
        let create = "Checklist fixture. Tareas y subtareas. Ponlo en los agent tasks de Xanode.";
        let save = "guarda el plan en agent tasks";
        let prompts = if direct {
            [create, save]
        } else {
            ["Checklist fixture", save]
        };
        for (index, text) in prompts.iter().enumerate() {
            let key = uuid::Uuid::new_v4().to_string();
            let (status, _) = request(
                &router,
                "POST",
                &format!("/v1/conversations/{}/turns", thread.id),
                "personal",
                json!({"client_message_id":key,"profile_id":"mock","text":text}),
            )
            .await;
            assert_eq!(status, StatusCode::ACCEPTED);
            let turn = timeout(Duration::from_secs(8), async {
                loop {
                    let t = store.turn(&key).unwrap();
                    if t.status != "partial" {
                        break t;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(turn.status, "committed");
            let plans = store.agent_plans_for_conversation(&thread.id).unwrap();
            assert_eq!(plans.len(), usize::from(direct || index > 0));
            if !direct && index == 1 {
                assert!(turn.text.contains("tasks saved from the previous reply"));
                assert!(!turn.text.contains("no plan saved"));
            }
            if direct && index == 1 {
                assert!(turn.text.contains("already has a plan"));
                assert!(!turn.text.contains("no plan saved"));
            }
            if direct && index == 0 {
                assert!(turn.text.contains("Connect API"));
                assert!(!turn.text.contains("Should I adjust"));
                assert!(!turn.text.contains("subtasks"));
                assert!(
                    turn.activities
                        .iter()
                        .any(|a| a.kind == "agent_plan" && a.status == "recorded")
                );
            }
            if let Some(plan) = plans.first() {
                assert_eq!(plan.steps.len(), 18);
                assert_eq!(plan.steps[1].spec.parent.as_deref(), Some("g1"));
                assert_eq!(plan.steps[17].spec.parent.as_deref(), Some("g6"));
                assert_eq!(plan.state, TaskState::Pending);
                assert!(
                    plan.steps
                        .iter()
                        .all(|s| s.attempts == 0 && s.spec.required_tool.is_none())
                );
            }
        }
    }
    let old = store
        .create_conversation("Previous outline", "mock")
        .unwrap();
    for (index, text) in [
        "React web outline",
        "quiero que pongas esos tasks en la interfaz de xanode",
        "pon esas tareas en agent tasks",
        "actualiza las tareas",
    ]
    .iter()
    .enumerate()
    {
        let key = uuid::Uuid::new_v4().to_string();
        let (status, _) = request(
            &router,
            "POST",
            &format!("/v1/conversations/{}/turns", old.id),
            "personal",
            json!({"client_message_id":key,"profile_id":"mock","text":text}),
        )
        .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        timeout(Duration::from_secs(8), async {
            while store.turn(&key).unwrap().status == "partial" {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        if index == 3 {
            let reply = store.turn(&key).unwrap();
            assert!(reply.text.starts_with("Core: 0/2 completed."));
            assert!(reply.text.contains("Run plan"));
            assert!(
                reply
                    .activities
                    .iter()
                    .all(|activity| !matches!(activity.kind.as_str(), "model" | "memory" | "tool"))
            );
        }
        let plans = store.agent_plans_for_conversation(&old.id).unwrap();
        assert_eq!(plans.len(), usize::from(index > 0));
        if index > 0 {
            assert_eq!(plans[0].steps.len(), 2);
        }
    }
    let other = store
        .create_conversation("Synthetic checklist", "mock")
        .unwrap();
    let key = uuid::Uuid::new_v4().to_string();
    let (status,_)=request(&router,"POST",&format!("/v1/conversations/{}/turns",other.id),"personal",json!({"client_message_id":key,"profile_id":"mock","text":"Estructurame una web React y Spring Boot. Haz un paso a paso y ponlo en las agent tasks"})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    timeout(Duration::from_secs(8), async {
        while store.turn(&key).unwrap().status == "partial" {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let saved = store.agent_plans_for_conversation(&other.id).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].steps.len(), 2);
    assert_eq!(saved[0].state, TaskState::Pending);
    assert!(
        saved[0]
            .steps
            .iter()
            .all(|s| s.attempts == 0 && s.spec.required_tool.is_none())
    );
    let path = format!("/v1/conversations/{}/turns", conversation.id);
    for (index, text) in [
        "Hello",
        "Investigate the issue and document the proposed corrections",
        "Revise the plan to add a review step",
        "Inspect fixture",
    ]
    .iter()
    .enumerate()
    {
        let id = uuid::Uuid::new_v4().to_string();
        let (status, _) = request(
            &router,
            "POST",
            &path,
            "personal",
            json!({"client_message_id":id,"profile_id":"mock","text":text}),
        )
        .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let turn = timeout(Duration::from_secs(8), async {
            loop {
                let turn = store.turn(&id).unwrap();
                if turn.status != "partial" {
                    break turn;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(turn.status, "committed", "{:?}", turn.error);
        let plans = store
            .agent_plans_for_conversation(&conversation.id)
            .unwrap();
        if index == 0 {
            assert!(plans.is_empty());
        } else {
            assert_eq!(plans.len(), 1);
            let plan = &plans[0];
            assert_eq!(plan.state, TaskState::Pending);
            assert!(plan.steps.iter().all(|step| step.attempts == 0));
            assert_eq!(plan.last_proposal_turn_id.as_deref(), Some(id.as_str()));
            *plan_ref.lock().unwrap() = Some((plan.id.clone(), plan.revision));
            assert_eq!(plan.revision, index as i64);
        }
    }
    assert_eq!(
        store
            .agent_plans_for_conversation(&conversation.id)
            .unwrap()[0]
            .steps
            .len(),
        4
    );
    chat.shutdown().await;
    provider.abort();
}

#[tokio::test]
async fn pause_and_resume_are_scoped_versioned_and_keep_completed_turns() {
    let store = Store::memory().unwrap();
    let chat = Chat::new(store.clone(), vec![Profile::mock()]).unwrap();
    let router = router_with_chat(chat);
    let c = store.create_conversation("Synthetic", "mock").unwrap();
    let (_, plan) = request(
        &router,
        "POST",
        "/v1/agent/plans",
        "personal",
        draft(&c.id, None),
    )
    .await;
    let id = plan["id"].as_str().unwrap();
    let url = format!("/v1/agent/plans/{id}");
    let (_, started) = request(
        &router,
        "POST",
        &format!("{url}/run"),
        "personal",
        json!({"revision":1}),
    )
    .await;
    assert_eq!(started["state"], "running");
    let other = store.create_workspace("project", "Synthetic").unwrap();
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{url}/pause"),
            &other.id,
            json!({"revision":started["revision"]})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    for _ in 0..15 {
        let current = store.agent_plan(id).unwrap();
        let code = request(
            &router,
            "POST",
            &format!("{url}/pause"),
            "personal",
            json!({"revision":current.revision}),
        )
        .await
        .0;
        if code == StatusCode::OK {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let paused = settled(&store, id).await;
    assert_eq!(paused.state, TaskState::Paused);
    let completed = paused
        .steps
        .iter()
        .find(|step| step.spec.id == "first")
        .unwrap()
        .turn_id
        .clone();
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{url}/resume"),
            "personal",
            json!({"revision":1})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let (code, _) = request(
        &router,
        "POST",
        &format!("{url}/resume"),
        "personal",
        json!({"revision":paused.revision}),
    )
    .await;
    assert_eq!(code, StatusCode::ACCEPTED);
    let done = settled(&store, id).await;
    assert_eq!(done.state, TaskState::Completed);
    if let Some(first) = completed {
        assert_eq!(done.steps[1].turn_id.as_ref(), Some(&first));
    }
    assert!(done.steps[1].turn_id.is_some());
    assert_eq!(done.steps[1].attempts, 1);
    assert_eq!(done.checkpoint.unwrap().step_id, "second");
    assert!(
        store
            .agent_events(id, 0)
            .unwrap()
            .iter()
            .any(|e| e.kind == "checkpoint_restored")
    );
    assert_eq!(
        request(
            &router,
            "POST",
            &format!("{url}/resume"),
            "personal",
            json!({"revision":done.revision})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn temporary_disconnect_restores_dependencies_within_active_budget() {
    use xanode_core::provider::Kind;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let unavailable = Profile {
        kind: Kind::Ollama,
        endpoint,
        ..Profile::mock()
    };
    let fallback = Profile {
        id: "alternate".into(),
        ..Profile::mock()
    };
    let store = Store::memory().unwrap();
    let chat = Chat::new(store.clone(), vec![unavailable, fallback]).unwrap();
    let router = router_with_chat(chat);
    let c = store.create_conversation("Synthetic", "mock").unwrap();
    let (_, plan) = request(
        &router,
        "POST",
        "/v1/agent/plans",
        "personal",
        draft(&c.id, None),
    )
    .await;
    let id = plan["id"].as_str().unwrap();
    let path = format!("/v1/agent/plans/{id}");
    let started = request(
        &router,
        "POST",
        &format!("{path}/run"),
        "personal",
        json!({"revision":1}),
    )
    .await;
    assert_eq!(started.0, StatusCode::ACCEPTED);
    let failed = settled(&store, id).await;
    assert_eq!(failed.state, TaskState::Failed);
    assert_eq!(failed.steps[2].attempts, 0);
    let too_many = request(
        &router,
        "POST",
        &format!("{path}/resume"),
        "personal",
        json!({"revision":failed.revision,"profile_id":"alternate"}),
    )
    .await;
    assert_eq!(too_many.0, StatusCode::CONFLICT);
    assert_eq!(store.agent_plan(id).unwrap().revision, failed.revision);
    let mut revision = failed.revision;
    let mut changed = draft(&c.id, None);
    changed["limits"] = json!({"max_steps":12,"max_attempts":3,"max_seconds":300});
    let (_, replanned) = request(
        &router,
        "POST",
        &format!("{path}/replan"),
        "personal",
        json!({"revision":revision,"draft":changed}),
    )
    .await;
    revision = replanned["revision"].as_i64().unwrap();
    let (result, _) = request(
        &router,
        "POST",
        &format!("{path}/resume"),
        "personal",
        json!({"revision":revision,"profile_id":"alternate"}),
    )
    .await;
    assert_eq!(result, StatusCode::ACCEPTED);
    let done = settled(&store, id).await;
    assert_eq!(done.state, TaskState::Completed);
    assert_eq!(done.steps[1].attempts, 3);
    assert_eq!(done.steps[2].attempts, 1);
}

#[tokio::test]
async fn idle_provider_stops_before_deadline_and_retains_pending_dependency() {
    use axum::{
        Json,
        routing::{get, post},
    };
    use xanode_core::provider::Kind;
    let provider = Router::new()
        .route(
            "/api/tags",
            get(|| async { Json(json!({"models":[{"name":"fixture"}]})) }),
        )
        .route(
            "/api/show",
            post(|| async { Json(json!({"capabilities":["completion"]})) }),
        )
        .route(
            "/api/chat",
            post(|| async {
                tokio::time::sleep(Duration::from_secs(30)).await;
                Json(json!({"done":true}))
            }),
        );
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

    let c = store.create_conversation("Synthetic", "mock").unwrap();
    let mut input = draft(&c.id, None);
    input["limits"] = json!({"max_steps":12,"max_attempts":2,"max_seconds":90,"idle_seconds":5});
    let (_, plan) = request(&router, "POST", "/v1/agent/plans", "personal", input).await;
    let id = plan["id"].as_str().unwrap();
    let url = format!("/v1/agent/plans/{id}");
    let start = request(
        &router,
        "POST",
        &format!("{url}/run"),
        "personal",
        json!({"revision":1}),
    )
    .await;
    assert_eq!(start.0, StatusCode::ACCEPTED);
    let stopped = settled(&store, id).await;
    assert_eq!(stopped.state, TaskState::Blocked);
    assert_eq!(
        stopped.steps[1].error.as_deref(),
        Some("no_provider_progress")
    );
    assert_eq!(stopped.steps[2].attempts, 0);
    let (status, snapshot) = request(
        &router,
        "GET",
        &format!("{url}/checkpoint"),
        "personal",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(snapshot["references"][0]["error"], "no_provider_progress");
    let other = store.create_workspace("project", "Synthetic").unwrap();
    assert_eq!(
        request(
            &router,
            "GET",
            &format!("{url}/checkpoint"),
            &other.id,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    provider.abort();
}
