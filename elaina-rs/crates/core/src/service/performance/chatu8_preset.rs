//! `st-chatu8` multi-image prompt preset importer, macro/trigger compiler,
//! and `<images><image><regex>/<prompts>/<size>` XML parser.
//!
//! Supports direct import of SillyTavern `st-chatu8` JSON presets such as
//! `st_chatu8_test_context_anima_V89.json`, `st_chatu8_test_context_Moss_V22.json`,
//! and `Mosslayout_V11.46.json` into portable `<runtime_root>/Data/Theater/Chatu8Presets/`.

use crate::{AppError, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_PRESET_BYTES: usize = 8 * 1024 * 1024;
static ROLL_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chatu8PresetEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_role")]
    pub role: String,
    #[serde(default)]
    pub content: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_trigger_mode")]
    pub trigger_mode: String,
    #[serde(default)]
    pub trigger_words: String,
    #[serde(default)]
    pub and_trigger_words: String,
}

fn default_role() -> String {
    "system".into()
}
fn default_true() -> bool {
    true
}
fn default_trigger_mode() -> String {
    "always".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chatu8PresetRecord {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub preset_kind: String,
    pub updated_at: String,
    pub entries: Vec<Chatu8PresetEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chatu8PresetSummary {
    pub id: String,
    pub name: String,
    pub preset_kind: String,
    pub updated_at: String,
    pub total_entries: usize,
    pub enabled_entries: usize,
    pub always_entries: usize,
    pub trigger_entries: usize,
}

#[derive(Debug, Clone)]
pub struct CompiledChatu8Prompt {
    pub messages: Vec<Value>,
    pub payload_tag: String,
    pub think_tag: String,
    pub active_entry_count: usize,
    pub triggered_entry_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedInlineIllustration {
    pub anchor_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_json: Option<String>,
}

pub fn chatu8_presets_dir(runtime_root: &Path) -> PathBuf {
    runtime_root
        .join("Data")
        .join("Theater")
        .join("Chatu8Presets")
}

fn sanitize_preset_id(raw: &str) -> Result<String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_').to_string();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(AppError::Config(
            "预设 ID 须为 1–64 个字母/数字/下划线字符".into(),
        ));
    }
    Ok(trimmed)
}

fn make_preset_id(name: &str) -> String {
    let ascii: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .take(28)
        .collect();
    let ts = Utc::now().timestamp_millis();
    if ascii.is_empty() {
        format!("c8_{ts}")
    } else {
        format!("c8_{ascii}_{ts}")
    }
}

fn detect_preset_kind(name: &str, entries: &[Chatu8PresetEntry]) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("layout") {
        return "moss_layout".into();
    }
    if lower.contains("moss") {
        return "moss".into();
    }
    if lower.contains("anima") {
        return "anima3".into();
    }
    for e in entries.iter().take(12) {
        let c = e.content.to_ascii_lowercase();
        if c.contains("bbox_coord_space") || c.contains("moss layout") {
            return "moss_layout".into();
        }
        if c.contains("anima3") {
            return "anima3".into();
        }
        if c.contains("moss prompt") || c.contains("moss 输出协议") {
            return "moss".into();
        }
    }
    "generic".into()
}

