//! Bounded Streamable HTTP metadata discovery for explicitly configured MCP servers.
//! Executable external tools are gated on the approved OS isolation acceptance.
use futures_util::StreamExt;
use reqwest::{Client, Response, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{net::IpAddr, time::Duration};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ServerConfig {
    pub id: String,
    pub workspace_id: String,
    pub endpoint: String,
    pub tools: Vec<String>,
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ContainerConfig {
    pub id: String,
    pub workspace_id: String,
    pub image: String,
    pub entrypoint: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub tools: Vec<String>,
}
impl ContainerConfig {
    pub fn validate(&self) -> bool {
        valid_container_image(&self.image)
            && self.entrypoint.starts_with('/')
            && self.entrypoint.len() <= 256
            && !self.entrypoint.contains(['\0', '\r', '\n'])
            && self.args.len() <= 16
            && self
                .args
                .iter()
                .all(|arg| arg.len() <= 4096 && !arg.contains('\0'))
            && !self.id.is_empty()
            && self.id.len() <= 64
            && !self.workspace_id.is_empty()
            && !self.tools.is_empty()
            && self.tools.len() <= 32
            && self
                .tools
                .iter()
                .all(|tool| !tool.is_empty() && tool.len() <= 128)
    }
}
pub(crate) fn valid_container_image(image: &str) -> bool {
    let Some((repo, digest)) = image.split_once("@sha256:") else {
        return false;
    };
    !repo.is_empty()
        && !repo.starts_with('-')
        && repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._:-".contains(&b))
        && digest.len() == 64
        && digest.bytes().all(|b| b.is_ascii_hexdigit())
}
impl ServerConfig {
    pub fn validate(&self) -> bool {
        let Ok(url) = Url::parse(&self.endpoint) else {
            return false;
        };
        url.scheme() == "http"
            && url.host_str().is_some_and(|host| {
                host.trim_matches(['[', ']'])
                    .parse::<IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
            })
            && url.port().is_some()
            && url.path() != "/"
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && !self.id.is_empty()
            && self.id.len() <= 64
            && !self.workspace_id.is_empty()
            && self.tools.len() <= 32
            && self
                .tools
                .iter()
                .all(|tool| !tool.is_empty() && tool.len() <= 128)
    }
}
const VERSION: &str = "2025-11-25";
const MAX_REPLY: usize = 65536;
#[derive(Debug)]
pub struct McpError;
type Result<T> = std::result::Result<T, McpError>;
async fn body(response: Response, id: i64) -> Result<Value> {
    let response = response.error_for_status().map_err(|_| McpError)?;
    let sse = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"));
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| McpError)?;
        if bytes.len() + chunk.len() > MAX_REPLY {
            return Err(McpError);
        }
        bytes.extend_from_slice(&chunk);
        if sse {
            let text = std::str::from_utf8(&bytes).unwrap_or_default();
            let normalized = text.replace("\r\n", "\n");
            let Some((complete, _)) = normalized.rsplit_once("\n\n") else {
                continue;
            };
            for frame in complete.split("\n\n") {
                let data = frame
                    .lines()
                    .filter_map(|line| line.strip_prefix("data:"))
                    .collect::<Vec<_>>()
                    .join("\n");
                if let Ok(value) = serde_json::from_str::<Value>(&data)
                    && value["id"].as_i64() == Some(id)
                {
                    return result(value, id);
                }
            }
        }
    }
    if sse {
        return Err(McpError);
    }
    result(serde_json::from_slice(&bytes).map_err(|_| McpError)?, id)
}
fn result(value: Value, id: i64) -> Result<Value> {
    if value["jsonrpc"] != "2.0"
        || value["id"].as_i64() != Some(id)
        || !value["error"].is_null()
        || !value["result"].is_object()
    {
        return Err(McpError);
    }
    Ok(value["result"].clone())
}

pub async fn discover(config: &ServerConfig) -> Result<Value> {
    if !config.validate() {
        return Err(McpError);
    }
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| McpError)?;
    let request = || {
        client
            .post(&config.endpoint)
            .header("Accept", "application/json, text/event-stream")
    };
    let initialize=request().json(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":"xanode","version":env!("CARGO_PKG_VERSION")}}})).send().await.map_err(|_|McpError)?;
    let session = initialize.headers().get("mcp-session-id").cloned();
    if session.as_ref().is_some_and(|s| s.as_bytes().len() > 256) {
        return Err(McpError);
    }
    let info = body(initialize, 1).await?;
    if info["protocolVersion"] != VERSION || !info["capabilities"]["tools"].is_object() {
        return Err(McpError);
    }
    let established = || {
        let mut request = request().header("MCP-Protocol-Version", VERSION);
        if let Some(session) = &session {
            request = request.header("Mcp-Session-Id", session);
        }
        request
    };
    established()
        .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .send()
        .await
        .map_err(|_| McpError)?
        .error_for_status()
        .map_err(|_| McpError)?;
    let listed = body(
        established()
            .json(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}))
            .send()
            .await
            .map_err(|_| McpError)?,
        2,
    )
    .await?;
    let tools = listed["tools"].as_array().ok_or(McpError)?;
    if tools.len() > 128 {
        return Err(McpError);
    }
    let mut allowed = Vec::new();
    for tool in tools {
        if let Some(name) = tool["name"].as_str()
            && config.tools.iter().any(|t| t == name)
            && tool["inputSchema"].is_object()
        {
            allowed.push(json!({"name":name,"description":tool["description"].as_str().unwrap_or_default().chars().take(512).collect::<String>(),"inputSchema":tool["inputSchema"]}));
        }
    }
    if let Some(session) = session {
        let _ = client
            .delete(&config.endpoint)
            .header("MCP-Protocol-Version", VERSION)
            .header("Mcp-Session-Id", session)
            .send()
            .await;
    }
    Ok(json!({"server":config.id,"tools":allowed,"execution":"disabled_pending_isolation"}))
}
