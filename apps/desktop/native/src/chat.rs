use crate::{Connection, HealthApp, theme::Theme};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, BufReader},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const LOCAL: &str = "http://127.0.0.1:3210";
#[derive(Clone, Copy, PartialEq, Eq)]
enum SendShortcut {
    Enter,
    ShiftEnter,
    CtrlEnter,
}
impl SendShortcut {
    fn label(self) -> &'static str {
        match self {
            Self::Enter => "Enter",
            Self::ShiftEnter => "Shift+Enter",
            Self::CtrlEnter => "Ctrl+Enter",
        }
    }
    fn load() -> Self {
        match server_path()
            .and_then(|p| {
                std::fs::read_to_string(p.with_file_name("desktop-send-shortcut.txt")).ok()
            })
            .as_deref()
        {
            Some("Enter") => Self::Enter,
            Some("Shift+Enter") => Self::ShiftEnter,
            _ => Self::CtrlEnter,
        }
    }
    fn save(self) {
        if let Some(path) = server_path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(
                path.with_file_name("desktop-send-shortcut.txt"),
                self.label(),
            );
        }
    }
    fn matches(self, modifiers: egui::Modifiers) -> bool {
        !modifiers.alt
            && !modifiers.mac_cmd
            && match self {
                Self::Enter => !modifiers.shift && !modifiers.ctrl,
                Self::ShiftEnter => modifiers.shift && !modifiers.ctrl,
                Self::CtrlEnter => modifiers.ctrl && !modifiers.shift,
            }
    }
}
#[derive(Clone)]
struct Client {
    origin: String,
    token: String,
    workspace: String,
}
fn server_origin(input: &str) -> Result<String> {
    let url = url::Url::parse(input.trim()).map_err(|_| "Invalid server origin.")?;
    let loopback = url.host_str().is_some_and(|h| {
        h == "localhost"
            || h.trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    });
    if !(url.scheme() == "https" || url.scheme() == "http" && loopback)
        || url.host_str().is_none()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Use an HTTPS origin or local loopback HTTP.".into());
    }
    Ok(url.origin().ascii_serialization())
}
fn server_path() -> Option<std::path::PathBuf> {
    if let Some(path) = std::env::var_os("XANODE_DESKTOP_SERVER_FILE").map(std::path::PathBuf::from)
    {
        return path.is_absolute().then_some(path);
    }
    Some(
        directories::ProjectDirs::from("", "", "Xanode")?
            .config_local_dir()
            .join("desktop-server.txt"),
    )
}
pub(crate) fn configured_origin() -> String {
    server_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|value| server_origin(&value).ok())
        .unwrap_or_else(|| LOCAL.into())
}
#[cfg(test)]
mod connection_tests {
    use super::*;
    #[test]
    fn permission_decisions_require_a_matching_live_local_request() {
        let mut turn:Turn=serde_json::from_value(json!({"id":"turn","assistant_message_id":"message","status":"partial","text":"","activities":[{"id":1,"kind":"permission","status":"pending","reference":"request"}]})).unwrap();
        let request = json!({"id":"request","turn_id":"turn","status":"pending","name":"file_read","nonce":"one","digest":"digest"});
        assert!(turn.can_decide(&request, ""));
        assert!(!turn.can_decide(&request, "remote"));
        for field in ["id", "turn_id", "status", "nonce", "digest"] {
            let mut invalid = request.clone();
            invalid[field] = Value::Null;
            assert!(!turn.can_decide(&invalid, ""));
        }
        let mut decision = turn.activities[0].clone();
        decision.status = "denied".into();
        turn.activities.push(decision);
        assert!(turn.pending_permission().is_none());
    }

    #[test]
    fn markdown_does_not_load_untrusted_images_or_local_links() {
        let value = safe_markdown(
            "# Heading\n![image](https://example.com/tracker.png)\n[local](file:///private.txt)\n[docs](https://example.com/docs)\n`code`",
        );
        assert!(value.contains("# Heading"));
        assert!(value.contains("[docs](https://example.com/docs)"));
        assert!(!value.contains("tracker.png"));
        assert!(!value.contains("file:///"));
        assert!(value.contains("`code`"));
    }
    #[test]
    fn send_shortcut_matches_only_selected_modifiers() {
        assert!(SendShortcut::Enter.matches(egui::Modifiers::NONE));
        assert!(!SendShortcut::Enter.matches(egui::Modifiers::SHIFT));
        assert!(SendShortcut::ShiftEnter.matches(egui::Modifiers::SHIFT));
        assert!(SendShortcut::CtrlEnter.matches(egui::Modifiers::CTRL));
        assert!(!SendShortcut::CtrlEnter.matches(egui::Modifiers::ALT));
    }
    #[test]
    fn clipboard_image_is_encoded_as_synthetic_png() {
        let image = egui::ColorImage::filled([32, 16], egui::Color32::RED);
        let bytes = clipboard_png(&image).unwrap();
        assert_eq!(image_mime(&bytes).unwrap(), "image/png");
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (32, 16));
        assert_eq!(decoded.to_rgba8().get_pixel(0, 0).0, [255, 0, 0, 255]);
    }
    #[test]
    fn remote_server_requires_https_and_an_origin() {
        assert_eq!(
            server_origin("https://core.example:3443/").unwrap(),
            "https://core.example:3443"
        );
        assert_eq!(server_origin(LOCAL).unwrap(), LOCAL);
        for invalid in [
            "http://192.168.1.10:3210",
            "https://user:pass@example.com",
            "https://example.com/v1",
            "https://example.com/?token=x",
        ] {
            assert!(server_origin(invalid).is_err());
        }
    }
}
impl Client {
    fn authorization(&self) -> String {
        if self.token.is_empty() {
            String::new()
        } else {
            format!("Bearer {}", self.token)
        }
    }
    fn api<T: DeserializeOwned>(&self, method: &str, path: &str, body: Option<Value>) -> Result<T> {
        api(self, method, path, body)
    }
}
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
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    usage: Option<Value>,
    #[serde(default)]
    attachments: Vec<Attachment>,
    #[serde(default)]
    inference_profile_id: Option<String>,
}
#[derive(Clone, Deserialize)]
struct Attachment {
    id: String,
    width: u32,
    height: u32,
    mime: String,
    bytes: usize,
    #[serde(default)]
    filename: Option<String>,
}
const MAX_IMAGE_BYTES: usize = 6 * 1024 * 1024;
const MAX_TEXT_FILE_BYTES: usize = 128 * 1024;
struct PendingAttachment {
    bytes: Vec<u8>,
    mime: String,
    filename: Option<String>,
}
enum PreviewData {
    Image(egui::ColorImage),
    Text(String),
}
enum AttachmentPreview {
    Image(egui::TextureHandle),
    Text(String),
}
fn read_attachment_file(path: &std::path::Path) -> Result<PendingAttachment> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|_| "Unable to open attachment.")?;
    let mut bytes = Vec::new();
    file.take((MAX_IMAGE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "Unable to read attachment.")?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Attachment exceeds 6 MiB.".into());
    }
    if let Ok(mime) = image_mime(&bytes) {
        return Ok(PendingAttachment {
            bytes,
            mime: mime.into(),
            filename: None,
        });
    }
    if bytes.len() > MAX_TEXT_FILE_BYTES || std::str::from_utf8(&bytes).is_err() {
        return Err(
            "Select a supported UTF-8 text file up to 128 KiB or a PNG, JPEG or WebP image.".into(),
        );
    }
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid attachment name.")?
        .to_owned();
    Ok(PendingAttachment {
        bytes,
        mime: "text/plain".into(),
        filename: Some(filename),
    })
}
fn image_mime(bytes: &[u8]) -> Result<&'static str> {
    match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => Ok("image/png"),
        Ok(image::ImageFormat::Jpeg) => Ok("image/jpeg"),
        Ok(image::ImageFormat::WebP) => Ok("image/webp"),
        _ => Err("Select a PNG, JPEG or WebP image.".into()),
    }
}
fn clipboard_png(color: &egui::ColorImage) -> Result<Vec<u8>> {
    let [width, height] = color.size;
    if width > 4096 || height > 4096 || width.saturating_mul(height) > 16_000_000 {
        return Err("Clipboard image is too large.".into());
    }
    use image::ImageEncoder as _;
    let rgba: Vec<_> = color
        .pixels
        .iter()
        .flat_map(|pixel| pixel.to_srgba_unmultiplied())
        .collect();
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &rgba,
            width as u32,
            height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| "Unable to encode clipboard image.")?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Clipboard image exceeds 6 MiB.".into());
    }
    Ok(bytes)
}
fn preview(client: &Client, conversation: &str, id: &str) -> Result<PreviewData> {
    let data: Value = client.api(
        "GET",
        &format!("/conversations/{conversation}/attachments/{id}"),
        None,
    )?;
    let encoded = data["data"].as_str().ok_or("Invalid image preview.")?;
    if encoded.len() > 1024 * 1024 {
        return Err("Image preview exceeds limits.".into());
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| "Invalid image preview.")?;
    if data["mime"] == "text/plain" {
        if bytes.len() > MAX_TEXT_FILE_BYTES {
            return Err("File preview exceeds limits.".into());
        }
        return String::from_utf8(bytes)
            .map(PreviewData::Text)
            .map_err(|_| "Invalid file preview.".into());
    }
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(384);
    limits.max_image_height = Some(384);
    limits.max_alloc = Some(2 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|_| "Invalid image preview.")?
        .to_rgba8();
    if image.width() > 384 || image.height() > 384 {
        return Err("Image preview exceeds limits.".into());
    }
    Ok(PreviewData::Image(
        egui::ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        ),
    ))
}
fn fetch_drafts(client: &Client, conversation: &str) -> Result<Update> {
    let attachments: Vec<Attachment> = client.api(
        "GET",
        &format!("/conversations/{conversation}/attachments"),
        None,
    )?;
    let mut previews = Vec::new();
    for attachment in attachments {
        let color = if attachment.filename.is_some() {
            None
        } else {
            match preview(client, conversation, &attachment.id)? {
                PreviewData::Image(color) => Some(color),
                PreviewData::Text(_) => return Err("Unexpected attachment preview.".into()),
            }
        };
        previews.push((attachment, color));
    }
    Ok(Update::Drafts(conversation.into(), previews, None))
}
#[derive(Clone, Deserialize)]
struct Model {
    id: String,
    label: String,
    model: String,
    capabilities: Capabilities,
    error: Option<String>,
}
#[derive(Clone, Deserialize)]
struct Capabilities {
    available: bool,
    context_tokens: usize,
    #[serde(default)]
    max_output_tokens: Option<usize>,
    #[serde(default)]
    reasoning_options: Vec<Value>,
    #[serde(default)]
    vision: Option<bool>,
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
    #[serde(default)]
    phase: String,
    #[serde(default)]
    usage: Option<Value>,
    #[serde(default)]
    inference_profile_id: Option<String>,
    #[serde(default)]
    activities: Vec<Activity>,
    #[serde(default)]
    reasoning: Option<String>,
}
impl Turn {
    fn pending_permission(&self) -> Option<&String> {
        if self.status != "partial" {
            return None;
        }
        self.activities
            .iter()
            .rev()
            .find(|event| event.kind == "permission")
            .filter(|event| event.status == "pending")?
            .reference
            .as_ref()
    }

    fn can_decide(&self, proposal: &Value, token: &str) -> bool {
        token.is_empty()
            && self
                .pending_permission()
                .is_some_and(|id| proposal["id"] == *id)
            && proposal["turn_id"] == self.id
            && proposal["status"] == "pending"
            && ["digest", "nonce", "name"]
                .iter()
                .all(|&key| proposal[key].as_str().is_some_and(|v| !v.is_empty()))
    }
}

#[derive(Clone, Deserialize)]
struct Activity {
    id: i64,
    kind: String,
    status: String,
    reference: Option<String>,
}
#[derive(Clone, Serialize, PartialEq, Eq)]
struct Request {
    client_message_id: String,
    profile_id: String,
    text: String,
    retry_of: Option<String>,
    attachment_ids: Vec<String>,
}