pub fn parse_chatu8_preset_json(
    raw_json: &str,
    name_override: Option<&str>,
) -> Result<(String, Vec<Chatu8PresetEntry>, String)> {
    if raw_json.len() > MAX_PRESET_BYTES {
        return Err(AppError::Config("st-chatu8 预设文件超过 8 MiB 上限".into()));
    }
    let val: Value = serde_json::from_str(raw_json)
        .map_err(|e| AppError::Parse(format!("st-chatu8 预设 JSON 解析失败：{e}")))?;
    let Some(obj) = val.as_object() else {
        return Err(AppError::Parse("st-chatu8 预设顶层必须是 JSON 对象".into()));
    };

    let (detected_name, entries_val) = if let Some(arr) = obj.get("entries").and_then(Value::as_array)
    {
        let nm = obj
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Imported st-chatu8 Preset")
            .to_string();
        (nm, arr.clone())
    } else {
        let mut found: Option<(String, Vec<Value>)> = None;
        for (k, v) in obj {
            if let Some(arr) = v.get("entries").and_then(Value::as_array) {
                found = Some((k.clone(), arr.clone()));
                break;
            }
        }
        found.ok_or_else(|| {
            AppError::Parse(
                "未找到 `entries` 数组，请确认导入的是 st-chatu8 导出的预设 JSON 文件。".into(),
            )
        })?
    };

    let mut entries = Vec::with_capacity(entries_val.len());
    for item in entries_val {
        let entry: Chatu8PresetEntry = serde_json::from_value(item)
            .map_err(|e| AppError::Parse(format!("st-chatu8 条目格式无效：{e}")))?;
        entries.push(entry);
    }
    if entries.is_empty() {
        return Err(AppError::Parse("st-chatu8 预设不包含任何条目".into()));
    }

    let final_name = name_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or(detected_name);
    let kind = detect_preset_kind(&final_name, &entries);
    Ok((final_name, entries, kind))
}

fn summarize_record(rec: &Chatu8PresetRecord) -> Chatu8PresetSummary {
    let enabled_entries = rec.entries.iter().filter(|e| e.enabled).count();
    let always_entries = rec
        .entries
        .iter()
        .filter(|e| e.enabled && e.trigger_mode != "trigger")
        .count();
    let trigger_entries = rec
        .entries
        .iter()
        .filter(|e| e.enabled && e.trigger_mode == "trigger")
        .count();
    Chatu8PresetSummary {
        id: rec.id.clone(),
        name: rec.name.clone(),
        preset_kind: rec.preset_kind.clone(),
        updated_at: rec.updated_at.clone(),
        total_entries: rec.entries.len(),
        enabled_entries,
        always_entries,
        trigger_entries,
    }
}

pub fn list_chatu8_presets(runtime_root: &Path) -> Result<Vec<Chatu8PresetSummary>> {
    let dir = chatu8_presets_dir(runtime_root);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(rec) = serde_json::from_str::<Chatu8PresetRecord>(&raw) else {
            continue;
        };
        out.push(summarize_record(&rec));
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

pub fn load_chatu8_preset(runtime_root: &Path, preset_id: &str) -> Result<Chatu8PresetRecord> {
    let id = sanitize_preset_id(preset_id)?;
    let path = chatu8_presets_dir(runtime_root).join(format!("{id}.json"));
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "未找到 st-chatu8 预设「{preset_id}」，请先在插画工坊导入。"
        )));
    }
    let raw = std::fs::read_to_string(&path)?;
    serde_json::from_str(&raw).map_err(|e| AppError::Parse(format!("预设文件损坏：{e}")))
}

pub fn import_chatu8_preset(
    runtime_root: &Path,
    raw_json: &str,
    name_override: Option<&str>,
    explicit_id: Option<&str>,
) -> Result<Chatu8PresetSummary> {
    let (name, entries, preset_kind) = parse_chatu8_preset_json(raw_json, name_override)?;
    let id = match explicit_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => sanitize_preset_id(raw)?,
        None => make_preset_id(&name),
    };
    let rec = Chatu8PresetRecord {
        id: id.clone(),
        name,
        preset_kind,
        updated_at: Utc::now().to_rfc3339(),
        entries,
    };
    let dir = chatu8_presets_dir(runtime_root);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{id}.json"));
    let tmp = dir.join(format!("{id}.json.tmp"));
    std::fs::write(&tmp, serde_json::to_string(&rec)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(summarize_record(&rec))
}

