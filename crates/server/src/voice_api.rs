//! Local-owner voice transport. Every call holds one scoped, ephemeral audio lease.
use crate::{
    chat::{ApiError, Chat},
    speech_worker::SpeechWorker,
    voice_generation::{VoicePrompt, produce},
};
use axum::{
    Json, Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::Response,
    routing::{get, post},
};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::VecDeque, time::Duration};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use xanode_core::{
    memory::context_message,
    store::{Begin, NewTurn, Store, Turn},
    voice::{FrameError, MAX_FRAME_BYTES, SAMPLE_RATE, TurnAudio, VoiceConfig, VoiceProfile},
};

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
        #[serde(default = "default_speed")]
        speed: u16,
    },
    EndTurn,
    Interrupt,
    Played {
        turn: String,
        sequence: u32,
    },
    Hangup,
}
fn automatic_turn() -> bool {
    true
}
fn default_speed() -> u16 {
    100
}

async fn send<S: Sink<Message, Error = axum::Error> + Unpin>(
    socket: &mut S,
    value: Value,
) -> Result<(), &'static str> {
    tokio::time::timeout(
        Duration::from_secs(5),
        socket.send(Message::Text(value.to_string().into())),
    )
    .await
    .map_err(|_| "disconnected")?
    .map_err(|_| "disconnected")
}

async fn status(State(chat): State<Chat>) -> Json<Value> {
    let config = chat.voice_config();
    Json(
        json!({"enabled":config.enabled,"speech_configured":config.worker.is_some(),"tts_configured":config.worker.as_ref().is_some_and(|worker|worker.tts_model.is_some()),"voices":config.voices,"transport":"pcm_websocket","sample_rate":SAMPLE_RATE,"max_frame_bytes":MAX_FRAME_BYTES}),
    )
}

fn choose_voice(config: &VoiceConfig, id: &str) -> Result<VoiceProfile, &'static str> {
    let voice = if id.is_empty() {
        config.voices.first()
    } else {
        config.voices.iter().find(|voice| voice.id == id)
    };
    voice.cloned().ok_or("invalid_voice")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    voice: String,
    #[serde(default = "default_speed")]
    speed: u16,
}
async fn preview(
    State(chat): State<Chat>,
    Json(input): Json<Preview>,
) -> Result<Json<Value>, ApiError> {
    let config = chat.voice_config();
    let unavailable = || {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "voice_unavailable",
            "Local voice synthesis is unavailable.",
        )
    };
    if !(50..=200).contains(&input.speed) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid_speed",
            "Voice speed must be between 50 and 200 percent.",
        ));
    }
    if !config.enabled {
        return Err(unavailable());
    }
    let voice = choose_voice(&config, &input.voice).map_err(|_| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "invalid_voice",
            "Unknown voice profile.",
        )
    })?;
    let _permit = chat.voice_permit()?;
    let mut worker = SpeechWorker::spawn(config.worker.as_ref().ok_or_else(unavailable)?)
        .map_err(|_| unavailable())?;
    let text = if voice.language == "es" {
        "Hola, esta es una muestra de mi voz."
    } else {
        "Hello, this is a sample of my voice."
    };
    let audio = worker
        .synthesize(text, &voice, input.speed, &chat.voice_shutdown())
        .await
        .map_err(|_| unavailable())?;
    Ok(Json(json!({"audio":audio,"sample_rate":24_000})))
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
            if let Err(code) = call(&chat, &mut socket).await {
                let _ = send(&mut socket, json!({"type":"error","code":code})).await;
            }
            let _ = socket.send(Message::Close(None)).await;
        }))
}

