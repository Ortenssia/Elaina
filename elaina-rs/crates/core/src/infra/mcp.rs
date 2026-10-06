//! MCP client connections. The platform helper starts a stdio server with a
//! minimal environment plus the variables its definition names, in a Windows
//! job object or a Unix process group, so the server and its children end
//! with the connection; HTTP servers use rmcp's streamable HTTP client.
use crate::domain::stardust::mcp::{McpEnvRef, McpTransport};
use crate::{AppError, Result};
use process_wrap::tokio::{CommandWrap, KillOnDrop};
use rmcp::model::{
    CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, ProtocolVersion,
};
use rmcp::service::{ClientLifecycleMode, ClientServiceExt, RunningService};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::{IntoTransport, StreamableHttpClientTransport, TokioChildProcess};
use rmcp::RoleClient;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncReadExt;

pub mod fixture;

/// Process variables every stdio server gets. Anything else, the API keys
/// loaded from `.env` included, only reaches a server its definition names.
const INHERITED: [&str; 35] = [
    "PATH", "PATHEXT", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "TEMP", "TMP", "TMPDIR",
    "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA", "PROGRAMFILES",
    "PROGRAMFILES(X86)", "PROGRAMW6432", "COMMONPROGRAMFILES", "HOMEDRIVE", "HOMEPATH",
    "USERNAME", "USER", "LOGNAME", "LANG", "LANGUAGE", "LC_ALL", "LC_CTYPE", "TERM", "SHELL",
    "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME",
    "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE",
];
/// Bytes of a server's standard error kept to explain a failure.
const STDERR_TAIL: usize = 8 * 1024;
/// Tools one server may list.
const MAX_TOOLS: usize = 256;
/// Bytes of result text and of structured content a receipt keeps.
const MAX_RESULT_TEXT: usize = 48 * 1024;
const MAX_STRUCTURED: usize = 12 * 1024;

/// A tool as a server lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedTool {
    pub name: String,
    pub title: Option<String>,
    pub description: String,
    pub input_schema: Value,
}

/// A live MCP client session.
pub struct McpConnection {
    client: RunningService<RoleClient, ClientConfig>,
    stderr: Option<Arc<Mutex<String>>>,
}

impl McpConnection {
    /// Starts or reaches the server and completes the MCP handshake.
    pub async fn connect(transport: &McpTransport, timeout: Duration) -> Result<Self> {
        match transport {
            McpTransport::Stdio {
                command,
                args,
                cwd,
                env,
            } => {
                let (child, stderr) =
                    TokioChildProcess::builder(stdio_command(command, args, cwd.as_deref(), env)?)
                        .stderr(std::process::Stdio::piped())
                        .spawn()
                        .map_err(|error| {
                            AppError::Unsupported(format!("无法启动 MCP 服务器：{error}"))
                        })?;
                let tail = stderr.map(collect_tail);
                match handshake(child, timeout).await {
                    Ok(client) => Ok(Self {
                        client,
                        stderr: tail,
                    }),
                    Err(error) => Err(with_tail(error, tail.as_ref())),
                }
            }
            McpTransport::Http {
                url,
                bearer_token_from,
            } => {
                let mut config = StreamableHttpClientTransportConfig::with_uri(url.as_str());
                if let Some(name) = bearer_token_from {
                    config = config.auth_header(variable(name)?);
                }
                Ok(Self {
                    client: handshake(StreamableHttpClientTransport::from_config(config), timeout)
                        .await?,
                    stderr: None,
                })
            }
        }
    }

    /// A session over any reader and writer, for in-process servers.
    pub async fn connect_io<R, W>(reader: R, writer: W, timeout: Duration) -> Result<Self>
    where
        R: tokio::io::AsyncRead + Send + Unpin + 'static,
        W: tokio::io::AsyncWrite + Send + Unpin + 'static,
    {
        Ok(Self {
            client: handshake((reader, writer), timeout).await?,
            stderr: None,
        })
    }

    /// Every tool the server lists, at most 256.
    pub async fn list_tools(&self, timeout: Duration) -> Result<Vec<ListedTool>> {
        let tools = tokio::time::timeout(timeout, self.client.list_all_tools())
            .await
            .map_err(|_| AppError::Api("MCP 服务器没有及时列出工具".into()))?
            .map_err(|error| AppError::Api(format!("MCP 服务器无法列出工具：{error}")))?;
        if tools.len() > MAX_TOOLS {
            return Err(AppError::Api(format!(
                "MCP 服务器列出了 {} 个工具，超过 {MAX_TOOLS} 个的上限",
                tools.len()
            )));
        }
        tools
            .iter()
            .map(|tool| {
                let tool = serde_json::to_value(tool)?;
                Ok(ListedTool {
                    name: tool["name"].as_str().unwrap_or_default().to_string(),
                    title: tool["title"].as_str().map(str::to_string),
                    description: tool["description"].as_str().unwrap_or_default().to_string(),
                    input_schema: tool["inputSchema"].clone(),
                })
            })
            .collect()
    }

