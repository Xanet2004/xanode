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
async fn file_attachment_reaches_text_provider_and_respects_context_budget() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let fake=Router::new()
        .route("/api/tags",get(||async{Json(json!({"models":[{"name":"fixture"}]}))}))
        .route("/api/show",post(||async{Json(json!({"capabilities":["completion"],"model_info":{"fixture.context_length":4096}}))}))
        .route("/api/chat",post(|Json(body):Json<Value>|async move{
            let user=body["messages"].as_array().unwrap().last().unwrap();
            let content=user["content"].as_str().unwrap();assert!(content.contains("fixture.rs")&&content.contains("fn fixture()"));assert!(user.get("images").is_none()||user["images"].as_array().is_some_and(Vec::is_empty));
            ([("content-type","application/x-ndjson")],"{\"message\":{\"content\":\"File received\"},\"done\":false}\n{\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":60,\"eval_count\":3}\n")
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let provider = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let profile = Profile {
        id: "fixture".into(),
        kind: Kind::Ollama,
        model: "fixture".into(),
        endpoint,
        context_tokens: 4096,
        max_output_tokens: 128,
        ..Profile::mock()
    };
    let store = Store::memory().unwrap();
    let app = router_with_chat(Chat::new(store.clone(), vec![profile]).unwrap());
    let conversation = create(&app, "fixture").await;
    let path = format!("/v1/conversations/{conversation}/attachments");
    assert_eq!(request(&app,"POST",&path,json!({"mime":"application/pdf","filename":"fixture.pdf","data":STANDARD.encode("synthetic")})).await.0,StatusCode::BAD_REQUEST);
    let attachment=json_request(&app,"POST",&path,json!({"mime":"text/plain","filename":"fixture.rs","data":STANDARD.encode("fn fixture() {}\n")})).await;
    let preview = json_request(
        &app,
        "GET",
        &format!("{path}/{}", attachment["id"].as_str().unwrap()),
        Value::Null,
    )
    .await;
    assert_eq!(
        STANDARD.decode(preview["data"].as_str().unwrap()).unwrap(),
        b"fn fixture() {}\n"
    );
    let turn=json_request(&app,"POST",&format!("/v1/conversations/{conversation}/turns"),json!({"client_message_id":Uuid::new_v4().to_string(),"profile_id":"fixture","text":"Analyze the file","attachment_ids":[attachment["id"]]})).await;
    let id = turn["id"].as_str().unwrap();
    assert!(stream(&app, id).await.contains("turn.completed"));
    assert_eq!(store.turn(id).unwrap().text, "File received");
    let large=json_request(&app,"POST",&path,json!({"mime":"text/plain","filename":"large.txt","data":STANDARD.encode("x".repeat(8192))})).await;
    let turn=json_request(&app,"POST",&format!("/v1/conversations/{conversation}/turns"),json!({"client_message_id":Uuid::new_v4().to_string(),"profile_id":"fixture","text":"Analyze","attachment_ids":[large["id"]]})).await;
    let id = turn["id"].as_str().unwrap();
    assert!(stream(&app, id).await.contains("turn.failed"));
    assert_eq!(
        store.turn(id).unwrap().error.as_deref(),
        Some("attachment_context_limit")
    );
    provider.abort();
}

#[tokio::test]
async fn provider_tools_round_trip_and_owner_approval() {
    let fake=Router::new()
        .route("/api/tags",get(||async{Json(json!({"models":[{"name":"fixture"}]}))}))
        .route("/api/show",post(||async{Json(json!({"capabilities":["completion","tools"]}))}))
        .route("/api/chat",post(|Json(body):Json<Value>|async move{
            assert!(body["tools"].as_array().unwrap().iter().any(|t|t["function"]["name"]=="memory_create"));
            let last=body["messages"].as_array().unwrap().last().unwrap();
            let data=if last["role"]=="tool"{let result:Value=serde_json::from_str(last["content"].as_str().unwrap()).unwrap();assert_eq!(last["tool_name"],"memory_create");if result["error"].is_null(){assert_eq!(result["text"],"Synthetic blue fact");}else{assert_eq!(result["error"],"permission_denied_or_expired");}format!("{}\n{}\n",json!({"message":{"content":"Tool result received"},"done":false}),json!({"done":true,"eval_count":3,"prompt_eval_count":100}))}else{format!("{}\n{}\n",json!({"message":{"tool_calls":[{"function":{"name":"memory_create","arguments":{"text":"Synthetic blue fact"}}}]},"done":false}),json!({"done":true,"eval_count":12,"prompt_eval_count":100}))};
            ([("content-type","application/x-ndjson")],data)
        }))
        .route("/v1/models",get(||async{Json(json!({"data":[{"id":"fixture","supports_tools":true}]}))}))
        .route("/v1/chat/completions",post(|Json(body):Json<Value>|async move{
            let last=body["messages"].as_array().unwrap().last().unwrap();
            let events=if last["role"]=="tool"{assert_eq!(last["tool_call_id"],"fixture-call");let result:Value=serde_json::from_str(last["content"].as_str().unwrap()).unwrap();assert!(result["items"].as_array().unwrap().iter().any(|m|m["text"]=="Synthetic blue fact"));vec![json!({"choices":[{"delta":{"content":"Memory retrieved"},"finish_reason":"stop"}]})]}else{vec![json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"fixture-call","function":{"name":"memory_","arguments":"{"}}]}}]}),json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"name":"list","arguments":"}"}}]},"finish_reason":"tool_calls"}]})]};
            ([("content-type","text/event-stream")],format!("{}data: [DONE]\n\n",events.iter().map(|event|format!("data: {event}\n\n")).collect::<String>()))
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let profile = |id: &str, kind, endpoint: String| Profile {
        id: id.into(),
        label: id.into(),
        kind,
        model: "fixture".into(),
        endpoint,
        context_tokens: 16384,
        max_output_tokens: 4096,
        ..Profile::mock()
    };
    let store = Store::memory().unwrap();
    let chat = Chat::new(
        store.clone(),
        vec![
            profile("ollama", Kind::Ollama, endpoint.clone()),
            profile("strata", Kind::Strata, format!("{endpoint}/v1")),
        ],
    )
    .unwrap();
    let app = router_with_chat(chat);
    for approve in [false, true] {
        let conversation = create(&app, "ollama").await;
        let id = start_turn(&app, &conversation, "ollama", "Store synthetic fact", None).await;
        let proposal = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let state =
                    json_request(&app, "GET", &format!("/v1/turns/{id}"), Value::Null).await;
                if let Some(pending) = state["activities"].as_array().and_then(|activities| {
                    activities
                        .iter()
                        .find(|a| a["kind"] == "permission" && a["status"] == "pending")
                }) {
                    break pending["reference"].as_str().unwrap().to_owned();
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
        })
        .await
        .unwrap();
        assert!(store.workspace_memory().list().unwrap().is_empty());
        let path = format!("/v1/tool-requests/{proposal}");
        let view = json_request(&app, "GET", &path, Value::Null).await;
        let decision = json!({"approve":approve,"digest":view["digest"],"nonce":view["nonce"]});
        json_request(&app, "POST", &path, decision.clone()).await;
        assert!(!request(&app, "POST", &path, decision).await.0.is_success());
        let events = stream(&app, &id).await;
        if approve {
            assert!(events.contains("Tool result received"), "{events}");
        } else {
            assert!(events.contains("permission_denied_or_expired"), "{events}");
            assert!(
                store
                    .turn(&id)
                    .unwrap()
                    .text
                    .contains("No successful result was recorded")
            );
        }
        assert!(events.contains("turn.completed"));
        assert_eq!(
            store.workspace_memory().list().unwrap().len(),
            usize::from(approve)
        );
    }
    let conversation = create(&app, "strata").await;
    let id = start_turn(&app, &conversation, "strata", "List memories", None).await;
    let events = stream(&app, &id).await;
    assert!(events.contains("Memory retrieved"), "{events}");
    task.abort();
}