async fn call(chat: &Chat, socket: &mut WebSocket) -> Result<(), &'static str> {
    let shutdown = chat.voice_shutdown();
    let first = tokio::select! {_=shutdown.cancelled()=>return Ok(()),value=tokio::time::timeout(Duration::from_secs(10),socket.recv())=>value.map_err(|_|"handshake_timeout")?};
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
        speed,
    } = serde_json::from_str(&first).map_err(|_| "invalid_handshake")?
    else {
        return Err("invalid_handshake");
    };
    if !microphone {
        return Err("microphone_permission_required");
    }
    if !matches!(language.as_str(), "" | "en" | "es") || !(50..=200).contains(&speed) {
        return Err("invalid_voice");
    }
    let scoped = chat.scoped(&workspace).map_err(|_| "workspace_denied")?;
    scoped
        .store()
        .messages(&conversation, i64::MAX, 1)
        .map_err(|_| "conversation_denied")?;
    scoped.profile(&profile).map_err(|_| "invalid_profile")?;
    let config = chat.voice_config();
    let voice = choose_voice(&config, &voice)?;
    let mut worker = config
        .worker
        .as_ref()
        .map(SpeechWorker::spawn)
        .transpose()?;
    send(
        socket,
        json!({"type":"ready","sample_rate":SAMPLE_RATE,"retain_transcript":retain_transcript,"speech_configured":config.worker.is_some(),"tts_configured":config.worker.as_ref().is_some_and(|worker|worker.tts_model.is_some())}),
    )
    .await?;
    let (mut output, mut input) = socket.split();
    let mut listening = Listening::new(config.max_turn_seconds);
    let mut history = Vec::new();
    loop {
        let message = tokio::select! {_=shutdown.cancelled()=>return Ok(()),value=tokio::time::timeout(Duration::from_secs(60),input.next())=>value.map_err(|_|"call_timeout")?};
        let Some(Ok(message)) = message else {
            return Ok(());
        };
        let end = match message {
            Message::Binary(frame) => {
                match listening.audio.push(&frame) {
                    Ok(()) => {}
                    Err(FrameError::Invalid) => return Err("invalid_audio_frame"),
                    Err(FrameError::Limit) => return Err("audio_turn_limit"),
                }
                if let Some(worker) = worker.as_mut() {
                    listening
                        .observe(
                            worker,
                            &mut output,
                            &language,
                            automatic,
                            &config,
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
                        listening.reset();
                        send(&mut output, json!({"type":"interrupted"})).await?;
                        false
                    }
                    Control::Hangup => return Ok(()),
                    Control::Played { .. } => false, // A delayed acknowledgement for an interrupted turn grants no authority.
                    Control::Start { .. } => return Err("invalid_control"),
                }
            }
            Message::Close(_) => return Ok(()),
            _ => false,
        };
        if !end {
            continue;
        }
        let bytes = listening.audio.take();
        listening.reset();
        let Some(mut current_worker) = worker.take() else {
            send(
                &mut output,
                json!({"type":"captured","samples":bytes.len()/2}),
            )
            .await?;
            continue;
        };
        send(
            &mut output,
            json!({"type":"status","status":"transcribing"}),
        )
        .await?;
        let transcript = match transcribe_with_control(
            &mut current_worker,
            &bytes,
            &language,
            &mut input,
            &shutdown,
        )
        .await?
        {
            Transcription::Text(text) => text,
            Transcription::Interrupted => {
                drop(current_worker);
                worker = config
                    .worker
                    .as_ref()
                    .map(SpeechWorker::spawn)
                    .transpose()?;
                send(
                    &mut output,
                    json!({"type":"interrupted","code":"interrupted"}),
                )
                .await?;
                send(&mut output, json!({"type":"status","status":"listening"})).await?;
                continue;
            }
            Transcription::Closed => return Ok(()),
        };
        send(
            &mut output,
            json!({"type":"transcript","text":transcript,"final":true}),
        )
        .await?;
        if transcript.is_empty() {
            worker = Some(current_worker);
            send(&mut output, json!({"type":"status","status":"listening"})).await?;
            continue;
        }
        if !config
            .worker
            .as_ref()
            .is_some_and(|worker| worker.tts_model.is_some())
        {
            return Err("voice_unavailable");
        }
        let retained = if retain_transcript {
            Some(RetainedTurn::begin(
                scoped.store(),
                &conversation,
                &profile,
                &transcript,
            )?)
        } else {
            None
        };
        let prompt = VoicePrompt {
            conversation: conversation.clone(),
            profile: profile.clone(),
            transcript: transcript.clone(),
            history: history.clone(),
            retained: retained.as_ref().map(|record| record.turn.clone()),
            output_tokens: config.max_reply_tokens,
            voice: voice.clone(),
            speed,
        };
        let outcome = reply(
            &scoped,
            current_worker,
            prompt,
            retained,
            &mut output,
            &mut input,
            &shutdown,
        )
        .await?;
        if outcome.closed {
            return Ok(());
        }
        if !retain_transcript && !outcome.heard.trim().is_empty() {
            history.push(context_message(transcript));
            let mut answer = context_message(outcome.heard);
            answer.role = "assistant".into();
            history.push(answer);
            if history.len() > 20 {
                history.drain(..history.len() - 20);
            }
        }
        worker = outcome.worker.or_else(|| {
            config
                .worker
                .as_ref()
                .and_then(|worker| SpeechWorker::spawn(worker).ok())
        });
        if worker.is_none() {
            return Err("speech_backend_unavailable");
        }
        send(&mut output, json!({"type":"status","status":"listening"})).await?;
    }
}

