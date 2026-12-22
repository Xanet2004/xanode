use crate::store::Message;
use async_trait::async_trait;
use futures_util::{Stream, StreamExt};
use reqwest::{Client, Response, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, net::IpAddr, pin::Pin, time::Duration};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mock,
    Strata,
    Ollama,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Reasoning {
    Enabled(bool),
    Level(String),
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub label: String,
    pub kind: Kind,
    pub model: String,
    #[serde(default)]
    pub endpoint: String,
    pub context_tokens: usize,
    pub max_output_tokens: usize,
    #[serde(default)]
    pub api_key_env: Option<String>,
    #[serde(default)]
    pub worker_id: Option<String>,
    #[serde(default)]
    pub worker_profile: Option<String>,
    #[serde(default)]
    pub reasoning: Option<Reasoning>,
    #[serde(default)]
    pub show_reasoning: bool,
    /// Explicit local Strata configuration when the engine omits capability metadata.
    #[serde(default)]
    pub vision_enabled: bool,
}

impl Profile {
    pub fn mock() -> Self {
        Self {
            id: "mock".into(),
            label: "Deterministic mock (no model)".into(),
            kind: Kind::Mock,
            model: "fixture".into(),
            endpoint: String::new(),
            context_tokens: 4096,
            max_output_tokens: 256,
            api_key_env: None,
            worker_id: None,
            worker_profile: None,
            reasoning: None,
            show_reasoning: false,
            vision_enabled: false,
        }
    }

    fn url(&self, path: &str) -> Result<Url, ProviderError> {
        let mut url = Url::parse(&self.endpoint).map_err(|_| ProviderError::InvalidProfile)?;
        let host = url
            .host_str()
            .ok_or(ProviderError::InvalidProfile)?
            .trim_matches(['[', ']']);
        if host == "localhost" {
            url.set_host(Some("127.0.0.1"))
                .map_err(|_| ProviderError::InvalidProfile)?;
        } else if !host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
            return Err(ProviderError::InvalidProfile);
        }
        if url.scheme() != "http"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(ProviderError::InvalidProfile);
        }
        let base = url.path().trim_end_matches('/').to_owned();
        url.set_path(&format!("{base}/{path}"));
        Ok(url)
    }
}

