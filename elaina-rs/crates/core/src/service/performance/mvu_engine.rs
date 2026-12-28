//! MVU (MagVarUpdate) Structured Variable Engine for SillyTavern CCv2/v3 cards.
//!
//! Handles:
//! - Extracting initial `stat_data` JSON/YAML trees from `[initvar]` / `[InitVar]`
//!   lorebook entries (including disabled entries).
//! - Parsing and applying LLM `<UpdateVariable>` / `<updatevariable>` / `<JSONPatch>`
//!   mutations supporting both RFC 6902 JSON Patch arrays and `_.set`/`_.add`/`_.assign`/
//!   `_.insert`/`_.remove` MVU helper statements.
//! - Formatting `stat_data` for `{{format_message_variable::stat_data}}` prompts and
//!   resolving dot/slash paths for `{{get_message_variable::...}}` and EJS `getvar(...)`.
//! - Stripping raw MVU update tags & placeholder markers from narrative display prose.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value};

use crate::domain::stage::LorebookEntry;

#[derive(Debug, Clone, Default)]
pub struct MvuUpdateResult {
    pub updated_stat_data: Value,
    pub changed_paths: Vec<String>,
    pub applied_ops: usize,
    pub cleaned_prose: String,
}

/// Extract initial `stat_data` tree from card lorebook `[initvar]` / `[InitVar]` entries
/// (scanning both enabled and disabled entries, as SillyTavern cards normally disable `[initvar]`).
pub fn extract_init_stat_data(lorebook: &[LorebookEntry]) -> Option<Value> {
    for entry in lorebook {
        let name_lower = entry.name.to_ascii_lowercase();
        if !name_lower.contains("[initvar]") && !name_lower.contains("initvar") {
            continue;
        }
        if let Some(val) = parse_initvar_content(&entry.content) {
            return Some(unwrap_stat_data_root(val));
        }
    }
    None
}

fn expand_stat_macro_str(s: &str, char_name: &str, user_name: &str) -> Option<String> {
    if !s.contains("{{") && !s.contains('<') {
        return None;
    }
    static USER_MACRO_RE: OnceLock<Regex> = OnceLock::new();
    static CHAR_MACRO_RE: OnceLock<Regex> = OnceLock::new();

    let mut current: Option<String> = None;
    if !user_name.is_empty() {
        let re = USER_MACRO_RE.get_or_init(|| {
            Regex::new(r"(?i)\{\{user\}\}|<user>").expect("valid user macro regex")
        });
        let src = current.as_deref().unwrap_or(s);
        if re.is_match(src) {
            current = Some(re.replace_all(src, regex::NoExpand(user_name)).into_owned());
        }
    }
    if !char_name.is_empty() {
        let re = CHAR_MACRO_RE.get_or_init(|| {
            Regex::new(r"(?i)\{\{char\}\}|<char>").expect("valid char macro regex")
        });
        let src = current.as_deref().unwrap_or(s);
        if re.is_match(src) {
            current = Some(re.replace_all(src, regex::NoExpand(char_name)).into_owned());
        }
    }
    current
}

/// Recursively expand case-insensitive `{{user}}` / `<user>` and `{{char}}` / `<char>` macros
/// inside `Value::String` leaves and `Value::Object` keys of an MVU `stat_data` JSON tree.
///
/// Zero-allocation fast-path on strings containing neither `{{` nor `<`, and no-op when both
/// `char_name` and `user_name` are blank.
pub fn expand_stat_data_macros(val: &mut Value, char_name: &str, user_name: &str) {
    let char_trimmed = char_name.trim();
    let user_trimmed = user_name.trim();
    if char_trimmed.is_empty() && user_trimmed.is_empty() {
        return;
    }
    match val {
        Value::String(s) => {
            if let Some(expanded) = expand_stat_macro_str(s, char_trimmed, user_trimmed) {
                *s = expanded;
            }
        }
        Value::Array(arr) => {
            for item in arr {
                expand_stat_data_macros(item, char_trimmed, user_trimmed);
            }
        }
        Value::Object(map) => {
            let needs_key_rewrite = map
                .keys()
                .any(|k| expand_stat_macro_str(k, char_trimmed, user_trimmed).is_some());
            if needs_key_rewrite {
                let old_map = std::mem::take(map);
                for (k, mut v) in old_map {
                    expand_stat_data_macros(&mut v, char_trimmed, user_trimmed);
                    let next_key =
                        expand_stat_macro_str(&k, char_trimmed, user_trimmed).unwrap_or(k);
                    map.insert(next_key, v);
                }
            } else {
                for v in map.values_mut() {
                    expand_stat_data_macros(v, char_trimmed, user_trimmed);
                }
            }
        }
        _ => {}
    }
}

/// Extract initial `stat_data` from `[InitVar]` lorebook entries and expand `{{user}}`/`<user>`
/// and `{{char}}`/`<char>` macros using the active card and user persona names.
pub fn extract_init_stat_data_with_macros(
    lorebook: &[LorebookEntry],
    char_name: &str,
    user_name: &str,
) -> Option<Value> {
    let mut val = extract_init_stat_data(lorebook)?;
    expand_stat_data_macros(&mut val, char_name, user_name);
    Some(val)
}

fn unwrap_stat_data_root(val: Value) -> Value {
    if let Value::Object(mut map) = val {
        if map.len() == 1 {
            if let Some(inner) = map.remove("stat_data") {
                if inner.is_object() {
                    return inner;
                }
                map.insert("stat_data".to_string(), inner);
            }
        }
        Value::Object(map)
    } else {
        val
    }
}

pub fn parse_initvar_content(raw: &str) -> Option<Value> {
    let mut text = raw.trim().to_string();
    if text.is_empty() {
        return None;
    }

    // Strip optional <initvar>...</initvar> wrapper
    static INITVAR_TAG_RE: OnceLock<Regex> = OnceLock::new();
    let tag_re = INITVAR_TAG_RE.get_or_init(|| {
        Regex::new(r"(?is)<initvar(?:\s[^>]*)?>([\s\S]*?)</initvar>").expect("valid initvar regex")
    });
    if let Some(caps) = tag_re.captures(&text) {
        if let Some(inner) = caps.get(1) {
            text = inner.as_str().trim().to_string();
        }
    }

    // Strip optional markdown code fences (```json / ```yaml / ```)
    static FENCE_RE: OnceLock<Regex> = OnceLock::new();
    let fence_re = FENCE_RE.get_or_init(|| {
        Regex::new(r"(?is)```[a-zA-Z0-9_-]*[ \t]*\r?\n([\s\S]*?)```").expect("valid fence regex")
    });
    if let Some(caps) = fence_re.captures(&text) {
        if let Some(inner) = caps.get(1) {
            text = inner.as_str().trim().to_string();
        }
    }

    // 1. Try direct JSON first
    if text.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            if val.is_object() {
                return Some(val);
            }
        }
    }

    // 2. Try YAML directly
    if let Ok(val) = serde_yaml::from_str::<Value>(&text) {
        if val.is_object() {
            return Some(val);
        }
    }

    // 3. Normalize full-width Chinese colons `：` in YAML key positions and retry
    let normalized = normalize_chinese_yaml_colons(&text);
    if let Ok(val) = serde_yaml::from_str::<Value>(&normalized) {
        if val.is_object() {
            return Some(val);
        }
    }

    None
}

