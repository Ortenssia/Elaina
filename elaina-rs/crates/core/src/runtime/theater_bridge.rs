//! Standardized `TavernBridge` coarse-grained batch handlers (`variables.batch`,
//! `messages.batch`, `lorebook.batch`) and `SlashEngine` Theater adapter.
//! Keeps bridge CRUD logic modular outside `theater.rs` while sharing debounced
//! `TheaterCatalog` persistence (`400ms` idle coalescing + immediate read-after-write).

use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::stage::{
    LorebookEntry, LorebookPosition, PromptRole, StageBeat, StageSurface, Worldbook,
    STAGE_BEAT_SCHEMA_ID,
};
use crate::infra::database::MemoryRepo;
use crate::infra::embedding::local_e5::LocalE5Embedder;
use crate::infra::loader::config::RuntimeConfig;
use crate::interface::bus::EventBus;
use crate::interface::new_protocol_id;
use crate::service::performance::{
    clean_opening_speech_text, evaluate_slash_pipeline, expand_cbs_macros,
    strip_mvu_tags_for_display_and_history, CbsContext, SlashExecutionHost,
};
use crate::{AppError, Result};

use super::theater::{
    collect_active_worldbooks, resolve_effective_persona, worldbook_matches_card_links,
    TheaterCatalog, TheaterManager, TheaterSession, TheaterStoryNode, TheaterTurn,
};
use crate::infra::providers::client_factory::build_clients;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct BridgeGenerateRawRequest {
    #[serde(default, alias = "userInput", alias = "prompt")]
    pub user_input: Option<String>,
    #[serde(default, alias = "systemPrompt", alias = "system")]
    pub system_prompt: Option<String>,
    #[serde(default, alias = "orderedPrompts")]
    pub ordered_prompts: Option<Vec<Value>>,
    #[serde(default)]
    pub injects: Option<Vec<Value>>,
    #[serde(default, alias = "maxTokens")]
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariableScope {
    Global,
    Chat,
    Message,
    Character,
}

impl VariableScope {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "global" => Self::Global,
            "message" | "floor" => Self::Message,
            "character" | "char" | "card" => Self::Character,
            _ => Self::Chat,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableBatchOp {
    /// `"get"` | `"replace"` | `"merge"` | `"delete"` | `"add"`
    pub op: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub message_id: Option<i64>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub vars: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageBatchOp {
    /// `"get"` | `"set"` | `"create"` | `"delete"` | `"hide"` | `"unhide"`
    pub op: String,
    #[serde(default)]
    pub range: Option<Value>,
    #[serde(default)]
    pub message_id: Option<i64>,
    #[serde(default)]
    pub message_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub swipe_id: Option<usize>,
    #[serde(default)]
    pub hidden: Option<bool>,
    #[serde(default)]
    pub stat_data: Option<Value>,
    #[serde(default)]
    pub messages: Option<Vec<Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LorebookBatchOp {
    /// `"get_char_worldbook_names"` | `"get_entries"` | `"set_entries"` | `"create_entries"` | `"delete_entries"`
    pub op: String,
    #[serde(default)]
    pub worldbook_name: Option<String>,
    #[serde(default)]
    pub worldbook_id: Option<String>,
    #[serde(default)]
    pub entries: Option<Vec<Value>>,
    #[serde(default)]
    pub entry_ids: Option<Vec<String>>,
}

fn value_to_scalar_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn deep_merge_json(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t_map), Value::Object(p_map)) => {
            for (k, v) in p_map {
                deep_merge_json(t_map.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (t, p) => {
            *t = p.clone();
        }
    }
}

fn delete_nested_json_path(root: &mut Value, raw_path: &str) -> bool {
    let clean = raw_path
        .trim()
        .strip_prefix("stat_data.")
        .or_else(|| raw_path.trim().strip_prefix("stat_data/"))
        .unwrap_or(raw_path.trim());
    let segs: Vec<&str> = clean
        .split(['.', '/'])
        .filter(|s| !s.is_empty())
        .collect();
    if segs.is_empty() {
        return false;
    }
    let mut cur = root;
    for seg in &segs[..segs.len() - 1] {
        let Some(next) = cur.as_object_mut().and_then(|m| m.get_mut(*seg)) else {
            return false;
        };
        cur = next;
    }
    cur.as_object_mut()
        .and_then(|m| m.remove(segs[segs.len() - 1]))
        .is_some()
}

fn add_var_string_value(existing: &str, delta: &str) -> String {
    match (existing.trim().parse::<f64>(), delta.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) => {
            let sum = a + b;
            if sum.fract() == 0.0 {
                format!("{}", sum as i64)
            } else {
                sum.to_string()
            }
        }
        _ => format!("{existing}{delta}"),
    }
}

fn resolve_floor_index(total: usize, raw_id: i64) -> Option<usize> {
    if total == 0 {
        return None;
    }
    let idx = if raw_id < 0 {
        total as i64 + raw_id
    } else {
        raw_id
    };
    if idx < 0 || (idx as usize) >= total {
        None
    } else {
        Some(idx as usize)
    }
}

/// Resolves the `story_nodes` index for a given active-branch floor index (or active leaf if `None`).
fn resolve_node_index_for_floor(session: &TheaterSession, message_id: Option<i64>) -> Option<usize> {
    if session.story_nodes.is_empty() {
        return None;
    }
    let target_node_id = if let Some(mid) = message_id {
        let floor_idx = resolve_floor_index(session.turns.len(), mid)?;
        let turn = &session.turns[floor_idx];
        if turn.role == "user" {
            turn.id.strip_prefix("user_").unwrap_or(&turn.id).to_string()
        } else {
            turn.id.clone()
        }
    } else {
        session
            .active_leaf_id
            .clone()
            .or_else(|| session.story_nodes.last().map(|n| n.id.clone()))?
    };

    session
        .story_nodes
        .iter()
        .position(|n| n.id == target_node_id)
}

fn active_branch_stat_data(session: &TheaterSession, message_id: Option<i64>) -> Value {
    if let Some(node_idx) = resolve_node_index_for_floor(session, message_id) {
        if let Some(sd) = &session.story_nodes[node_idx].stat_data {
            return sd.clone();
        }
        if let Some(sd) = &session.story_nodes[node_idx].stage_turn.stat_data {
            return sd.clone();
        }
    }
    for turn in session.turns.iter().rev() {
        if let Some(sd) = &turn.stat_data {
            if sd.as_object().map(|m| !m.is_empty()).unwrap_or(false) {
                return sd.clone();
            }
        }
    }
    json!({})
}

fn write_node_stat_data(
    session: &mut TheaterSession,
    message_id: Option<i64>,
    next_stat: Value,
    merge: bool,
) {
    let Some(node_idx) = resolve_node_index_for_floor(session, message_id) else {
        return;
    };
    let merged = if merge {
        let mut base = session.story_nodes[node_idx]
            .stat_data
            .clone()
            .or_else(|| session.story_nodes[node_idx].stage_turn.stat_data.clone())
            .unwrap_or_else(|| json!({}));
        deep_merge_json(&mut base, &next_stat);
        base
    } else {
        next_stat
    };
    session.story_nodes[node_idx].stat_data = Some(merged.clone());
    session.story_nodes[node_idx].stage_turn.stat_data = Some(merged);
    session.rebuild_active_turns();
}

fn build_scope_envelope(
    scope: VariableScope,
    catalog: &TheaterCatalog,
    session_idx: usize,
    message_id: Option<i64>,
) -> Value {
    let session = &catalog.sessions[session_idx];
    match scope {
        VariableScope::Global => serde_json::to_value(&catalog.global_vars).unwrap_or_else(|_| json!({})),
        VariableScope::Character => serde_json::to_value(
            catalog
                .card_vars
                .get(&session.card_id)
                .cloned()
                .unwrap_or_default(),
        )
        .unwrap_or_else(|_| json!({})),
        VariableScope::Message => {
            json!({ "stat_data": active_branch_stat_data(session, message_id) })
        }
        VariableScope::Chat => {
            let mut map = serde_json::Map::new();
            for (k, v) in &session.variables {
                map.insert(k.clone(), Value::String(v.clone()));
            }
            map.insert(
                "stat_data".into(),
                active_branch_stat_data(session, message_id),
            );
            Value::Object(map)
        }
    }
}

fn format_floor_messages(session: &TheaterSession, char_name: &str, persona_name: &str) -> Vec<Value> {
    let fallback_stat = active_branch_stat_data(session, None);
    session
        .turns
        .iter()
        .enumerate()
        .map(|(idx, turn)| {
            let is_user = turn.role == "user";
            let text = if is_user {
                turn.user_input.clone().unwrap_or_default()
            } else {
                turn.raw_output.clone().unwrap_or_else(|| {
                    turn.beats
                        .iter()
                        .map(|b| b.display_text.trim())
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n\n")
                })
            };
            let hidden = session.hidden_turn_ids.iter().any(|id| id == &turn.id);
            let stat = turn
                .stat_data
                .clone()
                .unwrap_or_else(|| fallback_stat.clone());
            json!({
                "message_id": idx,
                "turn_id": turn.id,
                "name": if is_user { persona_name } else { char_name },
                "role": if is_user { "user" } else { "assistant" },
                "is_user": is_user,
                "message": text,
                "hidden": hidden,
                "data": { "stat_data": stat },
            })
        })
        .collect()
}

fn parse_floor_range_indices(range: Option<&Value>, total: usize) -> Vec<usize> {
    if total == 0 {
        return Vec::new();
    }
    let Some(val) = range else {
        return (0..total).collect();
    };
    if let Some(n) = val.as_i64() {
        return resolve_floor_index(total, n).into_iter().collect();
    }
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
            return (0..total).collect();
        }
        // Parse single positive or negative integer (e.g. "-1", "0", "3") BEFORE splitting range!
        if let Ok(n) = trimmed.parse::<i64>() {
            return resolve_floor_index(total, n).into_iter().collect();
        }
        // Find the range separator '-' after index 0 (supporting "-3--1", "0-2", "-2-5").
        if let Some(sep_offset) = trimmed[1..].find('-') {
            let split_at = sep_offset + 1;
            let a = trimmed[..split_at].trim();
            let b = trimmed[split_at + 1..].trim();
            let lo = a
                .parse::<i64>()
                .ok()
                .and_then(|n| resolve_floor_index(total, n))
                .unwrap_or(0);
            let hi = b
                .parse::<i64>()
                .ok()
                .and_then(|n| resolve_floor_index(total, n))
                .unwrap_or(total - 1);
            if lo <= hi {
                return (lo..=hi).collect();
            }
            return Vec::new();
        }
    }
    (0..total).collect()
}

fn normalize_wb_name(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    trimmed
        .strip_suffix(".json")
        .unwrap_or(&trimmed)
        .trim()
        .to_string()
}

fn parse_lorebook_position(raw: Option<&str>) -> LorebookPosition {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "before_char" | "before" | "0" => LorebookPosition::BeforeChar,
        "at_depth" | "in_chat" | "4" => LorebookPosition::AtDepth,
        _ => LorebookPosition::AfterChar,
    }
}

