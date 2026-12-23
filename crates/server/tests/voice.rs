use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use xanode_core::{provider::Profile, store::Store, voice::VoiceConfig};
use xanode_server::{chat::Chat, router_with_chat};

#[tokio::test]
async fn bounded_voice_transport_requires_permission_and_scope() {
    let store = Store::memory().unwrap();
    let conversation = store.create_conversation("Voice fixture", "mock").unwrap();
    let project = store.create_workspace("project", "Other project").unwrap();
    let chat = Chat::new(store.clone(), vec![Profile::mock()]).unwrap();
    chat.configure_voice(VoiceConfig {
        enabled: true,
        ..Default::default()
    })
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/v1/voice/call", listener.local_addr().unwrap());
    let server =
        tokio::spawn(async move { axum::serve(listener, router_with_chat(chat)).await.unwrap() });
    for (workspace, permission, expected) in [
        (&project.id[..], true, "conversation_denied"),
        ("personal", false, "microphone_permission_required"),
        ("personal", true, "ready"),
    ] {
        let (mut socket, _) = connect_async(&url).await.unwrap();
        socket.send(Message::Text(json!({"type":"start","workspace":workspace,"conversation":conversation.id,"profile":"mock","microphone":permission,"retain_transcript":false,"voice":""}).to_string().into())).await.unwrap();
        let reply: Value =
            serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        if expected == "ready" {
            assert_eq!(reply["type"], expected);
            socket
                .send(Message::Binary(vec![0; 3200].into()))
                .await
                .unwrap();
            socket
                .send(Message::Text(json!({"type":"end_turn"}).to_string().into()))
                .await
                .unwrap();
            let reply: Value =
                serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap())
                    .unwrap();
            assert_eq!(reply["samples"], 1600);
            socket
                .send(Message::Text(json!({"type":"hangup"}).to_string().into()))
                .await
                .unwrap();
        } else {
            assert_eq!(reply["code"], expected);
        }
        let _ = socket.next().await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(
        store
            .messages(&conversation.id, i64::MAX, 10)
            .unwrap()
            .is_empty()
    );
    server.abort();
}

