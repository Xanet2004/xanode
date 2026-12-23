//! Local-owner voice transport. Audio frames are ephemeral and scoped to one call.
use crate::chat::{ApiError, Chat};
use crate::speech_worker::SpeechWorker;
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
use tokio_util::sync::CancellationToken;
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
        #[serde(default)]
        language: String,
        #[serde(default = "automatic_turn")]
        automatic: bool,
    },
    EndTurn,
    Interrupt,
    Hangup,
}

fn automatic_turn() -> bool {
    true
}

async fn send(socket: &mut WebSocket, value: Value) -> Result<(), axum::Error> {
    socket.send(Message::Text(value.to_string().into())).await
}

async fn status(State(chat): State<Chat>) -> Json<Value> {
    Json(
        json!({"enabled":chat.voice_config().enabled,"speech_configured":chat.voice_config().worker.is_some(),"transport":"pcm_websocket","sample_rate":SAMPLE_RATE,"max_frame_bytes":MAX_FRAME_BYTES}),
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
        language,
        automatic,
    } = serde_json::from_str(&first).map_err(|_| "invalid_handshake")?
    else {
        return Err("invalid_handshake");
    };
    if !microphone {
        return Err("microphone_permission_required");
    }
    if voice.len() > 64 || !matches!(language.as_str(), "" | "en" | "es") {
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
    let config = chat.voice_config();
    let mut worker = config
        .worker
        .as_ref()
        .map(SpeechWorker::spawn)
        .transpose()?;
    let mut turn = Listening::new(config.max_turn_seconds);
    loop {
        let message = tokio::select! {
            _ = shutdown.cancelled() => return Ok(()),
            value = tokio::time::timeout(Duration::from_secs(60), socket.recv()) => value.map_err(|_| "call_timeout")?,
        };
        let Some(Ok(message)) = message else {
            return Ok(());
        };
        let end = match message {
            Message::Binary(frame) => {
                match turn.audio.push(&frame) {
                    Ok(()) => {}
                    Err(FrameError::Invalid) => return Err("invalid_audio_frame"),
                    Err(FrameError::Limit) => return Err("audio_turn_limit"),
                }
                if let Some(worker) = worker.as_mut() {
                    turn.observe(
                        worker,
                        socket,
                        &language,
                        automatic,
                        config.silence_ms,
                        &shutdown,
                    )
                    .await?
                } else {
                    false
                }
            }
            Message::Text(control) => {
                match serde_json::from_str(&control).map_err(|_| "invalid_control")? {
                    Control::EndTurn => true,
                    Control::Interrupt => {
                        turn.reset();
                        send(socket, json!({"type":"interrupted"}))
                            .await
                            .map_err(|_| "disconnected")?;
                        false
                    }
                    Control::Hangup => return Ok(()),
                    Control::Start { .. } => return Err("invalid_control"),
                }
            }
            Message::Close(_) => return Ok(()),
            _ => false,
        };
        if end {
            let bytes = turn.audio.take();
            turn.reset();
            if let Some(worker) = worker.as_mut() {
                let text = if bytes.is_empty() {
                    String::new()
                } else {
                    worker.transcribe(&bytes, &language, &shutdown).await?
                };
                send(
                    socket,
                    json!({"type":"transcript","text":text,"final":true}),
                )
                .await
                .map_err(|_| "disconnected")?;
            } else {
                send(socket, json!({"type":"captured","samples":bytes.len()/2}))
                    .await
                    .map_err(|_| "disconnected")?;
            }
        }
    }
}

struct Listening {
    audio: TurnAudio,
    vad_at: usize,
    partial_at: usize,
    heard_speech: bool,
    silence_ms: usize,
}

impl Listening {
    fn new(seconds: usize) -> Self {
        Self {
            audio: TurnAudio::new(seconds),
            vad_at: 0,
            partial_at: 0,
            heard_speech: false,
            silence_ms: 0,
        }
    }
    fn reset(&mut self) {
        self.audio.clear();
        self.vad_at = 0;
        self.partial_at = 0;
        self.heard_speech = false;
        self.silence_ms = 0;
    }
    async fn observe(
        &mut self,
        worker: &mut SpeechWorker,
        socket: &mut WebSocket,
        language: &str,
        automatic: bool,
        threshold: usize,
        cancel: &CancellationToken,
    ) -> Result<bool, &'static str> {
        let size = self.audio.len();
        if size - self.vad_at >= SAMPLE_RATE * 2 * 3 / 10 {
            let elapsed = (size - self.vad_at) * 1000 / (SAMPLE_RATE * 2);
            self.vad_at = size;
            let start = size.saturating_sub(SAMPLE_RATE * 2 * 6 / 10);
            if worker.speech(&self.audio.bytes()[start..], cancel).await? {
                self.heard_speech = true;
                self.silence_ms = 0;
            } else if self.heard_speech {
                self.silence_ms += elapsed;
            }
            if !self.heard_speech && size >= SAMPLE_RATE * 2 * 2 {
                self.reset();
                return Ok(false);
            }
            if automatic && self.heard_speech && self.silence_ms >= threshold {
                return Ok(true);
            }
        }
        if self.heard_speech && size - self.partial_at >= SAMPLE_RATE * 2 * 3 {
            self.partial_at = size;
            let start = size.saturating_sub(SAMPLE_RATE * 2 * 8);
            let text = worker
                .transcribe(&self.audio.bytes()[start..], language, cancel)
                .await?;
            if !text.is_empty() {
                send(
                    socket,
                    json!({"type":"transcript","text":text,"final":false}),
                )
                .await
                .map_err(|_| "disconnected")?;
            }
        }
        Ok(false)
    }
}
pub(crate) fn routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/voice", get(status))
        .route("/v1/voice/call", get(connect))
        .with_state(chat)
}
