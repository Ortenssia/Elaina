//! The Agent Client Protocol, version 1: JSON-RPC over standard input and
//! output. The client offers no file system or terminal; the agent uses its
//! own tools and asks for permission through `session/request_permission`.
use super::{
    connection::{
        bounded_identifier, id_value, native_id, text_content, PendingCall, WorkerConnection,
        HANDSHAKE,
    },
    paths::external_path,
    process::JsonProcess,
};
use crate::interface::hub_worker::*;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::{collections::HashSet, time::Duration};

pub(super) const PROTOCOL_VERSION: u64 = 1;
const MAX_CONFIG_OPTIONS: usize = 16;
const MAX_CONFIG_CHOICES: usize = 128;
const MAX_PERMISSION_OPTIONS: usize = 16;

/// What the agent advertised at `initialize`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Capabilities {
    pub load: bool,
    pub resume: bool,
    pub close: bool,
}

pub(super) fn initialize_request() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
        "clientInfo": {"name": "Stardust", "version": "1"}
    })
}

/// Checks the agent's `initialize` result and reads its session capabilities.
pub(super) fn capabilities(initialized: &Value) -> Result<Capabilities> {
    if initialized["protocolVersion"] != PROTOCOL_VERSION {
        bail!("The agent does not speak ACP protocol version 1");
    }
    let agent = &initialized["agentCapabilities"];
    let session = &agent["sessionCapabilities"];
    Ok(Capabilities {
        load: agent["loadSession"] == true,
        resume: session.get("resume").is_some_and(|v| !v.is_null()),
        close: session.get("close").is_some_and(|v| !v.is_null()),
    })
}

fn model_option(option: &WorkerConfigOption) -> bool {
    option.category.as_deref() == Some("model") || option.id == "model"
}
fn reasoning_option(option: &WorkerConfigOption) -> bool {
    option.id == "reasoning_effort" || option.category.as_deref() == Some("thought_level")
}

pub(super) async fn configure(this: &WorkerConnection, launch: &WorkerLaunch) -> Result<()> {
    let WorkerProtocol::Acp { model_value } = &launch.protocol else {
        bail!("Not an ACP launch");
    };
    let initialized = this
        .process
        .acp("initialize", initialize_request(), HANDSHAKE)
        .await?;
    let capabilities = capabilities(&initialized)?;
    *this.acp.lock().unwrap() = capabilities;
    let cwd = external_path(&launch.workspace);
    let result = match &launch.resume {
        Some(id) => {
            bounded_identifier(id)?;
            let params = json!({"sessionId": id, "cwd": cwd, "mcpServers": []});
            let method = if capabilities.resume {
                "session/resume"
            } else if capabilities.load {
                "session/load"
            } else {
                bail!("The agent cannot resume sessions");
            };
            this.process.acp(method, params, HANDSHAKE).await?
        }
        None => {
            this.process
                .acp(
                    "session/new",
                    json!({"cwd": cwd, "mcpServers": []}),
                    HANDSHAKE,
                )
                .await?
        }
    };
    let id = launch
        .resume
        .clone()
        .or_else(|| result["sessionId"].as_str().map(str::to_owned))
        .ok_or_else(|| anyhow!("The agent omitted its session id"))?;
    bounded_identifier(&id)?;
    if this.process.contains_secret(&id) {
        bail!("The agent's session id contains the active credential")
    }
    let mut options = config_options(&result["configOptions"], &this.process)?;
    if let Some(selected) = model_value {
        options = select(this, &id, &options, model_option, selected, "model").await?;
    }
    if let Some(level) = &launch.reasoning {
        options = select(
            this,
            &id,
            &options,
            reasoning_option,
            level,
            "thinking level",
        )
        .await?;
    }
    let mut state = this.state.lock().unwrap();
    state.identity.native_session_id = id;
    state.identity.config_options = options;
    Ok(())
}