enum Transcription {
    Text(String),
    Interrupted,
    Closed,
}

async fn transcribe_with_control<R: Stream<Item = Result<Message, axum::Error>> + Unpin>(
    worker: &mut SpeechWorker,
    bytes: &[u8],
    language: &str,
    input: &mut R,
    shutdown: &CancellationToken,
) -> Result<Transcription, &'static str> {
    if bytes.is_empty() {
        return Ok(Transcription::Text(String::new()));
    }
    let cancel = shutdown.child_token();
    let operation = worker.transcribe(bytes, language, &cancel);
    tokio::pin!(operation);
    loop {
        tokio::select! {
            biased;
            _=shutdown.cancelled()=>{cancel.cancel();let _=operation.await;return Ok(Transcription::Closed);}
            message=input.next()=>match message {
                Some(Ok(Message::Text(text)))=>match serde_json::from_str::<Control>(&text).map_err(|_|"invalid_control")? {
                    Control::Interrupt=>{cancel.cancel();let _=operation.await;return Ok(Transcription::Interrupted);}
                    Control::Hangup=>{cancel.cancel();let _=operation.await;return Ok(Transcription::Closed);}
                    Control::Start{..}=>return Err("invalid_control"),
                    _=>{},
                },
                None|Some(Ok(Message::Close(_)))|Some(Err(_))=>{cancel.cancel();let _=operation.await;return Ok(Transcription::Closed);}
                _=>{},
            },
            result=&mut operation=>return result.map(Transcription::Text),
        }
    }
}
struct RetainedTurn {
    store: Store,
    turn: Turn,
    heard: String,
    finished: bool,
}
impl RetainedTurn {
    fn begin(
        store: &Store,
        conversation: &str,
        profile: &str,
        text: &str,
    ) -> Result<Self, &'static str> {
        let input = NewTurn {
            client_message_id: uuid::Uuid::new_v4().to_string(),
            profile_id: profile.into(),
            text: text.into(),
            retry_of: None,
            attachment_ids: Vec::new(),
        };
        let Begin::Started(turn) = store
            .begin(conversation, &input)
            .map_err(|_| "conversation_busy")?
        else {
            return Err("conversation_busy");
        };
        Ok(Self {
            store: store.clone(),
            turn,
            heard: String::new(),
            finished: false,
        })
    }
    fn finish(&mut self, status: &str, error: Option<&str>) -> Result<(), &'static str> {
        self.store
            .finish(&self.turn.id, status, &self.heard, error)
            .map_err(|_| "storage_error")?;
        self.finished = true;
        Ok(())
    }
}
impl Drop for RetainedTurn {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self
                .store
                .finish(&self.turn.id, "cancelled", &self.heard, Some("interrupted"));
        }
    }
}

struct ReplyOutcome {
    worker: Option<SpeechWorker>,
    heard: String,
    closed: bool,
}