pub fn delete_chatu8_preset(runtime_root: &Path, preset_id: &str) -> Result<bool> {
    let id = sanitize_preset_id(preset_id)?;
    let path = chatu8_presets_dir(runtime_root).join(format!("{id}.json"));
    if path.is_file() {
        std::fs::remove_file(path)?;
        return Ok(true);
    }
    Ok(false)
}

fn split_trigger_keywords(raw: &str) -> Vec<String> {
    raw.split(|c| matches!(c, ',' | '，' | '|' | '\n' | '\r' | ';'))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
        .collect()
}

fn entry_matches_prose(entry: &Chatu8PresetEntry, prose_lower: &str) -> bool {
    if entry.trigger_mode != "trigger" {
        return true;
    }
    let primary = split_trigger_keywords(&entry.trigger_words);
    if primary.is_empty() {
        return false;
    }
    if !primary.iter().any(|kw| prose_lower.contains(kw)) {
        return false;
    }
    let secondary = split_trigger_keywords(&entry.and_trigger_words);
    if !secondary.is_empty() && !secondary.iter().any(|kw| prose_lower.contains(kw)) {
        return false;
    }
    true
}

fn next_roll_value(max_val: u64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1234567);
    let seq = ROLL_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mixed = nanos
        .wrapping_add(seq.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .rotate_left(17);
    let cap = max_val.max(1);
    (mixed % cap) + 1
}

fn expand_chatu8_macros(
    input: &str,
    vars: &mut BTreeMap<String, String>,
    image_count_override: Option<u32>,
    prose: &str,
    user_requirement: &str,
    character_dna_list: &str,
) -> String {
    // 1. Evaluate `{@setvar::key::value@}`
    let mut s = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("{@setvar::") {
        s.push_str(&rest[..start]);
        let after = &rest[start + "{@setvar::".len()..];
        if let Some(end) = after.find("@}") {
            let body = &after[..end];
            if let Some((k, v)) = body.split_once("::") {
                let key = k.trim().to_string();
                let val = if key == "生图数量" {
                    image_count_override
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| v.trim().to_string())
                } else {
                    v.trim().to_string()
                };
                vars.insert(key, val);
            }
            rest = &after[end + 2..];
        } else {
            s.push_str("{@setvar::");
            rest = after;
        }
    }
    s.push_str(rest);

    // 2. Evaluate `{@getvar::key@}`
    let mut out = String::with_capacity(s.len());
    let mut cur = s.as_str();
    while let Some(start) = cur.find("{@getvar::") {
        out.push_str(&cur[..start]);
        let after = &cur[start + "{@getvar::".len()..];
        if let Some(end) = after.find("@}") {
            let key = after[..end].trim();
            if let Some(val) = vars.get(key) {
                out.push_str(val);
            }
            cur = &after[end + 2..];
        } else {
            out.push_str("{@getvar::");
            cur = after;
        }
    }
    out.push_str(cur);

    // 3. Evaluate `{{roll ...}}`
    let mut rolled = String::with_capacity(out.len());
    let mut rcur = out.as_str();
    while let Some(start) = rcur.find("{{roll ") {
        rolled.push_str(&rcur[..start]);
        let after = &rcur[start + "{{roll ".len()..];
        if let Some(end) = after.find("}}") {
            let spec = after[..end].trim();
            let max_v = spec
                .rsplit('d')
                .next()
                .and_then(|n| n.trim().parse::<u64>().ok())
                .unwrap_or(999_999);
            rolled.push_str(&next_roll_value(max_v).to_string());
            rcur = &after[end + 2..];
        } else {
            rolled.push_str("{{roll ");
            rcur = after;
        }
    }
    rolled.push_str(rcur);

    // 4. Substitute story prose & user requirement placeholders
    rolled
        .replace("{{正文}}", prose)
        .replace("{{用户需求}}", user_requirement)
        .replace("{{角色启用列表}}", character_dna_list)
        .replace("{{通用服装启用列表}}", "")
        .replace("{{服装管理}}", "")
}