fn normalize_chinese_yaml_colons(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for line in input.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let indent_len = line.len() - trimmed.len();
        let indent = &line[..indent_len];
        if let Some(cn_pos) = trimmed.find('：') {
            let before = &trimmed[..cn_pos];
            if !before.contains(':') && !before.contains('"') && !before.contains('\'') {
                let after = trimmed[cn_pos + '：'.len_utf8()..].trim_start();
                out.push_str(indent);
                out.push_str(before.trim_end());
                out.push(':');
                if !after.is_empty() {
                    out.push(' ');
                    out.push_str(after);
                }
                out.push('\n');
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Remove internal MVU `$meta`/`$schema` keys recursively before formatting for prompt or UI.
pub fn sanitize_stat_data_for_view(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut clean = Map::new();
            for (k, v) in map {
                if k == "$meta" || k == "$schema" || k == "__meta" || k.starts_with("$__") {
                    continue;
                }
                clean.insert(k.clone(), sanitize_stat_data_for_view(v));
            }
            Value::Object(clean)
        }
        Value::Array(arr) => {
            // MVU often stores `[value, "description comment"]` 2-element tuples where index 0
            // is the real value and index 1 is a documentation string. Preserve arrays verbatim
            // in raw `stat_data`, and keep them readable in YAML view.
            Value::Array(arr.iter().map(sanitize_stat_data_for_view).collect())
        }
        other => other.clone(),
    }
}

/// Format `stat_data` cleanly as YAML for `{{format_message_variable::stat_data}}`.
pub fn format_stat_data_for_prompt(stat_data: &Value) -> String {
    let clean = sanitize_stat_data_for_view(stat_data);
    if clean.as_object().is_some_and(|m| m.is_empty()) || clean.is_null() {
        return String::new();
    }
    serde_yaml::to_string(&clean)
        .unwrap_or_else(|_| serde_json::to_string_pretty(&clean).unwrap_or_default())
        .trim()
        .to_string()
}

/// Look up a nested value in `stat_data` using dot (`a.b.c`), slash (`/a/b/c`), or bracket
/// (`a["b"][0]`) paths. Automatically strips optional leading `stat_data.` prefix.
pub fn get_stat_data_path<'a>(stat_data: &'a Value, raw_path: &str) -> Option<&'a Value> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed == "stat_data" {
        return Some(stat_data);
    }
    let segments = split_mvu_path(trimmed);
    if segments.is_empty() {
        return Some(stat_data);
    }

    let mut cur = stat_data;
    for seg in segments {
        match cur {
            Value::Object(map) => {
                cur = map.get(&seg)?;
            }
            Value::Array(arr) => {
                let idx: usize = seg.parse().ok()?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

/// Mutate a nested value in `stat_data` via dot/slash path, auto-creating missing objects/arrays.
pub fn set_stat_data_path(stat_data: &mut Value, raw_path: &str, new_val: Value) -> bool {
    set_stat_data_path_inner(stat_data, raw_path, new_val, false)
}

/// Insert a nested value in `stat_data` following RFC 6902 `add` / `insert` semantics:
/// on array indices `< arr.len()`, inserts at `idx` (`arr.insert`) rather than overwriting.
pub fn insert_stat_data_path(stat_data: &mut Value, raw_path: &str, new_val: Value) -> bool {
    set_stat_data_path_inner(stat_data, raw_path, new_val, true)
}

fn set_stat_data_path_inner(
    stat_data: &mut Value,
    raw_path: &str,
    new_val: Value,
    insert_mode: bool,
) -> bool {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed == "stat_data" {
        if new_val.is_object() {
            *stat_data = new_val;
            return true;
        }
        return false;
    }
    let segments = split_mvu_path(trimmed);
    set_stat_data_segments(stat_data, &segments, new_val, insert_mode)
}

fn set_stat_data_segments(
    stat_data: &mut Value,
    segments: &[String],
    new_val: Value,
    insert_mode: bool,
) -> bool {
    if segments.is_empty() {
        return false;
    }
    if !stat_data.is_object() {
        *stat_data = Value::Object(Map::new());
    }
    let mut cur = stat_data;
    for i in 0..segments.len() - 1 {
        let seg = &segments[i];
        let next_seg = &segments[i + 1];
        let next_looks_array = next_seg == "-" || next_seg.parse::<usize>().is_ok();
        let make_container = || {
            if next_looks_array {
                Value::Array(Vec::new())
            } else {
                Value::Object(Map::new())
            }
        };
        match cur {
            Value::Object(map) => {
                cur = map.entry(seg.clone()).or_insert_with(make_container);
                if !cur.is_object() && !cur.is_array() {
                    *cur = make_container();
                }
            }
            Value::Array(arr) => {
                let Ok(idx) = seg.parse::<usize>() else {
                    return false;
                };
                if idx >= arr.len() {
                    return false;
                }
                if !arr[idx].is_object() && !arr[idx].is_array() {
                    arr[idx] = make_container();
                }
                cur = &mut arr[idx];
            }
            _ => return false,
        }
    }
    let last = &segments[segments.len() - 1];
    match cur {
        Value::Object(map) => {
            // Preserve MVU `[value, "comment"]` tuple convention when updating a tuple leaf
            if let Some(Value::Array(existing_arr)) = map.get_mut(last) {
                if existing_arr.len() == 2
                    && existing_arr[1].is_string()
                    && !new_val.is_array()
                    && !existing_arr[0].is_object()
                {
                    existing_arr[0] = new_val;
                    return true;
                }
            }
            map.insert(last.clone(), new_val);
            true
        }
        Value::Array(arr) => {
            if last == "-" {
                arr.push(new_val);
                true
            } else if let Ok(idx) = last.parse::<usize>() {
                if idx < arr.len() {
                    if insert_mode {
                        arr.insert(idx, new_val);
                    } else {
                        arr[idx] = new_val;
                    }
                    true
                } else if idx == arr.len() {
                    arr.push(new_val);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        _ => false,
    }
}

/// Split an MVU variable path into segments.
/// Paths starting with `/` or `stat_data/` are parsed strictly as RFC 6901 JSON Pointers
/// (`/` delimiter + `~1`->`/` and `~0`->`~` ONLY; dots `.` inside keys like `/NPC/Dr. Smith/HP`
/// or `/物品/v1.2` are preserved intact).
fn split_mvu_path(raw_path: &str) -> Vec<String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed == "stat_data" {
        return Vec::new();
    }
    if let Some(ptr) = trimmed
        .strip_prefix("stat_data/")
        .or_else(|| trimmed.strip_prefix('/'))
    {
        return ptr
            .split('/')
            .filter(|s| !s.is_empty())
            .map(|s| s.replace("~1", "/").replace("~0", "~"))
            .collect();
    }
    let normalized = trimmed.strip_prefix("stat_data.").unwrap_or(trimmed);
    split_variable_path(normalized)
}

fn split_variable_path(path: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut chars = path.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '.' | '/' => {
                if !current.is_empty() {
                    segments.push(current.replace("~1", "/").replace("~0", "~"));
                    current.clear();
                }
            }
            '[' => {
                if !current.is_empty() {
                    segments.push(std::mem::take(&mut current));
                }
                let mut bracket = String::new();
                for inner in chars.by_ref() {
                    if inner == ']' {
                        break;
                    }
                    bracket.push(inner);
                }
                let cleaned = bracket
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();
                if !cleaned.is_empty() {
                    segments.push(cleaned);
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        segments.push(current.replace("~1", "/").replace("~0", "~"));
    }
    segments
}

/// Match opening tags like `<UpdateVariable>`, `<update_variable>`, `<GlobalUpdateVariable_nsfw_body>`,
/// `<JSONPatch>`, `<GVUJSONPatch>`, or `<CustomUpdateVariable attr="1">` (case-insensitive).
fn update_variable_open_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)<([A-Za-z0-9_-]*(?:UpdateVariable|update_variable)[A-Za-z0-9_-]*)(?:\s[^>]*)?>",
        )
        .expect("valid update variable open regex")
    })
}

fn json_patch_open_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)<([A-Za-z0-9_-]*JSONPatch[A-Za-z0-9_-]*)(?:\s[^>]*)?>")
            .expect("valid jsonpatch open regex")
    })
}

