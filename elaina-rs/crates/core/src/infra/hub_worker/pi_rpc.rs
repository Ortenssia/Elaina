//! Pi's RPC mode: JSON lines with typed commands and events. Effects pass
//! through `PERMISSION_EXTENSION`, which turns every write, edit or shell
//! call into a confirmation request this adapter reports as a permission.
use super::{
    connection::{native_id, text_content, WorkerConnection, HANDSHAKE},
    paths::{external_path, require_owned_native_path},
};
use crate::interface::hub_worker::*;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::{path::Path, time::Duration};
use tokio::sync::oneshot;

/// The extension a Pi launch loads explicitly (with automatic extensions
/// disabled). Every effect call gets its own confirmation request.
pub(crate) const PERMISSION_EXTENSION: &str = r#"export default function(pi) {
 const readOnly=new Set(['read','grep','find','ls']);
 const effects=new Set(['write','edit','bash','powershell']);
 pi.on('tool_call',async(event,ctx)=>{
  if(readOnly.has(event.toolName))return;
  if(!effects.has(event.toolName))return {block:true,reason:'Stardust denied an unknown tool'};
  const message=JSON.stringify({schema:'stardust-code-permission-v1',toolCallId:event.toolCallId,toolName:event.toolName,input:event.input});
  if(Buffer.byteLength(message,'utf8')>16384)return {block:true,reason:'Stardust denied oversized tool arguments'};
  const confirmed=await ctx.ui.confirm('Stardust code permission',message,{signal:ctx.signal,timeout:300000});
  return confirmed?undefined:{block:true,reason:'Stardust denied this operation'};
 });
 pi.on('user_bash',()=>{throw new Error('Stardust direct shell commands are disabled; use the reviewed tool flow');});
}
"#;
const CONFIRM_TITLE: &str = "Stardust code permission";
const ALLOW: &str = "allow-once";
const THINKING_LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

pub(super) async fn configure(this: &WorkerConnection, launch: &WorkerLaunch) -> Result<()> {
    let WorkerProtocol::PiRpc {
        model,
        session_root,
    } = &launch.protocol
    else {
        bail!("Not a Pi launch");
    };
    let state = this.process.pi("get_state", json!({}), HANDSHAKE).await?;
    if let Some(model) = model {
        if state["model"]["provider"] != model.provider.as_str()
            || state["model"]["id"] != model.id.as_str()
        {
            bail!("Pi did not activate the configured model");
        }
    }
    if let Some(level) = &launch.reasoning {
        if !THINKING_LEVELS.contains(&level.as_str()) {
            bail!("Unsupported Pi thinking level");
        }
        this.process
            .pi("set_thinking_level", json!({"level": level}), HANDSHAKE)
            .await?;
        let actual = this.process.pi("get_state", json!({}), HANDSHAKE).await?;
        if actual["thinkingLevel"] != level.as_str() {
            bail!("Pi did not accept the requested thinking level");
        }
    }
    let file = state["sessionFile"]
        .as_str()
        .ok_or_else(|| anyhow!("Pi omitted its durable session file"))?;
    let file = Path::new(file);
    if !file.is_absolute() || this.process.contains_secret(&file.to_string_lossy()) {
        bail!("Pi's session file must be an absolute path");
    }
    if let Some(root) = session_root {
        require_owned_native_path(file, root)?;
    }
    if let Some(resumed) = &launch.resume {
        if Path::new(resumed).canonicalize()? != file.canonicalize()? {
            bail!("Pi did not resume the requested session");
        }
    }
    this.state.lock().unwrap().identity.native_session_id =
        external_path(file).to_string_lossy().into();
    Ok(())
}

pub(super) fn prompt_request(text: &str) -> Value {
    json!({"type": "prompt", "message": text})
}

pub(super) async fn settle(
    this: &WorkerConnection,
    response: &Value,
    settled: oneshot::Receiver<Result<WorkerTurnResult>>,
) -> Result<WorkerTurnResult> {
    if response["success"] != true || response["command"] != "prompt" {
        bail!(
            "Pi did not accept the prompt: {}",
            this.process.redact(&response["error"].to_string())
        );
    }
    match response["data"]["disposition"].as_str() {
        Some("handled") => Ok(WorkerTurnResult {
            outcome: WorkerTurnOutcome::Completed,
            stop_reason: Some("handled".into()),
            error: None,
        }),
        Some("queued") => Err(anyhow!("Pi queued a prompt in an idle owned session")),
        Some("started") | None => settled
            .await
            .map_err(|_| anyhow!("Pi's settlement channel closed"))?,
        Some(_) => Err(anyhow!("Pi returned an unknown prompt disposition")),
    }
}

pub(super) async fn cancel(this: &WorkerConnection) -> Result<()> {
    this.process
        .pi("clear_queue", json!({}), Duration::from_secs(10))
        .await?;
    this.process
        .pi("abort", json!({}), Duration::from_secs(20))
        .await?;
    Ok(())
}

pub(super) fn answer(request_id: &WorkerRequestId, option_id: &str) -> Value {
    json!({
        "type": "extension_ui_response",
        "id": super::connection::id_value(request_id),
        "confirmed": option_id == ALLOW
    })
}