async fn reply<S, R>(
    chat: &Chat,
    worker: SpeechWorker,
    prompt: VoicePrompt,
    mut retained: Option<RetainedTurn>,
    output: &mut S,
    input: &mut R,
    shutdown: &CancellationToken,
) -> Result<ReplyOutcome, &'static str>
where
    S: Sink<Message, Error = axum::Error> + Unpin,
    R: Stream<Item = Result<Message, axum::Error>> + Unpin,
{
    let id = retained
        .as_ref()
        .map(|record| record.turn.id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let (sender, mut receiver) = mpsc::channel(2);
    let cancel = shutdown.child_token();
    let task = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(produce(
        chat.clone(),
        worker,
        prompt,
        sender,
        cancel.clone(),
    )));
    let mut pending = VecDeque::<(u32, String)>::new();
    let mut heard = String::new();
    let mut ended = false;
    let mut speaking = false;
    let deadline = tokio::time::sleep(Duration::from_secs(chat.voice_config().max_reply_seconds));
    tokio::pin!(deadline);
    send(
        output,
        json!({"type":"status","status":"thinking","turn":id}),
    )
    .await?;
    let outcome = loop {
        if ended && pending.is_empty() {
            break None;
        }
        tokio::select! {
            biased;
            _=shutdown.cancelled()=>break Some((true,"interrupted")),
            _=&mut deadline=>break Some((false,"voice_timeout")),
            message=input.next()=>match message{
                Some(Ok(Message::Text(text)))=>match serde_json::from_str::<Control>(&text).map_err(|_|"invalid_control")?{
                    Control::Played{turn,sequence} if turn==id=>{
                        if let Some((expected,text))=pending.front() && *expected==sequence{
                            heard.push_str(text);if let Some(record)=retained.as_mut(){record.heard=heard.clone();}
                            pending.pop_front();
                        }
                    }
                    Control::Interrupt|Control::EndTurn=>break Some((false,"interrupted")),
                    Control::Hangup=>break Some((true,"interrupted")),
                    Control::Played{..}=>{},Control::Start{..}=>break Some((true,"invalid_control")),
                },
                None|Some(Ok(Message::Close(_)))|Some(Err(_))=>break Some((true,"interrupted")),
                _=>{}, // Ignore capture while playing; the client may explicitly barge in.
            },
            chunk=receiver.recv(),if !ended && pending.len()<2=>match chunk{
                Some(chunk)=>{
                    if !speaking{send(output,json!({"type":"status","status":"speaking","turn":id})).await?;speaking=true;}
                    send(output,json!({"type":"audio","turn":id,"sequence":chunk.sequence,"text":chunk.text,"audio":chunk.audio,"sample_rate":24_000})).await?;
                    pending.push_back((chunk.sequence,chunk.text));
                }
                None=>ended=true,
            }
        }
    };
    if let Some((closed, error)) = outcome {
        cancel.cancel();
        task.abort();
        let _ = task.await;
        if let Some(record) = retained.as_mut() {
            record.finish("cancelled", Some(error))?;
        }
        if !closed {
            send(output, json!({"type":"interrupted","turn":id,"code":error})).await?;
        }
        return Ok(ReplyOutcome {
            worker: None,
            heard,
            closed,
        });
    }
    let (worker, result) = task.await.map_err(|_| "speech_backend_unavailable")?;
    let keep_worker = result.is_ok();
    match result {
        Ok(()) => {
            if let Some(record) = retained.as_mut() {
                record.finish("committed", None)?;
            }
            send(output, json!({"type":"completed","turn":id})).await?;
        }
        Err(error) => {
            if let Some(record) = retained.as_mut() {
                record.finish("failed", Some(error))?;
            }
            send(output, json!({"type":"turn_error","turn":id,"code":error})).await?;
        }
    }
    Ok(ReplyOutcome {
        worker: keep_worker.then_some(worker),
        heard,
        closed: false,
    })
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
    async fn observe<S: Sink<Message, Error = axum::Error> + Unpin>(
        &mut self,
        worker: &mut SpeechWorker,
        socket: &mut S,
        language: &str,
        automatic: bool,
        config: &VoiceConfig,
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
            if automatic && self.heard_speech && self.silence_ms >= config.silence_ms {
                return Ok(true);
            }
        }
        if self.heard_speech
            && size - self.partial_at >= SAMPLE_RATE * 2 * config.partial_interval_seconds
        {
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
                .await?;
            }
        }
        Ok(false)
    }
}

