use crate::{Connection, HealthApp, theme::Theme};
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const BASE: &str = "http://127.0.0.1:3210/v1";
#[derive(Clone, Deserialize)]
struct Conversation {
    id: String,
    title: String,
    profile_id: String,
}
#[derive(Clone, Deserialize)]
struct Message {
    id: String,
    role: String,
    text: String,
    status: String,
    turn_id: Option<String>,
}
#[derive(Clone, Deserialize)]
struct Model {
    id: String,
    label: String,
    model: String,
    capabilities: Capabilities,
}
#[derive(Clone, Deserialize)]
struct Capabilities {
    available: bool,
}
#[derive(Deserialize)]
struct Page {
    messages: Vec<Message>,
    next_before: Option<i64>,
}
#[derive(Clone, Deserialize)]
struct Turn {
    id: String,
    assistant_message_id: String,
    status: String,
    text: String,
    error: Option<String>,
}
#[derive(Clone, Serialize, PartialEq, Eq)]
struct Request {
    client_message_id: String,
    profile_id: String,
    text: String,
    retry_of: Option<String>,
}

type Result<T> = std::result::Result<T, String>;
fn agent(stream: bool) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(if stream { 620 } else { 12 })))
        .timeout_recv_body(Some(Duration::from_secs(if stream { 620 } else { 12 })))
        .max_redirects(0)
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into()
}
fn api<T: DeserializeOwned>(method: &str, path: &str, body: Option<Value>) -> Result<T> {
    let agent = agent(false);
    let url = format!("{BASE}{path}");
    let response = match method {
        "POST" => agent
            .post(&url)
            .send_json(body.unwrap_or_else(|| json!({}))),
        "DELETE" => agent.delete(&url).call(),
        _ => agent.get(&url).call(),
    }
    .map_err(|_| "The Core is unavailable.".to_owned())?;
    let mut response = response;
    if !response.status().is_success() {
        let error = response
            .body_mut()
            .with_config()
            .limit(16384)
            .read_json::<Value>()
            .ok();
        return Err(error
            .as_ref()
            .and_then(|v| v["message"].as_str())
            .unwrap_or("The Core request failed.")
            .to_owned());
    }
    if response.status().as_u16() == 204 {
        return serde_json::from_value(Value::Null).map_err(|_| "Invalid response.".into());
    }
    response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_json::<T>()
        .map_err(|_| "Invalid Core response.".into())
}

enum Update {
    Catalog(Vec<Conversation>, Vec<Model>),
    Created(Conversation),
    Removed(String),
    History(String, Page, bool),
    Started(String, Turn),
    Stream(String, String, Value),
    StreamError(String),
    Done,
    Error(String),
}

pub struct ChatApp {
    health: HealthApp,
    online: bool,
    conversations: Vec<Conversation>,
    models: Vec<Model>,
    selected: String,
    profile: String,
    title: String,
    draft: String,
    messages: Vec<Message>,
    before: Option<i64>,
    live: Option<Turn>,
    busy: bool,
    error: String,
    delete_pending: bool,
    pending_request: Option<(String, Request)>,
    stream: Option<(String, Arc<AtomicBool>)>,
    sender: mpsc::Sender<Update>,
    receiver: mpsc::Receiver<Update>,
}

