//! One-shot import of the retired Agent workspace's `state.json`: each Agent
//! assistant becomes a Workbench assistant `agent-<id>`, and each tree of
//! tasks a chat topic whose exchanges keep the tasks' prompts, answers and
//! tool calls. The file is renamed once everything is stored.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::import::imported_path;
use super::PostgresWorkbenchRepository;
use crate::domain::stardust::workbench::{
    ChatExchange, ChatModelRoute, ChatPurpose, ChatResponse, ChatResponseStatus, ChatSettings,
    ChatToolCall, ChatToolStatus, ChatTopic, RESTART_INTERRUPTED_MESSAGE,
};
use crate::domain::stardust::workspaces::{
    validate_catalog_id, Assistant, AssistantCatalog, ChatDisplayPreferences,
};
use crate::interface::stardust_tools::WEB_SEARCH_TOOL;
use crate::{AppError, Result};

const AGENT_SCHEMA: &str = "elaina.stardust.agent.v1";
const MAX_AGENT_BYTES: u64 = 32 * 1024 * 1024;
/// Assistants one catalog holds; further imports are archived owners.
const MAX_CATALOG_ASSISTANTS: usize = 32;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentState {
    schema_id: String,
    version: u32,
    #[serde(default)]
    assistants: BTreeMap<String, AgentAssistant>,
    #[serde(default)]
    tasks: BTreeMap<String, AgentTaskRecord>,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentRoute {
    provider: String,
    model: String,
    #[serde(default)]
    thinking_mode: Option<String>,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentAssistant {
    id: String,
    name: String,
    system_prompt: String,
    route: AgentRoute,
    #[serde(default)]
    search_route: Option<AgentRoute>,
    #[serde(default)]
    tools: Vec<String>,
    max_iterations: u32,
    max_context_messages: usize,
    created_at: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentTaskRecord {
    task: AgentTask,
    #[serde(default)]
    history: Vec<AgentTurn>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentTurn {
    prompt: String,
    output: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentTask {
    id: String,
    assistant_id: String,
    assistant: AgentAssistant,
    route: AgentRoute,
    #[serde(default)]
    parent_id: Option<String>,
    prompt: String,
    status: String,
    output: String,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    tool_records: Vec<AgentToolRecord>,
    created_at: String,
    updated_at: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentToolRecord {
    call_id: String,
    tool: String,
    arguments: String,
    sequence: u64,
    status: String,
    output: String,
}

/// What one Agent import did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AgentImport {
    pub assistants: usize,
    pub topics: usize,
    pub skipped: usize,
    pub renamed_to: Option<PathBuf>,
}

/// The Workbench assistant id of an Agent assistant.
fn assistant_id(agent_id: &str) -> String {
    let id: String = format!("agent-{agent_id}")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' })
        .take(64)
        .collect();
    id
}

fn route(route: &AgentRoute) -> ChatModelRoute {
    ChatModelRoute {
        provider: route.provider.clone(),
        model: route.model.clone(),
        thinking_mode: route.thinking_mode.clone(),
    }
}

/// An Agent assistant's choices as chat settings.
fn settings(assistant: &AgentAssistant) -> ChatSettings {
    let search_route = assistant.search_route.as_ref().map(route);
    let tools = assistant
        .tools
        .iter()
        .filter(|id| *id != WEB_SEARCH_TOOL || search_route.is_some())
        .cloned()
        .collect();
    ChatSettings {
        models: vec![route(&assistant.route)],
        system_prompt: assistant.system_prompt.clone(),
        max_context_messages: assistant.max_context_messages.clamp(2, 200),
        tools,
        search_route,
        max_tool_calls: assistant.max_iterations.clamp(1, 32),
        ..ChatSettings::default()
    }
}

fn answer_status(task: &AgentTask) -> (ChatResponseStatus, Option<String>) {
    let reason = |fallback: &str| task.error.clone().or_else(|| Some(fallback.to_string()));
    match task.status.as_str() {
        "completed" | "budget_exhausted" => (ChatResponseStatus::Completed, None),
        "failed" => (ChatResponseStatus::Failed, reason("The Agent task failed.")),
        "cancelled" => (ChatResponseStatus::Cancelled, task.error.clone()),
        "needs_input" => (ChatResponseStatus::Failed, reason("The Agent task needed more input.")),
        "pending_approval" => (ChatResponseStatus::Failed, reason("The Agent task waited for approval.")),
        "unknown_outcome" => (ChatResponseStatus::Failed, reason("A tool's outcome was unknown.")),
        _ => (ChatResponseStatus::Interrupted, Some(RESTART_INTERRUPTED_MESSAGE.into())),
    }
}

fn tool_call(task: &AgentTask, record: &AgentToolRecord) -> ChatToolCall {
    let status = match record.status.as_str() {
        "succeeded" => ChatToolStatus::Completed,
        "failed" | "needs_input" => ChatToolStatus::Failed,
        "not_executed" => ChatToolStatus::Cancelled,
        _ => ChatToolStatus::Interrupted,
    };
    let succeeded = status == ChatToolStatus::Completed;
    ChatToolCall {
        id: format!("tool_{}_{}", task.id, record.sequence),
        call_id: record.call_id.clone(),
        name: record.tool.clone(),
        arguments: record.arguments.clone(),
        status,
        result: if succeeded { record.output.clone() } else { String::new() },
        error: (!succeeded && !record.output.is_empty()).then(|| record.output.clone()),
        seq: 1,
        created_at: task.updated_at.clone(),
    }
}

fn exchange(
    id: String,
    input: String,
    parent: Option<String>,
    answer: ChatResponse,
    created_at: String,
) -> ChatExchange {
    ChatExchange {
        id,
        input,
        parent_response_id: parent,
        context_snapshot: Default::default(),
        languages: None,
        tools: None,
        selected_response_id: Some(answer.id.clone()),
        responses: vec![answer],
        created_at,
    }
}

fn completed_answer(id: String, route: ChatModelRoute, text: String) -> ChatResponse {
    ChatResponse {
        id,
        route,
        status: ChatResponseStatus::Completed,
        text,
        error: None,
        seq: 1,
        selected_exchange_id: None,
        usage: None,
        tool_calls: vec![],
    }
}

/// The topic of one task tree: the root's frozen history (when its parent is
/// gone), then every task in tree order with its newest child selected.
fn topic(
    root: &AgentTaskRecord,
    children: &HashMap<&str, Vec<&AgentTaskRecord>>,
    owner: &str,
) -> ChatTopic {
    let task = &root.task;
    let mut exchanges = Vec::new();
    let mut parent: Option<String> = None;
    if task.parent_id.is_some() {
        for (index, turn) in root.history.iter().enumerate() {
            let id = format!("exchange_{}_history_{index}", task.id);
            if let Some(previous) = exchanges.last_mut().and_then(|e: &mut ChatExchange| e.responses.first_mut()) {
                previous.selected_exchange_id = Some(id.clone());
            }
            let answer = completed_answer(
                format!("response_{}_history_{index}", task.id),
                route(&task.route),
                turn.output.clone(),
            );
            let answer_id = answer.id.clone();
            exchanges.push(exchange(id, turn.prompt.clone(), parent.take(), answer, task.created_at.clone()));
            parent = Some(answer_id);
        }
        // The frozen history continues into the task itself.
        if let Some(previous) = exchanges.last_mut().and_then(|e| e.responses.first_mut()) {
            previous.selected_exchange_id = Some(format!("exchange_{}", task.id));
        }
    }
    let mut queue = vec![(root, parent)];
    while let Some((record, parent)) = queue.pop() {
        let task = &record.task;
        let (status, error) = answer_status(task);
        let mut answer = ChatResponse {
            id: format!("response_{}", task.id),
            route: route(&task.route),
            status,
            text: task.output.clone(),
            error,
            seq: 1,
            selected_exchange_id: None,
            usage: None,
            tool_calls: task
                .tool_records
                .iter()
                .map(|record| tool_call(task, record))
                .collect(),
        };
        let mut kids = children.get(task.id.as_str()).cloned().unwrap_or_default();
        kids.sort_by(|a, b| a.task.created_at.cmp(&b.task.created_at).then(a.task.id.cmp(&b.task.id)));
        answer.selected_exchange_id = kids.last().map(|kid| format!("exchange_{}", kid.task.id));
        let answer_id = answer.id.clone();
        exchanges.push(exchange(
            format!("exchange_{}", task.id),
            task.prompt.clone(),
            parent,
            answer,
            task.created_at.clone(),
        ));
        for kid in kids.into_iter().rev() {
            queue.push((kid, Some(answer_id.clone())));
        }
    }
    let title: String = task
        .prompt
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("Agent")
        .trim()
        .chars()
        .take(40)
        .collect();
    let updated_at = exchanges
        .iter()
        .map(|exchange| exchange.created_at.clone())
        .max()
        .unwrap_or_else(|| task.created_at.clone());
    ChatTopic {
        id: format!("chat_agent_{}", task.id),
        assistant_id: owner.into(),
        purpose: ChatPurpose::Chat,
        title: if title.is_empty() { "Agent".into() } else { title },
        settings: settings(&task.assistant),
        revision: 1,
        created_at: task.created_at.clone(),
        updated_at,
        pinned_position: None,
        opened_at: None,
        draft: String::new(),
        selected_root_id: exchanges.first().map(|exchange| exchange.id.clone()),
        exchanges,
    }
}

impl PostgresWorkbenchRepository {
    /// Imports the Agent workspace's state file when it exists. Assistants
    /// and topics already imported are skipped, so a re-run after a partial
    /// failure completes the import. The file is renamed to `*.imported`
    /// only after everything is stored; an unreadable file stays in place.
    pub fn import_agent_state(&self, path: &Path) -> Result<AgentImport> {
        let mut report = AgentImport::default();
        if !path.exists() {
            return Ok(report);
        }
        if std::fs::metadata(path)?.len() > MAX_AGENT_BYTES {
            return Err(AppError::Config(format!(
                "{} exceeds 32 MiB and was not imported",
                path.display()
            )));
        }
        let state: AgentState = serde_json::from_slice(&std::fs::read(path)?).map_err(|error| {
            AppError::Parse(format!("Cannot import {}: {error}", path.display()))
        })?;
        if state.schema_id != AGENT_SCHEMA || state.version != 1 {
            return Err(AppError::Config(format!(
                "{} has an unsupported schema and was not imported",
                path.display()
            )));
        }
        self.import_agent_assistants(&state, &mut report)?;
        let mut children: HashMap<&str, Vec<&AgentTaskRecord>> = HashMap::new();
        let mut roots = Vec::new();
        for record in state.tasks.values() {
            match record.task.parent_id.as_deref() {
                Some(parent) if state.tasks.contains_key(parent) => {
                    children.entry(parent).or_default().push(record)
                }
                _ => roots.push(record),
            }
        }
        roots.sort_by(|a, b| a.task.created_at.cmp(&b.task.created_at).then(a.task.id.cmp(&b.task.id)));
        for root in roots {
            let owner = assistant_id(&root.task.assistant_id);
            validate_catalog_id(&owner)?;
            let topic = topic(root, &children, &owner);
            if self.topic_exists(&topic.id)? {
                report.skipped += 1;
                continue;
            }
            self.ensure_import_owner(&owner)?;
            self.insert_topic(&topic)?;
            report.topics += 1;
        }
        let target = imported_path(path);
        std::fs::rename(path, &target)?;
        report.renamed_to = Some(target);
        Ok(report)
    }

    /// Adds each Agent assistant to the catalog, or as an archived owner once
    /// the catalog is full.
    fn import_agent_assistants(&self, state: &AgentState, report: &mut AgentImport) -> Result<()> {
        let mut catalog = self
            .assistant_catalog()?
            .unwrap_or_else(AssistantCatalog::default);
        let expected = catalog.revision;
        let mut added = false;
        let mut agents: Vec<&AgentAssistant> = state.assistants.values().collect();
        agents.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        for agent in agents {
            let id = assistant_id(&agent.id);
            validate_catalog_id(&id)?;
            if catalog.assistants.iter().any(|assistant| assistant.id == id) {
                continue;
            }
            if catalog.assistants.len() >= MAX_CATALOG_ASSISTANTS {
                if self.ensure_import_owner(&id)? {
                    report.assistants += 1;
                }
                continue;
            }
            let mut settings = settings(agent);
            if settings.validate_tools().is_err() {
                settings.tools.clear();
            }
            catalog.assistants.push(Assistant {
                id,
                name: agent.name.chars().take(80).collect(),
                revision: 1,
                settings,
                display: ChatDisplayPreferences::default(),
                output_directory: None,
            });
            report.assistants += 1;
            added = true;
        }
        if added {
            self.save_assistant_catalog(catalog, expected)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