pub fn validate_profiles(profiles: &[Profile]) -> Result<(), ProviderError> {
    if profiles.is_empty() || profiles.len() > 128 {
        return Err(ProviderError::InvalidProfile);
    }
    let mut ids = HashSet::new();
    for p in profiles {
        if p.id.is_empty()
            || p.id.len() > 80
            || !p
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || !ids.insert(&p.id)
            || p.label.trim().is_empty()
            || p.label.len() > 200
            || p.model.trim().is_empty()
            || p.model.len() > 200
            || p.context_tokens < 512
            || p.context_tokens > 262144
            || p.max_output_tokens == 0
            || p.max_output_tokens.saturating_add(96) >= p.context_tokens
            || p.model.to_ascii_lowercase().contains(":cloud")
            || p.model.to_ascii_lowercase().ends_with("-cloud")
            || (p.vision_enabled && (p.kind != Kind::Strata || p.worker_id.is_some()))
            || p.reasoning.as_ref().is_some_and(|r| p.kind!=Kind::Ollama || matches!(r,Reasoning::Level(level) if level.is_empty()||level.len()>32||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')))
            || p.api_key_env.as_ref().is_some_and(|s| {
                s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        {
            return Err(ProviderError::InvalidProfile);
        }
        if let Some(worker) = &p.worker_id {
            if uuid::Uuid::parse_str(worker).is_err()
                || p.worker_profile
                    .as_ref()
                    .is_none_or(|id| id.is_empty() || id.len() > 80)
                || !p.endpoint.is_empty()
                || p.api_key_env.is_some()
            {
                return Err(ProviderError::InvalidProfile);
            }
        } else if p.worker_profile.is_some() {
            return Err(ProviderError::InvalidProfile);
        } else if p.kind != Kind::Mock {
            p.url("")?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderError {
    Offline,
    Timeout,
    MissingModel,
    InvalidProfile,
    ContextLimit,
    InvalidResponse,
    EmptyResponse,
    OutputLimit,
    Disconnected,
    Rejected,
    VisionUnavailable,
}
impl ProviderError {
    pub fn from_code(code: &str) -> Self {
        match code {
            "provider_offline" => Self::Offline,
            "provider_timeout" => Self::Timeout,
            "model_unavailable" => Self::MissingModel,
            "invalid_profile" => Self::InvalidProfile,
            "context_limit" => Self::ContextLimit,
            "invalid_provider_response" => Self::InvalidResponse,
            "empty_provider_response" => Self::EmptyResponse,
            "output_token_limit" => Self::OutputLimit,
            "provider_disconnected" => Self::Disconnected,
            "vision_unavailable" => Self::VisionUnavailable,
            _ => Self::Rejected,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Self::Offline => "provider_offline",
            Self::Timeout => "provider_timeout",
            Self::MissingModel => "model_unavailable",
            Self::InvalidProfile => "invalid_profile",
            Self::ContextLimit => "context_limit",
            Self::InvalidResponse => "invalid_provider_response",
            Self::EmptyResponse => "empty_provider_response",
            Self::OutputLimit => "output_token_limit",
            Self::Disconnected => "provider_disconnected",
            Self::Rejected => "provider_error",
            Self::VisionUnavailable => "vision_unavailable",
        }
    }
    pub fn message(self) -> &'static str {
        match self {
            Self::Offline => "The local provider is unavailable.",
            Self::Timeout => "The local provider timed out.",
            Self::MissingModel => "The configured model is not available locally.",
            Self::InvalidProfile => "The model profile is invalid or missing credentials.",
            Self::ContextLimit => "The model context limit was exceeded.",
            Self::InvalidResponse => "The provider returned an invalid or incomplete response.",
            Self::EmptyResponse => "The provider completed without visible answer text.",
            Self::OutputLimit => {
                "The model reached its output token limit, which includes reasoning tokens. Increase the output limit or adjust reasoning."
            }
            Self::Disconnected => "The provider disconnected before completing the response.",
            Self::Rejected => "The provider rejected the request.",
            Self::VisionUnavailable => {
                "The selected model cannot accept images. Select a verified vision model or configure a local vision delegate."
            }
        }
    }
}
fn network(e: reqwest::Error) -> ProviderError {
    if e.is_timeout() {
        ProviderError::Timeout
    } else {
        ProviderError::Offline
    }
}
fn stream_network(e: reqwest::Error) -> ProviderError {
    if e.is_timeout() {
        ProviderError::Timeout
    } else {
        ProviderError::Disconnected
    }
}
fn provider_error(text: &str) -> ProviderError {
    let lower = text.to_ascii_lowercase();
    if (lower.contains("vision") || lower.contains("image"))
        && (lower.contains("unsupported")
            || lower.contains("not support")
            || lower.contains("disabled")
            || lower.contains("unavailable"))
    {
        ProviderError::VisionUnavailable
    } else if lower.contains("context")
        && (lower.contains("limit")
            || lower.contains("length")
            || lower.contains("exceed")
            || lower.contains("window"))
    {
        ProviderError::ContextLimit
    } else {
        ProviderError::Rejected
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capabilities {
    pub available: bool,
    pub streaming: Option<bool>,
    pub tools: Option<bool>,
    pub vision: Option<bool>,
    pub reasoning: Option<bool>,
    #[serde(default)]
    pub reasoning_options: Vec<Reasoning>,
    pub structured_output: Option<bool>,
    pub context_tokens: usize,
    #[serde(default)]
    pub max_output_tokens: Option<usize>,
    #[serde(default)]
    pub image_token_grid: Option<u32>,
}

impl Capabilities {
    pub fn unknown(p: &Profile) -> Self {
        Self {
            available: true,
            streaming: None,
            tools: None,
            vision: None,
            reasoning: None,
            reasoning_options: Vec::new(),
            structured_output: None,
            context_tokens: p.context_tokens,
            max_output_tokens: Some(p.max_output_tokens),
            image_token_grid: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    pub model: String,
    pub kind: Kind,
    pub capabilities: Capabilities,
    pub error: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GenerationEvent {
    Text(String),
    Reasoning,
    ReasoningText(String),
    ToolCalls(Vec<crate::tools::ToolCall>),
    Usage(TokenUsage),
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub prompt_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub response_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_context_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_output_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserved_image_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_reason: Option<String>,
}
pub type TextStream = Pin<Box<dyn Stream<Item = Result<GenerationEvent, ProviderError>> + Send>>;

#[async_trait]
pub trait Provider: Send + Sync {
    async fn probe(&self, p: &Profile) -> Result<Capabilities, ProviderError>;
    async fn stream(&self, p: &Profile, context: &[Message]) -> Result<TextStream, ProviderError>;
    async fn stream_with_tools(
        &self,
        p: &Profile,
        context: &[Message],
        definitions: &[Value],
        exchanges: &[crate::tools::ToolExchange],
    ) -> Result<TextStream, ProviderError> {
        if !definitions.is_empty() || !exchanges.is_empty() {
            return Err(ProviderError::InvalidProfile);
        }
        self.stream(p, context).await
    }
    async fn stream_with_images(
        &self,
        p: &Profile,
        context: &[Message],
        message_id: &str,
        images: &[String],
    ) -> Result<TextStream, ProviderError> {
        let _ = message_id;
        if !images.is_empty() {
            return Err(ProviderError::VisionUnavailable);
        }
        self.stream(p, context).await
    }
}

pub struct MockProvider;
#[async_trait]
impl Provider for MockProvider {
    async fn probe(&self, p: &Profile) -> Result<Capabilities, ProviderError> {
        Ok(Capabilities {
            available: true,
            streaming: Some(true),
            tools: Some(false),
            vision: Some(false),
            reasoning: Some(false),
            reasoning_options: Vec::new(),
            structured_output: Some(false),
            context_tokens: p.context_tokens,
            max_output_tokens: Some(p.max_output_tokens),
            image_token_grid: None,
        })
    }
    async fn stream(&self, _: &Profile, _: &[Message]) -> Result<TextStream, ProviderError> {
        Ok(Box::pin(async_stream::stream! {
            for chunk in ["This ","is ","a ","deterministic ","local ","mock ","response."]{
                tokio::time::sleep(Duration::from_millis(40)).await;
                yield Ok(GenerationEvent::Text(chunk.to_owned()));
            }
        }))
    }
}

pub struct HttpProvider {
    client: Client,
    kind: Kind,
}
impl HttpProvider {
    pub fn new(kind: Kind) -> Result<Self, ProviderError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .read_timeout(Duration::from_secs(120))
            .timeout(Duration::from_secs(600))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(network)?;
        Ok(Self { client, kind })
    }
    fn request(
        &self,
        p: &Profile,
        method: reqwest::Method,
        path: &str,
    ) -> Result<reqwest::RequestBuilder, ProviderError> {
        let mut r = self.client.request(method, p.url(path)?);
        if let Some(name) = &p.api_key_env {
            let key = std::env::var(name).map_err(|_| ProviderError::InvalidProfile)?;
            if key.is_empty() {
                return Err(ProviderError::InvalidProfile);
            }
            r = r.bearer_auth(key);
        }
        Ok(r)
    }
    async fn metadata(&self, req: reqwest::RequestBuilder) -> Result<Value, ProviderError> {
        tokio::time::timeout(Duration::from_secs(5), async {
            let response = checked(req.send().await.map_err(network)?).await?;
            let bytes = bounded_body(response, 2 * 1024 * 1024).await?;
            serde_json::from_slice(&bytes).map_err(|_| ProviderError::InvalidResponse)
        })
        .await
        .map_err(|_| ProviderError::Timeout)?
    }
}

async fn bounded_body(response: Response, limit: usize) -> Result<Vec<u8>, ProviderError> {
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(network)?;
        if bytes.len() + chunk.len() > limit {
            return Err(ProviderError::InvalidResponse);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
async fn checked(response: Response) -> Result<Response, ProviderError> {
    if response.status().is_success() {
        return Ok(response);
    }
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(ProviderError::MissingModel);
    }
    let bytes = bounded_body(response, 16384).await.unwrap_or_default();
    Err(provider_error(&String::from_utf8_lossy(&bytes)))
}

#[async_trait]
impl Provider for HttpProvider {
    async fn probe(&self, p: &Profile) -> Result<Capabilities, ProviderError> {
        let mut caps = Capabilities::unknown(p);
        match self.kind {
            Kind::Strata => {
                let info = self
                    .metadata(self.request(p, reqwest::Method::GET, "models")?)
                    .await?;
                let model = info["data"]
                    .as_array()
                    .ok_or(ProviderError::InvalidResponse)?
                    .iter()
                    .find(|m| m["id"].as_str() == Some(p.model.as_str()))
                    .ok_or(ProviderError::MissingModel)?;
                let context = model["context_length"]
                    .as_u64()
                    .or_else(|| model["context_window"].as_u64());
                if let Some(context) = context
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n > 0)
                {
                    caps.context_tokens = caps.context_tokens.min(context);
                }
                // OpenAI-compatible model listing does not standardize these capabilities.
                if let Some(output) = model["max_output_tokens"]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n > 0)
                {
                    caps.max_output_tokens = Some(p.max_output_tokens.min(output));
                }
                caps.streaming = model["supports_streaming"].as_bool();
                caps.tools = model["supports_tools"].as_bool();
                caps.vision = model["supports_vision"]
                    .as_bool()
                    .or_else(|| model["vision"].as_bool())
                    .or(p.vision_enabled.then_some(true));
                caps.reasoning = model["supports_reasoning"].as_bool();
                caps.structured_output = model["supports_structured_output"].as_bool();
            }
            Kind::Ollama => {
                let tags = self
                    .metadata(self.request(p, reqwest::Method::GET, "api/tags")?)
                    .await?;
                let models = tags["models"]
                    .as_array()
                    .ok_or(ProviderError::InvalidResponse)?;
                let present = models.iter().any(|m| {
                    ["name", "model"]
                        .iter()
                        .filter_map(|k| m[*k].as_str())
                        .any(|name| {
                            name == p.model
                                || (!p.model.contains(':') && name == format!("{}:latest", p.model))
                        })
                });
                if !present {
                    return Err(ProviderError::MissingModel);
                }
                let info = self
                    .metadata(
                        self.request(p, reqwest::Method::POST, "api/show")?
                            .json(&json!({"model":p.model})),
                    )
                    .await?;
                if ["remote_host", "remote_model"]
                    .iter()
                    .any(|k| info[*k].as_str().is_some_and(|s| !s.is_empty()))
                {
                    return Err(ProviderError::MissingModel);
                }
                if let Some(values) = info["capabilities"].as_array() {
                    let has = |name: &str| values.iter().any(|x| x.as_str() == Some(name));
                    caps.streaming = Some(has("completion"));
                    caps.tools = Some(has("tools"));
                    caps.vision = Some(has("vision"));
                    caps.reasoning = Some(has("thinking"));
                }
                if let Some(values) = info["thinking"]["values"].as_array() {
                    caps.reasoning_options = values
                        .iter()
                        .filter_map(|value| serde_json::from_value(value.clone()).ok())
                        .collect();
                    caps.reasoning = Some(
                        caps.reasoning_options
                            .iter()
                            .any(|value| *value != Reasoning::Enabled(false)),
                    );
                } else if caps.reasoning == Some(true) {
                    caps.reasoning_options =
                        vec![Reasoning::Enabled(false), Reasoning::Enabled(true)];
                }
                if let Some(info) = info["model_info"].as_object() {
                    // Encoder metadata is not the language model's context window.
                    let patch = info
                        .iter()
                        .find(|(k, _)| k.ends_with(".vision.patch_size"))
                        .and_then(|(_, v)| v.as_u64());
                    let merge = info
                        .iter()
                        .find(|(k, _)| k.ends_with(".vision.spatial_merge_size"))
                        .and_then(|(_, v)| v.as_u64());
                    caps.image_token_grid = patch
                        .zip(merge)
                        .and_then(|(p, m)| p.checked_mul(m))
                        .and_then(|g| u32::try_from(g).ok())
                        .filter(|g| *g > 0);
                    let context = info
                        .iter()
                        .filter(|(k, _)| k.ends_with(".context_length") && !k.contains(".vision."))
                        .filter_map(|(_, v)| v.as_u64())
                        .min();
                    if let Some(context) = context
                        .and_then(|n| usize::try_from(n).ok())
                        .filter(|n| *n > 0)
                    {
                        caps.context_tokens = caps.context_tokens.min(context);
                    }
                }
            }
            Kind::Mock => return Err(ProviderError::InvalidProfile),
        }
        Ok(caps)
    }
    async fn stream(&self, p: &Profile, context: &[Message]) -> Result<TextStream, ProviderError> {
        self.stream_with_images(p, context, "", &[]).await
    }
    async fn stream_with_images(
        &self,
        p: &Profile,
        context: &[Message],
        message_id: &str,
        images: &[String],
    ) -> Result<TextStream, ProviderError> {
        self.stream_request(p, context, message_id, images, &[], &[])
            .await
    }
    async fn stream_with_tools(
        &self,
        p: &Profile,
        context: &[Message],
        definitions: &[Value],
        exchanges: &[crate::tools::ToolExchange],
    ) -> Result<TextStream, ProviderError> {
        self.stream_request(p, context, "", &[], definitions, exchanges)
            .await
    }
}
impl HttpProvider {
    async fn stream_request(
        &self,
        p: &Profile,
        context: &[Message],
        message_id: &str,
        images: &[String],
        definitions: &[Value],
        exchanges: &[crate::tools::ToolExchange],
    ) -> Result<TextStream, ProviderError> {
        let mut matched = false;
        let mut messages: Vec<_> = context
            .iter()
            .map(|m| {
                if m.id!=message_id || images.is_empty() || m.role!="user" {return json!({"role":m.role,"content":m.text});}
                matched=true;
                let text=if m.text.trim().is_empty(){"Describe the attached image(s)."}else{&m.text};
                match self.kind {
                    Kind::Ollama=>json!({"role":"user","content":text,"images":images}),
                    Kind::Strata=>{
                        let mut parts=vec![json!({"type":"text","text":text})];
                        parts.extend(images.iter().map(|image|json!({"type":"image_url","image_url":{"url":format!("data:image/png;base64,{image}")}})));
                        json!({"role":"user","content":parts})
                    }
                    Kind::Mock=>json!({"role":"user","content":text}),
                }
            })
            .collect();
        for exchange in exchanges {
            let calls:Vec<_>=exchange.calls.iter().map(|call|match self.kind{
                Kind::Ollama=>json!({"function":{"name":call.name,"arguments":call.arguments}}),
                _=>json!({"id":call.id,"type":"function","function":{"name":call.name,"arguments":call.arguments.to_string()}}),
            }).collect();
            messages.push(json!({"role":"assistant","content":exchange.text,"tool_calls":calls}));
            for (call, result) in exchange.calls.iter().zip(&exchange.results) {
                messages.push(match self.kind {
                    Kind::Ollama => {
                        json!({"role":"tool","tool_name":call.name,"content":result.to_string()})
                    }
                    _ => json!({"role":"tool","tool_call_id":call.id,"content":result.to_string()}),
                });
            }
        }
        if !images.is_empty() && !matched {
            return Err(ProviderError::ContextLimit);
        }
        let (path, mut body) = match self.kind {
            Kind::Strata => (
                "chat/completions",
                json!({"model":p.model,"messages":messages,"stream":true,"max_tokens":p.max_output_tokens,"stream_options":{"include_usage":true}}),
            ),
            Kind::Ollama => (
                "api/chat",
                json!({"model":p.model,"messages":messages,"stream":true,"options":{"num_ctx":p.context_tokens,"num_predict":p.max_output_tokens}}),
            ),
            Kind::Mock => return Err(ProviderError::InvalidProfile),
        };
        if !definitions.is_empty() {
            body["tools"] = json!(definitions);
            if self.kind == Kind::Ollama {
                body["truncate"] = json!(false);
            }
        }
        if self.kind == Kind::Ollama
            && let Some(reasoning) = &p.reasoning
        {
            body["think"] = json!(reasoning);
        }
        if self.kind == Kind::Ollama && !images.is_empty() {
            body["keep_alive"] = json!(0);
            body["truncate"] = json!(false);
        }
        let response = checked(
            self.request(p, reqwest::Method::POST, path)?
                .json(&body)
                .send()
                .await
                .map_err(network)?,
        )
        .await?;
        let kind = self.kind;
        let context_limit = p.context_tokens as u64;
        let output_limit = p.max_output_tokens as u64;
        let allow_tools = !definitions.is_empty();
        let display_reasoning = p.show_reasoning;
        Ok(Box::pin(async_stream::try_stream! {
            let mut chunks=response.bytes_stream();
            let mut decoder=Decoder::new(kind);
            let mut terminal=false;
            let mut limited=false;
            let mut usage=None;
            let mut reason=None;
            let mut calls=ToolAccumulator::default();
            while let Some(chunk)=chunks.next().await{
                let chunk=chunk.map_err(stream_network)?;
                for event in decoder.push(&chunk)?{
                    if event.reasoning{yield GenerationEvent::Reasoning;}
                    if display_reasoning && let Some(text)=event.reasoning_text{yield GenerationEvent::ReasoningText(text);}
                    calls.add(kind,event.tools,allow_tools)?;
                    if let Some(text)=event.text{yield GenerationEvent::Text(text);}
                    if event.completion_reason.is_some(){reason=event.completion_reason;}
                    if let Some(mut value)=event.usage{value.completion_reason=reason.clone();usage=Some(value.clone());yield GenerationEvent::Usage(value);}
                    limited |= event.limited;
                    terminal |= event.done;
                    if event.end{
                        if let Some(reason)=reason.clone()&&usage.as_ref().is_none_or(|u|u.completion_reason.is_none()){let mut value=usage.clone().unwrap_or_default();value.completion_reason=Some(reason);usage=Some(value.clone());yield GenerationEvent::Usage(value);}
                        if limited{Err(classify_length_limit(usage.as_ref(),context_limit,output_limit))?;}
                        if let Some(calls)=calls.finish()?{yield GenerationEvent::ToolCalls(calls);}
                        return;
                    }
                }
            }
            for event in decoder.finish()?{
                if event.reasoning{yield GenerationEvent::Reasoning;}
                if display_reasoning && let Some(text)=event.reasoning_text{yield GenerationEvent::ReasoningText(text);}
                calls.add(kind,event.tools,allow_tools)?;
                if let Some(text)=event.text{yield GenerationEvent::Text(text);}
                if event.completion_reason.is_some(){reason=event.completion_reason;}
                if let Some(mut value)=event.usage{value.completion_reason=reason.clone();usage=Some(value.clone());yield GenerationEvent::Usage(value);}
                limited |= event.limited;
                terminal |= event.done;
                if event.end{
                    if let Some(reason)=reason.clone()&&usage.as_ref().is_none_or(|u|u.completion_reason.is_none()){let mut value=usage.clone().unwrap_or_default();value.completion_reason=Some(reason);usage=Some(value.clone());yield GenerationEvent::Usage(value);}
                    if limited{Err(classify_length_limit(usage.as_ref(),context_limit,output_limit))?;}
                    if let Some(calls)=calls.finish()?{yield GenerationEvent::ToolCalls(calls);}
                    return;
                }
            }
            if let Some(reason)=reason&&usage.as_ref().is_none_or(|u|u.completion_reason.is_none()){let mut value=usage.clone().unwrap_or_default();value.completion_reason=Some(reason);usage=Some(value.clone());yield GenerationEvent::Usage(value);}
            if limited{Err(classify_length_limit(usage.as_ref(),context_limit,output_limit))?;}
            if terminal{if let Some(calls)=calls.finish()?{yield GenerationEvent::ToolCalls(calls);}return;}
            Err(ProviderError::Disconnected)?;
        }))
    }
}

fn classify_length_limit(usage: Option<&TokenUsage>, context: u64, output: u64) -> ProviderError {
    if let Some((prompt, generated)) = usage.and_then(|u| u.prompt_tokens.zip(u.output_tokens))
        && generated < output
        && prompt.saturating_add(generated) >= context
    {
        return ProviderError::ContextLimit;
    }
    ProviderError::OutputLimit
}

#[test]
fn distinguishes_context_and_generation_limits() {
    let usage = TokenUsage {
        prompt_tokens: Some(9000),
        output_tokens: Some(1240),
        ..Default::default()
    };
    assert_eq!(
        classify_length_limit(Some(&usage), 10240, 8192),
        ProviderError::ContextLimit
    );
    assert_eq!(
        classify_length_limit(Some(&usage), 10240, 1240),
        ProviderError::OutputLimit
    );
}

struct Event {
    text: Option<String>,
    done: bool,
    reasoning: bool,
    reasoning_text: Option<String>,
    tools: Value,
    limited: bool,
    end: bool,
    usage: Option<TokenUsage>,
    completion_reason: Option<String>,
}
fn completion_reason(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|reason| {
            !reason.is_empty()
                && reason.len() <= 32
                && reason
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
        .map(str::to_owned)
}
#[derive(Default)]
struct ToolAccumulator {
    calls: std::collections::BTreeMap<usize, (String, String, String)>,
}
impl ToolAccumulator {
    fn add(&mut self, kind: Kind, value: Value, allowed: bool) -> Result<(), ProviderError> {
        if value.is_null() {
            return Ok(());
        }
        let calls = value.as_array().ok_or(ProviderError::InvalidResponse)?;
        if !allowed && !calls.is_empty() {
            return Err(ProviderError::InvalidResponse);
        }
        for call in calls {
            let index = if kind == Kind::Ollama {
                self.calls.len()
            } else {
                call["index"]
                    .as_u64()
                    .ok_or(ProviderError::InvalidResponse)? as usize
            };
            if index >= 8 {
                return Err(ProviderError::InvalidResponse);
            }
            let entry = self.calls.entry(index).or_default();
            if let Some(id) = call["id"].as_str() {
                entry.0.push_str(id);
            }
            if let Some(name) = call["function"]["name"].as_str() {
                entry.1.push_str(name);
            }
            let args = &call["function"]["arguments"];
            if kind == Kind::Ollama && args.is_object() {
                entry.2.push_str(&args.to_string());
            } else if let Some(args) = args.as_str() {
                entry.2.push_str(args);
            } else if !args.is_null() {
                return Err(ProviderError::InvalidResponse);
            }
            if entry.0.len() > 128 || entry.1.len() > 64 || entry.2.len() > 32768 {
                return Err(ProviderError::InvalidResponse);
            }
        }
        Ok(())
    }
    fn finish(&mut self) -> Result<Option<Vec<crate::tools::ToolCall>>, ProviderError> {
        if self.calls.is_empty() {
            return Ok(None);
        }
        let mut result = Vec::new();
        for (index, (id, name, args)) in std::mem::take(&mut self.calls) {
            let arguments =
                serde_json::from_str::<Value>(&args).map_err(|_| ProviderError::InvalidResponse)?;
            if name.is_empty() || !arguments.is_object() {
                return Err(ProviderError::InvalidResponse);
            }
            let id = if id.is_empty() {
                format!("call_{index}")
            } else {
                id
            };
            result.push(crate::tools::ToolCall {
                id,
                name,
                arguments,
            });
        }
        Ok(Some(result))
    }
}
struct Decoder {
    kind: Kind,
    buffer: Vec<u8>,
    data: Vec<String>,
}
impl Decoder {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            buffer: Vec::new(),
            data: Vec::new(),
        }
    }
    fn push(&mut self, chunk: &[u8]) -> Result<Vec<Event>, ProviderError> {
        self.buffer.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(n) = self.buffer.iter().position(|b| *b == b'\n') {
            if n > 262144 {
                return Err(ProviderError::InvalidResponse);
            }
            let line: Vec<_> = self.buffer.drain(..=n).collect();
            let line = std::str::from_utf8(&line[..n])
                .map_err(|_| ProviderError::InvalidResponse)?
                .trim_end_matches('\r');
            if self.kind == Kind::Strata {
                if line.is_empty() {
                    if !self.data.is_empty() {
                        let raw = std::mem::take(&mut self.data).join("\n");
                        out.push(decode(self.kind, &raw)?);
                    }
                } else if let Some(data) = line.strip_prefix("data:") {
                    self.data
                        .push(data.strip_prefix(' ').unwrap_or(data).to_owned());
                    if self.data.iter().map(String::len).sum::<usize>() > 262144 {
                        return Err(ProviderError::InvalidResponse);
                    }
                }
            } else if !line.trim().is_empty() {
                out.push(decode(self.kind, line)?);
            }
        }
        if self.buffer.len() > 262144 {
            return Err(ProviderError::InvalidResponse);
        }
        Ok(out)
    }
    fn finish(&mut self) -> Result<Vec<Event>, ProviderError> {
        self.push(b"\n\n")
    }
}
fn decode(kind: Kind, raw: &str) -> Result<Event, ProviderError> {
    if kind == Kind::Strata && raw == "[DONE]" {
        return Ok(Event {
            text: None,
            done: true,
            reasoning: false,
            reasoning_text: None,
            tools: Value::Null,
            limited: false,
            end: true,
            usage: None,
            completion_reason: None,
        });
    }
    let value: Value = serde_json::from_str(raw).map_err(|_| ProviderError::InvalidResponse)?;
    if let Some(error) = value.get("error") {
        return Err(provider_error(&error.to_string()));
    }
    if kind == Kind::Ollama {
        let done = value["done"]
            .as_bool()
            .ok_or(ProviderError::InvalidResponse)?;
        let text = value["message"]["content"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if !done && !value["message"].is_object() {
            return Err(ProviderError::InvalidResponse);
        }
        if ["content", "thinking"]
            .iter()
            .any(|key| !value["message"][key].is_null() && !value["message"][key].is_string())
        {
            return Err(ProviderError::InvalidResponse);
        }
        let reasoning = value["message"]["thinking"]
            .as_str()
            .is_some_and(|s| !s.is_empty());
        Ok(Event {
            text,
            done,
            reasoning,
            reasoning_text: value["message"]["thinking"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            tools: value["message"]["tool_calls"].clone(),
            limited: done && value["done_reason"].as_str() == Some("length"),
            end: done,
            completion_reason: completion_reason(&value["done_reason"]),
            usage: done
                .then(|| TokenUsage {
                    prompt_tokens: value["prompt_eval_count"].as_u64(),
                    output_tokens: value["eval_count"].as_u64(),
                    ..Default::default()
                })
                .filter(|u| u.prompt_tokens.is_some() || u.output_tokens.is_some()),
        })
    } else {
        let usage = value["usage"].as_object().map(|_| {
            let output_tokens = value["usage"]["completion_tokens"].as_u64();
            let reasoning_tokens =
                value["usage"]["completion_tokens_details"]["reasoning_tokens"].as_u64();
            TokenUsage {
                prompt_tokens: value["usage"]["prompt_tokens"].as_u64(),
                output_tokens,
                reasoning_tokens,
                response_tokens: output_tokens
                    .zip(reasoning_tokens)
                    .and_then(|(total, reasoning)| total.checked_sub(reasoning)),
                ..Default::default()
            }
        });
        let choices = value["choices"]
            .as_array()
            .ok_or(ProviderError::InvalidResponse)?;
        let Some(choice) = choices.first() else {
            return Ok(Event {
                text: None,
                done: false,
                reasoning: false,
                reasoning_text: None,
                tools: Value::Null,
                limited: false,
                end: false,
                usage,
                completion_reason: None,
            });
        };
        let text = choice["delta"]["content"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let done = choice["finish_reason"].as_str().is_some();
        let reasoning = choice["delta"]["reasoning_content"]
            .as_str()
            .is_some_and(|s| !s.is_empty());
        Ok(Event {
            text,
            done,
            reasoning,
            reasoning_text: choice["delta"]["reasoning_content"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            tools: choice["delta"]["tool_calls"].clone(),
            limited: choice["finish_reason"].as_str() == Some("length"),
            end: false,
            usage,
            completion_reason: completion_reason(&choice["finish_reason"]),
        })
    }
}

pub struct Providers {
    mock: MockProvider,
    strata: HttpProvider,
    ollama: HttpProvider,
}
impl Providers {
    pub fn new() -> Result<Self, ProviderError> {
        Ok(Self {
            mock: MockProvider,
            strata: HttpProvider::new(Kind::Strata)?,
            ollama: HttpProvider::new(Kind::Ollama)?,
        })
    }
    pub fn get(&self, kind: Kind) -> &dyn Provider {
        match kind {
            Kind::Mock => &self.mock,
            Kind::Strata => &self.strata,
            Kind::Ollama => &self.ollama,
        }
    }
    pub async fn discover(
        &self,
        kind: Kind,
        endpoint: &str,
    ) -> Result<Vec<Profile>, ProviderError> {
        let provider = match kind {
            Kind::Ollama => &self.ollama,
            Kind::Strata => &self.strata,
            Kind::Mock => return Err(ProviderError::InvalidProfile),
        };
        let template = crate::catalog::discovered_profile(kind, endpoint, "discovery");
        validate_profiles(std::slice::from_ref(&template))?;
        let (path, key) = if kind == Kind::Ollama {
            ("api/tags", "models")
        } else {
            ("models", "data")
        };
        let data = provider
            .metadata(provider.request(&template, reqwest::Method::GET, path)?)
            .await?;
        let models = data[key].as_array().ok_or(ProviderError::InvalidResponse)?;
        let mut profiles = Vec::new();
        for model in models.iter().take(128) {
            if ["remote_host", "remote_model"]
                .iter()
                .any(|key| model[*key].as_str().is_some_and(|s| !s.is_empty()))
            {
                continue;
            }
            let name = if kind == Kind::Ollama {
                model["name"].as_str().or_else(|| model["model"].as_str())
            } else {
                model["id"].as_str()
            };
            if let Some(name) = name {
                let p = crate::catalog::discovered_profile(kind, endpoint, name);
                if validate_profiles(std::slice::from_ref(&p)).is_ok() {
                    profiles.push(p);
                }
            }
        }
        Ok(profiles)
    }
    pub async fn info(&self, p: &Profile) -> ModelInfo {
        let (capabilities, error) = match self.get(p.kind).probe(p).await {
            Ok(c) => (c, None),
            Err(e) => {
                let mut c = Capabilities::unknown(p);
                c.available = false;
                (c, Some(e.code().to_owned()))
            }
        };
        ModelInfo {
            id: p.id.clone(),
            label: p.label.clone(),
            model: p.model.clone(),
            kind: p.kind,
            capabilities,
            error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_sse_and_ndjson() {
        let mut s = Decoder::new(Kind::Strata);
        assert!(
            s.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"hel")
                .unwrap()
                .is_empty()
        );
        let events = s
            .push(b"lo\"},\"finish_reason\":null}]}\r\n\r\ndata: [DONE]\n\n")
            .unwrap();
        assert_eq!(events[0].text.as_deref(), Some("hello"));
        assert!(events[1].done);
        let mut o = Decoder::new(Kind::Ollama);
        let events = o
            .push(b"{\"message\":{\"content\":\"hello\"},\"done\":false}\n{\"done\":true}\n")
            .unwrap();
        assert_eq!(events[0].text.as_deref(), Some("hello"));
        assert!(events[1].done);
        assert!(matches!(
            decode(Kind::Ollama, "{\"error\":\"context length exceeded\"}"),
            Err(ProviderError::ContextLimit)
        ));
    }
    #[test]
    fn ollama_reasoning_and_terminal_reasons_are_distinct() {
        let thought = decode(
            Kind::Ollama,
            r#"{"message":{"thinking":"private chain","content":""},"done":false}"#,
        )
        .unwrap();
        assert!(thought.reasoning);
        assert!(thought.text.is_none());
        assert!(!thought.done);
        let limit = decode(
            Kind::Ollama,
            r#"{"message":{"content":""},"done":true,"done_reason":"length","eval_count":64}"#,
        )
        .unwrap();
        assert!(limit.done && limit.limited);
        let answer = decode(
            Kind::Ollama,
            r#"{"message":{"thinking":"","content":"answer"},"done":true,"done_reason":"stop"}"#,
        )
        .unwrap();
        assert_eq!(answer.text.as_deref(), Some("answer"));
        assert!(!answer.limited);
        assert!(matches!(
            decode(Kind::Ollama, r#"{"message":{"content":7},"done":false}"#),
            Err(ProviderError::InvalidResponse)
        ));
    }
    #[test]
    fn validates_local_profile() {
        let mut p = Profile::mock();
        p.kind = Kind::Strata;
        p.endpoint = "http://127.0.0.1:1234/v1".into();
        assert!(validate_profiles(&[p.clone()]).is_ok());
        p.endpoint = "https://example.com/v1".into();
        assert!(validate_profiles(&[p]).is_err());
    }
}