impl ChatApp {
    pub fn new(ctx: &egui::Context) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            health: HealthApp::new(ctx),
            online: false,
            conversations: Vec::new(),
            models: Vec::new(),
            selected: String::new(),
            profile: String::new(),
            title: String::new(),
            draft: String::new(),
            messages: Vec::new(),
            before: None,
            live: None,
            busy: false,
            error: String::new(),
            delete_pending: false,
            pending_request: None,
            stream: None,
            sender,
            receiver,
        }
    }
    fn spawn(&self, ctx: &egui::Context, job: impl FnOnce() -> Result<Update> + Send + 'static) {
        let tx = self.sender.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let update = job().unwrap_or_else(Update::Error);
            let _ = tx.send(update);
            ctx.request_repaint();
        });
    }
    fn catalog(&self, ctx: &egui::Context) {
        self.spawn(ctx, || {
            Ok(Update::Catalog(
                api("GET", "/conversations", None)?,
                api("GET", "/models", None)?,
            ))
        });
    }
    fn history(&self, ctx: &egui::Context, id: String, older: Option<i64>) {
        if id.is_empty() {
            return;
        }
        self.spawn(ctx, move || {
            let query = older.map(|n| format!("?before={n}")).unwrap_or_default();
            Ok(Update::History(
                id.clone(),
                api("GET", &format!("/conversations/{id}/messages{query}"), None)?,
                older.is_some(),
            ))
        });
    }
    fn select(&mut self, ctx: &egui::Context, id: String) {
        self.stop_stream();
        self.selected = id;
        self.messages.clear();
        self.live = None;
        self.before = None;
        self.delete_pending = false;
        self.error.clear();
        if let Some(item) = self.conversations.iter().find(|c| c.id == self.selected) {
            self.profile = item.profile_id.clone();
        }
        self.history(ctx, self.selected.clone(), None);
    }
    fn stop_stream(&mut self) {
        if let Some((_, flag)) = self.stream.take() {
            flag.store(true, Ordering::Release);
        }
    }
    fn attach(&mut self, ctx: &egui::Context, id: String) {
        if self
            .stream
            .as_ref()
            .is_some_and(|(active, _)| *active == id)
        {
            return;
        }
        self.stop_stream();
        let flag = Arc::new(AtomicBool::new(false));
        self.stream = Some((id.clone(), flag.clone()));
        let tx = self.sender.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = (|| -> Result<()> {
                let mut response = agent(true)
                    .get(format!("{BASE}/turns/{id}/stream"))
                    .call()
                    .map_err(|_| "Stream connection lost.".to_owned())?;
                if !response.status().is_success() {
                    return Err("Stream connection failed.".into());
                }
                let lines = BufReader::new(response.body_mut().as_reader()).lines();
                let mut name = String::new();
                for line in lines {
                    if flag.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    let line = line.map_err(|_| "Stream connection lost.".to_owned())?;
                    if let Some(event) = line.strip_prefix("event:") {
                        name = event.trim().to_owned();
                    } else if let Some(data) = line.strip_prefix("data:") {
                        let data: Value = serde_json::from_str(data.trim_start())
                            .map_err(|_| "Invalid stream.".to_owned())?;
                        let terminal = matches!(
                            name.as_str(),
                            "turn.completed" | "turn.failed" | "turn.cancelled"
                        );
                        if tx
                            .send(Update::Stream(id.clone(), name.clone(), data))
                            .is_err()
                        {
                            return Ok(());
                        }
                        ctx.request_repaint();
                        if terminal {
                            return Ok(());
                        }
                    }
                }
                Err("Stream ended before completion.".into())
            })();
            if result.is_err() && !flag.load(Ordering::Acquire) {
                let _ = tx.send(Update::StreamError(id));
                ctx.request_repaint();
            }
        });
    }
    fn create(&mut self, ctx: &egui::Context) {
        let title = if self.title.trim().is_empty() {
            "New conversation".to_owned()
        } else {
            self.title.trim().to_owned()
        };
        let profile = self.profile.clone();
        self.busy = true;
        self.error.clear();
        self.spawn(ctx, move || {
            Ok(Update::Created(api(
                "POST",
                "/conversations",
                Some(json!({"title":title,"profile_id":profile})),
            )?))
        });
    }
    fn send(&mut self, ctx: &egui::Context, retry: Option<String>) {
        if self.busy || self.selected.is_empty() || self.profile.is_empty() {
            return;
        }
        let text = if retry.is_some() {
            String::new()
        } else {
            self.draft.clone()
        };
        if retry.is_none() && text.trim().is_empty() {
            return;
        }
        let mut input = Request {
            client_message_id: uuid::Uuid::new_v4().to_string(),
            profile_id: self.profile.clone(),
            text,
            retry_of: retry,
        };
        if let Some((conversation, previous)) = &self.pending_request
            && conversation == &self.selected
            && previous.profile_id == input.profile_id
            && previous.text == input.text
            && previous.retry_of == input.retry_of
        {
            input = previous.clone();
        }
        let id = self.selected.clone();
        self.pending_request = Some((id.clone(), input.clone()));
        self.busy = true;
        self.error.clear();
        self.spawn(ctx, move || {
            Ok(Update::Started(
                id.clone(),
                api(
                    "POST",
                    &format!("/conversations/{id}/turns"),
                    Some(json!(input)),
                )?,
            ))
        });
    }
    fn updates(&mut self, ctx: &egui::Context) {
        while let Ok(update) = self.receiver.try_recv() {
            match update {
                Update::Catalog(conversations, models) => {
                    self.conversations = conversations;
                    self.models = models;
                    if self.profile.is_empty() {
                        self.profile = self
                            .models
                            .iter()
                            .find(|m| m.capabilities.available)
                            .or_else(|| self.models.first())
                            .map(|m| m.id.clone())
                            .unwrap_or_default();
                    }
                }
                Update::Created(c) => {
                    self.busy = false;
                    self.title.clear();
                    let id = c.id.clone();
                    self.conversations.insert(0, c);
                    self.select(ctx, id);
                }
                Update::Removed(id) => {
                    self.busy = false;
                    self.conversations.retain(|c| c.id != id);
                    self.select(ctx, String::new());
                }
                Update::History(id, mut page, older) if self.selected == id => {
                    if older {
                        page.messages.append(&mut self.messages);
                    }
                    self.messages = page.messages;
                    self.before = page.next_before;
                    if let Some(id) = self
                        .messages
                        .iter()
                        .rev()
                        .find(|m| m.status == "partial")
                        .and_then(|m| m.turn_id.clone())
                    {
                        self.attach(ctx, id);
                    } else {
                        self.live = None;
                        self.stop_stream();
                    }
                }
                Update::Started(id, turn) => {
                    self.busy = false;
                    self.pending_request = None;
                    if self.selected == id {
                        self.draft.clear();
                        let turn_id = turn.id.clone();
                        self.live = Some(turn);
                        self.history(ctx, id, None);
                        self.attach(ctx, turn_id);
                    }
                }
                Update::Stream(id, name, data)
                    if self.stream.as_ref().is_some_and(|(s, _)| s == &id) =>
                {
                    if name == "turn.delta" {
                        if let Some(turn) = &mut self.live
                            && turn.id == id
                            && let Some(delta) = data["text"].as_str()
                        {
                            turn.text.push_str(delta);
                        }
                    } else if let Ok(turn) = serde_json::from_value::<Turn>(data) {
                        let terminal = turn.status != "partial";
                        if let Some(code) = &turn.error {
                            self.error = error_message(code).into();
                        }
                        self.live = Some(turn);
                        if terminal {
                            self.stop_stream();
                            self.history(ctx, self.selected.clone(), None);
                        }
                    }
                }
                Update::StreamError(id) if self.stream.as_ref().is_some_and(|(s, _)| s == &id) => {
                    self.stop_stream();
                    self.error =
                        "Streaming connection lost. Refresh the conversation to reconnect.".into();
                }
                Update::Done => {
                    self.busy = false;
                }
                Update::Error(error) => {
                    self.busy = false;
                    self.error = error;
                }
                _ => {}
            }
        }
    }
    fn partial(&self) -> Option<String> {
        self.live
            .as_ref()
            .filter(|t| t.status == "partial")
            .map(|t| t.id.clone())
            .or_else(|| {
                self.messages
                    .iter()
                    .rev()
                    .find(|m| m.status == "partial")
                    .and_then(|m| m.turn_id.clone())
            })
    }
}

