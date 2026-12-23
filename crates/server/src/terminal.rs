//! Optional isolated, input-only terminal adapter. No host files, sockets or credentials are mounted.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
};
use tokio_util::sync::CancellationToken;
use xanode_core::{
    config::TerminalConfig,
    device_files::{DeviceFiles, ProjectSnapshot},
    project::ProjectRunPreview,
    store::Store,
};

const IMAGE: &str =
    "busybox@sha256:ab3c17bffe320906cb217e1ef8d840a2c188a4a133b53216f6f10acb6360981d";
const MAX_OUTPUT: usize = 8192;
#[cfg(windows)]
const ENGINE: &str = "npipe:////./pipe/dockerDesktopLinuxEngine";
#[cfg(not(windows))]
const ENGINE: &str = "unix:///var/run/docker.sock";

pub struct Sandbox {
    docker: PathBuf,
    timeout: Duration,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Invocation {
    root: String,
    cwd: String,
    file: String,
    argv: Vec<String>,
}
#[derive(Serialize)]
pub struct Preview {
    invocation: Invocation,
    input_checksum: String,
    container_cwd: &'static str,
}

fn allowed(argv: &[String]) -> bool {
    let args: Vec<_> = argv.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["wc"]
        | ["wc", "-l" | "-w" | "-c"]
        | ["sort"]
        | ["sort", "-r"]
        | ["uniq"]
        | ["uniq", "-c"] => true,
        ["head" | "tail", "-n", count] => {
            count.parse::<u16>().is_ok_and(|n| (1..=200).contains(&n))
        }
        ["grep", "-F", "--", pattern] => {
            !pattern.is_empty() && pattern.len() <= 200 && !pattern.contains(['\n', '\r', '\0'])
        }
        _ => false,
    }
}
impl Invocation {
    fn location(&self) -> Value {
        let path = if self.cwd.is_empty() {
            self.file.clone()
        } else {
            format!("{}/{}", self.cwd, self.file)
        };
        json!({"root":self.root,"path":path})
    }
}