pub(crate) fn routes(chat: Chat) -> Router {
    Router::new()
        .route("/v1/voice", get(status))
        .route("/v1/voice/call", get(connect))
        .route("/v1/voice/preview", post(preview))
        .with_state(chat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_retained_turn_preserves_only_acknowledged_text() {
        let store = Store::memory().unwrap();
        let conversation = store
            .create_conversation("Synthetic voice", "mock")
            .unwrap();
        let mut record =
            RetainedTurn::begin(&store, &conversation.id, "mock", "Synthetic transcript").unwrap();
        let id = record.turn.id.clone();
        record.heard = "First acknowledged sentence.".into();
        drop(record);
        let saved = store.turn(&id).unwrap();
        assert_eq!(saved.status, "cancelled");
        assert_eq!(saved.text, "First acknowledged sentence.");
        let history = store.messages(&conversation.id, i64::MAX, 10).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].text, "Synthetic transcript");
        assert!(history.iter().all(|message| message.attachments.is_empty()));
    }

    #[test]
    fn retained_voice_transcript_reopens_and_archives_only_scoped_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("voice.sqlite");
        let store = Store::open(&path).unwrap();
        let project = store
            .create_workspace("project", "Voice privacy fixture")
            .unwrap();
        let scoped = store.for_workspace(&project.id).unwrap();
        let conversation = scoped.create_conversation("Scoped voice", "mock").unwrap();
        {
            let mut record =
                RetainedTurn::begin(&scoped, &conversation.id, "mock", "Synthetic spoken input")
                    .unwrap();
            record.heard = "Synthetic acknowledged reply".into();
            record.finish("committed", None).unwrap();
        }
        drop(scoped);
        drop(store);
        let store = Store::open(&path).unwrap();
        assert!(store.messages(&conversation.id, i64::MAX, 10).is_err());
        let scoped = store.for_workspace(&project.id).unwrap();
        let history = scoped.messages(&conversation.id, i64::MAX, 10).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].text, "Synthetic spoken input");
        assert_eq!(history[1].text, "Synthetic acknowledged reply");
        assert!(history.iter().all(|message| message.attachments.is_empty()));
        let mut archived = 0;
        while let Some(transfer) = store.stage_archive().unwrap() {
            if transfer.key.kind == "message" {
                assert_eq!(transfer.key.workspace_id, project.id);
                let value: Value = serde_json::from_str(&transfer.payload).unwrap();
                assert!(matches!(
                    value["text"].as_str(),
                    Some("Synthetic spoken input" | "Synthetic acknowledged reply")
                ));
                assert!(value.get("audio").is_none());
                assert!(value.get("attachments").is_none());
                archived += 1;
            }
            // Acknowledge only this isolated synthetic outbox fixture to inspect each payload.
            store.acknowledge_archive(&transfer).unwrap();
        }
        assert_eq!(archived, 2);
        assert!(std::fs::read_dir(dir.path()).unwrap().all(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("voice.sqlite")
        }));
    }

    #[tokio::test]
    async fn private_tls_router_does_not_expose_local_voice() {
        use axum::{body::Body, http::Request};
        use tower::ServiceExt;
        let store = Store::memory().unwrap();
        let chat = Chat::new(store.clone(), vec![xanode_core::provider::Profile::mock()]).unwrap();
        chat.configure_voice(VoiceConfig {
            enabled: true,
            ..Default::default()
        })
        .unwrap();
        let auth = crate::auth::Auth::new(store, None).unwrap();
        let config = xanode_core::config::RemoteConfig {
            bind: "127.0.0.1:4321".parse().unwrap(),
            origin: "https://localhost:4321".into(),
            cert_file: Default::default(),
            key_file: Default::default(),
            web_root: None,
        };
        let router = crate::remote::router(chat, auth, &config);
        for path in ["/v1/voice", "/v1/voice/call", "/v1/voice/preview"] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(path)
                        .header("host", "localhost:4321")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
    }
}