fn find_paired_blocks_by_open_re(text: &str, re: &Regex) -> Vec<(usize, usize, usize, usize)> {
    let mut blocks = Vec::new();
    let mut cursor = 0usize;
    while cursor < text.len() {
        let Some(caps) = re.captures(&text[cursor..]) else {
            break;
        };
        let Some(whole) = caps.get(0) else {
            break;
        };
        let Some(tag_match) = caps.get(1) else {
            break;
        };
        let block_start = cursor + whole.start();
        let body_start = cursor + whole.end();
        if let Some((body_end, block_end)) =
            find_matching_close_tag(text, body_start, tag_match.as_str())
        {
            blocks.push((block_start, block_end, body_start, body_end));
            cursor = block_end;
        } else {
            cursor = body_start;
        }
    }
    blocks
}

fn find_matching_close_tag(text: &str, search_from: usize, tag_name: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let tag_bytes = tag_name.as_bytes();
    let mut pos = search_from;
    while pos + 2 + tag_bytes.len() < bytes.len() {
        let rel = text[pos..].find("</")?;
        let open_close = pos + rel;
        let name_start = open_close + 2;
        let name_end = name_start + tag_bytes.len();
        if name_end <= bytes.len() && bytes[name_start..name_end].eq_ignore_ascii_case(tag_bytes) {
            let mut cursor = name_end;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'>' {
                return Some((open_close, cursor + 1));
            }
        }
        pos = open_close + 2;
    }
    None
}

/// Returns `(block_start, block_end, body_start, body_end)` for every closed
/// `<*UpdateVariable*>...</*UpdateVariable*>` / `<*update_variable*>...</*update_variable*>` block.
fn find_paired_update_variable_blocks(text: &str) -> Vec<(usize, usize, usize, usize)> {
    find_paired_blocks_by_open_re(text, update_variable_open_re())
}

/// Returns `(block_start, block_end, body_start, body_end)` for every closed
/// `<*JSONPatch*>...</*JSONPatch*>` block (including `<JSONPatch>` and `<GVUJSONPatch>`).
fn find_paired_json_patch_blocks(text: &str) -> Vec<(usize, usize, usize, usize)> {
    find_paired_blocks_by_open_re(text, json_patch_open_re())
}

/// Returns `true` when `raw` contains any MVU mutation block (`<*UpdateVariable*>`,
/// `<*update_variable*>`, or `<*JSONPatch*>`).
pub fn has_mvu_update_block(raw: &str) -> bool {
    if !raw.contains('<') {
        return false;
    }
    update_variable_open_re().is_match(raw) || json_patch_open_re().is_match(raw)
}

/// If `text` contains an unclosed `<*UpdateVariable*>` / `<*update_variable*>` / `<*JSONPatch*>`
/// opening tag (outside any already-closed paired MVU blocks), return the byte offset of the
/// earliest such unclosed opening tag so a `continue` turn can splice and evaluate the split block.
pub fn find_unclosed_mvu_open_start(text: &str) -> Option<usize> {
    if !text.contains('<') {
        return None;
    }
    let paired_uv = find_paired_update_variable_blocks(text);
    let inside_paired_uv = |pos: usize| {
        paired_uv
            .iter()
            .any(|&(start, end, _, _)| pos >= start && pos < end)
    };

    let mut cursor = 0usize;
    while cursor < text.len() {
        let Some(caps) = update_variable_open_re().captures(&text[cursor..]) else {
            break;
        };
        let Some(whole) = caps.get(0) else { break };
        let Some(tag_match) = caps.get(1) else { break };
        let block_start = cursor + whole.start();
        let body_start = cursor + whole.end();
        if inside_paired_uv(block_start) {
            cursor = body_start;
            continue;
        }
        if let Some((_, block_end)) = find_matching_close_tag(text, body_start, tag_match.as_str())
        {
            cursor = block_end;
        } else {
            return Some(block_start);
        }
    }

    let paired_jp = find_paired_json_patch_blocks(text);
    let inside_paired_jp = |pos: usize| {
        paired_jp
            .iter()
            .any(|&(start, end, _, _)| pos >= start && pos < end)
    };
    let mut jp_cursor = 0usize;
    while jp_cursor < text.len() {
        let Some(caps) = json_patch_open_re().captures(&text[jp_cursor..]) else {
            break;
        };
        let Some(whole) = caps.get(0) else { break };
        let Some(tag_match) = caps.get(1) else { break };
        let block_start = jp_cursor + whole.start();
        let body_start = jp_cursor + whole.end();
        if inside_paired_uv(block_start) || inside_paired_jp(block_start) {
            jp_cursor = body_start;
            continue;
        }
        if let Some((_, block_end)) = find_matching_close_tag(text, body_start, tag_match.as_str())
        {
            jp_cursor = block_end;
        } else {
            return Some(block_start);
        }
    }

    None
}