impl Sandbox {
    pub async fn verify(config: TerminalConfig) -> Result<Self, &'static str> {
        if !config.docker_executable.is_absolute()
            || !config.docker_executable.is_file()
            || !(1..=30).contains(&config.timeout_seconds)
        {
            return Err("invalid_terminal_configuration");
        }
        let sandbox = Self {
            docker: config.docker_executable,
            timeout: Duration::from_secs(config.timeout_seconds),
        };
        // This fixed probe has no host mounts or personal input. No model can invoke the shell.
        let probe = [
            "sh",
            "-c",
            "test \"$(id -u)\" = 65534 && test ! -e /run/docker.sock && test ! -e /host && test ! -e /run/desktop && test \"$(wc -l </proc/net/route)\" = 1 && ! touch /probe 2>/dev/null && grep -q '^NoNewPrivs:[[:space:]]*1' /proc/self/status && grep -q '^CapEff:[[:space:]]*0000000000000000' /proc/self/status && printf verified",
        ];
        let result = sandbox
            .run(
                &probe,
                "",
                &CancellationToken::new(),
                Duration::from_secs(30),
            )
            .await?;
        if result["exit_code"] != 0 || result["stdout"] != "verified" {
            return Err("terminal_isolation_unavailable");
        }
        Ok(sandbox)
    }
    fn command(&self) -> Command {
        let mut command = Command::new(&self.docker);
        command
            .env_clear()
            .arg("--host")
            .arg(ENGINE)
            .kill_on_drop(true);
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        command
    }
    fn container(&self, name: &str, image: &str, entrypoint: &str, project: bool) -> Command {
        let mut command = self.command();
        command.args([
            "run",
            "--rm",
            "--pull",
            "never",
            "--name",
            name,
            "--network",
            "none",
            "--read-only",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges=true",
            "--pids-limit",
            if project { "64" } else { "32" },
            "--memory",
            if project { "512m" } else { "64m" },
            "--cpus",
            if project { "1.0" } else { "0.25" },
            "--user",
            "65534:65534",
            "--log-driver",
            "none",
            "--workdir",
            "/workspace",
            "--env",
            "HOME=/workspace",
            "--env",
            if project {
                "PATH=/bin:/usr/bin:/usr/local/bin"
            } else {
                "PATH=/bin"
            },
            "--interactive",
            "--entrypoint",
            entrypoint,
        ]);
        if project {
            command.args([
                "--tmpfs",
                "/workspace:rw,nosuid,nodev,size=32m,mode=1777",
                "--tmpfs",
                "/tmp:rw,nosuid,nodev,size=16m,mode=1777",
            ]);
        }
        command
            .arg(image)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }
    async fn cleanup(&self, child: &mut tokio::process::Child, name: &str) {
        let _ = child.kill().await;
        let mut cleanup = self.command();
        cleanup
            .args(["rm", "-f", name])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = tokio::time::timeout(Duration::from_secs(8), cleanup.status()).await;
    }
    async fn run(
        &self,
        argv: &[&str],
        input: &str,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<Value, &'static str> {
        let name = format!("xanode-terminal-{}", uuid::Uuid::new_v4());
        let mut command = self.container(&name, IMAGE, "/bin/busybox", false);
        command.args(argv);
        self.run_process(command, &name, input.as_bytes(), cancel, timeout, false)
            .await
    }

    async fn run_process(
        &self,
        mut command: Command,
        name: &str,
        input: &[u8],
        cancel: &CancellationToken,
        timeout: Duration,
        require_input: bool,
    ) -> Result<Value, &'static str> {
        let mut child = command.spawn().map_err(|_| "terminal_unavailable")?;
        let mut stdin = child.stdin.take().ok_or("terminal_unavailable")?;
        let stdout = child.stdout.take().ok_or("terminal_unavailable")?;
        let stderr = child.stderr.take().ok_or("terminal_unavailable")?;
        let operation = async {
            let (write, stdout, stderr, status) = tokio::join!(
                async {
                    let result = stdin.write_all(input).await;
                    drop(stdin);
                    result
                },
                drain(stdout),
                drain(stderr),
                child.wait()
            );
            if require_input && write.is_err() {
                return Err("terminal_input_failed");
            }
            let (stdout, stdout_truncated) = stdout.map_err(|_| "terminal_io_error")?;
            let (stderr, stderr_truncated) = stderr.map_err(|_| "terminal_io_error")?;
            let status = status.map_err(|_| "terminal_io_error")?;
            Ok(
                json!({"exit_code":status.code(),"stdout":stdout,"stderr":stderr,"truncated":stdout_truncated||stderr_truncated}),
            )
        };
        let result = tokio::select! {biased;_=cancel.cancelled()=>Err("cancelled"),result=tokio::time::timeout(timeout,operation)=>result.unwrap_or(Err("terminal_timeout"))};
        if result.is_err() {
            self.cleanup(&mut child, name).await;
        }
        result
    }

    pub async fn run_project(
        &self,
        preview: &ProjectRunPreview,
        snapshot: &ProjectSnapshot,
        cancel: &CancellationToken,
    ) -> Result<Value, &'static str> {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        if snapshot.digest() != preview.snapshot_digest {
            return Err("project_snapshot_changed");
        }
        let mut input = String::new();
        for file in &snapshot.files {
            if file.path.contains(['\n', '\r', '\t', '\0'])
                || file.path.starts_with('/')
                || file
                    .path
                    .split('/')
                    .any(|piece| piece.is_empty() || piece == "." || piece == "..")
            {
                return Err("project_snapshot_invalid");
            }
            input.push_str(&file.path);
            input.push('\t');
            STANDARD.encode_string(file.text.as_bytes(), &mut input);
            input.push('\n');
        }
        let name = format!("xanode-project-{}", uuid::Uuid::new_v4());
        let mut command = self.container(&name, &preview.image, "/bin/sh", true);
        // The script is fixed; model-controlled content travels through stdin, never through shell syntax.
        command.args(["-eu","-c","while IFS=$(printf '\\t') read -r name encoded; do mkdir -p -- \"$(dirname -- \"$name\")\"; printf '%s' \"$encoded\" | base64 -d > \"$name\"; done; printf 'XANODE_PROJECT_READY\\n'; exec \"$@\"","xanode-project"]);
        command.args(&preview.argv);
        let mut result = self
            .run_process(command, &name, input.as_bytes(), cancel, self.timeout, true)
            .await?;
        let stdout = result["stdout"]
            .as_str()
            .and_then(|value| value.strip_prefix("XANODE_PROJECT_READY\n"))
            .ok_or("project_sandbox_setup_failed")?
            .to_owned();
        result["stdout"] = json!(stdout);
        Ok(result)
    }
    pub async fn mcp(
        &self,
        config: &xanode_core::mcp::ContainerConfig,
        call: Option<(&str, &Value)>,
        cancel: &CancellationToken,
    ) -> Result<Value, &'static str> {
        if !config.validate()
            || call.is_some_and(|(name, args)| {
                !config.tools.iter().any(|tool| tool == name)
                    || !args.is_object()
                    || args.to_string().len() > 4096
            })
        {
            return Err("mcp_operation_denied");
        }
        let name = format!("xanode-mcp-{}", uuid::Uuid::new_v4());
        let mut command = self.container(&name, &config.image, &config.entrypoint, false);
        command.args(&config.args).stderr(Stdio::null());
        let mut child = command.spawn().map_err(|_| "mcp_container_unavailable")?;
        let mut input = child.stdin.take().ok_or("mcp_container_unavailable")?;
        let mut output = BufReader::new(child.stdout.take().ok_or("mcp_container_unavailable")?);
        let operation = async {
            let initialized=rpc(&mut input,&mut output,json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"xanode","version":env!("CARGO_PKG_VERSION")}}}),1).await?;
            if initialized["protocolVersion"] != "2025-11-25"
                || !initialized["capabilities"]["tools"].is_object()
            {
                return Err("mcp_protocol_unsupported");
            }
            input
                .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
                .await
                .map_err(|_| "mcp_protocol_error")?;
            let listed = rpc(
                &mut input,
                &mut output,
                json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
                2,
            )
            .await?;
            let tools = listed["tools"].as_array().ok_or("mcp_protocol_error")?;
            if tools.len() > 128 {
                return Err("mcp_protocol_error");
            }
            let filtered = tools
                .iter()
                .filter(|tool| {
                    tool["name"]
                        .as_str()
                        .is_some_and(|name| config.tools.iter().any(|allowed| allowed == name))
                })
                .collect::<Vec<_>>();
            if let Some((name, args)) = call {
                let schema = filtered
                    .iter()
                    .find(|tool| tool["name"] == name)
                    .ok_or("mcp_operation_denied")?;
                if !valid_mcp_arguments(&schema["inputSchema"], args) {
                    return Err("mcp_arguments_invalid");
                }
                let result=rpc(&mut input,&mut output,json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":name,"arguments":args}}),3).await?;
                if result.to_string().len() > MAX_OUTPUT {
                    return Err("tool_result_too_large");
                }
                Ok(result)
            } else {
                let result = json!({"tools":filtered});
                if result.to_string().len() > MAX_OUTPUT {
                    return Err("tool_result_too_large");
                }
                Ok(result)
            }
        };
        let result = tokio::select! {biased;_=cancel.cancelled()=>Err("cancelled"),result=tokio::time::timeout(self.timeout,operation)=>result.unwrap_or(Err("mcp_timeout"))};
        // Every session is single-use, with no background process or host volume.
        drop(input);
        drop(output);
        self.cleanup(&mut child, &name).await;
        result
    }
    pub fn definition() -> Value {
        json!({"type":"function","function":{"name":"terminal_run","description":"Run an approved isolated text command using a scoped file as standard input. No shell, host mount, network or filesystem writes. Commands: wc, head, tail, sort, uniq, grep -F.","parameters":{"type":"object","properties":{"root":{"type":"string"},"cwd":{"type":"string"},"file":{"type":"string"},"argv":{"type":"array","items":{"type":"string"}}},"required":["root","cwd","file","argv"],"additionalProperties":false}}})
    }
    pub fn preview(
        &self,
        files: &DeviceFiles,
        store: &Store,
        args: &Value,
    ) -> Result<Preview, &'static str> {
        let invocation: Invocation =
            serde_json::from_value(args.clone()).map_err(|_| "invalid_terminal_arguments")?;
        if !allowed(&invocation.argv) || invocation.file.contains(['/', '\\']) {
            return Err("terminal_command_denied");
        }
        let input = files
            .read_tool(store, "file_read", &invocation.location())
            .map_err(|_| "terminal_input_denied")?;
        Ok(Preview {
            invocation,
            input_checksum: input["checksum"]
                .as_str()
                .ok_or("terminal_input_denied")?
                .to_owned(),
            container_cwd: "/workspace",
        })
    }
    pub async fn execute(
        &self,
        files: &DeviceFiles,
        store: &Store,
        request: &str,
        preview: &Preview,
        cancel: &CancellationToken,
    ) -> Result<Value, &'static str> {
        let approval = store
            .tool_request(request)
            .map_err(|_| "permission_conflict")?;
        if approval.status != "executing"
            || approval.arguments != Some(json!(preview))
            || !allowed(&preview.invocation.argv)
        {
            return Err("permission_conflict");
        }
        let input = files
            .read_tool(store, "file_read", &preview.invocation.location())
            .map_err(|_| "terminal_input_denied")?;
        if input["checksum"] != preview.input_checksum {
            return Err("terminal_input_changed");
        }
        let argv = preview
            .invocation
            .argv
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        self.run(
            &argv,
            input["text"].as_str().ok_or("terminal_input_denied")?,
            cancel,
            self.timeout,
        )
        .await
    }
}
async fn rpc(
    input: &mut tokio::process::ChildStdin,
    output: &mut BufReader<tokio::process::ChildStdout>,
    request: Value,
    id: i64,
) -> Result<Value, &'static str> {
    input
        .write_all(format!("{request}\n").as_bytes())
        .await
        .map_err(|_| "mcp_protocol_error")?;
    for _ in 0..16 {
        let mut line = Vec::new();
        let read = output
            .take(65537)
            .read_until(b'\n', &mut line)
            .await
            .map_err(|_| "mcp_protocol_error")?;
        if read == 0 || line.len() > 65536 || !line.ends_with(b"\n") {
            return Err("mcp_protocol_error");
        }
        let response: Value = serde_json::from_slice(&line).map_err(|_| "mcp_protocol_error")?;
        if response["jsonrpc"] != "2.0" {
            return Err("mcp_protocol_error");
        }
        if response["id"].as_i64() == Some(id) {
            return if response["result"].is_object() && response["error"].is_null() {
                Ok(response["result"].clone())
            } else {
                Err("mcp_operation_failed")
            };
        }
        // Server-initiated requests are deliberately not serviced (no roots, sampling or elicitation).
        if !response["id"].is_null() {
            return Err("mcp_protocol_error");
        }
    }
    Err("mcp_protocol_error")
}
// Deliberately support only closed, flat JSON object schemas with primitive properties.
// Reject every unsupported validation keyword instead of approximating its semantics.
fn valid_mcp_arguments(schema: &Value, args: &Value) -> bool {
    let Some(schema_object) = schema.as_object() else {
        return false;
    };
    let Some(properties) = schema["properties"].as_object() else {
        return false;
    };
    let Some(arguments) = args.as_object() else {
        return false;
    };
    if schema["type"] != "object"
        || schema_object.keys().any(|key| {
            !matches!(
                key.as_str(),
                "type"
                    | "properties"
                    | "required"
                    | "additionalProperties"
                    | "description"
                    | "title"
                    | "$schema"
            )
        })
        || !schema["additionalProperties"].is_null() && schema["additionalProperties"] != false
    {
        return false;
    }
    if let Some(required) = schema["required"].as_array() {
        if required
            .iter()
            .any(|key| key.as_str().is_none_or(|key| !arguments.contains_key(key)))
        {
            return false;
        }
    } else if !schema["required"].is_null() {
        return false;
    }
    arguments.iter().all(|(name, value)| {
        properties
            .get(name)
            .and_then(Value::as_object)
            .is_some_and(|property| {
                property
                    .keys()
                    .all(|key| matches!(key.as_str(), "type" | "description" | "title"))
                    && match property.get("type").and_then(Value::as_str) {
                        Some("string") => value.is_string(),
                        Some("integer") => value.is_i64() || value.is_u64(),
                        Some("number") => value.is_number(),
                        Some("boolean") => value.is_boolean(),
                        _ => false,
                    }
            })
    })
}
async fn drain(mut reader: impl AsyncRead + Unpin) -> std::io::Result<(String, bool)> {
    let mut buffer = [0; 4096];
    let mut bytes = Vec::new();
    let mut truncated = false;
    loop {
        let n = reader.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        let remaining = MAX_OUTPUT.saturating_sub(bytes.len());
        let take = n.min(remaining);
        bytes.extend_from_slice(&buffer[..take]);
        truncated |= take < n;
    }
    Ok((String::from_utf8_lossy(&bytes).into_owned(), truncated))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn argv_deny_by_default() {
        for invalid in [
            vec!["sh", "-c", "id"],
            vec!["wc", "/etc/shadow"],
            vec!["grep", "-F", "secret"],
            vec!["head", "-n", "99999"],
        ] {
            assert!(!allowed(
                &invalid.into_iter().map(str::to_owned).collect::<Vec<_>>()
            ));
        }
        assert!(allowed(&["wc".into(), "-l".into()]));
    }
    #[tokio::test]
    async fn real_sandbox_when_configured() {
        let Some(docker) = std::env::var_os("XANODE_TEST_DOCKER") else {
            return;
        };
        let sandbox = Sandbox::verify(TerminalConfig {
            docker_executable: docker.into(),
            timeout_seconds: 10,
        })
        .await
        .unwrap();
        let cancel = CancellationToken::new();
        let result = sandbox
            .run(
                &["wc", "-l"],
                "one\ntwo\n",
                &cancel,
                Duration::from_secs(10),
            )
            .await
            .unwrap();
        assert_eq!(result["stdout"].as_str().unwrap().trim(), "2");
        assert_eq!(
            sandbox
                .run(&["sleep", "10"], "", &cancel, Duration::from_secs(2))
                .await
                .unwrap_err(),
            "terminal_timeout"
        );
        // The synthetic server exchanges actual newline-delimited MCP JSON-RPC inside the same sandbox.
        let script = r#"IFS= read -r line || exit 1
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25","capabilities":{"tools":{}},"serverInfo":{"name":"fixture","version":"1"}}}'
IFS= read -r line || exit 1
IFS= read -r line || exit 1
printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"echo","inputSchema":{"type":"object","properties":{"message":{"type":"string"}},"required":["message"],"additionalProperties":false}},{"name":"denied","inputSchema":{"type":"object","properties":{}}}]}}'
IFS= read -r line || exit 0
case "$line" in *'"message":"synthetic"'*) printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"synthetic"}],"isError":false}}';; *) exit 2;; esac"#;
        let config = xanode_core::mcp::ContainerConfig {
            id: "fixture".into(),
            workspace_id: "personal".into(),
            image: IMAGE.into(),
            entrypoint: "/bin/busybox".into(),
            args: vec!["sh".into(), "-c".into(), script.into()],
            tools: vec!["echo".into()],
        };
        let listed = sandbox.mcp(&config, None, &cancel).await.unwrap();
        assert_eq!(listed["tools"].as_array().unwrap().len(), 1);
        let response = sandbox
            .mcp(
                &config,
                Some(("echo", &json!({"message":"synthetic"}))),
                &cancel,
            )
            .await
            .unwrap();
        assert_eq!(response["content"][0]["text"], "synthetic");
        assert_eq!(
            sandbox
                .mcp(&config, Some(("denied", &json!({}))), &cancel)
                .await
                .unwrap_err(),
            "mcp_operation_denied"
        );
        assert_eq!(
            sandbox
                .mcp(&config, Some(("echo", &json!({"message":9}))), &cancel)
                .await
                .unwrap_err(),
            "mcp_arguments_invalid"
        );
    }
}