/// Selects an advertised value of the option `matches` finds and checks the
/// agent acknowledged it. Returns the options the agent reports afterwards.
async fn select(
    this: &WorkerConnection,
    session: &str,
    options: &[WorkerConfigOption],
    matches: fn(&WorkerConfigOption) -> bool,
    value: &str,
    what: &str,
) -> Result<Vec<WorkerConfigOption>> {
    let option = options
        .iter()
        .find(|option| matches(option))
        .ok_or_else(|| anyhow!("The agent does not offer a {what} option"))?;
    if !option.options.iter().any(|choice| choice.value == value) {
        bail!("The agent does not offer the requested {what}");
    }
    let result = this
        .process
        .acp(
            "session/set_config_option",
            json!({"sessionId": session, "configId": option.id, "value": value}),
            HANDSHAKE,
        )
        .await?;
    let updated = config_options(&result["configOptions"], &this.process)?;
    if !updated
        .iter()
        .any(|option| matches(option) && option.current_value == value)
    {
        bail!("The agent did not acknowledge the {what}");
    }
    Ok(updated)
}

pub(super) fn config_options(
    value: &Value,
    process: &JsonProcess,
) -> Result<Vec<WorkerConfigOption>> {
    let Some(array) = value.as_array() else {
        return Ok(vec![]);
    };
    if array.len() > MAX_CONFIG_OPTIONS {
        bail!("The agent advertised too many configuration options");
    }
    let mut ids = HashSet::new();
    let mut result = vec![];
    for option in array {
        if option["type"].as_str().is_some_and(|kind| kind != "select") {
            continue;
        }
        let id = option["id"]
            .as_str()
            .ok_or_else(|| anyhow!("A configuration option omitted its id"))?;
        bounded_identifier(id)?;
        if process.contains_secret(id) {
            bail!("A configuration option id contains the active credential")
        }
        if !ids.insert(id) {
            bail!("Configuration option ids are ambiguous");
        }
        let name = option["name"].as_str().unwrap_or(id);
        let current = option["currentValue"].as_str().unwrap_or("");
        if current.len() > 2048 || name.len() > 256 || process.redact(current) != current {
            bail!("A configuration option holds an unsafe or oversized value");
        }
        let mut choices = vec![];
        add_choices(
            option["options"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            None,
            &mut choices,
            process,
        )?;
        result.push(WorkerConfigOption {
            id: id.into(),
            name: process.redact(name),
            category: option["category"].as_str().map(|s| process.redact(s)),
            current_value: current.into(),
            options: choices,
        });
    }
    Ok(result)
}

fn add_choices(
    values: &[Value],
    group: Option<&str>,
    out: &mut Vec<WorkerConfigChoice>,
    process: &JsonProcess,
) -> Result<()> {
    for choice in values {
        if let Some(nested) = choice["options"].as_array() {
            if group.is_some() {
                bail!("Configuration choice groups must not nest");
            }
            add_choices(
                nested,
                choice["name"].as_str().or_else(|| choice["group"].as_str()),
                out,
                process,
            )?;
            continue;
        }
        let value = choice["value"]
            .as_str()
            .ok_or_else(|| anyhow!("A configuration choice omitted its value"))?;
        let name = choice["name"].as_str().unwrap_or(value);
        if out.len() >= MAX_CONFIG_CHOICES
            || value.len() > 2048
            || name.len() > 256
            || process.redact(value) != value
            || out.iter().any(|existing| existing.value == value)
        {
            bail!("Configuration choices are unsafe, oversized or ambiguous");
        }
        out.push(WorkerConfigChoice {
            value: value.into(),
            name: process.redact(name),
            group: group.map(|s| process.redact(s)),
        });
    }
    Ok(())
}

pub(super) fn prompt_request(session: &str, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "session/prompt",
        "params": {"sessionId": session, "prompt": [{"type": "text", "text": text}]}
    })
}