pub fn compile_chatu8_messages(
    preset: &Chatu8PresetRecord,
    prose: &str,
    user_requirement: &str,
    image_count_override: Option<u32>,
) -> CompiledChatu8Prompt {
    compile_chatu8_messages_with_context(
        preset,
        prose,
        user_requirement,
        image_count_override,
        None,
        None,
    )
}

pub fn compile_chatu8_messages_with_context(
    preset: &Chatu8PresetRecord,
    prose: &str,
    user_requirement: &str,
    image_count_override: Option<u32>,
    visual_continuity_context: Option<&str>,
    visual_dna_map: Option<&BTreeMap<String, String>>,
) -> CompiledChatu8Prompt {
    let mut vars: BTreeMap<String, String> = BTreeMap::new();
    vars.insert("think_tag".into(), "anima_tag_think".into());
    vars.insert("payload_tag".into(), "images".into());
    if let Some(cnt) = image_count_override {
        vars.insert("生图数量".into(), cnt.clamp(1, 10).to_string());
    }

    let character_dna_list = visual_dna_map
        .filter(|m| !m.is_empty())
        .map(|m| {
            m.iter()
                .map(|(name, dna)| format!("- {name}: {dna}"))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();

    let prose_lower = prose.to_lowercase();
    let effective_req = if user_requirement.trim().is_empty() {
        match image_count_override {
            Some(cnt) => format!("请根据本幕剧情生成 {cnt} 张精选插图，严格遵守预设输出格式。"),
            None => "请根据本幕剧情生成精选插图，严格遵守预设输出格式。".into(),
        }
    } else {
        user_requirement.trim().to_string()
    };

    let mut messages: Vec<Value> = Vec::new();
    let mut active_entry_count = 0usize;
    let mut triggered_entry_count = 0usize;

    for entry in &preset.entries {
        if !entry.enabled {
            continue;
        }
        if !entry_matches_prose(entry, &prose_lower) {
            continue;
        }
        if entry.trigger_mode == "trigger" {
            triggered_entry_count += 1;
        }
        active_entry_count += 1;

        let rendered = expand_chatu8_macros(
            &entry.content,
            &mut vars,
            image_count_override,
            prose,
            &effective_req,
            &character_dna_list,
        );
        let trimmed = rendered.trim();
        if trimmed.is_empty() {
            continue;
        }
        let role = match entry.role.trim().to_ascii_lowercase().as_str() {
            "user" => "user",
            "assistant" => "assistant",
            _ => "system",
        };
        messages.push(json!({
            "role": role,
            "content": trimmed,
        }));
    }

    // Safety guarantee: ensure the prose was actually passed even if a custom preset omitted `{{正文}}`.
    if !messages
        .iter()
        .any(|m| m["content"].as_str().is_some_and(|c| c.contains(prose)))
    {
        messages.push(json!({
            "role": "user",
            "content": format!("<剧情原文>\n{prose}\n</剧情原文>\n<用户需求>\n{effective_req}\n</用户需求>")
        }));
    }

    // Inject Visual Continuity Context (Visual DNA, Worldbook appearance, MVU statData, Memory Tables,
    // and previous turn's visual prompt) right before the message carrying the story passage so every
    // st-chatu8 preset maintains character consistency and follows story-driven state changes.
    if let Some(ctx) = visual_continuity_context
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let insert_idx = messages
            .iter()
            .position(|m| m["content"].as_str().is_some_and(|c| c.contains(prose)))
            .unwrap_or(messages.len());
        messages.insert(
            insert_idx,
            json!({
                "role": "system",
                "content": ctx,
            }),
        );
    }

    CompiledChatu8Prompt {
        messages,
        payload_tag: vars
            .get("payload_tag")
            .cloned()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "images".into()),
        think_tag: vars
            .get("think_tag")
            .cloned()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "anima_tag_think".into()),
        active_entry_count,
        triggered_entry_count,
    }
}