#[tokio::test]
async fn real_voice_models_and_core_round_trip_when_configured() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::time::{Duration, Instant};
    let Some(path) = std::env::var_os("XANODE_TEST_VOICE_CONFIG") else {
        eprintln!("Local voice models not configured; real voice fixture skipped.");
        return;
    };
    let config = xanode_core::config::Config::parse(&std::fs::read_to_string(path).unwrap())
        .unwrap()
        .voice;
    let store = Store::memory().unwrap();
    let mut profiles = vec![Profile::mock()];
    let actual_model = std::env::var("XANODE_TEST_VOICE_MODEL").ok();
    if let Some(model) = &actual_model {
        let mut profile = Profile::mock();
        profile.id = "voice-local-test".into();
        profile.label = "Synthetic voice model fixture".into();
        profile.kind = xanode_core::provider::Kind::Ollama;
        profile.endpoint =
            std::env::var("XANODE_TEST_VOICE_OLLAMA").unwrap_or("http://127.0.0.1:11434".into());
        profile.model = model.clone();
        profile.context_tokens = 4096;
        profile.max_output_tokens = 128;
        profile.reasoning = Some(xanode_core::provider::Reasoning::Enabled(false));
        profiles.push(profile);
    }
    let conversation = store
        .create_conversation("Retained voice fixture", "mock")
        .unwrap();
    let private = store
        .create_conversation("Ephemeral voice fixture", "mock")
        .unwrap();
    let chat = Chat::new(store.clone(), profiles).unwrap();
    chat.configure_voice(config).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server =
        tokio::spawn(async move { axum::serve(listener, router_with_chat(chat)).await.unwrap() });
    let preview: Value = reqwest::Client::new()
        .post(format!("http://{address}/v1/voice/preview"))
        .json(&json!({"voice":"english-female","speed":100}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(preview["sample_rate"], 24000);
    let raw = STANDARD.decode(preview["audio"].as_str().unwrap()).unwrap();
    let samples = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| i16::from_le_bytes([p[0], p[1]]))
        .collect::<Vec<_>>();
    let mut fixture = Vec::new();
    for index in 0..samples.len() * 2 / 3 {
        let i = index * 3 / 2;
        let value = if index % 2 == 0 {
            samples[i]
        } else {
            ((i32::from(samples[i]) + i32::from(samples[(i + 1).min(samples.len() - 1)])) / 2)
                as i16
        };
        fixture.extend_from_slice(&value.to_le_bytes());
    }
    fixture.extend_from_slice(&vec![0; 3200]);
    let url = format!("ws://{address}/v1/voice/call");
    let turns = std::env::var("XANODE_TEST_VOICE_TURNS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(2)
        .clamp(2, 20);
    type Socket = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;
    async fn receive(socket: &mut Socket) -> Value {
        let frame = tokio::time::timeout(Duration::from_secs(120), socket.next())
            .await
            .expect("Voice event timed out")
            .expect("Voice socket closed")
            .expect("Voice transport failed");
        serde_json::from_str(frame.to_text().expect("Expected voice event")).unwrap()
    }
    async fn command(socket: &mut Socket, value: Value) {
        socket
            .send(Message::Text(value.to_string().into()))
            .await
            .unwrap();
    }
    async fn utterance(socket: &mut Socket, fixture: &[u8]) {
        for frame in fixture.chunks(3200) {
            socket
                .send(Message::Binary(frame.to_vec().into()))
                .await
                .unwrap();
        }
        command(socket, json!({"type":"end_turn"})).await;
    }
    async fn run_turn(
        socket: &mut Socket,
        fixture: &[u8],
        interrupt: bool,
        automatic: bool,
    ) -> (String, String, f64) {
        let started = Instant::now();
        if automatic {
            for frame in fixture.chunks(3200) {
                socket
                    .send(Message::Binary(frame.to_vec().into()))
                    .await
                    .unwrap();
            }
            // Supply a synthetic trailing pause; the Core must end the turn itself.
            for _ in 0..20 {
                socket
                    .send(Message::Binary(vec![0; 3200].into()))
                    .await
                    .unwrap();
            }
        } else {
            utterance(socket, fixture).await;
        }
        let mut transcript = String::new();
        let mut response = String::new();
        let mut first_audio = None;
        let mut final_transcript_at = None;
        let mut interruption_at = None;
        let mut interruption_seconds = None;
        loop {
            let event = receive(socket).await;
            match event["type"].as_str().unwrap() {
                "transcript" if event["final"] == true => {
                    transcript = event["text"].as_str().unwrap().to_owned();
                    final_transcript_at = Some(started.elapsed().as_secs_f64());
                }
                "audio" => {
                    assert_eq!(event["sample_rate"], 24_000);
                    assert!(
                        STANDARD
                            .decode(event["audio"].as_str().unwrap())
                            .unwrap()
                            .len()
                            > 1000
                    );
                    first_audio.get_or_insert(started.elapsed().as_secs_f64());
                    if interrupt {
                        interruption_at.get_or_insert(Instant::now());
                        command(socket, json!({"type":"interrupt"})).await;
                    } else {
                        response.push_str(event["text"].as_str().unwrap());
                        command(socket,json!({"type":"played","turn":event["turn"],"sequence":event["sequence"]})).await;
                    }
                }
                "completed" => {
                    assert!(!interrupt);
                    break;
                }
                "interrupted" => {
                    assert!(interrupt);
                    interruption_seconds = interruption_at.map(|time| time.elapsed().as_secs_f64());
                    command(
                        socket,
                        json!({"type":"played","turn":event["turn"],"sequence":1}),
                    )
                    .await;
                    break;
                }
                "error" | "turn_error" => panic!("Voice fixture error: {}", event["code"]),
                _ => {}
            }
        }
        assert!(
            transcript.to_lowercase().contains("voice"),
            "Unexpected synthetic transcript: {transcript}"
        );
        assert!(first_audio.is_some());
        println!(
            "Voice timing: final STT {:.3}s; first audio {:.3}s; completion {:.3}s; interrupt acknowledgement {:?}",
            final_transcript_at.expect("Final transcript before audio"),
            first_audio.unwrap(),
            started.elapsed().as_secs_f64(),
            interruption_seconds
        );
        loop {
            let event = receive(socket).await;
            if event["type"] == "status" && event["status"] == "listening" {
                break;
            }
            if event["type"] == "error" {
                panic!("Voice fixture error: {}", event["code"]);
            }
        }
        (transcript, response, first_audio.unwrap())
    }
    let (mut socket, _) = connect_async(&url).await.unwrap();
    command(&mut socket,json!({"type":"start","workspace":"personal","conversation":conversation.id,"profile":"mock","microphone":true,"retain_transcript":true,"voice":"english-female","language":"en","automatic":false})).await;
    assert_eq!(receive(&mut socket).await["type"], "ready");
    assert!(
        connect_async(&url).await.is_err(),
        "A second call must be denied"
    );
    // Interrupt a final transcription before it can create a retained turn.
    utterance(&mut socket, &fixture).await;
    command(&mut socket, json!({"type":"interrupt"})).await;
    loop {
        let event = receive(&mut socket).await;
        if event["type"] == "interrupted" {
            break;
        }
        assert_ne!(event["type"], "audio");
        assert_ne!(event["type"], "error");
    }
    loop {
        let event = receive(&mut socket).await;
        if event["type"] == "status" && event["status"] == "listening" {
            break;
        }
    }
    assert!(
        store
            .messages(&conversation.id, i64::MAX, 10)
            .unwrap()
            .is_empty()
    );
    for index in 0..turns {
        let interrupt = index + 1 == turns;
        let (_, response, latency) = run_turn(&mut socket, &fixture, interrupt, false).await;
        println!(
            "Synthetic Core voice turn {} first audio {:.3}s interrupted={interrupt}",
            index + 1,
            latency
        );
        if !interrupt {
            assert!(response.contains("deterministic local mock response"));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    command(&mut socket, json!({"type":"hangup"})).await;
    let _ = socket.next().await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let records = store.messages(&conversation.id, i64::MAX, 100).unwrap();
    assert_eq!(records.len(), turns * 2);
    assert_eq!(records.last().unwrap().status, "cancelled");
    assert!(records.last().unwrap().text.is_empty());
    assert!(records.iter().all(|message| message.attachments.is_empty()));
    let (mut socket, _) = connect_async(&url).await.unwrap();
    let profile = if actual_model.is_some() {
        "voice-local-test"
    } else {
        "mock"
    };
    command(&mut socket,json!({"type":"start","workspace":"personal","conversation":private.id,"profile":profile,"microphone":true,"retain_transcript":false,"voice":"english-female","language":"en","automatic":true})).await;
    assert_eq!(receive(&mut socket).await["type"], "ready");
    let (_, response, latency) = run_turn(&mut socket, &fixture, false, true).await;
    assert!(!response.trim().is_empty());
    println!("Ephemeral voice reply via {profile}, first audio {latency:.3}s");
    command(&mut socket, json!({"type":"hangup"})).await;
    let _ = socket.next().await;
    assert!(
        store
            .messages(&private.id, i64::MAX, 10)
            .unwrap()
            .is_empty()
    );
    server.abort();
}