fn parse_prompt_role(raw: Option<&str>) -> PromptRole {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "user" | "1" => PromptRole::User,
        "assistant" | "2" => PromptRole::Assistant,
        _ => PromptRole::System,
    }
}

fn parse_string_vec(val: Option<&Value>) -> Option<Vec<String>> {
    let v = val?;
    if let Some(arr) = v.as_array() {
        return Some(
            arr.iter()
                .filter_map(|item| item.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect(),
        );
    }
    if let Some(s) = v.as_str() {
        return Some(
            s.split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect(),
        );
    }
    None
}

fn patch_lorebook_entry(entry: &mut LorebookEntry, patch: &Value) {
    let Some(obj) = patch.as_object() else {
        return;
    };
    if let Some(name) = obj
        .get("name")
        .or_else(|| obj.get("comment"))
        .and_then(Value::as_str)
    {
        entry.name = name.to_string();
    }
    if let Some(keys) = parse_string_vec(obj.get("keys").or_else(|| obj.get("key"))) {
        entry.keys = keys;
    }
    if let Some(sec) = parse_string_vec(
        obj.get("secondaryKeys")
            .or_else(|| obj.get("secondary_keys"))
            .or_else(|| obj.get("keysecondary")),
    ) {
        entry.secondary_keys = sec;
    }
    if let Some(content) = obj.get("content").and_then(Value::as_str) {
        entry.content = content.to_string();
    }
    if let Some(enabled) = obj.get("enabled").and_then(Value::as_bool) {
        entry.enabled = enabled;
    } else if let Some(disable) = obj.get("disable").and_then(Value::as_bool) {
        entry.enabled = !disable;
    }
    if let Some(constant) = obj.get("constant").and_then(Value::as_bool) {
        entry.constant = constant;
    }
    if let Some(selective) = obj.get("selective").and_then(Value::as_bool) {
        entry.selective = selective;
    }
    if let Some(use_regex) = obj
        .get("useRegex")
        .or_else(|| obj.get("use_regex"))
        .and_then(Value::as_bool)
    {
        entry.use_regex = use_regex;
    }
    if let Some(recursive) = obj.get("recursive").and_then(Value::as_bool) {
        entry.recursive = recursive;
    }
    if let Some(prevent) = obj
        .get("preventRecursion")
        .or_else(|| obj.get("prevent_recursion"))
        .and_then(Value::as_bool)
    {
        entry.prevent_recursion = prevent;
    }
    if let Some(priority) = obj.get("priority").and_then(Value::as_i64) {
        entry.priority = priority as i32;
    }
    if let Some(order) = obj.get("order").and_then(Value::as_i64) {
        entry.order = order as i32;
    }
    if let Some(depth) = obj.get("depth").and_then(Value::as_u64) {
        entry.depth = depth as usize;
    }
    if let Some(pos_val) = obj.get("position") {
        if let Some(pos) = pos_val.as_str() {
            entry.position = parse_lorebook_position(Some(pos));
        } else if let Some(n) = pos_val.as_i64() {
            entry.position = parse_lorebook_position(Some(&n.to_string()));
        }
    }
    if let Some(role_val) = obj.get("role") {
        if let Some(role) = role_val.as_str() {
            entry.role = parse_prompt_role(Some(role));
        } else if let Some(n) = role_val.as_i64() {
            entry.role = parse_prompt_role(Some(&n.to_string()));
        }
    }
}

fn new_lorebook_entry_from_json(raw: &Value) -> LorebookEntry {
    let id = raw
        .get("id")
        .or_else(|| raw.get("uid"))
        .map(value_to_scalar_string)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| new_protocol_id("lore"));
    let mut entry = LorebookEntry {
        id,
        name: String::new(),
        keys: Vec::new(),
        secondary_keys: Vec::new(),
        content: String::new(),
        priority: 10,
        order: 100,
        position: LorebookPosition::AfterChar,
        depth: 4,
        role: PromptRole::System,
        enabled: true,
        constant: false,
        selective: false,
        use_regex: false,
        recursive: false,
        prevent_recursion: false,
        case_sensitive: false,
        match_whole_words: false,
        scan_depth: None,
        selective_logic: crate::domain::stage::LorebookSelectiveLogic::AndAny,
        exclude_recursion: false,
        sticky: None,
        cooldown: None,
        delay: None,
        use_probability: false,
        probability: 100,
        group: String::new(),
        group_weight: 100,
        extensions: None,
    };
    patch_lorebook_entry(&mut entry, raw);
    entry
}

fn resolve_target_worldbook_index(
    catalog: &TheaterCatalog,
    session_idx: usize,
    worldbook_id: Option<&str>,
    worldbook_name: Option<&str>,
) -> Option<usize> {
    let has_explicit_id = worldbook_id.is_some_and(|s| !s.trim().is_empty());
    let has_explicit_name = worldbook_name.is_some_and(|s| !s.trim().is_empty());
    if let Some(wid) = worldbook_id.filter(|s| !s.trim().is_empty()) {
        if let Some(idx) = catalog.worldbooks.iter().position(|w| w.id == wid.trim()) {
            return Some(idx);
        }
    }
    if let Some(wname) = worldbook_name.filter(|s| !s.trim().is_empty()) {
        let norm = normalize_wb_name(wname);
        if let Some(idx) = catalog
            .worldbooks
            .iter()
            .position(|w| normalize_wb_name(&w.name) == norm || w.id == wname.trim())
        {
            return Some(idx);
        }
    }
    // Never silently fall back to an unrelated worldbook when the caller named a specific one.
    if has_explicit_id || has_explicit_name {
        return None;
    }
    // Default to first mounted or card-linked worldbook for this session.
    let session = &catalog.sessions[session_idx];
    let card = catalog.cards.iter().find(|c| c.id == session.card_id);
    if let Some(first_id) = session.worldbook_ids.first() {
        if let Some(idx) = catalog.worldbooks.iter().position(|w| &w.id == first_id) {
            return Some(idx);
        }
    }
    if let Some(c) = card {
        if let Some(idx) = catalog
            .worldbooks
            .iter()
            .position(|wb| worldbook_matches_card_links(wb, c))
        {
            return Some(idx);
        }
    }
    None
}

fn sync_chat_vars_to_active_leaf(session: &mut TheaterSession) {
    let vars_snapshot = session.variables.clone();
    if let Some(leaf_id) = session.active_leaf_id.clone() {
        if let Some(node) = session.story_nodes.iter_mut().find(|n| n.id == leaf_id) {
            node.variables = Some(vars_snapshot);
        }
    } else if let Some(last) = session.story_nodes.last_mut() {
        last.variables = Some(vars_snapshot);
    }
}