#[tokio::test]
async fn personal_fact_lookup_uses_verified_value_without_model_guessing() {
    let store = Store::memory().unwrap();
    let memory = store.workspace_memory();
    memory.create("My name is Nori").unwrap();
    memory.create("assistant.name = Lumi").unwrap();
    let app = router_with_chat(Chat::new(store.clone(), vec![Profile::mock()]).unwrap());
    let conversation = create(&app, "mock").await;
    for (question, value) in [("¿Cómo me llamo?", "Nori"), ("¿Cómo te llamas?", "Lumi")] {
        let id = start_turn(&app, &conversation, "mock", question, None).await;
        assert!(stream(&app, &id).await.contains("turn.completed"));
        let turn = store.turn(&id).unwrap();
        assert_eq!(turn.text, value);
        assert!(turn.activities.iter().any(|a| a.status == "verified_fact"));
        assert!(!turn.activities.iter().any(|a| a.kind == "generation"));
    }
    memory.create("user.name = Riku").unwrap();
    let id = start_turn(&app, &conversation, "mock", "What is my name?", None).await;
    assert!(stream(&app, &id).await.contains("turn.completed"));
    let reply = store.turn(&id).unwrap().text;
    assert!(
        reply.contains("Conflicting approved values")
            && reply.contains("Nori")
            && reply.contains("Riku")
    );
}