/// While the turn is cancelled: refuse confirmations and let only the
/// settlement through. Returns whether the event was handled here.
pub(super) async fn cancelled_event(this: &WorkerConnection, value: &Value) -> Result<bool> {
    if value["type"] == "extension_ui_request" {
        this.process
            .write(json!({"type": "extension_ui_response", "id": value["id"], "cancelled": true}))
            .await?;
        return Ok(true);
    }
    Ok(value["type"] != "agent_settled")
}

pub(super) async fn event(this: &WorkerConnection, value: Value) -> Result<()> {
    if value["type"] == "extension_ui_request" {
        return confirmation(this, &value).await;
    }
    if this.state.lock().unwrap().turn.is_none() {
        return Ok(());
    }
    match value["type"].as_str().unwrap_or("") {
        "message_start" => {
            if value["message"]["role"] == "assistant" {
                if let Some(turn) = this.state.lock().unwrap().turn.as_mut() {
                    turn.message_text.clear();
                }
            }
        }
        "message_update" => {
            let update = &value["assistantMessageEvent"];
            if update["type"] == "text_delta" {
                this.delta(update["delta"].as_str().unwrap_or("")).await?;
            }
        }
        "message_end" => {
            if value["message"]["role"] == "assistant" {
                let text = text_content(&value["message"]["content"]);
                let seen = this
                    .state
                    .lock()
                    .unwrap()
                    .turn
                    .as_ref()
                    .map(|turn| turn.message_text.clone())
                    .unwrap_or_default();
                match text.strip_prefix(seen.as_str()) {
                    Some(rest) => this.delta(rest).await?,
                    None => bail!("Pi's final message did not match its streamed text"),
                }
                let reason = value["message"]["stopReason"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_owned();
                if let Some(turn) = this.state.lock().unwrap().turn.as_mut() {
                    turn.stop_reason = Some(reason);
                }
                this.flush_text_final().await?;
            }
        }
        "tool_execution_start" => {
            let id = value["toolCallId"]
                .as_str()
                .ok_or_else(|| anyhow!("Pi's tool start omitted its id"))?;
            let name = value["toolName"]
                .as_str()
                .ok_or_else(|| anyhow!("Pi's tool start omitted its name"))?;
            this.tool_start(id, name, &value["args"]).await?;
        }
        "tool_execution_end" => {
            let id = value["toolCallId"]
                .as_str()
                .ok_or_else(|| anyhow!("Pi's tool end omitted its id"))?;
            let text = text_content(&value["result"]["content"]);
            let outcome = if value["isError"] == true {
                if text.contains("Stardust denied") {
                    WorkerToolOutcome::NotExecuted
                } else {
                    WorkerToolOutcome::Failed
                }
            } else {
                WorkerToolOutcome::Succeeded
            };
            this.tool_end(id, outcome, &text).await?;
        }
        "agent_settled" => {
            this.flush_text_final().await?;
            let mut state = this.state.lock().unwrap();
            let cancelled = state.turn_cancelled();
            let Some(turn) = state.turn.as_mut() else {
                return Ok(());
            };
            let reason = turn.stop_reason.clone().unwrap_or_else(|| "unknown".into());
            let outcome = if cancelled || reason == "aborted" {
                WorkerTurnOutcome::Cancelled
            } else if reason == "stop" {
                WorkerTurnOutcome::Completed
            } else {
                WorkerTurnOutcome::Failed
            };
            let result = WorkerTurnResult {
                outcome,
                stop_reason: Some(reason.clone()),
                error: (outcome == WorkerTurnOutcome::Failed)
                    .then(|| format!("Pi ended with {reason}")),
            };
            if let Some(done) = turn.settled.take() {
                let _ = done.send(Ok(result));
            }
        }
        _ => {}
    }
    Ok(())
}

/// The permission extension's confirmation: the call starts (announced with
/// its input) and its permission request opens.
async fn confirmation(this: &WorkerConnection, value: &Value) -> Result<()> {
    if value["method"] != "confirm" || value["title"] != CONFIRM_TITLE {
        bail!("Pi sent an unexpected interactive request; nothing was granted");
    }
    let preview: Value = serde_json::from_str(
        value["message"]
            .as_str()
            .ok_or_else(|| anyhow!("Pi's confirmation omitted its tool preview"))?,
    )?;
    if preview["schema"] != "stardust-code-permission-v1" {
        bail!("Pi's confirmation does not come from the permission extension");
    }
    let id = preview["toolCallId"]
        .as_str()
        .ok_or_else(|| anyhow!("Pi's confirmation omitted the tool id"))?;
    let tool = preview["toolName"]
        .as_str()
        .ok_or_else(|| anyhow!("Pi's confirmation omitted the tool name"))?;
    if !["write", "edit", "bash", "powershell"].contains(&tool) {
        bail!("Pi's confirmation names a tool the extension does not gate");
    }
    this.tool_start(id, tool, &preview["input"]).await?;
    this.permission(
        native_id(&value["id"])?,
        id,
        &format!("{tool}: {}", preview["input"]),
        vec![
            WorkerOption {
                id: ALLOW.into(),
                name: "Allow once".into(),
                kind: "allow_once".into(),
            },
            WorkerOption {
                id: "reject-once".into(),
                name: "Reject".into(),
                kind: "reject_once".into(),
            },
        ],
    )
    .await
}
