//! Theater Session Archive Trifecta:
//! 1. Branch Fork (`fork_session_at_node`)
//! 2. SillyTavern `.jsonl` Export & Import (`export_session_jsonl`, `import_session_jsonl`)
//! 3. Collectible Light Novel Export (`export_session_light_novel` in Markdown & standalone HTML)

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use base64::Engine;
use chrono::Utc;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::*;

const MAX_JSONL_BYTES: usize = 32 * 1024 * 1024;
const MAX_JSONL_LINES: usize = 10_000;
const MAX_EXPORT_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

fn sanitize_export_filename(stem: &str, fallback: &str, ext: &str) -> String {
    let mut clean = String::with_capacity(stem.len().min(64));
    for ch in stem.trim().chars() {
        if ch.is_control()
            || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        {
            clean.push('_');
        } else if clean.chars().count() < 60 {
            clean.push(ch);
        }
    }
    let clean = clean.trim_matches(['.', ' ', '_']).to_string();
    let base = if clean.is_empty() || is_windows_reserved_stem(&clean) {
        fallback.to_string()
    } else {
        clean
    };
    format!("{base}.{ext}")
}

fn node_assistant_raw_text(node: &TheaterStoryNode) -> String {
    node.stage_turn
        .raw_output
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            node.stage_turn
                .beats
                .iter()
                .map(|b| b.display_text.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n")
        })
}

fn node_stat_data(node: &TheaterStoryNode) -> Value {
    node.stat_data
        .clone()
        .or_else(|| node.stage_turn.stat_data.clone())
        .filter(|v| !v.is_null())
        .unwrap_or_else(|| json!({}))
}

/// Prune or invalidate the CatGod Oracle floor ledger in `chat_metadata` beyond `max_floor_count`
/// (the flat message floor count of the forked branch).
fn invalidate_catgod_ledger_beyond_fork_depth(
    chat_metadata: &mut Map<String, Value>,
    max_floor_count: usize,
    pruned_any_nodes: bool,
) {
    let Some(catgod) = chat_metadata
        .get_mut("catgod_oracle")
        .and_then(Value::as_object_mut)
    else {
        return;
    };

    let mut should_drop_ledger = false;
    if let Some(ledger) = catgod.get_mut("ledger").and_then(Value::as_object_mut) {
        let mut had_floor_structure = false;

        if let Some(floors_val) = ledger.get_mut("floors") {
            had_floor_structure = true;
            match floors_val {
                Value::Object(map) => {
                    map.retain(|k, _| {
                        k.parse::<usize>()
                            .map(|idx| idx < max_floor_count)
                            .unwrap_or(true)
                    });
                }
                Value::Array(arr) => {
                    if arr.len() > max_floor_count {
                        arr.truncate(max_floor_count);
                    }
                }
                _ => {}
            }
        }

        // Remove any top-level numeric floor keys >= max_floor_count directly under `ledger`.
        let numeric_keys_exist = ledger.keys().any(|k| k.parse::<usize>().is_ok());
        if numeric_keys_exist {
            had_floor_structure = true;
            ledger.retain(|k, _| {
                k.parse::<usize>()
                    .map(|idx| idx < max_floor_count)
                    .unwrap_or(true)
            });
        }

        // Check scalar floor cursor markers (e.g. `lastFloor`, `last_floor`, `floor`, `lastMsgIdx`).
        for cursor_key in ["lastFloor", "last_floor", "floor", "lastMsgIdx", "last_msg_idx"] {
            if let Some(cursor) = ledger.get(cursor_key).and_then(Value::as_u64) {
                if (cursor as usize) >= max_floor_count {
                    should_drop_ledger = true;
                    break;
                }
            }
        }

        // If nodes were pruned and `ledger` is a flat cached state without per-floor indexing
        // (e.g. Meowssiah schema 4 `{ schema, baseD0Chunks, baseWiChunks }`), invalidate it so
        // the forked branch rebuilds cleanly from kept ancestry.
        if pruned_any_nodes && !had_floor_structure {
            should_drop_ledger = true;
        }
    }

    if should_drop_ledger {
        catgod.remove("ledger");
    }
    if catgod.is_empty() {
        chat_metadata.remove("catgod_oracle");
    }
}

fn is_st_header_object(obj: &Map<String, Value>) -> bool {
    let has_message_field = obj.contains_key("mes") || obj.contains_key("message");
    let has_user_flag = obj.get("is_user").and_then(Value::as_bool).is_some();
    let has_header_field = obj.contains_key("chat_metadata")
        || obj.contains_key("user_name")
        || obj.contains_key("character_name")
        || obj.contains_key("create_date");
    has_header_field && !has_message_field && !has_user_flag
}

fn extract_stat_data_for_swipe(entry: &Map<String, Value>, swipe_idx: usize) -> Option<Value> {
    let vars = entry.get("variables")?;
    let slot = match vars {
        Value::Array(arr) => arr.get(swipe_idx).or_else(|| arr.first()),
        Value::Object(_) => Some(vars),
        _ => None,
    }?;
    let sd = slot.get("stat_data")?;
    match sd {
        Value::Object(map) if !map.is_empty() => Some(Value::Object(map.clone())),
        Value::Array(arr) if !arr.is_empty() => Some(Value::Array(arr.clone())),
        _ => None,
    }
}

fn strip_div_blocks(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0usize;
    let mut depth = 0usize;

    while pos < bytes.len() {
        if bytes[pos] == b'<' {
            // Check opening `<div` followed by whitespace, `>`, or `/`
            if bytes[pos..].starts_with(b"<div")
                && bytes
                    .get(pos + 4)
                    .is_some_and(|&b| b.is_ascii_whitespace() || b == b'>' || b == b'/')
            {
                if let Some(gt_rel) = lower[pos..].find('>') {
                    let end = pos + gt_rel + 1;
                    let self_closing = lower[pos..end].trim_end().ends_with("/>");
                    if !self_closing {
                        depth += 1;
                    }
                    pos = end;
                    continue;
                }
            } else if bytes[pos..].starts_with(b"</div")
                && bytes
                    .get(pos + 5)
                    .is_some_and(|&b| b.is_ascii_whitespace() || b == b'>')
            {
                if let Some(gt_rel) = lower[pos..].find('>') {
                    let end = pos + gt_rel + 1;
                    if depth > 0 {
                        depth -= 1;
                    }
                    pos = end;
                    continue;
                }
            }
        }
        let ch = input[pos..].chars().next().unwrap();
        if depth == 0 {
            out.push(ch);
        }
        pos += ch.len_utf8();
    }
    out
}