    /// Calls a tool and returns its receipt; a tool error is a `failed`
    /// receipt. A timeout or transport failure is an error, because the
    /// call's effect is unknown.
    pub async fn call(&self, tool: &str, arguments: Value, timeout: Duration) -> Result<Value> {
        let Value::Object(arguments) = arguments else {
            return Err(AppError::Parse("MCP tool arguments must be an object".into()));
        };
        let params = CallToolRequestParams::new(tool.to_string()).with_arguments(arguments);
        let result = tokio::time::timeout(timeout, self.client.call_tool(params))
            .await
            .map_err(|_| {
                AppError::Api(format!(
                    "MCP tool did not finish within {} s; its outcome is unknown",
                    timeout.as_secs()
                ))
            })?
            .map_err(|error| AppError::Api(format!("MCP call failed: {error}")))?;
        Ok(receipt(&serde_json::to_value(result)?))
    }

    pub fn is_closed(&self) -> bool {
        self.client.is_transport_closed()
    }

    /// The end of the server's standard error, for a failure report.
    pub fn stderr_tail(&self) -> Option<String> {
        self.stderr
            .as_ref()
            .and_then(|tail| tail.lock().ok().map(|tail| tail.clone()))
            .filter(|tail| !tail.trim().is_empty())
    }

    /// Ends the session; a stdio server gets a moment to exit before it is killed.
    pub async fn close(mut self) {
        let _ = self.client.close_with_timeout(Duration::from_secs(5)).await;
    }
}

async fn handshake<T, E, A>(
    transport: T,
    timeout: Duration,
) -> Result<RunningService<RoleClient, ClientConfig>>
where
    T: IntoTransport<RoleClient, E, A>,
    E: std::error::Error + Send + Sync + 'static,
{
    let config = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new("elaina", env!("CARGO_PKG_VERSION")),
    );
    // Current servers answer `server/discover`; older ones get `initialize`.
    let lifecycle = ClientLifecycleMode::Auto {
        preferred_versions: vec![ProtocolVersion::LATEST],
        legacy_version: Some(ProtocolVersion::LATEST_WITH_INITIALIZE),
    };
    tokio::time::timeout(timeout, config.serve_with_lifecycle(transport, lifecycle))
        .await
        .map_err(|_| AppError::Api("MCP 服务器没有及时完成握手".into()))?
        .map_err(|error| AppError::Api(format!("MCP 握手失败：{error}")))
}

/// A process variable's value, for a reference in a server definition.
fn variable(name: &str) -> Result<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::Config(format!("环境变量 {name} 未设置；请在 .env 中添加")))
}

/// The platform helper's command for a stdio server: found on PATH (Windows
/// shims included), with a minimal environment plus the referenced
/// variables, in a job object or process group that ends with it.
pub fn stdio_command(
    command: &str,
    args: &[String],
    cwd: Option<&str>,
    env: &[McpEnvRef],
) -> Result<CommandWrap> {
    let program = if command.contains('/') || command.contains('\\') {
        PathBuf::from(command)
    } else {
        crate::infra::tool_discovery::find_command(command).ok_or_else(|| {
            AppError::Unsupported(format!("在 PATH 中找不到命令「{command}」"))
        })?
    };
    let mut process = tokio::process::Command::new(program);
    process.args(args).env_clear();
    if let Some(directory) = cwd {
        process.current_dir(directory);
    }
    for (name, value) in std::env::vars_os() {
        if name
            .to_str()
            .is_some_and(|name| INHERITED.contains(&name.to_ascii_uppercase().as_str()))
        {
            process.env(name, value);
        }
    }
    for entry in env {
        process.env(&entry.name, variable(&entry.from)?);
    }
    let mut wrapped = CommandWrap::from(process);
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        wrapped.wrap(process_wrap::tokio::CreationFlags(CREATE_NO_WINDOW));
        wrapped.wrap(process_wrap::tokio::JobObject);
    }
    #[cfg(unix)]
    wrapped.wrap(process_wrap::tokio::ProcessGroup::leader());
    wrapped.wrap(KillOnDrop);
    Ok(wrapped)
}

/// Drains a server's standard error, keeping its end.
fn collect_tail(mut stderr: tokio::process::ChildStderr) -> Arc<Mutex<String>> {
    let tail = Arc::new(Mutex::new(String::new()));
    let writer = tail.clone();
    tokio::spawn(async move {
        let mut buffer = [0; 2048];
        while let Ok(read) = stderr.read(&mut buffer).await {
            if read == 0 {
                break;
            }
            let Ok(mut tail) = writer.lock() else { break };
            tail.push_str(&String::from_utf8_lossy(&buffer[..read]));
            if tail.len() > STDERR_TAIL {
                let mut cut = tail.len() - STDERR_TAIL;
                while !tail.is_char_boundary(cut) {
                    cut += 1;
                }
                tail.drain(..cut);
            }
        }
    });
    tail
}

fn with_tail(error: AppError, tail: Option<&Arc<Mutex<String>>>) -> AppError {
    let Some(text) = tail
        .and_then(|tail| tail.lock().ok().map(|tail| tail.trim().to_string()))
        .filter(|text| !text.is_empty())
    else {
        return error;
    };
    let mut start = text.len().saturating_sub(1000);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    AppError::Api(format!("{error}\n服务器输出：{}", &text[start..]))
}