/// Parse `<UpdateVariable>` / `<updatevariable>` / `<GlobalUpdateVariable_*>` / `<*JSONPatch*>`
/// blocks from raw LLM output, apply all JSON Patch & `_.set`/`_.add`/`_.assign`/`_.insert`/
/// `_.remove` operations onto `base_stat_data`, and return the updated tree plus prose stripped
/// of MVU control tags.
pub fn extract_and_apply_mvu_updates(raw_output: &str, base_stat_data: &Value) -> MvuUpdateResult {
    let mut updated = if base_stat_data.is_object() {
        base_stat_data.clone()
    } else {
        Value::Object(Map::new())
    };
    let mut changed_paths = Vec::new();
    let mut applied_ops = 0usize;

    let paired_blocks = find_paired_update_variable_blocks(raw_output);
    for &(_, _, body_start, body_end) in &paired_blocks {
        apply_mvu_block_body(
            &raw_output[body_start..body_end],
            &mut updated,
            &mut changed_paths,
            &mut applied_ops,
        );
    }

    // Also parse standalone `<*JSONPatch*>...</*JSONPatch*>` blocks outside any paired UpdateVariable block.
    for (block_start, block_end, body_start, body_end) in find_paired_json_patch_blocks(raw_output) {
        let inside_update_block = paired_blocks
            .iter()
            .any(|&(start, end, _, _)| block_start >= start && block_end <= end);
        if inside_update_block {
            continue;
        }
        apply_mvu_block_body(
            &raw_output[body_start..body_end],
            &mut updated,
            &mut changed_paths,
            &mut applied_ops,
        );
    }

    let cleaned_prose = strip_mvu_tags_for_display_and_history(raw_output);
    MvuUpdateResult {
        updated_stat_data: updated,
        changed_paths,
        applied_ops,
        cleaned_prose,
    }
}

fn apply_mvu_block_body(
    body: &str,
    stat_data: &mut Value,
    changed_paths: &mut Vec<String>,
    applied_ops: &mut usize,
) {
    // 1. Extract any JSON Patch arrays (`[{ "op": ..., "path": ... }]`) inside `<JSONPatch>` or ```json or raw body
    let mut json_candidates: Vec<String> = Vec::new();

    for (_, _, body_start, body_end) in find_paired_json_patch_blocks(body) {
        json_candidates.push(body[body_start..body_end].trim().to_string());
    }

    // Only scan markdown code fences when no `<*JSONPatch*>` tag was present so a fenced
    // `<JSONPatch>\n```json\n[...]\n```\n</JSONPatch>` never executes twice.
    if json_candidates.is_empty() {
        static FENCE_JSON_RE: OnceLock<Regex> = OnceLock::new();
        let fence_re = FENCE_JSON_RE.get_or_init(|| {
            Regex::new(r"(?is)```(?:json|jsonpatch)?[ \t]*\r?\n([\s\S]*?)```")
                .expect("valid fence json regex")
        });
        for caps in fence_re.captures_iter(body) {
            if let Some(m) = caps.get(1) {
                json_candidates.push(m.as_str().trim().to_string());
            }
        }
    }

    if json_candidates.is_empty() {
        apply_json_patch_arrays_in_text(body, stat_data, changed_paths, applied_ops);
    } else {
        for candidate in &json_candidates {
            apply_json_patch_arrays_in_text(candidate, stat_data, changed_paths, applied_ops);
        }
    }

    // 2. Also parse JS-style MVU commands using balanced-paren scanning (supports multi-line
    // `_.assign(...)` / `_.set(...)`, values containing `;`, and `_.unset(...)`).
    for (method, args_raw) in extract_mvu_helper_calls(body) {
        if let Some(path) = apply_mvu_helper_call(stat_data, method, args_raw) {
            changed_paths.push(path);
            *applied_ops += 1;
        }
    }
}

/// Scan `text` for valid RFC 6902 JSON Patch arrays starting with `[` followed by optional
/// whitespace and `{`, using `serde_json::Deserializer::from_str` so bracketed commentary
/// like `<Analysis>[检查状态]</Analysis>` before or after `[{"op":...}]` never drops updates.
fn apply_json_patch_arrays_in_text(
    text: &str,
    stat_data: &mut Value,
    changed_paths: &mut Vec<String>,
    applied_ops: &mut usize,
) {
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(rel) = text[pos..].find('[') else {
            break;
        };
        let arr_start = pos + rel;
        let mut look = arr_start + 1;
        while look < bytes.len() && bytes[look].is_ascii_whitespace() {
            look += 1;
        }
        if look < bytes.len() && bytes[look] == b'{' {
            let mut stream =
                serde_json::Deserializer::from_str(&text[arr_start..]).into_iter::<Value>();
            if let Some(Ok(Value::Array(ops))) = stream.next() {
                for op_val in ops {
                    if let Some(path) = apply_single_json_patch_op(stat_data, &op_val) {
                        changed_paths.push(path);
                        *applied_ops += 1;
                    }
                }
                pos = arr_start + stream.byte_offset().max(1);
                continue;
            }
        }
        pos = arr_start + 1;
    }
}

/// Extract balanced `_.(set|add|assign|insert|remove|unset)(...)` calls across single or
/// multiple lines without terminating prematurely on `;` or `\n` inside nested literals/strings.
fn extract_mvu_helper_calls(body: &str) -> Vec<(&str, &str)> {
    static CALL_HEAD_RE: OnceLock<Regex> = OnceLock::new();
    let head_re = CALL_HEAD_RE.get_or_init(|| {
        Regex::new(r"_\.(set|add|assign|insert|remove|unset)\s*\(")
            .expect("valid mvu helper head regex")
    });
    let mut calls = Vec::new();
    let mut cursor = 0usize;
    let bytes = body.as_bytes();

    while cursor < body.len() {
        let Some(caps) = head_re.captures(&body[cursor..]) else {
            break;
        };
        let Some(whole) = caps.get(0) else { break };
        let Some(method_match) = caps.get(1) else { break };
        let method = &body[cursor + method_match.start()..cursor + method_match.end()];
        let args_start = cursor + whole.end();

        let mut i = args_start;
        let mut depth = 1i32;
        let mut quote: Option<u8> = None;
        let mut escaped = false;
        let mut close_idx: Option<usize> = None;

        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = quote {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == q {
                    quote = None;
                }
                i += 1;
                continue;
            }
            // Skip line comments `// ... \n` outside strings
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            // Skip block comments `/* ... */` outside strings
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                continue;
            }
            match b {
                b'\'' | b'"' | b'`' => quote = Some(b),
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        close_idx = Some(i);
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }

        if let Some(end) = close_idx {
            calls.push((method, &body[args_start..end]));
            cursor = end + 1;
        } else {
            cursor = args_start;
        }
    }

    calls
}

fn json_value_to_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Array(arr) => arr.first().and_then(json_value_to_f64),
        Value::String(s) => s.trim().trim_start_matches('+').parse::<f64>().ok(),
        _ => None,
    }
}