impl TheaterManager {
    /// Coarse-grained four-scope variables batch handler (`global` / `chat` / `message` / `character`).
    /// Mutations apply immediately in memory and coalesce disk persistence via `mark_catalog_dirty()`.
    pub fn bridge_variables_batch(
        &self,
        session_id: &str,
        ops: Vec<VariableBatchOp>,
    ) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let session_idx = catalog
            .sessions
            .iter()
            .position(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        catalog.sessions[session_idx].ensure_story_tree();

        let mut results = Vec::with_capacity(ops.len());
        let mut mutated = false;

        for op in ops {
            let scope = VariableScope::from_str_lossy(op.scope.as_deref().unwrap_or("chat"));
            let kind = op.op.trim().to_ascii_lowercase();
            let card_id = catalog.sessions[session_idx].card_id.clone();

            match kind.as_str() {
                "get" => {
                    if let Some(key) = op.key.as_deref().filter(|k| !k.trim().is_empty()) {
                        let val = match scope {
                            VariableScope::Global => catalog
                                .global_vars
                                .get(key)
                                .cloned()
                                .unwrap_or_default(),
                            VariableScope::Character => catalog
                                .card_vars
                                .get(&card_id)
                                .and_then(|m| m.get(key))
                                .cloned()
                                .unwrap_or_default(),
                            VariableScope::Chat => catalog.sessions[session_idx]
                                .variables
                                .get(key)
                                .cloned()
                                .unwrap_or_default(),
                            VariableScope::Message => {
                                let sd = active_branch_stat_data(
                                    &catalog.sessions[session_idx],
                                    op.message_id,
                                );
                                sd.get(key).map(value_to_scalar_string).unwrap_or_default()
                            }
                        };
                        results.push(Value::String(val));
                    } else {
                        results.push(build_scope_envelope(scope, &catalog, session_idx, op.message_id));
                    }
                }
                "replace" | "merge" => {
                    let is_merge = kind == "merge";
                    let payload = op.vars.clone().or_else(|| {
                        op.key.as_ref().map(|k| {
                            let mut m = serde_json::Map::new();
                            m.insert(k.clone(), op.value.clone().unwrap_or(Value::Null));
                            Value::Object(m)
                        })
                    });
                    if let Some(Value::Object(map)) = payload {
                        match scope {
                            VariableScope::Global => {
                                if !is_merge {
                                    catalog.global_vars.clear();
                                }
                                for (k, v) in map {
                                    catalog.global_vars.insert(k, value_to_scalar_string(&v));
                                }
                            }
                            VariableScope::Character => {
                                let entry = catalog.card_vars.entry(card_id).or_default();
                                if !is_merge {
                                    entry.clear();
                                }
                                for (k, v) in map {
                                    entry.insert(k, value_to_scalar_string(&v));
                                }
                            }
                            VariableScope::Message => {
                                let next_stat = map
                                    .get("stat_data")
                                    .cloned()
                                    .unwrap_or(Value::Object(map));
                                write_node_stat_data(
                                    &mut catalog.sessions[session_idx],
                                    op.message_id,
                                    next_stat,
                                    is_merge,
                                );
                            }
                            VariableScope::Chat => {
                                let mut next_stat: Option<Value> = None;
                                if !is_merge {
                                    catalog.sessions[session_idx].variables.clear();
                                }
                                for (k, v) in map {
                                    if k == "stat_data" {
                                        next_stat = Some(v);
                                    } else {
                                        catalog.sessions[session_idx]
                                            .variables
                                            .insert(k, value_to_scalar_string(&v));
                                    }
                                }
                                sync_chat_vars_to_active_leaf(&mut catalog.sessions[session_idx]);
                                if let Some(sd) = next_stat {
                                    write_node_stat_data(
                                        &mut catalog.sessions[session_idx],
                                        op.message_id,
                                        sd,
                                        is_merge,
                                    );
                                }
                            }
                        }
                        mutated = true;
                    }
                    results.push(build_scope_envelope(scope, &catalog, session_idx, op.message_id));
                }
                "add" => {
                    let key = op.key.as_deref().unwrap_or("").trim();
                    let delta = op
                        .value
                        .as_ref()
                        .map(value_to_scalar_string)
                        .unwrap_or_default();
                    let next = if !key.is_empty() {
                        mutated = true;
                        match scope {
                            VariableScope::Global => {
                                let cur = catalog.global_vars.get(key).cloned().unwrap_or_default();
                                let val = add_var_string_value(&cur, &delta);
                                catalog.global_vars.insert(key.to_string(), val.clone());
                                val
                            }
                            VariableScope::Character => {
                                let map = catalog.card_vars.entry(card_id).or_default();
                                let cur = map.get(key).cloned().unwrap_or_default();
                                let val = add_var_string_value(&cur, &delta);
                                map.insert(key.to_string(), val.clone());
                                val
                            }
                            VariableScope::Chat | VariableScope::Message => {
                                let cur = catalog.sessions[session_idx]
                                    .variables
                                    .get(key)
                                    .cloned()
                                    .unwrap_or_default();
                                let val = add_var_string_value(&cur, &delta);
                                catalog.sessions[session_idx]
                                    .variables
                                    .insert(key.to_string(), val.clone());
                                sync_chat_vars_to_active_leaf(&mut catalog.sessions[session_idx]);
                                val
                            }
                        }
                    } else {
                        String::new()
                    };
                    results.push(Value::String(next));
                }
                "delete" => {
                    let key = op.key.as_deref().unwrap_or("").trim();
                    let removed = if key.is_empty() {
                        false
                    } else {
                        match scope {
                            VariableScope::Global => catalog.global_vars.remove(key).is_some(),
                            VariableScope::Character => catalog
                                .card_vars
                                .get_mut(&card_id)
                                .and_then(|m| m.remove(key))
                                .is_some(),
                            VariableScope::Message => {
                                let mut sd = active_branch_stat_data(
                                    &catalog.sessions[session_idx],
                                    op.message_id,
                                );
                                let ok = delete_nested_json_path(&mut sd, key);
                                if ok {
                                    write_node_stat_data(
                                        &mut catalog.sessions[session_idx],
                                        op.message_id,
                                        sd,
                                        false,
                                    );
                                }
                                ok
                            }
                            VariableScope::Chat => {
                                if key.starts_with("stat_data.") || key.starts_with("stat_data/") {
                                    let mut sd = active_branch_stat_data(
                                        &catalog.sessions[session_idx],
                                        op.message_id,
                                    );
                                    let ok = delete_nested_json_path(&mut sd, key);
                                    if ok {
                                        write_node_stat_data(
                                            &mut catalog.sessions[session_idx],
                                            op.message_id,
                                            sd,
                                            false,
                                        );
                                    }
                                    ok
                                } else {
                                    let ok = catalog.sessions[session_idx]
                                        .variables
                                        .remove(key)
                                        .is_some();
                                    if ok {
                                        sync_chat_vars_to_active_leaf(
                                            &mut catalog.sessions[session_idx],
                                        );
                                    }
                                    ok
                                }
                            }
                        }
                    };
                    if removed {
                        mutated = true;
                    }
                    results.push(Value::Bool(removed));
                }
                _ => {
                    results.push(Value::Null);
                }
            }
        }

        if mutated {
            catalog.sessions[session_idx].updated_at = Utc::now().to_rfc3339();
        }
        let session_clone = catalog.sessions[session_idx].clone();
        let global_vars = catalog.global_vars.clone();
        let char_vars = catalog
            .card_vars
            .get(&session_clone.card_id)
            .cloned()
            .unwrap_or_default();
        let active_stat = active_branch_stat_data(&session_clone, None);
        drop(catalog);

        if mutated {
            self.mark_catalog_dirty();
        }

        Ok(json!({
            "session": session_clone,
            "globalVars": global_vars,
            "charVars": char_vars,
            "activeStatData": active_stat,
            "mutated": mutated,
            "results": results,
        }))
    }