impl eframe::App for ChatApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.health.clear_color(visuals)
    }
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.health.logic(ctx, frame);
        self.updates(ctx);
        let online = matches!(self.health.connection(), Connection::Online(_));
        if online && !self.online {
            self.catalog(ctx);
            self.history(ctx, self.selected.clone(), None);
        }
        if !online
            && matches!(
                self.health.connection(),
                Connection::Offline | Connection::InvalidResponse
            )
        {
            self.online = false;
        } else if online {
            self.online = true;
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let theme = self.health.theme;
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new("Xanode").color(theme.accent()));
                let status = match self.health.connection() {
                    Connection::Checking => "Checking",
                    Connection::Online(_) => "Online",
                    Connection::Offline => "Offline",
                    Connection::InvalidResponse => "Error",
                };
                theme.status(ui, status, self.online);
                if let Connection::Online(version) = self.health.connection() {
                    ui.label(version);
                }
                if theme.action(ui, "Refresh status").clicked() {
                    self.health.refresh(&ctx);
                }
                if theme
                    .action(
                        ui,
                        if theme == Theme::Dark {
                            "Light theme"
                        } else {
                            "Dark theme"
                        },
                    )
                    .clicked()
                {
                    self.health.set_theme(
                        &ctx,
                        if theme == Theme::Dark {
                            Theme::Light
                        } else {
                            Theme::Dark
                        },
                    );
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("model-profile")
                    .selected_text(
                        self.models
                            .iter()
                            .find(|m| m.id == self.profile)
                            .map(|m| m.label.as_str())
                            .unwrap_or("Select model profile"),
                    )
                    .show_ui(ui, |ui| {
                        for m in &self.models {
                            ui.selectable_value(
                                &mut self.profile,
                                m.id.clone(),
                                format!(
                                    "{} · {}{}",
                                    m.label,
                                    m.model,
                                    if m.capabilities.available {
                                        ""
                                    } else {
                                        " (offline)"
                                    }
                                ),
                            );
                        }
                    });
                if theme.action(ui, "Refresh models").clicked() {
                    self.catalog(&ctx);
                }
                if let Some(model) = self.models.iter().find(|m| m.id == self.profile)
                    && !model.capabilities.available
                {
                    ui.label("Model unavailable");
                }
            });
            ui.horizontal_wrapped(|ui| {
                let title_label = ui.label("Title").id;
                ui.add(
                    egui::TextEdit::singleline(&mut self.title)
                        .hint_text("Conversation title")
                        .char_limit(100),
                )
                .labelled_by(title_label);
                if ui
                    .add_enabled(
                        self.online && !self.busy && !self.profile.is_empty(),
                        egui::Button::new("New conversation"),
                    )
                    .clicked()
                {
                    self.create(&ctx);
                }
                let selected = self
                    .conversations
                    .iter()
                    .find(|c| c.id == self.selected)
                    .map(|c| c.title.as_str())
                    .unwrap_or("Select conversation");
                let mut choice = self.selected.clone();
                egui::ComboBox::from_id_salt("conversations")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for c in &self.conversations {
                            ui.selectable_value(&mut choice, c.id.clone(), &c.title);
                        }
                    });
                if choice != self.selected && !self.busy {
                    self.select(&ctx, choice);
                }
                if ui
                    .add_enabled(
                        !self.selected.is_empty() && !self.busy && self.partial().is_none(),
                        egui::Button::new("Remove"),
                    )
                    .clicked()
                {
                    self.delete_pending = true;
                }
            });
            if self.delete_pending {
                ui.horizontal(|ui| {
                    ui.label("Remove conversation from the list?");
                    if ui.button("Confirm").clicked() {
                        let id = self.selected.clone();
                        self.busy = true;
                        self.delete_pending = false;
                        self.spawn(&ctx, move || {
                            api::<()>("DELETE", &format!("/conversations/{id}"), None)?;
                            Ok(Update::Removed(id))
                        });
                    }
                    if ui.button("Cancel").clicked() {
                        self.delete_pending = false;
                    }
                });
            }
            if !self.error.is_empty() {
                ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
            }
            if self.selected.is_empty() {
                ui.label("Select or create a conversation.");
                return;
            }
            let partial = self.partial();
            ui.horizontal(|ui| {
                if self.before.is_some() && ui.button("Load older").clicked() {
                    self.history(&ctx, self.selected.clone(), self.before);
                }
                if ui.button("Refresh conversation").clicked() {
                    self.history(&ctx, self.selected.clone(), None);
                }
                if let Some(id) = partial.clone()
                    && ui.button("Stop").clicked()
                {
                    self.spawn(&ctx, move || {
                        api::<Turn>("POST", &format!("/turns/{id}/cancel"), Some(json!({})))?;
                        Ok(Update::Done)
                    });
                }
            });
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .id_salt("messages")
                .max_height((ui.available_height() - 100.).max(40.))
                .show(ui, |ui| {
                    for message in &self.messages {
                        theme.card().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(
                                RichText::new(if message.role == "user" {
                                    "You"
                                } else {
                                    "Xanode"
                                })
                                .strong(),
                            );
                            let live = self
                                .live
                                .as_ref()
                                .filter(|t| t.assistant_message_id == message.id);
                            ui.add(
                                egui::Label::new(
                                    live.map(|t| t.text.as_str()).unwrap_or(&message.text),
                                )
                                .wrap()
                                .selectable(true),
                            );
                            let status = live.map(|t| t.status.as_str()).unwrap_or(&message.status);
                            if status != "committed" {
                                ui.small(status);
                            }
                        });
                    }
                });
            if partial.is_none()
                && let Some(last) = self.messages.last()
                && matches!(last.status.as_str(), "failed" | "cancelled")
                && let Some(id) = last.turn_id.clone()
                && ui.button("Retry last turn").clicked()
            {
                self.send(&ctx, Some(id));
            }
            let message_label = ui.label("Message").id;
            ui.horizontal(|ui| {
                let enabled = self.online
                    && !self.busy
                    && partial.is_none()
                    && self
                        .models
                        .iter()
                        .any(|m| m.id == self.profile && m.capabilities.available);
                ui.add_sized(
                    [(ui.available_width() - 90.).max(70.), 50.],
                    egui::TextEdit::multiline(&mut self.draft)
                        .hint_text("Message Xanode")
                        .char_limit(16000),
                )
                .labelled_by(message_label);
                if ui
                    .add_enabled(
                        enabled && !self.draft.trim().is_empty(),
                        egui::Button::new("Send"),
                    )
                    .clicked()
                {
                    self.send(&ctx, None);
                }
            });
        });
    }
}
impl Drop for ChatApp {
    fn drop(&mut self) {
        self.stop_stream();
    }
}

fn error_message(code: &str) -> &'static str {
    match code {
        "provider_offline" => "The local provider is offline.",
        "provider_timeout" => "The model provider timed out.",
        "model_unavailable" => "The model is not available locally.",
        "context_limit" => "The model context limit was exceeded.",
        "interrupted" => "The Core restarted before completion.",
        "storage_error" => "Local storage could not save the response.",
        _ => "The model turn did not complete.",
    }
}