fn strip_html_widget_blocks(input: &str) -> String {
    static CODE_FENCE_HTML_RE: OnceLock<Regex> = OnceLock::new();
    static STYLE_RE: OnceLock<Regex> = OnceLock::new();
    static SCRIPT_RE: OnceLock<Regex> = OnceLock::new();
    static IFRAME_RE: OnceLock<Regex> = OnceLock::new();
    static SVG_RE: OnceLock<Regex> = OnceLock::new();
    static DETAILS_RE: OnceLock<Regex> = OnceLock::new();
    static TABLE_RE: OnceLock<Regex> = OnceLock::new();
    static STATUS_PLACEHOLDER_RE: OnceLock<Regex> = OnceLock::new();
    static HTML_COMMENT_RE: OnceLock<Regex> = OnceLock::new();
    static BR_RE: OnceLock<Regex> = OnceLock::new();
    static GENERIC_TAG_RE: OnceLock<Regex> = OnceLock::new();
    static THINK_VARIANT_RE: OnceLock<Regex> = OnceLock::new();
    static MULTI_BLANK_RE: OnceLock<Regex> = OnceLock::new();

    let code_fence_html_re = CODE_FENCE_HTML_RE.get_or_init(|| {
        Regex::new(r"(?is)```(?:html|htm|css|svg)\b[\s\S]*?```").unwrap()
    });
    let style_re = STYLE_RE.get_or_init(|| Regex::new(r"(?is)<style\b[^>]*>[\s\S]*?</style>").unwrap());
    let script_re =
        SCRIPT_RE.get_or_init(|| Regex::new(r"(?is)<script\b[^>]*>[\s\S]*?</script>").unwrap());
    let iframe_re = IFRAME_RE.get_or_init(|| {
        Regex::new(r"(?is)<iframe\b[^>]*>[\s\S]*?</iframe>|<iframe\b[^>]*/>").unwrap()
    });
    let svg_re = SVG_RE.get_or_init(|| Regex::new(r"(?is)<svg\b[^>]*>[\s\S]*?</svg>").unwrap());
    let details_re =
        DETAILS_RE.get_or_init(|| Regex::new(r"(?is)<details\b[^>]*>[\s\S]*?</details>").unwrap());
    let table_re =
        TABLE_RE.get_or_init(|| Regex::new(r"(?is)<table\b[^>]*>[\s\S]*?</table>").unwrap());
    let status_placeholder_re = STATUS_PLACEHOLDER_RE
        .get_or_init(|| Regex::new(r"(?i)<StatusPlaceHolderImpl\b[^>]*/?>").unwrap());
    let html_comment_re =
        HTML_COMMENT_RE.get_or_init(|| Regex::new(r"(?s)<!--[\s\S]*?-->").unwrap());
    let br_re = BR_RE.get_or_init(|| Regex::new(r"(?i)<br\s*/?>").unwrap());
    let generic_tag_re = GENERIC_TAG_RE
        .get_or_init(|| Regex::new(r"(?is)</?(?:div|span|section|article|header|footer|aside|nav|main|p|font|center|hr|img|a|b|i|em|strong|small|sup|sub|u|s|mark|label|button|input|textarea|select|option|ul|ol|li|dl|dt|dd|h[1-6]|pre|code|blockquote)\b[^>]*>").unwrap());
    let think_variant_re = THINK_VARIANT_RE.get_or_init(|| {
        Regex::new(r"(?is)<(?:think|thinking|thought|think_nya|reasoning)\b[^>]*>[\s\S]*?</(?:think|thinking|thought|think_nya|reasoning)>").unwrap()
    });
    let multi_blank_re = MULTI_BLANK_RE.get_or_init(|| Regex::new(r"\n{3,}").unwrap());

    let mut s = think_variant_re.replace_all(input, "").into_owned();
    s = code_fence_html_re.replace_all(&s, "").into_owned();
    s = style_re.replace_all(&s, "").into_owned();
    s = script_re.replace_all(&s, "").into_owned();
    s = iframe_re.replace_all(&s, "").into_owned();
    s = svg_re.replace_all(&s, "").into_owned();
    s = details_re.replace_all(&s, "").into_owned();
    s = table_re.replace_all(&s, "").into_owned();
    s = status_placeholder_re.replace_all(&s, "").into_owned();
    s = html_comment_re.replace_all(&s, "").into_owned();

    // Strip `<div ...>...</div>` widget blocks cleanly by nesting depth; if doing so would wipe out
    // 100% of text (e.g. a card that wrapped its entire prose inside a single `<div>`), fall back
    // to unwrapping the div tags cleanly so prose is never lost.
    let before_div_strip = s.clone();
    let div_stripped = strip_div_blocks(&s);
    let candidate_after_div = generic_tag_re
        .replace_all(&br_re.replace_all(&div_stripped, "\n"), "")
        .into_owned();
    let mut final_text = if candidate_after_div.trim().is_empty() {
        generic_tag_re
            .replace_all(&br_re.replace_all(&before_div_strip, "\n"), "")
            .into_owned()
    } else {
        candidate_after_div
    };

    final_text = final_text.replace("\r\n", "\n").replace('\r', "\n");
    final_text = multi_blank_re.replace_all(&final_text, "\n\n").into_owned();
    final_text.trim().to_string()
}

pub(super) fn clean_prose_for_light_novel(raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    let (without_think, _) = extract_thinking_blocks(raw);
    let sanitized = sanitize_output(&without_think, SanitizeProfile::MainTurnCommit).clean_text;
    let without_mvu = strip_mvu_tags_for_display_and_history(&sanitized);
    let without_mem = strip_memory_table_tags(&without_mvu);
    let without_status = strip_status_blocks_for_prompt(&without_mem);
    strip_html_widget_blocks(&without_status)
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_paragraphs_html(text: &str) -> String {
    text.split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|para| {
            let escaped = html_escape(para).replace('\n', "<br/>");
            format!("<p>{escaped}</p>")
        })
        .collect::<Vec<_>>()
        .join("\n        ")
}

struct ExportChapterImage {
    caption: String,
    kind: &'static str, // "backdrop" | "cg" | "inline"
    src: String,
}

impl TheaterManager {
    /// Fork an existing Theater session at `node_id`, cloning the pure ancestry path `root -> node_id`
    /// into a brand-new independent session with branch-isolated metadata cleanly pruned.
    pub fn fork_session_at_node(
        &self,
        session_id: &str,
        node_id: &str,
        new_title: Option<String>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let source = {
            let src = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            src.ensure_story_tree();
            src.clone()
        };

        if !source.story_nodes.iter().any(|n| n.id == node_id) {
            return Err(AppError::NotFound(format!(
                "Story node '{node_id}' not found in session '{session_id}'"
            )));
        }

        let kept_path = source.path_to_node(Some(node_id));
        if kept_path.is_empty() {
            return Err(AppError::NotFound(format!(
                "Unable to trace ancestry to node '{node_id}' in session '{session_id}'"
            )));
        }

        let pruned_any_nodes = kept_path.len() < source.story_nodes.len();
        let had_node_chat_metadata = source.story_nodes.iter().any(|n| n.chat_metadata.is_some());
        let kept_node_ids: HashSet<String> = kept_path.iter().map(|n| n.id.clone()).collect();

        let now = Utc::now().to_rfc3339();
        let new_session_id = new_protocol_id("theater");
        let resolved_title = new_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(80).collect::<String>())
            .unwrap_or_else(|| {
                let base: String = source.title.chars().take(72).collect();
                format!("{base} · 分支")
            });

        let mut forked = source;
        forked.id = new_session_id.clone();
        forked.title = resolved_title;
        forked.story_nodes = kept_path;
        forked.active_leaf_id = Some(node_id.to_string());
        forked.turns.clear();
        forked.last_prompt_trace = None;

        // Prune branch-scoped metadata strictly to kept ancestry nodes.
        forked
            .branch_summaries
            .retain(|k, _| kept_node_ids.contains(k));
        forked
            .branch_history_window_anchors
            .retain(|k, v| kept_node_ids.contains(k) && kept_node_ids.contains(v));
        if let Some(ref anchor) = forked.history_window_anchor_node_id {
            if !kept_node_ids.contains(anchor) {
                forked.history_window_anchor_node_id = None;
            }
        }
        forked
            .branch_persona_dossiers
            .retain(|k, _| kept_node_ids.contains(k));
        forked
            .branch_universal_states
            .retain(|k, _| kept_node_ids.contains(k));

        // Drop chronicles whose `covered_node_ids` includes any pruned node or is empty.
        forked.chronicles.retain(|c| {
            !c.covered_node_ids.is_empty()
                && c.covered_node_ids
                    .iter()
                    .all(|id| kept_node_ids.contains(id))
        });

        // Prune hidden turn IDs (stripping `user_` prefix when checking kept node IDs).
        forked.hidden_turn_ids.retain(|tid| {
            let base = tid.strip_prefix("user_").unwrap_or(tid.as_str());
            kept_node_ids.contains(base)
        });

        // Rebuild derived `turns`, `memory_tables`, `variables`, `story_summary`, `chat_metadata`,
        // and background from the forked ancestry.
        forked.rebuild_active_turns();

        if had_node_chat_metadata {
            if !forked.story_nodes.iter().any(|n| n.chat_metadata.is_some()) {
                // Pruned future nodes carried snapshots while kept ancestry predates snapshots.
                forked.chat_metadata.clear();
            }
        } else {
            // Legacy session without per-node `chat_metadata` snapshots: invalidate CatGod Oracle
            // floor ledger in `chat_metadata` beyond the forked floor depth.
            invalidate_catgod_ledger_beyond_fork_depth(
                &mut forked.chat_metadata,
                forked.turns.len(),
                pruned_any_nodes,
            );
        }