    /// Coarse-grained active-branch floor message CRUD (`get`, `set`, `create`, `delete`, `hide`, `unhide`).
    pub fn bridge_messages_batch(
        &self,
        session_id: &str,
        ops: Vec<MessageBatchOp>,
    ) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let session_idx = catalog
            .sessions
            .iter()
            .position(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        catalog.sessions[session_idx].ensure_story_tree();

        let card_id = catalog.sessions[session_idx].card_id.clone();
        let card_opt = catalog.cards.iter().find(|c| c.id == card_id).cloned();
        let char_name = card_opt
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "角色".into());
        let persona_name = catalog.sessions[session_idx]
            .user_name_override
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                let pid = catalog.sessions[session_idx]
                    .persona_id
                    .as_deref()
                    .or(catalog.default_persona_id.as_deref());
                pid.and_then(|id| catalog.personas.iter().find(|p| p.id == id))
                    .map(|p| p.name.clone())
            })
            .unwrap_or_else(|| "旅人".into());

        let mut results = Vec::with_capacity(ops.len());
        let mut mutated = false;

        for op in ops {
            let kind = op.op.trim().to_ascii_lowercase();
            match kind.as_str() {
                "get" => {
                    let all = format_floor_messages(
                        &catalog.sessions[session_idx],
                        &char_name,
                        &persona_name,
                    );
                    let indices = parse_floor_range_indices(op.range.as_ref(), all.len());
                    let sliced: Vec<Value> = indices
                        .into_iter()
                        .filter_map(|i| all.get(i).cloned())
                        .collect();
                    results.push(Value::Array(sliced));
                }
                "set" => {
                    let session = &mut catalog.sessions[session_idx];
                    let Some(floor_idx) = op
                        .message_id
                        .and_then(|mid| resolve_floor_index(session.turns.len(), mid))
                    else {
                        results.push(Value::Bool(false));
                        continue;
                    };
                    let turn = session.turns[floor_idx].clone();
                    let is_user = turn.role == "user";
                    let node_id = if is_user {
                        turn.id.strip_prefix("user_").unwrap_or(&turn.id).to_string()
                    } else {
                        turn.id.clone()
                    };
                    if let Some(node) = session.story_nodes.iter_mut().find(|n| n.id == node_id) {
                        let mut applied_text: Option<(String, String, Option<String>)> = None;
                        let mut node_changed = false;
                        // Allow floor-0 `swipe_id` switch even when callers pass an empty `message: ""`.
                        let prefer_swipe = !is_user
                            && floor_idx == 0
                            && op.swipe_id.is_some()
                            && op.message.as_deref().map_or(true, |s| s.trim().is_empty());
                        if !prefer_swipe {
                            if let Some(msg_text) = &op.message {
                                applied_text = Some((msg_text.clone(), msg_text.clone(), None));
                            }
                        }
                        if applied_text.is_none() && !is_user && floor_idx == 0 {
                            if let (Some(swipe_idx), Some(card)) = (op.swipe_id, card_opt.as_ref()) {
                                let raw_greeting_opt = if swipe_idx == 0 {
                                    Some(card.first_mes.as_str())
                                } else {
                                    card.alternate_greetings
                                        .get(swipe_idx - 1)
                                        .map(String::as_str)
                                        .filter(|s| !s.trim().is_empty())
                                };
                                if let Some(raw_greeting) = raw_greeting_opt {
                                    let cbs_ctx = CbsContext {
                                        char_name: &char_name,
                                        user_name: &persona_name,
                                        session_id: &session.id,
                                        turn_index: 0,
                                    };
                                    let expanded = expand_cbs_macros(raw_greeting, &cbs_ctx);
                                    let cleaned = strip_mvu_tags_for_display_and_history(&expanded);
                                    let speech = clean_opening_speech_text(&cleaned);
                                    applied_text = Some((expanded, cleaned, Some(speech)));
                                    session.greeting_index = Some(swipe_idx);
                                    let prefix = format!("{} · 开场白 ", card.name);
                                    if session.title.starts_with(&prefix) {
                                        session.title = format!("{prefix}{}", swipe_idx + 1);
                                    }
                                }
                            }
                        }

                        if let Some((raw_text, display_text, speech_opt)) = applied_text {
                            node_changed = true;
                            if is_user {
                                node.user_input = Some(raw_text);
                            } else {
                                node.stage_turn.raw_output = Some(raw_text);
                                if let Some(first) = node.stage_turn.beats.first_mut() {
                                    first.display_text = display_text;
                                    if let Some(sp) = speech_opt {
                                        first.speech_text = sp;
                                    }
                                    node.stage_turn.beats.truncate(1);
                                } else {
                                    node.stage_turn.beats.push(StageBeat {
                                        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                                        sequence: 1,
                                        surface: StageSurface::Theater,
                                        speaker_id: char_name.clone(),
                                        display_text,
                                        speech_text: speech_opt.unwrap_or_default(),
                                        speech_language: "zh".into(),
                                        emotion: "neutral".into(),
                                        motion: "none".into(),
                                        posture: None,
                                        pause_after_ms: 0,
                                        presence_level: crate::domain::stage::PresenceLevel::L3Dialogue,
                                        camera: None,
                                        scene_directive: None,
                                        final_beat: true,
                                    });
                                }
                            }
                        }
                        if let Some(sd) = &op.stat_data {
                            node_changed = true;
                            node.stat_data = Some(sd.clone());
                            node.stage_turn.stat_data = Some(sd.clone());
                        }
                        if let Some(hide_flag) = op.hidden {
                            node_changed = true;
                            if hide_flag {
                                if !session.hidden_turn_ids.iter().any(|id| id == &turn.id) {
                                    session.hidden_turn_ids.push(turn.id.clone());
                                }
                            } else {
                                session.hidden_turn_ids.retain(|id| id != &turn.id);
                            }
                        }
                        if node_changed {
                            session.rebuild_active_turns();
                            mutated = true;
                            results.push(Value::Bool(true));
                        } else {
                            results.push(Value::Bool(false));
                        }
                    } else {
                        results.push(Value::Bool(false));
                    }
                }
                "create" => {
                    let items = op.messages.clone().unwrap_or_else(|| {
                        op.message
                            .as_ref()
                            .map(|m| {
                                vec![json!({
                                    "role": op.role.clone().unwrap_or_else(|| "assistant".into()),
                                    "message": m,
                                })]
                            })
                            .unwrap_or_default()
                    });
                    let session = &mut catalog.sessions[session_idx];
                    let mut created_count = 0usize;
                    let mut pending_user: Option<String> = None;

                    for item in items {
                        let role = item
                            .get("role")
                            .and_then(Value::as_str)
                            .unwrap_or("assistant")
                            .to_ascii_lowercase();
                        let text = item
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        if text.trim().is_empty() {
                            continue;
                        }
                        if role == "user" {
                            pending_user = Some(text);
                            continue;
                        }
                        let now = Utc::now().to_rfc3339();
                        let node_id = new_protocol_id("node");
                        let speaker = item
                            .get("name")
                            .and_then(Value::as_str)
                            .filter(|s| !s.trim().is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| char_name.clone());
                        let prev_stat = active_branch_stat_data(session, None);
                        let stat_opt = if prev_stat.as_object().map(|m| !m.is_empty()).unwrap_or(false) {
                            Some(prev_stat)
                        } else {
                            None
                        };
                        let stage_turn = TheaterTurn {
                            id: node_id.clone(),
                            role: "stage".into(),
                            user_input: None,
                            beats: vec![StageBeat {
                                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                                sequence: 1,
                                surface: StageSurface::Theater,
                                speaker_id: speaker,
                                display_text: text.clone(),
                                speech_text: String::new(),
                                speech_language: "zh".into(),
                                emotion: "neutral".into(),
                                motion: "none".into(),
                                posture: None,
                                pause_after_ms: 0,
                                presence_level: crate::domain::stage::PresenceLevel::L3Dialogue,
                                camera: None,
                                scene_directive: None,
                                final_beat: true,
                            }],
                            suggested_actions: Vec::new(),
                            background_path: session.current_background_path.clone(),
                            cg_path: None,
                            thinking_text: None,
                            metrics: None,
                            stat_data: stat_opt.clone(),
                            raw_output: Some(text),
                            extra: serde_json::Map::new(),
                            created_at: now.clone(),
                        };
                        let parent_id = session.active_leaf_id.clone();
                        session.story_nodes.push(TheaterStoryNode {
                            id: node_id.clone(),
                            parent_id,
                            user_input: pending_user.take(),
                            stage_turn,
                            stat_data: stat_opt,
                            memory_tables: None,
                            variables: None,
                            lorebook_state: None,
                            extra: serde_json::Map::new(),
                            created_at: now,
                        });
                        session.active_leaf_id = Some(node_id);
                        created_count += 1;
                    }

                    // If only a standalone user message was passed, attach it as a node with empty stage prose.
                    if let Some(orphan_user) = pending_user {
                        let now = Utc::now().to_rfc3339();
                        let node_id = new_protocol_id("node");
                        let parent_id = session.active_leaf_id.clone();
                        let stage_turn = TheaterTurn {
                            id: node_id.clone(),
                            role: "stage".into(),
                            user_input: None,
                            beats: Vec::new(),
                            suggested_actions: Vec::new(),
                            background_path: session.current_background_path.clone(),
                            cg_path: None,
                            thinking_text: None,
                            metrics: None,
                            stat_data: None,
                            raw_output: None,
                            extra: serde_json::Map::new(),
                            created_at: now.clone(),
                        };
                        session.story_nodes.push(TheaterStoryNode {
                            id: node_id.clone(),
                            parent_id,
                            user_input: Some(orphan_user),
                            stage_turn,
                            stat_data: None,
                            memory_tables: None,
                            variables: None,
                            lorebook_state: None,
                            extra: serde_json::Map::new(),
                            created_at: now,
                        });
                        session.active_leaf_id = Some(node_id);
                        created_count += 1;
                    }

                    if created_count > 0 {
                        session.rebuild_active_turns();
                        mutated = true;
                    }
                    results.push(json!({ "created": created_count }));
                }
                "delete" => {
                    let session = &mut catalog.sessions[session_idx];
                    let raw_ids = op.message_ids.clone().unwrap_or_else(|| {
                        op.message_id.into_iter().collect()
                    });
                    let mut target_node_ids = std::collections::HashSet::new();
                    for raw_id in raw_ids {
                        if let Some(floor_idx) = resolve_floor_index(session.turns.len(), raw_id) {
                            let turn = &session.turns[floor_idx];
                            let nid = if turn.role == "user" {
                                turn.id.strip_prefix("user_").unwrap_or(&turn.id)
                            } else {
                                turn.id.as_str()
                            };
                            target_node_ids.insert(nid.to_string());
                        }
                    }
                    let before = session.story_nodes.len();
                    // Re-parent surviving children of deleted nodes to the deleted node's parent so active branch stays intact.
                    let parent_map: BTreeMap<String, Option<String>> = session
                        .story_nodes
                        .iter()
                        .map(|n| (n.id.clone(), n.parent_id.clone()))
                        .collect();
                    for node in &mut session.story_nodes {
                        while let Some(pid) = &node.parent_id {
                            if target_node_ids.contains(pid) {
                                node.parent_id = parent_map.get(pid).cloned().flatten();
                            } else {
                                break;
                            }
                        }
                    }
                    session
                        .story_nodes
                        .retain(|n| !target_node_ids.contains(&n.id));
                    if session
                        .active_leaf_id
                        .as_ref()
                        .map(|id| target_node_ids.contains(id))
                        .unwrap_or(false)
                    {
                        let mut cursor = session.active_leaf_id.clone();
                        while let Some(id) = cursor {
                            if !target_node_ids.contains(&id) {
                                session.active_leaf_id = Some(id);
                                break;
                            }
                            cursor = parent_map.get(&id).cloned().flatten();
                            if cursor.is_none() {
                                session.active_leaf_id =
                                    session.story_nodes.last().map(|n| n.id.clone());
                            }
                        }
                    }
                    let deleted = before.saturating_sub(session.story_nodes.len());
                    if deleted > 0 {
                        session.rebuild_active_turns();
                        mutated = true;
                    }
                    results.push(json!({ "deleted": deleted }));
                }
                "hide" | "unhide" => {
                    let hide_flag = kind == "hide";
                    let session = &mut catalog.sessions[session_idx];
                    let indices = parse_floor_range_indices(op.range.as_ref(), session.turns.len());
                    let mut changed = 0usize;
                    for idx in indices {
                        let tid = session.turns[idx].id.clone();
                        if hide_flag {
                            if !session.hidden_turn_ids.iter().any(|id| id == &tid) {
                                session.hidden_turn_ids.push(tid);
                                changed += 1;
                            }
                        } else {
                            let before = session.hidden_turn_ids.len();
                            session.hidden_turn_ids.retain(|id| id != &tid);
                            if session.hidden_turn_ids.len() < before {
                                changed += 1;
                            }
                        }
                    }
                    if changed > 0 {
                        mutated = true;
                    }
                    results.push(json!({ "changed": changed }));
                }
                _ => results.push(Value::Null),
            }
        }

        if mutated {
            catalog.sessions[session_idx].updated_at = Utc::now().to_rfc3339();
        }
        let session_clone = catalog.sessions[session_idx].clone();
        let formatted = format_floor_messages(&session_clone, &char_name, &persona_name);
        let last_message_id = formatted.len().saturating_sub(1);
        drop(catalog);

        if mutated {
            self.mark_catalog_dirty();
        }

        Ok(json!({
            "session": session_clone,
            "messages": formatted,
            "lastMessageId": last_message_id,
            "mutated": mutated,
            "results": results,
        }))
    }

    /// Coarse-grained dynamic worldbook CRUD (`get_char_worldbook_names`, `get_entries`,
    /// `set_entries`, `create_entries`, `delete_entries`). Mutations feed immediately into
    /// `collect_active_worldbooks` and the next `build_turn_assembly`.
    pub fn bridge_lorebook_batch(
        &self,
        session_id: &str,
        ops: Vec<LorebookBatchOp>,
    ) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let session_idx = catalog
            .sessions
            .iter()
            .position(|s| s.id == session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;

        let card_id = catalog.sessions[session_idx].card_id.clone();
        let mut results = Vec::with_capacity(ops.len());
        let mut mutated = false;

        for op in ops {
            let kind = op.op.trim().to_ascii_lowercase();
            let targets_card_embedded = op
                .worldbook_name
                .as_deref()
                .map(|n| n.trim() == "__card__")
                .unwrap_or(false);

            match kind.as_str() {
                "get_char_worldbook_names" => {
                    let card = catalog.cards.iter().find(|c| c.id == card_id);
                    let active = collect_active_worldbooks(&catalog, &catalog.sessions[session_idx], card);
                    let mut names: Vec<String> = active.iter().map(|w| w.name.clone()).collect();
                    if let Some(c) = card {
                        for link in &c.linked_worldbooks {
                            if !names
                                .iter()
                                .any(|existing| normalize_wb_name(existing) == normalize_wb_name(link))
                            {
                                names.push(link.clone());
                            }
                        }
                        if names.is_empty() && !c.lorebook.is_empty() {
                            names.push(c.name.clone());
                        }
                    }
                    let primary = names.first().cloned();
                    let additional = if names.len() > 1 {
                        names[1..].to_vec()
                    } else {
                        Vec::new()
                    };
                    results.push(json!({
                        "primary": primary,
                        "additional": additional,
                    }));
                }
                "list_worldbook_names" => {
                    let mut names: Vec<String> =
                        catalog.worldbooks.iter().map(|w| w.name.clone()).collect();
                    if let Some(c) = catalog.cards.iter().find(|c| c.id == card_id) {
                        if !c.lorebook.is_empty()
                            && !names
                                .iter()
                                .any(|existing| normalize_wb_name(existing) == normalize_wb_name(&c.name))
                        {
                            names.push(c.name.clone());
                        }
                    }
                    results.push(json!(names));
                }
                "get_entries" => {
                    if targets_card_embedded {
                        let entries = catalog
                            .cards
                            .iter()
                            .find(|c| c.id == card_id)
                            .map(|c| c.lorebook.clone())
                            .unwrap_or_default();
                        results.push(serde_json::to_value(entries).unwrap_or_else(|_| json!([])));
                    } else if let Some(wb_idx) = resolve_target_worldbook_index(
                        &catalog,
                        session_idx,
                        op.worldbook_id.as_deref(),
                        op.worldbook_name.as_deref(),
                    ) {
                        results.push(
                            serde_json::to_value(&catalog.worldbooks[wb_idx].entries)
                                .unwrap_or_else(|_| json!([])),
                        );
                    } else {
                        // Fall back to card embedded lorebook if no standalone worldbook matches.
                        let entries = catalog
                            .cards
                            .iter()
                            .find(|c| c.id == card_id)
                            .map(|c| c.lorebook.clone())
                            .unwrap_or_default();
                        results.push(serde_json::to_value(entries).unwrap_or_else(|_| json!([])));
                    }
                }
                "set_entries" => {
                    let patches = op.entries.unwrap_or_default();
                    let mut updated_count = 0usize;

                    if targets_card_embedded {
                        if let Some(card) = catalog.cards.iter_mut().find(|c| c.id == card_id) {
                            for patch in &patches {
                                let target_id = patch
                                    .get("id")
                                    .or_else(|| patch.get("uid"))
                                    .map(value_to_scalar_string);
                                let target_name = patch
                                    .get("name")
                                    .or_else(|| patch.get("comment"))
                                    .and_then(Value::as_str);
                                if let Some(entry) = card.lorebook.iter_mut().find(|e| {
                                    target_id.as_deref().is_some_and(|id| !id.is_empty() && e.id == id)
                                        || target_name.is_some_and(|n| !n.is_empty() && e.name == n)
                                }) {
                                    patch_lorebook_entry(entry, patch);
                                    updated_count += 1;
                                }
                            }
                        }
                    } else if let Some(wb_idx) = resolve_target_worldbook_index(
                        &catalog,
                        session_idx,
                        op.worldbook_id.as_deref(),
                        op.worldbook_name.as_deref(),
                    ) {
                        for patch in &patches {
                            let target_id = patch
                                .get("id")
                                .or_else(|| patch.get("uid"))
                                .map(value_to_scalar_string);
                            let target_name = patch
                                .get("name")
                                .or_else(|| patch.get("comment"))
                                .and_then(Value::as_str);
                            if let Some(entry) = catalog.worldbooks[wb_idx].entries.iter_mut().find(|e| {
                                target_id.as_deref().is_some_and(|id| !id.is_empty() && e.id == id)
                                    || target_name.is_some_and(|n| !n.is_empty() && e.name == n)
                            }) {
                                patch_lorebook_entry(entry, patch);
                                updated_count += 1;
                            }
                        }
                        if updated_count > 0 {
                            catalog.worldbooks[wb_idx].updated_at = Utc::now().to_rfc3339();
                        }
                    } else if let Some(card) = catalog.cards.iter_mut().find(|c| c.id == card_id) {
                        // Fall back to embedded card lorebook when no standalone worldbook matches.
                        for patch in &patches {
                            let target_id = patch
                                .get("id")
                                .or_else(|| patch.get("uid"))
                                .map(value_to_scalar_string);
                            let target_name = patch
                                .get("name")
                                .or_else(|| patch.get("comment"))
                                .and_then(Value::as_str);
                            if let Some(entry) = card.lorebook.iter_mut().find(|e| {
                                target_id.as_deref().is_some_and(|id| !id.is_empty() && e.id == id)
                                    || target_name.is_some_and(|n| !n.is_empty() && e.name == n)
                            }) {
                                patch_lorebook_entry(entry, patch);
                                updated_count += 1;
                            }
                        }
                    }

                    if updated_count > 0 {
                        mutated = true;
                    }
                    results.push(json!({ "updated": updated_count }));
                }
                "create_entries" => {
                    let raw_entries = op.entries.unwrap_or_default();
                    let created_entries: Vec<LorebookEntry> = raw_entries
                        .iter()
                        .map(new_lorebook_entry_from_json)
                        .collect();
                    let created_ids: Vec<String> =
                        created_entries.iter().map(|e| e.id.clone()).collect();

                    if !created_entries.is_empty() {
                        if targets_card_embedded {
                            if let Some(card) = catalog.cards.iter_mut().find(|c| c.id == card_id) {
                                card.lorebook.extend(created_entries);
                                mutated = true;
                            }
                        } else if let Some(wb_idx) = resolve_target_worldbook_index(
                            &catalog,
                            session_idx,
                            op.worldbook_id.as_deref(),
                            op.worldbook_name.as_deref(),
                        ) {
                            catalog.worldbooks[wb_idx].entries.extend(created_entries);
                            catalog.worldbooks[wb_idx].updated_at = Utc::now().to_rfc3339();
                            mutated = true;
                        } else {
                            // Auto-create a dedicated session-mounted worldbook for the requested name.
                            let wb_id = new_protocol_id("wb");
                            let wb_name = op
                                .worldbook_name
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .unwrap_or("动态卡内世界书")
                                .to_string();
                            catalog.worldbooks.push(Worldbook {
                                id: wb_id.clone(),
                                name: wb_name,
                                description: "由卡内脚本动态创建".into(),
                                enabled_globally: false,
                                use_semantic: false,
                                scan_depth: 8,
                                max_entries: 32,
                                max_chars: 24_000,
                                entries: created_entries,
                                updated_at: Utc::now().to_rfc3339(),
                            });
                            catalog.sessions[session_idx].worldbook_ids.push(wb_id);
                            mutated = true;
                        }
                    }

                    results.push(json!({ "createdIds": created_ids }));
                }
                "delete_entries" => {
                    let ids_to_remove: std::collections::HashSet<String> =
                        op.entry_ids.unwrap_or_default().into_iter().collect();
                    let mut deleted = 0usize;

                    if !ids_to_remove.is_empty() {
                        if targets_card_embedded {
                            if let Some(card) = catalog.cards.iter_mut().find(|c| c.id == card_id) {
                                let before = card.lorebook.len();
                                card.lorebook.retain(|e| !ids_to_remove.contains(&e.id));
                                deleted = before.saturating_sub(card.lorebook.len());
                            }
                        } else if let Some(wb_idx) = resolve_target_worldbook_index(
                            &catalog,
                            session_idx,
                            op.worldbook_id.as_deref(),
                            op.worldbook_name.as_deref(),
                        ) {
                            let before = catalog.worldbooks[wb_idx].entries.len();
                            catalog.worldbooks[wb_idx]
                                .entries
                                .retain(|e| !ids_to_remove.contains(&e.id));
                            deleted = before.saturating_sub(catalog.worldbooks[wb_idx].entries.len());
                            if deleted > 0 {
                                catalog.worldbooks[wb_idx].updated_at = Utc::now().to_rfc3339();
                            }
                        } else if let Some(card) = catalog.cards.iter_mut().find(|c| c.id == card_id) {
                            let name_matches_card = op
                                .worldbook_name
                                .as_deref()
                                .map(|n| normalize_wb_name(n) == normalize_wb_name(&card.name))
                                .unwrap_or(true);
                            if name_matches_card {
                                let before = card.lorebook.len();
                                card.lorebook.retain(|e| !ids_to_remove.contains(&e.id));
                                deleted = before.saturating_sub(card.lorebook.len());
                            }
                        }
                    }

                    if deleted > 0 {
                        mutated = true;
                    }
                    results.push(json!({ "deleted": deleted }));
                }
                _ => results.push(Value::Null),
            }
        }

        let worldbooks = catalog.worldbooks.clone();
        let card_lorebook = catalog
            .cards
            .iter()
            .find(|c| c.id == card_id)
            .map(|c| c.lorebook.clone())
            .unwrap_or_default();
        let session_clone = catalog.sessions[session_idx].clone();
        drop(catalog);

        if mutated {
            self.mark_catalog_dirty();
        }

        Ok(json!({
            "worldbooks": worldbooks,
            "cardLorebook": card_lorebook,
            "session": session_clone,
            "mutated": mutated,
            "results": results,
        }))
    }

    /// Synchronous core of slash pipeline evaluation serialized under `SessionInFlightGuard`.
    pub fn execute_slash_sync(
        self: &Arc<Self>,
        session_id: &str,
        command: &str,
    ) -> Result<crate::service::performance::SlashEvalOutcome> {
        let _flight_guard = self.acquire_session_flight(session_id)?;
        struct ManagerSlashHost<'a> {
            manager: &'a TheaterManager,
            session_id: &'a str,
        }
        impl SlashExecutionHost for ManagerSlashHost<'_> {
            fn get_var(&mut self, scope: &str, key: &str) -> Result<String> {
                let res = self.manager.bridge_variables_batch(
                    self.session_id,
                    vec![VariableBatchOp {
                        op: "get".into(),
                        scope: Some(scope.into()),
                        message_id: None,
                        key: Some(key.into()),
                        value: None,
                        vars: None,
                    }],
                )?;
                Ok(res["results"][0].as_str().unwrap_or("").to_string())
            }
            fn set_var(&mut self, scope: &str, key: &str, value: &str) -> Result<()> {
                self.manager.bridge_variables_batch(
                    self.session_id,
                    vec![VariableBatchOp {
                        op: "merge".into(),
                        scope: Some(scope.into()),
                        message_id: None,
                        key: Some(key.into()),
                        value: Some(Value::String(value.to_string())),
                        vars: None,
                    }],
                )?;
                Ok(())
            }
            fn add_var(&mut self, scope: &str, key: &str, delta: &str) -> Result<String> {
                let res = self.manager.bridge_variables_batch(
                    self.session_id,
                    vec![VariableBatchOp {
                        op: "add".into(),
                        scope: Some(scope.into()),
                        message_id: None,
                        key: Some(key.into()),
                        value: Some(Value::String(delta.to_string())),
                        vars: None,
                    }],
                )?;
                Ok(res["results"][0].as_str().unwrap_or("").to_string())
            }
            fn set_message_hidden(&mut self, target: &str, hidden: bool) -> Result<usize> {
                let res = self.manager.bridge_messages_batch(
                    self.session_id,
                    vec![MessageBatchOp {
                        op: if hidden { "hide" } else { "unhide" }.into(),
                        range: Some(Value::String(target.to_string())),
                        message_id: None,
                        message_ids: None,
                        message: None,
                        role: None,
                        swipe_id: None,
                        hidden: None,
                        stat_data: None,
                        messages: None,
                    }],
                )?;
                Ok(res["results"][0]["changed"].as_u64().unwrap_or(0) as usize)
            }
        }

        let mut host = ManagerSlashHost {
            manager: self,
            session_id,
        };
        evaluate_slash_pipeline(command, &mut host)
    }

    /// Executes a bounded ST Slash Command pipeline serialized through `SessionInFlightGuard`.
    /// Synchronous variable/hide steps run immediately under the guard; queued `/send` or `/trigger`
    /// steps optionally invoke `send_turn_with_parent` / `continue_node` cleanly without interleaving.
    #[allow(clippy::too_many_arguments)]
    pub async fn execute_slash_command(
        self: &Arc<Self>,
        session_id: &str,
        command: &str,
        execute_generation: bool,
        config: &RuntimeConfig,
        local_e5: LocalE5Embedder,
        repo: &Arc<dyn MemoryRepo>,
        event_bus: &EventBus,
    ) -> Result<Value> {
        let outcome = self.execute_slash_sync(session_id, command)?;
        if outcome.variables_mutated || outcome.messages_mutated {
            self.flush_catalog_now()?;
        }

        let mut turn_response: Option<Value> = None;
        if execute_generation {
            let combined_send = outcome
                .queued_sends
                .iter()
                .map(|s| {
                    if let Some(sp) = &s.speaker {
                        format!("[{sp}] {}", s.text)
                    } else {
                        s.text.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n\n");

            if !combined_send.trim().is_empty() {
                let res = self
                    .send_turn_with_parent(
                        session_id,
                        &combined_send,
                        None,
                        None,
                        config,
                        local_e5,
                        repo,
                        event_bus,
                    )
                    .await?;
                turn_response = Some(res);
            } else if outcome.trigger_requested {
                let res = self
                    .continue_node(session_id, "", config, local_e5, repo, event_bus)
                    .await?;
                turn_response = Some(res);
            }
        }

        let session = self.get_session(session_id)?;
        let queued_send_texts: Vec<String> =
            outcome.queued_sends.iter().map(|s| s.text.clone()).collect();

        Ok(json!({
            "pipeOutput": outcome.pipe_output,
            "echoes": outcome.echoes,
            "setInput": outcome.set_input,
            "queuedSends": queued_send_texts,
            "triggerRequested": outcome.trigger_requested,
            "variablesMutated": outcome.variables_mutated,
            "messagesMutated": outcome.messages_mutated,
            "unsupportedCommands": outcome.unsupported_commands,
            "session": session,
            "turnResponse": turn_response,
        }))
    }

    /// Executes a stateless one-shot raw LLM completion for `TavernHelper.generateRaw(...)`
    /// using the active session's provider/model without mutating `story_nodes` or catalog state.
    pub async fn bridge_generate_raw(
        &self,
        session_id: &str,
        req: BridgeGenerateRawRequest,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, persona, active_turns) = {
            let mut catalog = self.lock_catalog();
            let session = catalog
                .sessions
                .iter_mut()
                .find(|s| s.id == session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            let turns = session.turns_for_node_path(session.active_leaf_id.as_deref());
            let session_clone = session.clone();
            let card = catalog
                .cards
                .iter()
                .find(|c| c.id == session_clone.card_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            (session_clone, card, persona, turns)
        };

        let clients = build_clients(config);
        let eff_provider = session
            .provider_override
            .as_deref()
            .filter(|p| !p.trim().is_empty() && clients.contains_key(*p))
            .unwrap_or(config.reason_primary.provider.as_str())
            .to_string();
        let eff_model = session
            .model_override
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or(config.reason_primary.model.as_str())
            .to_string();
        let client = clients.get(&eff_provider).ok_or_else(|| {
            AppError::Config("当前未配置可用推理模型，无法执行 generateRaw 请求。".into())
        })?;

        let normalize_role = |raw: &str| -> &'static str {
            match raw.trim().to_ascii_lowercase().as_str() {
                "system" => "system",
                "assistant" | "model" | "char" => "assistant",
                _ => "user",
            }
        };

        let mut messages: Vec<Value> = Vec::new();
        let mut total_chars: usize = 0;
        const MAX_INPUT_CHARS: usize = 48_000;
        let mut push_msg = |role: &str, content: &str| {
            let trimmed = content.trim();
            if trimmed.is_empty() || total_chars >= MAX_INPUT_CHARS {
                return;
            }
            let remaining = MAX_INPUT_CHARS.saturating_sub(total_chars);
            let clipped: String = trimmed.chars().take(remaining).collect();
            total_chars += clipped.chars().count();
            messages.push(json!({ "role": normalize_role(role), "content": clipped }));
        };

        if let Some(ordered) = req.ordered_prompts.as_ref().filter(|v| !v.is_empty()) {
            for item in ordered {
                if let Some(obj) = item.as_object() {
                    let role = obj.get("role").and_then(Value::as_str).unwrap_or("user");
                    let content = obj
                        .get("content")
                        .or_else(|| obj.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    push_msg(role, content);
                } else if let Some(token) = item.as_str() {
                    match token.trim().to_ascii_lowercase().as_str() {
                        "char_description" | "description" => push_msg("system", &card.description),
                        "char_personality" | "personality" => push_msg("system", &card.personality),
                        "scenario" => push_msg("system", &card.scenario),
                        "persona_description" => push_msg("system", &persona.description),
                        "chat_history" => {
                            let mut history_slice: Vec<(&str, String)> = Vec::new();
                            let mut h_chars = 0usize;
                            for turn in active_turns.iter().rev().take(12) {
                                let (r, txt) = if turn.role == "user" {
                                    ("user", turn.user_input.clone().unwrap_or_default())
                                } else {
                                    let joined = turn
                                        .raw_output
                                        .clone()
                                        .filter(|s| !s.trim().is_empty())
                                        .unwrap_or_else(|| {
                                            turn.beats
                                                .iter()
                                                .map(|b| b.display_text.as_str())
                                                .collect::<Vec<_>>()
                                                .join("\n")
                                        });
                                    ("assistant", joined)
                                };
                                if txt.trim().is_empty() {
                                    continue;
                                }
                                let len = txt.chars().count();
                                if !history_slice.is_empty() && h_chars + len > 12_000 {
                                    break;
                                }
                                h_chars += len;
                                history_slice.push((r, txt));
                            }
                            history_slice.reverse();
                            for (r, txt) in history_slice {
                                push_msg(r, &txt);
                            }
                        }
                        "user_input" => {
                            if let Some(u) = req.user_input.as_deref() {
                                push_msg("user", u);
                            }
                        }
                        "world_info_before" | "world_info_after" | "dialogue_examples" => {}
                        _ => push_msg("user", token),
                    }
                }
            }
        } else {
            if let Some(sys) = req.system_prompt.as_deref() {
                push_msg("system", sys);
            }
            if let Some(injects) = req.injects.as_ref() {
                for inj in injects {
                    if let Some(obj) = inj.as_object() {
                        let role = obj.get("role").and_then(Value::as_str).unwrap_or("system");
                        let content = obj
                            .get("content")
                            .or_else(|| obj.get("text"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        push_msg(role, content);
                    }
                }
            }
            if let Some(u) = req.user_input.as_deref() {
                push_msg("user", u);
            }
        }

        if messages.is_empty() {
            return Ok(json!({ "text": "", "model": eff_model }));
        }

        let sampling = crate::domain::stage::SamplingParams {
            temperature: req.temperature.map(|t| t.clamp(0.0, 2.0)),
            max_tokens: Some(req.max_tokens.unwrap_or(1024).clamp(16, 4096)),
            ..Default::default()
        };
        let raw_reply = client
            .chat_raw_messages_once(&eff_model, &messages, Some(&sampling), None)
            .await?;

        Ok(json!({
            "text": raw_reply.content,
            "model": eff_model,
        }))
    }

    /// Persists `TavernHelper.replacePreset` / `updatePresetWith` mutations onto the active
    /// (or named) `TheaterPreset` inside `catalog`, enabling scripts to toggle prompt switches
    /// and rewrite prompt entries cleanly across turns.
    pub fn bridge_update_preset(
        &self,
        session_id: &str,
        preset_name: Option<&str>,
        payload: &Value,
    ) -> Result<Value> {
        let updated_preset = {
            let mut catalog = self.lock_catalog();
            let active_preset_id = catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .and_then(|s| s.preset_id.clone())
                .or_else(|| catalog.active_preset_id.clone());

            let target_name = preset_name
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("in_use"))
                .map(str::to_lowercase);

            let preset_idx = if let Some(ref lower_name) = target_name {
                catalog
                    .presets
                    .iter()
                    .position(|p| {
                        p.name.trim().to_lowercase() == *lower_name
                            || p.id.trim().to_lowercase() == *lower_name
                    })
                    .or_else(|| {
                        active_preset_id
                            .as_deref()
                            .and_then(|pid| catalog.presets.iter().position(|p| p.id == pid))
                    })
            } else {
                active_preset_id
                    .as_deref()
                    .and_then(|pid| catalog.presets.iter().position(|p| p.id == pid))
            }
            .ok_or_else(|| AppError::NotFound("Target theater preset not found".into()))?;

            let preset = &mut catalog.presets[preset_idx];
            let mut changed = false;

            // 1. Apply prompt_order enabled toggles if provided
            let mut order_enabled: std::collections::HashMap<String, bool> =
                std::collections::HashMap::new();
            if let Some(orders) = payload.get("prompt_order").and_then(Value::as_array) {
                for group in orders {
                    let entries = group
                        .get("order")
                        .and_then(Value::as_array)
                        .or_else(|| group.as_array());
                    if let Some(arr) = entries {
                        for item in arr {
                            if let (Some(ident), Some(en)) = (
                                item.get("identifier").and_then(Value::as_str),
                                item.get("enabled").and_then(Value::as_bool),
                            ) {
                                order_enabled.insert(ident.to_string(), en);
                            }
                        }
                    }
                }
            }

            // 2. Apply prompt object updates (`enabled`, `content`, `name`, `role`, `injection_depth`, `injection_order`)
            if let Some(prompts) = payload.get("prompts").and_then(Value::as_array) {
                for raw in prompts {
                    let ident = raw
                        .get("identifier")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let pid = raw.get("id").and_then(Value::as_str).unwrap_or("").trim();
                    let pname = raw.get("name").and_then(Value::as_str).unwrap_or("").trim();
                    let target = preset.prompts.iter_mut().find(|p| {
                        (!ident.is_empty() && p.identifier == ident)
                            || (!pid.is_empty() && p.id == pid)
                            || (!pname.is_empty() && p.name == pname)
                    });
                    if let Some(block) = target {
                        if let Some(en) = raw.get("enabled").and_then(Value::as_bool) {
                            if block.enabled != en {
                                block.enabled = en;
                                changed = true;
                            }
                        }
                        if let Some(c) = raw.get("content").and_then(Value::as_str) {
                            if block.content != c {
                                block.content = c.to_string();
                                changed = true;
                            }
                        }
                        if let Some(r) = raw.get("role").and_then(Value::as_str) {
                            let parsed_role = match r.trim().to_ascii_lowercase().as_str() {
                                "user" => PromptRole::User,
                                "assistant" | "model" => PromptRole::Assistant,
                                _ => PromptRole::System,
                            };
                            if block.role != parsed_role {
                                block.role = parsed_role;
                                changed = true;
                            }
                        }
                        if let Some(d) = raw
                            .get("injection_depth")
                            .or_else(|| raw.get("injectionDepth"))
                            .and_then(Value::as_u64)
                        {
                            let nd = d as usize;
                            if block.injection_depth != nd {
                                block.injection_depth = nd;
                                changed = true;
                            }
                        }
                        if let Some(o) = raw
                            .get("injection_order")
                            .or_else(|| raw.get("injectionOrder"))
                            .and_then(Value::as_i64)
                        {
                            let no = o as i32;
                            if block.injection_order != no {
                                block.injection_order = no;
                                changed = true;
                            }
                        }
                    }
                }
            }

            if !order_enabled.is_empty() {
                for block in &mut preset.prompts {
                    if let Some(&en) = order_enabled.get(&block.identifier) {
                        if block.enabled != en {
                            block.enabled = en;
                            changed = true;
                        }
                    }
                }
            }

            let cloned = preset.clone();
            if changed {
                self.mark_catalog_dirty();
            }
            (cloned, changed)
        };

        if updated_preset.1 {
            self.flush_catalog_now()?;
        }

        Ok(json!({
            "ok": true,
            "mutated": updated_preset.1,
            "preset": updated_preset.0,
        }))
    }

    /// Persists `TavernHelper.replaceTavernRegexes` / `updateTavernRegexesWith` mutations
    /// back onto matching card, preset, or global regex scripts in `catalog`.
    pub fn bridge_update_regexes(
        &self,
        session_id: &str,
        regexes: &[Value],
    ) -> Result<Value> {
        let (mutated, updated_card, updated_preset, updated_global) = {
            let mut catalog = self.lock_catalog();
            let (card_id, preset_id) = catalog
                .sessions
                .iter()
                .find(|s| s.id == session_id)
                .map(|s| {
                    (
                        s.card_id.clone(),
                        s.preset_id
                            .clone()
                            .or_else(|| catalog.active_preset_id.clone()),
                    )
                })
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;

            let apply_patch_to_list =
                |list: &mut [crate::domain::stage::RegexScript], raw: &Value| -> bool {
                    let rid = raw.get("id").and_then(Value::as_str).unwrap_or("").trim();
                    let rname = raw
                        .get("script_name")
                        .or_else(|| raw.get("scriptName"))
                        .or_else(|| raw.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let target = list.iter_mut().find(|r| {
                        (!rid.is_empty() && r.id == rid) || (!rname.is_empty() && r.name == rname)
                    });
                    let Some(script) = target else {
                        return false;
                    };
                    let mut touched = false;
                    let disabled_flag = raw.get("disabled").and_then(Value::as_bool);
                    let enabled_flag = raw
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .or_else(|| disabled_flag.map(|d| !d));
                    if let Some(en) = enabled_flag {
                        if script.enabled != en {
                            script.enabled = en;
                            touched = true;
                        }
                    }
                    if let Some(fr) = raw
                        .get("find_regex")
                        .or_else(|| raw.get("findRegex"))
                        .and_then(Value::as_str)
                    {
                        if script.find_regex != fr {
                            script.find_regex = fr.to_string();
                            touched = true;
                        }
                    }
                    if let Some(rs) = raw
                        .get("replace_string")
                        .or_else(|| raw.get("replaceString"))
                        .and_then(Value::as_str)
                    {
                        if script.replace_string != rs {
                            script.replace_string = rs.to_string();
                            touched = true;
                        }
                    }
                    touched
                };

            let mut any_mutated = false;
            for raw in regexes {
                let mut matched = false;
                if let Some(card) = catalog.cards.iter_mut().find(|c| c.id == card_id) {
                    if apply_patch_to_list(&mut card.regex_scripts, raw) {
                        any_mutated = true;
                        matched = true;
                    }
                }
                if !matched {
                    if let Some(pid) = preset_id.as_deref() {
                        if let Some(preset) = catalog.presets.iter_mut().find(|p| p.id == pid) {
                            if apply_patch_to_list(&mut preset.regex_scripts, raw) {
                                any_mutated = true;
                                matched = true;
                            }
                        }
                    }
                }
                if !matched && apply_patch_to_list(&mut catalog.regex_scripts, raw) {
                    any_mutated = true;
                }
            }

            if any_mutated {
                self.mark_catalog_dirty();
            }
            let card_clone = catalog.cards.iter().find(|c| c.id == card_id).cloned();
            let preset_clone = preset_id
                .as_deref()
                .and_then(|pid| catalog.presets.iter().find(|p| p.id == pid))
                .cloned();
            let global_clone = catalog.regex_scripts.clone();
            (any_mutated, card_clone, preset_clone, global_clone)
        };

        if mutated {
            self.flush_catalog_now()?;
        }

        Ok(json!({
            "ok": true,
            "mutated": mutated,
            "card": updated_card,
            "preset": updated_preset,
            "globalRegexScripts": updated_global,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::theater::BUILTIN_ELAINA_CARD_ID;

    #[test]
    fn four_scope_variables_and_mvu_stat_data_stay_synchronized() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_vars_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("BridgeVars"), None)
            .unwrap();

        let res = mgr
            .bridge_variables_batch(
                &session.id,
                vec![
                    VariableBatchOp {
                        op: "merge".into(),
                        scope: Some("global".into()),
                        message_id: None,
                        key: Some("world_era".into()),
                        value: Some(json!("星历412年")),
                        vars: None,
                    },
                    VariableBatchOp {
                        op: "merge".into(),
                        scope: Some("character".into()),
                        message_id: None,
                        key: Some("favor".into()),
                        value: Some(json!("75")),
                        vars: None,
                    },
                    VariableBatchOp {
                        op: "merge".into(),
                        scope: Some("chat".into()),
                        message_id: None,
                        key: None,
                        value: None,
                        vars: Some(json!({
                            "weather": "rain",
                            "stat_data": { "hp": 92, "location": "港湾钟楼" }
                        })),
                    },
                    VariableBatchOp {
                        op: "get".into(),
                        scope: Some("message".into()),
                        message_id: Some(-1),
                        key: None,
                        value: None,
                        vars: None,
                    },
                ],
            )
            .unwrap();

        assert_eq!(res["globalVars"]["world_era"].as_str(), Some("星历412年"));
        assert_eq!(res["charVars"]["favor"].as_str(), Some("75"));
        assert_eq!(res["activeStatData"]["hp"].as_i64(), Some(92));
        assert_eq!(res["results"][3]["stat_data"]["location"].as_str(), Some("港湾钟楼"));

        // Flush and reload from disk to verify durability.
        mgr.flush_catalog_now().unwrap();
        let reloaded = TheaterManager::new(&root);
        let check = reloaded
            .bridge_variables_batch(
                &session.id,
                vec![VariableBatchOp {
                    op: "get".into(),
                    scope: Some("global".into()),
                    message_id: None,
                    key: Some("world_era".into()),
                    value: None,
                    vars: None,
                }],
            )
            .unwrap();
        assert_eq!(check["results"][0].as_str(), Some("星历412年"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn active_branch_message_floor_crud_and_hide_unhide_work() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_msgs_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("BridgeMsgs"), None)
            .unwrap();

        // Create user + assistant pair, edit floor, hide floor, then delete.
        let created = mgr
            .bridge_messages_batch(
                &session.id,
                vec![
                    MessageBatchOp {
                        op: "create".into(),
                        range: None,
                        message_id: None,
                        message_ids: None,
                        message: None,
                        role: None,
                        swipe_id: None,
                        hidden: None,
                        stat_data: None,
                        messages: Some(vec![
                            json!({ "role": "user", "message": "推开旅店大门" }),
                            json!({ "role": "assistant", "message": "暖黄的壁炉光迎面扑来。" }),
                        ]),
                    },
                    MessageBatchOp {
                        op: "hide".into(),
                        range: Some(json!("0-0")),
                        message_id: None,
                        message_ids: None,
                        message: None,
                        role: None,
                        swipe_id: None,
                        hidden: None,
                        stat_data: None,
                        messages: None,
                    },
                    MessageBatchOp {
                        op: "get".into(),
                        range: Some(json!("all")),
                        message_id: None,
                        message_ids: None,
                        message: None,
                        role: None,
                        swipe_id: None,
                        hidden: None,
                        stat_data: None,
                        messages: None,
                    },
                ],
            )
            .unwrap();

        let all_msgs = created["results"][2].as_array().unwrap();
        assert_eq!(all_msgs.len(), 3);
        assert_eq!(all_msgs[0]["hidden"].as_bool(), Some(true));
        assert_eq!(all_msgs[1]["role"].as_str(), Some("user"));
        assert_eq!(all_msgs[2]["message"].as_str(), Some("暖黄的壁炉光迎面扑来。"));

        // Edit the newest floor and then delete it.
        let edited = mgr
            .bridge_messages_batch(
                &session.id,
                vec![MessageBatchOp {
                    op: "set".into(),
                    range: None,
                    message_id: Some(-1),
                    message_ids: None,
                    message: Some("炉火劈啪作响。".into()),
                    role: None,
                    swipe_id: None,
                    hidden: None,
                    stat_data: None,
                    messages: None,
                }],
            )
            .unwrap();
        assert_eq!(edited["messages"][2]["message"].as_str(), Some("炉火劈啪作响。"));

        let deleted = mgr
            .bridge_messages_batch(
                &session.id,
                vec![MessageBatchOp {
                    op: "delete".into(),
                    range: None,
                    message_id: Some(-1),
                    message_ids: None,
                    message: None,
                    role: None,
                    swipe_id: None,
                    hidden: None,
                    stat_data: None,
                    messages: None,
                }],
            )
            .unwrap();
        assert_eq!(deleted["messages"].as_array().unwrap().len(), 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn burst_20_bridge_mutations_coalesce_into_at_most_2_disk_writes_and_feed_worldbooks() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_burst_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("BurstBench"), None)
            .unwrap();

        // Create a dedicated worldbook with one entry first.
        let init_wb = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "create_entries".into(),
                    worldbook_name: Some("旅途设定集".into()),
                    worldbook_id: None,
                    entries: Some(vec![json!({
                        "id": "entry_clocktower",
                        "name": "钟楼密室",
                        "keys": ["钟楼"],
                        "content": "初始设定",
                        "enabled": true,
                        "constant": true
                    })]),
                    entry_ids: None,
                }],
            )
            .unwrap();
        assert_eq!(
            init_wb["results"][0]["createdIds"][0].as_str(),
            Some("entry_clocktower")
        );
        mgr.flush_catalog_now().unwrap();
        let writes_before = mgr.catalog_disk_write_count();

        // Burst 20 consecutive bridge mutations (10 setLorebookEntries + 10 replaceVariables).
        for i in 1..=10 {
            mgr.bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "set_entries".into(),
                    worldbook_name: Some("旅途设定集".into()),
                    worldbook_id: None,
                    entries: Some(vec![json!({
                        "id": "entry_clocktower",
                        "content": format!("钟楼设定第 {i} 版")
                    })]),
                    entry_ids: None,
                }],
            )
            .unwrap();

            mgr.bridge_variables_batch(
                &session.id,
                vec![VariableBatchOp {
                    op: "replace".into(),
                    scope: Some("chat".into()),
                    message_id: None,
                    key: None,
                    value: None,
                    vars: Some(json!({
                        "step": format!("{i}"),
                        "stat_data": { "turn_counter": i }
                    })),
                }],
            )
            .unwrap();
        }

        // Immediate read-after-write consistency MUST reflect latest 10th mutation before disk flush!
        let read_back = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "get_entries".into(),
                    worldbook_name: Some("旅途设定集".into()),
                    worldbook_id: None,
                    entries: None,
                    entry_ids: None,
                }],
            )
            .unwrap();
        assert_eq!(
            read_back["results"][0][0]["content"].as_str(),
            Some("钟楼设定第 10 版")
        );

        // Simulated background pause flush forces durability right now.
        mgr.flush_catalog_now().unwrap();
        let writes_after_pause = mgr.catalog_disk_write_count() - writes_before;
        assert!(
            writes_after_pause <= 2,
            "Expected <= 2 disk writes for 20-call burst + pause flush, observed {writes_after_pause}"
        );

        // Wait past 400ms idle debounce window and verify no extra redundant writes occur.
        tokio::time::sleep(std::time::Duration::from_millis(480)).await;
        let writes_after_idle = mgr.catalog_disk_write_count() - writes_before;
        assert!(
            writes_after_idle <= 2,
            "Expected <= 2 disk writes after idle debounce, observed {writes_after_idle}"
        );

        // Reload fresh manager from disk and confirm latest state persisted cleanly.
        let reloaded = TheaterManager::new(&root);
        let reloaded_entries = reloaded
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "get_entries".into(),
                    worldbook_name: Some("旅途设定集".into()),
                    worldbook_id: None,
                    entries: None,
                    entry_ids: None,
                }],
            )
            .unwrap();
        assert_eq!(
            reloaded_entries["results"][0][0]["content"].as_str(),
            Some("钟楼设定第 10 版")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn slash_pipeline_runs_under_in_flight_guard_and_blocks_concurrent_flight() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_slash_test_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("SlashTest"), None)
            .unwrap();

        let out = mgr
            .execute_slash_sync(
                &session.id,
                r#"/setvar key=gold 40 | /addvar key=gold 12 | /getvar gold | /echo 现有金币 {{pipe}} | /send 交付 {{pipe}} 枚金币 | /trigger"#,
            )
            .unwrap();

        assert_eq!(out.echoes, vec!["现有金币 52"]);
        assert_eq!(out.queued_sends[0].text, "交付 现有金币 52 枚金币");
        assert!(out.trigger_requested);
        let updated = mgr.get_session(&session.id).unwrap();
        assert_eq!(updated.variables.get("gold").map(String::as_str), Some("52"));

        // Holding an active SessionInFlightGuard must reject overlapping slash execution on the same session.
        let _guard = mgr.acquire_session_flight(&session.id).unwrap();
        let err = mgr
            .execute_slash_sync(&session.id, "/setvar key=gold 99")
            .unwrap_err();
        assert!(err.to_string().contains("正在进行的生成任务"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn messages_batch_swipe_id_switches_opening_and_lorebook_batch_toggles_embedded_card_entries() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_swipe_wb_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        let mut card: crate::domain::stage::CharacterCard = serde_json::from_value(json!({
            "id": "card_dual_route_test",
            "name": "双路线测试卡",
            "description": "双视角开局卡",
            "firstMes": "【视角选择页】请选择路线。",
            "alternateGreetings": [
                "路线 A：{{user}}推开了工作室的木门。",
                "路线 B：{{user}}登上了前往港口的班车。"
            ],
            "lorebook": [
                {
                    "id": "lb_a",
                    "name": "路线A专属规则",
                    "keys": ["工作室"],
                    "content": "A规则内容",
                    "constant": true,
                    "enabled": true
                },
                {
                    "id": "lb_b",
                    "name": "路线B专属规则",
                    "keys": ["港口"],
                    "content": "B规则内容",
                    "constant": true,
                    "enabled": true
                }
            ]
        }))
        .unwrap();
        card = mgr.save_authored_card(card, None).unwrap();
        let session = mgr.create_session(&card.id, None, Some(0)).unwrap();
        assert!(session.turns[0].beats[0].display_text.contains("视角选择页"));

        // 1. Switch opening via messages.batch swipeId=2 (route B) without passing `message`
        let swipe_res = mgr
            .bridge_messages_batch(
                &session.id,
                vec![MessageBatchOp {
                    op: "set".into(),
                    range: None,
                    message_id: Some(0),
                    message_ids: None,
                    message: None,
                    role: None,
                    swipe_id: Some(2),
                    hidden: None,
                    stat_data: None,
                    messages: None,
                }],
            )
            .unwrap();
        assert_eq!(swipe_res["results"][0], Value::Bool(true));
        let updated = mgr.get_session(&session.id).unwrap();
        assert!(updated.turns[0].beats[0].display_text.contains("路线 B"));
        assert!(updated.turns[0].beats[0].display_text.contains("前往港口的班车"));

        // 2. Embedded card lorebook resolves primary name & supports toggling entry enabled flags
        let names_res = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "get_char_worldbook_names".into(),
                    worldbook_name: None,
                    worldbook_id: None,
                    entries: None,
                    entry_ids: None,
                }],
            )
            .unwrap();
        let primary = names_res["results"][0]["primary"].as_str().unwrap();
        assert_eq!(primary, "双路线测试卡");

        let set_res = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "set_entries".into(),
                    worldbook_name: Some(primary.to_string()),
                    worldbook_id: None,
                    entries: Some(vec![
                        json!({ "name": "路线A专属规则", "enabled": false }),
                        json!({ "name": "路线B专属规则", "enabled": true }),
                    ]),
                    entry_ids: None,
                }],
            )
            .unwrap();
        assert_eq!(set_res["results"][0]["updated"].as_u64(), Some(2));
        let card_lb = set_res["cardLorebook"].as_array().unwrap();
        let entry_a = card_lb.iter().find(|e| e["name"] == "路线A专属规则").unwrap();
        let entry_b = card_lb.iter().find(|e| e["name"] == "路线B专属规则").unwrap();
        assert_eq!(entry_a["enabled"].as_bool(), Some(false));
        assert_eq!(entry_b["enabled"].as_bool(), Some(true));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bridge_update_preset_and_regexes_persist_to_catalog() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_preset_regex_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mgr = TheaterManager::new(&root);
        let card_json = serde_json::to_vec(&json!({
            "spec": "chara_card_v2",
            "data": {
                "name": "脚本调参测试卡",
                "first_mes": "初始开场。",
                "extensions": {
                    "regex_scripts": [
                        {
                            "id": "rx_demo",
                            "scriptName": "测试渲染正则",
                            "findRegex": "/foo/g",
                            "replaceString": "bar",
                            "disabled": false,
                            "markdownOnly": true
                        }
                    ]
                }
            }
        }))
        .unwrap();
        let card = mgr.import_card_bytes(&card_json).unwrap();
        let session = mgr
            .create_session(&card.id, Some("脚本调参会话"), None)
            .unwrap();

        let preset_before = mgr.lock_catalog().presets[0].clone();
        let target_ident = preset_before.prompts[0].identifier.clone();
        let flipped = !preset_before.prompts[0].enabled;
        let p_res = mgr
            .bridge_update_preset(
                &session.id,
                Some(&preset_before.name),
                &json!({
                    "prompts": [
                        {
                            "identifier": target_ident,
                            "enabled": flipped,
                            "content": "脚本更新后的指令"
                        }
                    ]
                }),
            )
            .unwrap();
        assert_eq!(p_res["ok"].as_bool(), Some(true));
        assert_eq!(p_res["mutated"].as_bool(), Some(true));
        let preset_after = mgr
            .lock_catalog()
            .presets
            .iter()
            .find(|p| p.id == preset_before.id)
            .cloned()
            .unwrap();
        assert_eq!(preset_after.prompts[0].enabled, flipped);
        assert_eq!(preset_after.prompts[0].content, "脚本更新后的指令");

        let r_res = mgr
            .bridge_update_regexes(
                &session.id,
                &[json!({
                    "id": "rx_demo",
                    "enabled": false,
                    "replace_string": "baz"
                })],
            )
            .unwrap();
        assert_eq!(r_res["ok"].as_bool(), Some(true));
        assert_eq!(r_res["mutated"].as_bool(), Some(true));
        let card_after = mgr
            .lock_catalog()
            .cards
            .iter()
            .find(|c| c.id == card.id)
            .cloned()
            .unwrap();
        let rx_after = card_after
            .regex_scripts
            .iter()
            .find(|r| r.id == "rx_demo")
            .unwrap();
        assert!(!rx_after.enabled);
        assert_eq!(rx_after.replace_string, "baz");

        let _ = std::fs::remove_dir_all(&root);
    }
}
