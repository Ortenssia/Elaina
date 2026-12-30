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
    LorebookEntry, LorebookPosition, PromptRole, StageBeat, StageSurface,
    TheaterPersonaDossierEntry, Worldbook, STAGE_BEAT_SCHEMA_ID,
};
use crate::infra::database::MemoryRepo;
use crate::infra::embedding::local_e5::LocalE5Embedder;
use crate::infra::loader::config::RuntimeConfig;
use crate::interface::bus::EventBus;
use crate::interface::new_protocol_id;
use crate::service::performance::slash_engine::{
    RubyAction, RubyCommandRequest, SlashPromptInjection,
};
use crate::service::performance::{evaluate_slash_pipeline, SlashExecutionHost};
use crate::{AppError, Result};

use super::theater::{
    collect_active_worldbooks, resolve_effective_persona, serialize_session_for_ipc,
    worldbook_matches_card_links, TheaterCatalog, TheaterManager, TheaterSession, TheaterStoryNode,
    TheaterTurn,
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
    /// `"get"` | `"set"` | `"create"` | `"delete"` | `"hide"` | `"unhide"` | `"rotate"`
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
    pub direction: Option<Value>,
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
    /// `"get_char_worldbook_names"` | `"list_worldbook_names"` | `"get_chat_worldbook_name"` |
    /// `"create_worldbook"` | `"delete_worldbook"` | `"rebind_chat_worldbook"` |
    /// `"rebind_char_worldbooks"` | `"get_entries"` | `"set_entries"` | `"create_entries"` |
    /// `"delete_entries"`
    pub op: String,
    #[serde(default)]
    pub worldbook_name: Option<String>,
    #[serde(default)]
    pub worldbook_id: Option<String>,
    #[serde(default)]
    pub worldbook_names: Option<Vec<String>>,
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

fn resolve_session_char_and_user_names(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
) -> (String, String) {
    let char_name = catalog
        .cards
        .get_hot(&session.card_id)
        .map(|c| c.name.clone())
        .or_else(|| {
            catalog
                .cards
                .summary(&session.card_id)
                .map(|s| s.name.clone())
        })
        .unwrap_or_default();
    let user_name = session
        .user_name_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            session
                .persona_id
                .as_deref()
                .and_then(|pid| catalog.personas.iter().find(|p| p.id == pid))
                .map(|p| p.name.clone())
        })
        .or_else(|| {
            catalog
                .default_persona_id
                .as_deref()
                .and_then(|pid| catalog.personas.iter().find(|p| p.id == pid))
                .map(|p| p.name.clone())
        })
        .or_else(|| catalog.personas.first().map(|p| p.name.clone()))
        .unwrap_or_default();
    (char_name, user_name)
}

fn active_branch_stat_data_expanded(
    session: &TheaterSession,
    message_id: Option<i64>,
    char_name: &str,
    user_name: &str,
) -> Value {
    let mut stat = active_branch_stat_data(session, message_id);
    crate::service::performance::expand_stat_data_macros(&mut stat, char_name, user_name);
    stat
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
    session_id: &str,
    message_id: Option<i64>,
) -> Value {
    let Some(session) = catalog.sessions.get_hot(session_id) else {
        return json!({});
    };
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
            let (char_name, user_name) = resolve_session_char_and_user_names(catalog, session);
            json!({
                "stat_data": active_branch_stat_data_expanded(
                    session,
                    message_id,
                    &char_name,
                    &user_name,
                )
            })
        }
        VariableScope::Chat => {
            let (char_name, user_name) = resolve_session_char_and_user_names(catalog, session);
            let mut map = serde_json::Map::new();
            for (k, v) in &session.variables {
                map.insert(k.clone(), Value::String(v.clone()));
            }
            map.insert(
                "stat_data".into(),
                active_branch_stat_data_expanded(session, message_id, &char_name, &user_name),
            );
            Value::Object(map)
        }
    }
}