pub(super) async fn settle(
    this: &WorkerConnection,
    turn_id: &str,
    response: &Value,
) -> Result<WorkerTurnResult> {
    if response.get("error").is_some() {
        bail!(
            "The agent failed the turn: {}",
            this.process.redact(&response["error"].to_string())
        );
    }
    // The transport's observer barrier has delivered every earlier update
    // before this response arrives.
    this.flush_text_final().await?;
    let reason = response["result"]["stopReason"]
        .as_str()
        .unwrap_or("unknown")
        .to_owned();
    let cancelled = this.state.lock().unwrap().cancelled.contains(turn_id);
    let outcome = if cancelled || reason == "cancelled" {
        WorkerTurnOutcome::Cancelled
    } else if reason == "end_turn" {
        WorkerTurnOutcome::Completed
    } else {
        WorkerTurnOutcome::Failed
    };
    Ok(WorkerTurnResult {
        outcome,
        stop_reason: Some(reason.clone()),
        error: (outcome == WorkerTurnOutcome::Failed)
            .then(|| format!("The agent ended with {reason}")),
    })
}

pub(super) async fn cancel(this: &WorkerConnection) -> Result<()> {
    this.process
        .write(json!({
            "jsonrpc": "2.0",
            "method": "session/cancel",
            "params": {"sessionId": this.identity_session()}
        }))
        .await
}

pub(super) fn answer(request_id: &WorkerRequestId, option_id: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id_value(request_id),
        "result": {"outcome": {"outcome": "selected", "optionId": option_id}}
    })
}

/// Closes the session when the agent supports it; the process closes anyway.
pub(super) async fn close_session(this: &WorkerConnection) {
    let session = this.identity_session();
    if this.acp.lock().unwrap().close && !session.is_empty() {
        let _ = this
            .process
            .acp(
                "session/close",
                json!({"sessionId": session}),
                Duration::from_secs(10),
            )
            .await;
    }
}

/// While the turn is cancelled: answer permission requests as cancelled and
/// drop every other update. Returns whether the event was handled here.
pub(super) async fn cancelled_event(this: &WorkerConnection, value: &Value) -> Result<bool> {
    if value["method"] == "session/request_permission" {
        this.process
            .write(json!({
                "jsonrpc": "2.0",
                "id": value["id"],
                "result": {"outcome": {"outcome": "cancelled"}}
            }))
            .await?;
    }
    Ok(true)
}

pub(super) async fn event(this: &WorkerConnection, value: Value) -> Result<()> {
    if value["method"] == "session/request_permission" {
        return permission(this, &value).await;
    }
    if value.get("method").is_some() && value.get("id").is_some() {
        // A request for a client capability we did not offer.
        return this
            .process
            .write(json!({
                "jsonrpc": "2.0",
                "id": value["id"],
                "error": {"code": -32601, "message": "Stardust does not provide this client capability"}
            }))
            .await;
    }
    if value["method"] != "session/update" {
        return Ok(());
    }
    let params = &value["params"];
    if params["sessionId"] != this.identity_session().as_str() {
        return Ok(());
    }
    if this.state.lock().unwrap().turn.is_none() {
        return Ok(());
    }
    let update = &params["update"];
    match update["sessionUpdate"].as_str().unwrap_or("") {
        "agent_message_chunk" => {
            if update["content"]["type"] == "text" {
                this.delta(update["content"]["text"].as_str().unwrap_or(""))
                    .await?;
            }
        }
        "tool_call" | "tool_call_update" => {
            let id = preview(this, update)?;
            match update["status"].as_str().unwrap_or("pending") {
                "in_progress" => start(this, &id).await?,
                status @ ("completed" | "failed") => {
                    start(this, &id).await?;
                    let outcome = if status == "completed" {
                        WorkerToolOutcome::Succeeded
                    } else {
                        WorkerToolOutcome::Failed
                    };
                    this.tool_end(&id, outcome, &text_content(&update["content"]))
                        .await?;
                }
                _ => {}
            }
        }
        "config_option_update" => {
            let options = config_options(&update["configOptions"], &this.process)?;
            this.state.lock().unwrap().identity.config_options = options.clone();
            this.emit(WorkerEvent::Config { options }).await?;
        }
        _ => {}
    }
    Ok(())
}