fn apply_single_json_patch_op(stat_data: &mut Value, op_val: &Value) -> Option<String> {
    let op = op_val.get("op")?.as_str()?.trim().to_ascii_lowercase();
    let raw_path = op_val.get("path")?.as_str()?.trim();
    if raw_path.is_empty() {
        return None;
    }
    match op.as_str() {
        "replace" => {
            let val = op_val.get("value")?.clone();
            if set_stat_data_path(stat_data, raw_path, val) {
                Some(raw_path.to_string())
            } else {
                None
            }
        }
        "add" | "insert" => {
            let val = op_val.get("value")?.clone();
            if insert_stat_data_path(stat_data, raw_path, val) {
                Some(raw_path.to_string())
            } else {
                None
            }
        }
        "delta" => {
            let delta = json_value_to_f64(op_val.get("value")?)?;
            let current = get_stat_data_path(stat_data, raw_path)
                .and_then(json_value_to_f64)
                .unwrap_or(0.0);
            let next = current + delta;
            let next_val = if next.fract().abs() < 1e-9 {
                Value::from(next.round() as i64)
            } else {
                Value::from(next)
            };
            if set_stat_data_path(stat_data, raw_path, next_val) {
                Some(raw_path.to_string())
            } else {
                None
            }
        }
        "remove" => {
            if remove_stat_data_path(stat_data, raw_path) {
                Some(raw_path.to_string())
            } else {
                None
            }
        }
        "copy" | "move" => {
            let from = op_val.get("from")?.as_str()?.trim();
            let copied = get_stat_data_path(stat_data, from)?.clone();
            if op == "move" {
                let _ = remove_stat_data_path(stat_data, from);
            }
            if insert_stat_data_path(stat_data, raw_path, copied) {
                Some(raw_path.to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn remove_stat_data_path(stat_data: &mut Value, raw_path: &str) -> bool {
    let segments = split_mvu_path(raw_path);
    remove_stat_data_segments(stat_data, &segments)
}

fn remove_stat_data_segments(stat_data: &mut Value, segments: &[String]) -> bool {
    if segments.is_empty() {
        return false;
    }
    let mut cur = stat_data;
    for seg in &segments[..segments.len() - 1] {
        match cur {
            Value::Object(map) => {
                let Some(next) = map.get_mut(seg) else {
                    return false;
                };
                cur = next;
            }
            Value::Array(arr) => {
                let Ok(idx) = seg.parse::<usize>() else {
                    return false;
                };
                let Some(next) = arr.get_mut(idx) else {
                    return false;
                };
                cur = next;
            }
            _ => return false,
        }
    }
    let last = &segments[segments.len() - 1];
    match cur {
        Value::Object(map) => map.remove(last).is_some(),
        Value::Array(arr) => {
            if let Ok(idx) = last.parse::<usize>() {
                if idx < arr.len() {
                    arr.remove(idx);
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

fn apply_mvu_helper_call(stat_data: &mut Value, method: &str, args_raw: &str) -> Option<String> {
    let args = split_top_level_args(args_raw);
    if args.is_empty() {
        return None;
    }
    let path = parse_js_literal(&args[0])
        .and_then(|v| v.as_str().map(ToOwned::to_owned))?;

    match method {
        "set" => {
            // Supports both `_.set('path', newVal)` and `_.set('path', oldVal, newVal)`
            let val_arg = if args.len() >= 3 { &args[2] } else { args.get(1)? };
            let val = parse_js_literal(val_arg)?;
            set_stat_data_path(stat_data, &path, val).then_some(path)
        }
        "add" => {
            let delta = parse_js_literal(args.get(1)?)?.as_f64()?;
            let current = get_stat_data_path(stat_data, &path)
                .and_then(|v| match v {
                    Value::Number(n) => n.as_f64(),
                    Value::Array(arr) => arr.first().and_then(Value::as_f64),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                })
                .unwrap_or(0.0);
            let next = current + delta;
            let next_val = if (next.fract()).abs() < 1e-9 {
                Value::from(next.round() as i64)
            } else {
                Value::from(next)
            };
            set_stat_data_path(stat_data, &path, next_val).then_some(path)
        }
        "assign" => {
            let arg1 = parse_js_literal(args.get(1)?)?;
            // Canonical 3-arg MVU form: `_.assign(path, key, val)`
            if args.len() >= 3 {
                let key_opt = match &arg1 {
                    Value::String(k) if !k.is_empty() => Some(k.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                };
                if let Some(key) = key_opt {
                    let val = parse_js_literal(&args[2])?;
                    let mut segs = split_mvu_path(&path);
                    segs.push(key.clone());
                    return set_stat_data_segments(stat_data, &segs, val, false).then(|| {
                        if path.is_empty() {
                            key
                        } else {
                            format!("{path}.{key}")
                        }
                    });
                }
            }
            if let Value::Object(patch_map) = arg1 {
                let base_segs = split_mvu_path(&path);
                let mut touched = false;
                for (k, v) in patch_map {
                    let mut segs = base_segs.clone();
                    segs.push(k);
                    if set_stat_data_segments(stat_data, &segs, v, false) {
                        touched = true;
                    }
                }
                touched.then_some(path)
            } else {
                None
            }
        }
        "insert" => {
            let item = parse_js_literal(args.get(1)?)?;
            let mut segs = split_mvu_path(&path);
            segs.push("-".to_string());
            set_stat_data_segments(stat_data, &segs, item, true).then_some(path)
        }
        "remove" | "unset" => {
            if let Some(target_raw) = args.get(1) {
                if let Some(target_key) = parse_js_literal(target_raw)
                    .and_then(|v| v.as_str().map(ToOwned::to_owned))
                {
                    let mut segs = split_mvu_path(&path);
                    segs.push(target_key.clone());
                    if remove_stat_data_segments(stat_data, &segs) {
                        return Some(format!("{path}.{target_key}"));
                    }
                }
            }
            remove_stat_data_path(stat_data, &path).then_some(path)
        }
        _ => None,
    }
}

fn split_top_level_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for ch in raw.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            cur.push(ch);
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' | '`' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                args.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        args.push(tail.to_string());
    }
    args
}

fn strip_js_line_comments_outside_quotes(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut seg_start = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == q {
                quote = None;
            } else if b == b'\n' && q != b'`' {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'\'' || b == b'"' || b == b'`' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            let before = raw[seg_start..i].trim_end_matches([' ', '\t']);
            out.push_str(before);
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            seg_start = i;
            continue;
        }
        i += 1;
    }
    if seg_start < raw.len() {
        out.push_str(&raw[seg_start..]);
    }
    out
}

fn unescape_js_string(inner: &str, quote: char) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(q) if q == quote => out.push(q),
                Some('$') if quote == '`' => out.push('$'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_single_quoted_literal(s: &str, quote: char) -> bool {
    if !s.starts_with(quote) || !s.ends_with(quote) || s.len() < 2 {
        return false;
    }
    let inner = &s[quote.len_utf8()..s.len() - quote.len_utf8()];
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == quote {
            return false;
        }
    }
    !escaped
}

fn convert_backticks_to_json_strings(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    let mut chars = raw.chars().peekable();
    let mut quote: Option<char> = None;
    let mut escaped = false;

    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                out.push(ch);
            }
            '`' => {
                let mut inner = String::new();
                let mut bt_escaped = false;
                let mut closed = false;
                for c in chars.by_ref() {
                    if bt_escaped {
                        inner.push('\\');
                        inner.push(c);
                        bt_escaped = false;
                    } else if c == '\\' {
                        bt_escaped = true;
                    } else if c == '`' {
                        closed = true;
                        break;
                    } else {
                        inner.push(c);
                    }
                }
                if closed {
                    let unescaped = unescape_js_string(&inner, '`');
                    if let Ok(json_str) = serde_json::to_string(&unescaped) {
                        out.push_str(&json_str);
                    } else {
                        out.push('`');
                        out.push_str(&inner);
                        out.push('`');
                    }
                } else {
                    out.push('`');
                    out.push_str(&inner);
                    if bt_escaped {
                        out.push('\\');
                    }
                }
            }
            _ => out.push(ch),
        }
    }
    out
}

fn parse_js_literal(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip trailing inline `//` comments per line outside quotes so multi-line JS objects stay valid
    let cleaned_owned = strip_js_line_comments_outside_quotes(trimmed);
    let cleaned = cleaned_owned.trim();
    if cleaned.is_empty() {
        return None;
    }
    if let Ok(val) = serde_json::from_str::<Value>(cleaned) {
        return Some(val);
    }
    // Single-quoted JS string
    if is_single_quoted_literal(cleaned, '\'') {
        let inner = &cleaned[1..cleaned.len() - 1];
        return Some(Value::String(unescape_js_string(inner, '\'')));
    }
    // Backtick JS template string literal
    if is_single_quoted_literal(cleaned, '`') {
        let inner = &cleaned[1..cleaned.len() - 1];
        return Some(Value::String(unescape_js_string(inner, '`')));
    }
    // Convert any nested backtick literals (e.g. inside `{ note: `a, b` }`) before YAML fallback
    if cleaned.contains('`') {
        let normalized = convert_backticks_to_json_strings(cleaned);
        if let Ok(val) = serde_json::from_str::<Value>(&normalized) {
            return Some(val);
        }
        return serde_yaml::from_str::<Value>(&normalized).ok();
    }
    // YAML fallback handles unquoted keys in JS object literals `{ a: 1, b: 'x' }`
    serde_yaml::from_str::<Value>(cleaned).ok()
}

fn remove_spans(text: &str, spans: &[(usize, usize, usize, usize)]) -> String {
    if spans.is_empty() {
        return text.to_string();
    }
    let mut stripped = String::with_capacity(text.len());
    let mut last = 0usize;
    for &(start, end, _, _) in spans {
        if start > last {
            stripped.push_str(&text[last..start]);
        }
        last = end;
    }
    if last < text.len() {
        stripped.push_str(&text[last..]);
    }
    stripped
}

/// Compute a structured MVU `delta_data` JSON diff between `prev` and `next` `stat_data`.
/// Returns an empty JSON object `{}` when there are no differences, recurses into nested objects
/// emitting only modified/added paths (and `null` for removed keys), and emits changed leaves directly.
pub fn compute_mvu_delta(prev: &Value, next: &Value) -> Value {
    compute_mvu_delta_inner(prev, next).unwrap_or_else(|| Value::Object(Map::new()))
}

fn compute_mvu_delta_inner(prev: &Value, next: &Value) -> Option<Value> {
    if prev == next {
        return None;
    }
    match (prev, next) {
        (Value::Object(prev_map), Value::Object(next_map)) => {
            let mut diff = Map::new();
            for (k, next_v) in next_map {
                if k == "$meta" || k == "$schema" || k == "__meta" || k.starts_with("$__") {
                    continue;
                }
                match prev_map.get(k) {
                    Some(prev_v) => {
                        if let Some(sub) = compute_mvu_delta_inner(prev_v, next_v) {
                            diff.insert(k.clone(), sub);
                        }
                    }
                    None => {
                        diff.insert(k.clone(), next_v.clone());
                    }
                }
            }
            for k in prev_map.keys() {
                if k == "$meta" || k == "$schema" || k == "__meta" || k.starts_with("$__") {
                    continue;
                }
                if !next_map.contains_key(k) {
                    diff.insert(k.clone(), Value::Null);
                }
            }
            if diff.is_empty() {
                None
            } else {
                Some(Value::Object(diff))
            }
        }
        _ => Some(next.clone()),
    }
}

/// Strip MVU mutation tags (`<UpdateVariable>`, `<GlobalUpdateVariable_*>`, `<*UpdateVariable*>`,
/// `<JSONPatch>`, `<GVUJSONPatch>`) and frontend placeholder tags from narrative prose & old history.
pub fn strip_mvu_tags_for_display_and_history(text: &str) -> String {
    static MVU_STRIP_PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    let patterns = MVU_STRIP_PATTERNS.get_or_init(|| {
        [
            r"(?is)<[A-Za-z0-9_-]*StatusPlaceHolderImpl[A-Za-z0-9_-]*\s*/?>",
            r"(?is)<CreateCardPlaceHolder\s*/?>",
            r"(?is)<[A-Za-z0-9_-]*(?:UpdateVariable|update_variable)[A-Za-z0-9_-]*(?:\s[^>]*)?>[\s\S]*$",
            r"(?is)<[A-Za-z0-9_-]*JSONPatch[A-Za-z0-9_-]*(?:\s[^>]*)?>[\s\S]*$",
        ]
        .iter()
        .filter_map(|p| Regex::new(p).ok())
        .collect()
    });
    let mut out = if text.contains('<') {
        let after_uv = remove_spans(text, &find_paired_update_variable_blocks(text));
        remove_spans(&after_uv, &find_paired_json_patch_blocks(&after_uv))
    } else {
        text.to_string()
    };
    for re in patterns {
        if re.is_match(&out) {
            out = re.replace_all(&out, "").into_owned();
        }
    }
    static MULTI_NL: OnceLock<Regex> = OnceLock::new();
    let nl = MULTI_NL.get_or_init(|| Regex::new(r"\n{3,}").expect("valid nl regex"));
    nl.replace_all(&out, "\n\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::{LorebookPosition, PromptRole};

    fn sample_lore(name: &str, content: &str, enabled: bool) -> LorebookEntry {
        LorebookEntry {
            id: "lore_0".into(),
            name: name.into(),
            keys: vec![],
            secondary_keys: vec![],
            content: content.into(),
            priority: 10,
            order: 0,
            position: LorebookPosition::BeforeChar,
            depth: 4,
            role: PromptRole::System,
            enabled,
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
        }
    }

    #[test]
    fn extracts_initvar_from_disabled_yaml_json_and_chinese_colon_entries() {
        let yaml_lore = vec![sample_lore(
            "[InitVar]请勿打开",
            "世界:\n  日期: 新历7月1日\n旅伴:\n  好感度: 20\n",
            false,
        )];
        let init = extract_init_stat_data(&yaml_lore).expect("should parse yaml initvar");
        assert_eq!(get_stat_data_path(&init, "stat_data.旅伴.好感度"), Some(&Value::from(20)));

        let cn_lore = vec![sample_lore(
            "[initvar]初始化",
            "<initvar>\n世界栏：\n  时间：清晨\n</initvar>",
            false,
        )];
        let cn_init = extract_init_stat_data(&cn_lore).expect("should parse chinese colon yaml");
        assert_eq!(
            get_stat_data_path(&cn_init, "世界栏.时间"),
            Some(&Value::String("清晨".into()))
        );
    }

    #[test]
    fn applies_json_patch_and_mvu_helper_updates_and_strips_tags() {
        let base = serde_json::json!({
            "世界": { "时间": "清晨" },
            "旅伴": { "好感度": [20, "0-100"], "物品": ["法杖"] }
        });
        let llm_output = r#"她微微一笑，收下了旅途徽章。

<UpdateVariable>
<JSONPatch>
[
  { "op": "replace", "path": "/世界/时间", "value": "黄昏" },
  { "op": "add", "path": "/旅伴/物品/-", "value": "旅途徽章" }
]
</JSONPatch>
_.add('旅伴.好感度', 15);
_.set('旅伴.心情', '欣喜');
</UpdateVariable>
<StatusPlaceHolderImpl/>"#;

        let res = extract_and_apply_mvu_updates(llm_output, &base);
        assert_eq!(res.applied_ops, 4);
        assert_eq!(res.cleaned_prose, "她微微一笑，收下了旅途徽章。");
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "世界.时间"),
            Some(&Value::String("黄昏".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "旅伴.好感度.0"),
            Some(&Value::from(35))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "旅伴.心情"),
            Some(&Value::String("欣喜".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "旅伴.物品.1"),
            Some(&Value::String("旅途徽章".into()))
        );
    }

    #[test]
    fn applies_and_strips_global_and_suffixed_update_variable_tags() {
        let base = serde_json::json!({
            "body": { "state": "calm", "stage": 0 }
        });
        let llm_output = r#"<GlobalUpdateVariable_nsfw_body>
<Analysis>[检查状态] 推进阶段</Analysis>
[{"op":"replace","path":"/body/state","value":"flushed"},{"op":"replace","path":"/body/stage","value":2}]
</GlobalUpdateVariable_nsfw_body>

夜风吹过窗棂，她轻轻别过脸去。"#;

        assert!(has_mvu_update_block(llm_output));
        let res = extract_and_apply_mvu_updates(llm_output, &base);
        assert_eq!(res.applied_ops, 2);
        assert_eq!(res.cleaned_prose, "夜风吹过窗棂，她轻轻别过脸去。");
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "body.state"),
            Some(&Value::String("flushed".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "body.stage"),
            Some(&Value::from(2))
        );

        let streaming = "窗外细雨落下。\n<GlobalUpdateVariable_nsfw_body>\n[{\"op\":\"replace\"";
        assert_eq!(
            strip_mvu_tags_for_display_and_history(streaming),
            "窗外细雨落下。"
        );
    }

    #[test]
    fn applies_mvu_json_patch_delta_and_insert_ops_including_tuples() {
        let base = serde_json::json!({
            "顾清澜": {
                "情欲值": [10, "0-100"],
                "好感度": 5,
                "记忆列表": ["初见"]
            }
        });
        let llm_output = r#"她微微垂下眼帘。
<UpdateVariable>
<JSONPatch>
[
  { "op": "delta", "path": "/顾清澜/情欲值", "value": 15 },
  { "op": "delta", "path": "/顾清澜/好感度", "value": "-2" },
  { "op": "insert", "path": "/顾清澜/记忆列表/-", "value": "雨夜同伞" },
  { "op": "insert", "path": "/顾清澜/当前心情", "value": "克制" },
  { "op": "insert", "path": "/顾清澜/新物品/-", "value": "丝巾" }
]
</JSONPatch>
</UpdateVariable>"#;

        let res = extract_and_apply_mvu_updates(llm_output, &base);
        assert_eq!(res.applied_ops, 5);
        assert_eq!(res.cleaned_prose, "她微微垂下眼帘。");
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "顾清澜.情欲值.0"),
            Some(&Value::from(25))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "顾清澜.情欲值.1"),
            Some(&Value::String("0-100".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "顾清澜.好感度"),
            Some(&Value::from(3))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "顾清澜.记忆列表.1"),
            Some(&Value::String("雨夜同伞".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "顾清澜.当前心情"),
            Some(&Value::String("克制".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "顾清澜.新物品.0"),
            Some(&Value::String("丝巾".into()))
        );
    }

    #[test]
    fn computes_structured_mvu_delta_data_diff() {
        let prev = serde_json::json!({
            "$meta": { "extensible": true },
            "世界": { "时间": "清晨", "天气": "晴" },
            "角色": { "好感度": [20, "0-100"], "旧标记": "remove_me" }
        });
        let next = serde_json::json!({
            "$meta": { "extensible": true, "rev": 2 },
            "世界": { "时间": "黄昏", "天气": "晴" },
            "角色": { "好感度": [35, "0-100"], "心情": "愉悦" }
        });

        let delta = compute_mvu_delta(&prev, &next);
        assert_eq!(delta["世界"]["时间"], serde_json::json!("黄昏"));
        assert!(delta["世界"].get("天气").is_none());
        assert_eq!(delta["角色"]["好感度"], serde_json::json!([35, "0-100"]));
        assert_eq!(delta["角色"]["心情"], serde_json::json!("愉悦"));
        assert_eq!(delta["角色"]["旧标记"], Value::Null);
        assert!(delta.get("$meta").is_none());

        assert_eq!(compute_mvu_delta(&next, &next), serde_json::json!({}));
    }

    #[test]
    fn fenced_json_patch_inside_update_variable_executes_exactly_once() {
        let base = serde_json::json!({
            "旅伴": {
                "好感度": [20, "0-100"],
                "物品": ["法杖", "旧地图", "干粮"]
            }
        });
        let llm_output = r#"她收起银币，微微颔首。
<UpdateVariable>
<JSONPatch>
```json
[
  { "op": "delta", "path": "/旅伴/好感度", "value": 5 },
  { "op": "add", "path": "/旅伴/物品/-", "value": "银币" },
  { "op": "remove", "path": "/旅伴/物品/1" }
]
```
</JSONPatch>
</UpdateVariable>"#;

        let res = extract_and_apply_mvu_updates(llm_output, &base);
        assert_eq!(res.applied_ops, 3, "fenced JSONPatch must execute once, not twice");
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/旅伴/好感度/0"),
            Some(&Value::from(25)),
            "delta +5 must yield 25 (not 30)"
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/旅伴/物品"),
            Some(&serde_json::json!(["法杖", "干粮", "银币"])),
            "append and remove must each execute once"
        );
    }

    #[test]
    fn rfc6901_dotted_keys_array_insert_unset_and_multiline_assign() {
        let base = serde_json::json!({
            "NPC": {
                "Dr. Smith": { "HP": 100, "temp_buff": "shield" }
            },
            "物品": {
                "v1.2": ["短剑", "药水"]
            }
        });
        let llm_output = r#"<UpdateVariable>
<JSONPatch>
[
  { "op": "replace", "path": "/NPC/Dr. Smith/HP", "value": 85 },
  { "op": "add", "path": "/物品/v1.2/0", "value": "长弓" },
  { "op": "add", "path": "/新列表/0", "value": "首项" }
]
</JSONPatch>
_.unset('/NPC/Dr. Smith/temp_buff');
_.assign('/NPC/Dr. Smith', {
  状态: "警戒; 持杖",
  心情: "冷静"
});
_.set('/物品/版本说明', '含分号;不断裂');
</UpdateVariable>"#;

        let res = extract_and_apply_mvu_updates(llm_output, &base);
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/NPC/Dr. Smith/HP"),
            Some(&Value::from(85))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/NPC/Dr. Smith/temp_buff"),
            None,
            "_.unset must remove the target key"
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/NPC/Dr. Smith/状态"),
            Some(&Value::String("警戒; 持杖".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/NPC/Dr. Smith/心情"),
            Some(&Value::String("冷静".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/物品/v1.2"),
            Some(&serde_json::json!(["长弓", "短剑", "药水"])),
            "RFC 6902 add at index 0 must insert rather than overwrite"
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/新列表"),
            Some(&serde_json::json!(["首项"])),
            "intermediate numeric segment must auto-create Array"
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/物品/版本说明"),
            Some(&Value::String("含分号;不断裂".into()))
        );
    }

    #[test]
    fn finds_unclosed_mvu_open_tag_after_closed_blocks() {
        let closed = "正文\n<UpdateVariable>\n[{\"op\":\"add\",\"path\":\"/a\",\"value\":1}]\n</UpdateVariable>\n结束";
        assert_eq!(find_unclosed_mvu_open_start(closed), None);

        let split = "正文\n<UpdateVariable>\n[{\"op\":\"add\",\"path\":\"/a\",\"value\":1}]\n</UpdateVariable>\n续写\n<UpdateVariablevariable>\n[{\"op\":\"replace\",";
        let start = find_unclosed_mvu_open_start(split).expect("must find second unclosed block");
        assert!(split[start..].starts_with("<UpdateVariablevariable>"));

        let split_jp = "正文\n<JSONPatch>\n[{\"op\":\"replace\",";
        let jp_start = find_unclosed_mvu_open_start(split_jp).expect("must find unclosed JSONPatch");
        assert!(split_jp[jp_start..].starts_with("<JSONPatch>"));
    }

    #[test]
    fn json_patch_and_fenced_blocks_ignore_bracketed_commentary() {
        let base = serde_json::json!({
            "世界": { "时间": "清晨", "地点": "驿站" },
            "旅伴": { "好感度": 20 }
        });
        let llm_output = r#"<UpdateVariable>
<JSONPatch>
<Analysis>[检查状态] 需要推进时间与好感</Analysis>
[
  { "op": "replace", "path": "/世界/时间", "value": "正午" },
  { "op": "delta", "path": "/旅伴/好感度", "value": 5 }
]
[尾注：完成更新]
</JSONPatch>
</UpdateVariable>

<UpdateVariable>
```json
// [前置备注] 地点变更
[
  { "op": "replace", "path": "/世界/地点", "value": "钟楼广场" }
]
// [后置备注]
```
</UpdateVariable>"#;

        let res = extract_and_apply_mvu_updates(llm_output, &base);
        assert_eq!(res.applied_ops, 3);
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "世界.时间"),
            Some(&Value::String("正午".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "旅伴.好感度"),
            Some(&Value::from(25))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "世界.地点"),
            Some(&Value::String("钟楼广场".into()))
        );
    }

    #[test]
    fn supports_three_arg_assign_and_backtick_literals_with_commas_and_urls() {
        let base = serde_json::json!({
            "背包": { "物品": {} },
            "旅伴": { "日志": [] }
        });
        let llm_output = r#"<UpdateVariable>
_.assign('背包.物品', '银质怀表', '停在午夜的怀表');
_.assign('/背包/物品', 'Dr. Smith 笔记', { 页数: 12, 备注: `泛黄, 带有批注` });
_.set('旅伴.心情', `欣喜, 期待(明天)`);
_.set('旅伴.日记', `第一行, 含逗号
参考 https://example.com/a,b
含反引号 \`重点\``);
_.insert('旅伴.日志', `与她同行, 经过石桥`);
</UpdateVariable>"#;

        let res = extract_and_apply_mvu_updates(llm_output, &base);
        assert_eq!(res.applied_ops, 5);
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "背包.物品.银质怀表"),
            Some(&Value::String("停在午夜的怀表".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/背包/物品/Dr. Smith 笔记/页数"),
            Some(&Value::from(12))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "/背包/物品/Dr. Smith 笔记/备注"),
            Some(&Value::String("泛黄, 带有批注".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "旅伴.心情"),
            Some(&Value::String("欣喜, 期待(明天)".into()))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "旅伴.日记"),
            Some(&Value::String(
                "第一行, 含逗号\n参考 https://example.com/a,b\n含反引号 `重点`".into()
            ))
        );
        assert_eq!(
            get_stat_data_path(&res.updated_stat_data, "旅伴.日志.0"),
            Some(&Value::String("与她同行, 经过石桥".into()))
        );
    }

    #[test]
    fn extract_init_stat_data_with_macros_expands_nested_user_and_char_case_insensitively() {
        let lorebook = vec![LorebookEntry {
            id: "initvar_1".into(),
            name: "[InitVar] 初始化变量".into(),
            keys: Vec::new(),
            secondary_keys: Vec::new(),
            content: r#"```json
{
  "stat_data": {
    "基本信息": {
      "玩家姓名": ["{{user}}", "主角名字"],
      "同伴": "<CHAR>",
      "关系备注": "{{USER}}与{{Char}}在<user>的庄园初遇"
    },
    "{{char}}的秘密": {
      "好感": 10,
      "纯文本": "无宏字段"
    }
  }
}
```"#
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
        }];

        let expanded = extract_init_stat_data_with_macros(&lorebook, "伊蕾娜", "旅人$1")
            .expect("init stat data extracted");
        assert_eq!(expanded["基本信息"]["玩家姓名"][0], serde_json::json!("旅人$1"));
        assert_eq!(expanded["基本信息"]["玩家姓名"][1], serde_json::json!("主角名字"));
        assert_eq!(expanded["基本信息"]["同伴"], serde_json::json!("伊蕾娜"));
        assert_eq!(
            expanded["基本信息"]["关系备注"],
            serde_json::json!("旅人$1与伊蕾娜在旅人$1的庄园初遇")
        );
        assert_eq!(expanded["伊蕾娜的秘密"]["好感"], serde_json::json!(10));
        assert_eq!(expanded["伊蕾娜的秘密"]["纯文本"], serde_json::json!("无宏字段"));

        // Empty names or macro-free values remain untouched no-ops.
        let mut raw = serde_json::json!({
            "基本信息": { "玩家姓名": ["{{user}}", "描述"], "普通": "clean" }
        });
        let snapshot = raw.clone();
        expand_stat_data_macros(&mut raw, "", "   ");
        assert_eq!(raw, snapshot);

        let mut clean = serde_json::json!({ "普通": "无宏文本", "数值": 42 });
        let clean_snap = clean.clone();
        expand_stat_data_macros(&mut clean, "伊蕾娜", "旅人");
        assert_eq!(clean, clean_snap);
    }
}