        forked.updated_at = now;
        let card_hint = catalog.cards.get_hot(&forked.card_id).cloned();
        catalog
            .sessions
            .insert_front(forked.clone(), card_hint.as_ref());
        self.save_single_session(&mut catalog, &new_session_id)?;
        Ok(forked)
    }

    /// Export a Theater session's active branch (including sibling swipes sharing
    /// `(parent_id, user_input)`) into SillyTavern-compatible `.jsonl`.
    pub fn export_session_jsonl(&self, session_id: &str) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let (session, card, persona) = {
            let sess = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            sess.ensure_story_tree();
            let sess_clone = sess.clone();
            let card = catalog.cards.get_cloned(&sess_clone.card_id);
            let persona = resolve_effective_persona(&catalog, Some(&sess_clone));
            (sess_clone, card, persona)
        };
        drop(catalog);

        let char_name = card
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or("Character");
        let active_path = session.path_to_node(session.active_leaf_id.as_deref());
        let create_date = active_path
            .first()
            .map(|n| n.created_at.as_str())
            .unwrap_or(session.updated_at.as_str());

        let hidden_set: HashSet<&str> = session
            .hidden_turn_ids
            .iter()
            .map(String::as_str)
            .collect();

        let mut lines: Vec<String> = Vec::with_capacity(active_path.len() * 2 + 1);
        let mut exported_chat_metadata = session.chat_metadata.clone();
        exported_chat_metadata.remove("mind_journal");
        exported_chat_metadata.remove("mindJournal");
        let header = json!({
            "user_name": persona.name,
            "character_name": char_name,
            "create_date": create_date,
            "chat_metadata": Value::Object(exported_chat_metadata),
        });
        lines.push(serde_json::to_string(&header)?);

        let mut turn_count = 0usize;
        for node in &active_path {
            // Emit user message line when present.
            if let Some(ref prompt) = node.user_input {
                let user_turn_id = format!("user_{}", node.id);
                let is_system = hidden_set.contains(user_turn_id.as_str());
                let user_line = json!({
                    "name": persona.name,
                    "is_user": true,
                    "is_system": is_system,
                    "mes": prompt,
                    "send_date": node.created_at,
                    "extra": Value::Object(node.extra.clone()),
                });
                lines.push(serde_json::to_string(&user_line)?);
                turn_count += 1;
            }

            // Collect sibling swipes sharing `(parent_id, user_input)`.
            let mut siblings: Vec<&TheaterStoryNode> = session
                .story_nodes
                .iter()
                .filter(|cand| {
                    cand.parent_id == node.parent_id && cand.user_input == node.user_input
                })
                .collect();
            if !siblings.iter().any(|s| s.id == node.id) {
                siblings.push(node);
            }
            let swipe_id = siblings
                .iter()
                .position(|s| s.id == node.id)
                .unwrap_or(0);
            let swipes: Vec<String> = siblings.iter().map(|s| node_assistant_raw_text(s)).collect();
            let variables: Vec<Value> = siblings
                .iter()
                .map(|s| json!({ "stat_data": node_stat_data(s) }))
                .collect();
            let active_mes = swipes
                .get(swipe_id)
                .cloned()
                .unwrap_or_else(|| node_assistant_raw_text(node));

            let stage_extra = if node.stage_turn.extra.is_empty()
                && node.user_input.is_none()
                && !node.extra.is_empty()
            {
                node.extra.clone()
            } else {
                node.stage_turn.extra.clone()
            };

            let assistant_line = json!({
                "name": char_name,
                "is_user": false,
                "is_system": hidden_set.contains(node.id.as_str()),
                "mes": active_mes,
                "send_date": node.stage_turn.created_at,
                "swipes": swipes,
                "swipe_id": swipe_id,
                "variables": variables,
                "extra": Value::Object(stage_extra),
            });
            lines.push(serde_json::to_string(&assistant_line)?);
            turn_count += 1;
        }

        let filename = sanitize_export_filename(&session.title, &session.id, "jsonl");
        Ok(json!({
            "filename": filename,
            "content": lines.join("\n"),
            "turnCount": turn_count,
        }))
    }

    /// Import a SillyTavern `.jsonl` chat archive into a new `TheaterSession` bound to `card_id`.
    /// Resilient to headerless files, consecutive user/assistant messages, and missing swipes/stat_data.
    pub fn import_session_jsonl(
        &self,
        card_id: &str,
        jsonl_content: &str,
        title: Option<String>,
    ) -> Result<TheaterSession> {
        if jsonl_content.len() > MAX_JSONL_BYTES {
            return Err(AppError::Parse(format!(
                "JSONL 存档超出体积上限（最大 {} MiB）",
                MAX_JSONL_BYTES / (1024 * 1024)
            )));
        }
        let raw_lines: Vec<&str> = jsonl_content
            .lines()
            .map(|l| l.trim_end_matches('\r').trim())
            .filter(|l| !l.is_empty())
            .collect();
        if raw_lines.is_empty() {
            return Err(AppError::Parse("JSONL 存档内容为空".into()));
        }
        if raw_lines.len() > MAX_JSONL_LINES {
            return Err(AppError::Parse(format!(
                "JSONL 存档行数过多（上限 {MAX_JSONL_LINES} 行）"
            )));
        }

        let mut parsed_objects: Vec<Map<String, Value>> = Vec::with_capacity(raw_lines.len());
        for (idx, line) in raw_lines.iter().enumerate() {
            let val: Value = serde_json::from_str(line).map_err(|e| {
                AppError::Parse(format!("JSONL 第 {} 行解析失败: {e}", idx + 1))
            })?;
            let Some(obj) = val.as_object() else {
                return Err(AppError::Parse(format!(
                    "JSONL 第 {} 行不是有效的 JSON 对象",
                    idx + 1
                )));
            };
            parsed_objects.push(obj.clone());
        }

        let mut chat_metadata = Map::new();
        let mut header_user_name: Option<String> = None;
        let start_idx = if parsed_objects
            .first()
            .is_some_and(is_st_header_object)
        {
            let hdr = &parsed_objects[0];
            if let Some(meta) = hdr.get("chat_metadata").and_then(Value::as_object) {
                chat_metadata = meta.clone();
            }
            header_user_name = hdr
                .get("user_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            1usize
        } else {
            0usize
        };

        let mut catalog = self.lock_catalog();
        let card = catalog
            .cards
            .get_cloned(card_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;

        let now = Utc::now().to_rfc3339();
        let voice_lang = card
            .voice_binding
            .as_ref()
            .map(|b| b.language.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "ja".into());

        let mut story_nodes: Vec<TheaterStoryNode> = Vec::new();
        let mut hidden_turn_ids: Vec<String> = Vec::new();
        let mut current_parent_id: Option<String> = None;

        // Pending user turn tuple: (user_mes, is_system, send_date, extra)
        let mut pending_user: Option<(String, bool, String, Map<String, Value>)> = None;

        let make_stage_turn = |node_id: &str,
                               speaker_name: &str,
                               raw_mes: &str,
                               stat_data: Option<Value>,
                               extra: Map<String, Value>,
                               created_at: &str|
         -> TheaterTurn {
            let (without_think, thinking_text) = extract_thinking_blocks(raw_mes);
            let display_text = strip_mvu_tags_for_display_and_history(&without_think)
                .trim()
                .to_string();
            let speech_text = clean_opening_speech_text(&display_text);
            TheaterTurn {
                id: node_id.to_string(),
                role: "stage".into(),
                user_input: None,
                user_attachments: Vec::new(),
                beats: vec![StageBeat {
                    schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                    sequence: 1,
                    surface: StageSurface::Theater,
                    speaker_id: speaker_name.to_string(),
                    display_text,
                    speech_text,
                    speech_language: voice_lang.clone(),
                    emotion: "gentle".into(),
                    motion: "none".into(),
                    posture: None,
                    pause_after_ms: 250,
                    presence_level: PresenceLevel::L3Dialogue,
                    camera: None,
                    scene_directive: None,
                    final_beat: true,
                }],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                cg_prompt: None,
                inline_illustrations: Vec::new(),
                thinking_text,
                metrics: None,
                stat_data,
                raw_output: Some(raw_mes.to_string()),
                extra,
                created_at: created_at.to_string(),
            }
        };

        for entry in parsed_objects.into_iter().skip(start_idx) {
            let is_user = entry
                .get("is_user")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let is_system = entry
                .get("is_system")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mes = entry
                .get("mes")
                .or_else(|| entry.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let send_date = entry
                .get("send_date")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| now.clone());
            let extra = entry
                .get("extra")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();

            if is_user {
                // Resilient handling of consecutive user lines: flush previous user line as a
                // placeholder node so no message or hidden state is dropped.
                if let Some((prev_mes, prev_hidden, prev_date, prev_extra)) = pending_user.take() {
                    let node_id = new_protocol_id("turn");
                    let stage_turn = make_stage_turn(
                        &node_id,
                        &card.name,
                        "",
                        None,
                        Map::new(),
                        &prev_date,
                    );
                    story_nodes.push(TheaterStoryNode {
                        id: node_id.clone(),
                        parent_id: current_parent_id.clone(),
                        user_input: Some(prev_mes),
                        user_attachments: Vec::new(),
                        stage_turn,
                        stat_data: None,
                        memory_tables: None,
                        variables: None,
                        lorebook_state: None,
                        chat_metadata: None,
                        extra: prev_extra,
                        content_revision: 0,
                        created_at: prev_date,
                    });
                    if prev_hidden {
                        hidden_turn_ids.push(format!("user_{node_id}"));
                    }
                    current_parent_id = Some(node_id);
                }
                pending_user = Some((mes, is_system, send_date, extra));
                continue;
            }

            let speaker_name = entry
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&card.name)
                .to_string();

            let parsed_swipes: Vec<String> = entry
                .get("swipes")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();

            let (effective_swipes, active_swipe_idx) = if parsed_swipes.is_empty() {
                (vec![mes], 0usize)
            } else {
                let raw_idx = entry
                    .get("swipe_id")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .unwrap_or(0);
                let clamped = raw_idx.min(parsed_swipes.len().saturating_sub(1));
                (parsed_swipes, clamped)
            };

            let (user_input, user_hidden, _user_date, user_extra) = match pending_user.take() {
                Some((u_mes, u_hidden, u_date, u_extra)) => {
                    (Some(u_mes), u_hidden, Some(u_date), u_extra)
                }
                None => (None, false, None, Map::new()),
            };

            let mut chosen_node_id: Option<String> = None;
            for (idx, swipe_text) in effective_swipes.into_iter().enumerate() {
                let node_id = new_protocol_id("turn");
                let stat_data = extract_stat_data_for_swipe(&entry, idx);
                let is_active = idx == active_swipe_idx;
                let stage_turn = make_stage_turn(
                    &node_id,
                    &speaker_name,
                    &swipe_text,
                    stat_data.clone(),
                    if is_active { extra.clone() } else { Map::new() },
                    &send_date,
                );
                story_nodes.push(TheaterStoryNode {
                    id: node_id.clone(),
                    parent_id: current_parent_id.clone(),
                    user_input: user_input.clone(),
                    user_attachments: Vec::new(),
                    stage_turn,
                    stat_data,
                    memory_tables: None,
                    variables: None,
                    lorebook_state: None,
                    chat_metadata: None,
                    extra: if is_active {
                        user_extra.clone()
                    } else {
                        Map::new()
                    },
                    content_revision: 0,
                    created_at: send_date.clone(),
                });
                if is_active {
                    chosen_node_id = Some(node_id.clone());
                    if user_hidden {
                        hidden_turn_ids.push(format!("user_{node_id}"));
                    }
                    if is_system {
                        hidden_turn_ids.push(node_id);
                    }
                }
            }
            if let Some(next_parent) = chosen_node_id {
                current_parent_id = Some(next_parent);
            }
        }

        // Flush any trailing unmatched user line.
        if let Some((u_mes, u_hidden, u_date, u_extra)) = pending_user.take() {
            let node_id = new_protocol_id("turn");
            let stage_turn =
                make_stage_turn(&node_id, &card.name, "", None, Map::new(), &u_date);
            story_nodes.push(TheaterStoryNode {
                id: node_id.clone(),
                parent_id: current_parent_id.clone(),
                user_input: Some(u_mes),
                user_attachments: Vec::new(),
                stage_turn,
                stat_data: None,
                memory_tables: None,
                variables: None,
                lorebook_state: None,
                chat_metadata: None,
                extra: u_extra,
                content_revision: 0,
                created_at: u_date,
            });
            if u_hidden {
                hidden_turn_ids.push(format!("user_{node_id}"));
            }
            current_parent_id = Some(node_id);
        }

        if story_nodes.is_empty() {
            return Err(AppError::Parse("JSONL 存档中没有可导入的对话内容".into()));
        }

        let session_id = new_protocol_id("theater");
        let resolved_title = title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(80).collect::<String>())
            .unwrap_or_else(|| format!("{} · 导入存档", card.name));

        let imported_opening_text = story_nodes.first().and_then(|root| {
            root.stage_turn
                .raw_output
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    root.stage_turn
                        .beats
                        .first()
                        .map(|b| b.display_text.trim())
                        .filter(|s| !s.is_empty())
                })
        });
        let (inherited_persona_id, inherited_name_override) = resolve_initial_session_persona(
            &catalog,
            &card,
            header_user_name,
            imported_opening_text,
        );
        let inherited_worldbook_ids: Vec<String> = catalog
            .card_worldbook_prefs
            .get(&card.id)
            .map(|ids| {
                ids.iter()
                    .filter(|id| catalog.worldbooks.iter().any(|wb| &wb.id == *id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        // Ordinary imported sessions follow global `active_preset_id` (`None`);
        // built-in Elaina sessions retain the NDJSON director preset.
        let default_preset_id = if card.id == BUILTIN_ELAINA_CARD_ID {
            Some(BUILTIN_PRESET_DIRECTOR_ID.to_string())
        } else {
            None
        };

        let mut session = TheaterSession {
            id: session_id.clone(),
            title: resolved_title,
            card_id: card.id.clone(),
            greeting_index: None,
            memory_scope: card.memory_scope,
            flowback_opt_in: false,
            current_scene_tag: None,
            current_lighting: None,
            current_bgm_mood: None,
            current_background_path: None,
            turns: Vec::new(),
            story_nodes,
            active_leaf_id: current_parent_id,
            preset_id: default_preset_id,
            persona_id: inherited_persona_id,
            user_name_override: inherited_name_override,
            author_note: String::new(),
            author_note_depth: default_author_note_depth(),
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: inherited_worldbook_ids,
            variables: BTreeMap::new(),
            chat_metadata,
            hidden_turn_ids,
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: card
                .ruby_analyzer_config
                .as_ref()
                .is_some_and(|cfg| cfg.enabled_by_default || !cfg.tasks.is_empty()),
            persona_analyzer_config: card.ruby_analyzer_config.clone(),
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: catalog.card_universal_status_prefs.get(&card.id).cloned(),
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: false,
            play_mode: TheaterPlayMode::default(),
            budget_tier: TheaterBudgetTier::default(),
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: now,
        };
        session.rebuild_active_turns();

        catalog
            .sessions
            .insert_front(session.clone(), Some(&card));
        self.save_single_session(&mut catalog, &session_id)?;
        Ok(session)
    }

    fn resolve_export_image_path(&self, raw_path: &str) -> Option<PathBuf> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() || trimmed.contains('\0') {
            return None;
        }
        let path = PathBuf::from(trimmed);
        let candidate = if path.is_absolute() {
            path
        } else {
            let from_root = self.project_root.join(&path);
            if from_root.is_file() {
                from_root
            } else {
                self.theater_dir.join(&path)
            }
        };
        let canon_file = std::fs::canonicalize(&candidate).ok()?;
        let canon_root = std::fs::canonicalize(&self.project_root).ok()?;
        if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
            return None;
        }
        let ext = canon_file
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif"
        ) {
            return None;
        }
        Some(canon_file)
    }

    fn format_export_image_src(&self, raw_path: &str, embed_base64: bool) -> Option<String> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.starts_with("data:image/") {
            return Some(trimmed.to_string());
        }
        let resolved = self.resolve_export_image_path(trimmed);
        if embed_base64 {
            let file_path = resolved?;
            let meta = std::fs::metadata(&file_path).ok()?;
            if meta.len() == 0 || meta.len() > MAX_EXPORT_IMAGE_BYTES {
                return None;
            }
            let bytes = std::fs::read(&file_path).ok()?;
            let mime = match Self::detect_image_magic_ext(&bytes) {
                Some("png") => "image/png",
                Some("jpg") => "image/jpeg",
                Some("webp") => "image/webp",
                Some("gif") => "image/gif",
                Some("avif") => "image/avif",
                _ => match file_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .as_deref()
                {
                    Some("png") => "image/png",
                    Some("jpg") | Some("jpeg") => "image/jpeg",
                    Some("webp") => "image/webp",
                    Some("gif") => "image/gif",
                    Some("avif") => "image/avif",
                    _ => return None,
                },
            };
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            Some(format!("data:{mime};base64,{b64}"))
        } else if let Some(file_path) = resolved {
            if let Ok(canon_root) = std::fs::canonicalize(&self.project_root) {
                if let Ok(rel) = file_path.strip_prefix(&canon_root) {
                    return Some(rel.to_string_lossy().replace('\\', "/"));
                }
            }
            Some(file_path.to_string_lossy().replace('\\', "/"))
        } else {
            // Preserve portable relative reference even when file is absent in tests/offline export.
            let clean = trimmed.replace('\\', "/");
            if clean.contains("..") {
                None
            } else {
                Some(clean)
            }
        }
    }

    /// Export a Theater session's active branch as a clean Light Novel manuscript in `"markdown"`
    /// or standalone single-file collectible `"html"` with warm book typography & embedded art.
    pub fn export_session_light_novel(&self, session_id: &str, format: &str) -> Result<Value> {
        let normalized_fmt = match format.trim().to_ascii_lowercase().as_str() {
            "" | "markdown" | "md" => "markdown",
            "html" | "htm" => "html",
            other => {
                return Err(AppError::Parse(format!(
                    "不支持的轻小说导出格式 '{other}'（仅支持 markdown / html）"
                )));
            }
        };
        let embed_base64 = normalized_fmt == "html";

        let mut catalog = self.lock_catalog();
        let (session, card, persona) = {
            let sess = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            sess.ensure_story_tree();
            let sess_clone = sess.clone();
            let card = catalog.cards.get_cloned(&sess_clone.card_id);
            let persona = resolve_effective_persona(&catalog, Some(&sess_clone));
            (sess_clone, card, persona)
        };
        drop(catalog);

        let char_name = card
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or("角色");
        let active_path = session.path_to_node(session.active_leaf_id.as_deref());
        let hidden_set: HashSet<&str> = session
            .hidden_turn_ids
            .iter()
            .map(String::as_str)
            .collect();

        struct ChapterData {
            label: String,
            anchor: String,
            user_prompt: Option<String>,
            prose: String,
            images: Vec<ExportChapterImage>,
        }

        let mut chapters: Vec<ChapterData> = Vec::new();
        let mut last_bg_path: Option<String> = None;
        let mut total_images = 0usize;
        let mut chapter_counter = 0usize;

        for (idx, node) in active_path.iter().enumerate() {
            let stage_hidden = hidden_set.contains(node.id.as_str());
            let user_turn_id = format!("user_{}", node.id);
            let user_hidden = hidden_set.contains(user_turn_id.as_str());

            if stage_hidden && user_hidden {
                continue;
            }

            let user_prompt = if user_hidden {
                None
            } else {
                node.user_input
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            };

            let raw_prose = if stage_hidden {
                String::new()
            } else {
                let joined_beats = node
                    .stage_turn
                    .beats
                    .iter()
                    .map(|b| b.display_text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !joined_beats.is_empty() {
                    joined_beats
                } else {
                    node.stage_turn.raw_output.clone().unwrap_or_default()
                }
            };
            let cleaned_prose = clean_prose_for_light_novel(&raw_prose);

            let mut images: Vec<ExportChapterImage> = Vec::new();
            if let Some(bg) = node
                .stage_turn
                .background_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if last_bg_path.as_deref() != Some(bg) {
                    if let Some(src) = self.format_export_image_src(bg, embed_base64) {
                        images.push(ExportChapterImage {
                            caption: "场景氛围".into(),
                            kind: "backdrop",
                            src,
                        });
                        total_images += 1;
                    }
                    last_bg_path = Some(bg.to_string());
                }
            }
            if let Some(cg) = node
                .stage_turn
                .cg_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Some(src) = self.format_export_image_src(cg, embed_base64) {
                    images.push(ExportChapterImage {
                        caption: "剧情插画 CG".into(),
                        kind: "cg",
                        src,
                    });
                    total_images += 1;
                }
            }
            for ill in &node.stage_turn.inline_illustrations {
                let Some(path) = ill
                    .image_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                if let Some(src) = self.format_export_image_src(path, embed_base64) {
                    let cap = ill
                        .title
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("正文插图")
                        .to_string();
                    images.push(ExportChapterImage {
                        caption: cap,
                        kind: "inline",
                        src,
                    });
                    total_images += 1;
                }
            }

            if user_prompt.is_none() && cleaned_prose.is_empty() && images.is_empty() {
                continue;
            }

            let is_prologue = idx == 0 && user_prompt.is_none();
            let label = if is_prologue {
                "序幕".to_string()
            } else {
                chapter_counter += 1;
                format!("第 {chapter_counter} 幕")
            };
            let anchor = format!("chapter-{}", chapters.len() + 1);
            chapters.push(ChapterData {
                label,
                anchor,
                user_prompt,
                prose: cleaned_prose,
                images,
            });
        }

        let export_date = Utc::now().format("%Y-%m-%d").to_string();
        let chapter_count = chapters.len();

        let (content, ext) = if normalized_fmt == "markdown" {
            let mut md = String::with_capacity(4096);
            md.push_str(&format!("# {}\n\n", session.title.trim()));
            md.push_str(&format!(
                "> 角色：**{}** · 旅伴：**{}** · 章节数：{} · 导出日期：{}\n\n---\n\n",
                char_name, persona.name, chapter_count, export_date
            ));
            for ch in &chapters {
                md.push_str(&format!("## {}\n\n", ch.label));
                for img in ch.images.iter().filter(|i| i.kind == "backdrop") {
                    md.push_str(&format!("![{}]({})\n\n", img.caption, img.src));
                }
                if let Some(ref prompt) = ch.user_prompt {
                    let quoted = prompt.replace('\n', "\n> ");
                    md.push_str(&format!("> **{}**：{}\n\n", persona.name, quoted));
                }
                if !ch.prose.is_empty() {
                    md.push_str(&ch.prose);
                    md.push_str("\n\n");
                }
                for img in ch.images.iter().filter(|i| i.kind != "backdrop") {
                    md.push_str(&format!("![{}]({})\n\n", img.caption, img.src));
                }
                md.push_str("---\n\n");
            }
            (md, "md")
        } else {
            let title_esc = html_escape(session.title.trim());
            let char_esc = html_escape(char_name);
            let user_esc = html_escape(&persona.name);

            let cover_avatar_html = card
                .as_ref()
                .and_then(|c| c.avatar_path.as_deref())
                .and_then(|p| self.format_export_image_src(p, true))
                .map(|src| {
                    format!(
                        "<img class=\"cover-avatar\" src=\"{src}\" alt=\"{char_esc}\" />"
                    )
                })
                .unwrap_or_default();

            let toc_html = if chapters.len() >= 2 {
                let items = chapters
                    .iter()
                    .map(|ch| {
                        format!(
                            "<li><a href=\"#{}\">{}</a></li>",
                            ch.anchor,
                            html_escape(&ch.label)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n        ");
                format!(
                    "<nav class=\"toc\" aria-label=\"目录\">\n      <div class=\"toc-title\">目 录</div>\n      <ol>\n        {items}\n      </ol>\n    </nav>"
                )
            } else {
                String::new()
            };

            let mut chapters_html = String::with_capacity(8192);
            for ch in &chapters {
                chapters_html.push_str(&format!(
                    "    <article class=\"chapter\" id=\"{}\">\n      <header class=\"chapter-head\">\n        <span class=\"chapter-ornament\">✦</span>\n        <h2>{}</h2>\n      </header>\n",
                    ch.anchor,
                    html_escape(&ch.label)
                ));
                for img in ch.images.iter().filter(|i| i.kind == "backdrop") {
                    chapters_html.push_str(&format!(
                        "      <figure class=\"scene-figure backdrop\">\n        <img src=\"{}\" alt=\"{}\" loading=\"lazy\" />\n        <figcaption>{}</figcaption>\n      </figure>\n",
                        img.src,
                        html_escape(&img.caption),
                        html_escape(&img.caption)
                    ));
                }
                if let Some(ref prompt) = ch.user_prompt {
                    chapters_html.push_str(&format!(
                        "      <blockquote class=\"player-turn\">\n        <div class=\"player-speaker\">{user_esc}</div>\n        <div class=\"player-text\">{}</div>\n      </blockquote>\n",
                        render_paragraphs_html(prompt)
                    ));
                }
                if !ch.prose.is_empty() {
                    chapters_html.push_str(&format!(
                        "      <div class=\"prose\">\n        {}\n      </div>\n",
                        render_paragraphs_html(&ch.prose)
                    ));
                }
                for img in ch.images.iter().filter(|i| i.kind != "backdrop") {
                    let cls = if img.kind == "cg" {
                        "scene-figure cg"
                    } else {
                        "scene-figure inline-ill"
                    };
                    chapters_html.push_str(&format!(
                        "      <figure class=\"{cls}\">\n        <img src=\"{}\" alt=\"{}\" loading=\"lazy\" />\n        <figcaption>{}</figcaption>\n      </figure>\n",
                        img.src,
                        html_escape(&img.caption),
                        html_escape(&img.caption)
                    ));
                }
                chapters_html.push_str("    </article>\n");
            }

            let html = format!(
                r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{title_esc} — 轻小说典藏版</title>
  <style>
    :root {{
      --paper-bg: #f8f3e9;
      --card-bg: #fffdf8;
      --ink: #2c241d;
      --ink-soft: #6b5d4f;
      --accent: #9c6b3b;
      --rule: #e5d9c5;
      --quote-bg: #f3eadc;
    }}
    * {{ box-sizing: border-box; }}
    html {{ scroll-behavior: smooth; }}
    body {{
      margin: 0;
      padding: 40px 20px 80px;
      background: radial-gradient(circle at top, #fdfaf3 0%, var(--paper-bg) 68%, #efe6d5 100%);
      color: var(--ink);
      font-family: "Noto Serif SC", "Source Han Serif SC", "Songti SC", "STSong", Georgia, serif;
      font-size: 17px;
      line-height: 1.95;
      -webkit-font-smoothing: antialiased;
    }}
    .book {{
      max-width: 740px;
      margin: 0 auto;
      background: var(--card-bg);
      border: 1px solid var(--rule);
      border-radius: 14px;
      box-shadow: 0 18px 48px rgba(64, 45, 24, 0.08);
      padding: 56px 56px 64px;
    }}
    .cover {{
      text-align: center;
      padding-bottom: 36px;
      margin-bottom: 36px;
      border-bottom: 1px solid var(--rule);
    }}
    .cover-avatar {{
      width: 96px;
      height: 96px;
      object-fit: cover;
      border-radius: 50%;
      border: 2px solid var(--rule);
      margin-bottom: 18px;
      box-shadow: 0 6px 18px rgba(64, 45, 24, 0.12);
    }}
    .cover-eyebrow {{
      font-size: 12px;
      letter-spacing: 0.28em;
      text-transform: uppercase;
      color: var(--accent);
      margin-bottom: 12px;
    }}
    .cover h1 {{
      margin: 0 0 14px;
      font-size: 30px;
      font-weight: 600;
      line-height: 1.35;
      letter-spacing: 0.04em;
    }}
    .cover-meta {{
      font-size: 14px;
      color: var(--ink-soft);
    }}
    .toc {{
      background: var(--quote-bg);
      border: 1px solid var(--rule);
      border-radius: 10px;
      padding: 18px 24px;
      margin-bottom: 42px;
    }}
    .toc-title {{
      font-size: 13px;
      letter-spacing: 0.24em;
      color: var(--accent);
      margin-bottom: 10px;
      text-align: center;
    }}
    .toc ol {{
      margin: 0;
      padding: 0;
      list-style: none;
      display: flex;
      flex-wrap: wrap;
      gap: 8px 18px;
      justify-content: center;
    }}
    .toc a {{
      color: var(--ink-soft);
      text-decoration: none;
      font-size: 14px;
      border-bottom: 1px dotted transparent;
    }}
    .toc a:hover {{
      color: var(--accent);
      border-bottom-color: var(--accent);
    }}
    .chapter {{
      margin-bottom: 48px;
      padding-bottom: 36px;
      border-bottom: 1px dashed var(--rule);
    }}
    .chapter:last-of-type {{
      border-bottom: none;
      margin-bottom: 20px;
    }}
    .chapter-head {{
      display: flex;
      align-items: center;
      gap: 10px;
      margin-bottom: 20px;
    }}
    .chapter-ornament {{
      color: var(--accent);
      font-size: 14px;
    }}
    .chapter-head h2 {{
      margin: 0;
      font-size: 20px;
      font-weight: 600;
      letter-spacing: 0.08em;
      color: var(--ink);
    }}
    .player-turn {{
      margin: 0 0 24px;
      padding: 14px 20px;
      background: var(--quote-bg);
      border-left: 3px solid var(--accent);
      border-radius: 0 8px 8px 0;
    }}
    .player-speaker {{
      font-size: 12px;
      letter-spacing: 0.14em;
      color: var(--accent);
      margin-bottom: 4px;
      font-weight: 600;
    }}
    .player-text p {{
      margin: 0 0 6px;
      font-size: 15.5px;
      color: var(--ink);
    }}
    .player-text p:last-child {{ margin-bottom: 0; }}
    .prose p {{
      margin: 0 0 1.1em;
      text-indent: 2em;
      text-align: justify;
    }}
    .scene-figure {{
      margin: 22px 0;
      text-align: center;
    }}
    .scene-figure img {{
      max-width: 100%;
      height: auto;
      border-radius: 10px;
      border: 1px solid var(--rule);
      box-shadow: 0 10px 26px rgba(44, 36, 29, 0.12);
    }}
    .scene-figure figcaption {{
      margin-top: 8px;
      font-size: 13px;
      color: var(--ink-soft);
      letter-spacing: 0.06em;
    }}
    .colophon {{
      margin-top: 32px;
      padding-top: 20px;
      border-top: 1px solid var(--rule);
      text-align: center;
      font-size: 13px;
      color: var(--ink-soft);
      letter-spacing: 0.08em;
    }}
    @media (max-width: 680px) {{
      body {{ padding: 16px 10px 48px; font-size: 16px; }}
      .book {{ padding: 32px 22px 40px; }}
    }}
    @media print {{
      body {{ background: #fff; padding: 0; }}
      .book {{ box-shadow: none; border: none; max-width: 100%; padding: 0; }}
      .chapter {{ break-inside: avoid-page; }}
    }}
  </style>
</head>
<body>
  <main class="book">
    <header class="cover">
      {cover_avatar_html}
      <div class="cover-eyebrow">Elaina Theater · 轻小说典藏版</div>
      <h1>{title_esc}</h1>
      <div class="cover-meta">角色：{char_esc} · 旅伴：{user_esc} · 共 {chapter_count} 幕 · {export_date}</div>
    </header>
    {toc_html}
{chapters_html}
    <footer class="colophon">✦ 完 · 由 Elaina Theater 离线典藏导出 ✦</footer>
  </main>
</body>
</html>
"#
            );
            (html, "html")
        };

        let filename = sanitize_export_filename(&session.title, &session.id, ext);
        Ok(json!({
            "format": normalized_fmt,
            "filename": filename,
            "content": content,
            "chapterCount": chapter_count,
            "imageCount": total_images,
        }))
    }
}

#[cfg(test)]
mod archive_io_tests {
    use super::*;

    fn make_stage_node(
        id: &str,
        parent_id: Option<&str>,
        user_input: Option<&str>,
        display_text: &str,
        raw_output: Option<&str>,
        stat_data: Option<Value>,
    ) -> TheaterStoryNode {
        let now = Utc::now().to_rfc3339();
        TheaterStoryNode {
            id: id.into(),
            parent_id: parent_id.map(ToOwned::to_owned),
            user_input: user_input.map(ToOwned::to_owned),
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
                    speaker_id: "伊蕾娜".into(),
                    display_text: display_text.into(),
                    speech_text: display_text.into(),
                    speech_language: "zh".into(),
                    emotion: "gentle".into(),
                    motion: "none".into(),
                    posture: None,
                    pause_after_ms: 0,
                    presence_level: PresenceLevel::L3Dialogue,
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
                stat_data: stat_data.clone(),
                raw_output: raw_output.map(ToOwned::to_owned),
                extra: Map::new(),
                created_at: now.clone(),
            },
            stat_data,
            memory_tables: None,
            variables: None,
            lorebook_state: None,
            chat_metadata: None,
            extra: Map::new(),
            content_revision: 0,
            created_at: now,
        }
    }

    #[test]
    fn fork_session_isolates_ancestry_prunes_chronicles_hidden_ids_and_catgod_ledger() {
        let root_dir = std::env::temp_dir().join(format!(
            "elaina_archive_fork_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root_dir);
        let base_sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("主线旅程"), None)
            .unwrap();

        let root_id = base_sess.story_nodes[0].id.clone();
        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&base_sess.id).unwrap();

            let mut n1 = make_stage_node("n1", Some(&root_id), Some("走进雨夜酒馆"), "炉火暖洋洋的。", None, None);
            n1.variables = Some(BTreeMap::from([("loc".into(), "tavern".into())]));
            let mut n2 = make_stage_node("n2", Some("n1"), Some("点一杯麦酒"), "酒保递来木杯。", None, None);
            n2.variables = Some(BTreeMap::from([("loc".into(), "tavern_bar".into())]));
            let n3 = make_stage_node("n3", Some("n2"), Some("离开酒馆"), "推门步入风雪。", None, None);
            let n_alt = make_stage_node("n_alt", Some("n1"), Some("直接上楼休息"), "木梯吱呀作响。", None, None);

            s.story_nodes.push(n1);
            s.story_nodes.push(n2);
            s.story_nodes.push(n3);
            s.story_nodes.push(n_alt);
            s.active_leaf_id = Some("n3".into());

            s.branch_summaries.insert(root_id.clone(), "序章摘要".into());
            s.branch_summaries.insert("n1".into(), "酒馆摘要".into());
            s.branch_summaries.insert("n3".into(), "风雪摘要".into());

            s.branch_history_window_anchors.insert("n1".into(), root_id.clone());
            s.branch_history_window_anchors.insert("n3".into(), "n2".into());
            s.history_window_anchor_node_id = Some("n2".into());

            s.branch_persona_dossiers.insert("n1".into(), TheaterBranchPersonaState::default());
            s.branch_persona_dossiers.insert("n3".into(), TheaterBranchPersonaState::default());

            // Kept chronicle (only covers root + n1), pruned chronicle (touches n2), empty chronicle.
            s.chronicles = vec![
                TheaterChronicleEntry {
                    id: "c_keep".into(),
                    title: "初遇".into(),
                    tier: "small".into(),
                    covered_node_ids: vec![root_id.clone(), "n1".into()],
                    start_chapter: 1,
                    end_chapter: 2,
                    content: "二人初到港口小镇。".into(),
                    hide_covered_turns: true,
                    enabled: true,
                    created_at: Utc::now().to_rfc3339(),
                },
                TheaterChronicleEntry {
                    id: "c_drop_pruned".into(),
                    title: "酒馆后段".into(),
                    tier: "small".into(),
                    covered_node_ids: vec!["n1".into(), "n2".into()],
                    start_chapter: 2,
                    end_chapter: 3,
                    content: "点酒之后发生的事。".into(),
                    hide_covered_turns: true,
                    enabled: true,
                    created_at: Utc::now().to_rfc3339(),
                },
                TheaterChronicleEntry {
                    id: "c_drop_empty".into(),
                    title: "空卷宗".into(),
                    tier: "small".into(),
                    covered_node_ids: Vec::new(),
                    start_chapter: 1,
                    end_chapter: 1,
                    content: "无节点绑定".into(),
                    hide_covered_turns: true,
                    enabled: true,
                    created_at: Utc::now().to_rfc3339(),
                },
            ];

            s.hidden_turn_ids = vec![
                format!("user_n1"),
                "n1".into(),
                format!("user_n3"),
                "n_alt".into(),
            ];

            s.chat_metadata.insert(
                "catgod_oracle".into(),
                json!({
                    "ledger": {
                        "schema": 4,
                        "floors": {
                            "0": { "ok": true },
                            "1": { "ok": true },
                            "2": { "ok": true },
                            "5": { "stale": true }
                        }
                    }
                }),
            );
            s.rebuild_active_turns();
            mgr.save_single_session(&mut cat, &base_sess.id).unwrap();
        }

        // Fork at `n1`: path is `[root_id, "n1"]` (turns: root stage + user_n1 + n1 stage = 3 turns).
        let forked = mgr
            .fork_session_at_node(&base_sess.id, "n1", Some("酒馆支线".into()))
            .unwrap();
        assert_ne!(forked.id, base_sess.id);
        assert_eq!(forked.title, "酒馆支线");
        assert_eq!(forked.active_leaf_id.as_deref(), Some("n1"));
        assert_eq!(forked.story_nodes.len(), 2);
        assert_eq!(forked.turns.len(), 3);
        assert_eq!(forked.story_summary, "酒馆摘要");
        assert_eq!(forked.variables.get("loc").map(String::as_str), Some("tavern"));

        // Branch-scoped maps must exclude pruned nodes `n2`, `n3`, `n_alt`.
        assert!(!forked.branch_summaries.contains_key("n3"));
        assert!(!forked.branch_history_window_anchors.contains_key("n3"));
        assert_eq!(
            forked.history_window_anchor_node_id.as_deref(),
            Some(root_id.as_str())
        );
        assert!(forked.branch_persona_dossiers.contains_key("n1"));
        assert!(!forked.branch_persona_dossiers.contains_key("n3"));

        // Only `c_keep` survives.
        let chronicle_ids: Vec<&str> = forked.chronicles.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(chronicle_ids, vec!["c_keep"]);

        // Hidden turn IDs must keep `user_n1` and `n1`, dropping `user_n3` and `n_alt`.
        assert_eq!(forked.hidden_turn_ids, vec!["user_n1", "n1"]);

        // CatGod floor ledger must prune floor "5" (>= 3) while keeping floors < 3.
        let floors = forked
            .chat_metadata
            .get("catgod_oracle")
            .and_then(|v| v.pointer("/ledger/floors"))
            .and_then(Value::as_object)
            .unwrap();
        assert!(floors.contains_key("0"));
        assert!(floors.contains_key("2"));
        assert!(!floors.contains_key("5"));

        // Original session must remain intact on disk and in RAM.
        let reloaded = TheaterManager::new(&root_dir);
        let orig = reloaded.get_session(&base_sess.id).unwrap();
        assert_eq!(orig.story_nodes.len(), 5);
        let forked_reloaded = reloaded.get_session(&forked.id).unwrap();
        assert_eq!(forked_reloaded.story_nodes.len(), 2);

        let _ = std::fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn jsonl_export_and_import_roundtrip_preserves_swipes_stat_data_hidden_and_metadata() {
        let root_dir = std::env::temp_dir().join(format!(
            "elaina_archive_jsonl_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root_dir);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("星夜存档"), None)
            .unwrap();
        let root_id = sess.story_nodes[0].id.clone();

        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            s.story_nodes[0].stat_data = Some(json!({ "hp": 100 }));
            s.story_nodes[0].stage_turn.stat_data = Some(json!({ "hp": 100 }));

            // Two sibling swipes sharing (root_id, Some("打听消息"))
            let swipe_a = make_stage_node(
                "n_swipe_a",
                Some(&root_id),
                Some("打听消息"),
                "第一版回复：旅店老板摇摇头。",
                Some("<game>第一版回复：旅店老板摇摇头。</game>"),
                Some(json!({ "gold": 50 })),
            );
            let swipe_b = make_stage_node(
                "n_swipe_b",
                Some(&root_id),
                Some("打听消息"),
                "第二版回复：旅店老板压低了声音。",
                Some("<think>思考</think>第二版回复：旅店老板压低了声音。"),
                Some(json!({ "gold": 80, "clue": "tower" })),
            );
            s.story_nodes.push(swipe_a);
            s.story_nodes.push(swipe_b);
            s.active_leaf_id = Some("n_swipe_b".into());
            s.hidden_turn_ids = vec!["user_n_swipe_b".into()];
            s.chat_metadata.insert("custom_flag".into(), json!("ok"));
            s.rebuild_active_turns();
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }

        let exported = mgr.export_session_jsonl(&sess.id).unwrap();
        let filename = exported["filename"].as_str().unwrap();
        assert!(filename.ends_with(".jsonl"));
        assert_eq!(exported["turnCount"].as_u64(), Some(3)); // greeting + user + assistant
        let content = exported["content"].as_str().unwrap();
        let lines: Vec<Value> = content
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0]["chat_metadata"]["custom_flag"], "ok");
        assert_eq!(lines[2]["is_user"], true);
        assert_eq!(lines[2]["is_system"], true);
        assert_eq!(lines[3]["swipe_id"], 1);
        assert_eq!(lines[3]["swipes"].as_array().unwrap().len(), 2);
        assert_eq!(lines[3]["variables"][0]["stat_data"]["gold"], 50);
        assert_eq!(lines[3]["variables"][1]["stat_data"]["gold"], 80);

        // Import back into a fresh session.
        let imported = mgr
            .import_session_jsonl(BUILTIN_ELAINA_CARD_ID, content, Some("还原存档".into()))
            .unwrap();
        assert_eq!(imported.title, "还原存档");
        assert_eq!(imported.chat_metadata.get("custom_flag"), Some(&json!("ok")));
        // 1 root + 2 sibling swipes = 3 story nodes.
        assert_eq!(imported.story_nodes.len(), 3);
        let active_leaf_id = imported.active_leaf_id.clone().unwrap();
        let active_node = imported
            .story_nodes
            .iter()
            .find(|n| n.id == active_leaf_id)
            .unwrap();
        assert_eq!(
            active_node.stat_data,
            Some(json!({ "gold": 80, "clue": "tower" }))
        );
        assert_eq!(active_node.stage_turn.thinking_text.as_deref(), Some("思考"));
        assert!(active_node.stage_turn.beats[0]
            .display_text
            .contains("第二版回复"));
        assert!(imported
            .hidden_turn_ids
            .contains(&format!("user_{active_leaf_id}")));

        // Verify consecutive user lines resilience.
        let consecutive_jsonl = concat!(
            "{\"user_name\":\"旅人\",\"character_name\":\"伊蕾娜\",\"chat_metadata\":{}}\n",
            "{\"name\":\"旅人\",\"is_user\":true,\"is_system\":false,\"mes\":\"第一句\"}\n",
            "{\"name\":\"旅人\",\"is_user\":true,\"is_system\":false,\"mes\":\"第二句\"}\n",
            "{\"name\":\"伊蕾娜\",\"is_user\":false,\"is_system\":false,\"mes\":\"收到啦。\"}\n"
        );
        let res = mgr
            .import_session_jsonl(BUILTIN_ELAINA_CARD_ID, consecutive_jsonl, None)
            .unwrap();
        assert_eq!(res.story_nodes.len(), 2);
        assert_eq!(res.story_nodes[0].user_input.as_deref(), Some("第一句"));
        assert_eq!(res.story_nodes[1].user_input.as_deref(), Some("第二句"));

        let _ = std::fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn light_novel_export_strips_widgets_and_embeds_images_for_markdown_and_html() {
        let root_dir = std::env::temp_dir().join(format!(
            "elaina_archive_ln_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root_dir);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("灰之魔女旅记"), None)
            .unwrap();
        let root_id = sess.story_nodes[0].id.clone();

        // Create a real tiny 1x1 PNG on disk under project_root so HTML base64 embedding runs.
        let cg_dir = root_dir.join("Data").join("Theater").join("CG");
        std::fs::create_dir_all(&cg_dir).unwrap();
        let cg_file = cg_dir.join("chapter1.png");
        let tiny_png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        std::fs::write(&cg_file, tiny_png).unwrap();

        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            let dirty_prose = concat!(
                "<think>内部推演内容不应出现</think>\n",
                "<style>.hud { color: red; }</style>\n",
                "细雨敲打着异国旅店的玻璃窗，壁炉里的松木轻轻噼啪作响。\n\n",
                "<div class=\"status-panel\"><div>HP: 100</div></div>\n",
                "<StatusPlaceHolderImpl/>\n",
                "<UpdateVariable>_.set('gold', 99)</UpdateVariable>"
            );
            let mut n1 = make_stage_node(
                "ln_n1",
                Some(&root_id),
                Some("推开木门走进旅店"),
                dirty_prose,
                Some(dirty_prose),
                None,
            );
            n1.stage_turn.cg_path = Some(cg_file.to_string_lossy().to_string());
            n1.stage_turn.inline_illustrations.push(TheaterInlineIllustration {
                id: "ill_1".into(),
                anchor_text: "细雨".into(),
                title: Some("雨夜窗棂".into()),
                prompt: "rain window".into(),
                size: None,
                layout_json: None,
                image_path: Some("Data/Theater/CG/chapter1.png".into()),
                status: "ready".into(),
                error: None,
            });
            s.story_nodes.push(n1);
            s.active_leaf_id = Some("ln_n1".into());
            s.rebuild_active_turns();
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }

        // 1. Markdown export
        let md_res = mgr.export_session_light_novel(&sess.id, "markdown").unwrap();
        assert_eq!(md_res["format"], "markdown");
        assert!(md_res["filename"].as_str().unwrap().ends_with(".md"));
        assert_eq!(md_res["chapterCount"], 2);
        assert_eq!(md_res["imageCount"], 2);
        let md_text = md_res["content"].as_str().unwrap();
        assert!(md_text.contains("细雨敲打着异国旅店的玻璃窗"));
        assert!(!md_text.contains("内部推演内容不应出现"));
        assert!(!md_text.contains("<style>"));
        assert!(!md_text.contains("status-panel"));
        assert!(!md_text.contains("StatusPlaceHolderImpl"));
        assert!(!md_text.contains("UpdateVariable"));
        assert!(md_text.contains("Data/Theater/CG/chapter1.png"));

        // 2. Standalone HTML export
        let html_res = mgr.export_session_light_novel(&sess.id, "html").unwrap();
        assert_eq!(html_res["format"], "html");
        assert!(html_res["filename"].as_str().unwrap().ends_with(".html"));
        assert_eq!(html_res["imageCount"], 2);
        let html_text = html_res["content"].as_str().unwrap();
        assert!(html_text.starts_with("<!DOCTYPE html>"));
        assert!(html_text.contains("细雨敲打着异国旅店的玻璃窗"));
        assert!(!html_text.contains("内部推演内容不应出现"));
        assert!(!html_text.contains("status-panel"));
        assert!(!html_text.contains("StatusPlaceHolderImpl"));
        assert!(html_text.contains("data:image/png;base64,"));

        let _ = std::fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn turn_attachments_save_load_and_update_session_cast_enforce_safety_bounds() {
        let root_dir = std::env::temp_dir().join(format!(
            "elaina_attachments_cast_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root_dir);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("附件与卡司测试"), None)
            .unwrap();

        // 1x1 PNG data URL
        let tiny_png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let png_url = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(tiny_png)
        );

        let saved = mgr
            .save_turn_attachments(&sess.id, &[png_url.clone()])
            .unwrap();
        assert_eq!(saved.len(), 1);
        assert!(saved[0].starts_with("Data/Theater/Attachments/"));
        assert!(saved[0].ends_with(".png"));

        // Reload roundtrip
        let reloaded_url = mgr.load_attachment_data_url(&saved[0]).unwrap();
        assert_eq!(reloaded_url, png_url);

        // Path traversal rejected
        assert!(mgr
            .load_attachment_data_url("Data/Theater/Attachments/../../catalog_meta.json")
            .is_none());
        assert!(mgr.load_attachment_data_url("C:\\Windows\\win.ini").is_none());

        // Reject > 4 attachments
        assert!(mgr
            .save_turn_attachments(
                &sess.id,
                &[
                    png_url.clone(),
                    png_url.clone(),
                    png_url.clone(),
                    png_url.clone(),
                    png_url.clone(),
                ],
            )
            .is_err());

        // Reject spoofed non-image bytes
        assert!(mgr
            .save_turn_attachments(&sess.id, &["data:image/png;base64,SGVsbG8=".into()])
            .is_err());

        // Attach to node and verify rebuild_active_turns propagates to user turn
        let root_id = sess.story_nodes[0].id.clone();
        mgr.set_turn_attachments_on_node(&sess.id, &root_id, saved.clone())
            .unwrap();
        let after_att = mgr.get_session(&sess.id).unwrap();
        assert_eq!(after_att.turns[0].role, "user");
        assert_eq!(after_att.turns[0].user_attachments, saved);

        // Guest cast filtering: add 4 valid guest cards, verify primary + nonexistent dropped & capped at 3.
        for i in 1..=4 {
            let c: CharacterCard = serde_json::from_value(json!({
                "id": format!("guest_{i}"),
                "name": format!("客串角色{i}"),
                "description": "bio",
                "firstMes": "hi"
            }))
            .unwrap();
            mgr.save_authored_card(c, None).unwrap();
        }
        let cast_updated = mgr
            .update_session_cast(
                &sess.id,
                Some(vec![
                    BUILTIN_ELAINA_CARD_ID.into(),
                    "nonexistent".into(),
                    "guest_1".into(),
                    "guest_2".into(),
                    "guest_2".into(),
                    "guest_3".into(),
                    "guest_4".into(),
                ]),
                Some(BTreeMap::from([
                    ("酒保".into(), "zm_yunxi".into()),
                    (" ".into(), "zf_xiaoxiao".into()),
                ])),
            )
            .unwrap();
        assert_eq!(
            cast_updated.guest_card_ids,
            vec!["guest_1", "guest_2", "guest_3"]
        );
        assert_eq!(cast_updated.speaker_voice_map.len(), 1);
        assert_eq!(
            cast_updated.speaker_voice_map.get("酒保").map(String::as_str),
            Some("zm_yunxi")
        );

        let _ = std::fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn jsonl_export_strips_mind_journal_and_private_implicit_hypotheses() {
        use crate::domain::stage::{
            TheaterMindActorRef, TheaterMindAwarenessKind, TheaterMindDelta, TheaterMindDeltaOp,
            TheaterMindEvidenceRef, TheaterMindJournal, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        };

        let root_dir = std::env::temp_dir().join(format!(
            "elaina_archive_mind_strip_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root_dir);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("意识隔离导出测试"), None)
            .unwrap();
        let root_id = sess.story_nodes[0].id.clone();

        let private_hypothesis = "PRIVATE_UNCONSCIOUS_HYPOTHESIS_暗中畏惧失权才强迫拆阅密信";
        {
            let mut cat = mgr.lock_catalog();
            let s = cat.sessions.get_mut(&sess.id).unwrap();
            s.mind_journal = Some(TheaterMindJournal {
                schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
                actors: vec![TheaterMindActorRef {
                    actor_id: "actor_steward".into(),
                    author_entity_id: None,
                    canonical_name: "林管家".into(),
                    aliases: vec![],
                    source: "card".into(),
                    first_seen_node_id: Some(root_id.clone()),
                }],
                evidence: vec![TheaterMindEvidenceRef {
                    id: "ev_priv_1".into(),
                    kind: "scene".into(),
                    source_id: format!("node:{root_id}"),
                    source_revision: "1".into(),
                    node_id: Some(root_id.clone()),
                    scope: "scene".into(),
                    owner: "actor_steward".into(),
                    excerpt: "在餐桌上习惯性拆信。".into(),
                    invalidated: false,
                }],
                deltas: vec![TheaterMindDelta {
                    id: "d_priv_1".into(),
                    node_id: root_id.clone(),
                    actor_id: "actor_steward".into(),
                    base_revision: 0,
                    revision: 1,
                    ops: vec![TheaterMindDeltaOp::ProposeInterpretation {
                        interpretation_id: "interp_priv_1".into(),
                        hypothesis: private_hypothesis.into(),
                        alternatives: vec!["纯粹职业肌肉记忆".into()],
                        support_evidence_ids: vec!["ev_priv_1".into()],
                        counter_evidence_ids: vec![],
                        awareness: TheaterMindAwarenessKind::ImplicitHypothesis,
                        director_only: true,
                    }],
                    request_id: "req_priv_1".into(),
                    origin: "analyzer".into(),
                    source_fingerprint: None,
                    created_at: 100,
                }],
                conflicts: Vec::new(),
                applied_request_ids: vec!["req_priv_1".into()],
                settled_agenda_keys: Vec::new(),
                revision: 1,
                last_error: None,
            });
            // Defensive check: even if stale chat_metadata somehow held a mindJournal key, strip it.
            s.chat_metadata
                .insert("mindJournal".into(), json!({ "leak": private_hypothesis }));
            s.chat_metadata
                .insert("mind_journal".into(), json!({ "leak2": private_hypothesis }));
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }

        let exported = mgr.export_session_jsonl(&sess.id).unwrap();
        let content = exported["content"].as_str().unwrap();
        assert!(
            !content.contains("mindJournal") && !content.contains("mind_journal"),
            "exported JSONL must never emit mind_journal / mindJournal keys"
        );
        assert!(
            !content.contains(private_hypothesis) && !content.contains("interp_priv_1"),
            "exported JSONL must never leak private ImplicitHypothesis analysis text"
        );

        let _ = std::fs::remove_dir_all(&root_dir);
    }
}
