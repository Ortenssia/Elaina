use super::*;
use crate::domain::stardust::workspaces::AssistantCatalog;
use serde_json::{json, Value};

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(crate::interface::new_protocol_id("agent-import"));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn file(&self) -> PathBuf {
        self.0.join("state.json")
    }
    fn write(&self, state: &Value) {
        std::fs::write(self.file(), serde_json::to_vec(state).unwrap()).unwrap();
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn seeded() -> PostgresWorkbenchRepository {
    let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
    repo.import_assistant_catalog(&AssistantCatalog::default())
        .unwrap();
    repo
}

fn assistant(id: &str, tools: &[&str], search: bool) -> Value {
    json!({"id": id, "revision": 3, "name": format!("Agent {id}"), "systemPrompt": "Be precise.",
        "route": {"provider": "P", "model": "m", "thinkingMode": "disabled"},
        "searchRoute": if search { json!({"provider": "DeepSeek", "model": "deepseek-chat"}) } else { Value::Null },
        "tools": tools.iter().map(|tool| format!("capability.{tool}")).collect::<Vec<_>>(),
        "maxIterations": 40, "maxContextMessages": 12,
        "createdAt": "2026-10-01T00:00:00Z", "updatedAt": "2026-10-01T00:00:00Z"})
}

fn task(id: &str, owner: &Value, parent: Option<&str>, status: &str, at: &str) -> Value {
    json!({"task": {"id": id, "assistantId": owner["id"], "assistantRevision": 3, "assistant": owner,
        "route": owner["route"], "tools": owner["tools"], "parentId": parent,
        "prompt": format!("prompt {id}\nsecond line"), "status": status, "seq": 2, "revision": 2,
        "output": format!("output {id}"), "error": null, "toolRecords": [],
        "createdAt": at, "updatedAt": at}, "history": []})
}

fn state() -> Value {
    let a = assistant("assistant_a", &["stardust_time", "stardust_web_search"], true);
    let b = assistant("assistant_b", &["stardust_web_search"], false);
    let mut first = task("t1", &a, None, "completed", "2026-10-02T00:00:01Z");
    first["task"]["toolRecords"] = json!([
        {"callId": "c1", "tool": "capability.stardust_time", "arguments": "{}", "sequence": 1,
         "status": "succeeded", "output": "{\"text\":\"noon\"}"},
        {"callId": "c2", "tool": "capability.stardust_web_search", "arguments": "{\"query\":\"x\"}",
         "sequence": 2, "status": "unknown_outcome", "output": "lost"}]);
    let mut failed = task("t2", &a, Some("t1"), "failed", "2026-10-02T00:00:02Z");
    failed["task"]["error"] = json!("provider down");
    let later = task("t3", &a, Some("t1"), "budget_exhausted", "2026-10-02T00:00:03Z");
    let mut orphan = task("t4", &a, Some("deleted"), "needs_input", "2026-10-02T00:00:04Z");
    orphan["history"] = json!([{"prompt": "old one", "output": "old answer one"},
        {"prompt": "old two", "output": "old answer two"}]);
    let running = task("t5", &b, None, "running", "2026-10-02T00:00:05Z");
    json!({"schemaId": "elaina.stardust.agent.v1", "version": 1,
        "assistants": {"assistant_a": a, "assistant_b": b},
        "tasks": {"t1": first, "t2": failed, "t3": later, "t4": orphan, "t5": running}})
}

#[test]
fn assistants_and_task_trees_become_workbench_assistants_and_topics() {
    let repo = seeded();
    let dir = Dir::new();
    dir.write(&state());
    let report = repo.import_agent_state(&dir.file()).unwrap();
    assert_eq!((report.assistants, report.topics, report.skipped), (2, 3, 0));
    assert!(!dir.file().exists() && report.renamed_to.as_ref().unwrap().exists());

    let catalog = repo.assistant_catalog().unwrap().unwrap();
    let a = catalog.find("agent-assistant_a").unwrap();
    assert_eq!(a.name, "Agent assistant_a");
    assert_eq!(a.settings.models[0].model, "m");
    assert_eq!(a.settings.system_prompt, "Be precise.");
    assert_eq!((a.settings.max_context_messages, a.settings.max_tool_calls), (12, 32));
    assert_eq!(a.settings.tools, ["capability.stardust_time", "capability.stardust_web_search"]);
    assert_eq!(a.settings.search_route.as_ref().unwrap().provider, "DeepSeek");
    let b = catalog.find("agent-assistant_b").unwrap();
    assert!(b.settings.tools.is_empty(), "web search without a search route was kept");

    let tree = repo.get_topic("chat_agent_t1").unwrap();
    assert_eq!((tree.assistant_id.as_str(), tree.title.as_str()), ("agent-assistant_a", "prompt t1"));
    let path: Vec<&str> = tree.active_path().iter().map(|exchange| exchange.id.as_str()).collect();
    assert_eq!(path, ["exchange_t1", "exchange_t3"], "the newest child is the shown branch");
    let answer = |id: &str| {
        tree.exchanges
            .iter()
            .find(|exchange| exchange.id == id)
            .map(|exchange| exchange.responses[0].clone())
            .unwrap()
    };
    let first = answer("exchange_t1");
    assert_eq!((first.status, first.text.as_str()), (ChatResponseStatus::Completed, "output t1"));
    assert_eq!(
        first.tool_calls.iter().map(|call| (call.name.as_str(), call.status)).collect::<Vec<_>>(),
        [
            ("capability.stardust_time", ChatToolStatus::Completed),
            ("capability.stardust_web_search", ChatToolStatus::Interrupted)
        ]
    );
    assert_eq!(first.tool_calls[0].result, "{\"text\":\"noon\"}");
    assert_eq!(first.tool_calls[1].error.as_deref(), Some("lost"));
    let failed = answer("exchange_t2");
    assert_eq!((failed.status, failed.error.as_deref()), (ChatResponseStatus::Failed, Some("provider down")));
    assert_eq!(answer("exchange_t3").status, ChatResponseStatus::Completed);

    let orphan = repo.get_topic("chat_agent_t4").unwrap();
    let path: Vec<&str> = orphan.active_path().iter().map(|exchange| exchange.input.as_str()).collect();
    assert_eq!(path, ["old one", "old two", "prompt t4\nsecond line"]);
    let last = &orphan.active_path().last().unwrap().responses[0];
    assert_eq!(last.status, ChatResponseStatus::Failed);
    assert!(last.error.as_deref().unwrap().contains("input"));

    let interrupted = repo.get_topic("chat_agent_t5").unwrap();
    assert_eq!(interrupted.assistant_id, "agent-assistant_b");
    assert_eq!(interrupted.exchanges[0].responses[0].status, ChatResponseStatus::Interrupted);

    dir.write(&state());
    let again = repo.import_agent_state(&dir.file()).unwrap();
    assert_eq!((again.assistants, again.topics, again.skipped), (0, 0, 3), "a re-run imported twice");
    assert_eq!(repo.assistant_catalog().unwrap().unwrap().revision, catalog.revision);
}

#[test]
fn a_full_catalog_archives_owners_and_a_foreign_file_stays() {
    let repo = seeded();
    let mut catalog = repo.assistant_catalog().unwrap().unwrap();
    let revision = catalog.revision;
    for index in 1..MAX_CATALOG_ASSISTANTS {
        let mut extra = catalog.assistants[0].clone();
        extra.id = format!("extra-{index}");
        catalog.assistants.push(extra);
    }
    repo.save_assistant_catalog(catalog, revision).unwrap();
    let dir = Dir::new();
    dir.write(&state());
    let report = repo.import_agent_state(&dir.file()).unwrap();
    assert_eq!((report.assistants, report.topics), (2, 3));
    let stored = repo.assistant_catalog().unwrap().unwrap();
    assert_eq!(stored.assistants.len(), MAX_CATALOG_ASSISTANTS);
    assert!(stored.find("agent-assistant_a").is_err(), "a full catalog grew");
    assert_eq!(repo.get_topic("chat_agent_t1").unwrap().assistant_id, "agent-assistant_a");

    let foreign = Dir::new();
    foreign.write(&json!({"schemaId": "elaina.other", "version": 1}));
    assert!(repo.import_agent_state(&foreign.file()).is_err());
    assert!(foreign.file().exists(), "an unsupported file was moved");
    assert_eq!(repo.import_agent_state(&foreign.0.join("missing.json")).unwrap(), AgentImport::default());
}