#[tokio::test]
async fn memory_update_uses_exact_revision_and_verified_receipt_with_small_context() {
    let store = Store::memory().unwrap();
    let item = store.workspace_memory().create("My name is Nori").unwrap();
    let memory_id = item.id.clone();
    let fake = Router::new()
        .route("/api/tags", get(|| async { Json(json!({"models":[{"name":"fixture"}]})) }))
        .route("/api/show", post(|| async { Json(json!({"capabilities":["completion","tools"],"model_info":{"fixture.context_length":10240}})) }))
        .route("/api/chat", post(move |Json(body): Json<Value>| {
            let id = memory_id.clone();
            async move {
                assert_eq!(body["options"]["num_ctx"], 10240);
                let last = body["messages"].as_array().unwrap().last().unwrap();
                let message = if last["role"] != "tool" {
                    json!({"tool_calls":[{"function":{"name":"memory_get","arguments":{"id":id}}}]})
                } else {
                    let result: Value = serde_json::from_str(last["content"].as_str().unwrap()).unwrap();
                    if last["tool_name"] == "memory_get" {
                        assert_eq!(result["fact"]["subject"], "user");
                        json!({"tool_calls":[{"function":{"name":"memory_update","arguments":{"id":id,"version":result["version"],"fact":{"subject":"user","key":"name","value":"Riku"}}}}]})
                    } else {
                        assert_eq!(result["success"], true);
                        assert_eq!(result["status"], "updated");
                        assert_eq!(result["version"], 2);
                        json!({"content":"The record was updated."})
                    }
                };
                ([("content-type", "application/x-ndjson")], format!("{}\n{}\n", json!({"message":message,"done":false}), json!({"done":true,"done_reason":"stop","eval_count":20,"prompt_eval_count":1000})))
            }
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let profile = Profile {
        id: "fixture".into(),
        kind: Kind::Ollama,
        model: "fixture".into(),
        endpoint,
        context_tokens: 10240,
        max_output_tokens: 8192,
        ..Profile::mock()
    };
    let app = router_with_chat(Chat::new(store.clone(), vec![profile]).unwrap());
    let conversation = create(&app, "fixture").await;
    let id = start_turn(&app, &conversation, "fixture", "Update my memory", None).await;
    let proposal = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let state = json_request(&app, "GET", &format!("/v1/turns/{id}"), Value::Null).await;
            if let Some(pending) = state["activities"].as_array().and_then(|activities| {
                activities
                    .iter()
                    .find(|a| a["kind"] == "permission" && a["status"] == "pending")
            }) {
                break pending["reference"].as_str().unwrap().to_owned();
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(store.workspace_memory().get(&item.id).unwrap().version, 1);
    let path = format!("/v1/tool-requests/{proposal}");
    let view = json_request(&app, "GET", &path, Value::Null).await;
    json_request(
        &app,
        "POST",
        &path,
        json!({"approve":true,"digest":view["digest"],"nonce":view["nonce"]}),
    )
    .await;
    let events = stream(&app, &id).await;
    assert!(events.contains("turn.completed"));
    let turn = store.turn(&id).unwrap();
    assert!(
        turn.text
            .contains("Core verification: memory_update: updated")
    );
    assert_eq!(
        turn.usage.unwrap().completion_reason.as_deref(),
        Some("stop")
    );
    assert_eq!(store.workspace_memory().get(&item.id).unwrap().version, 2);
    assert_eq!(
        store.workspace_memory().versions(&item.id).unwrap().len(),
        2
    );
    task.abort();
}

#[tokio::test]
async fn mcp_http_metadata_is_scoped_and_allowlisted() {
    let fake=Router::new().route("/mcp",post(|headers:axum::http::HeaderMap,Json(body):Json<Value>|async move{
        match body["method"].as_str().unwrap(){
            "initialize"=>([("mcp-session-id","synthetic-session"),("content-type","application/json")],json!({"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25","capabilities":{"tools":{}}}}).to_string()),
            "notifications/initialized"=>{assert_eq!(headers["mcp-session-id"],"synthetic-session");assert_eq!(headers["mcp-protocol-version"],"2025-11-25");([("mcp-session-id","synthetic-session"),("content-type","application/json")],String::new())},
            "tools/list"=>{assert_eq!(headers["mcp-session-id"],"synthetic-session");([("mcp-session-id","synthetic-session"),("content-type","text/event-stream")],format!("data: {}\n\n",json!({"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"allowed","inputSchema":{"type":"object"}},{"name":"denied","inputSchema":{"type":"object"}}]}})))},
            _=>panic!("Unexpected MCP method"),
        }
    }).delete(||async{StatusCode::NO_CONTENT}));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/mcp", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let chat = Chat::new(Store::memory().unwrap(), vec![Profile::mock()]).unwrap();
    let config = xanode_core::mcp::ServerConfig {
        id: "fixture".into(),
        workspace_id: "personal".into(),
        endpoint,
        tools: vec!["allowed".into()],
    };
    assert!(
        !xanode_core::mcp::ServerConfig {
            endpoint: "http://192.0.2.1:8080/mcp".into(),
            ..config.clone()
        }
        .validate()
    );
    chat.configure_mcp(vec![config]).unwrap();
    let app = router_with_chat(chat);
    let result = json_request(&app, "POST", "/v1/mcp/fixture/discover", Value::Null).await;
    assert_eq!(result["tools"].as_array().unwrap().len(), 1);
    assert_eq!(result["tools"][0]["name"], "allowed");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/mcp/fixture/discover")
                .header("x-xanode-workspace", "global")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    task.abort();
}

#[tokio::test]
async fn vision_payloads_scope_failure_and_delegate() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
    use std::io::Cursor;
    let mut buffer = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::from_pixel(400, 200, Rgb([220, 20, 10])))
        .write_to(&mut buffer, ImageFormat::Png)
        .unwrap();
    let original = STANDARD.encode(buffer.into_inner());
    let fake=Router::new()
        .route("/api/tags",get(||async{Json(json!({"models":[{"name":"vision"}]}))}))
        .route("/api/show",post(||async{Json(json!({"capabilities":["completion","vision"]}))}))
        .route("/api/chat",post(|Json(body):Json<Value>|async move{
            let last=body["messages"].as_array().unwrap().last().unwrap();
            let data=STANDARD.decode(last["images"][0].as_str().unwrap()).unwrap();
            let image=image::load_from_memory(&data).unwrap();assert_eq!((image.width(),image.height()),(128,64));
            assert_eq!(body["keep_alive"],0);assert_eq!(body["truncate"],false);
            let context=body["options"]["num_ctx"].as_u64().unwrap();
            if context==10240 {assert!(body["options"]["num_predict"].as_u64().unwrap()<8192);}else{assert_eq!(context,4096);}
            ([("content-type","application/x-ndjson")],"{\"message\":{\"content\":\"Synthetic image read\"},\"done\":false}\n{\"done\":true}\n")
        }))
        .route("/v1/models",get(||async{Json(json!({"data":[{"id":"vision","supports_vision":true}]}))}))
        .route("/v1/chat/completions",post(|Json(body):Json<Value>|async move{
            let last=body["messages"].as_array().unwrap().last().unwrap();
            assert_eq!(last["content"][0]["type"],"text");
            let data=last["content"][1]["image_url"]["url"].as_str().unwrap().strip_prefix("data:image/png;base64,").unwrap();
            let image=image::load_from_memory(&STANDARD.decode(data).unwrap()).unwrap();assert_eq!((image.width(),image.height()),(128,64));
            ([("content-type","text/event-stream")],"data: {\"choices\":[{\"delta\":{\"content\":\"Synthetic image read\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n")
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });
    let mut ollama = Profile::mock();
    ollama.kind = Kind::Ollama;
    ollama.id = "vision-ollama".into();
    ollama.model = "vision".into();
    ollama.endpoint = endpoint.clone();
    let mut strata = ollama.clone();
    strata.id = "vision-strata".into();
    strata.kind = Kind::Strata;
    strata.endpoint = format!("{endpoint}/v1");
    let mut constrained = ollama.clone();
    constrained.id = "vision-constrained".into();
    constrained.context_tokens = 10240;
    constrained.max_output_tokens = 8192;
    let store = Store::memory().unwrap();
    let chat = Chat::new(
        store.clone(),
        vec![Profile::mock(), ollama, strata, constrained],
    )
    .unwrap();
    let app = router_with_chat(chat.clone());
    let text_conversation = create(&app, "mock").await;
    let path = format!("/v1/conversations/{text_conversation}/attachments");
    assert_eq!(
        request(
            &app,
            "POST",
            &path,
            json!({"mime":"image/jpeg","data":original})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let item = json_request(
        &app,
        "POST",
        &path,
        json!({"mime":"image/png","data":original}),
    )
    .await;
    let attachment = item["id"].as_str().unwrap();
    let start = json!({"client_message_id":Uuid::new_v4().to_string(),"profile_id":"mock","text":"What is in this image?","attachment_ids":[attachment]});
    let other = create(&app, "mock").await;
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("/v1/conversations/{other}/turns"),
            start.clone()
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let turn = json_request(
        &app,
        "POST",
        &format!("/v1/conversations/{text_conversation}/turns"),
        start,
    )
    .await;
    let events = stream(&app, turn["id"].as_str().unwrap()).await;
    assert!(events.contains("vision_unavailable"));
    assert!(!events.contains(&original));
    let project = store
        .create_workspace("project", "Synthetic isolated scope")
        .unwrap();
    let cross = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("{path}/{attachment}"))
                .header("X-Xanode-Workspace", project.id)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cross.status(), StatusCode::NOT_FOUND);
    chat.configure_vision(xanode_core::attachments::VisionConfig {
        delegate_profile: Some("vision-ollama".into()),
        max_dimension: 128,
        tokens_per_image: 1024,
    })
    .unwrap();
    let retry = start_turn(
        &app,
        &text_conversation,
        "mock",
        "",
        Some(turn["id"].as_str().unwrap().into()),
    )
    .await;
    let events = stream(&app, &retry).await;
    assert!(events.contains("Synthetic image read"));
    assert!(events.contains("vision-ollama"));
    for profile in ["vision-ollama", "vision-strata", "vision-constrained"] {
        let conversation = create(&app, profile).await;
        let item = json_request(
            &app,
            "POST",
            &format!("/v1/conversations/{conversation}/attachments"),
            json!({"mime":"image/png","data":original}),
        )
        .await;
        let text = if profile == "vision-constrained" {
            "Read the image. ".repeat(32)
        } else {
            "Read the image".into()
        };
        let turn=json_request(&app,"POST",&format!("/v1/conversations/{conversation}/turns"),json!({"client_message_id":Uuid::new_v4().to_string(),"profile_id":profile,"text":text,"attachment_ids":[item["id"]]})).await;
        let events = stream(&app, turn["id"].as_str().unwrap()).await;
        assert!(events.contains("turn.completed"));
        assert!(!events.contains(&original));
        let page = json_request(
            &app,
            "GET",
            &format!("/v1/conversations/{conversation}/messages"),
            Value::Null,
        )
        .await;
        assert_eq!(page["messages"][0]["attachments"][0]["id"], item["id"]);
        assert_eq!(page["messages"][1]["inference_profile_id"], profile);
        if profile == "vision-constrained" {
            assert!(
                page["messages"][1]["usage"]["effective_output_tokens"]
                    .as_u64()
                    .unwrap()
                    < 8192
            );
        }
        let reused = json_request(
            &app,
            "POST",
            &format!(
                "/v1/conversations/{conversation}/attachments/{}/reuse",
                item["id"].as_str().unwrap()
            ),
            json!({}),
        )
        .await;
        assert_ne!(reused["id"], item["id"]);
    }
    task.abort();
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
        .route("/v1/models",get(||async{Json(json!({"data":[{"id":"local","context_length":32768,"max_output_tokens":4096,"supports_streaming":true}]}))}))
        .route("/v1/chat/completions",post(|Json(body):Json<Value>|async move{
            assert_eq!(body["model"],"local");assert_eq!(body["stream"],true);assert_eq!(body["max_tokens"],4096);assert_eq!(body["stream_options"]["include_usage"],true);assert!(body.get("tools").is_none());
            assert_eq!(body["messages"][0]["role"],"system");let system=body["messages"][0]["content"].as_str().unwrap();assert!(system.contains("Xanode") && system.contains("Strata") && system.contains("user's age: 22") && system.contains("cannot query databases") && system.contains("Current UTC date"));
            ([("content-type","text/event-stream")],"data: {\"choices\":[{\"delta\":{\"content\":\"Strata fixture\"},\"finish_reason\":\"stop\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":180,\"completion_tokens\":30,\"completion_tokens_details\":{\"reasoning_tokens\":20}}}\n\ndata: [DONE]\n\n")
        }))
        .route("/api/tags",get(||async{Json(json!({"models":[{"name":"local"}]}))}))
        .route("/api/show",post(|Json(body):Json<Value>|async move{
            assert_eq!(body["model"],"local");Json(json!({"capabilities":["completion","tools"],"model_info":{"local.context_length":16384}}))
        }))
        .route("/api/chat",post(|Json(body):Json<Value>|async move{
            assert_eq!(body["options"]["num_ctx"],16384);assert_eq!(body["options"]["num_predict"],4096);assert_eq!(body["model"],"local");
            assert_eq!(body["messages"][0]["role"],"system");let system=body["messages"][0]["content"].as_str().unwrap();assert!(system.contains("Ollama") && system.contains("user's age: 22") && system.contains("cannot query databases") && system.contains("Current UTC date"));
            ([("content-type","application/x-ndjson")],"{\"message\":{\"content\":\"Ollama fixture\"},\"done\":false}\n{\"done\":true,\"prompt_eval_count\":180,\"eval_count\":30}\n")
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
    strata.context_tokens = 32768;
    strata.max_output_tokens = 8192;
    let mut ollama = strata.clone();
    ollama.kind = Kind::Ollama;
    ollama.id = "ollama".into();
    ollama.endpoint = endpoint;
    ollama.max_output_tokens = 4096;
    let store = Store::memory().unwrap();
    store.personal_memory().create("user.age = 22").unwrap();
    let app = router_with_chat(Chat::new(store, vec![strata, ollama]).unwrap());
    let models = json_request(&app, "GET", "/v1/models", Value::Null).await;
    assert_eq!(models[0]["capabilities"]["available"], true);
    assert_eq!(models[1]["capabilities"]["tools"], true);
    for (profile, expected) in [("strata", "Strata fixture"), ("ollama", "Ollama fixture")] {
        let conversation = create(&app, profile).await;
        let id = start_turn(
            &app,
            &conversation,
            profile,
            "What is my age, and explain how you know?",
            None,
        )
        .await;
        let events = stream(&app, &id).await;
        assert!(events.contains(expected));
        assert!(events.contains("turn.completed"));
        let saved = json_request(&app, "GET", &format!("/v1/turns/{id}"), Value::Null).await;
        assert_eq!(saved["usage"]["prompt_tokens"], 180);
        assert_eq!(saved["usage"]["output_tokens"], 30);
        if profile == "strata" {
            assert_eq!(saved["usage"]["reasoning_tokens"], 20);
            assert_eq!(saved["usage"]["response_tokens"], 10);
        } else {
            assert!(saved["usage"]["reasoning_tokens"].is_null());
        }
    }
    task.abort();
    let _ = task.await;
    let conversation = create(&app, "ollama").await;
    let id = start_turn(&app, &conversation, "ollama", "offline", None).await;
    let events = stream(&app, &id).await;
    assert!(events.contains("provider_offline"));
    assert!(events.contains("turn.failed"));
}

#[tokio::test]
async fn ollama_thinking_limits_empty_response_and_profile_settings() {
    use xanode_core::{catalog::DiscoverySettings, provider::Reasoning};
    let fake=Router::new().route("/api/tags",get(||async{Json(json!({"models":[{"name":"reasoner"},{"name":"ignore:cloud"}]}))})).route("/api/show",post(||async{Json(json!({"capabilities":["completion","thinking"],"thinking":{"values":[false,true],"default":true},"model_info":{"fixture.context_length":8192}}))})).route("/api/chat",post(|Json(body):Json<Value>|async move{
        assert_eq!(body["messages"][0]["role"],"system");
        let last=body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap();
        let data=if last=="empty"{"{\"done\":true,\"done_reason\":\"stop\"}\n"}else if last=="disconnect"{"{\"message\":{\"content\":\"partial\"},\"done\":false}\n"}else if body["think"]==true{"{\"message\":{\"thinking\":\"private reasoning\",\"content\":\"\"},\"done\":false}\n{\"done\":true,\"done_reason\":\"length\"}\n"}else{"{\"message\":{\"content\":\"visible answer\"},\"done\":false}\n{\"done\":true,\"done_reason\":\"stop\"}\n"};
        let body=if body["think"]==true&&last=="synthetic"{let (first,rest)=data.split_once('\n').unwrap();let first=format!("{first}\n");let rest=rest.to_owned();Body::from_stream(async_stream::stream!{yield Ok::<_,std::convert::Infallible>(first);tokio::time::sleep(std::time::Duration::from_millis(100)).await;yield Ok(rest);})}else{Body::from(data)};
        ([ ("content-type","application/x-ndjson")],body)
    })).route("/v1/models",get(||async{Json(json!({"data":[{"id":"strata-fixture"}]}))}));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, fake).await.unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.sqlite");
    let store = Store::open(&path).unwrap();
    let settings = DiscoverySettings {
        enabled: true,
        ollama_endpoint: endpoint.clone(),
        strata_endpoint: format!("{endpoint}/v1"),
    };
    let chat = Chat::configured(
        store.clone(),
        vec![Profile::mock()],
        Default::default(),
        Some(settings),
        true,
        String::new(),
    )
    .unwrap();
    let app = router_with_chat(chat);
    let models = json_request(&app, "GET", "/v1/models", Value::Null).await;
    let id = models
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["model"] == "reasoner")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        models
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["model"] != "ignore:cloud")
    );
    let update = |reasoning: bool| json!({"endpoint":endpoint,"context_tokens":8192,"max_output_tokens":64,"reasoning":reasoning,"show_reasoning":reasoning});
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("/v1/settings/profiles/{id}"),
            update(true)
        )
        .await
        .0,
        StatusCode::OK
    );
    let conversation = create(&app, &id).await;
    let turn_id = start_turn(&app, &conversation, &id, "synthetic", None).await;
    let events = stream(&app, &turn_id).await;
    assert!(events.contains("output_token_limit"));
    assert!(events.contains("\"phase\":\"reasoning\""));
    assert!(events.contains("private reasoning"));
    let history = json_request(
        &app,
        "GET",
        &format!("/v1/conversations/{conversation}/messages"),
        Value::Null,
    )
    .await;
    assert_eq!(history["messages"][1]["error"], "output_token_limit");
    assert!(!history.to_string().contains("private reasoning"));
    let durable = json_request(&app, "GET", &format!("/v1/turns/{turn_id}"), Value::Null).await;
    assert!(durable["reasoning"].is_null());
    assert_eq!(
        request(
            &app,
            "POST",
            &format!("/v1/settings/profiles/{id}"),
            update(false)
        )
        .await
        .0,
        StatusCode::OK
    );
    for (prompt, expected) in [
        ("answer", "turn.completed"),
        ("empty", "empty_provider_response"),
        ("disconnect", "provider_disconnected"),
    ] {
        let conversation = create(&app, &id).await;
        let turn_id = start_turn(&app, &conversation, &id, prompt, None).await;
        let events = stream(&app, &turn_id).await;
        assert!(events.contains(expected), "{events}");
        assert!(!events.contains("private reasoning"));
    }
    drop(app);
    drop(store);
    let store = Store::open(&path).unwrap();
    let profile = store
        .profiles()
        .unwrap()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    assert_eq!(profile.reasoning, Some(Reasoning::Enabled(false)));
    assert_eq!(profile.max_output_tokens, 64);
    assert!(store.discovery_settings().unwrap().enabled);
    task.abort();
}