fn extract_tag_inner<'a>(block: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{}>", tag.to_ascii_lowercase());
    let close = format!("</{}>", tag.to_ascii_lowercase());
    let lower = block.to_ascii_lowercase();
    let start = lower.find(&open)?;
    let content_start = start + open.len();
    let rel_end = lower[content_start..].find(&close)?;
    Some(block[content_start..content_start + rel_end].trim())
}

fn strip_safe_prefixes(input: &str) -> String {
    let mut out = input.replace("sāfe&", "").replace("SĀFE&", "");
    // Also strip ASCII `safe&` prefix if a model dropped the macron.
    let mut cleaned = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(pos) = rest.to_ascii_lowercase().find("safe&") {
        cleaned.push_str(&rest[..pos]);
        rest = &rest[pos + 5..];
    }
    cleaned.push_str(rest);
    out = cleaned;
    out
}

fn lookup_visual_dna<'a>(
    name: &str,
    visual_dna_map: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    let needle = name.trim().trim_matches('"').trim_matches('\'').trim();
    if needle.is_empty() {
        return None;
    }
    if let Some(exact) = visual_dna_map.get(needle) {
        let t = exact.trim();
        if !t.is_empty() {
            return Some(t);
        }
    }
    let needle_lower = needle.to_lowercase();
    for (k, v) in visual_dna_map {
        if k.trim().to_lowercase() == needle_lower && !v.trim().is_empty() {
            return Some(v.trim());
        }
    }
    let mut partial_hit: Option<&str> = None;
    for (k, v) in visual_dna_map {
        let kl = k.trim().to_lowercase();
        if kl.is_empty() || v.trim().is_empty() {
            continue;
        }
        if kl.contains(&needle_lower) || needle_lower.contains(&kl) {
            if partial_hit.is_some() {
                return None;
            }
            partial_hit = Some(v.trim());
        }
    }
    partial_hit
}

