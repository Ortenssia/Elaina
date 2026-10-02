use super::{
    configuration::{self, Captured},
    installer::InstalledPackage,
    paths::{external_path, require_owned_native_path},
    process::{Frame, JsonProcess},
};
use crate::{interface::stardust_code::*, AppError};
use anyhow::{anyhow, bail, Result};
use futures::{future::BoxFuture, FutureExt};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{oneshot, Mutex as AsyncMutex};

const HANDSHAKE: Duration = Duration::from_secs(45);
#[derive(Clone)]
struct PendingPermission {
    id: CodeNativeRequestId,
    options: Vec<CodePermissionOption>,
}
#[derive(Clone)]
struct Call {
    tool: String,
    arguments: String,
    attempted: bool,
    finished: bool,
}
struct PendingCall {
    tool: String,
    arguments: Option<Value>,
}
struct TurnState {
    id: String,
    calls: HashMap<String, Call>,
    pending_calls: HashMap<String, PendingCall>,
    permissions: HashMap<String, PendingPermission>,
    output_bytes: usize,
    tool_output_bytes: usize,
    pending_text: String,
    message_text: String,
    stop_reason: Option<String>,
    settled: Option<oneshot::Sender<Result<CodeHarnessTurnResult>>>,
}
struct State {
    identity: CodeHarnessIdentity,
    turn: Option<TurnState>,
    cancelled: HashSet<String>,
    closed: bool,
}
pub(super) struct NativeConnection {
    kind: CodeHarnessKind,
    process: Arc<JsonProcess>,
    observer: CodeHarnessObserver,
    state: Mutex<State>,
    admission: AsyncMutex<()>,
    timeout: u64,
    home: PathBuf,
}
fn app(error: anyhow::Error) -> AppError {
    AppError::Other(error.to_string())
}
fn native_id(value: &Value) -> Result<CodeNativeRequestId> {
    if let Some(v) = value.as_str() {
        if v.is_empty() || v.len() > 256 || v.chars().any(char::is_control) {
            bail!("Invalid native request identity");
        }
        Ok(CodeNativeRequestId::String(v.into()))
    } else if let Some(v) = value.as_i64() {
        Ok(CodeNativeRequestId::Integer(v))
    } else {
        bail!("Native request identity must be a string/integer")
    }
}
fn id_key(id: &CodeNativeRequestId) -> String {
    match id {
        CodeNativeRequestId::String(s) => format!("s:{s}"),
        CodeNativeRequestId::Integer(i) => format!("i:{i}"),
    }
}
fn id_value(id: &CodeNativeRequestId) -> Value {
    match id {
        CodeNativeRequestId::String(s) => json!(s),
        CodeNativeRequestId::Integer(i) => json!(i),
    }
}
fn bounded_identifier(value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
        bail!("Invalid native tool identity");
    }
    Ok(())
}
fn text_content(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.into();
    }
    if let Some(content) = value.as_array() {
        return content
            .iter()
            .filter_map(|block| {
                block["text"]
                    .as_str()
                    .or_else(|| block["content"]["text"].as_str())
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    String::new()
}
pub(super) fn config_options(
    value: &Value,
    process: &JsonProcess,
) -> Result<Vec<CodeConfigOption>> {
    let Some(array) = value.as_array() else {
        return Ok(vec![]);
    };
    if array.len() > 16 {
        bail!("ACP advertised too many configuration options");
    }
    let mut ids = HashSet::new();
    let mut result = vec![];
    for option in array {
        if option["type"].as_str().is_some_and(|v| v != "select") {
            continue;
        }
        let id = option["id"]
            .as_str()
            .ok_or_else(|| anyhow!("ACP config option omitted id"))?;
        bounded_identifier(id)?;
        if process.contains_secret(id) {
            bail!("ACP config identity contains the active credential")
        }
        if !ids.insert(id) {
            bail!("ACP config option IDs are ambiguous");
        }
        let name = option["name"].as_str().unwrap_or(id);
        let current = option["currentValue"].as_str().unwrap_or("");
        if current.len() > 2048 || name.len() > 256 || process.redact(current) != current {
            bail!("ACP config option contains unsafe/oversized values");
        }
        let mut choices = vec![];
        fn add(
            values: &[Value],
            group: Option<&str>,
            out: &mut Vec<CodeConfigChoice>,
            process: &JsonProcess,
        ) -> Result<()> {
            for choice in values {
                if let Some(nested) = choice["options"].as_array() {
                    if group.is_some() {
                        bail!("ACP choice groups must not nest");
                    }
                    add(
                        nested,
                        choice["name"].as_str().or_else(|| choice["group"].as_str()),
                        out,
                        process,
                    )?;
                    continue;
                }
                let value = choice["value"]
                    .as_str()
                    .ok_or_else(|| anyhow!("ACP choice omitted opaque value"))?;
                let name = choice["name"].as_str().unwrap_or(value);
                if out.len() >= 128
                    || value.len() > 2048
                    || name.len() > 256
                    || process.redact(value) != value
                    || out.iter().any(|c| c.value == value)
                {
                    bail!("ACP choice values are unsafe/oversized/ambiguous");
                }
                out.push(CodeConfigChoice {
                    value: value.into(),
                    name: process.redact(name),
                    group: group.map(|s| process.redact(s)),
                });
            }
            Ok(())
        }
        add(
            option["options"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            None,
            &mut choices,
            process,
        )?;
        result.push(CodeConfigOption {
            id: id.into(),
            name: process.redact(name),
            category: option["category"].as_str().map(|s| process.redact(s)),
            current_value: current.into(),
            options: choices,
        });
    }
    Ok(result)
}
impl NativeConnection {
    pub async fn open(
        root: &Path,
        launch: CodeHarnessLaunch,
        captured: &Captured,
        installed: Option<&InstalledPackage>,
        observer: CodeHarnessObserver,
    ) -> Result<Arc<Self>> {
        #[cfg(windows)]
        let native_shell = if launch.plugin.kind == CodeHarnessKind::PiRpc {
            let installed = installed.ok_or_else(|| anyhow!("Pi is not installed"))?;
            Some(configuration::discover_native_git_bash(root, &installed.toolchain.node).await?)
        } else {
            None
        };
        #[cfg(not(windows))]
        let native_shell: Option<std::path::PathBuf> = None;
        let config =
            configuration::command(root, &launch, captured, installed, native_shell.as_deref())?;
        let (process, mut events) = JsonProcess::spawn(config.command, config.secrets).await?;
        let this = Arc::new(Self {
            kind: launch.plugin.kind,
            process,
            observer,
            state: Mutex::new(State {
                identity: CodeHarnessIdentity {
                    native_session_id: String::new(),
                    process_generation: crate::interface::new_protocol_id("code_process"),
                    config_options: vec![],
                    permission_mode: if launch.plugin.kind == CodeHarnessKind::PiRpc {
                        "managed_mutation_confirmation"
                    } else {
                        "native_required_operations"
                    }
                    .into(),
                },
                turn: None,
                cancelled: HashSet::new(),
                closed: false,
            }),
            admission: AsyncMutex::new(()),
            timeout: config.timeout,
            home: config.home,
        });
        let weak = Arc::downgrade(&this);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(100));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                let frame = tokio::select! {f=events.recv()=>f,_=tick.tick()=>{if let Some(this)=weak.upgrade(){if let Err(e)=this.flush_text().await{this.fail(e).await;break;}}else{break;}continue;}};
                let Some(this) = weak.upgrade() else { break };
                let result = match frame {
                    Some(Frame::Event(value)) => this.event(value).await,
                    Some(Frame::Barrier(ack)) => {
                        let result = this.flush_text().await;
                        if result.is_ok() {
                            let _ = ack.send(());
                        }
                        result
                    }
                    Some(Frame::Closed(reason)) => Err(anyhow!("{reason}")),
                    None => Err(anyhow!("Harness event pipe ended")),
                };
                if let Err(error) = result {
                    this.fail(error).await;
                    break;
                }
            }
        });
        let setup = this.configure(&launch, captured).await;
        if let Err(e) = setup {
            this.process.terminate().await;
            return Err(anyhow!("{}", this.process.redact(&e.to_string())));
        }
        Ok(this)
    }
    async fn configure(&self, launch: &CodeHarnessLaunch, captured: &Captured) -> Result<()> {
        if self.kind == CodeHarnessKind::PiRpc {
            let state = self.process.pi("get_state", json!({}), HANDSHAKE).await?;
            if state["model"]["provider"] != "stardust-route"
                || state["model"]["id"] != captured.route.model
            {
                bail!("Pi did not activate the explicitly configured model");
            }
            if let Some(level) = &launch.reasoning {
                if !["off", "minimal", "low", "medium", "high", "xhigh", "max"]
                    .contains(&level.as_str())
                {
                    bail!("Unsupported Pi thinking level");
                }
                self.process
                    .pi("set_thinking_level", json!({"level":level}), HANDSHAKE)
                    .await?;
                let actual = self.process.pi("get_state", json!({}), HANDSHAKE).await?;
                if actual["thinkingLevel"] != *level {
                    bail!("Pi did not accept the requested thinking level");
                }
            }
            let native = state["sessionFile"]
                .as_str()
                .ok_or_else(|| anyhow!("Pi omitted its durable session file"))?;
            if !Path::new(native).is_absolute() || self.process.contains_secret(native) {
                bail!("Pi native session file must be in the exact owned home");
            }
            require_owned_native_path(Path::new(native), &self.home)?;
            let mut guard = self.state.lock().unwrap();
            guard.identity.native_session_id =
                external_path(Path::new(native)).to_string_lossy().into();
        } else {
            let initialize=self.process.acp("initialize",json!({"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false},"clientInfo":{"name":"Stardust","version":"1"}}),HANDSHAKE).await?;
            if initialize["protocolVersion"] != 1 {
                bail!("ACP protocol version 1 is required");
            }
            let result = if let Some(id) = &launch.native_session_id {
                bounded_identifier(id)?;
                self.process.acp("session/resume",json!({"sessionId":id,"cwd":external_path(Path::new(&launch.workspace.worktree_path)),"mcpServers":[]}),HANDSHAKE).await?
            } else {
                self.process
                    .acp(
                        "session/new",
                        json!({"cwd":external_path(Path::new(&launch.workspace.worktree_path)),"mcpServers":[]}),
                        HANDSHAKE,
                    )
                    .await?
            };
            let id = launch
                .native_session_id
                .clone()
                .or_else(|| result["sessionId"].as_str().map(str::to_owned))
                .ok_or_else(|| anyhow!("ACP omitted its native session identity"))?;
            bounded_identifier(&id)?;
            if self.process.contains_secret(&id) {
                bail!("ACP native session identity contains the active credential")
            }
            let mut options = config_options(&result["configOptions"], &self.process)?;
            let model_option = options
                .iter()
                .find(|o| o.category.as_deref() == Some("model") || o.id == "model")
                .ok_or_else(|| anyhow!("ACP did not advertise a selectable model option"))?;
            let selected = if self.kind == CodeHarnessKind::DeepseekAcp {
                serde_json::to_string(&["stardust-route", captured.route.model.as_str()])?
            } else {
                launch
                    .plugin
                    .custom_launch
                    .as_ref()
                    .and_then(|c| c.model_option_value.clone())
                    .ok_or_else(|| {
                        anyhow!("Custom ACP requires an explicit advertised modelOptionValue")
                    })?
            };
            if !model_option.options.iter().any(|o| o.value == selected) {
                bail!("ACP did not advertise the explicitly selected model");
            }
            let result = self
                .process
                .acp(
                    "session/set_config_option",
                    json!({"sessionId":id,"configId":model_option.id,"value":selected}),
                    HANDSHAKE,
                )
                .await?;
            options = config_options(&result["configOptions"], &self.process)?;
            if !options.iter().any(|o| {
                (o.category.as_deref() == Some("model") || o.id == "model")
                    && o.current_value == selected
            }) {
                bail!("ACP model selection was not acknowledged");
            }
            if let Some(level) = &launch.reasoning {
                let option = options
                    .iter()
                    .find(|o| {
                        o.id == "reasoning_effort" || o.category.as_deref() == Some("thought_level")
                    })
                    .ok_or_else(|| anyhow!("ACP model does not advertise thinking levels"))?;
                if !option.options.iter().any(|o| &o.value == level) {
                    bail!("ACP did not advertise the requested thinking level");
                }
                let result = self
                    .process
                    .acp(
                        "session/set_config_option",
                        json!({"sessionId":id,"configId":option.id,"value":level}),
                        HANDSHAKE,
                    )
                    .await?;
                options = config_options(&result["configOptions"], &self.process)?;
                if !options.iter().any(|o| {
                    (o.id == "reasoning_effort" || o.category.as_deref() == Some("thought_level"))
                        && &o.current_value == level
                }) {
                    bail!("ACP thinking level selection was not acknowledged");
                }
            }
            let mut guard = self.state.lock().unwrap();
            guard.identity.native_session_id = id;
            guard.identity.config_options = options;
        }
        Ok(())
    }
    async fn emit(&self, event: CodeHarnessEventKind) -> Result<()> {
        let turn_id = {
            let state = self.state.lock().unwrap();
            if state.closed
                || state
                    .turn
                    .as_ref()
                    .is_some_and(|t| state.cancelled.contains(&t.id))
            {
                return Ok(());
            }
            state.turn.as_ref().map(|t| t.id.clone())
        };
        let result = (self.observer)(CodeHarnessEvent { turn_id, event }).await;
        if result.is_err() {
            let state = self.state.lock().unwrap();
            if state.closed
                || state
                    .turn
                    .as_ref()
                    .is_some_and(|t| state.cancelled.contains(&t.id))
            {
                return Ok(());
            }
        }
        result.map_err(|e| anyhow!("{}", self.process.redact(&e.to_string())))
    }
    async fn flush_text(&self) -> Result<()> {
        self.flush_text_batch(false).await
    }
    async fn flush_text_final(&self) -> Result<()> {
        self.flush_text_batch(true).await
    }
    async fn flush_text_batch(&self, final_batch: bool) -> Result<()> {
        let text = {
            let mut state = self.state.lock().unwrap();
            if state.closed
                || state
                    .turn
                    .as_ref()
                    .is_some_and(|t| state.cancelled.contains(&t.id))
            {
                if let Some(turn) = state.turn.as_mut() {
                    turn.pending_text.clear()
                }
                return Ok(());
            }
            if let Some(turn) = state.turn.as_mut() {
                let (visible, tail) = self.process.redact_batch(&turn.pending_text, final_batch);
                turn.pending_text = tail;
                visible
            } else {
                String::new()
            }
        };
        if !text.is_empty() {
            self.emit(CodeHarnessEventKind::Text { delta: text })
                .await?
        }
        Ok(())
    }
    async fn delta(&self, text: &str) -> Result<()> {
        let flush = {
            let mut guard = self.state.lock().unwrap();
            let Some(turn) = guard.turn.as_mut() else {
                return Ok(());
            };
            if turn.output_bytes.saturating_add(text.len()) > MAX_CODE_OUTPUT_BYTES {
                bail!("Coding output exceeded 128 KiB; the process was stopped");
            }
            turn.output_bytes += text.len();
            turn.pending_text.push_str(text);
            turn.message_text.push_str(text);
            turn.pending_text.len() >= 4096
        };
        if flush {
            self.flush_text().await?;
        }
        Ok(())
    }
    async fn proposal(&self, id: &str, tool: &str, args: &Value) -> Result<()> {
        bounded_identifier(id)?;
        bounded_identifier(tool)?;
        if self.process.contains_secret(id) || self.process.contains_secret(tool) {
            bail!("Native tool identity contains the active credential")
        }

        self.flush_text().await?;
        let arguments = if let Some(text) = args.as_str() {
            text.into()
        } else {
            serde_json::to_string(args)?
        };
        if self.process.contains_secret(&arguments) {
            bail!("Coding tool arguments contain the active credential; execution was stopped before journaling");
        }
        if arguments.len() > MAX_CODE_ARGUMENT_BYTES {
            bail!("Coding tool arguments exceeded 16 KiB");
        }
        let new = {
            let mut state = self.state.lock().unwrap();
            let Some(turn) = state.turn.as_mut() else {
                return Ok(());
            };
            if let Some(existing) = turn.calls.get(id) {
                if existing.tool != tool || existing.arguments != arguments {
                    bail!("Native tool identity was reused with different arguments");
                }
                false
            } else {
                if turn.calls.len() >= MAX_CODE_TOOLS {
                    bail!("Coding tool count exceeded its bound");
                }
                turn.calls.insert(
                    id.into(),
                    Call {
                        tool: tool.into(),
                        arguments: arguments.clone(),
                        attempted: false,
                        finished: false,
                    },
                );
                true
            }
        };
        if new {
            self.emit(CodeHarnessEventKind::ToolProposal {
                call_id: id.into(),
                tool: tool.into(),
                arguments,
            })
            .await?;
        }
        Ok(())
    }
    async fn attempt(&self, id: &str) -> Result<()> {
        let new = {
            let mut state = self.state.lock().unwrap();
            let Some(turn) = state.turn.as_mut() else {
                return Ok(());
            };
            let call = turn
                .calls
                .get_mut(id)
                .ok_or_else(|| anyhow!("Native tool started without a proposal"))?;
            if call.finished {
                bail!("Native tool started after its terminal receipt");
            }
            let new = !call.attempted;
            call.attempted = true;
            new
        };
        if new {
            self.emit(CodeHarnessEventKind::ToolAttempt { call_id: id.into() })
                .await?;
        }
        Ok(())
    }
    async fn receipt(&self, id: &str, status: CodeToolStatus, output: &str) -> Result<()> {
        self.flush_text().await?;
        let output = self.process.redact(output);
        let new = {
            let mut state = self.state.lock().unwrap();
            let Some(turn) = state.turn.as_mut() else {
                return Ok(());
            };
            if output.len() > MAX_CODE_TOOL_OUTPUT_BYTES
                || turn.tool_output_bytes.saturating_add(output.len())
                    > MAX_CODE_TOOL_AGGREGATE_BYTES
            {
                bail!("Coding tool output exceeded its bound");
            }
            let call = turn
                .calls
                .get_mut(id)
                .ok_or_else(|| anyhow!("Native tool receipt has no proposal"))?;
            let new = !call.finished;
            if new {
                call.finished = true;
                turn.tool_output_bytes += output.len();
            }
            new
        };
        if new {
            self.emit(CodeHarnessEventKind::ToolReceipt {
                call_id: id.into(),
                status,
                output,
            })
            .await?;
        }
        Ok(())
    }
    // ACP can announce a pending call before exposing its input. Buffer that
    // preview until an attempt/permission/receipt supplies the actual args.
    // Native absent arguments stay JSON null; they are never fabricated.
    fn acp_preview(&self, update: &Value) -> Result<String> {
        let id = update["toolCallId"]
            .as_str()
            .ok_or_else(|| anyhow!("ACP tool call omitted ID"))?;
        bounded_identifier(id)?;
        let mut state = self.state.lock().unwrap();
        let turn = state
            .turn
            .as_mut()
            .ok_or_else(|| anyhow!("ACP tool call has no active turn"))?;
        if let Some(call) = turn.calls.get(id) {
            if let Some(args) = update.get("rawInput") {
                let actual = if let Some(value) = args.as_str() {
                    value.into()
                } else {
                    args.to_string()
                };
                if call.arguments != actual {
                    bail!("ACP changed tool arguments after durable proposal");
                }
            }
            return Ok(id.into());
        }
        let title = update["title"].as_str().map(str::to_owned);
        if let Some(title) = &title {
            bounded_identifier(title)?;
        }
        if let Some(arguments) = update.get("rawInput") {
            if arguments.to_string().len() > MAX_CODE_ARGUMENT_BYTES
                || self.process.contains_secret(&arguments.to_string())
            {
                bail!("ACP preview arguments are unsafe or oversized");
            }
        }
        if !turn.pending_calls.contains_key(id) {
            if turn.calls.len() + turn.pending_calls.len() >= MAX_CODE_TOOLS {
                bail!("ACP tool count exceeded its bound");
            }
            turn.pending_calls.insert(
                id.into(),
                PendingCall {
                    tool: title
                        .clone()
                        .ok_or_else(|| anyhow!("ACP initial tool call omitted title"))?,
                    arguments: None,
                },
            );
        }
        let pending = turn.pending_calls.get_mut(id).unwrap();
        if let Some(title) = title {
            pending.tool = title;
        }
        if let Some(arguments) = update.get("rawInput") {
            pending.arguments = Some(arguments.clone());
        }
        Ok(id.into())
    }
    async fn acp_proposal(&self, id: &str) -> Result<()> {
        let pending = {
            let mut state = self.state.lock().unwrap();
            let turn = state
                .turn
                .as_mut()
                .ok_or_else(|| anyhow!("ACP tool has no active turn"))?;
            if turn.calls.contains_key(id) {
                return Ok(());
            }
            turn.pending_calls
                .remove(id)
                .ok_or_else(|| anyhow!("ACP tool update has no pending proposal"))?
        };
        self.proposal(id, &pending.tool, &pending.arguments.unwrap_or(Value::Null))
            .await
    }
    async fn permission(
        &self,
        id: CodeNativeRequestId,
        call_id: &str,
        description: &str,
        options: Vec<CodePermissionOption>,
    ) -> Result<()> {
        self.flush_text().await?;
        if self.process.contains_secret(&id_key(&id)) {
            bail!("Native permission identity contains the active credential")
        }
        let key = id_key(&id);
        {
            let mut state = self.state.lock().unwrap();
            let Some(turn) = state.turn.as_mut() else {
                bail!("Native permission request has no active owned turn")
            };
            if !turn.calls.contains_key(call_id)
                || turn.permissions.len() >= MAX_CODE_TOOLS
                || turn.permissions.contains_key(&key)
            {
                bail!("Native permission request is unbound or duplicated");
            }
            turn.permissions.insert(
                key,
                PendingPermission {
                    id: id.clone(),
                    options: options.clone(),
                },
            );
        }
        self.emit(CodeHarnessEventKind::Permission {
            request_id: id,
            call_id: call_id.into(),
            description: self.process.redact(description),
            options,
        })
        .await
    }
    async fn event(&self, value: Value) -> Result<()> {
        let cancelled = {
            let state = self.state.lock().unwrap();
            state
                .turn
                .as_ref()
                .is_some_and(|t| state.cancelled.contains(&t.id))
        };
        if cancelled {
            if self.kind == CodeHarnessKind::PiRpc && value["type"] == "extension_ui_request" {
                self.process
                    .write(
                        json!({"type":"extension_ui_response","id":value["id"],"cancelled":true}),
                    )
                    .await?;
                return Ok(());
            }
            if self.kind != CodeHarnessKind::PiRpc
                && value["method"] == "session/request_permission"
            {
                self.process.write(json!({"jsonrpc":"2.0","id":value["id"],"result":{"outcome":{"outcome":"cancelled"}}})).await?;
                return Ok(());
            }
            if self.kind != CodeHarnessKind::PiRpc || value["type"] != "agent_settled" {
                return Ok(());
            }
        }
        if self.kind == CodeHarnessKind::PiRpc {
            if value["type"] == "extension_ui_request" {
                if value["method"] != "confirm" || value["title"] != "Stardust code permission" {
                    bail!("Unexpected Pi interactive request; no permission was granted");
                }
                let preview: Value =
                    serde_json::from_str(value["message"].as_str().ok_or_else(|| {
                        anyhow!("Pi confirmation omitted its bound tool preview")
                    })?)?;
                if preview["schema"] != "stardust-code-permission-v1" {
                    bail!("Pi confirmation schema is not the managed gate");
                }
                let id = preview["toolCallId"]
                    .as_str()
                    .ok_or_else(|| anyhow!("Pi confirmation omitted tool ID"))?;
                let tool = preview["toolName"]
                    .as_str()
                    .ok_or_else(|| anyhow!("Pi confirmation omitted tool name"))?;
                if !["write", "edit", "bash", "powershell"].contains(&tool) {
                    bail!("Pi confirmation did not identify an allowed managed effect tool");
                }
                self.proposal(id, tool, &preview["input"]).await?;
                self.attempt(id).await?;
                return self
                    .permission(
                        native_id(&value["id"])?,
                        id,
                        &format!("{tool}: {}", preview["input"]),
                        vec![
                            CodePermissionOption {
                                id: "allow-once".into(),
                                name: "Allow once".into(),
                                kind: "allow_once".into(),
                            },
                            CodePermissionOption {
                                id: "reject-once".into(),
                                name: "Reject".into(),
                                kind: "reject_once".into(),
                            },
                        ],
                    )
                    .await;
            }
            if self.state.lock().unwrap().turn.is_none() {
                return Ok(());
            }
            match value["type"].as_str().unwrap_or("") {
                "message_start" => {
                    if value["message"]["role"] == "assistant" {
                        if let Some(turn) = self.state.lock().unwrap().turn.as_mut() {
                            turn.message_text.clear();
                        }
                    }
                }
                "message_update" => {
                    let e = &value["assistantMessageEvent"];
                    if e["type"] == "text_delta" {
                        self.delta(e["delta"].as_str().unwrap_or("")).await?;
                    }
                }
                "message_end" => {
                    if value["message"]["role"] == "assistant" {
                        let text = text_content(&value["message"]["content"]);
                        let seen = self
                            .state
                            .lock()
                            .unwrap()
                            .turn
                            .as_ref()
                            .unwrap()
                            .message_text
                            .clone();
                        if text.starts_with(&seen) {
                            self.delta(&text[seen.len()..]).await?;
                        } else {
                            bail!("Pi final message did not match streamed text");
                        }
                        let reason = value["message"]["stopReason"]
                            .as_str()
                            .unwrap_or("unknown")
                            .to_owned();
                        self.state
                            .lock()
                            .unwrap()
                            .turn
                            .as_mut()
                            .unwrap()
                            .stop_reason = Some(reason);
                        self.flush_text_final().await?;
                    }
                }
                "tool_execution_start" => {
                    let id = value["toolCallId"]
                        .as_str()
                        .ok_or_else(|| anyhow!("Pi tool start omitted ID"))?;
                    let name = value["toolName"]
                        .as_str()
                        .ok_or_else(|| anyhow!("Pi tool start omitted name"))?;
                    self.proposal(id, name, &value["args"]).await?;
                    self.attempt(id).await?;
                }
                "tool_execution_end" => {
                    let id = value["toolCallId"]
                        .as_str()
                        .ok_or_else(|| anyhow!("Pi receipt omitted ID"))?;
                    let text = text_content(&value["result"]["content"]);
                    let status = if value["isError"] == true {
                        if text.contains("Stardust denied") {
                            CodeToolStatus::NotExecuted
                        } else {
                            CodeToolStatus::Failed
                        }
                    } else {
                        CodeToolStatus::Succeeded
                    };
                    self.receipt(id, status, &text).await?;
                }
                "agent_settled" => {
                    self.flush_text_final().await?;
                    let mut state = self.state.lock().unwrap();
                    let cancelled = state
                        .turn
                        .as_ref()
                        .is_some_and(|t| state.cancelled.contains(&t.id));
                    let turn = state.turn.as_mut().unwrap();
                    let reason = turn.stop_reason.clone().unwrap_or_else(|| "unknown".into());
                    let status = if cancelled || reason == "aborted" {
                        CodeTurnStatus::Cancelled
                    } else if reason == "stop" {
                        CodeTurnStatus::Completed
                    } else {
                        CodeTurnStatus::Failed
                    };
                    let result = CodeHarnessTurnResult {
                        status,
                        stop_reason: Some(reason.clone()),
                        error: if status == CodeTurnStatus::Failed {
                            Some(format!("Pi ended with {reason}"))
                        } else {
                            None
                        },
                    };
                    if let Some(done) = turn.settled.take() {
                        let _ = done.send(Ok(result));
                    }
                }
                _ => {}
            }
        } else {
            if value["method"] == "session/request_permission" {
                let params = &value["params"];
                if params["sessionId"] != self.identity().native_session_id {
                    bail!("ACP permission session identity mismatch");
                }
                let call = params["toolCall"]["toolCallId"]
                    .as_str()
                    .ok_or_else(|| anyhow!("ACP permission omitted tool call ID"))?;
                self.acp_proposal(call).await?;
                let array = params["options"]
                    .as_array()
                    .ok_or_else(|| anyhow!("ACP permission omitted options"))?;
                if array.is_empty() || array.len() > 8 {
                    bail!("ACP permission options exceeded their bound");
                }
                let mut options = vec![];
                for option in array {
                    let id = option["optionId"]
                        .as_str()
                        .ok_or_else(|| anyhow!("ACP permission option omitted ID"))?;
                    bounded_identifier(id)?;
                    if options.iter().any(|o: &CodePermissionOption| o.id == id) {
                        bail!("ACP permission options are ambiguous");
                    }
                    let name = option["name"].as_str().unwrap_or(id);
                    let kind = option["kind"].as_str().unwrap_or("");
                    if name.len() > 512 || !matches!(kind, "allow_once" | "reject_once") {
                        bail!("Only one-shot native ACP permissions are supported");
                    }
                    options.push(CodePermissionOption {
                        id: id.into(),
                        name: self.process.redact(name),
                        kind: kind.into(),
                    });
                }
                self.permission(
                    native_id(&value["id"])?,
                    call,
                    &format!("Permission for tool call {call}"),
                    options,
                )
                .await?;
            } else if value.get("method").is_some() && value.get("id").is_some() {
                self.process.write(json!({"jsonrpc":"2.0","id":value["id"],"error":{"code":-32601,"message":"Stardust does not provide this client capability"}})).await?;
            } else if value["method"] == "session/update" {
                let params = &value["params"];
                if params["sessionId"] != self.identity().native_session_id {
                    return Ok(());
                }
                let update = &params["update"];
                if self.state.lock().unwrap().turn.is_none() {
                    return Ok(());
                }
                match update["sessionUpdate"].as_str().unwrap_or("") {
                    "agent_message_chunk" => {
                        if update["content"]["type"] == "text" {
                            self.delta(update["content"]["text"].as_str().unwrap_or(""))
                                .await?;
                        }
                    }
                    "tool_call" | "tool_call_update" => {
                        let id = self.acp_preview(update)?;
                        match update["status"].as_str().unwrap_or("pending") {
                            "in_progress" => {
                                self.acp_proposal(&id).await?;
                                self.attempt(&id).await?;
                            }
                            "completed" | "failed" => {
                                self.acp_proposal(&id).await?;
                                self.receipt(
                                    &id,
                                    if update["status"] == "completed" {
                                        CodeToolStatus::Succeeded
                                    } else {
                                        CodeToolStatus::Failed
                                    },
                                    &text_content(&update["content"]),
                                )
                                .await?;
                            }
                            _ => {}
                        }
                    }
                    "config_option_update" => {
                        let options = config_options(&update["configOptions"], &self.process)?;
                        self.state.lock().unwrap().identity.config_options = options.clone();
                        self.emit(CodeHarnessEventKind::Config { options }).await?;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
    async fn fail(&self, error: anyhow::Error) {
        let text = self.process.redact(&error.to_string());
        let unexpected = {
            let mut state = self.state.lock().unwrap();
            let unexpected = !state.closed;
            state.closed = true;
            if let Some(turn) = state.turn.as_mut() {
                if let Some(done) = turn.settled.take() {
                    let _ = done.send(Err(anyhow!("{text}")));
                }
            }
            unexpected
        };
        let exit_code = if text.contains("stdout closed") || text.contains("event pipe ended") {
            self.process.unexpected_exit_status().await
        } else {
            self.process.terminate().await;
            None
        };
        if unexpected {
            let turn_id = self
                .state
                .lock()
                .unwrap()
                .turn
                .as_ref()
                .map(|t| t.id.clone());
            let _ = (self.observer)(CodeHarnessEvent {
                turn_id,
                event: CodeHarnessEventKind::ProcessExit {
                    exit_code,
                    message: format!("Harness process exited unexpectedly ({exit_code:?}): {text}"),
                },
            })
            .await;
        }
    }
}
impl CodeHarnessConnection for NativeConnection {
    fn identity(&self) -> CodeHarnessIdentity {
        self.state.lock().unwrap().identity.clone()
    }
    fn prompt<'a>(
        &'a self,
        turn_id: &'a str,
        prompt: &'a str,
    ) -> BoxFuture<'a, crate::Result<CodeHarnessTurnResult>> {
        async move {
        let admission=self.admission.lock().await;
        let(done,settled)=oneshot::channel();
        {let mut state=self.state.lock().unwrap();if state.closed{return Err(AppError::Other("Coding process is closed".into()));}if state.cancelled.contains(turn_id){return Ok(CodeHarnessTurnResult{status:CodeTurnStatus::Cancelled,stop_reason:Some("cancelled_before_admission".into()),error:None});}if state.turn.is_some(){return Err(AppError::Other("Coding process already has an active turn".into()));}state.turn=Some(TurnState{id:turn_id.into(),calls:HashMap::new(),pending_calls:HashMap::new(),permissions:HashMap::new(),output_bytes:0,tool_output_bytes:0,pending_text:String::new(),message_text:String::new(),stop_reason:None,settled:Some(done)});}
        let request=if self.kind==CodeHarnessKind::PiRpc{json!({"type":"prompt","message":prompt})}else{json!({"jsonrpc":"2.0","method":"session/prompt","params":{"sessionId":self.identity().native_session_id,"prompt":[{"type":"text","text":prompt}]}})};
        let pending=match self.process.begin_request(request).await{Ok(p)=>p,Err(e)=>{self.state.lock().unwrap().turn=None;return Err(app(e));}};drop(admission);
        let execution=async {
            let response=pending.wait(Duration::from_secs(self.timeout)).await?;
            if self.kind==CodeHarnessKind::PiRpc {
                if response["success"]!=true||response["command"]!="prompt"{bail!("Pi did not accept the prompt: {}",self.process.redact(&response["error"].to_string()));}
                match response["data"]["disposition"].as_str() {
                    Some("handled") => Ok(CodeHarnessTurnResult{status:CodeTurnStatus::Completed,stop_reason:Some("handled".into()),error:None}),
                    Some("queued") => Err(anyhow!("Pi unexpectedly queued a prompt in an owned idle session")),
                    Some("started") | None => settled.await.map_err(|_|anyhow!("Pi settlement channel closed"))?,
                    Some(_) => Err(anyhow!("Pi returned an unknown prompt disposition")),
                }
            }else {
                if response.get("error").is_some(){bail!("ACP turn failed: {}",self.process.redact(&response["error"].to_string()));}
                // The transport's fallible observer barrier commits every
                // earlier update before delivering this terminal response.
                self.flush_text_final().await?;
                let reason=response["result"]["stopReason"].as_str().unwrap_or("unknown").to_owned();let cancelled=self.state.lock().unwrap().cancelled.contains(turn_id);
                let status=if cancelled||reason=="cancelled"{CodeTurnStatus::Cancelled}else if reason=="end_turn"{CodeTurnStatus::Completed}else{CodeTurnStatus::Failed};
                Ok(CodeHarnessTurnResult{status,stop_reason:Some(reason.clone()),error:if status==CodeTurnStatus::Failed{Some(format!("ACP ended with {reason}"))}else{None}})
            }
        };
        let result=match tokio::time::timeout(Duration::from_secs(self.timeout),execution).await{Ok(r)=>r,Err(_)=>Err(anyhow!("Coding turn timed out; the process was stopped"))};
        if let Err(error)=&result{self.fail(anyhow!("{}",error)).await;}
        self.state.lock().unwrap().turn=None;result.map_err(app)
    }.boxed()
    }
    fn cancel_turn<'a>(&'a self, turn_id: &'a str) -> BoxFuture<'a, crate::Result<()>> {
        // Fence callbacks/admission synchronously when the port is called,
        // before waiting for a pipe/admission lock or polling its future.
        let fenced = {
            let mut state = self.state.lock().unwrap();
            if state.cancelled.len() >= MAX_CODE_TURNS && !state.cancelled.contains(turn_id) {
                false
            } else {
                state.cancelled.insert(turn_id.into());
                true
            }
        };
        async move {
        if !fenced{return Err(AppError::Other("Cancelled turn fence is full".into()));}
        let _admission=self.admission.lock().await;let active=self.state.lock().unwrap().turn.as_ref().is_some_and(|t|t.id==turn_id);
        if !active{return Ok(())}
        if self.kind==CodeHarnessKind::PiRpc{self.process.pi("clear_queue",json!({}),Duration::from_secs(10)).await.map_err(app)?;self.process.pi("abort",json!({}),Duration::from_secs(20)).await.map_err(app)?;}
        else{self.process.write(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":self.identity().native_session_id}})).await.map_err(app)?;}Ok(())
    }.boxed()
    }
    fn answer_permission<'a>(
        &'a self,
        request_id: &'a CodeNativeRequestId,
        option_id: &'a str,
    ) -> BoxFuture<'a, crate::Result<()>> {
        async move {
        let _admission=self.admission.lock().await;
        {let mut state=self.state.lock().unwrap();if state.closed{return Err(AppError::Other("Coding process is closed".into()));}let cancelled=state.turn.as_ref().is_some_and(|t|state.cancelled.contains(&t.id));if cancelled{return Err(AppError::Other("Permission belongs to a cancelled turn".into()));}
            let turn=state.turn.as_mut().ok_or_else(||AppError::Other("Permission has no active turn".into()))?;let key=id_key(request_id);let permission=turn.permissions.get(&key).ok_or_else(||AppError::Other("Permission is stale or already consumed".into()))?;
            if &permission.id!=request_id||!permission.options.iter().any(|o|o.id==option_id){return Err(AppError::Other("Permission option is not advertised by this exact request".into()));}turn.permissions.remove(&key);}
        let reply=if self.kind==CodeHarnessKind::PiRpc{json!({"type":"extension_ui_response","id":id_value(request_id),"confirmed":option_id=="allow-once"})}else{json!({"jsonrpc":"2.0","id":id_value(request_id),"result":{"outcome":{"outcome":"selected","optionId":option_id}}})};self.process.write(reply).await.map_err(app)
    }.boxed()
    }
    fn close<'a>(&'a self) -> BoxFuture<'a, crate::Result<()>> {
        async move {
            let _admission = self.admission.lock().await;
            {
                let mut state = self.state.lock().unwrap();
                state.closed = true;
                if let Some(turn) = state.turn.as_ref() {
                    let id = turn.id.clone();
                    state.cancelled.insert(id);
                }
            }
            if self.kind != CodeHarnessKind::PiRpc && !self.identity().native_session_id.is_empty()
            {
                let _ = self
                    .process
                    .acp(
                        "session/close",
                        json!({"sessionId":self.identity().native_session_id}),
                        Duration::from_secs(10),
                    )
                    .await;
            }
            self.process.close().await.map_err(app)
        }
        .boxed()
    }
}