/// The receipt of a call result: text joined, other content named, bounded.
pub fn receipt(result: &Value) -> Value {
    let mut texts = Vec::new();
    let mut other = Vec::new();
    for block in result["content"].as_array().into_iter().flatten() {
        match block["type"].as_str() {
            Some("text") => texts.push(block["text"].as_str().unwrap_or_default().to_string()),
            Some("resource") => match block["resource"]["text"].as_str() {
                Some(text) => texts.push(text.to_string()),
                None => other.push(json!({"type": "resource", "uri": block["resource"]["uri"]})),
            },
            Some("resource_link") => {
                other.push(json!({"type": "resource_link", "uri": block["uri"], "name": block["name"]}))
            }
            Some(kind) => other.push(json!({"type": kind, "mimeType": block["mimeType"]})),
            None => {}
        }
    }
    let mut text = texts.join("\n\n");
    let truncated = text.len() > MAX_RESULT_TEXT;
    if truncated {
        let mut end = MAX_RESULT_TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n…（结果过长，已截断）");
    }
    if result["isError"] == true {
        let error = if text.is_empty() {
            "The MCP tool reported an error".to_string()
        } else {
            text
        };
        return json!({"status": "failed", "error": error});
    }
    let structured = result
        .get("structuredContent")
        .filter(|value| serde_json::to_vec(value).is_ok_and(|bytes| bytes.len() <= MAX_STRUCTURED))
        .cloned();
    json!({"status": "succeeded", "result": {"text": text, "structured": structured,
        "content": other, "truncated": truncated}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receipts_join_text_name_other_content_and_mark_errors() {
        let ok = receipt(&json!({"content": [
            {"type": "text", "text": "one"},
            {"type": "image", "mimeType": "image/png", "data": "AAAA"},
            {"type": "resource", "resource": {"uri": "file:///a", "text": "two"}},
            {"type": "resource_link", "uri": "file:///b", "name": "b"}
        ], "structuredContent": {"n": 1}}));
        assert_eq!(ok["status"], "succeeded");
        assert_eq!(ok["result"]["text"], "one\n\ntwo");
        assert_eq!(ok["result"]["structured"]["n"], 1);
        assert!(!ok.to_string().contains("AAAA"), "binary content entered the receipt");
        let failed = receipt(&json!({"content": [{"type": "text", "text": "bad"}], "isError": true}));
        assert_eq!(failed, json!({"status": "failed", "error": "bad"}));
        let long = receipt(&json!({"content": [{"type": "text", "text": "字".repeat(30_000)}],
            "structuredContent": {"big": "x".repeat(20_000)}}));
        assert!(long["result"]["truncated"] == true && long["result"]["structured"].is_null());
        assert!(serde_json::to_vec(&long).unwrap().len() < 60 * 1024);
    }

    #[tokio::test]
    async fn the_fixture_server_lists_and_answers_calls() {
        let (client, server) = tokio::io::duplex(64 * 1024);
        let (server_read, server_write) = tokio::io::split(server);
        tokio::spawn(fixture::serve(server_read, server_write));
        let (read, write) = tokio::io::split(client);
        let connection = McpConnection::connect_io(read, write, Duration::from_secs(5))
            .await
            .unwrap();
        let tools = connection.list_tools(Duration::from_secs(5)).await.unwrap();
        assert!(tools.iter().any(|tool| tool.name == "echo" && tool.input_schema["required"][0] == "text"));
        let echoed = connection
            .call("echo", json!({"text": "hi"}), Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(echoed["result"]["text"], "echo: hi");
        let failed = connection.call("fail", json!({}), Duration::from_secs(5)).await.unwrap();
        assert_eq!(failed["status"], "failed");
        let slow = connection
            .call("wait", json!({"ms": 2000}), Duration::from_millis(100))
            .await;
        assert!(matches!(slow, Err(AppError::Api(message)) if message.contains("unknown")));
        connection.close().await;
    }

    #[test]
    fn stdio_commands_get_only_the_named_variables() {
        std::env::set_var("ELAINA_MCP_TEST_SECRET", "not for servers");
        std::env::set_var("ELAINA_MCP_TEST_TOKEN", "for the server");
        let command = stdio_command(
            "cargo",
            &["--version".into()],
            None,
            &[McpEnvRef { name: "TOKEN".into(), from: "ELAINA_MCP_TEST_TOKEN".into() }],
        )
        .unwrap();
        let envs: Vec<(String, Option<String>)> = command
            .command()
            .as_std()
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.map(|value| value.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert!(envs.iter().any(|(name, value)| name == "TOKEN" && value.as_deref() == Some("for the server")));
        assert!(!envs.iter().any(|(name, _)| name.starts_with("ELAINA_MCP_TEST")));
        assert!(stdio_command("cargo", &[], None, &[McpEnvRef { name: "X".into(), from: "ELAINA_MCP_UNSET_VARIABLE".into() }]).is_err());
        assert!(stdio_command("elaina-no-such-command-xyz", &[], None, &[]).is_err());
    }
}