async fn permission(this: &WorkerConnection, value: &Value) -> Result<()> {
    let params = &value["params"];
    if params["sessionId"] != this.identity_session().as_str() {
        bail!("A permission request names another session");
    }
    let call = params["toolCall"]["toolCallId"]
        .as_str()
        .ok_or_else(|| anyhow!("A permission request omitted its tool call"))?;
    // The request may carry the call's latest title and input.
    preview(this, &params["toolCall"])?;
    start(this, call).await?;
    let array = params["options"]
        .as_array()
        .ok_or_else(|| anyhow!("A permission request omitted its options"))?;
    if array.is_empty() || array.len() > MAX_PERMISSION_OPTIONS {
        bail!("A permission request has too few or too many options");
    }
    let mut options: Vec<WorkerOption> = vec![];
    for option in array {
        let id = option["optionId"]
            .as_str()
            .ok_or_else(|| anyhow!("A permission option omitted its id"))?;
        bounded_identifier(id)?;
        if options.iter().any(|existing| existing.id == id) {
            bail!("Permission option ids are ambiguous");
        }
        let name = option["name"].as_str().unwrap_or(id);
        let kind = option["kind"].as_str().unwrap_or("");
        if name.len() > 512 || kind.len() > 64 {
            bail!("A permission option is oversized");
        }
        options.push(WorkerOption {
            id: id.into(),
            name: this.process.redact(name),
            kind: kind.into(),
        });
    }
    let title = params["toolCall"]["title"]
        .as_str()
        .map(|title| this.process.redact(title))
        .unwrap_or_else(|| format!("tool call {call}"));
    this.permission(
        native_id(&value["id"])?,
        call,
        &format!("Permission for {title}"),
        options,
    )
    .await
}

/// ACP may announce a call before its input. Keep that preview until the
/// call starts, asks for permission or ends; absent input stays JSON null.
fn preview(this: &WorkerConnection, update: &Value) -> Result<String> {
    let id = update["toolCallId"]
        .as_str()
        .ok_or_else(|| anyhow!("A tool call omitted its id"))?;
    bounded_identifier(id)?;
    let input = update.get("rawInput");
    if let Some(input) = input {
        if this.process.contains_secret(&input.to_string()) {
            bail!("A tool call's input contains the active credential");
        }
    }
    let title = update["title"].as_str();
    if let Some(title) = title {
        bounded_identifier(title)?;
    }
    let mut state = this.state.lock().unwrap();
    let turn = state
        .turn
        .as_mut()
        .ok_or_else(|| anyhow!("A tool call arrived outside a turn"))?;
    if let Some(started) = turn.started_input(id) {
        if let Some(input) = input {
            let actual = input
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| input.to_string());
            if started != actual {
                bail!("The agent changed a tool call's input after announcing it");
            }
        }
        return Ok(id.into());
    }
    if turn.pending_calls.len() >= MAX_WORKER_CALLS_PER_TURN {
        bail!("A worker turn exceeded its tool call bound");
    }
    let pending = turn.pending_calls.entry(id.into()).or_insert(PendingCall {
        tool: String::new(),
        input: None,
    });
    if let Some(title) = title {
        pending.tool = title.into();
    }
    if let Some(input) = input {
        pending.input = Some(input.clone());
    }
    Ok(id.into())
}

/// Starts a previewed call; a call that already started stays as it was.
async fn start(this: &WorkerConnection, id: &str) -> Result<()> {
    let pending = {
        let mut state = this.state.lock().unwrap();
        let turn = state
            .turn
            .as_mut()
            .ok_or_else(|| anyhow!("A tool call arrived outside a turn"))?;
        if turn.started_input(id).is_some() {
            return Ok(());
        }
        turn.pending_calls
            .remove(id)
            .ok_or_else(|| anyhow!("A tool update names a call the agent never announced"))?
    };
    if pending.tool.is_empty() {
        bail!("A tool call started without a title");
    }
    this.tool_start(id, &pending.tool, &pending.input.unwrap_or(Value::Null))
        .await
}

impl WorkerConnection {
    fn identity_session(&self) -> String {
        self.state
            .lock()
            .unwrap()
            .identity
            .native_session_id
            .clone()
    }
}
