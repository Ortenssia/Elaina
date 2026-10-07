//! Hidden acceptance of the Coding Hub as chat tools: an assistant made from
//! the conductor preset lists plugins, creates a task (allowed once), reads
//! it, answers its permission request (allowed always), reads the diff and
//! merges (allowed once), each through a real chat answer whose loopback
//! model scripts the calls. This executable is the worker plugin, on a fresh
//! repository in the disposable root.
use super::stardust_hub::{checked, commit, run_status, wait};
use super::stardust_workbench::{
    answer, answer_delta, command, read_topic, send, settled, write, Captured, Server,
};
use crate::domain::stardust::workbench::{ChatModelRoute, ChatSettings, ChatToolStatus, ChatTopic};
use crate::domain::stardust::workspaces::{Assistant, AssistantCatalog};
use crate::infra::hub_worker::worktree::{git, GitArea};
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::interface::command::CommandKind;
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

const ASSISTANT: &str = "conductor-smoke";
const PLUGIN: &str = "conductor-fixture";

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!("Hub conductor fixture: {message}")))
    }
}

/// The result of the last tool call the model was sent.
fn receipt(captured: &Captured) -> Result<Value> {
    let message = captured.body["messages"]
        .as_array()
        .and_then(|messages| {
            messages
                .iter()
                .rev()
                .find(|message| message["role"] == "tool")
        })
        .ok_or_else(|| AppError::Other("Hub conductor fixture: no tool receipt".into()))?;
    let outer: Value = serde_json::from_str(message["content"].as_str().unwrap_or_default())?;
    require(
        outer["ok"] == true,
        &format!("a hub tool failed: {}", outer["error"]),
    )?;
    let inner: Value = serde_json::from_str(outer["content"].as_str().unwrap_or_default())?;
    Ok(inner["result"].clone())
}

/// Replies to `captured` with one call of `function`.
async fn call(captured: Captured, id: &str, function: &str, arguments: Value) -> Result<()> {
    answer_delta(
        captured,
        json!({"tool_calls":[{"index":0,"id":id,"type":"function",
            "function":{"name":function,"arguments":arguments.to_string()}}]}),
        Some("tool_calls"),
    )
    .await
}

/// Answers the call waiting for approval in the topic's last answer.
async fn decide(runtime: &AppRuntime, topic_id: &str, decision: &str) -> Result<()> {
    let (response_id, tool_id) = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let topic = read_topic(runtime, topic_id).await?;
            let response = &topic.exchanges.last().expect("an exchange").responses[0];
            if let Some(call) = response
                .tool_calls
                .iter()
                .find(|call| call.status == ChatToolStatus::PendingApproval)
            {
                return Ok::<_, AppError>((response.id.clone(), call.id.clone()));
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("Hub conductor fixture: no call waited for approval".into()))??;
    write(
        runtime,
        json!({"action":"stardust_chat_tool_decision","topic_id":topic_id,
               "response_id":response_id,"tool_id":tool_id,"decision":decision}),
    )
    .await
    .map(|_| ())
}

async fn turn(
    runtime: &AppRuntime,
    server: &mut Server,
    topic_id: &str,
    input: &str,
) -> Result<Captured> {
    send(
        runtime,
        topic_id,
        input,
        json!([{"provider":"chat-fixture","model":"tool-model"}]),
        Value::Null,
    )
    .await?;
    server.next().await
}

