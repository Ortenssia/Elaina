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
    evaluate_slash_pipeline, SlashExecutionHost,
};
use crate::{AppError, Result};

use super::theater::{
    collect_active_worldbooks, worldbook_matches_card_links, TheaterCatalog, TheaterManager,
    TheaterSession, TheaterStoryNode, TheaterTurn,
};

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
        if let Some((a, b)) = trimmed.split_once('-') {
            let lo = a
                .trim()
                .parse::<i64>()
                .ok()
                .and_then(|n| resolve_floor_index(total, n))
                .unwrap_or(0);
            let hi = b
                .trim()
                .parse::<i64>()
                .ok()
                .and_then(|n| resolve_floor_index(total, n))
                .unwrap_or(total - 1);
            if lo <= hi {
                return (lo..=hi).collect();
            }
            return Vec::new();
        }
        if let Ok(n) = trimmed.parse::<i64>() {
            return resolve_floor_index(total, n).into_iter().collect();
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
    if let Some(pos) = obj.get("position").and_then(Value::as_str) {
        entry.position = parse_lorebook_position(Some(pos));
    }
    if let Some(role) = obj.get("role").and_then(Value::as_str) {
        entry.role = parse_prompt_role(Some(role));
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
                                    catalog.sessions[session_idx]
                                        .variables
                                        .remove(key)
                                        .is_some()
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
        let char_name = catalog
            .cards
            .iter()
            .find(|c| c.id == card_id)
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
                        if let Some(msg_text) = &op.message {
                            if is_user {
                                node.user_input = Some(msg_text.clone());
                            } else {
                                node.stage_turn.raw_output = Some(msg_text.clone());
                                if let Some(first) = node.stage_turn.beats.first_mut() {
                                    first.display_text = msg_text.clone();
                                    node.stage_turn.beats.truncate(1);
                                } else {
                                    node.stage_turn.beats.push(StageBeat {
                                        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                                        sequence: 1,
                                        surface: StageSurface::Theater,
                                        speaker_id: char_name.clone(),
                                        display_text: msg_text.clone(),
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
                                    });
                                }
                            }
                        }
                        if let Some(sd) = &op.stat_data {
                            node.stat_data = Some(sd.clone());
                            node.stage_turn.stat_data = Some(sd.clone());
                        }
                        if let Some(hide_flag) = op.hidden {
                            if hide_flag {
                                if !session.hidden_turn_ids.iter().any(|id| id == &turn.id) {
                                    session.hidden_turn_ids.push(turn.id.clone());
                                }
                            } else {
                                session.hidden_turn_ids.retain(|id| id != &turn.id);
                            }
                        }
                        session.rebuild_active_turns();
                        mutated = true;
                        results.push(Value::Bool(true));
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
                                use_semantic: true,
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
}
