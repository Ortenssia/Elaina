//! Actual Agent orchestration through runtime commands, in the disposable root.
use super::stardust_workbench::{
    answer, answer_delta, command, memory_domain_snapshot, rejected, write, Server,
};
use crate::infra::database::json_stardust_agent::{AgentTaskRecord, JsonStardustAgentStore};
use crate::infra::loader::config::{load_runtime_config, RuntimeConfig};
use crate::interface::{
    command::{AppCommand, CommandKind},
    new_protocol_id,
    stardust_agent::*,
};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::{path::Path, time::Duration};

pub(crate) fn world_snapshot(root: &Path) -> Result<std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>> {
    fn visit(
        base: &Path,
        path: &Path,
        rows: &mut std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>,
    ) -> Result<()> {
        match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {
                for entry in std::fs::read_dir(path)? {
                    visit(base, &entry?.path(), rows)?;
                }
            }
            Ok(m)
                if m.is_file()
                    && !m.file_type().is_symlink()
                    && m.len() <= 4 * 1024 * 1024
                    && rows.len() < 2048 =>
            {
                rows.insert(
                    path.strip_prefix(base)
                        .map_err(|e| AppError::Other(e.to_string()))?
                        .to_owned(),
                    std::fs::read(path)?,
                );
            }
            Ok(_) => {
                return Err(AppError::Other(
                    "Unsupported disposable World snapshot entry".into(),
                ))
            }
        }
        Ok(())
    }
    let base = root.join("Characters/Elaina/World");
    let mut rows = std::collections::BTreeMap::new();
    visit(&base, &base, &mut rows)?;
    Ok(rows)
}

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "Stardust Agent fixture: {message}"
        )))
    }
}
fn optional_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
async fn read(runtime: &AppRuntime, id: &str) -> Result<AgentTask> {
    Ok(serde_json::from_value(
        command(
            runtime,
            CommandKind::SettingsRead,
            json!({"scope":"stardust_agent_task","task_id":id}),
        )
        .await?,
    )?)
}
async fn settled(runtime: &AppRuntime, id: &str) -> Result<AgentTask> {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let task = read(runtime, id).await?;
            if !task.status.is_active() {
                return Ok(task);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .map_err(|_| AppError::Other("Agent fixture did not settle".into()))?
}
async fn start(
    runtime: &AppRuntime,
    assistant: &AgentAssistant,
    prompt: &str,
    tools: &[String],
    parent: Option<&str>,
    owned: &mut Vec<String>,
) -> Result<AgentTask> {
    let task: AgentTask = serde_json::from_value(write(runtime, json!({"action":"stardust_agent_start","assistant_id":assistant.id,"expected_revision":assistant.revision,"prompt":prompt,"route":assistant.route,"tools":tools,"parent_id":parent})).await?)?;
    owned.push(task.id.clone());
    require(
        task.status == AgentTaskStatus::Queued
            && task.seq == 0
            && task.revision == 1
            && task.output.is_empty()
            && task.tool_records.is_empty()
            && task.error.is_none(),
        "admission is not a blank durable queued task",
    )?;
    Ok(task)
}
async fn save(
    runtime: &AppRuntime,
    assistant: &AgentAssistant,
    draft: &AgentAssistantDraft,
) -> Result<AgentAssistant> {
    Ok(serde_json::from_value(write(runtime, json!({"action":"stardust_agent_assistant_save","assistant_id":assistant.id,"expected_revision":assistant.revision,"assistant":draft})).await?)?)
}
async fn global_tasks(runtime: &AppRuntime) -> Result<Value> {
    Ok(
        json!({"tasks":command(runtime,CommandKind::SettingsRead,json!({"scope":"tasks"})).await?,"plans":command(runtime,CommandKind::SettingsRead,json!({"scope":"action_plans"})).await?}),
    )
}
fn call(index: usize, id: &str, name: &str, arguments: Value) -> Value {
    json!({"index":index,"id":id,"type":"function","function":{"name":name,"arguments":arguments.to_string()}})
}
async fn run_inner(
    runtime: &AppRuntime,
    root: &Path,
    baseline: &RuntimeConfig,
    owned: &mut Vec<String>,
    assistants: &mut Vec<String>,
    source_ids: &mut Vec<String>,
    collection_ids: &mut Vec<String>,
    installed: &mut Option<Value>,
) -> Result<Value> {
    let mut server = Server::new().await?;
    let memory_before = serde_json::to_value(runtime.repo.get_memory_snapshot(10)?)?;
    let characters_before = serde_json::to_value(runtime.repo.get_all_character_states()?)?;
    let tasks_before = global_tasks(runtime).await?;
    let world_before = world_snapshot(root)?;
    let other_paths = [
        "Config/agent_profiles.json",
        "Data/Runtime/Stardust/workbench.json",
        "Data/Runtime/Stardust/drawing/jobs.json",
    ];
    let other_before: Vec<_> = other_paths
        .iter()
        .map(|p| optional_bytes(&root.join(p)))
        .collect::<Result<_>>()?;
    let provider = json!({"base_url":server.base_url,"api_key":"agent-fixture-old-key","api_type":"openai_chat","temperature":0.25,"max_tokens":512,"timeout_seconds":5});
    write(runtime,json!({"action":"upsert_provider_config","provider_id":"fixture","provider":provider,"expected_provider":baseline.providers["fixture"]})).await?;
    *installed = Some(provider.clone());
    let tools: Vec<String> = AGENT_TOOL_IDS[..4].iter().map(|s| (*s).into()).collect();
    let draft = AgentAssistantDraft {
        name: "Owned native assistant".into(),
        system_prompt: "OWNED_AGENT_SYSTEM".into(),
        route: AgentModelRoute {
            provider: "fixture".into(),
            model: "owned-agent-model".into(),
            thinking_mode: Some("disabled".into()),
        },
        search_route: None,
        tools: tools.clone(),
        max_iterations: 8,
        max_context_messages: 40,
    };
    let mut assistant: AgentAssistant = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_agent_assistant_create","assistant":draft}),
        )
        .await?,
    )?;
    assistants.push(assistant.id.clone());
    let path = root.join("Data/Runtime/Stardust/agent/state.json");
    let catalog = command(
        runtime,
        CommandKind::SettingsRead,
        json!({"scope":"stardust_agent_tools"}),
    )
    .await?;
    require(
        catalog.as_array().is_some_and(|v| v.len() == 6) && assistant.revision == 1,
        "assistant/tool catalog command mismatch",
    )?;
    let mut edited = assistant.draft();
    edited.name = "Edited native assistant".into();
    assistant = save(runtime, &assistant, &edited).await?;
    rejected(runtime,&path,json!({"action":"stardust_agent_assistant_save","assistant_id":assistant.id,"expected_revision":1,"assistant":edited})).await?;
    rejected(runtime,&path,json!({"action":"stardust_agent_start","assistant_id":assistant.id,"expected_revision":assistant.revision,"prompt":"bad","route":assistant.route,"tools":["capability.write_world_artifact"]})).await?;
    rejected(runtime,&path,json!({"action":"stardust_agent_start","assistant_id":assistant.id,"expected_revision":1,"prompt":"bad","route":assistant.route,"tools":tools})).await?;
    rejected(runtime,&path,json!({"action":"stardust_agent_start","assistant_id":assistant.id,"expected_revision":assistant.revision,"prompt":"bad","route":assistant.route,"tools":[],"principal":"agent.elaina.default"})).await?;
    require(
        server.request_count() == 0,
        "rejected admission issued network request",
    )?;
    let source=write(runtime,json!({"action":"stardust_resource_note_create","title":"Native Agent source","text":"agentquartz evidence from an owned source"})).await?;
    let source_id = source["id"]
        .as_str()
        .ok_or_else(|| AppError::Parse("Missing source ID".into()))?
        .to_owned();
    source_ids.push(source_id.clone());
    let collection=write(runtime,json!({"action":"stardust_knowledge_create","name":"Native Agent knowledge","members":[{"id":source_id,"revision":1}]})).await?;
    let collection_id = collection["id"]
        .as_str()
        .ok_or_else(|| AppError::Parse("Missing collection ID".into()))?
        .to_owned();
    collection_ids.push(collection_id.clone());
    let literal = "  literal native Agent prompt\nagentquartz  ";
    let first = start(runtime, &assistant, literal, &tools, None, owned).await?;
    let request = server.next().await?;
    require(
        request.body["model"] == "owned-agent-model"
            && request.body["messages"][0]["content"]
                .as_str()
                .is_some_and(|s| s.contains("OWNED_AGENT_SYSTEM"))
            && request.body["messages"]
                .as_array()
                .is_some_and(|m| m.last().is_some_and(|m| m["content"] == literal))
            && request.body["tools"]
                .as_array()
                .is_some_and(|t| t.len() == 4)
            && request
                .headers
                .to_lowercase()
                .contains("authorization: bearer agent-fixture-old-key"),
        "model route/literal prompt/tools/key were not captured explicitly",
    )?;
    answer_delta(request,json!({"tool_calls":[call(0,"native-time","stardust_time",json!({})),call(1,"native-list","stardust_list_sources",json!({"offset":0,"limit":32})),call(2,"native-source","stardust_read_source",json!({"resourceId":source_id,"revision":1,"startLine":1,"maxLines":80})),call(3,"native-search","stardust_search_knowledge",json!({"collectionId":collection_id,"expectedRevision":1,"query":"agentquartz","limit":6}))]}),Some("tool_calls")).await?;
    let followup = server.next().await?;
    let durable = read(runtime, &first.id).await?;
    require(
        durable.tool_records.len() == 4
            && durable.tool_records.iter().enumerate().all(|(i, r)| {
                r.sequence == i as u64 + 1
                    && r.status == AgentToolStatus::Succeeded
                    && !r.output.is_empty()
            })
            && durable.revision == durable.seq + 1,
        "real tools did not durably save ordered successful receipts before the next model request",
    )?;
    let receipts: Vec<Value> = durable
        .tool_records
        .iter()
        .map(|r| serde_json::from_str(&r.output))
        .collect::<std::result::Result<_, _>>()?;
    require(
        receipts[0]["result"]["unixSeconds"].is_number()
            && receipts[1]["result"]["items"]
                .as_array()
                .is_some_and(|items| items.iter().any(|i| i["id"] == source_id))
            && receipts[2]["result"]["text"]
                .as_str()
                .is_some_and(|s| s.contains("agentquartz"))
            && receipts[3]["result"]["search"]["excerpts"]
                .as_array()
                .is_some_and(|v| !v.is_empty()),
        "owner tools returned no actual time/source/knowledge result",
    )?;
    require(
        followup.body["messages"]
            .as_array()
            .is_some_and(|m| m.iter().filter(|m| m["role"] == "tool").count() == 4),
        "next model request omitted actual tool results",
    )?;
    let mut rotated = provider;
    rotated["api_key"] = "agent-fixture-new-key".into();
    write(runtime,json!({"action":"upsert_provider_config","provider_id":"fixture","provider":rotated,"expected_provider":installed})).await?;
    *installed = Some(rotated);
    require(
        followup
            .headers
            .to_lowercase()
            .contains("authorization: bearer agent-fixture-old-key"),
        "in-flight route credentials changed",
    )?;
    answer(followup, "native grounded Agent answer").await?;
    let complete = settled(runtime, &first.id).await?;
    require(
        complete.status == AgentTaskStatus::Completed
            && complete.output == "native grounded Agent answer"
            && complete.assistant == assistant,
        "Agent did not complete with the frozen assistant/result",
    )?;
    let naked = runtime
        .dispatch(
            AppCommand::new(
                new_protocol_id("naked-agent-tool"),
                format!("agent.stardust.{}", assistant.id),
                "capability.stardust_time",
                CommandKind::Custom("agent_tool_call".into()),
            )
            .with_payload(json!({})),
        )
        .await;
    require(
        naked.map(|r| !r.ok).unwrap_or(true),
        "manually dispatched tool acquired an admitted command scope",
    )?;
    let mut changed = assistant.draft();
    changed.system_prompt = "NEXT_AGENT_SYSTEM".into();
    assistant = save(runtime, &assistant, &changed).await?;
    let child = start(
        runtime,
        &assistant,
        "explicit continuation",
        &[],
        Some(&first.id),
        owned,
    )
    .await?;
    let request = server.next().await?;
    require(
        request
            .headers
            .to_lowercase()
            .contains("authorization: bearer agent-fixture-new-key")
            && request.body["messages"].as_array().is_some_and(|m| {
                m.iter().any(|m| m["content"] == literal)
                    && m.iter()
                        .any(|m| m["content"] == "native grounded Agent answer")
            })
            && request.body["messages"][0]["content"]
                .as_str()
                .is_some_and(|s| s.contains("NEXT_AGENT_SYSTEM"))
            && request
                .body
                .get("tools")
                .is_none_or(|t| t.is_null() || t.as_array().is_some_and(|t| t.is_empty())),
        "continuation/default/tool route was not explicit and frozen",
    )?;
    write(
        runtime,
        json!({"action":"stardust_agent_delete","task_id":first.id}),
    )
    .await?;
    changed.system_prompt = "LATER_AGENT_SYSTEM".into();
    assistant = save(runtime, &assistant, &changed).await?;
    answer(request, "continued native answer").await?;
    let child_done = settled(runtime, &child.id).await?;
    require(
        child_done.status == AgentTaskStatus::Completed
            && child_done.assistant.system_prompt == "NEXT_AGENT_SYSTEM"
            && runtime
                .stardust
                .agent()?
                .store
                .read_record(&child.id)?
                .history
                .iter()
                .any(|h| h.prompt == literal && h.output == complete.output),
        "editing assistant/deleting parent rewrote frozen continuation",
    )?;
    let revocation = start(runtime, &assistant, "revocation", &tools[..1], None, owned).await?;
    let request = server.next().await?;
    let count = server.request_count();
    changed = assistant.draft();
    changed.tools.clear();
    assistant = save(runtime, &assistant, &changed).await?;
    answer_delta(
        request,
        json!({"tool_calls":[call(0,"revoked-time","stardust_time",json!({}))]}),
        Some("tool_calls"),
    )
    .await?;
    let revoked = settled(runtime, &revocation.id).await?;
    require(
        revoked.status == AgentTaskStatus::Failed
            && revoked.tool_records.len() == 1
            && revoked.tool_records[0].status == AgentToolStatus::Failed
            && revoked.tool_records[0].output.contains("revoked")
            && server.request_count() == count,
        "live tool revocation did not stop before effect/model continuation",
    )?;
    let cancelled = start(
        runtime,
        &assistant,
        "cancelled native Agent",
        &[],
        None,
        owned,
    )
    .await?;
    let held_cancel = server.next().await?;
    let deleted = start(
        runtime,
        &assistant,
        "deleted native Agent",
        &[],
        None,
        owned,
    )
    .await?;
    let held_delete = server.next().await?;
    let healthy = start(
        runtime,
        &assistant,
        "independent native Agent",
        &[],
        None,
        owned,
    )
    .await?;
    let held_healthy = server.next().await?;
    let sealed: AgentTask = serde_json::from_value(
        write(
            runtime,
            json!({"action":"stardust_agent_cancel","task_id":cancelled.id}),
        )
        .await?,
    )?;
    write(
        runtime,
        json!({"action":"stardust_agent_delete","task_id":deleted.id}),
    )
    .await?;
    answer(held_cancel, "late cancelled answer").await?;
    answer(held_delete, "late deleted answer").await?;
    answer(held_healthy, "independent native answer").await?;
    let healthy_done = settled(runtime, &healthy.id).await?;
    tokio::time::sleep(Duration::from_millis(100)).await;
    require(
        read(runtime, &cancelled.id).await? == sealed
            && sealed.status == AgentTaskStatus::Cancelled
            && runtime.stardust.agent()?.read_task(&deleted.id).is_err()
            && healthy_done.status == AgentTaskStatus::Completed
            && healthy_done.output == "independent native answer",
        "cancel/delete fence or independent execution failed",
    )?;
    let recovery_root = root.join("agent-recovery-fixture");
    let recovery = JsonStardustAgentStore::open(&recovery_root)?;
    recovery.create_assistant(child_done.assistant.clone())?;
    recovery.create_task(AgentTaskRecord {
        task: child_done.clone(),
        history: vec![],
    })?;
    let mut orphan = child.clone();
    orphan.id = new_protocol_id("agent-crash");
    orphan.status = AgentTaskStatus::Running;
    orphan.seq = 0;
    orphan.revision = 1;
    orphan.output.clear();
    orphan.error = None;
    orphan.parent_id = None;
    orphan.tools = vec![AGENT_TOOL_IDS[0].into()];
    orphan.tool_records = vec![AgentToolRecord {
        call_id: "crash-attempt".into(),
        tool: AGENT_TOOL_IDS[0].into(),
        arguments: "{}".into(),
        sequence: 1,
        status: AgentToolStatus::Running,
        output: String::new(),
    }];
    recovery.create_task(AgentTaskRecord {
        task: orphan.clone(),
        history: vec![],
    })?;
    drop(recovery);
    let count = server.request_count();
    let recovery = JsonStardustAgentStore::open(&recovery_root)?;
    let recovered = recovery.read_task(&orphan.id)?;
    require(
        recovered.status == AgentTaskStatus::Interrupted
            && recovered.tool_records[0].status == AgentToolStatus::UnknownOutcome
            && recovered.seq == 1
            && recovered.revision == 2
            && recovery.read_task(&child_done.id)? == child_done
            && server.request_count() == count,
        "restart lost completed history/replayed unknown attempt",
    )?;
    write(runtime,json!({"action":"stardust_agent_assistant_delete","assistant_id":assistant.id,"expected_revision":assistant.revision})).await?;
    require(
        read(runtime, &child.id).await? == child_done,
        "assistant deletion discarded historical task snapshot",
    )?;
    let on_disk = std::fs::read_to_string(&path)?;
    require(
        !on_disk.contains("agent-fixture-old-key") && !on_disk.contains("agent-fixture-new-key"),
        "provider credentials entered the Agent journal",
    )?;
    let memory_after = serde_json::to_value(runtime.repo.get_memory_snapshot(10)?)?;
    require(
        memory_after["counts"]["security_audit_log"]
            .as_i64()
            .unwrap_or(0)
            > memory_before["counts"]["security_audit_log"]
                .as_i64()
                .unwrap_or(0),
        "Agent execution bypassed audit",
    )?;
    let other_after: Vec<_> = other_paths
        .iter()
        .map(|p| optional_bytes(&root.join(p)))
        .collect::<Result<_>>()?;
    require(
        memory_domain_snapshot(memory_after) == memory_domain_snapshot(memory_before)
            && serde_json::to_value(runtime.repo.get_all_character_states()?)? == characters_before
            && global_tasks(runtime).await? == tasks_before
            && other_after == other_before
            && world_snapshot(root)? == world_before,
        "Agent changed Lumos/World/global profiles/tasks or other workspaces",
    )?;
    let mut current = serde_json::to_value(runtime.current_runtime_config())?;
    let mut original = serde_json::to_value(baseline)?;
    current["providers"]
        .as_object_mut()
        .unwrap()
        .remove("fixture");
    original["providers"]
        .as_object_mut()
        .unwrap()
        .remove("fixture");
    require(
        current == original,
        "Agent changed unrelated global settings",
    )?;
    Ok(
        json!({"runtime_command_path":true,"assistant_crud_cas":true,"literal_prompt_explicit_route":true,"queued_durable_acceptance":true,"invalid_request_byte_identical_no_network":true,"actual_owned_tools_ordered_receipts":true,"receipts_saved_before_model_continuation":true,"manual_tool_scope_rejected":true,"fresh_provider_rotation_frozen_run":true,"parent_history_and_assistant_snapshot":true,"live_tool_revocation_stops_execution":true,"cancel_late_result_fenced":true,"active_delete_late_result_fenced":true,"independent_task_survives_cancel":true,"restart_unknown_outcome_without_replay":true,"credentials_absent_from_journal":true,"lumos_profiles_tasks_settings_unchanged":true,"authorization_audit_ledger_retained":true}),
    )
}
pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    require(
        root.parent() == Some(std::env::temp_dir().as_path())
            && root
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("elaina-reliability")),
        "root is not an owned disposable fixture",
    )?;
    require(
        runtime.stardust.agent()?.list_tasks()?.is_empty()
            && runtime.stardust.agent()?.list_assistants()?.is_empty(),
        "fixture requires empty owned Agent state",
    )?;
    let baseline = load_runtime_config(&root.join("Config"))?;
    let (mut owned, mut assistants, mut sources, mut collections, mut installed) =
        (vec![], vec![], vec![], vec![], None);
    let result = run_inner(
        runtime,
        root,
        &baseline,
        &mut owned,
        &mut assistants,
        &mut sources,
        &mut collections,
        &mut installed,
    )
    .await;
    let restore=async{
        for id in owned{runtime.stardust.agent()?.delete_task(&id)?;}
        for id in assistants{if let Ok(a)=runtime.stardust.agent()?.read_assistant(&id){runtime.stardust.agent()?.delete_assistant(&id,a.revision)?;}}
        for id in collections{if let Ok(c)=runtime.stardust.resources()?.read_knowledge(&id){runtime.stardust.resources()?.delete_knowledge(&id,c.revision)?;}}
        for id in sources{if let Ok(s)=runtime.stardust.resources()?.read_resource(&id){runtime.stardust.resources()?.delete_resource(&id,s.current_revision)?;}}
        if let Some(expected)=installed{write(runtime,json!({"action":"upsert_provider_config","provider_id":"fixture","provider":baseline.providers["fixture"],"expected_provider":expected})).await?;}
        Ok::<(),AppError>(())
    }.await;
    match (result, restore) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(restore)) => Err(AppError::Other(format!(
            "{error}; Agent fixture restore failed: {restore}"
        ))),
    }
}