async fn run_inner(runtime: &AppRuntime, root: &Path, server: &mut Server) -> Result<Value> {
    let scratch = root.join("hub-conductor");
    let area = GitArea {
        control: scratch.join("git"),
        worktrees: scratch.join("unused"),
        user_config: false,
    };
    let repository = scratch.join("repository");
    std::fs::create_dir_all(&repository)?;
    git(
        &area,
        &repository,
        &["init", "--quiet", "--initial-branch=main"],
    )
    .await?;
    std::fs::write(repository.join("tracked.txt"), "base\n")?;
    commit(&area, &repository, "base").await?;
    let repository = repository.canonicalize()?;
    write(
        runtime,
        json!({"action": "stardust_hub_worker_custom_save", "plugin_id": PLUGIN,
               "expected_revision": null,
               "custom": {"name": "Conductor fixture", "manifest": {
                   "protocol": "acp", "args": ["--acp-fixture-agent"], "executable": std::env::current_exe()?,
                   "login": {"preferred": "own", "own": true}
               }},
               "choice": {"enabled": true, "login": "own", "route": null, "settings": {}}}),
    )
    .await?;
    write(
        runtime,
        json!({"action":"upsert_provider_config","provider_id":"chat-fixture","expected_provider":null,
               "provider":{"base_url":server.base_url,"api_key":"conductor-local-key","temperature":0.2,"max_tokens":512,"timeout_seconds":5}}),
    )
    .await?;

    // The preset becomes an assistant; its hub reads are free, effects wait.
    let presets = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_assistant_presets"}),
    )
    .await?;
    let preset = presets
        .as_array()
        .and_then(|presets| presets.iter().find(|preset| preset["id"] == "conductor"))
        .cloned()
        .ok_or_else(|| AppError::Other("Hub conductor fixture: no conductor preset".into()))?;
    let catalog = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_chat_tool_catalog"}),
    )
    .await?;
    let hub_tools: Vec<&Value> = catalog
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter(|tool| tool["source"] == "hub")
                .collect()
        })
        .unwrap_or_default();
    require(
        hub_tools.len() == 11
            && hub_tools
                .iter()
                .filter(|tool| tool["requiresApproval"] == false)
                .count()
                == 4
            && preset["tools"].as_array().map(Vec::len) == Some(11),
        "the catalog lacks the hub tools, their approval marks or the preset's tools",
    )?;
    let mut assistants: AssistantCatalog = serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_assistants"}),
        )
        .await?,
    )?;
    let revision = assistants.revision;
    assistants.assistants.push(Assistant {
        id: ASSISTANT.into(),
        name: preset["name"].as_str().unwrap_or_default().into(),
        revision: 1,
        settings: ChatSettings {
            models: vec![ChatModelRoute {
                provider: "chat-fixture".into(),
                model: "tool-model".into(),
                thinking_mode: None,
            }],
            system_prompt: preset["systemPrompt"].as_str().unwrap_or_default().into(),
            tools: serde_json::from_value(preset["tools"].clone())?,
            max_tool_calls: preset["maxToolCalls"].as_u64().unwrap_or_default() as u32,
            ..Default::default()
        },
        display: Default::default(),
        output_directory: None,
    });
    write(
        runtime,
        json!({"action":"stardust_assistants_save","catalog":assistants,"expected_revision":revision}),
    )
    .await?;
    let topic: ChatTopic = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_chat_create","purpose":"chat","title":"Conductor","assistant_id":ASSISTANT}),
        )
        .await?,
    )?;

    // Dispatch: list the plugins, then create the task once allowed.
    let first = turn(
        runtime,
        server,
        &topic.id,
        "Edit gamma.txt in the fixture repository",
    )
    .await?;
    require(
        first.body["tools"].as_array().map(Vec::len) == Some(11)
            && first.body["messages"][0]["content"] == preset["systemPrompt"],
        "the conductor answer did not offer the hub tools under its prompt",
    )?;
    call(first, "call-plugins", "hub_list_plugins", json!({})).await?;
    let listed = server.next().await?;
    require(
        receipt(&listed)?["plugins"]
            .as_array()
            .is_some_and(|plugins| {
                plugins
                    .iter()
                    .any(|plugin| plugin["id"] == PLUGIN && plugin["enabled"] == true)
            }),
        "the plugin list lacks the enabled fixture plugin",
    )?;
    call(
        listed,
        "call-create",
        "hub_create_task",
        json!({"title":"Conductor task","goal":"edit gamma.txt","repository":repository,
               "baseRef":"main","acceptance":["git status --short"],"pluginId":PLUGIN}),
    )
    .await?;
    decide(runtime, &topic.id, "once").await?;
    let created = server.next().await?;
    let created_result = receipt(&created)?;
    let task_id = created_result["taskId"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let run_id = created_result["run"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    require(
        !task_id.is_empty() && !run_id.is_empty(),
        "creating the task returned no ids",
    )?;
    answer(created, "Dispatched.").await?;
    settled(runtime, &topic.id).await?;

    // Follow: read the task and answer its permission request, always allowed.
    wait(runtime, &task_id, "waiting", |detail| {
        run_status(detail) == "waiting"
    })
    .await?;
    let second = turn(runtime, server, &topic.id, "How is it going?").await?;
    call(
        second,
        "call-read",
        "hub_read_task",
        json!({"taskId":task_id}),
    )
    .await?;
    let read = server.next().await?;
    let request = receipt(&read)?["pendingRequests"][0].clone();
    require(
        request["options"]
            .as_array()
            .is_some_and(|options| options.iter().any(|option| option["id"] == "allow")),
        "the pending request lacks its options",
    )?;
    call(
        read,
        "call-answer",
        "hub_answer",
        json!({"itemId":request["id"],"expectedRevision":request["revision"],"optionId":"allow"}),
    )
    .await?;
    decide(runtime, &topic.id, "always").await?;
    let answered = server.next().await?;
    require(
        receipt(&answered)?["status"] == "answered",
        "the request was not answered",
    )?;
    answer(answered, "Allowed.").await?;
    settled(runtime, &topic.id).await?;
    let grants = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_assistant_tool_grants","assistant_id":ASSISTANT}),
    )
    .await?;
    require(
        grants.as_array().is_some_and(|grants| {
            grants
                .iter()
                .any(|grant| grant["tool"] == "capability.hub_answer")
        }),
        "an always-allowed answer stored no grant",
    )?;

    // Review and merge, once allowed.
    wait(runtime, &task_id, "checked", |detail| checked(detail, 1)).await?;
    let third = turn(runtime, server, &topic.id, "Review and merge it").await?;
    call(third, "call-diff", "hub_read_diff", json!({"runId":run_id})).await?;
    let diffed = server.next().await?;
    require(
        receipt(&diffed)?["patch"].as_str().is_some_and(|patch| {
            patch.contains("gamma.txt") && patch.contains("+written by the fixture agent")
        }),
        "the diff lacks the worker's edit",
    )?;
    call(
        diffed,
        "call-read-again",
        "hub_read_task",
        json!({"taskId":task_id,"transcript":0}),
    )
    .await?;
    let reread = server.next().await?;
    let task_revision = receipt(&reread)?["task"]["revision"].clone();
    call(
        reread,
        "call-merge",
        "hub_merge",
        json!({"taskId":task_id,"expectedRevision":task_revision,"runId":run_id}),
    )
    .await?;
    decide(runtime, &topic.id, "once").await?;
    let merged = server.next().await?;
    let merge = receipt(&merged)?;
    require(
        merge["outcome"] == "merged" && merge["taskStatus"] == "done",
        "the run did not merge",
    )?;
    answer(merged, "Merged.").await?;
    let done = settled(runtime, &topic.id).await?;
    require(
        std::fs::read_to_string(repository.join("gamma.txt")).is_ok_and(|text| {
            text.replace("\r\n", "\n") == crate::infra::hub_worker::fixture::WRITTEN
        }),
        "the merge did not reach the checkout",
    )?;
    let calls: Vec<_> = done
        .exchanges
        .iter()
        .flat_map(|exchange| &exchange.responses[0].tool_calls)
        .collect();
    require(
        calls.len() == 7
            && calls
                .iter()
                .all(|call| call.status == ChatToolStatus::Completed),
        "a conductor call did not complete",
    )?;
    let audit = serde_json::to_string(&runtime.repo.get_security_audit_log(500)?)?;
    require(
        [
            "capability.hub_create_task",
            "capability.hub_answer",
            "capability.hub_merge",
        ]
        .iter()
        .all(|tool| audit.contains(tool)),
        "a hub tool call was not audited",
    )?;
    write(
        runtime,
        json!({"action":"stardust_chat_delete","topic_id":topic.id}),
    )
    .await?;
    Ok(
        json!({"ok":true,"preset":"conductor","calls":calls.len(),"approvals":["once","always","once"],"merged":merge["commit"]}),
    )
}

