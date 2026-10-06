//! Hidden acceptance for the Agent workspace's retirement: a fixture Agent
//! state file in the disposable root becomes Workbench chat when the store is
//! attached.
use crate::domain::stardust::workbench::{ChatResponseStatus, ChatToolStatus};
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!("Agent import fixture: {message}")))
    }
}

fn state_path(root: &Path) -> PathBuf {
    root.join("Data")
        .join("Runtime")
        .join("Stardust")
        .join("agent")
        .join("state.json")
}

/// Writes an Agent state with one assistant and a task that a later task continued.
pub(super) fn write_fixture(root: &Path) -> Result<()> {
    let path = state_path(root);
    std::fs::create_dir_all(path.parent().expect("agent directory"))?;
    let assistant = json!({"id": "fixture-assistant", "revision": 1, "name": "Fixture Agent",
        "systemPrompt": "Answer briefly.", "route": {"provider": "chat-fixture", "model": "agent-model"},
        "searchRoute": null, "tools": ["capability.stardust_time"], "maxIterations": 4,
        "maxContextMessages": 20, "createdAt": "2026-10-01T00:00:00Z", "updatedAt": "2026-10-01T00:00:00Z"});
    let task = |id: &str, parent: Value, at: &str, records: Value| json!({"task": {"id": id,
        "assistantId": "fixture-assistant", "assistantRevision": 1, "assistant": assistant,
        "route": assistant["route"], "tools": assistant["tools"], "parentId": parent,
        "prompt": format!("Agent prompt {id}"), "status": "completed", "seq": 3, "revision": 3,
        "output": format!("Agent answer {id}"), "error": null, "toolRecords": records,
        "createdAt": at, "updatedAt": at}, "history": []});
    let state = json!({"schemaId": "elaina.stardust.agent.v1", "version": 1,
        "assistants": {"fixture-assistant": assistant},
        "tasks": {
            "first": task("first", Value::Null, "2026-10-02T00:00:00Z", json!([{"callId": "call-1",
                "tool": "capability.stardust_time", "arguments": "{}", "sequence": 1,
                "status": "succeeded", "output": "{\"text\":\"noon\"}"}])),
            "second": task("second", json!("first"), "2026-10-02T00:01:00Z", json!([]))}});
    std::fs::write(path, serde_json::to_vec(&state)?)?;
    Ok(())
}

/// Checks that attaching the store imported the fixture and renamed its file.
pub(super) fn verify(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let path = state_path(root);
    require(
        !path.exists() && path.with_file_name("state.json.imported").exists(),
        "the Agent state file was not renamed after the import",
    )?;
    let store = runtime.stardust.workbench_store()?;
    let catalog = store
        .assistant_catalog()?
        .ok_or_else(|| AppError::Other("no assistant catalog".into()))?;
    let assistant = catalog.find("agent-fixture-assistant")?;
    require(
        assistant.settings.models[0].model == "agent-model"
            && assistant.settings.tools == ["capability.stardust_time"]
            && assistant.settings.max_tool_calls == 4,
        "the Agent assistant's settings were not carried over",
    )?;
    let topic = store.get_topic("chat_agent_first")?;
    let path: Vec<_> = topic.active_path();
    let first = &path[0].responses[0];
    require(
        topic.assistant_id == "agent-fixture-assistant"
            && path.len() == 2
            && path[1].input == "Agent prompt second"
            && first.status == ChatResponseStatus::Completed
            && first.text == "Agent answer first"
            && first.tool_calls.len() == 1
            && first.tool_calls[0].status == ChatToolStatus::Completed,
        "the Agent task tree did not become a chat topic with its tool call",
    )?;
    Ok(json!({"assistants": 1, "topics": 1, "renamed": true}))
}