type Result<T> = std::result::Result<T, String>;
fn agent(stream: bool) -> ureq::Agent {
    agent_with_timeout(if stream { 620 } else { 12 })
}
fn agent_with_timeout(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(crate::health::tls_config())
        .timeout_global(Some(Duration::from_secs(seconds)))
        .timeout_recv_body(Some(Duration::from_secs(seconds)))
        .max_redirects(0)
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into()
}
fn api<T: DeserializeOwned>(
    client: &Client,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Result<T> {
    let agent = if path.starts_with("/project/") {
        agent_with_timeout(60)
    } else {
        agent(false)
    };
    let url = format!("{}/v1{path}", client.origin);
    let auth = client.authorization();
    let response = match method {
        "POST" => agent
            .post(&url)
            .header("Authorization", &auth)
            .header("X-Xanode-Workspace", &client.workspace)
            .send_json(body.unwrap_or_else(|| json!({}))),
        "DELETE" => agent
            .delete(&url)
            .header("Authorization", &auth)
            .header("X-Xanode-Workspace", &client.workspace)
            .call(),
        _ => agent
            .get(&url)
            .header("Authorization", &auth)
            .header("X-Xanode-Workspace", &client.workspace)
            .call(),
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
    Memory(MemoryCatalog),
    Settings(ProviderSettings, String),
    Diagnostic(String, Option<Value>),
    Activity(String, Turn),
    Proposal(Value),
    Workspaces(Vec<Workspace>, Vec<String>, Value),
    Project(Value),
    AgentPlans(u64, String, Result<Vec<crate::agent_panel::Plan>>, bool),
    ProjectDiff(Value),
    ProjectTestPreview(Value),
    VoiceCatalog(crate::voice::VoiceCatalog),
    VoicePreview(String, Value),
    Drafts(
        String,
        Vec<(Attachment, Option<egui::ColorImage>)>,
        Option<String>,
    ),
    Preview(String, String, PreviewData),
}

#[derive(Clone, Deserialize)]
struct Workspace {
    id: String,
    kind: String,
    title: String,
    archived: bool,
    icon: Option<String>,
    color: Option<String>,
}

#[derive(Default)]
struct ProjectDraft {
    icon: String,
    color: String,
    task: String,
    title: String,
    plan: String,
    decision: String,
    root: String,
    path: String,
    command: String,
    diff: Value,
    preview: Value,
}

enum ProjectAction {
    Load,
    Save(String, Value),
    Diff(Value),
    Preview(Value),
}

#[derive(Clone, Deserialize, Serialize)]
struct DiscoverySettings {
    enabled: bool,
    ollama_endpoint: String,
    strata_endpoint: String,
}
#[derive(Clone, Deserialize)]
struct EditableProfile {
    id: String,
    label: String,
    kind: String,
    endpoint: String,
    context_tokens: usize,
    max_output_tokens: usize,
    reasoning: Option<Value>,
    #[serde(default)]
    show_reasoning: bool,
    worker: bool,
}
#[derive(Deserialize)]
struct ProviderSettings {
    discovery: DiscoverySettings,
    profiles: Vec<EditableProfile>,
}

#[derive(Clone, Deserialize)]
struct MemoryItem {
    id: String,
    text: String,
    state: String,
    pinned: bool,
    version: i64,
    sources: Vec<Value>,
    #[serde(default)]
    scope_id: String,
}
#[derive(Deserialize)]
struct MemoryCatalog {
    enabled: bool,
    semantic_configured: bool,
    items: Vec<MemoryItem>,
}
#[derive(Default)]
struct MemoryPanel {
    open: bool,
    catalog: Option<MemoryCatalog>,
    draft: String,
    query: String,
    editing: Option<MemoryItem>,
    delete: Option<String>,
}

pub struct ChatApp {
    health: HealthApp,
    client: Client,
    address: String,
    token: String,
    online: bool,
    conversations: Vec<Conversation>,
    models: Vec<Model>,
    selected: String,
    profile: String,
    title: String,
    draft: String,
    send_shortcut: SendShortcut,
    messages: Vec<Message>,
    draft_attachments: Vec<(Attachment, Option<egui::TextureHandle>)>,
    attachments_ready: bool,
    history_preview: Option<(String, AttachmentPreview)>,
    before: Option<i64>,
    live: Option<Turn>,
    busy: bool,
    error: String,
    delete_pending: bool,
    pending_request: Option<(String, Request)>,
    stream: Option<(String, Arc<AtomicBool>)>,
    sender: mpsc::Sender<Update>,
    receiver: mpsc::Receiver<Update>,
    memory: MemoryPanel,
    settings_open: bool,
    chat_options: bool,
    app_options: bool,
    agent_epoch: u64,
    connection_open: bool,
    sidebar_open: bool,
    project_navigation_open: bool,
    voice_call: Option<crate::voice::VoiceCall>,
    voice_options: crate::voice::VoiceOptions,
    voice_catalog: Option<crate::voice::VoiceCatalog>,
    voice_preview: Option<crate::voice::VoicePreview>,
    voice_settings_open: bool,
    diagnostics: HashMap<String, Option<Value>>,
    diagnostics_expanded: HashSet<String>,
    activity_history: HashMap<String, Turn>,
    activity_expanded: HashSet<String>,
    proposal: Option<Value>,
    markdown: egui_commonmark::CommonMarkCache,
    settings: Option<ProviderSettings>,
    settings_profile: String,
    settings_notice: String,
    workspace_open: bool,
    workspaces: Vec<Workspace>,
    workspace_grants: Vec<String>,
    workspace_title: String,
    workspace_kind: String,
    storage_status: Value,
    project_status: Value,
    agent: crate::agent_panel::Panel,
    project_draft: ProjectDraft,
}

impl ChatApp {
    fn change_server(&mut self, ctx: &egui::Context) {
        self.voice_call = None;
        self.voice_preview = None;
        let origin = match server_origin(&self.address) {
            Ok(value) => value,
            Err(error) => {
                self.error = error;
                return;
            }
        };
        if !self.token.trim().is_empty() && !origin.starts_with("https://") {
            self.error = "Device tokens require HTTPS.".into();
            return;
        }
        self.stop_stream();
        let (sender, receiver) = mpsc::channel();
        self.sender = sender;
        self.receiver = receiver;
        self.client = Client {
            origin: origin.clone(),
            token: self.token.trim().into(),
            workspace: "personal".into(),
        };
        self.voice_catalog = None;
        self.workspaces.clear();
        self.workspace_grants.clear();
        self.workspace_open = false;
        self.workspace_title.clear();
        self.storage_status = Value::Null;
        self.project_status = Value::Null;
        self.agent = Default::default();
        self.agent_epoch = self.agent_epoch.wrapping_add(1);
        self.chat_options = false;
        self.voice_settings_open = false;
        self.project_draft = ProjectDraft::default();
        self.online = false;
        self.conversations.clear();
        self.models.clear();
        self.selected.clear();
        self.profile.clear();
        self.messages.clear();
        self.live = None;
        self.before = None;
        self.pending_request = None;
        self.draft.clear();
        self.draft_attachments.clear();
        self.attachments_ready = false;
        self.history_preview = None;
        self.title.clear();
        self.busy = false;
        self.delete_pending = false;
        self.error.clear();
        self.memory = MemoryPanel::default();
        self.settings = None;
        self.settings_open = false;
        self.diagnostics.clear();
        self.activity_history.clear();
        self.activity_expanded.clear();
        self.proposal = None;
        self.diagnostics_expanded.clear();
        self.settings_profile.clear();
        self.settings_notice.clear();
        self.health.set_endpoint(ctx, format!("{origin}/v1/health"));
        if let Some(path) = server_path()
            && let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent)
                .and_then(|_| std::fs::write(path, origin))
                .is_err()
        {
            self.error = "Unable to save server origin.".into();
        }
    }
    pub fn new(ctx: &egui::Context) -> Self {
        let (sender, receiver) = mpsc::channel();
        let origin = server_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| server_origin(&s).ok())
            .unwrap_or_else(|| LOCAL.into());
        let mut health = HealthApp::new(ctx);
        health.set_endpoint(ctx, format!("{origin}/v1/health"));
        Self {
            health,
            client: Client {
                origin: origin.clone(),
                token: String::new(),
                workspace: "personal".into(),
            },
            address: origin,
            token: String::new(),
            online: false,
            conversations: Vec::new(),
            models: Vec::new(),
            selected: String::new(),
            profile: String::new(),
            title: String::new(),
            draft: String::new(),
            send_shortcut: SendShortcut::load(),
            messages: Vec::new(),
            draft_attachments: Vec::new(),
            attachments_ready: false,
            history_preview: None,
            before: None,
            live: None,
            busy: false,
            error: String::new(),
            delete_pending: false,
            pending_request: None,
            stream: None,
            sender,
            receiver,
            memory: MemoryPanel::default(),
            settings_open: false,
            chat_options: false,
            app_options: false,
            agent_epoch: 0,
            connection_open: false,
            sidebar_open: true,
            project_navigation_open: false,
            voice_call: None,
            voice_options: Default::default(),
            voice_catalog: None,
            voice_preview: None,
            voice_settings_open: false,
            diagnostics: HashMap::new(),
            diagnostics_expanded: HashSet::new(),
            activity_history: HashMap::new(),
            activity_expanded: HashSet::new(),
            proposal: None,
            markdown: egui_commonmark::CommonMarkCache::default(),
            settings: None,
            settings_profile: String::new(),
            settings_notice: String::new(),
            workspace_open: false,
            workspaces: Vec::new(),
            workspace_grants: Vec::new(),
            workspace_title: String::new(),
            workspace_kind: "project".into(),
            storage_status: Value::Null,
            project_status: Value::Null,
            agent: Default::default(),
            project_draft: ProjectDraft::default(),
        }
    }
    fn spawn(
        &self,
        ctx: &egui::Context,
        job: impl FnOnce(Client) -> Result<Update> + Send + 'static,
    ) {
        let tx = self.sender.clone();
        let ctx = ctx.clone();
        let client = self.client.clone();
        thread::spawn(move || {
            let update = job(client).unwrap_or_else(Update::Error);
            let _ = tx.send(update);
            ctx.request_repaint();
        });
    }
    fn catalog(&self, ctx: &egui::Context) {
        self.spawn(ctx, |client| {
            Ok(Update::Catalog(
                client.api("GET", "/conversations", None)?,
                client.api("GET", "/models", None)?,
            ))
        });
    }
    fn load_workspaces(&self, ctx: &egui::Context) {
        self.spawn(ctx, |client| {
            Ok(Update::Workspaces(
                client.api("GET", "/workspaces", None)?,
                client.api(
                    "GET",
                    &format!("/workspaces/{}/grants", client.workspace),
                    None,
                )?,
                client.api("GET", "/storage/status", None)?,
            ))
        });
    }
    fn update_workspace(&self, ctx: &egui::Context, id: String, title: String, archived: bool) {
        self.spawn(ctx, move |client| {
            client.api::<Value>(
                "POST",
                &format!("/workspaces/{id}"),
                Some(json!({"title":title,"archived":archived})),
            )?;
            let current = if archived && client.workspace == id {
                "personal"
            } else {
                &client.workspace
            };
            Ok(Update::Workspaces(
                client.api("GET", "/workspaces", None)?,
                client.api("GET", &format!("/workspaces/{current}/grants"), None)?,
                client.api("GET", "/storage/status", None)?,
            ))
        });
    }
    fn switch_workspace(&mut self, ctx: &egui::Context, id: String) {
        self.voice_call = None;
        self.voice_preview = None;
        if self.client.workspace == id {
            return;
        }
        self.stop_stream();
        let (sender, receiver) = mpsc::channel();
        self.sender = sender;
        self.receiver = receiver;
        self.client.workspace = id;
        self.agent = Default::default();
        self.agent_epoch = self.agent_epoch.wrapping_add(1);
        self.chat_options = false;
        self.voice_settings_open = false;
        self.conversations.clear();
        self.selected.clear();
        self.messages.clear();
        self.live = None;
        self.before = None;
        self.draft.clear();
        self.draft_attachments.clear();
        self.attachments_ready = false;
        self.history_preview = None;
        self.title.clear();
        self.pending_request = None;
        self.delete_pending = false;
        self.error.clear();
        self.memory = MemoryPanel::default();
        self.diagnostics.clear();
        self.activity_history.clear();
        self.activity_expanded.clear();
        self.proposal = None;
        self.diagnostics_expanded.clear();
        self.workspace_grants.clear();
        self.project_status = Value::Null;
        self.project_draft = ProjectDraft::default();
        self.catalog(ctx);
        self.load_workspaces(ctx);
    }
    fn app_settings(&mut self, ctx: &egui::Context) {
        let theme = self.health.theme;
        let mut app_options = self.app_options;
        egui::Window::new("Application settings")
            .open(&mut app_options)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("Desktop {}", env!("CARGO_PKG_VERSION")))
                        .on_hover_text(env!("XANODE_BUILD_ID"));
                    if let Connection::Online(version) | Connection::Incompatible(version) =
                        self.health.connection()
                    {
                        ui.label(format!("Core {version}"));
                    }

                    if crate::launcher::local_address(&self.client.origin).is_some()
                        && ui.button("Stop local Core").clicked()
                    {
                        crate::launcher::stop_local_core();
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
                            ctx,
                            if theme == Theme::Dark {
                                Theme::Light
                            } else {
                                Theme::Dark
                            },
                        );
                    }
                });
                if ui.button("Server connection").clicked() {
                    self.app_options = false;
                    self.connection_open = !self.connection_open;
                }
                if ui.button("Memories").clicked() {
                    self.app_options = false;
                    self.memory.open = !self.memory.open;
                }
                if (self.client.origin.starts_with("http://127.0.0.1:")
                    || self.client.origin.starts_with("http://localhost:"))
                    && ui.button("Workspaces").clicked()
                {
                    self.app_options = false;
                    self.workspace_open = !self.workspace_open;
                    if self.workspace_open {
                        self.load_workspaces(ctx);
                    }
                }
                if (self.client.origin.starts_with("http://127.0.0.1:")
                    || self.client.origin.starts_with("http://localhost:"))
                    && ui.button("Model settings").clicked()
                {
                    self.app_options = false;
                    self.settings_open = !self.settings_open;
                }
                if theme.action(ui, "Refresh models").clicked() {
                    self.catalog(ctx);
                }

                if ui.button("Close settings").clicked() {
                    self.app_options = false;
                }
            });
        self.app_options &= app_options;
    }
    fn conversation_settings(&mut self, ctx: &egui::Context, local: bool) {
        let partial = self.partial();
        let mut options = self.chat_options;
        egui::Window::new("Conversation settings")
            .open(&mut options)
            .default_width(345.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.label(
                    self.conversations
                        .iter()
                        .find(|c| c.id == self.selected)
                        .map(|c| c.title.as_str())
                        .unwrap_or("Conversation"),
                );
                if ui
                    .add_enabled(
                        !self.busy && partial.is_none() && !self.agent.running(),
                        egui::Button::new("Refresh conversation"),
                    )
                    .clicked()
                {
                    self.history(ctx, self.selected.clone(), None);
                }
                ui.separator();
                ui.label("Send shortcut");
                let old_shortcut = self.send_shortcut;
                egui::ComboBox::from_id_salt("send-shortcut")
                    .selected_text(self.send_shortcut.label())
                    .show_ui(ui, |ui| {
                        for shortcut in [
                            SendShortcut::Enter,
                            SendShortcut::ShiftEnter,
                            SendShortcut::CtrlEnter,
                        ] {
                            ui.selectable_value(
                                &mut self.send_shortcut,
                                shortcut,
                                shortcut.label(),
                            );
                        }
                    });
                if ui
                    .add_enabled(
                        self.online && !self.busy && partial.is_none(),
                        egui::Button::new("Reload attachments"),
                    )
                    .clicked()
                {
                    self.load_drafts(ctx);
                }
                if let Some(model) = self.models.iter().find(|m| m.id == self.profile) {
                    ui.small(match model.capabilities.vision {
                        Some(true) => "Vision supported",
                        Some(false) => "Text model; vision delegate required",
                        None => "Vision capability unknown",
                    });
                }
                if old_shortcut != self.send_shortcut {
                    self.send_shortcut.save();
                }

                if local
                    && self.voice_call.is_none()
                    && ui
                        .button(if self.voice_settings_open {
                            "Hide voice settings"
                        } else {
                            "Voice settings"
                        })
                        .clicked()
                {
                    self.voice_settings_open = !self.voice_settings_open;
                    if self.voice_settings_open {
                        self.chat_options = false;
                        self.spawn(ctx, |client| {
                            Ok(Update::VoiceCatalog(client.api("GET", "/voice", None)?))
                        });
                    }
                }

                ui.separator();
                let can_delete = self.online
                    && !self.busy
                    && self.partial().is_none()
                    && !self.agent.running()
                    && self.voice_call.as_ref().is_none_or(|c| c.finished);
                if !self.delete_pending
                    && ui
                        .add_enabled(can_delete, egui::Button::new("Delete chat"))
                        .clicked()
                {
                    self.delete_pending = true;
                }
                if self.delete_pending {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Remove conversation from the list?");
                        if ui
                            .add_enabled(can_delete, egui::Button::new("Confirm"))
                            .clicked()
                        {
                            let id = self.selected.clone();
                            self.busy = true;
                            self.delete_pending = false;
                            self.spawn(ctx, move |client| {
                                client.api::<()>(
                                    "DELETE",
                                    &format!("/conversations/{id}"),
                                    None,
                                )?;
                                Ok(Update::Removed(id))
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            self.delete_pending = false;
                        }
                    });
                }

                if ui.button("Close chat settings").clicked() {
                    self.chat_options = false;
                }
            });
        self.chat_options &= options;
        if !self.chat_options {
            self.delete_pending = false;
        }
    }
    fn task_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let partial = self.partial();
        let mut action = None;
        if self.agent.visible() {
            let width = ui.available_width();
            let limit = (width - 324.).clamp(192., 420.);
            egui::Panel::right("live-tasks")
                .default_size(278_f32.min(limit))
                .size_range(192.0..=limit)
                .resizable(true)
                .show(ui, |ui| {
                    let enabled = !self.busy
                        && partial.is_none()
                        && self.voice_call.as_ref().is_none_or(|call| call.finished);
                    action = self
                        .agent
                        .render(ui, enabled, &self.selected, &self.profile);
                });
        } else if !self.agent.due() {
            self.agent.schedule(ctx);
        }
        if action.is_some() || self.agent.due() {
            self.request_plan_update(ctx, action);
        }
    }
    fn request_plan_update(
        &mut self,
        ctx: &egui::Context,
        action: Option<crate::agent_panel::Action>,
    ) {
        self.agent.requesting();
        let conversation = self.selected.clone();
        let epoch = self.agent_epoch;
        self.spawn(ctx, move |client| {
            let created = action
                .as_ref()
                .is_some_and(|(path, _)| path == "/agent/plans");
            let result = (|| {
                if let Some((path, body)) = action {
                    client.api::<Value>("POST", &path, Some(body))?;
                }
                client.api(
                    "GET",
                    &format!("/agent/plans?conversation={conversation}"),
                    None,
                )
            })();
            Ok(Update::AgentPlans(epoch, conversation, result, created))
        });
    }
    fn model_picker(&mut self, ui: &mut egui::Ui) {
        egui::ComboBox::from_id_salt("model-profile")
            .width((ui.available_width() - 148.).clamp(96., 200.))
            .truncate()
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
                            } else if m.error.as_deref() == Some("provider_offline") {
                                " (provider offline)"
                            } else {
                                " (model unavailable)"
                            }
                        ),
                    );
                }
            });
    }

    fn composer(&mut self, ui: &mut egui::Ui, local: bool, partial: Option<String>) {
        let ctx = ui.ctx().clone();
        ui.set_min_height(0.);
        let attachment_enabled =
            self.online && !self.busy && partial.is_none() && self.attachments_ready;
        let mut selected_files = Vec::new();
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        if !dropped.is_empty() {
            if !attachment_enabled {
                self.error = "Wait until the conversation is ready before attaching files.".into();
            } else if dropped.len() > 4 {
                selected_files.push(Err("Attach at most four files per message.".into()));
            } else {
                for file in dropped {
                    selected_files.push(read_attachment_file(file.path()));
                }
            }
        }
        let mut remove_attachment = None;
        if !self.draft_attachments.is_empty() {
            egui::ScrollArea::horizontal()
                .id_salt("draft-attachment-strip")
                .max_height(100.)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (attachment, texture) in &self.draft_attachments {
                            ui.vertical(|ui| {
                                if let Some(texture) = texture {
                                    let scale = (56. / texture.size_vec2().max_elem()).min(1.);
                                    ui.image((texture.id(), texture.size_vec2() * scale));
                                    ui.small(format!(
                                        "{} × {}",
                                        attachment.width, attachment.height
                                    ));
                                } else {
                                    ui.small(format!(
                                        "{} · {} bytes",
                                        attachment.filename.as_deref().unwrap_or("File"),
                                        attachment.bytes
                                    ));
                                }
                                if ui
                                    .add_enabled(
                                        attachment_enabled,
                                        egui::Button::new(if attachment.filename.is_some() {
                                            "Remove file"
                                        } else {
                                            "Remove image"
                                        }),
                                    )
                                    .clicked()
                                {
                                    remove_attachment = Some(attachment.id.clone());
                                }
                            });
                        }
                    });
                });
        }
        if let Some(id) = remove_attachment {
            self.remove_attachment(&ctx, id);
        }

        let message_label = ui.small("Message").id;
        let enabled = self.online
            && !self.busy
            && !self.agent.running()
            && self.voice_call.as_ref().is_none_or(|call| call.finished)
            && partial.is_none()
            && self
                .models
                .iter()
                .any(|m| m.id == self.profile && m.capabilities.available);
        let editor_id = ui.make_persistent_id("message-composer");
        let mut send_key = false;
        if ui.memory(|m| m.has_focus(editor_id)) {
            ctx.input_mut(|input| {
                if !input
                    .events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Ime(_)))
                {
                    input.events.retain(|e| {
                        if let egui::Event::Key {
                            key: egui::Key::Enter,
                            pressed: true,
                            modifiers,
                            ..
                        } = e
                            && self.send_shortcut.matches(*modifiers)
                        {
                            send_key = true;
                            false
                        } else {
                            true
                        }
                    });
                }
            });
        }
        let editor = ui.add_sized(
            [ui.available_width().max(40.), 43.],
            egui::TextEdit::multiline(&mut self.draft)
                .id(editor_id)
                .hint_text("Message Xanode")
                .char_limit(16000),
        );
        if editor.has_focus() && attachment_enabled {
            for event in ctx.input(|input| input.events.clone()) {
                if let egui::Event::PasteImage(image) = event {
                    selected_files.push(clipboard_png(&image).map(|bytes| PendingAttachment {
                        bytes,
                        mime: "image/png".into(),
                        filename: None,
                    }));
                }
            }
        }

        editor.labelled_by(message_label);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(attachment_enabled, egui::Button::new("+"))
                .on_hover_text("Attach files or images")
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                    .add_filter(
                        "Text and source",
                        &[
                            "txt", "md", "csv", "rs", "py", "js", "jsx", "ts", "tsx", "json",
                            "toml", "yaml", "yml", "sql", "sh", "ps1", "c", "cpp", "h", "java",
                            "kt", "cs", "go",
                        ],
                    )
                    .add_filter("All files", &["*"])
                    .pick_files()
            {
                if path.len() + self.draft_attachments.len() > 4 {
                    selected_files.push(Err("Attach at most four files per message.".into()));
                } else {
                    for file in path {
                        selected_files.push(read_attachment_file(&file));
                    }
                }
            }

            ui.add_enabled_ui(!self.busy && !self.agent.running(), |ui| {
                self.model_picker(ui);
            });
            if local
                && self
                    .models
                    .iter()
                    .any(|m| m.id == self.profile && !m.capabilities.reasoning_options.is_empty())
                && ui
                    .add_enabled(!self.busy, egui::Button::new("Reasoning"))
                    .on_hover_text("Change reasoning effort for this profile")
                    .clicked()
            {
                self.settings_profile = self.profile.clone();
                self.settings_open = true;
                if self.settings.is_none() {
                    self.busy = true;
                    self.spawn(&ctx, |client| {
                        Ok(Update::Settings(
                            client.api("GET", "/settings/providers", None)?,
                            String::new(),
                        ))
                    });
                }
            }
            let call_enabled = enabled && selected_files.is_empty() && !self.busy;
            if local
                && self.voice_call.is_none()
                && ui
                    .add_enabled(call_enabled, egui::Button::new("Start call"))
                    .clicked()
            {
                if self.voice_catalog.as_ref().is_some_and(|catalog| {
                    !catalog.enabled || !catalog.speech_configured || !catalog.tts_configured
                }) {
                    self.error = "Local voice is not configured on this Core.".into();
                } else {
                    self.voice_preview = None;
                    self.voice_call = Some(crate::voice::VoiceCall::start(
                        self.client.origin.clone(),
                        self.client.workspace.clone(),
                        self.selected.clone(),
                        self.profile.clone(),
                        self.voice_options.clone(),
                        ctx.clone(),
                    ));
                }
            }
            let ready = enabled
                && !self.busy
                && self.attachments_ready
                && selected_files.is_empty()
                && (!self.draft.trim().is_empty() || !self.draft_attachments.is_empty());
            if let Some(id) = partial.clone()
                && ui.button("Stop").clicked()
            {
                self.spawn(&ctx, move |client| {
                    client.api::<Turn>("POST", &format!("/turns/{id}/cancel"), Some(json!({})))?;
                    Ok(Update::Done)
                });
            } else if partial.is_none()
                && (ui.add_enabled(ready, egui::Button::new("Send")).clicked()
                    || (ready && send_key))
            {
                self.send(&ctx, None);
            }
        });
        if !selected_files.is_empty() {
            match selected_files.into_iter().collect::<Result<Vec<_>>>() {
                Ok(attachments) => self.upload_attachments(&ctx, attachments),
                Err(error) => self.error = error,
            }
        }
    }

    fn render_voice(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let enabled =
            self.online && !self.busy && self.partial().is_none() && !self.agent.running();
        let mut refresh = false;
        let mut close = false;
        if let Some(call) = &mut self.voice_call {
            refresh = call.update();
            ui.horizontal_wrapped(|ui| {
                ui.label(&call.status);
                if !self.voice_options.automatic
                    && ui
                        .add_enabled(
                            !call.finished && call.status == "Ready for push-to-talk",
                            egui::Button::new("Start speech"),
                        )
                        .clicked()
                {
                    call.command("start_speech");
                }
                if ui
                    .add_enabled(!call.finished, egui::Button::new("End speech"))
                    .clicked()
                {
                    call.command("end_turn");
                }
                if ui
                    .add_enabled(!call.finished, egui::Button::new("Interrupt voice"))
                    .clicked()
                {
                    call.command("interrupt");
                }
                if ui
                    .add_enabled(
                        !call.finished,
                        egui::Button::new(if call.muted() {
                            "Unmute microphone"
                        } else {
                            "Mute microphone"
                        }),
                    )
                    .clicked()
                {
                    call.toggle_mute();
                }
                if ui
                    .button(if call.finished {
                        "Close call"
                    } else {
                        "Hang up"
                    })
                    .clicked()
                {
                    close = true;
                }
                if ui
                    .add(egui::Slider::new(&mut self.voice_options.volume, 0..=100).text("Volume"))
                    .changed()
                {
                    call.set_volume(self.voice_options.volume);
                }
            });
            if !call.error.is_empty() {
                ui.colored_label(egui::Color32::LIGHT_RED, &call.error);
            }
            if !call.transcript.is_empty() || !call.response.is_empty() {
                ui.collapsing("Live voice transcript", |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("voice-transcript")
                        .max_height(100.)
                        .show(ui, |ui| {
                            ui.label(&call.transcript);
                            ui.label(&call.response);
                        });
                });
            }
        } else if self.voice_settings_open {
            let mut open = true;
            egui::Window::new("Voice settings")
                .open(&mut open)
                .vscroll(true)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if let Some(catalog) = &self.voice_catalog {
                            egui::ComboBox::from_id_salt("voice-profile")
                                .selected_text(
                                    catalog
                                        .voices
                                        .iter()
                                        .find(|voice| voice.id == self.voice_options.voice)
                                        .map(|voice| voice.label.as_str())
                                        .unwrap_or("Default voice"),
                                )
                                .show_ui(ui, |ui| {
                                    for voice in &catalog.voices {
                                        ui.selectable_value(
                                            &mut self.voice_options.voice,
                                            voice.id.clone(),
                                            &voice.label,
                                        );
                                    }
                                });
                            if ui
                                .add_enabled(
                                    enabled && catalog.enabled && catalog.tts_configured,
                                    egui::Button::new("Preview voice"),
                                )
                                .clicked()
                            {
                                let voice = self.voice_options.voice.clone();
                                let speed = self.voice_options.speed;
                                let conversation = self.selected.clone();
                                self.voice_preview = None;
                                self.spawn(ctx, move |client| {
                                    Ok(Update::VoicePreview(
                                        conversation,
                                        client.api(
                                            "POST",
                                            "/voice/preview",
                                            Some(json!({"voice":voice,"speed":speed})),
                                        )?,
                                    ))
                                });
                            }
                        }
                        ui.add(
                            egui::Slider::new(&mut self.voice_options.speed, 50..=200)
                                .text("Speed %"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.voice_options.volume, 0..=100)
                                .text("Volume"),
                        );
                        ui.checkbox(&mut self.voice_options.automatic, "Automatic end of speech");
                        ui.checkbox(&mut self.voice_options.retain, "Save voice transcript");
                    });
                    if let Some(preview) = &mut self.voice_preview {
                        preview.update();
                        ui.label(&preview.status);
                        if preview.status.starts_with("Playing") {
                            ctx.request_repaint_after(Duration::from_millis(100));
                        }
                    }
                });
            self.voice_settings_open = open;
        }
        if close {
            self.voice_call = None;
            refresh = true;
        }
        if refresh && self.voice_options.retain {
            self.history(ctx, self.selected.clone(), None);
        }
    }
    fn render_project(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, enabled: bool) {
        let mut action = None;
        if ui
            .add_enabled(enabled, egui::Button::new("Load project details"))
            .clicked()
        {
            action = Some(ProjectAction::Load);
        }
        if let Some(roots) = self.project_status["roots"].as_array() {
            let draft = &mut self.project_draft;
            let status = &self.project_status;
            egui::ScrollArea::vertical().id_salt("project-panel").max_height(380.0).show(ui,|ui|{
                let label=ui.label("Project icon").id;ui.add(egui::TextEdit::singleline(&mut draft.icon).char_limit(16)).labelled_by(label);
                let label=ui.label("Project color (#RRGGBB)").id;ui.add(egui::TextEdit::singleline(&mut draft.color).char_limit(7)).labelled_by(label);
                if ui.add_enabled(enabled,egui::Button::new("Save project appearance")).clicked(){action=Some(ProjectAction::Save("/project".into(),json!({"icon":draft.icon,"color":draft.color})));}
                if roots.is_empty(){ui.label("No authorized project roots configured.");}
                for root in roots {
                    ui.collapsing(root["id"].as_str().unwrap_or("Project root"),|ui|{
                        ui.label(format!("{} · {}",root["device"].as_str().unwrap_or("Local"),if root["writable"]==true{"Writable"}else{"Read only"}));
                        if let Some(branch)=root["git"]["branch"].as_str(){ui.label(format!("{} · {}",branch,root["git"]["commit"].as_str().unwrap_or("")));}else{ui.label("Git metadata unavailable");}
                        if let Some(instructions)=root["instructions"].as_str(){ui.label(instructions);}
                        if ui.add_enabled(enabled,egui::Button::new("Open project directory")).clicked(){action=Some(ProjectAction::Save("/project/open-root".into(),json!({"root":root["id"]})));}
                    });
                }
                ui.separator();
                ui.label("Project task");
                let mut selected=draft.task.clone();
                if let Some(tasks)=status["tasks"].as_array(){
                    egui::ComboBox::from_id_salt("project-task").selected_text(tasks.iter().find(|task|task["id"].as_str()==Some(&selected)).and_then(|task|task["title"].as_str()).unwrap_or("New task")).show_ui(ui,|ui|{
                        ui.selectable_value(&mut selected,String::new(),"New task");
                        for task in tasks{if let Some(id)=task["id"].as_str(){ui.selectable_value(&mut selected,id.into(),task["title"].as_str().unwrap_or("Task"));}}
                    });
                    if selected!=draft.task{draft.task=selected;let task=tasks.iter().find(|task|task["id"].as_str()==Some(&draft.task));draft.title=task.and_then(|task|task["title"].as_str()).unwrap_or("").into();draft.plan=task.and_then(|task|task["plan"].as_str()).unwrap_or("").into();draft.preview=Value::Null;}
                    let label=ui.label("Task title").id;ui.add(egui::TextEdit::singleline(&mut draft.title).char_limit(200)).labelled_by(label);
                    let label=ui.label("Task plan").id;ui.add(egui::TextEdit::multiline(&mut draft.plan).desired_rows(3).char_limit(8192)).labelled_by(label);
                    let current=tasks.iter().find(|task|task["id"].as_str()==Some(&draft.task));
                    if ui.add_enabled(enabled&&!draft.title.trim().is_empty(),egui::Button::new(if current.is_some(){"Save task plan"}else{"Create task"})).clicked(){
                        let mut body=json!({"title":draft.title,"plan":draft.plan});
                        let path=if let Some(task)=current{body["revision"]=task["revision"].clone();format!("/project/tasks/{}",draft.task)}else{draft.title.clear();draft.plan.clear();"/project/tasks".into()};
                        action=Some(ProjectAction::Save(path,body));
                    }
                    if let Some(commands)=status["commands"].as_array() && !commands.is_empty(){
                        ui.collapsing("Isolated tests",|ui|{
                            if draft.command.is_empty(){draft.command=commands[0]["id"].as_str().unwrap_or("").into();}
                            let previous=draft.command.clone();egui::ComboBox::from_id_salt("project-command").selected_text(&draft.command).show_ui(ui,|ui|{for command in commands{if let Some(id)=command["id"].as_str(){ui.selectable_value(&mut draft.command,id.into(),id);}}});
                            if previous!=draft.command{draft.preview=Value::Null;}
                            if ui.add_enabled(enabled&&current.is_some(),egui::Button::new("Review test snapshot")).clicked()&&let Some(task)=current{action=Some(ProjectAction::Preview(json!({"task_id":task["id"],"revision":task["revision"],"command":draft.command})));}
                            if !draft.preview.is_null(){ui.monospace(serde_json::to_string_pretty(&draft.preview).unwrap_or_default());if ui.add_enabled(enabled,egui::Button::new("Run confirmed test")).clicked(){action=Some(ProjectAction::Save("/project/tests/run".into(),draft.preview.clone()));}}
                        });
                    }
                }
                if !roots.is_empty(){ui.collapsing("Git changes",|ui|{
                    if draft.root.is_empty(){draft.root=roots[0]["id"].as_str().unwrap_or("").into();}
                    egui::ComboBox::from_id_salt("project-root").selected_text(&draft.root).show_ui(ui,|ui|{for root in roots{if let Some(id)=root["id"].as_str(){ui.selectable_value(&mut draft.root,id.into(),id);}}});
                    let label=ui.label("Diff path (optional)").id;ui.add(egui::TextEdit::singleline(&mut draft.path)).labelled_by(label);
                    if ui.add_enabled(enabled,egui::Button::new("Inspect Git changes")).clicked(){action=Some(ProjectAction::Diff(json!({"root":draft.root,"query":{"action":"diff","path":(!draft.path.trim().is_empty()).then_some(draft.path.trim())}})));}
                    if !draft.diff.is_null(){ui.monospace(draft.diff["diff"].as_str().map(str::to_owned).unwrap_or_else(||serde_json::to_string_pretty(&draft.diff).unwrap_or_default()));}
                });}
                if let Some(runs)=status["runs"].as_array(){for run in runs{let label=format!("{} · {} · exit {} (r{})",run["command"].as_str().unwrap_or("Test"),run["status"].as_str().unwrap_or("unknown"),run["exit_code"],run["task_revision"]);ui.push_id(run["id"].as_str().unwrap_or("run"),|ui|{ui.collapsing(label,|ui|{ui.monospace(run["stdout"].as_str().unwrap_or(""));ui.monospace(run["stderr"].as_str().unwrap_or(""));if run["truncated"]==true{ui.label("Output truncated");}});});}}
                ui.separator();let label=ui.label("Project decision").id;ui.add(egui::TextEdit::multiline(&mut draft.decision).desired_rows(2).char_limit(4096)).labelled_by(label);
                if ui.add_enabled(enabled&&!draft.decision.trim().is_empty(),egui::Button::new("Record decision")).clicked(){action=Some(ProjectAction::Save("/project/decisions".into(),json!({"text":draft.decision})));draft.decision.clear();}
                if let Some(decisions)=status["decisions"].as_array(){for decision in decisions{if let Some(text)=decision["text"].as_str(){ui.push_id(decision["id"].as_str().unwrap_or("decision"),|ui|{ui.label(text);if ui.add_enabled(enabled,egui::Button::new("Remember decision")).clicked(){action=Some(ProjectAction::Save("/memory".into(),json!({"text":format!("Project decision: {text}")})));}});}}}
            });
        }
        if let Some(action) = action {
            self.busy = true;
            self.spawn(ctx, move |client| match action {
                ProjectAction::Load => Ok(Update::Project(client.api("GET", "/project", None)?)),
                ProjectAction::Save(path, body) => {
                    client.api::<Value>("POST", &path, Some(body))?;
                    Ok(Update::Project(client.api("GET", "/project", None)?))
                }
                ProjectAction::Diff(body) => Ok(Update::ProjectDiff(client.api(
                    "POST",
                    "/project/source",
                    Some(body),
                )?)),
                ProjectAction::Preview(body) => Ok(Update::ProjectTestPreview(client.api(
                    "POST",
                    "/project/tests/preview",
                    Some(body),
                )?)),
            });
        }
    }

    fn render_workspaces(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let enabled = self.online && !self.busy && self.partial().is_none();
        if ui
            .add_enabled(enabled, egui::Button::new("Load workspaces"))
            .clicked()
        {
            self.load_workspaces(ctx);
        }
        let mut selected = self.client.workspace.clone();
        egui::ComboBox::from_id_salt("workspace-selector")
            .selected_text(
                self.workspaces
                    .iter()
                    .find(|w| w.id == selected)
                    .map(|w| w.title.as_str())
                    .unwrap_or("Personal"),
            )
            .show_ui(ui, |ui| {
                for workspace in &self.workspaces {
                    if !workspace.archived {
                        ui.add_enabled_ui(enabled, |ui| {
                            ui.selectable_value(
                                &mut selected,
                                workspace.id.clone(),
                                format!("{} ({})", workspace.title, workspace.kind),
                            );
                        });
                    }
                }
            });
        if selected != self.client.workspace {
            self.switch_workspace(ctx, selected);
        }
        if self
            .workspaces
            .iter()
            .any(|workspace| workspace.id == self.client.workspace && workspace.kind == "project")
        {
            self.render_project(ui, ctx, enabled);
        }
        ui.separator();
        let label = ui.label("Workspace title").id;
        ui.add(egui::TextEdit::singleline(&mut self.workspace_title))
            .labelled_by(label);
        egui::ComboBox::from_id_salt("workspace-kind")
            .selected_text(&self.workspace_kind)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.workspace_kind, "project".into(), "Project");
                ui.selectable_value(&mut self.workspace_kind, "story".into(), "Story");
            });
        if ui
            .add_enabled(
                enabled && !self.workspace_title.trim().is_empty(),
                egui::Button::new("Create workspace"),
            )
            .clicked()
        {
            let body = json!({"title":self.workspace_title,"kind":self.workspace_kind});
            self.workspace_title.clear();
            self.spawn(ctx, move |client| {
                client.api::<Value>("POST", "/workspaces", Some(body))?;
                Ok(Update::Workspaces(
                    client.api("GET", "/workspaces", None)?,
                    client.api(
                        "GET",
                        &format!("/workspaces/{}/grants", client.workspace),
                        None,
                    )?,
                    client.api("GET", "/storage/status", None)?,
                ))
            });
        }
        if ui
            .add_enabled(
                enabled && !self.workspace_title.trim().is_empty(),
                egui::Button::new("Rename workspace"),
            )
            .clicked()
        {
            self.update_workspace(
                ctx,
                self.client.workspace.clone(),
                self.workspace_title.clone(),
                false,
            );
            self.workspace_title.clear();
        }
        if let Some(current) = self.workspaces.iter().find(|w| {
            w.id == self.client.workspace && matches!(w.kind.as_str(), "project" | "story")
        }) && ui
            .add_enabled(enabled, egui::Button::new("Archive workspace"))
            .clicked()
        {
            self.update_workspace(ctx, current.id.clone(), current.title.clone(), true);
        }
        for workspace in &self.workspaces {
            if workspace.archived
                && ui
                    .add_enabled(
                        enabled,
                        egui::Button::new(format!("Restore {}", workspace.title)),
                    )
                    .clicked()
            {
                self.update_workspace(ctx, workspace.id.clone(), workspace.title.clone(), false);
            }
        }
        ui.separator();
        ui.label("Read access granted to this workspace");
        for workspace in &self.workspaces {
            if workspace.id == self.client.workspace || workspace.archived {
                continue;
            }
            let mut granted = self.workspace_grants.contains(&workspace.id);
            if ui
                .add_enabled(enabled, egui::Checkbox::new(&mut granted, &workspace.title))
                .changed()
            {
                let target = workspace.id.clone();
                self.spawn(ctx, move |client| {
                    client.api::<Value>(
                        "POST",
                        &format!("/workspaces/{}/grants", client.workspace),
                        Some(json!({"target_id":target,"enabled":granted})),
                    )?;
                    Ok(Update::Workspaces(
                        client.api("GET", "/workspaces", None)?,
                        client.api(
                            "GET",
                            &format!("/workspaces/{}/grants", client.workspace),
                            None,
                        )?,
                        client.api("GET", "/storage/status", None)?,
                    ))
                });
            }
        }
        ui.label(format!(
            "Archive configured: {} | Pending: {} | Conflicts: {}",
            self.storage_status["configured"],
            self.storage_status["outbox"]["pending"],
            self.storage_status["outbox"]["conflicts"]
        ));
    }
    fn history(&self, ctx: &egui::Context, id: String, older: Option<i64>) {
        if id.is_empty() {
            return;
        }
        self.spawn(ctx, move |client| {
            let query = older.map(|n| format!("?before={n}")).unwrap_or_default();
            Ok(Update::History(
                id.clone(),
                client.api("GET", &format!("/conversations/{id}/messages{query}"), None)?,
                older.is_some(),
            ))
        });
    }
    fn select(&mut self, ctx: &egui::Context, id: String) {
        self.agent = Default::default();
        self.agent_epoch = self.agent_epoch.wrapping_add(1);
        self.chat_options = false;
        self.voice_settings_open = false;
        self.voice_call = None;
        self.voice_preview = None;
        self.stop_stream();
        self.selected = id;
        self.messages.clear();
        self.draft_attachments.clear();
        self.attachments_ready = false;
        self.history_preview = None;
        self.live = None;
        self.proposal = None;
        self.before = None;
        self.delete_pending = false;
        self.error.clear();
        if let Some(item) = self.conversations.iter().find(|c| c.id == self.selected) {
            self.profile = item.profile_id.clone();
        }
        self.history(ctx, self.selected.clone(), None);
        self.load_drafts(ctx);
    }
    fn load_drafts(&mut self, ctx: &egui::Context) {
        if self.selected.is_empty() {
            return;
        }
        self.busy = true;
        self.attachments_ready = false;
        let id = self.selected.clone();
        self.spawn(ctx, move |client| fetch_drafts(&client, &id));
    }
    fn upload_attachments(&mut self, ctx: &egui::Context, attachments: Vec<PendingAttachment>) {
        if attachments.is_empty()
            || self.busy
            || !self.attachments_ready
            || !self.online
            || self.selected.is_empty()
        {
            return;
        }
        if self.draft_attachments.len() + attachments.len() > 4 {
            self.error = "Attach at most four files per message.".into();
            return;
        }
        self.busy = true;
        self.attachments_ready = false;
        self.error.clear();
        let id = self.selected.clone();
        self.spawn(ctx, move |client| {
            let mut error=None;
            for attachment in attachments {
                if let Err(message)=client.api::<Attachment>(
                    "POST",
                    &format!("/conversations/{id}/attachments"),
                    Some(json!({"mime":attachment.mime,"filename":attachment.filename,"data":STANDARD.encode(attachment.bytes)})),
                ){error=Some(message);break;}
            }
            match fetch_drafts(&client,&id)?{Update::Drafts(conversation,attachments,_)=>Ok(Update::Drafts(conversation,attachments,error)),update=>Ok(update)}
        });
    }
    fn remove_attachment(&mut self, ctx: &egui::Context, attachment: String) {
        self.busy = true;
        self.attachments_ready = false;
        let id = self.selected.clone();
        self.spawn(ctx, move |client| {
            client.api::<Value>(
                "DELETE",
                &format!("/conversations/{id}/attachments/{attachment}"),
                None,
            )?;
            fetch_drafts(&client, &id)
        });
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
        let client = self.client.clone();
        thread::spawn(move || {
            let result = (|| -> Result<()> {
                let mut response = agent(true)
                    .get(format!("{}/v1/turns/{id}/stream", client.origin))
                    .header("Authorization", client.authorization())
                    .header("X-Xanode-Workspace", &client.workspace)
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
        self.spawn(ctx, move |client| {
            Ok(Update::Created(client.api(
                "POST",
                "/conversations",
                Some(json!({"title":title,"profile_id":profile})),
            )?))
        });
    }
    fn send(&mut self, ctx: &egui::Context, retry: Option<String>) {
        if self.busy
            || self.agent.running()
            || self.voice_call.as_ref().is_some_and(|call| !call.finished)
            || self.selected.is_empty()
            || self.profile.is_empty()
        {
            return;
        }
        let text = if retry.is_some() {
            String::new()
        } else {
            self.draft.clone()
        };
        if retry.is_none()
            && (!self.attachments_ready
                || text.trim().is_empty() && self.draft_attachments.is_empty())
        {
            return;
        }
        if retry.is_none()
            && self.draft_attachments.is_empty()
            && self.client.token.is_empty()
            && (self.client.origin.starts_with("http://127.0.0.1:")
                || self.client.origin.starts_with("http://localhost:"))
            && let Some(result) = self.agent.start_command(&text)
        {
            match result {
                Ok(action) => {
                    self.error.clear();
                    self.draft.clear();
                    self.pending_request = None;
                    // Ignore a concurrent poll that predates the owner's start request.
                    self.agent_epoch = self.agent_epoch.wrapping_add(1);
                    self.request_plan_update(ctx, Some(action));
                }
                Err(reason) => self.error = reason,
            }
            return;
        }
        let mut input = Request {
            client_message_id: uuid::Uuid::new_v4().to_string(),
            profile_id: self.profile.clone(),
            text,
            retry_of: retry,
            attachment_ids: Vec::new(),
        };
        if input.retry_of.is_none() {
            input.attachment_ids = self
                .draft_attachments
                .iter()
                .map(|(a, _)| a.id.clone())
                .collect();
        }
        if let Some((conversation, previous)) = &self.pending_request
            && conversation == &self.selected
            && previous.profile_id == input.profile_id
            && previous.text == input.text
            && previous.retry_of == input.retry_of
            && previous.attachment_ids == input.attachment_ids
        {
            input = previous.clone();
        }
        let id = self.selected.clone();
        self.pending_request = Some((id.clone(), input.clone()));
        self.busy = true;
        self.error.clear();
        self.spawn(ctx, move |client| {
            Ok(Update::Started(
                id.clone(),
                client.api(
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
                Update::Drafts(conversation, images, error) if conversation == self.selected => {
                    self.attachments_ready = true;
                    self.draft_attachments = images
                        .into_iter()
                        .map(|(a, color)| {
                            let texture = color.map(|color| {
                                ctx.load_texture(
                                    format!("draft-{}", a.id),
                                    color,
                                    egui::TextureOptions::LINEAR,
                                )
                            });
                            (a, texture)
                        })
                        .collect();
                    self.busy = false;
                    if let Some(error) = error {
                        self.error = error;
                    }
                }
                Update::Preview(conversation, id, data) if conversation == self.selected => {
                    let preview = match data {
                        PreviewData::Image(color) => AttachmentPreview::Image(ctx.load_texture(
                            format!("preview-{id}"),
                            color,
                            egui::TextureOptions::LINEAR,
                        )),
                        PreviewData::Text(text) => AttachmentPreview::Text(text),
                    };
                    self.history_preview = Some((id, preview));
                }
                Update::Workspaces(items, grants, status) => {
                    self.workspaces = items;
                    self.workspace_grants = grants;
                    self.storage_status = status;
                    if self
                        .workspaces
                        .iter()
                        .any(|w| w.id == self.client.workspace && w.archived)
                    {
                        self.switch_workspace(ctx, "personal".into());
                    }
                }
                Update::VoiceCatalog(catalog) => {
                    if !catalog
                        .voices
                        .iter()
                        .any(|voice| voice.id == self.voice_options.voice)
                    {
                        self.voice_options.voice = catalog
                            .voices
                            .first()
                            .map(|voice| voice.id.clone())
                            .unwrap_or_default();
                    }
                    self.voice_catalog = Some(catalog);
                }
                Update::VoicePreview(conversation, clip)
                    if conversation == self.selected && self.voice_call.is_none() =>
                {
                    if let Some(audio) = clip["audio"].as_str() {
                        self.voice_preview = Some(crate::voice::VoicePreview::start(
                            audio.to_owned(),
                            clip["sample_rate"].as_u64().unwrap_or(0),
                            self.voice_options.volume,
                        ));
                    }
                }
                Update::VoicePreview(_, _) => {}
                Update::AgentPlans(epoch, conversation, result, created)
                    if self.selected == conversation && epoch == self.agent_epoch =>
                {
                    if self.agent.received(result, created) {
                        self.history(ctx, conversation, None);
                    }
                }
                Update::Project(status) => {
                    self.project_draft.icon = status["preferences"]["icon"]
                        .as_str()
                        .unwrap_or_default()
                        .into();
                    self.project_draft.color = status["preferences"]["color"]
                        .as_str()
                        .unwrap_or_default()
                        .into();
                    if let Some(workspace) = self
                        .workspaces
                        .iter_mut()
                        .find(|workspace| workspace.id == self.client.workspace)
                    {
                        workspace.icon = Some(self.project_draft.icon.clone());
                        workspace.color = Some(self.project_draft.color.clone());
                    }
                    self.project_status = status;
                    self.project_draft.preview = Value::Null;
                    self.busy = false;
                }
                Update::ProjectDiff(value) => {
                    self.project_draft.diff = value;
                    self.busy = false;
                }
                Update::ProjectTestPreview(value) => {
                    self.project_draft.preview = value;
                    self.busy = false;
                }
                Update::Diagnostic(id, value) => {
                    self.diagnostics.insert(id, value);
                }
                Update::Activity(id, turn) => {
                    self.activity_history.insert(id, turn);
                }
                Update::Proposal(value) => {
                    self.proposal = Some(value);
                }
                Update::Memory(catalog) => {
                    self.memory.catalog = Some(catalog);
                    self.busy = false;
                }
                Update::Settings(settings, notice) => {
                    if !settings
                        .profiles
                        .iter()
                        .any(|p| p.id == self.settings_profile)
                    {
                        self.settings_profile = settings
                            .profiles
                            .first()
                            .map(|p| p.id.clone())
                            .unwrap_or_default();
                    }
                    self.settings = Some(settings);
                    self.settings_notice = notice;
                    self.busy = false;
                    self.catalog(ctx);
                }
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
                    let is_retry = self
                        .pending_request
                        .as_ref()
                        .is_some_and(|(_, request)| request.retry_of.is_some());
                    self.pending_request = None;
                    if self.selected == id {
                        if !is_retry {
                            self.draft.clear();
                            self.draft_attachments.clear();
                        }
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
                            turn.phase = "streaming".into();
                        }
                    } else if let Ok(turn) = serde_json::from_value::<Turn>(data) {
                        let terminal = turn.status != "partial";
                        if let Some(code) = &turn.error {
                            self.error = error_message(code).into();
                        }
                        self.live = Some(turn);
                        if terminal {
                            self.agent.refresh();
                            if let Some(turn) = &self.live {
                                self.activity_history.insert(turn.id.clone(), turn.clone());
                            }
                            self.proposal = None;
                            self.stop_stream();
                            self.history(ctx, self.selected.clone(), None);
                        }
                    }
                }
                Update::StreamError(id) if self.stream.as_ref().is_some_and(|(s, _)| s == &id) => {
                    self.stop_stream();
                    self.error =
                        "Streaming connection lost. Reconnecting when the Core is reachable."
                            .into();
                    self.online = false;
                    self.health.refresh(ctx);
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
    fn memory_action(
        &mut self,
        ctx: &egui::Context,
        method: &'static str,
        path: String,
        body: Option<Value>,
    ) {
        self.busy = true;
        self.error.clear();
        self.spawn(ctx, move |client| {
            client.api::<Value>(method, &path, body)?;
            Ok(Update::Memory(client.api("GET", "/memory", None)?))
        });
    }
    fn render_memory(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let enabled = self.online && !self.busy;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(enabled, egui::Button::new("Load memories"))
                .clicked()
            {
                self.busy = true;
                self.spawn(ctx, |client| {
                    Ok(Update::Memory(client.api("GET", "/memory", None)?))
                });
            }
            if let Some(catalog) = &self.memory.catalog {
                if ui
                    .add_enabled(
                        enabled,
                        egui::Button::new(if catalog.enabled {
                            "Disable automatic recall"
                        } else {
                            "Enable automatic recall"
                        }),
                    )
                    .clicked()
                {
                    let state = !catalog.enabled;
                    self.memory_action(
                        ctx,
                        "POST",
                        "/memory/settings".into(),
                        Some(json!({"enabled":state})),
                    );
                }
                if self
                    .memory
                    .catalog
                    .as_ref()
                    .is_some_and(|c| c.semantic_configured)
                    && ui
                        .add_enabled(enabled, egui::Button::new("Index next batch"))
                        .clicked()
                {
                    self.memory_action(ctx, "POST", "/memory/reindex".into(), Some(json!({})));
                }
            }
        });
        ui.horizontal(|ui| {
            let label = ui.label("New memory").id;
            ui.add(egui::TextEdit::singleline(&mut self.memory.draft).hint_text("New memory"))
                .labelled_by(label);
            if ui
                .add_enabled(
                    enabled && !self.memory.draft.trim().is_empty(),
                    egui::Button::new("Save memory"),
                )
                .clicked()
            {
                let text = self.memory.draft.clone();
                self.memory_action(ctx, "POST", "/memory".into(), Some(json!({"text":text})));
            }
        });
        ui.horizontal(|ui| {
            let label = ui.label("Search memories").id;
            ui.add(egui::TextEdit::singleline(&mut self.memory.query).hint_text("Search memories"))
                .labelled_by(label);
            if ui
                .add_enabled(
                    enabled && !self.memory.query.trim().is_empty(),
                    egui::Button::new("Search"),
                )
                .clicked()
            {
                let query = self.memory.query.clone();
                self.busy = true;
                self.spawn(ctx, move |client| {
                    let mut catalog: MemoryCatalog = client.api("GET", "/memory", None)?;
                    catalog.items =
                        client.api("POST", "/memory/search", Some(json!({"query":query})))?;
                    Ok(Update::Memory(catalog))
                });
            }
        });
        let items = self
            .memory
            .catalog
            .as_ref()
            .map(|c| c.items.clone())
            .unwrap_or_default();
        egui::ScrollArea::vertical().id_salt("memory-results").max_height(240.).show(ui,|ui|{
            for item in items {ui.separator();ui.label(&item.text);ui.label(format!("{} · revision {}{}",item.state,item.version,if item.pinned{" · pinned"}else{""}));ui.small(&item.id);
                for source in &item.sources{if source["kind"]=="message"{ui.small(format!("Message {}",source["message_id"].as_str().unwrap_or("unknown")));}else{ui.small("Manually entered");}}
                let own=match self.client.workspace.as_str(){"personal"=>"personal-assistant","global"=>"global-user",id=>id};
                if !item.scope_id.is_empty()&&item.scope_id!=own{ui.small("Shared memory · read-only");continue;}
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(enabled,egui::Button::new("Edit")).clicked(){self.memory.editing=Some(item.clone());}
                    if ui.add_enabled(enabled,egui::Button::new(if item.state=="candidate"{"Approve"}else if item.state=="active"{"Disable"}else{"Enable"})).clicked(){let state=if item.state=="active"{"disabled"}else{"active"};self.memory_action(ctx,"POST",format!("/memory/{}",item.id),Some(json!({"text":item.text,"state":state,"pinned":item.pinned,"version":item.version})));}
                    if ui.add_enabled(enabled,egui::Button::new(if item.pinned{"Unpin"}else{"Pin"})).clicked(){self.memory_action(ctx,"POST",format!("/memory/{}",item.id),Some(json!({"text":item.text,"state":item.state,"pinned":!item.pinned,"version":item.version})));}
                    if ui.add_enabled(enabled,egui::Button::new("Delete memory")).clicked(){self.memory.delete=Some(item.id.clone());}
                    if self.memory.delete.as_ref()==Some(&item.id)&&ui.add_enabled(enabled,egui::Button::new("Confirm deletion")).clicked(){self.memory.delete=None;self.memory_action(ctx,"DELETE",format!("/memory/{}",item.id),None);}
                });
            }
        });
        if let Some(item) = &mut self.memory.editing {
            ui.text_edit_multiline(&mut item.text);
            if ui
                .add_enabled(enabled, egui::Button::new("Save edit"))
                .clicked()
            {
                let item = self.memory.editing.take().expect("Editing memory");
                self.memory_action(ctx,"POST",format!("/memory/{}",item.id),Some(json!({"text":item.text,"state":item.state,"pinned":item.pinned,"version":item.version})));
            }
        }
    }
    fn render_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let enabled = self.online && !self.busy;
        if ui
            .add_enabled(enabled, egui::Button::new("Load model settings"))
            .clicked()
        {
            self.busy = true;
            self.spawn(ctx, |client| {
                Ok(Update::Settings(
                    client.api("GET", "/settings/providers", None)?,
                    String::new(),
                ))
            });
        }
        let Some(settings) = &mut self.settings else {
            return;
        };
        let mut action = None;
        ui.checkbox(&mut settings.discovery.enabled, "Discover local models");
        ui.horizontal(|ui| {
            ui.label("Ollama endpoint");
            ui.text_edit_singleline(&mut settings.discovery.ollama_endpoint);
        });
        ui.horizontal(|ui| {
            ui.label("Strata endpoint");
            ui.text_edit_singleline(&mut settings.discovery.strata_endpoint);
        });
        if ui
            .add_enabled(enabled, egui::Button::new("Save and discover"))
            .clicked()
        {
            action = Some(("/settings/discovery".to_owned(), json!(settings.discovery)));
        }
        egui::ComboBox::from_id_salt("settings-profile")
            .selected_text(
                settings
                    .profiles
                    .iter()
                    .find(|p| p.id == self.settings_profile)
                    .map(|p| p.label.as_str())
                    .unwrap_or("Select profile"),
            )
            .show_ui(ui, |ui| {
                for p in &settings.profiles {
                    ui.selectable_value(&mut self.settings_profile, p.id.clone(), &p.label);
                }
            });
        if let Some(profile) = settings
            .profiles
            .iter_mut()
            .find(|p| p.id == self.settings_profile)
        {
            ui.horizontal(|ui| {
                ui.label("Provider endpoint");
                ui.add_enabled(
                    !profile.worker && profile.kind != "mock",
                    egui::TextEdit::singleline(&mut profile.endpoint),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Context tokens");
                ui.add(egui::DragValue::new(&mut profile.context_tokens).range(512..=262144));
                ui.label("Output tokens");
                ui.add(
                    egui::DragValue::new(&mut profile.max_output_tokens)
                        .range(1..=profile.context_tokens.saturating_sub(97).max(1))
                        .clamp_existing_to_range(false),
                );
            });
            if let Some(model) = self.models.iter().find(|m| m.id == profile.id) {
                ui.small(format!(
                    "Effective context on last refresh: {} tokens",
                    model.capabilities.context_tokens
                ));
                if let Some(output) = model.capabilities.max_output_tokens {
                    ui.small(format!("Effective output on last refresh: {output} tokens"));
                }
            }
            ui.small("Suggested output: 4096 for chat, 8192 for thinking. Reduce context for large offloaded models.");
            if profile.kind == "ollama" {
                let options = self
                    .models
                    .iter()
                    .find(|m| m.id == profile.id)
                    .map(|m| m.capabilities.reasoning_options.clone())
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("reasoning-setting")
                    .selected_text(
                        profile
                            .reasoning
                            .as_ref()
                            .map(Value::to_string)
                            .unwrap_or_else(|| "Model default".into()),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut profile.reasoning, None, "Model default");
                        for value in options {
                            ui.selectable_value(
                                &mut profile.reasoning,
                                Some(value.clone()),
                                value.to_string(),
                            );
                        }
                    });
            }
            if !profile.worker && profile.kind != "mock" {
                ui.checkbox(
                    &mut profile.show_reasoning,
                    "Show provider reasoning (temporary)",
                );
            }
            if ui
                .add_enabled(enabled, egui::Button::new("Save profile"))
                .clicked()
            {
                action = Some((
                    format!("/settings/profiles/{}", profile.id),
                    json!({"endpoint":profile.endpoint,"context_tokens":profile.context_tokens,"max_output_tokens":profile.max_output_tokens,"reasoning":profile.reasoning,"show_reasoning":profile.show_reasoning}),
                ));
            }
        }
        if !self.settings_notice.is_empty() {
            ui.label(&self.settings_notice);
        }
        if let Some((path, data)) = action {
            self.busy = true;
            self.spawn(ctx, move |client| {
                let result: Value = client.api("POST", &path, Some(data))?;
                let notice = if let Some(reports) = result.as_array() {
                    reports
                        .iter()
                        .map(|r| {
                            format!(
                                "{}: {}",
                                r["provider"].as_str().unwrap_or("Provider"),
                                if r["available"] == true {
                                    format!("{} models", r["models"])
                                } else {
                                    error_message(r["error"].as_str().unwrap_or("provider_offline"))
                                        .into()
                                }
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" · ")
                } else {
                    "Profile saved.".into()
                };
                Ok(Update::Settings(
                    client.api("GET", "/settings/providers", None)?,
                    notice,
                ))
            });
        }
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
                Connection::Offline | Connection::InvalidResponse | Connection::Incompatible(_)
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
        let partial = self.partial();
        let local = self.client.token.is_empty()
            && (self.client.origin.starts_with("http://127.0.0.1:")
                || self.client.origin.starts_with("http://localhost:"));
        let compact = ui.available_width() < 780.;
        egui::Frame::new().inner_margin(6).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new("Xanode").color(theme.accent()));
                let status = match self.health.connection() {
                    Connection::Checking => "Checking",
                    Connection::Online(_) => "Online",
                    Connection::Incompatible(_) => "Incompatible Core",
                    Connection::Offline => "Offline",
                    Connection::InvalidResponse => "Error",
                };
                theme.status(ui, status, self.online);
                if theme.action(ui, "Refresh status").clicked() {
                    self.health.refresh(&ctx);
                }
                if ui
                    .button(if self.sidebar_open && (!self.agent.visible()||!compact) {
                        "Hide conversations"
                    } else {
                        "Show conversations"
                    })
                    .clicked()
                {
                    if self.agent.visible() && compact{
                        self.agent.toggle_panel();
                        self.sidebar_open=true;
                    }else{self.sidebar_open = !self.sidebar_open;}
                }

                if ui.button("Settings").clicked(){self.app_options= !self.app_options;self.chat_options=false;}
                if !self.selected.is_empty() && ui.button("Chat settings").clicked(){
                    self.chat_options= !self.chat_options;self.app_options=false;
                    self.delete_pending=false;
                }
                if local && !self.selected.is_empty() {
                    let caption=if self.agent.running() {"Agent tasks · running"}else{"Agent tasks"};
                    if ui.button(caption).clicked(){
                        self.agent.toggle_panel();
                    }
                    if !self.agent.visible() && let Some(summary)=self.agent.summary(){
                        ui.add(egui::Label::new(&summary).truncate()).on_hover_text(summary);
                    }
                }
            });
            self.app_settings(&ctx);

            if crate::launcher::local_address(&self.client.origin).is_some() {
                let status = crate::launcher::status();
                if !status.is_empty() { ui.add(egui::Label::new(&status).truncate()).on_hover_text(status); }
            }
            ui.separator();
            let mut connection_open = self.connection_open;
            egui::Window::new("Application and device settings")
                .open(&mut connection_open)
                .vscroll(true)
                .show(&ctx, |ui| {
                    ui.label("Server origin");
                    if ui.text_edit_singleline(&mut self.address).changed() {
                        self.token.clear();
                    }
                    ui.label("Device token");
                    ui.add(egui::TextEdit::singleline(&mut self.token).password(true));
                    if ui.button("Connect").clicked() {
                        self.change_server(&ctx);
                    }
                });
            self.connection_open = connection_open;
            let mut memory_open = self.memory.open;
            egui::Window::new("Memories")
                .open(&mut memory_open)
                .vscroll(true)
                .show(&ctx, |ui| self.render_memory(ui, &ctx));
            self.memory.open = memory_open;
            let mut workspace_open = self.workspace_open;
            egui::Window::new("Workspaces")
                .open(&mut workspace_open)
                .vscroll(true)
                .show(&ctx, |ui| self.render_workspaces(ui, &ctx));
            self.workspace_open = workspace_open;
            let mut settings_open = self.settings_open;
            egui::Window::new("Model settings")
                .open(&mut settings_open)
                .vscroll(true)
                .show(&ctx, |ui| self.render_settings(ui, &ctx));
            self.settings_open = settings_open;
            if self.selected.is_empty(){
                ui.horizontal_wrapped(|ui|{
                    self.model_picker(ui);
                if theme.action(ui, "Refresh models").clicked() {
                    self.catalog(&ctx);
                }
});
            }
            if self.sidebar_open && (!self.agent.visible() || !compact) {
                egui::Panel::left("conversation-sidebar")
                    .default_size(210.)
                    .size_range(148.0..=(ui.available_width()-540.).clamp(172.,360.))
                    .resizable(true)
                    .show(ui, |ui| {
                        if self.client.token.is_empty() && (self.client.origin.starts_with("http://127.0.0.1:") || self.client.origin.starts_with("http://localhost:")) {
                                                ui.label(format!(
                        "Workspace: {}",
                        self.workspaces
                            .iter()
                            .find(|w| w.id == self.client.workspace)
                            .map(|w| w.title.as_str())
                            .unwrap_or("Personal")
                    ));
                            let mut workspace_choice = self.client.workspace.clone();
                            let enabled = self.online && !self.busy && self.partial().is_none();
                            if ui.button(if self.project_navigation_open { "Hide projects" } else { "Projects" }).clicked() {
                                self.project_navigation_open = !self.project_navigation_open;
                            }
                            if self.project_navigation_open {
                                if ui.add_enabled(enabled, egui::Button::new("Load projects")).clicked() {
                                    self.load_workspaces(&ctx);
                                }
                                egui::ScrollArea::vertical().id_salt("project-navigation").max_height(180.).show(ui, |ui| {
                                    for workspace in self.workspaces.iter().filter(|w| !w.archived && (w.kind == "project" || w.kind == "personal")) {
                                        ui.push_id(&workspace.id, |ui| {
                                            ui.horizontal(|ui| {
                                                if let Some(color) = workspace.color.as_deref().and_then(|value| value.strip_prefix('#')).and_then(|hex| u32::from_str_radix(hex, 16).ok()) {
                                                    ui.colored_label(egui::Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8), "●");
                                                }
                                                let label = format!("{}{}", workspace.icon.as_deref().filter(|icon| !icon.is_empty()).map(|icon| format!("{icon} ")).unwrap_or_default(), workspace.title);
                                                if ui.add_enabled(enabled, egui::Button::selectable(workspace_choice == workspace.id, label)).clicked() {
                                                    workspace_choice = workspace.id.clone();
                                                }
                                            });
                                        });
                                    }
                                });
                            }
                            if workspace_choice != self.client.workspace { self.switch_workspace(&ctx, workspace_choice); }
                        }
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
                        let mut choice = self.selected.clone();
                        egui::ScrollArea::vertical()
                            .id_salt("conversation-list")
                            .show(ui, |ui| {
                                for c in &self.conversations {
                                    ui.selectable_value(&mut choice, c.id.clone(), &c.title);
                                }
                            });
                        if choice != self.selected && !self.busy {
                            self.select(&ctx, choice);
                        }
                    });
            }
            if !self.selected.is_empty(){
                self.conversation_settings(&ctx,local);
                if local && self.online {
                    self.task_panel(ui,&ctx);
                }
            }
            // Side panels advance the parent cursor, but the original clip still spans
            // the full window. Constrain both drawing and input to the remaining chat.
            ui.shrink_clip_rect(ui.available_rect_before_wrap());
        if !self.selected.is_empty() {
            egui::Panel::bottom("chat-composer")
                .resizable(false)
                .frame(egui::Frame::new().fill(theme.background()).inner_margin(7))
                .show(ui,|ui|{
                    ui.shrink_clip_rect(ui.available_rect_before_wrap());
                    self.composer(ui, local, partial.clone());
                });
        }
            // Keep the transcript out of the composer, including during panel resize.
            ui.shrink_clip_rect(ui.available_rect_before_wrap());
            if !self.error.is_empty() {
                ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
            }
            if self.selected.is_empty() {
                ui.label("Select or create a conversation.");
                return;
            }
            if partial.is_some() {
                ui.label(generation_label(
                    self.live
                        .as_ref()
                        .map(|t| t.phase.as_str())
                        .unwrap_or("waiting_provider"),
                ));
            }
            if local && (self.voice_call.is_some() || self.voice_settings_open){self.render_voice(ui,&ctx);}
            if self.before.is_some() || self.messages.last().is_some_and(|last|matches!(last.status.as_str(),"failed"|"cancelled")){
            ui.horizontal_wrapped(|ui|{
                if self.before.is_some() && ui.button("Load older").clicked() {
                    self.history(&ctx, self.selected.clone(), self.before);
                }
                if partial.is_none()
                    && let Some(last) = self.messages.last()
                    && matches!(last.status.as_str(), "failed" | "cancelled")
                    && let Some(id) = last.turn_id.clone()
                    && ui.button("Retry last turn").clicked()
                {
                    self.send(&ctx, Some(id));
                }
            });
            }
            let mut diagnostic_request = None;
            let mut activity_request = None;
            let mut proposal_request = None;
            let mut permission_decision = None;
            let mut preview_request = None;
            let mut reuse_request = None;
            if let Some(turn)=self.live.as_ref()
                && let Some(reference)=turn.pending_permission(){
                ui.group(|ui|{
                    ui.strong(format!("Permission required · {} · This request only",self.agent.waiting_task(&turn.id).unwrap_or("Current chat turn")));
                    if !self.client.token.is_empty(){ui.label("Review permission on the Core device.");}
                                        else if let Some(proposal)=self.proposal.as_ref().filter(|value|turn.can_decide(value,&self.client.token)){
                                            ui.label(proposal["name"].as_str().unwrap_or("Tool request"));
                                            egui::ScrollArea::vertical().id_salt(reference).max_height(90.).show(ui,|ui|{
                                                ui.add(egui::Label::new(egui::RichText::new(serde_json::to_string_pretty(&proposal["arguments"]).unwrap_or_default()).monospace()).wrap());
                                            });
                                            ui.horizontal(|ui|{for (label,approve) in [("Approve once",true),("Deny",false)]{if ui.button(label).clicked(){permission_decision=Some((reference.clone(),json!({"approve":approve,"digest":proposal["digest"],"nonce":proposal["nonce"]})));}}});
                                        }else if ui.button("Load permission details").clicked() || ui.data_mut(|data|{
                                                let key=egui::Id::unique(("permission",reference));
                                                let first=data.get_temp::<bool>(key).is_none();
                                                data.insert_temp(key,true);
                                                first
                                            }){proposal_request=Some(reference.clone());}
                });
            }
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .id_salt(("messages", &self.selected))
                .min_scrolled_height(0.)
                .max_height(ui.available_height().max(0.))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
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
                            let text=live.map(|t| t.text.as_str()).unwrap_or(&message.text);
                            if message.role=="assistant"{
                                egui_commonmark::CommonMarkViewer::new().explicit_image_uri_scheme(true).show(ui,&mut self.markdown,&safe_markdown(text));
                            }else{ui.add(egui::Label::new(text).wrap().selectable(true));}
                            if message.role=="assistant" && let Some(id)=&message.turn_id {
                                let activity_turn=live.or_else(||self.activity_history.get(id));
                                let pending=activity_turn.filter(|t|t.status=="partial").and_then(|t|t.activities.iter().find(|a|a.kind=="permission"&&a.status=="pending"&&!t.activities.iter().any(|b|b.id>a.id&&b.kind=="permission"&&b.reference==a.reference)));
                                if ui.button(if pending.is_some(){"Core activity · permission required"}else{"Core activity"}).clicked() && !self.activity_expanded.remove(id){
                                    self.activity_expanded.insert(id.clone());
                                    if activity_turn.is_none(){activity_request=Some(id.clone());}
                                }
                                if self.activity_expanded.contains(id){
                                    if let Some(t)=activity_turn{for a in &t.activities{ui.label(format!("{} · {}",a.kind,a.status));}}
                                    else{ui.label("Activity unavailable or loading");if ui.button("Load activity").clicked(){activity_request=Some(id.clone());}}
                                }
                                if let Some(reasoning)=activity_turn.and_then(|t|t.reasoning.as_ref()){ui.collapsing("Provider reasoning",|ui|{ui.label(reasoning);});}
                            }
                            for attachment in &message.attachments {
                                ui.horizontal_wrapped(|ui| {
                                    if let Some(filename)=&attachment.filename{ui.small(format!("{} · {} bytes",filename,attachment.bytes));}else{ui.small(format!("{} · {} × {}",attachment.mime,attachment.width,attachment.height));}
                                    if ui.button(if attachment.filename.is_some(){"View file"}else{"View image"}).clicked() {
                                        preview_request = Some(attachment.id.clone());
                                    }
                                    if ui
                                        .add_enabled(
                                            self.online
                                                && !self.busy
                                                && partial.is_none()
                                                && self.attachments_ready,
                                            egui::Button::new(if attachment.filename.is_some(){"Attach file again"}else{"Reanalyze image"}),
                                        )
                                        .clicked()
                                    {
                                        reuse_request = Some(attachment.id.clone());
                                    }
                                });
                                if let Some((id, preview)) = &self.history_preview
                                    && id == &attachment.id
                                {
                                    match preview{AttachmentPreview::Image(texture)=>{ui.add(egui::Image::new((texture.id(),texture.size_vec2())).max_width(ui.available_width()).maintain_aspect_ratio(true));},AttachmentPreview::Text(text)=>{egui::ScrollArea::vertical().id_salt(&attachment.id).max_height(240.).show(ui,|ui|{ui.monospace(text);});}}
                                }
                            }
                            if let Some(profile) = live
                                .and_then(|turn| turn.inference_profile_id.as_ref())
                                .or(message.inference_profile_id.as_ref())
                            {
                                ui.small(format!("Vision profile: {profile}"));
                            }
                            let status = live.map(|t| t.status.as_str()).unwrap_or(&message.status);
                            if let Some(usage) = live
                                .and_then(|turn| turn.usage.as_ref())
                                .or(message.usage.as_ref())
                            {
                                let counts = [
                                    ("Context limit", "effective_context_tokens"),
                                    ("Output limit", "effective_output_tokens"),
                                    ("Image reserve", "reserved_image_tokens"),
                                    ("Prompt", "prompt_tokens"),
                                    ("Output total", "output_tokens"),
                                    ("Reasoning", "reasoning_tokens"),
                                    ("Response", "response_tokens"),
                                ]
                                .iter()
                                .filter_map(|(label, key)| {
                                    usage[*key]
                                        .as_u64()
                                        .map(|count| format!("{label}: {count}"))
                                })
                                .collect::<Vec<_>>();
                                if !counts.is_empty() {
                                    ui.small(format!("Tokens · {}", counts.join(" · ")));
                                }
                                if let Some(reason)=usage["completion_reason"].as_str(){ui.small(format!("Completion reason: {reason}"));}
                            }
                            if status != "committed" {
                                ui.small(if let Some(code) = message.error.as_deref() {
                                    error_message(code)
                                } else if let Some(turn) = live {
                                    generation_label(&turn.phase)
                                } else {
                                    status
                                });
                            }
                            if message.role == "assistant"
                                && status != "partial"
                                && let Some(id) = &message.turn_id
                            {
                                if ui.button("Memory retrieval (Core)").clicked()
                                    && !self.diagnostics_expanded.remove(id)
                                {
                                    self.diagnostics_expanded.insert(id.clone());
                                }
                                if self.diagnostics_expanded.contains(id) {
                                    match self.diagnostics.get(id) {
                                        Some(Some(value)) => {
                                            ui.label(format!(
                                                "{} · {} references",
                                                value["decision"].as_str().unwrap_or("unknown"),
                                                value["hits"]
                                            ));
                                            if let Some(references) = value["references"].as_array()
                                            {
                                                for reference in references {
                                                    ui.small(format!(
                                                        "{} · revision {}",
                                                        reference["id"].as_str().unwrap_or(""),
                                                        reference["version"]
                                                    ));
                                                }
                                            }
                                        }
                                        Some(None) => {
                                            ui.label("Unavailable or loading");
                                            if ui.button("Refresh retrieval").clicked() {
                                                diagnostic_request = Some(id.clone());
                                            }
                                        }
                                        None => {
                                            diagnostic_request = Some(id.clone());
                                            ui.label("Loading");
                                        }
                                    }
                                }
                            }
                        });
                    }
                });
            if let Some(id)=activity_request{self.spawn(&ctx,move|client|Ok(Update::Activity(id.clone(),client.api("GET",&format!("/turns/{id}"),None)?)));}
            if let Some(id)=proposal_request{self.spawn(&ctx,move|client|Ok(Update::Proposal(client.api("GET",&format!("/tool-requests/{id}"),None)?)));}
            if let Some((id,decision))=permission_decision{self.proposal=None;self.spawn(&ctx,move|client|{client.api::<Value>("POST",&format!("/tool-requests/{id}"),Some(decision))?;Ok(Update::Done)});}
            if let Some(id) = diagnostic_request {
                self.diagnostics.insert(id.clone(), None);
                self.spawn(&ctx, move |client| {
                    let value = client
                        .api::<Value>("GET", &format!("/turns/{id}/memory"), None)
                        .ok();
                    Ok(Update::Diagnostic(id, value))
                });
            }
            if let Some(id) = preview_request {
                let conversation = self.selected.clone();
                self.spawn(&ctx, move |client| {
                    let color = preview(&client, &conversation, &id)?;
                    Ok(Update::Preview(conversation, id, color))
                });
            }
            if let Some(id) = reuse_request {
                self.busy = true;
                self.attachments_ready = false;
                let conversation = self.selected.clone();
                self.spawn(&ctx, move |client| {
                    client.api::<Value>(
                        "POST",
                        &format!("/conversations/{conversation}/attachments/{id}/reuse"),
                        Some(json!({})),
                    )?;
                    fetch_drafts(&client, &conversation)
                });
            }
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
        "worker_unavailable" => "The configured inference worker is unavailable.",
        "provider_timeout" => "The model provider timed out.",
        "model_unavailable" => "The model is not available locally.",
        "vision_unavailable" => {
            "This model cannot process images. Select a vision-capable model or configure a local vision delegate."
        }
        "invalid_image" => "The image could not be decoded or prepared.",
        "unsupported_file" => "The attachment is not a supported UTF-8 text or image file.",
        "attachment_context_limit" => {
            "The attached text does not fit the configured context. Remove the attachment, select a smaller file or increase the context."
        }
        "context_limit" => {
            "Not enough room to answer. Shorten the message or attachments, disable unused tools or choose a larger supported context."
        }
        "output_token_limit" => {
            "Output token limit reached, including reasoning. Increase the output limit or adjust reasoning."
        }
        "empty_provider_response" => "The provider completed without visible answer text.",
        "invalid_provider_response" => "The provider returned an invalid response.",
        "provider_disconnected" => "The provider disconnected before completion.",
        "unsupported_reasoning" => "The model does not support this reasoning setting.",
        "provider_error" => "The provider rejected the request.",
        "interrupted" => "The Core restarted before completion.",
        "storage_error" => "Local storage could not save the response.",
        _ => "The model turn did not complete.",
    }
}
fn generation_label(phase: &str) -> &'static str {
    match phase {
        "waiting_provider" => "Waiting for provider",
        "processing" => "Processing request",
        "reasoning" => "Reasoning",
        "awaiting_permission" => "Waiting for owner permission",
        "streaming" => "Streaming response",
        "committed" => "Completed",
        "cancelled" => "Cancelled",
        "failed" => "Failed",
        _ => "Waiting for response",
    }
}

fn safe_markdown(text: &str) -> String {
    use pulldown_cmark::{Event, Parser, Tag};
    let mut blocked = Vec::new();
    for (event, range) in Parser::new(text).into_offset_iter() {
        if matches!(
            &event,
            Event::Start(Tag::Image { .. }) | Event::Html(_) | Event::InlineHtml(_)
        ) || matches!(&event,Event::Start(Tag::Link{dest_url,..}) if !dest_url.starts_with("https://") && !dest_url.starts_with("http://"))
        {
            blocked.push(range);
        }
    }
    blocked.sort_by_key(|r| r.start);
    let mut output = String::new();
    let mut end = 0;
    for range in blocked {
        if range.start < end {
            continue;
        }
        output.push_str(&text[end..range.start]);
        output.push_str("[Content omitted]");
        end = range.end;
    }
    output.push_str(&text[end..]);
    output
}