fn format_floor_messages(session: &TheaterSession, char_name: &str, persona_name: &str) -> Vec<Value> {
    let fallback_stat = active_branch_stat_data_expanded(session, None, char_name, persona_name);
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
            let stat = match turn.stat_data.clone() {
                Some(mut sd) => {
                    crate::service::performance::expand_stat_data_macros(
                        &mut sd,
                        char_name,
                        persona_name,
                    );
                    sd
                }
                None => fallback_stat.clone(),
            };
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

fn card_matches_worldbook_name(
    card: &crate::domain::stage::CharacterCard,
    requested_name: &str,
) -> bool {
    let norm = normalize_wb_name(requested_name);
    if norm.is_empty() {
        return false;
    }
    if normalize_wb_name(&card.name) == norm {
        return true;
    }
    card.linked_worldbooks
        .iter()
        .any(|link| normalize_wb_name(link) == norm)
}

fn upsert_lorebook_entries(entries: &mut Vec<LorebookEntry>, patches: &[Value]) -> usize {
    let mut touched = 0usize;
    for patch in patches {
        let Some(obj) = patch.as_object() else {
            continue;
        };
        if obj.is_empty() {
            continue;
        }
        let target_id = obj
            .get("id")
            .or_else(|| obj.get("uid"))
            .map(value_to_scalar_string);
        let target_name = obj
            .get("name")
            .or_else(|| obj.get("comment"))
            .and_then(Value::as_str);
        if let Some(entry) = entries.iter_mut().find(|e| {
            target_id
                .as_deref()
                .is_some_and(|id| !id.is_empty() && e.id == id)
                || target_name.is_some_and(|n| !n.is_empty() && e.name == n)
        }) {
            patch_lorebook_entry(entry, patch);
            touched += 1;
        } else {
            entries.push(new_lorebook_entry_from_json(patch));
            touched += 1;
        }
    }
    touched
}

fn ruby_unix_now_secs() -> u64 {
    Utc::now().timestamp().max(0) as u64
}

fn build_ruby_record_json(
    uid: &str,
    requested_key: &str,
    extra_keys: Vec<String>,
    title: &str,
    content: &str,
) -> Value {
    let mut keys: Vec<String> = Vec::new();
    let req_trimmed = requested_key.trim();
    if !req_trimmed.is_empty() {
        keys.push(req_trimmed.to_string());
    }
    for k in extra_keys {
        let kt = k.trim();
        if !kt.is_empty() && !keys.iter().any(|existing| existing.eq_ignore_ascii_case(kt)) {
            keys.push(kt.to_string());
        }
    }
    let display_title = if title.trim().is_empty() {
        req_trimmed
    } else {
        title.trim()
    };
    json!({
        "uid": uid,
        "key": req_trimmed,
        "keys": keys,
        "comment": display_title,
        "name": display_title,
        "content": content,
    })
}

fn lorebook_entry_matches_ruby_key(entry: &LorebookEntry, key: &str) -> bool {
    let target = key.trim();
    if target.is_empty() {
        return false;
    }
    entry.name.trim().eq_ignore_ascii_case(target)
        || entry
            .keys
            .iter()
            .any(|k| k.trim().eq_ignore_ascii_case(target))
}

fn parse_lorebook_position(raw: Option<&str>) -> LorebookPosition {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "before_char" | "before" | "0" => LorebookPosition::BeforeChar,
        "after_char" | "after" | "1" => LorebookPosition::AfterChar,
        "an_top" | "antop" | "before_an" | "2" => LorebookPosition::ANTop,
        "an_bottom" | "anbottom" | "after_an" | "3" => LorebookPosition::ANBottom,
        "at_depth" | "in_chat" | "4" => LorebookPosition::AtDepth,
        "em_top" | "emtop" | "before_em" | "5" => LorebookPosition::EMTop,
        "em_bottom" | "embottom" | "after_em" | "6" => LorebookPosition::EMBottom,
        "outlet" | "7" => LorebookPosition::Outlet,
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
        if obj.get("recursive").is_none() {
            entry.recursive = !prevent;
        }
    }
    if let Some(exclude_rec) = obj
        .get("excludeRecursion")
        .or_else(|| obj.get("exclude_recursion"))
        .and_then(Value::as_bool)
    {
        entry.exclude_recursion = exclude_rec;
    }
    if obj.contains_key("selectiveLogic") || obj.contains_key("selective_logic") {
        entry.selective_logic =
            crate::service::performance::chara_card::parse_lore_selective_logic(patch);
    }
    if let Some(cs) = obj
        .get("caseSensitive")
        .or_else(|| obj.get("case_sensitive"))
        .and_then(Value::as_bool)
    {
        entry.case_sensitive = cs;
    }
    if let Some(mww) = obj
        .get("matchWholeWords")
        .or_else(|| obj.get("match_whole_words"))
        .and_then(Value::as_bool)
    {
        entry.match_whole_words = mww;
    }
    if let Some(sd_val) = obj.get("scanDepth").or_else(|| obj.get("scan_depth")) {
        entry.scan_depth =
            crate::service::performance::chara_card::parse_opt_usize_positive(Some(sd_val));
    }
    if let Some(sticky_val) = obj.get("sticky") {
        entry.sticky =
            crate::service::performance::chara_card::parse_opt_usize_positive(Some(sticky_val));
    }
    if let Some(cooldown_val) = obj.get("cooldown") {
        entry.cooldown =
            crate::service::performance::chara_card::parse_opt_usize_positive(Some(cooldown_val));
    }
    if let Some(delay_val) = obj.get("delay") {
        entry.delay =
            crate::service::performance::chara_card::parse_opt_usize_positive(Some(delay_val));
    }
    if let Some(use_prob) = obj
        .get("useProbability")
        .or_else(|| obj.get("use_probability"))
        .and_then(Value::as_bool)
    {
        entry.use_probability = use_prob;
    }
    if let Some(prob) = obj.get("probability").and_then(Value::as_u64) {
        entry.probability = prob.min(100) as u8;
    }
    if let Some(group) = obj.get("group").and_then(Value::as_str) {
        entry.group = group.trim().to_string();
    }
    if let Some(gw) = obj
        .get("groupWeight")
        .or_else(|| obj.get("group_weight"))
        .and_then(Value::as_u64)
    {
        entry.group_weight = gw.min(u32::MAX as u64) as u32;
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
    if obj.contains_key("outletName") || obj.contains_key("outlet_name") {
        entry.outlet_name = crate::service::performance::chara_card::parse_lore_outlet_name(patch);
    }
    if obj.contains_key("delayUntilRecursion") || obj.contains_key("delay_until_recursion") {
        entry.delay_until_recursion =
            crate::service::performance::chara_card::parse_lore_delay_until_recursion(patch);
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
        recursive: true,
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
        outlet_name: None,
        delay_until_recursion: None,
        extensions: None,
    };
    patch_lorebook_entry(&mut entry, raw);
    entry
}

fn resolve_target_worldbook_index(
    catalog: &mut TheaterCatalog,
    session_id: &str,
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
    let (first_wb_id, card_id) = {
        let session = catalog.sessions.get_hot(session_id)?;
        (session.worldbook_ids.first().cloned(), session.card_id.clone())
    };
    if let Some(first_id) = first_wb_id {
        if let Some(idx) = catalog.worldbooks.iter().position(|w| w.id == first_id) {
            return Some(idx);
        }
    }
    if let Some(card) = catalog.cards.get(&card_id) {
        if let Some(idx) = catalog
            .worldbooks
            .iter()
            .position(|wb| worldbook_matches_card_links(wb, card))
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

const MAX_SESSION_EPHEMERAL_INJECTIONS: usize = 32;

struct ScopedTriggerD0Guard<'a> {
    manager: &'a TheaterManager,
    session_id: String,
    injected_ids: Vec<String>,
    cleaned: bool,
}

impl<'a> ScopedTriggerD0Guard<'a> {
    fn attach(manager: &'a TheaterManager, session_id: &str, d0_injections: &[String]) -> Self {
        let non_empty: Vec<&str> = d0_injections
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if non_empty.is_empty() {
            return Self {
                manager,
                session_id: session_id.to_string(),
                injected_ids: Vec::new(),
                cleaned: true,
            };
        }

        let batch_id = new_protocol_id("slash_trigger_d0");
        let mut injected_ids = Vec::with_capacity(non_empty.len());
        let mut catalog = manager.lock_catalog();
        if let Some(session) = catalog.sessions.get_mut(session_id) {
            for (idx, content) in non_empty.into_iter().enumerate() {
                let id = format!("__{batch_id}_{idx}");
                session.prompt_injections.push(SlashPromptInjection {
                    id: id.clone(),
                    content: content.to_string(),
                    position: "in_chat".to_string(),
                    depth: 0,
                    role: "system".to_string(),
                    ephemeral: true,
                });
                injected_ids.push(id);
            }
        }
        Self {
            manager,
            session_id: session_id.to_string(),
            injected_ids,
            cleaned: false,
        }
    }

    fn cleanup(&mut self, flush_disk: bool) {
        if self.cleaned || self.injected_ids.is_empty() {
            self.cleaned = true;
            return;
        }
        self.cleaned = true;
        let removed = {
            let mut catalog = self.manager.lock_catalog();
            if let Some(session) = catalog.sessions.get_mut(&self.session_id) {
                let before = session.prompt_injections.len();
                session
                    .prompt_injections
                    .retain(|entry| !self.injected_ids.iter().any(|id| id == &entry.id));
                before.saturating_sub(session.prompt_injections.len())
            } else {
                0
            }
        };
        if removed > 0 {
            self.manager.mark_session_dirty(&self.session_id);
            if flush_disk {
                let _ = self.manager.flush_catalog_now();
            }
        }
    }
}

impl Drop for ScopedTriggerD0Guard<'_> {
    fn drop(&mut self) {
        self.cleanup(false);
    }
}

impl TheaterManager {
    pub fn upsert_session_ephemeral_injection(
        &self,
        session_id: &str,
        entry: SlashPromptInjection,
    ) -> usize {
        let count = {
            let mut catalog = self.lock_catalog();
            let Some(session) = catalog.sessions.get_mut(session_id) else {
                return 0;
            };
            if let Some(existing) = session
                .prompt_injections
                .iter_mut()
                .find(|e| e.id == entry.id)
            {
                *existing = entry;
            } else {
                if session.prompt_injections.len() >= MAX_SESSION_EPHEMERAL_INJECTIONS {
                    session.prompt_injections.remove(0);
                }
                session.prompt_injections.push(entry);
            }
            session.updated_at = Utc::now().to_rfc3339();
            session.prompt_injections.len()
        };
        self.mark_session_dirty(session_id);
        count
    }

    pub fn flush_session_ephemeral_injections(
        &self,
        session_id: &str,
        id: Option<&str>,
    ) -> usize {
        let removed = {
            let mut catalog = self.lock_catalog();
            let Some(session) = catalog.sessions.get_mut(session_id) else {
                return 0;
            };
            let count = if let Some(target_id) = id.filter(|s| !s.trim().is_empty()) {
                let before = session.prompt_injections.len();
                session.prompt_injections.retain(|e| e.id != target_id);
                before.saturating_sub(session.prompt_injections.len())
            } else {
                let len = session.prompt_injections.len();
                session.prompt_injections.clear();
                len
            };
            if count > 0 {
                session.updated_at = Utc::now().to_rfc3339();
            }
            count
        };
        if removed > 0 {
            self.mark_session_dirty(session_id);
        }
        removed
    }

    pub fn list_session_ephemeral_injections(&self, session_id: &str) -> Vec<SlashPromptInjection> {
        let mut catalog = self.lock_catalog();
        catalog
            .sessions
            .get(session_id)
            .map(|s| s.prompt_injections.clone())
            .unwrap_or_default()
    }

    fn resolve_active_profile_label(
        &self,
        session_id: &str,
        config: Option<&RuntimeConfig>,
    ) -> String {
        let (model_override, provider_override, preset_name) = {
            let catalog = self.lock_catalog();
            if let Some(session) = catalog.sessions.summary(session_id) {
                let pname = session
                    .preset_id
                    .as_deref()
                    .and_then(|pid| catalog.presets.iter().find(|p| p.id == pid))
                    .map(|p| p.name.clone());
                (
                    session.model_override.clone(),
                    session.provider_override.clone(),
                    pname,
                )
            } else {
                (None, None, None)
            }
        };

        if let Some(m) = model_override.filter(|s| !s.trim().is_empty()) {
            return m;
        }
        if let Some(cfg) = config {
            let m = cfg.reason_primary.model.trim();
            if !m.is_empty() {
                return m.to_string();
            }
            let p = cfg.reason_primary.provider.trim();
            if !p.is_empty() {
                return p.to_string();
            }
        }
        if let Some(p) = provider_override.filter(|s| !s.trim().is_empty()) {
            return p;
        }
        if let Some(name) = preset_name.filter(|s| !s.trim().is_empty()) {
            return name;
        }
        "default".to_string()
    }

    /// Coarse-grained four-scope variables batch handler (`global` / `chat` / `message` / `character`).
    /// Mutations apply immediately in memory and coalesce disk persistence via `mark_catalog_dirty()`.
    pub fn bridge_variables_batch(
        &self,
        session_id: &str,
        ops: Vec<VariableBatchOp>,
    ) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let card_id = {
            let session = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            session.card_id.clone()
        };

        let mut results = Vec::with_capacity(ops.len());
        let mut mutated = false;

        for op in ops {
            let scope = VariableScope::from_str_lossy(op.scope.as_deref().unwrap_or("chat"));
            let kind = op.op.trim().to_ascii_lowercase();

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
                            VariableScope::Chat => catalog
                                .sessions
                                .get_hot(session_id)
                                .and_then(|s| s.variables.get(key))
                                .cloned()
                                .unwrap_or_default(),
                            VariableScope::Message => {
                                let sd = catalog
                                    .sessions
                                    .get_hot(session_id)
                                    .map(|s| {
                                        let (cn, un) =
                                            resolve_session_char_and_user_names(&catalog, s);
                                        active_branch_stat_data_expanded(s, op.message_id, &cn, &un)
                                    })
                                    .unwrap_or_else(|| json!({}));
                                sd.get(key).map(value_to_scalar_string).unwrap_or_default()
                            }
                        };
                        results.push(Value::String(val));
                    } else {
                        results.push(build_scope_envelope(scope, &catalog, session_id, op.message_id));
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
                                let entry = catalog.card_vars.entry(card_id.clone()).or_default();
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
                                if let Some(sess) = catalog.sessions.get_mut(session_id) {
                                    write_node_stat_data(sess, op.message_id, next_stat, is_merge);
                                }
                            }
                            VariableScope::Chat => {
                                if let Some(sess) = catalog.sessions.get_mut(session_id) {
                                    let mut next_stat: Option<Value> = None;
                                    if !is_merge {
                                        sess.variables.clear();
                                    }
                                    for (k, v) in map {
                                        if k == "stat_data" {
                                            next_stat = Some(v);
                                        } else {
                                            sess.variables.insert(k, value_to_scalar_string(&v));
                                        }
                                    }
                                    sync_chat_vars_to_active_leaf(sess);
                                    if let Some(sd) = next_stat {
                                        write_node_stat_data(sess, op.message_id, sd, is_merge);
                                    }
                                }
                            }
                        }
                        mutated = true;
                    }
                    results.push(build_scope_envelope(scope, &catalog, session_id, op.message_id));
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
                                let map = catalog.card_vars.entry(card_id.clone()).or_default();
                                let cur = map.get(key).cloned().unwrap_or_default();
                                let val = add_var_string_value(&cur, &delta);
                                map.insert(key.to_string(), val.clone());
                                val
                            }
                            VariableScope::Chat | VariableScope::Message => {
                                if let Some(sess) = catalog.sessions.get_mut(session_id) {
                                    let cur = sess
                                        .variables
                                        .get(key)
                                        .cloned()
                                        .unwrap_or_default();
                                    let val = add_var_string_value(&cur, &delta);
                                    sess.variables.insert(key.to_string(), val.clone());
                                    sync_chat_vars_to_active_leaf(sess);
                                    val
                                } else {
                                    String::new()
                                }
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
                                if let Some(sess) = catalog.sessions.get_mut(session_id) {
                                    let mut sd = active_branch_stat_data(sess, op.message_id);
                                    let ok = delete_nested_json_path(&mut sd, key);
                                    if ok {
                                        write_node_stat_data(sess, op.message_id, sd, false);
                                    }
                                    ok
                                } else {
                                    false
                                }
                            }
                            VariableScope::Chat => {
                                if let Some(sess) = catalog.sessions.get_mut(session_id) {
                                    if key.starts_with("stat_data.") || key.starts_with("stat_data/") {
                                        let mut sd = active_branch_stat_data(sess, op.message_id);
                                        let ok = delete_nested_json_path(&mut sd, key);
                                        if ok {
                                            write_node_stat_data(sess, op.message_id, sd, false);
                                        }
                                        ok
                                    } else {
                                        let ok = sess.variables.remove(key).is_some();
                                        if ok {
                                            sync_chat_vars_to_active_leaf(sess);
                                        }
                                        ok
                                    }
                                } else {
                                    false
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
            if let Some(sess) = catalog.sessions.get_mut(session_id) {
                sess.updated_at = Utc::now().to_rfc3339();
            }
        }
        let session_clone = catalog
            .sessions
            .get_hot(session_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        let global_vars = catalog.global_vars.clone();
        let char_vars = catalog
            .card_vars
            .get(&session_clone.card_id)
            .cloned()
            .unwrap_or_default();
        let (char_name, user_name) = resolve_session_char_and_user_names(&catalog, &session_clone);
        let active_stat =
            active_branch_stat_data_expanded(&session_clone, None, &char_name, &user_name);
        drop(catalog);

        if mutated {
            self.mark_session_dirty(session_id);
            self.mark_meta_dirty();
        }

        Ok(json!({
            "session": serialize_session_for_ipc(&session_clone)?,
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
        let card_id = {
            let session = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.ensure_story_tree();
            session.card_id.clone()
        };
        let card_opt = catalog.cards.get_cloned(&card_id);
        let char_name = card_opt
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "角色".into());
        let mut persona_name = {
            let s_ref = catalog.sessions.get_hot(session_id);
            resolve_effective_persona(&catalog, s_ref).name
        };

        let mut results = Vec::with_capacity(ops.len());
        let mut mutated = false;
        let mut meta_mutated = false;

        for op in ops {
            let kind = op.op.trim().to_ascii_lowercase();
            match kind.as_str() {
                "get" => {
                    let all = catalog
                        .sessions
                        .get_hot(session_id)
                        .map(|s| format_floor_messages(s, &char_name, &persona_name))
                        .unwrap_or_default();
                    let indices = parse_floor_range_indices(op.range.as_ref(), all.len());
                    let sliced: Vec<Value> = indices
                        .into_iter()
                        .filter_map(|i| all.get(i).cloned())
                        .collect();
                    results.push(Value::Array(sliced));
                }
                "set" => {
                    let floor_lookup = {
                        let session = catalog.sessions.get_hot(session_id).unwrap();
                        op.message_id
                            .and_then(|mid| resolve_floor_index(session.turns.len(), mid))
                            .map(|floor_idx| {
                                let turn = session.turns[floor_idx].clone();
                                let is_user = turn.role == "user";
                                let node_id = if is_user {
                                    turn.id.strip_prefix("user_").unwrap_or(&turn.id).to_string()
                                } else {
                                    turn.id.clone()
                                };
                                (floor_idx, turn, is_user, node_id)
                            })
                    };
                    let Some((floor_idx, turn, is_user, node_id)) = floor_lookup else {
                        results.push(Value::Bool(false));
                        continue;
                    };

                    // Pre-expand stateful CBS greeting on floor-0 `swipe_id` switch so `global_vars`,
                    // `local_vars`, and card `[initvar]` `stat_data` stay synchronized.
                    let prefer_swipe = !is_user
                        && floor_idx == 0
                        && op.swipe_id.is_some()
                        && op.message.as_deref().map_or(true, |s| s.trim().is_empty());
                    let swipe_expansion = if (prefer_swipe || op.message.is_none())
                        && !is_user
                        && floor_idx == 0
                    {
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
                                let init_stat =
                                    crate::service::performance::extract_init_stat_data_with_macros(
                                        &card.lorebook,
                                        &card.name,
                                        &persona_name,
                                    );
                                let mut init_local_vars = BTreeMap::new();
                                let prev_globals = catalog.global_vars.clone();
                                let sid_str = session_id.to_string();
                                let (expanded, cleaned, speech) =
                                    crate::runtime::theater::expand_opening_greeting_stateful(
                                        raw_greeting,
                                        card,
                                        &persona_name,
                                        &sid_str,
                                        init_stat.as_ref(),
                                        &mut init_local_vars,
                                        &mut catalog.global_vars,
                                    );
                                if catalog.global_vars != prev_globals {
                                    meta_mutated = true;
                                }
                                Some((
                                    swipe_idx,
                                    card.name.clone(),
                                    expanded,
                                    cleaned,
                                    speech,
                                    init_stat,
                                    init_local_vars,
                                ))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                    let session = catalog.sessions.get_mut(session_id).unwrap();
                    if let Some(node) = session.story_nodes.iter_mut().find(|n| n.id == node_id) {
                        let mut applied_text: Option<(String, String, Option<String>)> = None;
                        let mut node_changed = false;
                        if !prefer_swipe {
                            if let Some(msg_text) = &op.message {
                                applied_text = Some((msg_text.clone(), msg_text.clone(), None));
                            }
                        }
                        if applied_text.is_none() {
                            if let Some((
                                swipe_idx,
                                cname,
                                expanded,
                                cleaned,
                                speech,
                                init_stat,
                                init_local_vars,
                            )) = swipe_expansion
                            {
                                applied_text = Some((expanded, cleaned, Some(speech)));
                                node.variables = Some(init_local_vars);
                                if op.stat_data.is_none() {
                                    node.stat_data = init_stat.clone();
                                    node.stage_turn.stat_data = init_stat;
                                }
                                session.greeting_index = Some(swipe_idx);
                                let prefix = format!("{cname} · 开场白 ");
                                if session.title.starts_with(&prefix) {
                                    session.title = format!("{prefix}{}", swipe_idx + 1);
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
                    let mut card_persona_pref_update: Option<(Option<String>, Option<String>)> =
                        None;
                    let session = catalog.sessions.get_mut(session_id).unwrap();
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
                            if let Some(custom_user_name) = item
                                .get("name")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| {
                                    !s.is_empty()
                                        && !s.eq_ignore_ascii_case("user")
                                        && *s != "主角"
                                        && *s != persona_name
                                })
                            {
                                session.user_name_override = Some(custom_user_name.to_string());
                                // Switch this session off any external global persona description
                                // when an opening UI submits a custom protagonist name so the old
                                // global `personaDescription` never collides with the UI-created
                                // character profile.
                                session.persona_id =
                                    Some(crate::runtime::theater::PERSONA_CARD_NATIVE_ID.into());
                                persona_name = custom_user_name.to_string();
                                card_persona_pref_update = Some((
                                    Some(crate::runtime::theater::PERSONA_CARD_NATIVE_ID.into()),
                                    session.user_name_override.clone(),
                                ));
                                mutated = true;
                            }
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
                            user_attachments: Vec::new(),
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
                            cg_prompt: None,
                            inline_illustrations: Vec::new(),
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
                            user_attachments: Vec::new(),
                            stage_turn,
                            stat_data: stat_opt,
                            memory_tables: None,
                            variables: None,
                            lorebook_state: None,
                            chat_metadata: None,
                            extra: serde_json::Map::new(),
                            content_revision: 0,
                            created_at: now,
                        });
                        session.active_leaf_id = Some(node_id);
                        created_count += 1;
                    }

                    // If only a standalone user message was passed (e.g. interactive opening form
                    // calling `updateVariablesWith` -> `createChatMessages([{role:'user'}])` ->
                    // `triggerSlash('/trigger')`), inherit active branch `stat_data` onto the new
                    // node so customized opening variables are immediately preserved on the leaf.
                    if let Some(orphan_user) = pending_user {
                        let now = Utc::now().to_rfc3339();
                        let node_id = new_protocol_id("node");
                        let parent_id = session.active_leaf_id.clone();
                        let prev_stat = active_branch_stat_data(session, None);
                        let stat_opt = if prev_stat
                            .as_object()
                            .map(|m| !m.is_empty())
                            .unwrap_or(false)
                        {
                            Some(prev_stat)
                        } else {
                            None
                        };
                        let stage_turn = TheaterTurn {
                            id: node_id.clone(),
                            role: "stage".into(),
                            user_input: None,
                            user_attachments: Vec::new(),
                            beats: Vec::new(),
                            suggested_actions: Vec::new(),
                            background_path: session.current_background_path.clone(),
                            cg_path: None,
                            cg_prompt: None,
                            inline_illustrations: Vec::new(),
                            thinking_text: None,
                            metrics: None,
                            stat_data: stat_opt.clone(),
                            raw_output: None,
                            extra: serde_json::Map::new(),
                            created_at: now.clone(),
                        };
                        session.story_nodes.push(TheaterStoryNode {
                            id: node_id.clone(),
                            parent_id,
                            user_input: Some(orphan_user),
                            user_attachments: Vec::new(),
                            stage_turn,
                            stat_data: stat_opt,
                            memory_tables: None,
                            variables: None,
                            lorebook_state: None,
                            chat_metadata: None,
                            extra: serde_json::Map::new(),
                            content_revision: 0,
                            created_at: now,
                        });
                        session.active_leaf_id = Some(node_id);
                        created_count += 1;
                    }

                    if created_count > 0 {
                        session.rebuild_active_turns();
                        mutated = true;
                    }
                    if let Some((pid, name_ov)) = card_persona_pref_update {
                        catalog.card_persona_prefs.insert(
                            card_id.clone(),
                            crate::runtime::theater::TheaterCardPersonaPref {
                                persona_id: pid,
                                user_name_override: name_ov,
                            },
                        );
                        meta_mutated = true;
                    }
                    results.push(json!({ "created": created_count }));
                }
                "delete" => {
                    let session = catalog.sessions.get_mut(session_id).unwrap();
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
                "rotate" => {
                    let target_mid = op.message_id.unwrap_or(-1);
                    let floor_lookup = {
                        let session = catalog.sessions.get_hot(session_id).unwrap();
                        resolve_floor_index(session.turns.len(), target_mid).map(|floor_idx| {
                            let turn = session.turns[floor_idx].clone();
                            let is_user = turn.role == "user";
                            let node_id = if is_user {
                                turn.id.strip_prefix("user_").unwrap_or(&turn.id).to_string()
                            } else {
                                turn.id.clone()
                            };
                            (floor_idx, is_user, node_id)
                        })
                    };
                    let Some((floor_idx, is_user, node_id)) = floor_lookup else {
                        results.push(json!({
                            "ok": false,
                            "swipe_id": 0,
                            "message": "",
                            "swipes": [],
                        }));
                        continue;
                    };

                    let resolve_target_swipe = |cur: usize, total: usize| -> usize {
                        if total == 0 {
                            return 0;
                        }
                        if let Some(explicit) = op.swipe_id {
                            return explicit.min(total - 1);
                        }
                        match op.direction.as_ref() {
                            Some(Value::Number(n)) => {
                                if let Some(idx) = n.as_u64() {
                                    (idx as usize).min(total - 1)
                                } else if n.as_i64().is_some_and(|v| v < 0) {
                                    (cur + total - 1) % total
                                } else {
                                    (cur + 1) % total
                                }
                            }
                            Some(Value::String(s)) => {
                                let t = s.trim().to_ascii_lowercase();
                                if matches!(t.as_str(), "prev" | "previous" | "left" | "-1") {
                                    (cur + total - 1) % total
                                } else if matches!(t.as_str(), "next" | "right" | "+1" | "1")
                                    && t != "1"
                                {
                                    (cur + 1) % total
                                } else if let Ok(parsed) = t.parse::<usize>() {
                                    parsed.min(total - 1)
                                } else {
                                    (cur + 1) % total
                                }
                            }
                            _ => (cur + 1) % total,
                        }
                    };

                    if floor_idx == 0 && !is_user {
                        if let Some(card) = card_opt.as_ref() {
                            let mut raw_swipes: Vec<&str> = Vec::new();
                            raw_swipes.push(card.first_mes.as_str());
                            for alt in &card.alternate_greetings {
                                if !alt.trim().is_empty() {
                                    raw_swipes.push(alt.as_str());
                                }
                            }
                            let total = raw_swipes.len().max(1);
                            let cur = catalog
                                .sessions
                                .get_hot(session_id)
                                .and_then(|s| s.greeting_index)
                                .unwrap_or(0)
                                .min(total - 1);
                            let next_swipe = resolve_target_swipe(cur, total);
                            let sid_str = session_id.to_string();
                            let cbs_ctx = crate::service::performance::CbsContext {
                                char_name: &card.name,
                                user_name: &persona_name,
                                session_id: &sid_str,
                                turn_index: 0,
                            };
                            let expanded_swipes: Vec<String> = raw_swipes
                                .iter()
                                .map(|raw| {
                                    crate::service::performance::expand_cbs_macros(raw, &cbs_ctx)
                                })
                                .collect();

                            let init_stat =
                                crate::service::performance::extract_init_stat_data_with_macros(
                                    &card.lorebook,
                                    &card.name,
                                    &persona_name,
                                );
                            let mut init_local_vars = BTreeMap::new();
                            let prev_globals = catalog.global_vars.clone();
                            let (expanded, cleaned, speech) =
                                crate::runtime::theater::expand_opening_greeting_stateful(
                                    raw_swipes[next_swipe],
                                    card,
                                    &persona_name,
                                    &sid_str,
                                    init_stat.as_ref(),
                                    &mut init_local_vars,
                                    &mut catalog.global_vars,
                                );
                            if catalog.global_vars != prev_globals {
                                meta_mutated = true;
                            }

                            let session = catalog.sessions.get_mut(session_id).unwrap();
                            if let Some(node) =
                                session.story_nodes.iter_mut().find(|n| n.id == node_id)
                            {
                                node.stage_turn.raw_output = Some(expanded.clone());
                                if let Some(first) = node.stage_turn.beats.first_mut() {
                                    first.display_text = cleaned;
                                    first.speech_text = speech;
                                    node.stage_turn.beats.truncate(1);
                                } else {
                                    node.stage_turn.beats.push(StageBeat {
                                        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                                        sequence: 1,
                                        surface: StageSurface::Theater,
                                        speaker_id: char_name.clone(),
                                        display_text: cleaned,
                                        speech_text: speech,
                                        speech_language: "zh".into(),
                                        emotion: "neutral".into(),
                                        motion: "none".into(),
                                        posture: None,
                                        pause_after_ms: 0,
                                        presence_level:
                                            crate::domain::stage::PresenceLevel::L3Dialogue,
                                        camera: None,
                                        scene_directive: None,
                                        final_beat: true,
                                    });
                                }
                                node.variables = Some(init_local_vars);
                                node.stat_data = init_stat.clone();
                                node.stage_turn.stat_data = init_stat;
                                session.greeting_index = Some(next_swipe);
                                let prefix = format!("{} · 开场白 ", card.name);
                                if session.title.starts_with(&prefix) {
                                    session.title = format!("{prefix}{}", next_swipe + 1);
                                }
                                session.rebuild_active_turns();
                                mutated = true;
                            }
                            let mut swipes_out = expanded_swipes;
                            if next_swipe < swipes_out.len() {
                                swipes_out[next_swipe] = expanded.clone();
                            }
                            results.push(json!({
                                "ok": true,
                                "swipe_id": next_swipe,
                                "message": expanded,
                                "swipes": swipes_out,
                            }));
                        } else {
                            results.push(json!({
                                "ok": false,
                                "swipe_id": 0,
                                "message": "",
                                "swipes": [],
                            }));
                        }
                    } else {
                        let session = catalog.sessions.get_mut(session_id).unwrap();
                        let parent_id = session
                            .story_nodes
                            .iter()
                            .find(|n| n.id == node_id)
                            .map(|n| n.parent_id.clone());
                        let Some(target_parent) = parent_id else {
                            results.push(json!({
                                "ok": false,
                                "swipe_id": 0,
                                "message": "",
                                "swipes": [],
                            }));
                            continue;
                        };
                        let sibling_ids: Vec<String> = session
                            .story_nodes
                            .iter()
                            .filter(|n| n.parent_id == target_parent)
                            .map(|n| n.id.clone())
                            .collect();
                        if sibling_ids.is_empty() {
                            results.push(json!({
                                "ok": false,
                                "swipe_id": 0,
                                "message": "",
                                "swipes": [],
                            }));
                            continue;
                        }
                        let cur_idx = sibling_ids
                            .iter()
                            .position(|id| id == &node_id)
                            .unwrap_or(0);
                        let next_idx = resolve_target_swipe(cur_idx, sibling_ids.len());
                        let swipes: Vec<String> = sibling_ids
                            .iter()
                            .map(|sid| {
                                session
                                    .story_nodes
                                    .iter()
                                    .find(|n| &n.id == sid)
                                    .map(|n| {
                                        n.stage_turn.raw_output.clone().unwrap_or_else(|| {
                                            n.stage_turn
                                                .beats
                                                .iter()
                                                .map(|b| b.display_text.as_str())
                                                .collect::<Vec<_>>()
                                                .join("\n\n")
                                        })
                                    })
                                    .unwrap_or_default()
                            })
                            .collect();
                        let next_node_id = sibling_ids[next_idx].clone();
                        if next_node_id != node_id {
                            let next_leaf = session.latest_descendant_of(&next_node_id);
                            session.active_leaf_id = Some(next_leaf);
                            session.rebuild_active_turns();
                            mutated = true;
                        }
                        let selected_msg = swipes.get(next_idx).cloned().unwrap_or_default();
                        results.push(json!({
                            "ok": true,
                            "swipe_id": next_idx,
                            "message": selected_msg,
                            "swipes": swipes,
                        }));
                    }
                }
                "hide" | "unhide" => {
                    let hide_flag = kind == "hide";
                    let session = catalog.sessions.get_mut(session_id).unwrap();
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
            if let Some(sess) = catalog.sessions.get_mut(session_id) {
                sess.updated_at = Utc::now().to_rfc3339();
            }
        }
        let session_clone = catalog
            .sessions
            .get_hot(session_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        let formatted = format_floor_messages(&session_clone, &char_name, &persona_name);
        let last_message_id = formatted.len().saturating_sub(1);
        drop(catalog);

        if mutated {
            self.mark_session_dirty(session_id);
        }
        if meta_mutated {
            self.mark_meta_dirty();
        }

        Ok(json!({
            "session": serialize_session_for_ipc(&session_clone)?,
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
        let card_id = catalog
            .sessions
            .get_mut(session_id)
            .map(|s| s.card_id.clone())
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        // Pre-warm primary card into hot cache once for lorebook batch ops.
        let _ = catalog.cards.get(&card_id);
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
                    let card = catalog.cards.get_hot(&card_id);
                    let session_ref = catalog.sessions.get_hot(session_id).unwrap();
                    let active = collect_active_worldbooks(&catalog, session_ref, card);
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
                    if let Some(c) = catalog.cards.get_hot(&card_id) {
                        for link in &c.linked_worldbooks {
                            let trimmed = link.trim();
                            if !trimmed.is_empty()
                                && !names.iter().any(|existing| {
                                    normalize_wb_name(existing) == normalize_wb_name(trimmed)
                                })
                            {
                                names.push(trimmed.to_string());
                            }
                        }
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
                "get_chat_worldbook_name" => {
                    let card = catalog.cards.get_hot(&card_id);
                    let session_ref = catalog.sessions.get_hot(session_id).unwrap();
                    let primary_name = session_ref
                        .worldbook_ids
                        .first()
                        .and_then(|wid| catalog.worldbooks.iter().find(|w| &w.id == wid))
                        .map(|w| w.name.clone())
                        .or_else(|| {
                            collect_active_worldbooks(&catalog, session_ref, card)
                                .first()
                                .map(|w| w.name.clone())
                        })
                        .or_else(|| {
                            card.and_then(|c| {
                                c.linked_worldbooks
                                    .iter()
                                    .map(|s| s.trim())
                                    .find(|s| !s.is_empty())
                                    .map(ToOwned::to_owned)
                                    .or_else(|| (!c.lorebook.is_empty()).then(|| c.name.clone()))
                            })
                        });
                    results.push(match primary_name {
                        Some(name) => Value::String(name),
                        None => Value::Null,
                    });
                }
                "create_worldbook" => {
                    let wb_name = op
                        .worldbook_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("动态卡内世界书")
                        .to_string();
                    let supplied_entries = op.entries.clone().unwrap_or_default();
                    let norm = normalize_wb_name(&wb_name);

                    if let Some(wb_idx) = catalog
                        .worldbooks
                        .iter()
                        .position(|w| normalize_wb_name(&w.name) == norm)
                    {
                        if !supplied_entries.is_empty() {
                            if upsert_lorebook_entries(
                                &mut catalog.worldbooks[wb_idx].entries,
                                &supplied_entries,
                            ) > 0
                            {
                                catalog.worldbooks[wb_idx].updated_at = Utc::now().to_rfc3339();
                                mutated = true;
                            }
                        }
                        let existing_id = catalog.worldbooks[wb_idx].id.clone();
                        let existing_name = catalog.worldbooks[wb_idx].name.clone();
                        if let Some(sess) = catalog.sessions.get_mut(session_id) {
                            if !sess.worldbook_ids.iter().any(|id| id == &existing_id) {
                                sess.worldbook_ids.push(existing_id.clone());
                                mutated = true;
                            }
                        }
                        results.push(json!({
                            "ok": true,
                            "id": existing_id,
                            "name": existing_name,
                            "created": false,
                        }));
                    } else if supplied_entries.is_empty()
                        && catalog
                            .cards
                            .get_hot(&card_id)
                            .is_some_and(|c| {
                                !c.lorebook.is_empty() && card_matches_worldbook_name(c, &wb_name)
                            })
                    {
                        // Avoid shadowing a populated card-embedded lorebook with an empty standalone book.
                        results.push(json!({
                            "ok": true,
                            "id": "__card__",
                            "name": wb_name,
                            "created": false,
                            "embedded": true,
                        }));
                    } else {
                        let wb_id = new_protocol_id("wb");
                        let created_entries: Vec<LorebookEntry> = supplied_entries
                            .iter()
                            .map(new_lorebook_entry_from_json)
                            .collect();
                        catalog.worldbooks.push(Worldbook {
                            id: wb_id.clone(),
                            name: wb_name.clone(),
                            description: "由卡内脚本动态创建".into(),
                            scope_tag: "卡内动态生成".into(),
                            tags: Vec::new(),
                            enabled_globally: false,
                            use_semantic: false,
                            scan_depth: 8,
                            max_entries: 32,
                            max_chars: 24_000,
                            entries: created_entries,
                            updated_at: Utc::now().to_rfc3339(),
                        });
                        if let Some(sess) = catalog.sessions.get_mut(session_id) {
                            if !sess.worldbook_ids.iter().any(|id| id == &wb_id) {
                                sess.worldbook_ids.push(wb_id.clone());
                            }
                        }
                        mutated = true;
                        results.push(json!({
                            "ok": true,
                            "id": wb_id,
                            "name": wb_name,
                            "created": true,
                        }));
                    }
                }
                "delete_worldbook" => {
                    let target_idx = op
                        .worldbook_id
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .and_then(|wid| catalog.worldbooks.iter().position(|w| w.id == wid))
                        .or_else(|| {
                            op.worldbook_name
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .and_then(|wname| {
                                    let norm = normalize_wb_name(wname);
                                    catalog
                                        .worldbooks
                                        .iter()
                                        .position(|w| normalize_wb_name(&w.name) == norm)
                                })
                        });
                    let deleted = if let Some(idx) = target_idx {
                        let removed_id = catalog.worldbooks.remove(idx).id;
                        if let Some(sess) = catalog.sessions.get_mut(session_id) {
                            sess.worldbook_ids.retain(|id| id != &removed_id);
                        }
                        mutated = true;
                        true
                    } else {
                        false
                    };
                    results.push(json!({ "ok": true, "deleted": deleted }));
                }
                "rebind_chat_worldbook" => {
                    let req_id = op
                        .worldbook_id
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let req_name = op
                        .worldbook_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let found_idx = req_id
                        .and_then(|wid| catalog.worldbooks.iter().position(|w| w.id == wid))
                        .or_else(|| {
                            req_name.and_then(|wname| {
                                let norm = normalize_wb_name(wname);
                                catalog
                                    .worldbooks
                                    .iter()
                                    .position(|w| normalize_wb_name(&w.name) == norm)
                            })
                        });

                    if let Some(wb_idx) = found_idx {
                        let wb_id = catalog.worldbooks[wb_idx].id.clone();
                        let wb_name = catalog.worldbooks[wb_idx].name.clone();
                        if let Some(sess) = catalog.sessions.get_mut(session_id) {
                            let ids = &mut sess.worldbook_ids;
                            ids.retain(|id| id != &wb_id);
                            ids.insert(0, wb_id.clone());
                        }
                        mutated = true;
                        results.push(json!({
                            "ok": true,
                            "id": wb_id,
                            "name": wb_name,
                        }));
                    } else if let Some(wname) = req_name {
                        let matches_card = catalog
                            .cards
                            .get_hot(&card_id)
                            .is_some_and(|c| card_matches_worldbook_name(c, wname));
                        if matches_card {
                            // Card-linked embedded lorebook: resolve cleanly without duplicating entries.
                            results.push(json!({
                                "ok": true,
                                "id": "__card__",
                                "name": wname,
                                "embedded": true,
                            }));
                        } else {
                            let wb_id = new_protocol_id("wb");
                            catalog.worldbooks.push(Worldbook {
                                id: wb_id.clone(),
                                name: wname.to_string(),
                                description: "由卡内脚本动态绑定".into(),
                                scope_tag: "卡内动态生成".into(),
                                tags: Vec::new(),
                                enabled_globally: false,
                                use_semantic: false,
                                scan_depth: 8,
                                max_entries: 32,
                                max_chars: 24_000,
                                entries: Vec::new(),
                                updated_at: Utc::now().to_rfc3339(),
                            });
                            if let Some(sess) = catalog.sessions.get_mut(session_id) {
                                let ids = &mut sess.worldbook_ids;
                                ids.retain(|id| id != &wb_id);
                                ids.insert(0, wb_id.clone());
                            }
                            mutated = true;
                            results.push(json!({
                                "ok": true,
                                "id": wb_id,
                                "name": wname,
                                "created": true,
                            }));
                        }
                    } else {
                        results.push(json!({ "ok": false, "name": Value::Null }));
                    }
                }
                "rebind_char_worldbooks" => {
                    let req_names: Vec<String> = op
                        .worldbook_names
                        .clone()
                        .unwrap_or_else(|| {
                            op.worldbook_name
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(|s| vec![s.to_string()])
                                .unwrap_or_default()
                        })
                        .into_iter()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();

                    let mut next_ids: Vec<String> = Vec::new();
                    let mut bound_names: Vec<String> = Vec::new();
                    for wname in req_names {
                        let norm = normalize_wb_name(&wname);
                        if let Some(wb) = catalog
                            .worldbooks
                            .iter()
                            .find(|w| normalize_wb_name(&w.name) == norm)
                        {
                            if !next_ids.iter().any(|id| id == &wb.id) {
                                next_ids.push(wb.id.clone());
                            }
                            bound_names.push(wb.name.clone());
                        } else if catalog
                            .cards
                            .get_hot(&card_id)
                            .is_some_and(|c| card_matches_worldbook_name(c, &wname))
                        {
                            bound_names.push(wname);
                        } else {
                            let wb_id = new_protocol_id("wb");
                            catalog.worldbooks.push(Worldbook {
                                id: wb_id.clone(),
                                name: wname.clone(),
                                description: "由卡内脚本动态绑定".into(),
                                scope_tag: "卡内动态生成".into(),
                                tags: Vec::new(),
                                enabled_globally: false,
                                use_semantic: false,
                                scan_depth: 8,
                                max_entries: 32,
                                max_chars: 24_000,
                                entries: Vec::new(),
                                updated_at: Utc::now().to_rfc3339(),
                            });
                            next_ids.push(wb_id);
                            bound_names.push(wname);
                        }
                    }
                    if let Some(sess) = catalog.sessions.get_mut(session_id) {
                        if sess.worldbook_ids != next_ids {
                            sess.worldbook_ids = next_ids;
                            mutated = true;
                        }
                    }
                    results.push(json!({ "ok": true, "names": bound_names }));
                }
                "get_entries" => {
                    if targets_card_embedded {
                        let entries = catalog
                            .cards
                            .get_hot(&card_id)
                            .map(|c| c.lorebook.clone())
                            .unwrap_or_default();
                        results.push(serde_json::to_value(entries).unwrap_or_else(|_| json!([])));
                    } else if let Some(wb_idx) = resolve_target_worldbook_index(
                        &mut catalog,
                        session_id,
                        op.worldbook_id.as_deref(),
                        op.worldbook_name.as_deref(),
                    ) {
                        results.push(
                            serde_json::to_value(&catalog.worldbooks[wb_idx].entries)
                                .unwrap_or_else(|_| json!([])),
                        );
                    } else {
                        // Fall back to card embedded lorebook when no specific independent
                        // worldbook ID was requested AND either no name was given or the name
                        // matches `card.name` or `card.linked_worldbooks`.
                        let has_explicit_id = op
                            .worldbook_id
                            .as_deref()
                            .is_some_and(|s| !s.trim().is_empty());
                        let entries = if has_explicit_id {
                            Vec::new()
                        } else {
                            catalog
                                .cards
                                .get_hot(&card_id)
                                .filter(|c| {
                                    op.worldbook_name
                                        .as_deref()
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(|n| card_matches_worldbook_name(c, n))
                                        .unwrap_or(true)
                                })
                                .map(|c| c.lorebook.clone())
                                .unwrap_or_default()
                        };
                        results.push(serde_json::to_value(entries).unwrap_or_else(|_| json!([])));
                    }
                }
                "set_entries" => {
                    let patches = op.entries.unwrap_or_default();
                    let mut updated_count = 0usize;

                    if targets_card_embedded {
                        if let Some(card) = catalog.cards.get_mut(&card_id) {
                            updated_count = upsert_lorebook_entries(&mut card.lorebook, &patches);
                        }
                    } else if let Some(wb_idx) = resolve_target_worldbook_index(
                        &mut catalog,
                        session_id,
                        op.worldbook_id.as_deref(),
                        op.worldbook_name.as_deref(),
                    ) {
                        updated_count = upsert_lorebook_entries(
                            &mut catalog.worldbooks[wb_idx].entries,
                            &patches,
                        );
                        if updated_count > 0 {
                            catalog.worldbooks[wb_idx].updated_at = Utc::now().to_rfc3339();
                        }
                    } else if op
                        .worldbook_id
                        .as_deref()
                        .map(str::trim)
                        .is_none_or(str::is_empty)
                    {
                        // Fall back to embedded card lorebook ONLY when no explicit unmatched
                        // standalone worldbook name was requested (matches `card.name` or
                        // `card.linked_worldbooks`).
                        if let Some(card) = catalog.cards.get_mut(&card_id) {
                            let name_matches_card = op
                                .worldbook_name
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(|n| card_matches_worldbook_name(card, n))
                                .unwrap_or(true);
                            if name_matches_card {
                                updated_count =
                                    upsert_lorebook_entries(&mut card.lorebook, &patches);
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
                            if let Some(card) = catalog.cards.get_mut(&card_id) {
                                card.lorebook.extend(created_entries);
                                mutated = true;
                            }
                        } else if let Some(wb_idx) = resolve_target_worldbook_index(
                            &mut catalog,
                            session_id,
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
                                scope_tag: "卡内动态生成".into(),
                                tags: Vec::new(),
                                enabled_globally: false,
                                use_semantic: false,
                                scan_depth: 8,
                                max_entries: 32,
                                max_chars: 24_000,
                                entries: created_entries,
                                updated_at: Utc::now().to_rfc3339(),
                            });
                            if let Some(sess) = catalog.sessions.get_mut(session_id) {
                                sess.worldbook_ids.push(wb_id);
                            }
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
                            if let Some(card) = catalog.cards.get_mut(&card_id) {
                                let before = card.lorebook.len();
                                card.lorebook.retain(|e| !ids_to_remove.contains(&e.id));
                                deleted = before.saturating_sub(card.lorebook.len());
                            }
                        } else if let Some(wb_idx) = resolve_target_worldbook_index(
                            &mut catalog,
                            session_id,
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
                        } else if op
                            .worldbook_id
                            .as_deref()
                            .map(str::trim)
                            .is_none_or(str::is_empty)
                        {
                            if let Some(card) = catalog.cards.get_mut(&card_id) {
                                let name_matches_card = op
                                    .worldbook_name
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(|n| card_matches_worldbook_name(card, n))
                                    .unwrap_or(true);
                                if name_matches_card {
                                    let before = card.lorebook.len();
                                    card.lorebook.retain(|e| !ids_to_remove.contains(&e.id));
                                    deleted = before.saturating_sub(card.lorebook.len());
                                }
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
            .get_hot(&card_id)
            .map(|c| c.lorebook.clone())
            .unwrap_or_default();
        let session_clone = catalog
            .sessions
            .get_hot(session_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        drop(catalog);

        if mutated {
            self.mark_card_dirty(&card_id);
            self.mark_session_dirty(session_id);
            self.mark_meta_dirty();
        }

        Ok(json!({
            "worldbooks": worldbooks,
            "cardLorebook": card_lorebook,
            "session": serialize_session_for_ipc(&session_clone)?,
            "mutated": mutated,
            "results": results,
        }))
    }

    /// Handles `/ruby ... read` (and `RPC~read~...`) by searching:
    /// (a) active branch `TheaterBranchPersonaState.entries` (`output_key`/`title`/`extra_keys`),
    /// (b) session-mounted standalone worldbooks, and
    /// (c) embedded `card.lorebook` entries matching `keys` or `name`.
    fn bridge_ruby_read(&self, session_id: &str, req: &RubyCommandRequest) -> Result<String> {
        let key = req.key.as_deref().unwrap_or("").trim();
        if key.is_empty() {
            return Ok(if req.all || req.is_rpc {
                "[]".into()
            } else if req.json {
                "null".into()
            } else {
                String::new()
            });
        }

        let mut catalog = self.lock_catalog();
        let session_card_id = {
            let session = catalog
                .sessions
                .get(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.card_id.clone()
        };
        let _ = catalog.cards.get(&session_card_id);
        let session = catalog.sessions.get_hot(session_id).unwrap();
        let card = catalog.cards.get_hot(&session_card_id);
        let branch_state = session.resolve_branch_persona_state(session.active_leaf_id.as_deref());

        let mut records: Vec<Value> = Vec::new();
        let mut seen_uids: std::collections::HashSet<String> = std::collections::HashSet::new();

        // (a) Active branch persona dossier entries (highest priority: live RUBY writes & analyzer outputs).
        for entry in &branch_state.entries {
            let matched = entry.output_key.trim().eq_ignore_ascii_case(key)
                || entry.title.trim().eq_ignore_ascii_case(key)
                || entry
                    .extra_keys
                    .iter()
                    .any(|ek| ek.trim().eq_ignore_ascii_case(key));
            if matched && seen_uids.insert(entry.id.clone()) {
                let mut all_keys = Vec::new();
                if !entry.output_key.trim().is_empty() {
                    all_keys.push(entry.output_key.clone());
                }
                all_keys.extend(entry.extra_keys.iter().cloned());
                records.push(build_ruby_record_json(
                    &entry.id,
                    key,
                    all_keys,
                    &entry.title,
                    &entry.content,
                ));
            }
        }

        // Helper to scan a slice of LorebookEntry, preferring enabled entries before disabled ones.
        let mut push_lore_matches = |entries: &[LorebookEntry]| {
            for want_enabled in [true, false] {
                for entry in entries {
                    if entry.enabled != want_enabled {
                        continue;
                    }
                    if lorebook_entry_matches_ruby_key(entry, key)
                        && seen_uids.insert(entry.id.clone())
                    {
                        records.push(build_ruby_record_json(
                            &entry.id,
                            key,
                            entry.keys.clone(),
                            &entry.name,
                            &entry.content,
                        ));
                    }
                }
            }
        };

        // (b) Session-mounted standalone worldbooks.
        let active_wbs = collect_active_worldbooks(&catalog, session, card);
        for wb in &active_wbs {
            push_lore_matches(&wb.entries);
        }

        // (c) Embedded `card.lorebook` entries (resolves Turn-0 baselines such as `设定·性奴从属状态_开局`).
        if let Some(c) = card {
            push_lore_matches(&c.lorebook);
        }

        if req.all {
            if req.json || req.is_rpc {
                return Ok(serde_json::to_string(&records).unwrap_or_else(|_| "[]".into()));
            }
            let joined = records
                .iter()
                .filter_map(|r| r["content"].as_str())
                .collect::<Vec<_>>()
                .join("\n\n");
            return Ok(joined);
        }

        if let Some(first) = records.first() {
            if req.json || req.is_rpc {
                Ok(serde_json::to_string(first).unwrap_or_else(|_| "null".into()))
            } else {
                Ok(first["content"].as_str().unwrap_or("").to_string())
            }
        } else if req.is_rpc {
            Ok("[]".into())
        } else if req.json {
            Ok("null".into())
        } else {
            Ok(String::new())
        }
    }

    /// Handles `/ruby ... write`, `/ruby key=... <raw_yaml>`, and `RPC~write~...`
    /// by upserting into the active branch's `TheaterBranchPersonaState.entries`.
    fn bridge_ruby_write(&self, session_id: &str, req: &RubyCommandRequest) -> Result<String> {
        let key = req.key.as_deref().unwrap_or("").trim();
        if key.is_empty() {
            return Ok(json!({
                "ok": false,
                "error": "RUBY write requires a non-empty key",
            })
            .to_string());
        }
        let content = req.data.clone().unwrap_or_default();
        let comment = req
            .comment
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let uid = {
            let mut catalog = self.lock_catalog();
            let (card_id, session_cfg) = {
                let session = catalog
                    .sessions
                    .get_mut(session_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Theater session '{session_id}' not found"))
                    })?;
                session.ensure_story_tree();
                (session.card_id.clone(), session.persona_analyzer_config.clone())
            };
            let card_ruby_cfg = if session_cfg.is_none() {
                catalog
                    .cards
                    .get(&card_id)
                    .and_then(|c| c.ruby_analyzer_config.clone())
            } else {
                None
            };
            let matching_task_id = session_cfg
                .as_ref()
                .or(card_ruby_cfg.as_ref())
                .and_then(|cfg| {
                    cfg.tasks.iter().find(|t| {
                        t.output_key.trim().eq_ignore_ascii_case(key)
                            || t.display_name.trim().eq_ignore_ascii_case(key)
                    })
                })
                .map(|t| t.id.clone());

            let session = catalog.sessions.get_mut(session_id).unwrap();
            let leaf_id = session
                .active_leaf_id
                .clone()
                .unwrap_or_else(|| "__root__".to_string());
            let mut state = session.resolve_branch_persona_state(Some(leaf_id.as_str()));
            let now_ts = ruby_unix_now_secs();

            let entry_uid = if let Some(existing) = state.entries.iter_mut().find(|e| {
                e.output_key.trim().eq_ignore_ascii_case(key)
                    || e.title.trim().eq_ignore_ascii_case(key)
                    || e.extra_keys
                        .iter()
                        .any(|ek| ek.trim().eq_ignore_ascii_case(key))
            }) {
                existing.content = content;
                if let Some(c) = comment {
                    existing.title = c;
                }
                if let Some(constant) = req.constant {
                    existing.constant = constant;
                }
                if let Some(disable) = req.disable {
                    existing.enabled = !disable;
                }
                if let Some(order) = req.order {
                    existing.order = order;
                }
                if let Some(depth) = req.depth {
                    existing.depth_override = Some(depth);
                }
                let leaf_floor = session.path_node_refs(Some(&leaf_id)).len();
                existing.updated_at = now_ts;
                existing.source_node_id = Some(leaf_id.clone());
                existing.source_floor = (leaf_floor > 0).then_some(leaf_floor);
                existing.id.clone()
            } else {
                let id = new_protocol_id("dossier");
                let leaf_floor = session.path_node_refs(Some(&leaf_id)).len();
                let entry = TheaterPersonaDossierEntry {
                    id: id.clone(),
                    task_id: matching_task_id.unwrap_or_else(|| format!("ruby_write_{key}")),
                    output_key: key.to_string(),
                    title: comment.unwrap_or_else(|| key.to_string()),
                    content,
                    extra_keys: Vec::new(),
                    group: "active".into(),
                    enabled: !req.disable.unwrap_or(false),
                    constant: req.constant.unwrap_or(true),
                    depth_override: req.depth,
                    order: req.order.unwrap_or(100),
                    updated_at: now_ts,
                    source_node_id: Some(leaf_id.clone()),
                    source_floor: (leaf_floor > 0).then_some(leaf_floor),
                    sanitized_hits: 0,
                    ontology_mind: None,
                };
                state.entries.push(entry);
                id
            };

            session.set_branch_persona_state(&leaf_id, state);
            session.updated_at = Utc::now().to_rfc3339();
            entry_uid
        };

        self.mark_session_dirty(session_id);
        Ok(json!({
            "ok": true,
            "uid": uid,
            "key": key,
        })
        .to_string())
    }

    /// Handles `/ruby reload` by re-syncing `session.persona_analyzer_config` from `card.ruby_analyzer_config`.
    fn bridge_ruby_reload(&self, session_id: &str) -> Result<String> {
        let task_count = {
            let mut catalog = self.lock_catalog();
            let card_id = catalog
                .sessions
                .summary(session_id)
                .map(|s| s.card_id.clone())
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let card_cfg = catalog
                .cards
                .get(&card_id)
                .and_then(|c| c.ruby_analyzer_config.clone());

            let session = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if let Some(cfg) = card_cfg {
                let count = cfg.tasks.len();
                session.persona_analyzer_config = Some(cfg);
                session.persona_analyzer_enabled = true;
                session.updated_at = Utc::now().to_rfc3339();
                count
            } else {
                session
                    .persona_analyzer_config
                    .as_ref()
                    .map(|c| c.tasks.len())
                    .unwrap_or(0)
            }
        };

        self.mark_session_dirty(session_id);
        Ok(json!({
            "ok": true,
            "taskCount": task_count,
        })
        .to_string())
    }

    /// Synchronous core of slash pipeline evaluation serialized under `SessionInFlightGuard`.
    pub fn execute_slash_sync(
        self: &Arc<Self>,
        session_id: &str,
        command: &str,
    ) -> Result<crate::service::performance::SlashEvalOutcome> {
        self.execute_slash_sync_with_config(session_id, command, None)
    }

    fn execute_slash_sync_with_config(
        self: &Arc<Self>,
        session_id: &str,
        command: &str,
        config: Option<&RuntimeConfig>,
    ) -> Result<crate::service::performance::SlashEvalOutcome> {
        let _flight_guard = self.acquire_session_flight(session_id)?;
        let active_profile = self.resolve_active_profile_label(session_id, config);
        struct ManagerSlashHost<'a> {
            manager: &'a TheaterManager,
            session_id: &'a str,
            active_profile: String,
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
                        direction: None,
                        hidden: None,
                        stat_data: None,
                        messages: None,
                    }],
                )?;
                Ok(res["results"][0]["changed"].as_u64().unwrap_or(0) as usize)
            }
            fn exec_ruby(&mut self, req: &RubyCommandRequest) -> Result<Option<String>> {
                match req.action {
                    RubyAction::Read => self.manager.bridge_ruby_read(self.session_id, req).map(Some),
                    RubyAction::Write => self.manager.bridge_ruby_write(self.session_id, req).map(Some),
                    RubyAction::Reload => self.manager.bridge_ruby_reload(self.session_id).map(Some),
                    RubyAction::Run => Ok(None),
                }
            }
            fn get_active_profile(&mut self) -> Result<String> {
                Ok(self.active_profile.clone())
            }
            fn upsert_prompt_injection(&mut self, entry: &SlashPromptInjection) -> Result<usize> {
                Ok(self
                    .manager
                    .upsert_session_ephemeral_injection(self.session_id, entry.clone()))
            }
            fn flush_prompt_injections(&mut self, id: Option<&str>) -> Result<usize> {
                Ok(self
                    .manager
                    .flush_session_ephemeral_injections(self.session_id, id))
            }
        }

        let mut host = ManagerSlashHost {
            manager: self,
            session_id,
            active_profile,
        };
        evaluate_slash_pipeline(command, &mut host)
    }

    /// Executes a bounded ST Slash Command pipeline serialized through `SessionInFlightGuard`.
    /// Synchronous variable/hide/ruby read-write-reload steps run immediately under the guard;
    /// async `/ruby run` and queued `/send` or `/trigger` steps execute cleanly afterward.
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
        let mut outcome = self.execute_slash_sync_with_config(session_id, command, Some(config))?;
        if outcome.variables_mutated || outcome.messages_mutated {
            self.flush_catalog_now()?;
        }

        if !outcome.ruby_runs.is_empty() {
            for ruby_req in &outcome.ruby_runs {
                let run_val = self
                    .run_ruby_tasks_by_specs(session_id, &ruby_req.tasks, config, event_bus)
                    .await?;
                outcome.pipe_output = serde_json::to_string(&run_val).unwrap_or_else(|_| {
                    json!({ "ok": false, "summary": "序列化 RUBY 结果失败", "tasks": [] }).to_string()
                });
            }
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
                let extra_d0 = (!outcome.d0_injections.is_empty()).then_some(outcome.d0_injections.clone());
                let res = self
                    .send_turn_with_extras(
                        session_id,
                        &combined_send,
                        None,
                        None,
                        None,
                        None,
                        extra_d0,
                        config,
                        local_e5,
                        repo,
                        event_bus,
                    )
                    .await?;
                turn_response = Some(res);
            } else if outcome.trigger_requested {
                let mut d0_guard = ScopedTriggerD0Guard::attach(
                    self.as_ref(),
                    session_id,
                    &outcome.d0_injections,
                );
                let had_temp_d0 = !d0_guard.injected_ids.is_empty();
                let continue_result = self
                    .continue_node(session_id, "", config, local_e5, repo, event_bus)
                    .await;
                d0_guard.cleanup(continue_result.is_ok());
                let mut res = continue_result?;
                if had_temp_d0 {
                    if let Some(obj) = res.as_object_mut() {
                        if obj.contains_key("session") {
                            if let Ok(clean_session) = self.get_session(session_id) {
                                if let Ok(serialized) = serialize_session_for_ipc(&clean_session) {
                                    obj.insert("session".into(), serialized);
                                }
                            }
                        }
                    }
                }
                turn_response = Some(res);
            }
        }

        let session = self.get_session(session_id)?;
        let queued_send_texts: Vec<String> =
            outcome.queued_sends.iter().map(|s| s.text.clone()).collect();
        let active_injections = self.list_session_ephemeral_injections(session_id);

        Ok(json!({
            "pipeOutput": outcome.pipe_output,
            "echoes": outcome.echoes,
            "setInput": outcome.set_input,
            "queuedSends": queued_send_texts,
            "triggerRequested": outcome.trigger_requested,
            "variablesMutated": outcome.variables_mutated,
            "messagesMutated": outcome.messages_mutated,
            "unsupportedCommands": outcome.unsupported_commands,
            "d0Injections": outcome.d0_injections,
            "bgmDirectives": outcome.bgm_directives,
            "ephemeralInjections": active_injections,
            "session": serialize_session_for_ipc(&session)?,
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
            let (turns, session_clone) = {
                let session = catalog
                    .sessions
                    .get_mut(session_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Theater session '{session_id}' not found"))
                    })?;
                session.ensure_story_tree();
                let turns = session.turns_for_node_path(session.active_leaf_id.as_deref());
                (turns, session.clone())
            };
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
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
                .summary(session_id)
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
                self.mark_preset_dirty(&cloned.id);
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
                .summary(session_id)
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
            let mut card_mutated = false;
            let mut preset_mutated = false;
            let mut global_mutated = false;
            for raw in regexes {
                let mut matched = false;
                if let Some(card) = catalog.cards.get_mut(&card_id) {
                    if apply_patch_to_list(&mut card.regex_scripts, raw) {
                        any_mutated = true;
                        card_mutated = true;
                        matched = true;
                    }
                }
                if !matched {
                    if let Some(pid) = preset_id.as_deref() {
                        if let Some(preset) = catalog.presets.iter_mut().find(|p| p.id == pid) {
                            if apply_patch_to_list(&mut preset.regex_scripts, raw) {
                                any_mutated = true;
                                preset_mutated = true;
                                matched = true;
                            }
                        }
                    }
                }
                if !matched && apply_patch_to_list(&mut catalog.regex_scripts, raw) {
                    any_mutated = true;
                    global_mutated = true;
                }
            }

            if any_mutated {
                if card_mutated {
                    self.mark_card_dirty(&card_id);
                }
                if preset_mutated {
                    if let Some(pid) = preset_id.as_deref() {
                        self.mark_preset_dirty(pid);
                    }
                }
                if global_mutated {
                    self.mark_meta_dirty();
                }
            }
            let card_clone = catalog.cards.get_cloned(&card_id);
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
                        direction: None,
                        hidden: None,
                        stat_data: None,
                        messages: Some(vec![
                            json!({ "role": "user", "name": "白石傲天", "message": "推开旅店大门" }),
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
                        direction: None,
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
                        direction: None,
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
        assert_eq!(all_msgs[1]["name"].as_str(), Some("白石傲天"));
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
                    direction: None,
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
                    direction: None,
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
                    worldbook_names: None,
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
                    worldbook_names: None,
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
                    worldbook_names: None,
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
                    worldbook_names: None,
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
                    direction: None,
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
                    worldbook_names: None,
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
                    worldbook_names: None,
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
            .get_cloned(&card.id)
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

    #[test]
    fn lorebook_bridge_preserves_all_12_st_fields_and_does_not_clobber_card_lorebook_on_unmatched_name() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_wb_st12_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        let mut card: crate::domain::stage::CharacterCard = serde_json::from_value(json!({
            "id": "card_st12",
            "name": "测试角色卡",
            "description": "desc",
            "firstMes": "hello",
            "lorebook": [
                {
                    "id": "e1",
                    "name": "卡内词条",
                    "keys": ["触发"],
                    "content": "原始内容",
                    "enabled": true
                }
            ]
        }))
        .unwrap();
        card = mgr.save_authored_card(card, None).unwrap();
        let session = mgr.create_session(&card.id, None, None).unwrap();

        // 1. set_entries targeting an UNMATCHED standalone worldbook name MUST NOT overwrite card.lorebook
        let noop_res = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "set_entries".into(),
                    worldbook_name: Some("不存在的独立世界书".into()),
                    worldbook_id: None,
                    worldbook_names: None,
                    entries: Some(vec![json!({
                        "id": "e1",
                        "content": "不应被覆盖"
                    })]),
                    entry_ids: None,
                }],
            )
            .unwrap();
        assert_eq!(noop_res["results"][0]["updated"], json!(0));
        let card_check = mgr
            .lock_catalog()
            .cards
            .get_cloned(&card.id)
            .unwrap();
        assert_eq!(card_check.lorebook[0].content, "原始内容");

        // 2. Patching card lorebook explicitly with all 12 ST fields preserves every single one
        let patch_res = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "set_entries".into(),
                    worldbook_name: Some("__card__".into()),
                    worldbook_id: None,
                    worldbook_names: None,
                    entries: Some(vec![json!({
                        "id": "e1",
                        "selectiveLogic": 3,
                        "excludeRecursion": true,
                        "caseSensitive": true,
                        "matchWholeWords": true,
                        "scanDepth": 6,
                        "sticky": 4,
                        "cooldown": 3,
                        "delay": 2,
                        "useProbability": true,
                        "probability": 75,
                        "group": "weather_group",
                        "groupWeight": 250
                    })]),
                    entry_ids: None,
                }],
            )
            .unwrap();
        assert_eq!(patch_res["results"][0]["updated"], json!(1));
        let updated_entry = mgr
            .lock_catalog()
            .cards
            .get(&card.id)
            .unwrap()
            .lorebook[0]
            .clone();
        assert_eq!(
            updated_entry.selective_logic,
            crate::domain::stage::LorebookSelectiveLogic::AndAll
        );
        assert!(updated_entry.exclude_recursion);
        assert!(updated_entry.case_sensitive);
        assert!(updated_entry.match_whole_words);
        assert_eq!(updated_entry.scan_depth, Some(6));
        assert_eq!(updated_entry.sticky, Some(4));
        assert_eq!(updated_entry.cooldown, Some(3));
        assert_eq!(updated_entry.delay, Some(2));
        assert!(updated_entry.use_probability);
        assert_eq!(updated_entry.probability, 75);
        assert_eq!(updated_entry.group, "weather_group");
        assert_eq!(updated_entry.group_weight, 250);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stateful_greeting_cbs_and_persona_truth_source_stay_synchronized() {
        let root = std::env::temp_dir().join(format!(
            "elaina_persona_cbs_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        // Save a custom default persona so PERSONA_CARD_NATIVE_ID resolves to it (NOT hardcoded "旅人").
        let custom_persona = mgr
            .save_persona(crate::domain::stage::UserPersona {
                id: "persona_custom_1".into(),
                name: "林澄".into(),
                description: "测试主角".into(),
                avatar_path: None,
                updated_at: String::new(),
            })
            .unwrap();
        mgr.set_default_persona(&custom_persona.id).unwrap();

        let card_json = json!({
            "id": "card_cbs_greeting",
            "name": "灰之魔女",
            "description": "d",
            "firstMes": "{{setvar::chapter::1}}{{setglobalvar::world_seed::ash}}你好，{{user}}！当前地点：{{get_message_variable::stat_data.世界.地点}}",
            "alternateGreetings": [
                "{{setvar::chapter::2}}二号开场，{{user}}（地点：{{get_message_variable::stat_data.世界.地点}}）"
            ],
            "lorebook": [
                {
                    "id": "init_1",
                    "name": "[InitVar]",
                    "keys": [],
                    "content": "世界:\n  地点: 雾港钟楼\n",
                    "enabled": false
                }
            ]
        });
        let card: crate::domain::stage::CharacterCard = serde_json::from_value(card_json).unwrap();
        let card = mgr.save_authored_card(card, None).unwrap();

        // 1. create_session runs stateful CBS: reads init_stat_data, writes local_vars & global_vars!
        let session = mgr.create_session(&card.id, None, None).unwrap();
        assert_eq!(
            session.turns[0].beats[0].display_text,
            "你好，林澄！当前地点：雾港钟楼"
        );
        assert_eq!(session.variables.get("chapter").map(String::as_str), Some("1"));
        assert_eq!(
            mgr.lock_catalog().global_vars.get("world_seed").map(String::as_str),
            Some("ash")
        );

        // 2. Switch persona_id to PERSONA_CARD_NATIVE_ID ("__card_native__"): bridge_messages_batch
        //    must still resolve persona name via resolve_effective_persona -> "林澄" (NOT "旅人").
        mgr.update_session_narrative_meta(
            &session.id,
            Some(Some(crate::runtime::theater::PERSONA_CARD_NATIVE_ID.into())),
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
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
                    swipe_id: Some(1),
                    direction: None,
                    hidden: None,
                    stat_data: None,
                    messages: None,
                }],
            )
            .unwrap();
        assert_eq!(
            swipe_res["messages"][0]["message"].as_str(),
            Some("二号开场，林澄（地点：雾港钟楼）")
        );
        let after_swipe = mgr.get_session(&session.id).unwrap();
        assert_eq!(
            after_swipe.variables.get("chapter").map(String::as_str),
            Some("2")
        );

        // 3. Opener createChatMessages with explicit user name persists `card_persona_prefs`.
        mgr.bridge_messages_batch(
            &session.id,
            vec![MessageBatchOp {
                op: "create".into(),
                range: None,
                message_id: None,
                message_ids: None,
                message: None,
                role: None,
                swipe_id: None,
                direction: None,
                hidden: None,
                stat_data: None,
                messages: Some(vec![
                    json!({ "role": "user", "name": "苏御", "message": "开始旅程" }),
                    json!({ "role": "assistant", "message": "欢迎，苏御。" }),
                ]),
            }],
        )
        .unwrap();
        {
            let cat = mgr.lock_catalog();
            let pref = cat
                .card_persona_prefs
                .get(&card.id)
                .expect("card_persona_prefs must be persisted on opener createChatMessages");
            assert_eq!(pref.user_name_override.as_deref(), Some("苏御"));
        }

        // 4. delete_persona must clean deleted persona_id out of `card_persona_prefs`.
        mgr.update_session_narrative_meta(
            &session.id,
            Some(Some(custom_persona.id.clone())),
            Some(None),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        mgr.delete_persona(&custom_persona.id).unwrap();
        {
            let cat = mgr.lock_catalog();
            assert!(
                !cat.card_persona_prefs
                    .values()
                    .any(|p| p.persona_id.as_deref() == Some(custom_persona.id.as_str())),
                "delete_persona must prune deleted persona IDs from card_persona_prefs"
            );
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn execute_slash_command_exposes_roll_d0_injections_in_payload() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_roll_d0_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("RollTest"), None)
            .unwrap();

        let config = RuntimeConfig::default();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );
        let (bus, _rx) = EventBus::new(16);

        let res = mgr
            .execute_slash_command(
                &session.id,
                "/roll 1d20+3 侦察",
                false,
                &config,
                embedder,
                &repo,
                &bus,
            )
            .await
            .unwrap();

        let d0 = res["d0Injections"]
            .as_array()
            .expect("d0Injections array must be present");
        assert_eq!(d0.len(), 1);
        let hint = d0[0].as_str().unwrap();
        assert!(hint.contains("[掷骰检定 @D0]") && hint.contains("1d20+3（侦察）"));
        assert_eq!(res["echoes"].as_array().map(Vec::len), Some(1));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn execute_slash_command_roll_pipe_trigger_injects_d0_into_continue_and_cleans_up() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured_body = Arc::new(tokio::sync::Mutex::new(String::new()));
        let captured_clone = Arc::clone(&captured_body);

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let mut expected_total: Option<usize> = None;
            loop {
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                if expected_total.is_none() {
                    if let Some(header_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&buf[..header_end]);
                        let content_len = headers
                            .lines()
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                k.eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        expected_total = Some(header_end + 4 + content_len);
                    }
                }
                if let Some(total) = expected_total {
                    if buf.len() >= total {
                        break;
                    }
                }
            }
            if let Some(header_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let body = String::from_utf8_lossy(&buf[header_end + 4..]).to_string();
                *captured_clone.lock().await = body;
            }
            let sse_body = concat!(
                "data: {\"id\":\"chatcmpl-test\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"她眯起眼睛，在阴影中察觉到了异常的脚步声。\"},\"finish_reason\":null}]}\n\n",
                "data: {\"id\":\"chatcmpl-test\",\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                sse_body.len(),
                sse_body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.shutdown().await;
        });

        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_roll_trigger_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("RollTriggerTest"), None)
            .unwrap();

        let mut config = RuntimeConfig::default();
        config.providers.insert(
            "mock_openai".into(),
            crate::infra::loader::config::ProviderConfig {
                model_parameters: std::collections::HashMap::new(),
                enabled_models: vec!["mock-model".into()],
                api_type: crate::infra::loader::config::ProviderApiType::OpenaiChat,
                base_url: format!("http://{addr}/v1"),
                api_key: "test-key".into(),
                api_keys: Vec::new(),
                api_key_strategy: crate::infra::loader::config::ApiKeyRotationStrategy::Failover,
                auto_prune_exhausted_keys: false,
                timeout_seconds: 30,
                max_tokens: 1024,
                temperature: 0.7,
            },
        );
        config.reason_primary.provider = "mock_openai".into();
        config.reason_primary.model = "mock-model".into();

        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );
        let (bus, _rx) = EventBus::new(32);

        // Pre-existing user injection must survive the scoped trigger `@D0` cleanup.
        mgr.upsert_session_ephemeral_injection(
            &session.id,
            SlashPromptInjection {
                id: "keep_me".into(),
                content: "USER_PERSISTED_HINT".into(),
                position: "in_chat".into(),
                depth: 1,
                role: "system".into(),
                ephemeral: false,
            },
        );

        let res = mgr
            .execute_slash_command(
                &session.id,
                "/roll 1d20+3 察觉 | /trigger",
                true,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        server.await.unwrap();

        assert_eq!(res["triggerRequested"].as_bool(), Some(true));
        let d0 = res["d0Injections"].as_array().unwrap();
        assert_eq!(d0.len(), 1);
        let roll_hint = d0[0].as_str().unwrap();
        assert!(roll_hint.contains("[掷骰检定 @D0]") && roll_hint.contains("1d20+3（察觉）"));

        // Verify the outgoing LLM request actually received the `@D0` roll injection
        // (note: default preset role-merge may fold trailing `@D0` system injections into
        // the final user message, right after the continue nudge).
        let sent_json: Value =
            serde_json::from_str(&captured_body.lock().await).expect("valid JSON request body");
        let sent_messages = sent_json["messages"].as_array().expect("messages array");
        assert!(
            sent_messages.iter().any(|m| {
                m["content"]
                    .as_str()
                    .is_some_and(|c| c.contains("[掷骰检定 @D0]") && c.contains("1d20+3（察觉）"))
            }),
            "continue_node request must include the /roll @D0 injection in outgoing messages: {sent_messages:?}"
        );
        let last_msg_content = sent_messages
            .last()
            .and_then(|m| m["content"].as_str())
            .unwrap_or("");
        assert!(
            last_msg_content.contains("[掷骰检定 @D0]") && last_msg_content.contains("1d20+3（察觉）"),
            "roll @D0 injection must appear in the tail (@D0) message: {last_msg_content}"
        );

        // Verify prompt trace recorded the injection and temporary `__slash_trigger_d0` was cleaned up.
        let trace_msgs = res["turnResponse"]["promptTrace"]["messages"]
            .as_array()
            .expect("promptTrace messages");
        assert!(trace_msgs.iter().any(|m| {
            m["content"]
                .as_str()
                .is_some_and(|c| c.contains("1d20+3（察觉）"))
        }));

        let remaining = mgr.list_session_ephemeral_injections(&session.id);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "keep_me");
        assert_eq!(res["ephemeralInjections"].as_array().map(Vec::len), Some(1));

        // Reloading from disk must also show no leaked temporary injection.
        let mgr_reloaded = TheaterManager::new(&root);
        let reloaded_injs = mgr_reloaded.list_session_ephemeral_injections(&session.id);
        assert_eq!(reloaded_injs.len(), 1);
        assert_eq!(reloaded_injs[0].id, "keep_me");

        // Error path: failed continue_node must still clean up temporary `@D0` injections.
        let mut bad_config = RuntimeConfig::default();
        bad_config.reason_primary.provider = "nonexistent_provider".into();
        let err = mgr
            .execute_slash_command(
                &session.id,
                "/roll 1d20+2 交涉 | /trigger",
                true,
                &bad_config,
                embedder,
                &repo,
                &bus,
            )
            .await;
        assert!(err.is_err());
        let after_err = mgr.list_session_ephemeral_injections(&session.id);
        assert_eq!(after_err.len(), 1);
        assert_eq!(after_err[0].id, "keep_me");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn ruby_slash_read_write_rpc_and_reload_resolve_embedded_and_branch_dossiers() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_ruby_test_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));

        let mut card: crate::domain::stage::CharacterCard = serde_json::from_value(json!({
            "id": "card_ruby_haitang_test",
            "name": "海棠测试卡",
            "description": "RUBY 测试卡",
            "firstMes": "开场白内容。",
            "lorebook": [
                {
                    "id": "lore_2",
                    "name": "设定·性奴从属状态_开局",
                    "keys": ["性奴从属"],
                    "content": "顾海棠:\n  当前主人: 秦赢关\n",
                    "enabled": true
                }
            ],
            "rubyAnalyzerConfig": {
                "enabledByDefault": true,
                "cycleLength": 4,
                "tasks": [
                    {
                        "id": "ruby_task_1",
                        "enabled": true,
                        "displayName": "性奴从属",
                        "outputKey": "性奴从属",
                        "promptTemplate": "输出从属状态"
                    },
                    {
                        "id": "ruby_task_2",
                        "enabled": true,
                        "displayName": "电车改装店",
                        "outputKey": "电车改装店_货架",
                        "promptTemplate": "输出货架"
                    }
                ]
            }
        }))
        .unwrap();
        card = mgr.save_authored_card(card, None).unwrap();
        let session = mgr.create_session(&card.id, Some("RubySession"), None).unwrap();

        let config = RuntimeConfig::default();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );
        let (bus, _rx) = EventBus::new(16);

        // 1. Turn-0 `/ruby read` resolves embedded card lorebook by `keys` ("性奴从属" -> `lore_2`)
        let read0 = mgr
            .execute_slash_command(
                &session.id,
                r#"/ruby key="性奴从属" json=true read"#,
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        let rec0: Value = serde_json::from_str(read0["pipeOutput"].as_str().unwrap()).unwrap();
        assert_eq!(rec0["uid"].as_str(), Some("lore_2"));
        assert_eq!(rec0["key"].as_str(), Some("性奴从属"));
        assert_eq!(rec0["keys"][0].as_str(), Some("性奴从属"));
        assert_eq!(rec0["name"].as_str(), Some("设定·性奴从属状态_开局"));
        assert!(rec0["content"].as_str().unwrap().contains("顾海棠"));

        // 2. Missing key returns "null" for `json=true read` and "[]" for `RPC~read` / `all=true`
        let miss_json = mgr
            .execute_slash_command(
                &session.id,
                r#"/ruby key="不存在的键" json=true read"#,
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        assert_eq!(miss_json["pipeOutput"].as_str(), Some("null"));

        let miss_rpc = mgr
            .execute_slash_command(
                &session.id,
                "/ruby RPC~read~key64=%E4%B8%8D%E5%AD%98%E5%9C%A8~book=chat~strict=true~json=true~raw=true",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        assert_eq!(miss_rpc["pipeOutput"].as_str(), Some("[]"));

        // 3. `/ruby RPC~write~key64=...~data=...` writes to active branch dossier and reads back via RPC~read
        let rpc_write = mgr
            .execute_slash_command(
                &session.id,
                "/ruby RPC~write~key64=%E7%94%B5%E8%BD%A6%E6%94%B9%E8%A3%85%E5%BA%97~data=%E8%B4%A7%E6%9E%B6%3A%20%E7%94%B5%E6%B1%A0A~chatId=c1~book=chat~strict=true~constant=false~disable=true~order=850",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        let w_res: Value = serde_json::from_str(rpc_write["pipeOutput"].as_str().unwrap()).unwrap();
        assert_eq!(w_res["ok"].as_bool(), Some(true));
        assert_eq!(w_res["key"].as_str(), Some("电车改装店"));
        assert!(!w_res["uid"].as_str().unwrap().is_empty());

        let rpc_read = mgr
            .execute_slash_command(
                &session.id,
                "/ruby RPC~read~key64=%E7%94%B5%E8%BD%A6%E6%94%B9%E8%A3%85%E5%BA%97~chatId=c1~book=chat~strict=true~json=true~raw=true",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        let r_res: Value = serde_json::from_str(rpc_read["pipeOutput"].as_str().unwrap()).unwrap();
        assert_eq!(r_res["keys"][0].as_str(), Some("电车改装店"));
        assert_eq!(r_res["content"].as_str(), Some("货架: 电池A"));

        // 4. Shorthand raw YAML write overrides Turn-0 baseline on `read`, while `all=true` returns both
        let yaml_write = mgr
            .execute_slash_command(
                &session.id,
                "/ruby key=\"性奴从属\" 顾海棠:\n  当前主人: 更新后主人",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        let yw_res: Value = serde_json::from_str(yaml_write["pipeOutput"].as_str().unwrap()).unwrap();
        assert_eq!(yw_res["ok"].as_bool(), Some(true));

        let read_all = mgr
            .execute_slash_command(
                &session.id,
                r#"/ruby key="性奴从属" json=true all=true read"#,
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        let all_arr: Vec<Value> =
            serde_json::from_str(read_all["pipeOutput"].as_str().unwrap()).unwrap();
        assert_eq!(all_arr.len(), 2);
        assert!(all_arr[0]["content"].as_str().unwrap().contains("更新后主人"));
        assert!(all_arr[1]["content"].as_str().unwrap().contains("秦赢关"));

        // 5. `/ruby reload` re-syncs `session.persona_analyzer_config` from `card.ruby_analyzer_config`
        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&session.id).unwrap();
            s.persona_analyzer_config = None;
            s.persona_analyzer_enabled = false;
        }
        let reload_res = mgr
            .execute_slash_command(
                &session.id,
                "/ruby json=true reload",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        let rl_json: Value =
            serde_json::from_str(reload_res["pipeOutput"].as_str().unwrap()).unwrap();
        assert_eq!(rl_json["ok"].as_bool(), Some(true));
        assert_eq!(rl_json["taskCount"].as_u64(), Some(2));
        let refreshed = mgr.get_session(&session.id).unwrap();
        assert!(refreshed.persona_analyzer_enabled);
        assert_eq!(
            refreshed
                .persona_analyzer_config
                .as_ref()
                .map(|c| c.tasks.len()),
            Some(2)
        );

        // 6. `/ruby run` with unknown task returns structured `{ ok: false, tasks: [{ ok: false, reason }] }`
        let run_missing = mgr
            .execute_slash_command(
                &session.id,
                r#"/ruby task="不存在的任务" json=true run"#,
                false,
                &config,
                embedder,
                &repo,
                &bus,
            )
            .await
            .unwrap();
        let run_json: Value =
            serde_json::from_str(run_missing["pipeOutput"].as_str().unwrap()).unwrap();
        assert_eq!(run_json["ok"].as_bool(), Some(false));
        assert_eq!(run_json["tasks"][0]["ok"].as_bool(), Some(false));
        assert!(run_json["tasks"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("未找到"));

        // 7. Verify disk durability across manager reload
        let reloaded = TheaterManager::new(&root);
        let persisted = reloaded.get_session(&session.id).unwrap();
        let state = persisted.resolve_branch_persona_state(persisted.active_leaf_id.as_deref());
        assert!(state
            .entries
            .iter()
            .any(|e| e.output_key == "电车改装店" && e.content == "货架: 电池A"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn worldbook_lifecycle_linked_card_fallback_and_set_entries_upsert() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_wb_lifecycle_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        // Card mimics `道家仙子美母` / `云霓素心传`: `card.name` != `linked_worldbooks[0]`.
        let mut card: crate::domain::stage::CharacterCard = serde_json::from_value(json!({
            "id": "card_linked_wb_test",
            "name": "云霓素心传",
            "description": "仙侠测试卡",
            "firstMes": "开场白",
            "linkedWorldbooks": ["【云霓素心宗】"],
            "lorebook": [
                {
                    "id": "lore_7",
                    "name": "开场白标题库",
                    "keys": ["标题"],
                    "content": "0: 入门篇",
                    "enabled": true
                }
            ]
        }))
        .unwrap();
        card = mgr.save_authored_card(card, None).unwrap();
        let session = mgr.create_session(&card.id, None, None).unwrap();

        // 1. `list_worldbook_names` and `get_chat_worldbook_name` include linked worldbook name
        let list_and_chat = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![
                    LorebookBatchOp {
                        op: "list_worldbook_names".into(),
                        worldbook_name: None,
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                    LorebookBatchOp {
                        op: "get_chat_worldbook_name".into(),
                        worldbook_name: None,
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                ],
            )
            .unwrap();
        let names = list_and_chat["results"][0].as_array().unwrap();
        assert!(names.iter().any(|v| v.as_str() == Some("【云霓素心宗】")));
        assert_eq!(
            list_and_chat["results"][1].as_str(),
            Some("【云霓素心宗】")
        );

        // 2. `get_entries`, `set_entries` (including upsert!), `delete_entries` match `linked_worldbooks`
        let linked_ops = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![
                    LorebookBatchOp {
                        op: "get_entries".into(),
                        worldbook_name: Some("【云霓素心宗】".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                    LorebookBatchOp {
                        op: "set_entries".into(),
                        worldbook_name: Some("【云霓素心宗】".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: Some(vec![
                            json!({ "id": "lore_7", "content": "0: 入门篇（已更新）" }),
                            json!({
                                "id": "lore_pushed_1",
                                "name": "新增动态条目",
                                "keys": ["动态"],
                                "content": "由 updateWorldbookWith 推入",
                                "enabled": true
                            }),
                        ]),
                        entry_ids: None,
                    },
                ],
            )
            .unwrap();
        assert_eq!(linked_ops["results"][0].as_array().unwrap().len(), 1);
        assert_eq!(
            linked_ops["results"][0][0]["name"].as_str(),
            Some("开场白标题库")
        );
        assert_eq!(linked_ops["results"][1]["updated"].as_u64(), Some(2));
        let card_lb = linked_ops["cardLorebook"].as_array().unwrap();
        assert_eq!(card_lb.len(), 2);
        assert!(card_lb
            .iter()
            .any(|e| e["id"] == "lore_pushed_1" && e["name"] == "新增动态条目"));

        // Calling `create_worldbook` / `rebind_chat_worldbook` for the linked card book does NOT shadow `card.lorebook`
        let linked_rebind = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![
                    LorebookBatchOp {
                        op: "create_worldbook".into(),
                        worldbook_name: Some("【云霓素心宗】".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                    LorebookBatchOp {
                        op: "rebind_chat_worldbook".into(),
                        worldbook_name: Some("【云霓素心宗】".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                    LorebookBatchOp {
                        op: "get_entries".into(),
                        worldbook_name: Some("【云霓素心宗】".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                ],
            )
            .unwrap();
        assert_eq!(linked_rebind["results"][0]["ok"].as_bool(), Some(true));
        assert_eq!(linked_rebind["results"][1]["ok"].as_bool(), Some(true));
        assert_eq!(linked_rebind["results"][2].as_array().unwrap().len(), 2);

        // `delete_entries` via linked worldbook name removes the pushed entry
        let del_res = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "delete_entries".into(),
                    worldbook_name: Some("【云霓素心宗】".into()),
                    worldbook_id: None,
                    worldbook_names: None,
                    entries: None,
                    entry_ids: Some(vec!["lore_pushed_1".into()]),
                }],
            )
            .unwrap();
        assert_eq!(del_res["results"][0]["deleted"].as_u64(), Some(1));
        assert_eq!(del_res["cardLorebook"].as_array().unwrap().len(), 1);

        // 3. `create_worldbook` (idempotent + mount) & `rebind_chat_worldbook` (sets primary on `session.worldbook_ids`)
        let lifecycle = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![
                    LorebookBatchOp {
                        op: "create_worldbook".into(),
                        worldbook_name: Some("独立书A".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: Some(vec![json!({
                            "id": "a1",
                            "name": "条目A1",
                            "content": "内容A1"
                        })]),
                        entry_ids: None,
                    },
                    LorebookBatchOp {
                        op: "create_worldbook".into(),
                        worldbook_name: Some("独立书A".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                    LorebookBatchOp {
                        op: "rebind_chat_worldbook".into(),
                        worldbook_name: Some("独立书B".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                    LorebookBatchOp {
                        op: "get_chat_worldbook_name".into(),
                        worldbook_name: None,
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: None,
                        entry_ids: None,
                    },
                    LorebookBatchOp {
                        op: "set_entries".into(),
                        worldbook_name: Some("独立书B".into()),
                        worldbook_id: None,
                        worldbook_names: None,
                        entries: Some(vec![json!({
                            "id": "b_new",
                            "name": "动态插入B",
                            "content": "内容B"
                        })]),
                        entry_ids: None,
                    },
                ],
            )
            .unwrap();
        assert_eq!(lifecycle["results"][0]["created"].as_bool(), Some(true));
        assert_eq!(lifecycle["results"][1]["created"].as_bool(), Some(false));
        assert_eq!(
            lifecycle["results"][0]["id"],
            lifecycle["results"][1]["id"]
        );
        assert_eq!(lifecycle["results"][2]["ok"].as_bool(), Some(true));
        assert_eq!(lifecycle["results"][2]["created"].as_bool(), Some(true));
        assert_eq!(lifecycle["results"][3].as_str(), Some("独立书B"));
        assert_eq!(lifecycle["results"][4]["updated"].as_u64(), Some(1));

        let session_after = mgr.get_session(&session.id).unwrap();
        assert_eq!(
            session_after.worldbook_ids.first().map(String::as_str),
            lifecycle["results"][2]["id"].as_str()
        );

        let read_b = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "get_entries".into(),
                    worldbook_name: Some("独立书B".into()),
                    worldbook_id: None,
                    worldbook_names: None,
                    entries: None,
                    entry_ids: None,
                }],
            )
            .unwrap();
        assert_eq!(read_b["results"][0].as_array().unwrap().len(), 1);
        assert_eq!(read_b["results"][0][0]["id"].as_str(), Some("b_new"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn execute_slash_command_handles_plugin_commands_and_ephemeral_injections() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_plugin_slash_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("PluginSlashTest"), None)
            .unwrap();
        let initial_turns = mgr.get_session(&session.id).unwrap().turns.len();

        let mut config = RuntimeConfig::default();
        config.reason_primary.model = "gemini-2.5-flash".into();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );
        let (bus, _rx) = EventBus::new(16);

        let prof = mgr
            .execute_slash_command(
                &session.id,
                "/profile",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        assert_eq!(prof["pipeOutput"].as_str(), Some("gemini-2.5-flash"));
        assert_eq!(prof["unsupportedCommands"].as_array().map(Vec::len), Some(0));

        let inj = mgr
            .execute_slash_command(
                &session.id,
                "/inject id=mood_hint depth=1 role=system ephemeral=true 保持克制叙述 | /bgm play https://cdn.example.com/ost.mp3 | /del 1",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        assert_eq!(inj["unsupportedCommands"].as_array().map(Vec::len), Some(0));
        assert_eq!(inj["bgmDirectives"].as_array().map(Vec::len), Some(1));
        assert_eq!(inj["ephemeralInjections"].as_array().map(Vec::len), Some(1));
        assert_eq!(
            inj["ephemeralInjections"][0]["id"].as_str(),
            Some("mood_hint")
        );
        assert_eq!(
            mgr.get_session(&session.id).unwrap().turns.len(),
            initial_turns
        );

        let flush = mgr
            .execute_slash_command(
                &session.id,
                "/flushinject",
                false,
                &config,
                embedder,
                &repo,
                &bus,
            )
            .await
            .unwrap();
        assert_eq!(flush["unsupportedCommands"].as_array().map(Vec::len), Some(0));
        assert_eq!(
            flush["ephemeralInjections"].as_array().map(Vec::len),
            Some(0)
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn persisted_slash_inject_applies_depth_and_role_in_preview_and_flushes() {
        let root = std::env::temp_dir().join(format!(
            "elaina_inject_persist_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let session = mgr
            .create_session(crate::runtime::theater::BUILTIN_ELAINA_CARD_ID, None, None)
            .unwrap();
        let config = RuntimeConfig::default();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );
        let embedder = LocalE5Embedder::new();
        let (bus, _rx) = EventBus::new(16);

        let _ = mgr
            .execute_slash_command(
                &session.id,
                "/inject id=hint1 position=in_chat depth=1 role=user ephemeral=true PERSISTED_INJ_PAYLOAD",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();

        let trace = mgr
            .preview_prompt(&session.id, "你好", &config, embedder.clone(), &repo)
            .await
            .unwrap();
        assert!(
            trace
                .messages
                .iter()
                .any(|m| m.content.contains("PERSISTED_INJ_PAYLOAD") && m.role == "user"),
            "persisted /inject must appear in preview_prompt with its configured role"
        );

        let _ = mgr
            .execute_slash_command(
                &session.id,
                "/flushinject id=hint1",
                false,
                &config,
                embedder.clone(),
                &repo,
                &bus,
            )
            .await
            .unwrap();
        let trace_after = mgr
            .preview_prompt(&session.id, "你好", &config, embedder, &repo)
            .await
            .unwrap();
        assert!(
            !trace_after
                .messages
                .iter()
                .any(|m| m.content.contains("PERSISTED_INJ_PAYLOAD")),
            "/flushinject must remove the persisted injection"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn messages_batch_rotate_handles_floor0_greetings_and_sibling_branches() {
        let root = std::env::temp_dir().join(format!(
            "elaina_rotate_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let mut card = crate::domain::stage::CharacterCard {
            id: "card_rotate_1".into(),
            name: "艾莉".into(),
            character_version: String::new(),
            source_update_url: None,
            description: String::new(),
            personality: String::new(),
            scenario: String::new(),
            first_mes: "初见，{{user}}！".into(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: vec![
                "第二开场，{{user}}。".into(),
                "第三开场，{{char}}向你致意。".into(),
            ],
            tags: Vec::new(),
            visual_kind: crate::domain::stage::CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: crate::domain::stage::MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
            ..Default::default()
        };
        card = mgr.save_authored_card(card, None).unwrap();
        let session = mgr.create_session(&card.id, None, Some(0)).unwrap();

        // 1. Floor 0 rotate next -> swipe_id 1
        let rot_next = mgr
            .bridge_messages_batch(
                &session.id,
                vec![MessageBatchOp {
                    op: "rotate".into(),
                    range: None,
                    message_id: Some(0),
                    message_ids: None,
                    message: None,
                    role: None,
                    swipe_id: None,
                    direction: Some(json!("next")),
                    hidden: None,
                    stat_data: None,
                    messages: None,
                }],
            )
            .unwrap();
        assert_eq!(rot_next["results"][0]["ok"], json!(true));
        assert_eq!(rot_next["results"][0]["swipe_id"], json!(1));
        assert!(rot_next["results"][0]["message"]
            .as_str()
            .unwrap()
            .contains("第二开场，旅人"));
        assert_eq!(
            rot_next["results"][0]["swipes"].as_array().map(Vec::len),
            Some(3)
        );

        // 2. Floor 0 rotate prev -> wraps back to swipe_id 0
        let rot_prev = mgr
            .bridge_messages_batch(
                &session.id,
                vec![MessageBatchOp {
                    op: "rotate".into(),
                    range: None,
                    message_id: Some(0),
                    message_ids: None,
                    message: None,
                    role: None,
                    swipe_id: None,
                    direction: Some(json!("prev")),
                    hidden: None,
                    stat_data: None,
                    messages: None,
                }],
            )
            .unwrap();
        assert_eq!(rot_prev["results"][0]["swipe_id"], json!(0));

        // 3. Non-0 assistant turn with sibling branches -> switches active sibling node cleanly
        {
            let mut cat = mgr.lock_catalog();
            let sess = cat.sessions.get_mut(&session.id).unwrap();
            let root_id = sess.story_nodes[0].id.clone();
            let now = Utc::now().to_rfc3339();
            let mk_sibling = |id: &str, text: &str| TheaterStoryNode {
                id: id.into(),
                parent_id: Some(root_id.clone()),
                user_input: Some("怎么走？".into()),
                user_attachments: Vec::new(),
                stage_turn: TheaterTurn {
                    id: id.into(),
                    role: "stage".into(),
                    user_input: None,
                    user_attachments: Vec::new(),
                    beats: vec![StageBeat {
                        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                        sequence: 1,
                        surface: StageSurface::Theater,
                        speaker_id: "艾莉".into(),
                        display_text: text.into(),
                        speech_text: String::new(),
                        speech_language: "zh".into(),
                        emotion: "calm".into(),
                        motion: "none".into(),
                        posture: None,
                        pause_after_ms: 0,
                        presence_level: crate::domain::stage::PresenceLevel::L3Dialogue,
                        camera: None,
                        scene_directive: None,
                        final_beat: true,
                    }],
                    suggested_actions: Vec::new(),
                    background_path: None,
                    cg_path: None,
                    cg_prompt: None,
                    inline_illustrations: Vec::new(),
                    thinking_text: None,
                    metrics: None,
                    stat_data: None,
                    raw_output: Some(text.into()),
                    extra: serde_json::Map::new(),
                    created_at: now.clone(),
                },
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: None,
                extra: serde_json::Map::new(),
                content_revision: 0,
                created_at: now.clone(),
            };
            sess.story_nodes.push(mk_sibling("sib_a", "分支A回复"));
            sess.story_nodes.push(mk_sibling("sib_b", "分支B回复"));
            sess.active_leaf_id = Some("sib_a".into());
            sess.rebuild_active_turns();
        }

        let rot_branch = mgr
            .bridge_messages_batch(
                &session.id,
                vec![MessageBatchOp {
                    op: "rotate".into(),
                    range: None,
                    message_id: Some(-1),
                    message_ids: None,
                    message: None,
                    role: None,
                    swipe_id: None,
                    direction: Some(json!("next")),
                    hidden: None,
                    stat_data: None,
                    messages: None,
                }],
            )
            .unwrap();
        assert_eq!(rot_branch["results"][0]["ok"], json!(true));
        assert_eq!(rot_branch["results"][0]["swipe_id"], json!(1));
        assert_eq!(rot_branch["results"][0]["message"], json!("分支B回复"));
        assert_eq!(
            rot_branch["results"][0]["swipes"],
            json!(["分支A回复", "分支B回复"])
        );
        assert_eq!(
            mgr.get_session(&session.id).unwrap().active_leaf_id.as_deref(),
            Some("sib_b")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn bridge_session_endpoints_serialize_sessions_via_ipc_dedup() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_ipc_dedup_test_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("BridgeIpcDedup"), None)
            .unwrap();

        let shared_blob = json!({
            "payload": "x".repeat(800),
            "tag": "shared_meta",
        });
        {
            let mut catalog = mgr.lock_catalog();
            let sess = catalog.sessions.get_mut(&session.id).unwrap();
            sess.ensure_story_tree();
            sess.chat_metadata
                .insert("sharedA".into(), shared_blob.clone());
            sess.chat_metadata
                .insert("sharedB".into(), shared_blob.clone());
            if let Some(node) = sess.story_nodes.first_mut() {
                node.extra.insert("sharedNode".into(), shared_blob.clone());
            }
            sess.rebuild_active_turns();
        }

        let assert_deduped_session = |label: &str, sess_val: &Value| {
            assert_eq!(
                sess_val["turns"],
                json!([]),
                "{label}: tree session IPC payload must omit duplicate turns"
            );
            assert_eq!(
                sess_val["turnsDerivedFromStoryNodes"],
                json!(true),
                "{label}: tree session IPC payload must set turnsDerivedFromStoryNodes=true"
            );
            let blobs = sess_val["ipcDedupBlobs"]
                .as_object()
                .expect("repeated >=512B blobs should be hoisted into ipcDedupBlobs");
            assert!(
                !blobs.is_empty(),
                "{label}: ipcDedupBlobs must contain the shared blob"
            );
            let ref_a = sess_val["chatMetadata"]["sharedA"]
                .get("$elainaBlobRef")
                .and_then(Value::as_str);
            let ref_b = sess_val["chatMetadata"]["sharedB"]
                .get("$elainaBlobRef")
                .and_then(Value::as_str);
            assert!(
                ref_a.is_some() && ref_a == ref_b,
                "{label}: chatMetadata.sharedA/sharedB should share the same $elainaBlobRef"
            );
            assert_eq!(
                blobs.get(ref_a.unwrap()),
                Some(&shared_blob),
                "{label}: ipcDedupBlobs entry should match original blob"
            );
        };

        let vars_res = mgr
            .bridge_variables_batch(
                &session.id,
                vec![VariableBatchOp {
                    op: "get".into(),
                    scope: Some("chat".into()),
                    message_id: None,
                    key: None,
                    value: None,
                    vars: None,
                }],
            )
            .unwrap();
        assert_deduped_session("bridge_variables_batch", &vars_res["session"]);

        let msgs_res = mgr
            .bridge_messages_batch(
                &session.id,
                vec![MessageBatchOp {
                    op: "get".into(),
                    range: None,
                    message_id: None,
                    message_ids: None,
                    message: None,
                    role: None,
                    swipe_id: None,
                    direction: None,
                    hidden: None,
                    stat_data: None,
                    messages: None,
                }],
            )
            .unwrap();
        assert_deduped_session("bridge_messages_batch", &msgs_res["session"]);

        let lb_res = mgr
            .bridge_lorebook_batch(
                &session.id,
                vec![LorebookBatchOp {
                    op: "list_worldbook_names".into(),
                    worldbook_name: None,
                    worldbook_id: None,
                    worldbook_names: None,
                    entries: None,
                    entry_ids: None,
                }],
            )
            .unwrap();
        assert_deduped_session("bridge_lorebook_batch", &lb_res["session"]);

        let config = RuntimeConfig::default();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory()
                .unwrap(),
        );
        let (bus, _rx) = EventBus::new(16);
        let slash_res = mgr
            .execute_slash_command(
                &session.id,
                "/echo ok",
                false,
                &config,
                embedder,
                &repo,
                &bus,
            )
            .await
            .unwrap();
        assert_deduped_session("execute_slash_command", &slash_res["session"]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn opening_creator_create_user_message_clears_global_persona_and_inherits_stat_data() {
        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_creator_submit_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        let global_persona = mgr
            .save_persona(crate::domain::stage::UserPersona {
                id: "persona_global_conflict".into(),
                name: "龙傲天".into(),
                description: "外部全局人设描述，绝不能留在UI创角后的会话里。".into(),
                avatar_path: None,
                updated_at: Utc::now().to_rfc3339(),
            })
            .unwrap();
        mgr.set_default_persona(&global_persona.id).unwrap();

        let session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("表单提交测试"), Some(0))
            .unwrap();
        // Starts with external global persona (simulating an opening UI card before submission).
        assert_eq!(
            session.persona_id.as_deref(),
            Some(global_persona.id.as_str())
        );

        // Step 1: Opening UI calls `updateVariablesWith` on floor 0 to store customized `stat_data`.
        mgr.bridge_variables_batch(
            &session.id,
            vec![VariableBatchOp {
                op: "replace".into(),
                scope: Some("message".into()),
                message_id: Some(0),
                key: None,
                value: None,
                vars: Some(json!({
                    "stat_data": {
                        "主角": { "姓名": "小林", "资产": 24000 },
                        "当前地点": "涩谷咖啡馆"
                    }
                })),
            }],
        )
        .unwrap();

        // Step 2: Opening UI calls `createChatMessages([{ role: 'user', name: '小林', message }])`.
        mgr.bridge_messages_batch(
            &session.id,
            vec![MessageBatchOp {
                op: "create".into(),
                message_id: None,
                message_ids: None,
                range: None,
                role: None,
                message: None,
                messages: Some(vec![json!({
                    "role": "user",
                    "name": "小林",
                    "message": "我叫小林，刚注册加入 Liaison。"
                })]),
                swipe_id: None,
                direction: None,
                hidden: None,
                stat_data: None,
            }],
        )
        .unwrap();

        let refreshed = mgr.get_session(&session.id).unwrap();
        // 1. Session persona must switch to card-native (clearing external global personaDescription)
        //    while preserving the UI-submitted custom name `"小林"`.
        assert_eq!(
            refreshed.persona_id.as_deref(),
            Some(crate::runtime::theater::PERSONA_CARD_NATIVE_ID)
        );
        assert_eq!(refreshed.user_name_override.as_deref(), Some("小林"));
        // 2. Standalone orphan user node (leaf) must inherit floor 0's customized `stat_data`.
        let leaf = refreshed.story_nodes.last().expect("leaf node created");
        assert_eq!(
            leaf.user_input.as_deref(),
            Some("我叫小林，刚注册加入 Liaison。")
        );
        let leaf_stat = leaf.stat_data.as_ref().expect("leaf must inherit stat_data");
        assert_eq!(leaf_stat["主角"]["姓名"], json!("小林"));
        assert_eq!(leaf_stat["当前地点"], json!("涩谷咖啡馆"));
        // 3. Card pref records card-native mode (no external global description) + submitted name.
        let cat = mgr.lock_catalog();
        let pref = cat
            .card_persona_prefs
            .get(BUILTIN_ELAINA_CARD_ID)
            .expect("card pref recorded");
        assert_eq!(
            pref.persona_id.as_deref(),
            Some(crate::runtime::theater::PERSONA_CARD_NATIVE_ID)
        );
        assert_eq!(pref.user_name_override.as_deref(), Some("小林"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn initvar_and_legacy_persisted_stat_data_expand_user_and_char_macros_in_session_prompt_and_bridge() {
        use crate::domain::stage::{
            CharacterCard, CharacterVisualKind, LorebookEntry, MemoryScope, UserPersona,
        };
        use crate::infra::database::sqlite_memory::SqliteMemoryRepository;
        use crate::infra::database::MemoryRepo;
        use crate::infra::embedding::local_e5::LocalE5Embedder;
        use crate::infra::loader::config::RuntimeConfig;
        use crate::runtime::theater::TheaterManager;
        use std::sync::Arc;

        let root = std::env::temp_dir().join(format!(
            "elaina_bridge_stat_macro_test_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));

        let persona = UserPersona {
            id: "persona_macro_user".into(),
            name: "沈舟".into(),
            description: "测试玩家".into(),
            avatar_path: None,
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        let saved_p = mgr.save_persona(persona).unwrap();
        mgr.set_default_persona(&saved_p.id).unwrap();

        let card = CharacterCard {
            id: "card_initvar_macro".into(),
            name: "林晚".into(),
            description: "茶楼主事人。状态：{{get_message_variable::stat_data.基本信息.玩家姓名.0}} / {{get_message_variable::stat_data.基本信息.同伴}}".into(),
            first_mes: "欢迎来到茶楼，{{user}}。".into(),
            visual_kind: CharacterVisualKind::CardAvatar,
            memory_scope: MemoryScope::Isolated,
            lorebook: vec![LorebookEntry {
                id: "lb_initvar".into(),
                name: "[InitVar] 状态初始化".into(),
                keys: Vec::new(),
                secondary_keys: Vec::new(),
                content: r#"{"stat_data":{"基本信息":{"玩家姓名":["{{user}}","玩家"],"同伴":"<char>"}}}"#
                    .into(),
                priority: 10,
                order: 100,
                position: crate::domain::stage::LorebookPosition::BeforeChar,
                depth: 2,
                role: crate::domain::stage::PromptRole::System,
                enabled: false,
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
                outlet_name: None,
                delay_until_recursion: None,
                extensions: None,
            }],
            ..Default::default()
        };
        mgr.save_authored_card(card, None).unwrap();

        // 1. Newly initialized session expands `[InitVar]` macros immediately.
        let session = mgr
            .create_session("card_initvar_macro", None, None)
            .unwrap();
        let leaf_stat = session
            .story_nodes
            .first()
            .and_then(|n| n.stat_data.as_ref())
            .expect("init stat_data persisted");
        assert_eq!(leaf_stat["基本信息"]["玩家姓名"][0], json!("沈舟"));
        assert_eq!(leaf_stat["基本信息"]["同伴"], json!("林晚"));

        // 2. Legacy persisted session still containing literal `{{user}}`/`<char>` self-heals
        //    on BOTH prompt assembly AND TavernBridge `getVariables` reads without restarting.
        {
            let mut s = mgr.get_session(&session.id).unwrap();
            let legacy_stat = json!({
                "基本信息": {
                    "玩家姓名": ["{{user}}", "旧存档字段"],
                    "同伴": "<char>"
                }
            });
            s.story_nodes[0].stat_data = Some(legacy_stat.clone());
            s.story_nodes[0].stage_turn.stat_data = Some(legacy_stat);
            s.rebuild_active_turns();
            let _ = mgr.delete_session(&s.id);
            mgr.merge_and_save_sync_session(s).unwrap();
        }

        let repo: Arc<dyn MemoryRepo> =
            Arc::new(SqliteMemoryRepository::open_in_memory().unwrap());
        let trace = mgr
            .preview_prompt(
                &session.id,
                "你好",
                &RuntimeConfig::default(),
                LocalE5Embedder::new(),
                &repo,
            )
            .await
            .unwrap();
        let combined_prompt = trace
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            combined_prompt.contains("状态：沈舟 / 林晚"),
            "prompt assembly must self-heal legacy {{user}}/<char> in stat_data, got: {combined_prompt}"
        );

        let res = mgr
            .bridge_variables_batch(
                &session.id,
                vec![VariableBatchOp {
                    op: "get".into(),
                    scope: Some("message".into()),
                    message_id: Some(0),
                    key: None,
                    value: None,
                    vars: None,
                }],
            )
            .unwrap();
        assert_eq!(
            res["results"][0]["stat_data"]["基本信息"]["玩家姓名"][0],
            json!("沈舟")
        );
        assert_eq!(
            res["results"][0]["stat_data"]["基本信息"]["同伴"],
            json!("林晚")
        );
        assert_eq!(
            res["activeStatData"]["基本信息"]["玩家姓名"][0],
            json!("沈舟")
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
