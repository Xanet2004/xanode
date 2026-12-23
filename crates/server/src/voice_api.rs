//! Local-owner voice transport. Audio frames are ephemeral and scoped to one call.
use crate::chat::{ApiError, Chat};
use axum::{
    Json, Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::Response,
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use xanode_core::voice::{FrameError, MAX_FRAME_BYTES, SAMPLE_RATE, TurnAudio};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Control {
    Start {
        workspace: String,
        conversation: String,
        profile: String,
        microphone: bool,
        retain_transcript: bool,
        voice: String,
    },
    EndTurn,
    Interrupt,
    Hangup,
}

async fn send(socket: &mut WebSocket, value: Value) -> Result<(), axum::Error> {
    socket.send(Message::Text(value.to_string().into())).await
}

async fn status(State(chat): State<Chat>) -> Json<Value> {
    Json(
        json!({"enabled":chat.voice_config().enabled,"transport":"pcm_websocket","sample_rate":SAMPLE_RATE,"max_frame_bytes":MAX_FRAME_BYTES}),
    )
}

async fn connect(
    State(chat): State<Chat>,
    upgrade: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    if !chat.voice_config().enabled {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "voice_disabled",
            "Voice is disabled on this Core.",
        ));
    }
    let permit = chat.voice_permit()?;
    Ok(upgrade
        .max_message_size(16_384)
        .max_frame_size(16_384)
        .on_upgrade(move |mut socket| async move {
            let _permit = permit;
            let result = call(&chat, &mut socket).await;
            if let Err(code) = result {
                let _ = send(&mut socket, json!({"type":"error","code":code})).await;
            }
            let _ = socket.send(Message::Close(None)).await;
        }))
}

async fn call(chat: &Chat, socket: &mut WebSocket) -> Result<(), &'static str> {
    let shutdown = chat.voice_shutdown();
    let first = tokio::select! {
        _ = shutdown.cancelled() => return Ok(()),
        value = tokio::time::timeout(Duration::from_secs(10), socket.recv()) => value.map_err(|_| "handshake_timeout")?,
    };
    let Some(Ok(Message::Text(first))) = first else {
        return Err("invalid_handshake");
    };
    let Control::Start {
        workspace,
        conversation,
        profile,
        microphone,
        retain_transcript,
        voice,
    } = serde_json::from_str(&first).map_err(|_| "invalid_handshake")?
    else {
        return Err("invalid_handshake");
    };
    if !microphone {
        return Err("microphone_permission_required");
    }
    if voice.len() > 64 {
        return Err("invalid_voice");
    }
    let scoped = chat.scoped(&workspace).map_err(|_| "workspace_denied")?;
    scoped
        .store()
        .messages(&conversation, i64::MAX, 1)
        .map_err(|_| "conversation_denied")?;
    scoped.profile(&profile).map_err(|_| "invalid_profile")?;
    send(
        socket,
        json!({"type":"ready","sample_rate":SAMPLE_RATE,"retain_transcript":retain_transcript}),
    )
    .await
    .map_err(|_| "disconnected")?;
    let mut audio = TurnAudio::new(chat.voice_config().max_turn_seconds);
    loop {
        let message = tokio::select! {
            _ = shutdown.cancelled() => return Ok(()),
            value = tokio::time::timeout(Duration::from_secs(60), socket.recv()) => value.map_err(|_| "call_timeout")?,
        };
        let Some(Ok(message)) = message else {
            return Ok(());
        };
        match message {
            Message::Binary(frame) => match audio.push(&frame) {
                Ok(()) => {}
                Err(FrameError::Invalid) => return Err("invalid_audio_frame"),
                Err(FrameError::Limit) => return Err("audio_turn_limit"),
            },
            Message::Text(control) => {
                match serde_json::from_str(&control).map_err(|_| "invalid_control")? {
                    Control::EndTurn => {
                        let bytes = audio.take();
                        send(socket, json!({"type":"captured","samples":bytes.len()/2}))
                            .await
                            .map_err(|_| "disconnected")?;
                    }
                    Control::Interrupt => {
                        audio.clear();
                        send(socket, json!({"type":"interrupted"}))
                            .await
                            .map_err(|_| "disconnected")?;
                    }
                    Control::Hangup => return Ok(()),
                    Control::Start { .. } => return Err("invalid_control"),
                }
            }
            Message::Close(_) => return Ok(()),
            _ => {}
        }
    }
}

pub(crate) fn routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/voice", get(status))
        .route("/v1/voice/call", get(connect))
        .with_state(chat)
}