/// Removes the conductor assistant, its grant and the loopback provider.
async fn restore(runtime: &AppRuntime, baseline: &RuntimeConfig) -> Result<()> {
    let mut assistants: AssistantCatalog = serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_assistants"}),
        )
        .await?,
    )?;
    if assistants
        .assistants
        .iter()
        .any(|assistant| assistant.id == ASSISTANT)
    {
        let revision = assistants.revision;
        assistants
            .assistants
            .retain(|assistant| assistant.id != ASSISTANT);
        if assistants.selected_id == ASSISTANT {
            assistants.selected_id = "default".into();
        }
        write(
            runtime,
            json!({"action":"stardust_assistants_save","catalog":assistants,"expected_revision":revision}),
        )
        .await?;
    }
    let grants = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_assistant_tool_grants","assistant_id":ASSISTANT}),
    )
    .await?;
    for grant in grants.as_array().cloned().unwrap_or_default() {
        write(
            runtime,
            json!({"action":"stardust_assistant_tool_revoke","assistant_id":ASSISTANT,"tool":grant["tool"]}),
        )
        .await?;
    }
    write(
        runtime,
        json!({"action":"save_runtime_config","config":baseline}),
    )
    .await?;
    Ok(())
}

pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let baseline = load_runtime_config(&root.join("Config"))?;
    let mut server = Server::new().await?;
    let result = run_inner(runtime, root, &mut server).await;
    let restored = restore(runtime, &baseline).await;
    match (result, restored) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(restore)) => Err(AppError::Other(format!(
            "{error}; conductor restore failed: {restore}"
        ))),
    }
}
