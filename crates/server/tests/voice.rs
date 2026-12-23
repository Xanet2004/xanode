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