fn resolve_dollar_calls_with_dna(
    input: &str,
    visual_dna_map: Option<&BTreeMap<String, String>>,
) -> String {
    // Resolve `${CharacterName}$` or V89 JSON `${"name":"CharacterName",...}$` tokens against
    // `visual_dna_map` when bound, stripping any unresolved tokens cleanly.
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("}$") {
            let body = after[..end].trim();
            if let Some(dna_map) = visual_dna_map.filter(|m| !m.is_empty()) {
                let candidate_name = if body.starts_with('{') || body.contains("\"name\"") {
                    let wrapped = if body.starts_with('{') {
                        body.to_string()
                    } else {
                        format!("{{{body}}}")
                    };
                    serde_json::from_str::<Value>(&wrapped)
                        .ok()
                        .and_then(|v| {
                            v.get("name")
                                .or_else(|| v.get("character"))
                                .and_then(Value::as_str)
                                .map(ToOwned::to_owned)
                        })
                } else {
                    Some(body.to_string())
                };
                if let Some(name) = candidate_name {
                    if let Some(dna) = lookup_visual_dna(&name, dna_map) {
                        out.push_str(dna);
                    }
                }
            }
            rest = &after[end + 2..];
        } else {
            out.push_str("${");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn normalize_prompt_punctuation(input: &str) -> String {
    let collapsed = input
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let mut parts = Vec::new();
    for seg in collapsed.split(',') {
        let t = seg.trim();
        if !t.is_empty() {
            parts.push(t);
        }
    }
    parts.join(", ")
}

fn extract_size_wxh(raw: &str) -> Option<String> {
    let cleaned = strip_safe_prefixes(raw);
    let lower = cleaned.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let w_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'x' || bytes[i] == b'*') {
                let w_str = &lower[w_start..i];
                i += 1;
                let h_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let h_str = &lower[h_start..i];
                if let (Ok(w), Ok(h)) = (w_str.parse::<u32>(), h_str.parse::<u32>()) {
                    if (256..=2048).contains(&w) && (256..=2048).contains(&h) {
                        let w8 = (w / 8) * 8;
                        let h8 = (h / 8) * 8;
                        return Some(format!("{w8}x{h8}"));
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn try_flatten_moss_layout_json(prompt_raw: &str) -> Option<(String, String)> {
    let trimmed = prompt_raw.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return None;
    }
    let val: Value = serde_json::from_str(trimmed).ok()?;
    let summary_cap = val
        .get("summary")
        .and_then(|s| s.get("caption"))
        .and_then(Value::as_str)?;
    let items = val.get("items").and_then(Value::as_array)?;
    let mut segments = vec![summary_cap.trim().to_string()];
    for item in items {
        if let Some(cap) = item.get("caption").and_then(Value::as_str) {
            let t = cap.trim();
            if !t.is_empty() {
                segments.push(t.to_string());
            }
        }
    }
    let flattened = segments
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(". ");
    Some((trimmed.to_string(), flattened))
}

/// Parse `<images>` / `<image>` blocks produced by an LLM running a `st-chatu8` preset.
pub fn parse_chatu8_images_output(
    raw_reply: &str,
    payload_tag: Option<&str>,
) -> Vec<PlannedInlineIllustration> {
    parse_chatu8_images_output_with_dna(raw_reply, payload_tag, None)
}

/// Parse `<images>` / `<image>` blocks and substitute `${CharacterName}$` / V89 JSON
/// `${"name":"...",...}$` character tokens using `visual_dna_map` before stripping unknown tokens.
pub fn parse_chatu8_images_output_with_dna(
    raw_reply: &str,
    payload_tag: Option<&str>,
    visual_dna_map: Option<&BTreeMap<String, String>>,
) -> Vec<PlannedInlineIllustration> {
    let tag = payload_tag
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("images");
    let scope = extract_tag_inner(raw_reply, tag)
        .or_else(|| extract_tag_inner(raw_reply, "images"))
        .unwrap_or(raw_reply);

    let mut results = Vec::new();
    let mut rest = scope;
    while let Some(start) = rest.to_ascii_lowercase().find("<image>") {
        let after = &rest[start + "<image>".len()..];
        let Some(end) = after.to_ascii_lowercase().find("</image>") else {
            break;
        };
        let block = &after[..end];
        rest = &after[end + "</image>".len()..];

        let raw_prompt = extract_tag_inner(block, "prompts")
            .or_else(|| extract_tag_inner(block, "prompt"))
            .unwrap_or("");
        let stripped_safe = strip_safe_prefixes(raw_prompt);
        let resolved_calls = resolve_dollar_calls_with_dna(&stripped_safe, visual_dna_map);

        let (layout_json, clean_prompt) =
            if let Some((raw_layout, flat)) = try_flatten_moss_layout_json(&resolved_calls) {
                (Some(raw_layout), flat)
            } else {
                (None, normalize_prompt_punctuation(&resolved_calls))
            };
        if clean_prompt.is_empty() {
            continue;
        }

        let anchor_text = extract_tag_inner(block, "regex")
            .map(strip_safe_prefixes)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let title = extract_tag_inner(block, "title_styled")
            .or_else(|| extract_tag_inner(block, "title"))
            .map(strip_safe_prefixes)
            .map(|s| s.trim().trim_matches('[').trim_matches(']').trim().to_string())
            .filter(|s| !s.is_empty());
        let size = extract_tag_inner(block, "size").and_then(extract_size_wxh);

        results.push(PlannedInlineIllustration {
            anchor_text,
            title,
            prompt: clean_prompt,
            size,
            layout_json,
        });
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_st_chatu8_macros_and_trigger_entries() {
        let raw = json!({
            "anima自然语言生图变量改_V89": {
                "entries": [
                    {
                        "id": "1",
                        "name": "cfg",
                        "role": "system",
                        "content": "{@setvar::生图数量::5@}{@setvar::think_tag::anima_tag_think@}{@setvar::payload_tag::images@}共 {@getvar::生图数量@} 张 {{roll 100}}",
                        "enabled": true,
                        "triggerMode": "always"
                    },
                    {
                        "id": "2",
                        "name": "trigger_hit",
                        "role": "system",
                        "content": "触发词命中：雨夜霓虹",
                        "enabled": true,
                        "triggerMode": "trigger",
                        "triggerWords": "雨夜,暴雨",
                        "andTriggerWords": ""
                    },
                    {
                        "id": "3",
                        "name": "trigger_miss",
                        "role": "system",
                        "content": "不应命中",
                        "enabled": true,
                        "triggerMode": "trigger",
                        "triggerWords": "雪山,冰川",
                        "andTriggerWords": ""
                    },
                    {
                        "id": "4",
                        "name": "body",
                        "role": "user",
                        "content": "原文：{{正文}}\n需求：{{用户需求}}\n标签：<{@getvar::payload_tag@}>",
                        "enabled": true,
                        "triggerMode": "always"
                    }
                ]
            }
        })
        .to_string();

        let (name, entries, kind) = parse_chatu8_preset_json(&raw, None).unwrap();
        assert_eq!(name, "anima自然语言生图变量改_V89");
        assert_eq!(kind, "anima3");
        let rec = Chatu8PresetRecord {
            id: "test".into(),
            name,
            preset_kind: kind,
            updated_at: Utc::now().to_rfc3339(),
            entries,
        };
        let compiled = compile_chatu8_messages(&rec, "雨夜中她推开了木门。", "", Some(3));
        assert_eq!(compiled.payload_tag, "images");
        assert_eq!(compiled.think_tag, "anima_tag_think");
        assert_eq!(compiled.active_entry_count, 3);
        assert_eq!(compiled.triggered_entry_count, 1);
        assert!(compiled.messages[0]["content"].as_str().unwrap().contains("共 3 张"));
        assert!(!compiled.messages[0]["content"].as_str().unwrap().contains("{{roll"));
        assert!(compiled.messages[2]["content"]
            .as_str()
            .unwrap()
            .contains("雨夜中她推开了木门。"));
    }

    #[test]
    fn parses_v89_safe_prefixed_xml_and_moss_layout_json() {
        let reply = r#"
<anima_tag_think>
图1规划...
</anima_tag_think>
<images>
<image>
<regex>她轻声笑道，指尖拂过窗棂上的霜花。</regex>
<title_styled>[Frost on the Windowpane]</title_styled>
<size>832x1216</size>
<prompts>sāfe&sfw, sāfe&1girl, sāfe&solo, sāfe&upper body, fern standing by the frosted window reaching out with her right hand. fern (sousou no frieren), ${"name":"fern","angle":"from front","upperBody":"sfw","lowerBody":"sfw"}$, purple hair, gentle smile, wooden room, winter morning</prompts>
</image>
<image>
<regex>两人并肩立在石桥中央。</regex>
<title_styled>[Stone Bridge Together]</title_styled>
<size>1216x832</size>
<prompts>{"summary":{"canvas":"single","caption":"1girl, 1boy, medium shot, stone bridge at dusk"},"items":[{"label":"character","caption":"elaina wearing a dark witch hat smiling softly","bbox":[-200,-300,200,0]}],"bbox_coord_space":"abs_centralized","bbox_format":"yxyx"}</prompts>
</image>
</images>
"#;
        let items = parse_chatu8_images_output(reply, Some("images"));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].anchor_text, "她轻声笑道，指尖拂过窗棂上的霜花。");
        assert_eq!(items[0].title.as_deref(), Some("Frost on the Windowpane"));
        assert_eq!(items[0].size.as_deref(), Some("832x1216"));
        assert!(!items[0].prompt.contains("sāfe&"));
        assert!(!items[0].prompt.contains("${"));
        assert!(items[0].prompt.starts_with("sfw, 1girl, solo, upper body"));

        assert_eq!(items[1].size.as_deref(), Some("1216x832"));
        assert!(items[1].layout_json.is_some());
        assert!(items[1].prompt.contains("stone bridge at dusk"));
        assert!(items[1].prompt.contains("elaina wearing a dark witch hat"));
    }

    #[test]
    fn extract_tag_inner_does_not_panic_on_unicode_length_changing_case() {
        // Turkish capital dotted I (`İ`, U+0130, 2 UTF-8 bytes) expands to 3 UTF-8 bytes
        // under `str::to_lowercase()`, which previously caused byte-offset slice panics.
        let reply = "İstanbul İİİ prefix\n<IMAGES>\n<IMAGE>\n<REGEX>İstanbul 广场的黄昏</REGEX>\n<PROMPTS>1girl, İstanbul sunset, anime style</PROMPTS>\n</IMAGE>\n</IMAGES>";
        let items = parse_chatu8_images_output(reply, Some("images"));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].anchor_text, "İstanbul 广场的黄昏");
        assert_eq!(items[0].prompt, "1girl, İstanbul sunset, anime style");
    }

    #[test]
    fn substitutes_character_visual_dna_tokens_and_injects_continuity_context() {
        let raw = json!({
            "v89_dna": {
                "entries": [
                    {
                        "id": "1",
                        "name": "roster",
                        "role": "system",
                        "content": "可用角色：\n{{角色启用列表}}",
                        "enabled": true,
                        "triggerMode": "always"
                    },
                    {
                        "id": "2",
                        "name": "body",
                        "role": "user",
                        "content": "原文：{{正文}}",
                        "enabled": true,
                        "triggerMode": "always"
                    }
                ]
            }
        })
        .to_string();
        let (name, entries, kind) = parse_chatu8_preset_json(&raw, None).unwrap();
        let rec = Chatu8PresetRecord {
            id: "test_dna".into(),
            name,
            preset_kind: kind,
            updated_at: Utc::now().to_rfc3339(),
            entries,
        };
        let mut dna = BTreeMap::new();
        dna.insert(
            "Fern".into(),
            "long purple hair, purple eyes, petite build".into(),
        );
        dna.insert(
            "伊蕾娜".into(),
            "long ashen silver hair, violet eyes, slender figure".into(),
        );

        let compiled = compile_chatu8_messages_with_context(
            &rec,
            "雨夜中伊蕾娜换上了黑色斗篷。",
            "",
            Some(2),
            Some("### Visual Continuity Context\nCurrent outfit: wet black cloak"),
            Some(&dna),
        );
        assert_eq!(compiled.messages.len(), 3);
        assert!(compiled.messages[0]["content"]
            .as_str()
            .unwrap()
            .contains("long ashen silver hair"));
        assert!(compiled.messages[1]["content"]
            .as_str()
            .unwrap()
            .contains("Current outfit: wet black cloak"));
        assert!(compiled.messages[2]["content"]
            .as_str()
            .unwrap()
            .contains("雨夜中伊蕾娜换上了黑色斗篷"));

        let reply = r#"<images>
<image>
<regex>雨夜中伊蕾娜换上了黑色斗篷。</regex>
<prompts>sfw, 1girl, ${伊蕾娜}$, ${"name":"fern","angle":"from front"}$, ${UnknownChar}$, wet black cloak, rain</prompts>
</image>
</images>"#;
        let items = parse_chatu8_images_output_with_dna(reply, Some("images"), Some(&dna));
        assert_eq!(items.len(), 1);
        assert!(items[0].prompt.contains("long ashen silver hair, violet eyes"));
        assert!(items[0].prompt.contains("long purple hair, purple eyes"));
        assert!(!items[0].prompt.contains("${"));
        assert!(!items[0].prompt.contains("UnknownChar"));
    }
}
