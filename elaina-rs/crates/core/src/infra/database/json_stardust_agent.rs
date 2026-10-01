//! Stardust-owned assistants and execution journal. Durable copy precedes cache.
use crate::interface::stardust_agent::*;
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
const MAX_CATALOG: usize = 32 * 1024 * 1024;
const MAX_ASSISTANTS: usize = 64;
const MAX_TASKS: usize = 256;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentHistoryTurn {
    pub prompt: String,
    pub output: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AgentTaskRecord {
    pub task: AgentTask,
    pub history: Vec<AgentHistoryTurn>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Catalog {
    schema_id: String,
    version: u32,
    assistants: BTreeMap<String, AgentAssistant>,
    tasks: BTreeMap<String, AgentTaskRecord>,
}
impl Default for Catalog {
    fn default() -> Self {
        Self {
            schema_id: "elaina.stardust.agent.v1".into(),
            version: 1,
            assistants: BTreeMap::new(),
            tasks: BTreeMap::new(),
        }
    }
}
pub struct JsonStardustAgentStore {
    root: PathBuf,
    catalog: Mutex<Catalog>,
}
impl JsonStardustAgentStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(&root)?;
        regular_directory(&root)?;
        let path = root.join("state.json");
        let mut catalog: Catalog = match std::fs::symlink_metadata(&path) {
            Ok(_) => serde_json::from_slice(&read_bounded(&path, MAX_CATALOG)?)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Catalog::default(),
            Err(e) => return Err(e.into()),
        };
        validate(&catalog)?;
        recover_publications(&root)?;
        let mut recovered = false;
        for record in catalog
            .tasks
            .values_mut()
            .filter(|r| r.task.status.is_active())
        {
            interrupt(
                &mut record.task,
                "The application stopped before this Agent run completed. Retry explicitly to start a new task.",
            );
            advance(&mut record.task)?;
            recovered = true;
        }
        let store = Self {
            root,
            catalog: Mutex::new(catalog),
        };
        if recovered {
            let guard = store.catalog.lock().map_err(poisoned)?;
            store.flush(&guard)?;
        }
        Ok(store)
    }
    pub fn list_assistants(&self) -> Result<Vec<AgentAssistant>> {
        let mut out: Vec<_> = self
            .catalog
            .lock()
            .map_err(poisoned)?
            .assistants
            .values()
            .cloned()
            .collect();
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(out)
    }
    pub fn read_assistant(&self, id: &str) -> Result<AgentAssistant> {
        self.catalog
            .lock()
            .map_err(poisoned)?
            .assistants
            .get(id)
            .cloned()
            .ok_or_else(|| missing("assistant", id))
    }
    pub fn create_assistant(&self, assistant: AgentAssistant) -> Result<AgentAssistant> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        if next.assistants.len() >= MAX_ASSISTANTS || next.assistants.contains_key(&assistant.id) {
            return Err(invalid("Agent assistant quota or duplicate identity"));
        }
        next.assistants
            .insert(assistant.id.clone(), assistant.clone());
        self.flush(&next)?;
        *guard = next;
        Ok(assistant)
    }
    pub fn save_assistant(
        &self,
        id: &str,
        expected: u64,
        draft: AgentAssistantDraft,
    ) -> Result<AgentAssistant> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        let a = next
            .assistants
            .get_mut(id)
            .ok_or_else(|| missing("assistant", id))?;
        if a.revision != expected {
            return Err(conflict(
                "Assistant changed; reload the authoritative revision before saving",
            ));
        }
        a.name = draft.name;
        a.system_prompt = draft.system_prompt;
        a.route = draft.route;
        a.search_route = draft.search_route;
        a.tools = draft.tools;
        a.max_iterations = draft.max_iterations;
        a.max_context_messages = draft.max_context_messages;
        a.revision = a
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Assistant revision exhausted"))?;
        a.updated_at = chrono::Utc::now().to_rfc3339();
        let out = a.clone();
        self.flush(&next)?;
        *guard = next;
        Ok(out)
    }
    pub fn delete_assistant(&self, id: &str, expected: u64) -> Result<bool> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        let Some(a) = next.assistants.get(id) else {
            return Ok(false);
        };
        if a.revision != expected {
            return Err(conflict("Assistant changed; reload before deleting"));
        }
        next.assistants.remove(id);
        self.flush(&next)?;
        *guard = next;
        Ok(true)
    }
    pub fn list_tasks(&self) -> Result<Vec<AgentTask>> {
        let mut out: Vec<_> = self
            .catalog
            .lock()
            .map_err(poisoned)?
            .tasks
            .values()
            .map(|r| r.task.clone())
            .collect();
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(out)
    }
    pub fn read_task(&self, id: &str) -> Result<AgentTask> {
        Ok(self.read_record(id)?.task)
    }
    pub fn read_record(&self, id: &str) -> Result<AgentTaskRecord> {
        self.catalog
            .lock()
            .map_err(poisoned)?
            .tasks
            .get(id)
            .cloned()
            .ok_or_else(|| missing("task", id))
    }
    /// Admission validates the assistant snapshot while holding the same catalog
    /// lock as CRUD; a concurrent revocation cannot silently create a stale run.
    pub fn create_task(&self, record: AgentTaskRecord) -> Result<AgentTask> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        if next.tasks.len() >= MAX_TASKS || next.tasks.contains_key(&record.task.id) {
            return Err(invalid("Agent task quota or duplicate identity"));
        }
        if next.assistants.get(&record.task.assistant_id) != Some(&record.task.assistant) {
            return Err(conflict("Assistant changed before task admission"));
        }
        let out = record.task.clone();
        next.tasks.insert(out.id.clone(), record);
        self.flush(&next)?;
        *guard = next;
        Ok(out)
    }
    pub fn update_task(
        &self,
        id: &str,
        change: impl FnOnce(&mut AgentTask) -> Result<()>,
    ) -> Result<AgentTask> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        let record = next.tasks.get_mut(id).ok_or_else(|| missing("task", id))?;
        if !record.task.status.is_active() {
            return Err(invalid("Agent task is already terminal"));
        }
        let previous = record.task.clone();
        change(&mut record.task)?;
        let mut stable = record.task.clone();
        stable.status = previous.status;
        stable.output = previous.output.clone();
        stable.error = previous.error.clone();
        stable.tool_records = previous.tool_records.clone();
        stable.updated_at = previous.updated_at.clone();
        if stable != previous {
            return Err(invalid("Agent identity, inputs and counters are immutable"));
        }
        advance(&mut record.task)?;
        let out = record.task.clone();
        self.flush(&next)?;
        *guard = next;
        Ok(out)
    }
    pub fn delete_task(&self, id: &str) -> Result<bool> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut next = guard.clone();
        if next.tasks.remove(id).is_none() {
            return Ok(false);
        }
        self.flush(&next)?;
        *guard = next;
        Ok(true)
    }
    fn flush(&self, catalog: &Catalog) -> Result<()> {
        validate(catalog)?;
        let bytes = serde_json::to_vec(catalog)?;
        if bytes.len() > MAX_CATALOG {
            return Err(invalid("Agent catalog exceeds32MiB"));
        }
        atomic_write(&self.root.join("state.json"), &bytes)
    }
}
pub(crate) fn interrupt(task: &mut AgentTask, message: &str) {
    task.status = AgentTaskStatus::Interrupted;
    task.error = Some(message.into());
    seal_tools(
        task,
        "Interrupted before executor receipt was durably saved",
    );
}
pub(crate) fn seal_tools(task: &mut AgentTask, message: &str) {
    // Executor receipts are immutable. Exhausting their aggregate budget must
    // never prevent cancellation/restart from durably sealing pending states.
    let retained: usize = task
        .tool_records
        .iter()
        .filter(|r| {
            !matches!(
                r.status,
                AgentToolStatus::Proposed | AgentToolStatus::Running
            )
        })
        .map(|r| r.output.len())
        .sum();
    let mut remaining = (256usize * 1024).saturating_sub(retained);
    for record in &mut task.tool_records {
        let status = match record.status {
            AgentToolStatus::Proposed => AgentToolStatus::NotExecuted,
            AgentToolStatus::Running => AgentToolStatus::UnknownOutcome,
            _ => continue,
        };
        let mut end = message.len().min(MAX_AGENT_RECEIPT).min(remaining);
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        record.status = status;
        record.output = message[..end].into();
        remaining -= end;
    }
}
pub(crate) fn validate_route(route: &AgentModelRoute) -> Result<()> {
    if route.provider.is_empty()
        || route.provider != route.provider.trim()
        || route.provider.len() > 128
        || route.model.trim().is_empty()
        || route.model != route.model.trim()
        || route.model.len() > 512
        || route.provider.chars().any(char::is_control)
        || route.model.chars().any(char::is_control)
        || route
            .thinking_mode
            .as_deref()
            .is_some_and(|s| !matches!(s, "enabled" | "disabled"))
    {
        return Err(invalid("Invalid Agent provider/model route"));
    }
    Ok(())
}
pub(crate) fn validate_tools(tools: &[String]) -> Result<()> {
    let mut seen = HashSet::new();
    if tools.len() > AGENT_TOOL_IDS.len()
        || tools
            .iter()
            .any(|id| !AGENT_TOOL_IDS.contains(&id.as_str()) || !seen.insert(id))
    {
        return Err(invalid("Agent tools must be unique owned capability IDs"));
    }
    Ok(())
}
pub(crate) fn validate_draft(draft: &AgentAssistantDraft) -> Result<()> {
    if draft.name.trim().is_empty()
        || draft.name.chars().count() > 80
        || draft.name.chars().any(char::is_control)
        || draft.system_prompt.chars().count() > 12000
        || draft.system_prompt.contains('\0')
        || !(1..=32).contains(&draft.max_iterations)
        || !(2..=200).contains(&draft.max_context_messages)
    {
        return Err(invalid("Invalid Agent assistant name, prompt or limits"));
    }
    validate_route(&draft.route)?;
    if let Some(route) = &draft.search_route {
        validate_route(route)?;
    }
    validate_tools(&draft.tools)?;
    if draft
        .tools
        .iter()
        .any(|s| s == "capability.stardust_web_search")
        && draft.search_route.is_none()
    {
        return Err(invalid(
            "Web search requires an explicit supported search route",
        ));
    }
    Ok(())
}
fn validate(catalog: &Catalog) -> Result<()> {
    if catalog.schema_id != "elaina.stardust.agent.v1"
        || catalog.version != 1
        || catalog.assistants.len() > MAX_ASSISTANTS
        || catalog.tasks.len() > MAX_TASKS
    {
        return Err(invalid("Unsupported Agent catalog"));
    }
    for (id, a) in &catalog.assistants {
        validate_assistant(a)?;
        if id != &a.id {
            return Err(invalid("Agent assistant catalog key mismatch"));
        }
    }
    for (id, r) in &catalog.tasks {
        let t = &r.task;
        validate_assistant(&t.assistant)?;
        validate_route(&t.route)?;
        validate_tools(&t.tools)?;
        if !valid_id(id)
            || id != &t.id
            || t.assistant_id != t.assistant.id
            || t.assistant_revision != t.assistant.revision
            || t.tools.iter().any(|id| !t.assistant.tools.contains(id))
            || t.parent_id
                .as_deref()
                .is_some_and(|id| !valid_id(id) || id == t.id)
            || t.prompt.trim().is_empty()
            || t.prompt.chars().count() > 12000
            || t.prompt.contains('\0')
            || t.seq.checked_add(1) != Some(t.revision)
            || t.output.len() > MAX_AGENT_OUTPUT
            || t.error.as_ref().is_some_and(|s| s.len() > 8000)
            || t.created_at.len() > 64
            || t.updated_at.len() > 64
            || t.tool_records.len() > 48
            || r.history.len() * 2 > t.assistant.max_context_messages
            || serde_json::to_vec(&r.history)?.len() > MAX_AGENT_TRANSCRIPT
        {
            return Err(invalid("Invalid Agent task inputs, bounds or revision"));
        }
        if t.status.is_active() && t.error.is_some()
            || t.status == AgentTaskStatus::Completed && t.error.is_some()
        {
            return Err(invalid("Invalid Agent task error state"));
        }
        let (mut calls, mut sequence, mut total_args, mut total_receipts) =
            (HashSet::new(), 1u64, 0usize, 0usize);
        for tool in &t.tool_records {
            total_args += tool.arguments.len();
            total_receipts += tool.output.len();
            if tool.sequence != sequence
                || !calls.insert(&tool.call_id)
                || tool.call_id.is_empty()
                || tool.call_id != tool.call_id.trim()
                || tool.call_id.len() > 128
                || tool.call_id.chars().any(char::is_control)
                || !t.tools.contains(&tool.tool)
                || tool.arguments.len() > MAX_AGENT_ARGUMENTS
                || !serde_json::from_str::<serde_json::Value>(&tool.arguments)
                    .is_ok_and(|v| v.is_object())
                || tool.output.len() > MAX_AGENT_RECEIPT
                || !t.status.is_active()
                    && matches!(
                        tool.status,
                        AgentToolStatus::Proposed | AgentToolStatus::Running
                    )
            {
                return Err(invalid("Invalid Agent tool journal"));
            }
            sequence += 1;
        }
        if total_args > 256 * 1024 || total_receipts > 256 * 1024 {
            return Err(invalid("Agent tool journal total exceeds bounds"));
        }
        for h in &r.history {
            if h.prompt.trim().is_empty()
                || h.prompt.chars().count() > 12000
                || h.output.len() > MAX_AGENT_OUTPUT
            {
                return Err(invalid("Invalid frozen Agent history"));
            }
        }
    }
    Ok(())
}
fn validate_assistant(a: &AgentAssistant) -> Result<()> {
    validate_draft(&a.draft())?;
    if !valid_id(&a.id) || a.revision == 0 || a.created_at.len() > 64 || a.updated_at.len() > 64 {
        return Err(invalid("Invalid Agent assistant identity"));
    }
    Ok(())
}
fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
fn advance(t: &mut AgentTask) -> Result<()> {
    t.seq = t
        .seq
        .checked_add(1)
        .ok_or_else(|| invalid("Agent sequence exhausted"))?;
    t.revision = t
        .revision
        .checked_add(1)
        .ok_or_else(|| invalid("Agent revision exhausted"))?;
    t.updated_at = chrono::Utc::now().to_rfc3339();
    Ok(())
}
fn conflict(message: &str) -> AppError {
    AppError::Conflict {
        code: "STARDUST_AGENT_STALE".into(),
        message: message.into(),
        details: serde_json::Value::Null,
    }
}
fn missing(kind: &str, id: &str) -> AppError {
    AppError::NotFound(format!("Agent {kind} '{id}' not found"))
}
fn invalid(message: &str) -> AppError {
    AppError::Config(message.into())
}
fn poisoned<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Agent store lock poisoned".into())
}
fn regular_directory(path: &Path) -> Result<()> {
    let m = std::fs::symlink_metadata(path)?;
    if !m.is_dir() || m.file_type().is_symlink() {
        return Err(invalid("Agent storage directory is invalid"));
    }
    Ok(())
}
fn read_bounded(path: &Path, max: usize) -> Result<Vec<u8>> {
    let m = std::fs::symlink_metadata(path)?;
    if !m.is_file() || m.file_type().is_symlink() || m.len() > max as u64 {
        return Err(invalid("Agent file type/size invalid"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take((max + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(invalid("Agent file grew beyond limit"));
    }
    Ok(bytes)
}
fn recover_publications(root: &Path) -> Result<()> {
    let mut owned = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|s| s.strip_prefix("state.agent-save_"))
            .and_then(|s| s.strip_suffix(".tmp"))
        else {
            continue;
        };
        let Some((millis, sequence)) = id.split_once('_') else {
            continue;
        };
        if !millis.parse::<i64>().is_ok_and(|n| n.to_string() == millis)
            || !sequence
                .parse::<u64>()
                .is_ok_and(|n| n > 0 && n.to_string() == sequence)
        {
            continue;
        }
        let m = std::fs::symlink_metadata(entry.path())?;
        if !m.is_file() || m.file_type().is_symlink() || m.len() > MAX_CATALOG as u64 {
            return Err(invalid("Invalid abandoned Agent publication"));
        }
        owned.push(entry.path());
        if owned.len() > MAX_TASKS {
            return Err(invalid("Too many abandoned Agent publications"));
        }
    }
    for path in owned {
        std::fs::remove_file(path)?;
    }
    Ok(())
}
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Ok(m) = std::fs::symlink_metadata(path) {
        if !m.is_file() || m.file_type().is_symlink() {
            return Err(invalid("Agent target is not a regular file"));
        }
    }
    let temp = path.with_extension(format!(
        "{}.tmp",
        crate::interface::new_protocol_id("agent-save")
    ));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        replace_file(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result.map_err(AppError::from)
}
#[cfg(not(target_os = "windows"))]
fn replace_file(temp: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::rename(temp, target)
}
#[cfg(target_os = "windows")]
fn replace_file(temp: &Path, target: &Path) -> std::io::Result<()> {
    if !target.exists() {
        return std::fs::rename(temp, target);
    }
    use std::{ffi::c_void, os::windows::ffi::OsStrExt};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn ReplaceFileW(
            target: *const u16,
            temp: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *mut c_void,
            reserved: *mut c_void,
        ) -> i32;
    }
    let target: Vec<_> = target
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let temp: Vec<_> = temp
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    if unsafe {
        ReplaceFileW(
            target.as_ptr(),
            temp.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
