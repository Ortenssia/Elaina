//! Single-pass, non-backtracking SillyTavern CBS (Curly Braced Syntax) macro expander.
//!
//! Supports `{{char}}`, `{{user}}`, `{{pick::A::B}}`, `{{random::A::B}}`,
//! `{{roll:NdM}}`, `{{roll::NdM}}`, `{{roll NdM}}`, `{{lastGenerationType}}`,
//! `{{// comment}}`, `{{time}}`, `{{date}}`, `{{newline}}`,
//! `{{trim}}`, `{{lastUserMessage}}`, `{{lastCharMessage}}`, and stateful
//! local/global variables (`{{setvar::k::v}}`, `{{getvar::k}}`, `{{addvar::k::n}}`,
//! `{{incvar::k}}`, `{{decvar::k}}`, `{{setglobalvar::k::v}}`, `{{getglobalvar::k}}`).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use crate::domain::memory::semantic::stable_text_hash;
use crate::service::performance::mvu_engine::{format_stat_data_for_prompt, get_stat_data_path};

pub struct CbsContext<'a> {
    pub char_name: &'a str,
    pub user_name: &'a str,
    pub session_id: &'a str,
    pub turn_index: usize,
}

#[derive(Debug, Clone, Default)]
pub struct CbsMacroExtras<'a> {
    pub last_message_id: Option<usize>,
    pub user_avatar_path: &'a str,
    pub outlets: Option<&'a HashMap<String, String>>,
    pub consumed_outlets: Option<&'a RefCell<HashSet<String>>>,
    pub idle_duration: &'a str,
    pub char_description: &'a str,
    pub char_personality: &'a str,
    pub char_scenario: &'a str,
    pub mes_examples: &'a str,
    pub user_persona: &'a str,
    pub original: &'a str,
}

pub struct CbsRuntimeState<'a> {
    pub local_vars: &'a mut BTreeMap<String, String>,
    pub card_vars: Option<&'a BTreeMap<String, String>>,
    pub global_vars: &'a mut BTreeMap<String, String>,
    pub last_user_message: &'a str,
    pub last_char_message: &'a str,
    pub stat_data: Option<&'a Value>,
    pub generation_type: &'a str,
    pub model_name: &'a str,
}

const MAX_MACRO_NESTING_DEPTH: usize = 8;

/// Expand high-frequency SillyTavern CBS macros while preserving unknown tokens verbatim.
pub fn expand_cbs_macros(input: &str, ctx: &CbsContext<'_>) -> String {
    let mut local = BTreeMap::new();
    let mut global = BTreeMap::new();
    let mut state = CbsRuntimeState {
        local_vars: &mut local,
        card_vars: None,
        global_vars: &mut global,
        last_user_message: "",
        last_char_message: "",
        stat_data: None,
        generation_type: "normal",
        model_name: "",
    };
    expand_cbs_macros_stateful(input, ctx, &mut state)
}

/// Stateful CBS expansion supporting SillyTavern local and global variable macros.
pub fn expand_cbs_macros_stateful(
    input: &str,
    ctx: &CbsContext<'_>,
    state: &mut CbsRuntimeState<'_>,
) -> String {
    let mut roll_seq = 0usize;
    expand_cbs_macros_stateful_with_seq(input, ctx, state, &mut roll_seq)
}

/// Stateful CBS expansion with a caller-supplied per-turn occurrence counter so repeated
/// `{{roll ...}}`, `{{dN}}`, and `{{random::...}}` calls within the same turn produce distinct rolls.
pub fn expand_cbs_macros_stateful_with_seq(
    input: &str,
    ctx: &CbsContext<'_>,
    state: &mut CbsRuntimeState<'_>,
    roll_seq: &mut usize,
) -> String {
    let extras = CbsMacroExtras::default();
    expand_cbs_macros_stateful_with_extras(input, ctx, state, &extras, roll_seq)
}

/// Stateful CBS expansion with full SillyTavern prompt context (`{{outlet::name}}`,
/// `{{description}}`, `{{personality}}`, `{{scenario}}`, `{{mesExamples}}`, `{{persona}}`,
/// `{{original}}`, `{{lastMessageId}}`, `{{userAvatarPath}}`, `{{idle_duration}}`, etc.).
pub fn expand_cbs_macros_stateful_with_extras(
    input: &str,
    ctx: &CbsContext<'_>,
    state: &mut CbsRuntimeState<'_>,
    extras: &CbsMacroExtras<'_>,
    roll_seq: &mut usize,
) -> String {
    let expanded = expand_cbs_macros_inner(input, ctx, state, extras, roll_seq, 0);
    expand_legacy_angle_macros(expanded, ctx)
}

/// Expand legacy SillyTavern exact `<user>` and `<char>` angle-bracket macros (case-insensitive)
/// without touching HTML tags or attributes such as `<user-card>`, `<user class="x">`, or `</user>`.
fn expand_legacy_angle_macros(input: String, ctx: &CbsContext<'_>) -> String {
    if !input.contains('<') {
        return input;
    }
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut last_copy = 0usize;
    let mut out: Option<String> = None;

    while i + 6 <= len {
        if bytes[i] == b'<' {
            let slice = &bytes[i..i + 6];
            let replacement = if slice.eq_ignore_ascii_case(b"<user>") {
                Some(ctx.user_name)
            } else if slice.eq_ignore_ascii_case(b"<char>") {
                Some(ctx.char_name)
            } else {
                None
            };
            if let Some(val) = replacement {
                let buf = out.get_or_insert_with(|| String::with_capacity(len));
                buf.push_str(&input[last_copy..i]);
                buf.push_str(val);
                i += 6;
                last_copy = i;
                continue;
            }
        }
        i += 1;
    }

    match out {
        Some(mut buf) => {
            buf.push_str(&input[last_copy..]);
            buf
        }
        None => input,
    }
}

fn find_balanced_macro_end(after_open: &str) -> Option<usize> {
    let bytes = after_open.as_bytes();
    let mut depth = 1usize;
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' {
            depth += 1;
            i += 2;
            continue;
        }
        if bytes[i] == b'}' && bytes[i + 1] == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    None
}

fn strip_block_macro_header<'a>(token: &'a str, tag: &str) -> Option<&'a str> {
    let rest = strip_macro_prefix(token, tag)?;
    if let Some(after_colons) = rest.strip_prefix("::") {
        Some(after_colons.trim())
    } else if rest.is_empty() {
        Some("")
    } else if rest.chars().next().is_some_and(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

/// Match a Macro 2.0 block-macro opener with or without leading `#`:
/// - `{{#if ...}}` and `{{if ...}}` (always treated as block openers)
/// - `{{#setvar key}}` and `{{setvar key}}` (and `setglobalvar` / `addvar` / `addglobalvar`),
///   excluding inline two-argument forms such as `{{setvar::key::value}}` so inline mutations
///   nested inside a block macro never skew block depth matching.
fn strip_block_open_header<'a>(token: &'a str, tag: &str) -> Option<&'a str> {
    let hash_tag = format!("#{tag}");
    if let Some(arg) = strip_block_macro_header(token, &hash_tag) {
        return Some(arg);
    }
    let rest = strip_macro_prefix(token, tag)?;
    if let Some(after_colons) = rest.strip_prefix("::") {
        if !tag.eq_ignore_ascii_case("if") && after_colons.contains("::") {
            // Inline `{{setvar::k::v}}` / `{{addvar::k::n}}`, not a block opener.
            return None;
        }
        Some(after_colons.trim())
    } else if rest.is_empty() {
        Some("")
    } else if rest.chars().next().is_some_and(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

/// Find the matching `{{/<tag>}}` for a block macro starting right after the opening `}}`,
/// respecting nested `{{#<tag>...}}`/`{{<tag>...}}` blocks and balanced inner `{{...}}` macros.
/// Returns `(body_slice, remaining_after_close)`.
fn find_matching_block_close<'a>(after_open_tag: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    let close_token = format!("/{tag}");
    let mut depth = 1usize;
    let mut cursor = 0usize;

    while let Some(rel_start) = after_open_tag[cursor..].find("{{") {
        let abs_start = cursor + rel_start;
        let inner_after = &after_open_tag[abs_start + 2..];
        let Some(inner_end) = find_balanced_macro_end(inner_after) else {
            break;
        };
        let tok = inner_after[..inner_end].trim();
        let after_tok = abs_start + 2 + inner_end + 2;
        if strip_block_open_header(tok, tag).is_some() {
            depth += 1;
        } else if tok.eq_ignore_ascii_case(&close_token) {
            depth -= 1;
            if depth == 0 {
                return Some((&after_open_tag[..abs_start], &after_open_tag[after_tok..]));
            }
        }
        cursor = after_tok;
    }
    None
}

/// Split an `{{#if ...}}` / `{{if ...}}` body at the top-level `{{else}}`
/// (depth 0 with respect to nested `{{#if}}` and `{{if}}`).
fn split_top_level_else(body: &str) -> (&str, Option<&str>) {
    let mut depth = 0usize;
    let mut cursor = 0usize;
    while let Some(rel_start) = body[cursor..].find("{{") {
        let abs_start = cursor + rel_start;
        let inner_after = &body[abs_start + 2..];
        let Some(inner_end) = find_balanced_macro_end(inner_after) else {
            break;
        };
        let tok = inner_after[..inner_end].trim();
        let after_tok = abs_start + 2 + inner_end + 2;
        if strip_block_open_header(tok, "if").is_some() {
            depth += 1;
        } else if tok.eq_ignore_ascii_case("/if") {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && tok.eq_ignore_ascii_case("else") {
            return (&body[..abs_start], Some(&body[after_tok..]));
        }
        cursor = after_tok;
    }
    (body, None)
}

fn is_cbs_condition_truthy(cond: &str) -> bool {
    let trimmed = cond.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some((lhs, rhs)) = trimmed.split_once("!=") {
        return lhs.trim().trim_matches(['"', '\'']) != rhs.trim().trim_matches(['"', '\'']);
    }
    if let Some((lhs, rhs)) = trimmed.split_once("==") {
        return lhs.trim().trim_matches(['"', '\'']) == rhs.trim().trim_matches(['"', '\'']);
    }
    !matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "false" | "0" | "null" | "undefined" | "no" | "off" | "nan"
    )
}

fn expand_cbs_macros_inner(
    input: &str,
    ctx: &CbsContext<'_>,
    state: &mut CbsRuntimeState<'_>,
    extras: &CbsMacroExtras<'_>,
    roll_seq: &mut usize,
    depth: usize,
) -> String {
    if !input.contains("{{") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let mut trim_next = false;

    while let Some(start) = rest.find("{{") {
        let prefix = &rest[..start];
        if trim_next {
            out.push_str(prefix.trim_start());
            trim_next = false;
        } else {
            out.push_str(prefix);
        }
        let after_open = &rest[start + 2..];
        let Some(end) = find_balanced_macro_end(after_open) else {
            // No matching balanced `}}`: emit literal `{{` and continue scanning so inner
            // balanced macros after an unclosed `{{` still expand cleanly.
            out.push_str("{{");
            rest = after_open;
            continue;
        };
        let raw_inner = &after_open[..end];
        let after_macro = &after_open[end + 2..];
        if raw_inner.trim_start().starts_with("//") {
            // Comment macro `{{// ...}}` (including nested `{{user}}` examples inside comment):
            // strip the entire balanced comment span without evaluating its contents.
            rest = after_macro;
            continue;
        }
        let expanded_inner = if raw_inner.contains("{{") && depth < MAX_MACRO_NESTING_DEPTH {
            expand_cbs_macros_inner(raw_inner, ctx, state, extras, roll_seq, depth + 1)
        } else {
            raw_inner.to_string()
        };
        let token = expanded_inner.trim();

        // SillyTavern Macro 2.0 block macros (`{{#if ...}}` / `{{if ...}}...{{else}}...{{/if}}`
        // and `{{#setvar key}}` / `{{setvar key}}...{{/setvar}}`, used heavily by Prime-1.18 / 命定之诗
        // & 命定·织梦 v1.0.0).
        if let Some(cond_expr) = strip_block_open_header(token, "if") {
            if let Some((body, after_close)) = find_matching_block_close(after_macro, "if") {
                let (then_branch, else_branch) = split_top_level_else(body);
                let chosen = if is_cbs_condition_truthy(cond_expr) {
                    Some(then_branch)
                } else {
                    else_branch
                };
                if let Some(branch) = chosen {
                    if depth < MAX_MACRO_NESTING_DEPTH {
                        let rendered =
                            expand_cbs_macros_inner(branch, ctx, state, extras, roll_seq, depth + 1);
                        out.push_str(&rendered);
                    } else {
                        out.push_str(branch);
                    }
                }
                rest = after_close;
                continue;
            }
        }
        let mut handled_block_var = false;
        for (block_tag, is_global, is_add) in [
            ("setvar", false, false),
            ("setglobalvar", true, false),
            ("addvar", false, true),
            ("addglobalvar", true, true),
        ] {
            if let Some(var_name) = strip_block_open_header(token, block_tag) {
                if let Some((body, after_close)) = find_matching_block_close(after_macro, block_tag)
                {
                    let val = if depth < MAX_MACRO_NESTING_DEPTH {
                        expand_cbs_macros_inner(body, ctx, state, extras, roll_seq, depth + 1)
                    } else {
                        body.to_string()
                    };
                    let key = var_name.trim();
                    if !key.is_empty() {
                        let map = if is_global {
                            &mut *state.global_vars
                        } else {
                            &mut *state.local_vars
                        };
                        if is_add {
                            apply_addvar(map, key, val.trim());
                        } else {
                            map.insert(key.to_string(), val);
                        }
                    }
                    rest = after_close;
                    trim_next = false;
                    handled_block_var = true;
                    break;
                }
            }
        }
        if handled_block_var {
            continue;
        }

        if token.eq_ignore_ascii_case("trim") {
            let trimmed_len = out.trim_end().len();
            out.truncate(trimmed_len);
            trim_next = true;
        } else if let Some(replacement) = evaluate_macro_token(token, ctx, state, extras, roll_seq)
        {
            out.push_str(&replacement);
        } else {
            out.push_str("{{");
            out.push_str(&expanded_inner);
            out.push_str("}}");
        }
        rest = after_macro;
    }
    if trim_next {
        out.push_str(rest.trim_start());
    } else {
        out.push_str(rest);
    }
    out
}

fn evaluate_macro_token(
    token: &str,
    ctx: &CbsContext<'_>,
    state: &mut CbsRuntimeState<'_>,
    extras: &CbsMacroExtras<'_>,
    roll_seq: &mut usize,
) -> Option<String> {
    if token.starts_with("//") {
        return Some(String::new());
    }
    if token.eq_ignore_ascii_case("char") || token.eq_ignore_ascii_case("charIfNotGroup") {
        return Some(ctx.char_name.to_string());
    }
    if token.eq_ignore_ascii_case("destined_prompt_noise")
        || token.eq_ignore_ascii_case("general_prompt_noise")
        || token.eq_ignore_ascii_case("else")
        || token.eq_ignore_ascii_case("/if")
    {
        return Some(String::new());
    }
    if token.eq_ignore_ascii_case("user") {
        return Some(ctx.user_name.to_string());
    }
    if token.eq_ignore_ascii_case("newline") {
        return Some("\n".to_string());
    }
    if token.eq_ignore_ascii_case("time") {
        return Some(chrono::Local::now().format("%H:%M").to_string());
    }
    if token.eq_ignore_ascii_case("isotime") {
        return Some(chrono::Local::now().format("%H:%M:%S").to_string());
    }
    if token.eq_ignore_ascii_case("date") || token.eq_ignore_ascii_case("isodate") {
        return Some(chrono::Local::now().format("%Y-%m-%d").to_string());
    }
    if token.eq_ignore_ascii_case("weekday") {
        return Some(chrono::Local::now().format("%A").to_string());
    }
    if token.eq_ignore_ascii_case("lastMessageId") {
        return Some(extras.last_message_id.unwrap_or(ctx.turn_index).to_string());
    }
    if token.eq_ignore_ascii_case("userAvatarPath") {
        return Some(extras.user_avatar_path.to_string());
    }
    if token.eq_ignore_ascii_case("idle_duration") {
        let dur = if extras.idle_duration.trim().is_empty() {
            "0 seconds"
        } else {
            extras.idle_duration.trim()
        };
        return Some(dur.to_string());
    }
    if token.eq_ignore_ascii_case("description") {
        return Some(extras.char_description.to_string());
    }
    if token.eq_ignore_ascii_case("personality") {
        return Some(extras.char_personality.to_string());
    }
    if token.eq_ignore_ascii_case("scenario") {
        return Some(extras.char_scenario.to_string());
    }
    if token.eq_ignore_ascii_case("mesExamples") || token.eq_ignore_ascii_case("mes_examples") {
        return Some(extras.mes_examples.to_string());
    }
    if token.eq_ignore_ascii_case("persona") {
        return Some(extras.user_persona.to_string());
    }
    if token.eq_ignore_ascii_case("original") {
        return Some(extras.original.to_string());
    }
    if let Some(outlet_key) = strip_macro_prefix(token, "outlet::") {
        let target = outlet_key.trim();
        let lower = target.to_ascii_lowercase();
        let val = extras.outlets.and_then(|map| {
            map.get(target)
                .or_else(|| map.get(&lower))
                .cloned()
                .or_else(|| {
                    map.iter()
                        .find(|(k, _)| k.trim().to_ascii_lowercase() == lower)
                        .map(|(_, v)| v.clone())
                })
        });
        if val.is_some() && !lower.is_empty() {
            if let Some(consumed) = extras.consumed_outlets {
                consumed.borrow_mut().insert(lower);
            }
        }
        return Some(val.unwrap_or_default());
    }
    if token.eq_ignore_ascii_case("lastUserMessage") {
        return Some(state.last_user_message.to_string());
    }
    if token.eq_ignore_ascii_case("lastCharMessage") {
        return Some(state.last_char_message.to_string());
    }
    if token.eq_ignore_ascii_case("lastMessage") {
        let is_continue = state.generation_type.trim().eq_ignore_ascii_case("continue");
        let msg = if is_continue {
            if !state.last_char_message.is_empty() {
                state.last_char_message
            } else {
                state.last_user_message
            }
        } else if !state.last_user_message.is_empty() {
            state.last_user_message
        } else {
            state.last_char_message
        };
        return Some(msg.to_string());
    }
    if token.eq_ignore_ascii_case("lastGenerationType") {
        let gen = if state.generation_type.trim().is_empty() {
            "normal"
        } else {
            state.generation_type.trim()
        };
        return Some(gen.to_string());
    }
    if token.eq_ignore_ascii_case("model") {
        return Some(state.model_name.to_string());
    }
    if token.eq_ignore_ascii_case("isMobile") {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        return Some("true".to_string());
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        return Some("false".to_string());
    }

    // MVU message variable macros: {{format_message_variable::stat_data}} / {{get_message_variable::...}}
    if let Some(arg) = strip_macro_prefix(token, "format_message_variable::") {
        let path = arg.trim();
        let Some(root) = state.stat_data else {
            return Some(String::new());
        };
        if path.is_empty() || path.eq_ignore_ascii_case("stat_data") {
            return Some(format_stat_data_for_prompt(root));
        }
        let sub_path = path
            .strip_prefix("stat_data.")
            .or_else(|| path.strip_prefix("stat_data/"))
            .unwrap_or(path);
        return Some(
            get_stat_data_path(root, sub_path)
                .map(format_stat_data_for_prompt)
                .unwrap_or_default(),
        );
    }
    if let Some(arg) = strip_macro_prefix(token, "get_message_variable::") {
        let path = arg.trim();
        let Some(root) = state.stat_data else {
            return Some(String::new());
        };
        if path.is_empty() || path.eq_ignore_ascii_case("stat_data") {
            return Some(serde_json::to_string(root).unwrap_or_default());
        }
        let sub_path = path
            .strip_prefix("stat_data.")
            .or_else(|| path.strip_prefix("stat_data/"))
            .unwrap_or(path);
        return Some(match get_stat_data_path(root, sub_path) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            Some(Value::Null) | None => String::new(),
            Some(other) => serde_json::to_string(other).unwrap_or_default(),
        });
    }

    // Community extension variable macros (XiaobaiX / Ny-Gemini / TRANS-AM):
    // {{xbgetvar::key}}, {{xbgetvar::key::default}}, {{xbsetvar::key::val}},
    // {{xbgetglobalvar::key}}, {{xbsetglobalvar::key::val}}, {{hasvar::key}}, {{hasglobalvar::key}}
    if let Some(args) = strip_macro_prefix(token, "xbsetvar::") {
        if let Some((k, v)) = args.split_once("::") {
            let key = k.trim();
            if !key.is_empty() {
                state.local_vars.insert(key.to_string(), v.to_string());
            }
            return Some(String::new());
        }
    }
    if let Some(args) = strip_macro_prefix(token, "xbsetglobalvar::") {
        if let Some((k, v)) = args.split_once("::") {
            let key = k.trim();
            if !key.is_empty() {
                state.global_vars.insert(key.to_string(), v.to_string());
            }
            return Some(String::new());
        }
    }
    if let Some(arg) = strip_macro_prefix(token, "xbgetvar::") {
        let (k, def) = arg
            .split_once("::")
            .map(|(a, b)| (a.trim(), b))
            .unwrap_or((arg.trim(), ""));
        let val = state
            .local_vars
            .get(k)
            .filter(|v| !v.is_empty())
            .or_else(|| state.card_vars.and_then(|m| m.get(k)).filter(|v| !v.is_empty()))
            .or_else(|| state.global_vars.get(k).filter(|v| !v.is_empty()))
            .cloned()
            .unwrap_or_else(|| def.to_string());
        return Some(val);
    }
    if let Some(arg) = strip_macro_prefix(token, "xbgetglobalvar::") {
        let (k, def) = arg
            .split_once("::")
            .map(|(a, b)| (a.trim(), b))
            .unwrap_or((arg.trim(), ""));
        let val = state
            .global_vars
            .get(k)
            .filter(|v| !v.is_empty())
            .cloned()
            .unwrap_or_else(|| def.to_string());
        return Some(val);
    }
    if let Some(key) = strip_macro_prefix(token, "hasvar::") {
        let k = key.trim();
        let exists = state.local_vars.get(k).is_some_and(|v| !v.is_empty())
            || state
                .card_vars
                .and_then(|m| m.get(k))
                .is_some_and(|v| !v.is_empty());
        return Some(if exists { "true" } else { "false" }.to_string());
    }
    if let Some(key) = strip_macro_prefix(token, "hasglobalvar::") {
        let k = key.trim();
        let exists = state.global_vars.get(k).is_some_and(|v| !v.is_empty());
        return Some(if exists { "true" } else { "false" }.to_string());
    }

    // Variable macros: setvar / getvar / addvar / incvar / decvar + global variants
    if let Some(args) = strip_macro_prefix(token, "setvar::") {
        if let Some((k, v)) = args.split_once("::") {
            let key = k.trim();
            if !key.is_empty() {
                state.local_vars.insert(key.to_string(), v.to_string());
            }
            return Some(String::new());
        }
    }
    if let Some(args) = strip_macro_prefix(token, "setglobalvar::") {
        if let Some((k, v)) = args.split_once("::") {
            let key = k.trim();
            if !key.is_empty() {
                state.global_vars.insert(key.to_string(), v.to_string());
            }
            return Some(String::new());
        }
    }
    if let Some(arg) = strip_macro_prefix(token, "getvar::") {
        let (k, def) = arg
            .split_once("::")
            .map(|(a, b)| (a.trim(), b))
            .unwrap_or((arg.trim(), ""));
        return Some(
            state
                .local_vars
                .get(k)
                .filter(|v| !v.is_empty())
                .or_else(|| state.card_vars.and_then(|m| m.get(k)).filter(|v| !v.is_empty()))
                .or_else(|| state.global_vars.get(k).filter(|v| !v.is_empty()))
                .cloned()
                .unwrap_or_else(|| def.to_string()),
        );
    }
    if let Some(arg) = strip_macro_prefix(token, "getglobalvar::") {
        let (k, def) = arg
            .split_once("::")
            .map(|(a, b)| (a.trim(), b))
            .unwrap_or((arg.trim(), ""));
        return Some(
            state
                .global_vars
                .get(k)
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| def.to_string()),
        );
    }
    if let Some(args) = strip_macro_prefix(token, "addvar::") {
        if let Some((k, delta)) = args.split_once("::") {
            return Some(apply_addvar(state.local_vars, k.trim(), delta.trim()));
        }
    }
    if let Some(args) = strip_macro_prefix(token, "addglobalvar::") {
        if let Some((k, delta)) = args.split_once("::") {
            return Some(apply_addvar(state.global_vars, k.trim(), delta.trim()));
        }
    }
    if let Some(key) = strip_macro_prefix(token, "incvar::") {
        return Some(apply_step_var(state.local_vars, key.trim(), 1.0));
    }
    if let Some(key) = strip_macro_prefix(token, "decvar::") {
        return Some(apply_step_var(state.local_vars, key.trim(), -1.0));
    }
    if let Some(key) = strip_macro_prefix(token, "incglobalvar::") {
        return Some(apply_step_var(state.global_vars, key.trim(), 1.0));
    }
    if let Some(key) = strip_macro_prefix(token, "decglobalvar::") {
        return Some(apply_step_var(state.global_vars, key.trim(), -1.0));
    }

    if let Some(choices_raw) = strip_macro_prefix(token, "pick::") {
        let items: Vec<&str> = choices_raw
            .split("::")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if items.is_empty() {
            return Some(String::new());
        }
        let idx = stable_index(&format!("pick|{}|{choices_raw}", ctx.session_id), items.len());
        return Some(items[idx].to_string());
    }
    if let Some(choices_raw) = strip_macro_prefix(token, "random::") {
        let items: Vec<&str> = choices_raw
            .split("::")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if items.is_empty() {
            return Some(String::new());
        }
        let seq = *roll_seq;
        *roll_seq = roll_seq.wrapping_add(1);
        let idx = stable_index(
            &format!(
                "random|{}|{}|{seq}|{choices_raw}",
                ctx.session_id, ctx.turn_index
            ),
            items.len(),
        );
        return Some(items[idx].to_string());
    }
    if let Some(dice_raw) = strip_macro_prefix(token, "roll::")
        .or_else(|| strip_macro_prefix(token, "roll:"))
        .or_else(|| {
            strip_macro_prefix(token, "roll")
                .filter(|rest| rest.chars().next().is_some_and(char::is_whitespace))
        })
    {
        let seq = *roll_seq;
        *roll_seq = roll_seq.wrapping_add(1);
        return roll_dice(dice_raw.trim(), ctx, seq).map(|total| total.to_string());
    }
    // Shorthand dice macros such as {{d100}}, {{d20}}, {{d6}}
    if let Some(rest) = token
        .strip_prefix('d')
        .or_else(|| token.strip_prefix('D'))
    {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            let seq = *roll_seq;
            *roll_seq = roll_seq.wrapping_add(1);
            return roll_dice(&format!("1d{rest}"), ctx, seq).map(|total| total.to_string());
        }
    }
    None
}

fn apply_addvar(vars: &mut BTreeMap<String, String>, key: &str, delta: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    let current = vars.get(key).cloned().unwrap_or_default();
    if let (Ok(lhs), Ok(rhs)) = (
        if current.trim().is_empty() {
            Ok(0.0_f64)
        } else {
            current.trim().parse::<f64>()
        },
        delta.parse::<f64>(),
    ) {
        let next = format_number(lhs + rhs);
        vars.insert(key.to_string(), next);
    } else {
        let mut next = current;
        next.push_str(delta);
        vars.insert(key.to_string(), next);
    }
    String::new()
}

fn apply_step_var(vars: &mut BTreeMap<String, String>, key: &str, step: f64) -> String {
    if key.is_empty() {
        return String::new();
    }
    let current = vars
        .get(key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    let next = format_number(current + step);
    vars.insert(key.to_string(), next.clone());
    next
}

fn format_number(val: f64) -> String {
    if (val.fract()).abs() < 1e-9 {
        format!("{}", val.round() as i64)
    } else {
        format!("{val}")
    }
}

fn roll_dice(expr: &str, ctx: &CbsContext<'_>, seq: usize) -> Option<u64> {
    let lower = expr.to_ascii_lowercase();
    let (count_str, sides_and_mod) = lower.split_once('d')?;
    let count: u64 = if count_str.trim().is_empty() {
        1
    } else {
        count_str.trim().parse().ok()?
    };
    let (sides_str, modifier): (&str, i64) = if let Some((s, m)) = sides_and_mod.split_once('+') {
        (s, m.trim().parse::<i64>().ok()?)
    } else if let Some((s, m)) = sides_and_mod.split_once('-') {
        (s, -m.trim().parse::<i64>().ok()?)
    } else {
        (sides_and_mod, 0)
    };
    let sides: u64 = sides_str.trim().parse().ok()?;
    if !(1..=20).contains(&count) || !(2..=1000).contains(&sides) || modifier.abs() > 10_000 {
        return None;
    }
    let mut sum = 0u64;
    for die_idx in 0..count {
        let seed = stable_text_hash(&format!(
            "roll|{}|{}|{seq}|{expr}|{die_idx}",
            ctx.session_id, ctx.turn_index
        ));
        let val = u64::from_str_radix(&seed[..12], 16).unwrap_or(0) % sides + 1;
        sum = sum.saturating_add(val);
    }
    let total = (i128::from(sum) + i128::from(modifier)).max(0) as u64;
    Some(total)
}

fn stable_index(seed_input: &str, len: usize) -> usize {
    let seed = stable_text_hash(seed_input);
    (u64::from_str_radix(&seed[..12], 16).unwrap_or(0) as usize) % len
}

fn strip_macro_prefix<'a>(raw: &'a str, prefix: &str) -> Option<&'a str> {
    raw.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &raw[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_core_cbs_macros_and_preserves_unknowns() {
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "旅人",
            session_id: "sess_1",
            turn_index: 3,
        };
        let text = "{{// hidden}}Hello {{user}}, I am {{char}}. Pick={{pick::A::B::C}} Dice={{roll:2d6}} Keep={{unknown_tag}}";
        let out = expand_cbs_macros(text, &ctx);
        assert!(out.starts_with("Hello 旅人, I am Elaina."));
        assert!(out.contains("Keep={{unknown_tag}}"));
        assert!(!out.contains("hidden"));
        let out2 = expand_cbs_macros(text, &ctx);
        assert_eq!(out, out2);
    }

    #[test]
    fn expands_stateful_local_and_global_variable_macros() {
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "旅人",
            session_id: "sess_var",
            turn_index: 1,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "早安",
            last_char_message: "你好呀",
            stat_data: None,
            generation_type: "continue",
            model_name: "deepseek-v4.1-flash",
        };
        let out = expand_cbs_macros_stateful(
            "{{setvar::mood::calm}}{{addvar::affection::10}}{{incvar::affection}} | mood={{getvar::mood}} | aff={{getvar::affection}} | last={{lastUserMessage}}/{{lastCharMessage}} | gen={{lastGenerationType}} | model={{model}} | mobile={{isMobile}}",
            &ctx,
            &mut state,
        );
        assert_eq!(
            out,
            "11 | mood=calm | aff=11 | last=早安/你好呀 | gen=continue | model=deepseek-v4.1-flash | mobile=false"
        );
    }

    #[test]
    fn expands_mvu_message_variables_weekday_and_shorthand_dice() {
        let ctx = CbsContext {
            char_name: "艾莉",
            user_name: "旅人",
            session_id: "sess_mvu",
            turn_index: 2,
        };
        let stat = serde_json::json!({
            "世界": { "时间": "清晨", "魔力": 80 },
            "艾莉": { "好感度": [65, "说明文本"] }
        });
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: Some(&stat),
            generation_type: "normal",
            model_name: "",
        };
        let out = expand_cbs_macros_stateful(
            "day={{weekday}} roll={{d100}} time={{get_message_variable::stat_data.世界.时间}}\n{{format_message_variable::stat_data}}",
            &ctx,
            &mut state,
        );
        assert!(!out.contains("{{weekday}}"));
        assert!(!out.contains("{{d100}}"));
        assert!(out.contains("time=清晨"));
        assert!(out.contains("好感度"));
        assert!(out.contains("65"));
    }

    #[test]
    fn last_message_prefers_current_user_on_normal_and_char_on_continue() {
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "旅人",
            session_id: "sess_last_msg",
            turn_index: 2,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();

        // Normal turn with non-empty user input -> {{lastMessage}} is last_user_message
        let mut normal_state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "本轮玩家输入",
            last_char_message: "上轮角色回复",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        assert_eq!(
            expand_cbs_macros_stateful("{{lastMessage}}|{{lastUserMessage}}|{{lastCharMessage}}", &ctx, &mut normal_state),
            "本轮玩家输入|本轮玩家输入|上轮角色回复"
        );

        // Normal turn with empty user input -> falls back to last_char_message
        let mut empty_user_state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "上轮角色回复",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };
        assert_eq!(
            expand_cbs_macros_stateful("{{lastMessage}}", &ctx, &mut empty_user_state),
            "上轮角色回复"
        );

        // Continue turn -> {{lastMessage}} returns last_char_message
        let mut continue_state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "上轮玩家输入",
            last_char_message: "待续写的角色回复",
            stat_data: None,
            generation_type: "continue",
            model_name: "",
        };
        assert_eq!(
            expand_cbs_macros_stateful("{{lastMessage}}", &ctx, &mut continue_state),
            "待续写的角色回复"
        );
    }

    #[test]
    fn multibyte_cjk_and_emoji_inside_braces_never_panic() {
        let ctx = CbsContext {
            char_name: "魔王女友",
            user_name: "林澄",
            session_id: "sess_utf8",
            turn_index: 0,
        };
        let text = "开场：{{⭐通过前端界面进行自定义选择}}、{{如果玩家选择了调教路线}}、{{系统提示：{{char}}与{{user}}}}";
        let out = expand_cbs_macros(text, &ctx);
        assert!(out.contains("{{⭐通过前端界面进行自定义选择}}"));
        assert!(out.contains("{{如果玩家选择了调教路线}}"));
        assert!(out.contains("{{系统提示：魔王女友与林澄}}"));
    }

    #[test]
    fn balanced_macro_scanner_strips_nested_comments_and_expands_nested_macros() {
        let ctx = CbsContext {
            char_name: "顾清澜",
            user_name: "龙傲天",
            session_id: "sess_238",
            turn_index: 5,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        // Repro of Meowssiah-2.1.9-3 `用户角色` comment containing inner `{{user}}`
        let comment_tpl = "{{// 注释：不要把“{{user}}”改成无关名字，只改{{user}}的部分\n}}\n|用户：{{user}}|";
        let comment_out = expand_cbs_macros_stateful(comment_tpl, &ctx, &mut state);
        assert_eq!(comment_out, "\n|用户：龙傲天|");
        assert!(!comment_out.contains("注释"));
        assert!(!comment_out.contains("只改"));

        // Nested macro inside setvar: `{{setvar::Ewaicot::roll={{roll:1d100}}}}`
        let nested_set = "{{setvar::Ewaicot::值={{roll:1d100}}}}{{getvar::Ewaicot}}";
        let nested_out = expand_cbs_macros_stateful(nested_set, &ctx, &mut state);
        assert!(nested_out.starts_with("值="));
        assert!(!nested_out.contains("{{"));
        assert!(!nested_out.contains("}}"));
        let stored = state.local_vars.get("Ewaicot").expect("Ewaicot var set");
        assert!(stored.starts_with("值=") && stored.len() > "值=".len());

        // Double-wrapped unknown outer macro `{{{{user}}}}` expands inner & preserves outer
        assert_eq!(
            expand_cbs_macros_stateful("{{{{user}}}}", &ctx, &mut state),
            "{{龙傲天}}"
        );
    }

    #[test]
    fn repeated_rolls_and_random_macros_in_one_turn_produce_distinct_values() {
        let ctx = CbsContext {
            char_name: "艾莉",
            user_name: "旅人",
            session_id: "sess_trans_am",
            turn_index: 7,
        };
        // TRANS-AM `🎲丨D100×4`: 4× `{{roll 1d100}}` in one block must not all collapse to the same number
        let out = expand_cbs_macros(
            "{{roll 1d100}},{{roll 1d100}},{{roll 1d100}},{{roll 1d100}}",
            &ctx,
        );
        let nums: Vec<&str> = out.split(',').collect();
        assert_eq!(nums.len(), 4);
        let unique: std::collections::HashSet<&str> = nums.iter().copied().collect();
        assert!(
            unique.len() >= 3,
            "expected distinct d100 rolls within one turn, got {nums:?}"
        );
        // Separate top-level calls to `expand_cbs_macros` remain deterministic/idempotent
        assert_eq!(
            out,
            expand_cbs_macros(
                "{{roll 1d100}},{{roll 1d100}},{{roll 1d100}},{{roll 1d100}}",
                &ctx
            )
        );
    }

    #[test]
    fn expands_legacy_exact_angle_bracket_user_and_char_macros_without_corrupting_html_tags() {
        let ctx = CbsContext {
            char_name: "苏晚晴",
            user_name: "林澄",
            session_id: "sess_angle",
            turn_index: 1,
        };
        let input = "她搂着<user>胳膊的手臂松开，看向<CHAR>与<USER>；保留<user-card><user class=\"a\"></user><character>以及{{// 注释<user>}}。";
        let out = expand_cbs_macros(input, &ctx);
        assert_eq!(
            out,
            "她搂着林澄胳膊的手臂松开，看向苏晚晴与林澄；保留<user-card><user class=\"a\"></user><character>以及。"
        );

        // Also works when no `{{...}}` braces exist in the string at all
        assert_eq!(
            expand_cbs_macros("她搂着<user>胳膊的手臂松开", &ctx),
            "她搂着林澄胳膊的手臂松开"
        );
    }

    #[test]
    fn supports_block_setvar_nested_if_else_and_prime_extension_macros() {
        let ctx = CbsContext {
            char_name: "艾莉",
            user_name: "旅人",
            session_id: "sess_prime",
            turn_index: 2,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            stat_data: None,
            last_user_message: "",
            last_char_message: "",
            generation_type: "normal",
            model_name: "gemini",
        };
        let tpl = concat!(
            "{{destined_prompt_noise}}",
            "{{#setvar 全局设定}}主角={{charIfNotGroup}}/{{user}}{{/setvar}}",
            "{{#if {{getvar::本轮场外讨论}}}}",
            "{{#setvar 误写入}}不应触发{{/setvar}}场外模式",
            "{{else}}",
            "{{#if {{getvar::全局设定}}}}正文模式:{{getvar::全局设定}}{{else}}空{{/if}}",
            "{{/if}}"
        );
        let out = expand_cbs_macros_stateful(tpl, &ctx, &mut state);
        assert_eq!(out, "正文模式:主角=艾莉/旅人");
        assert_eq!(
            local.get("全局设定").map(String::as_str),
            Some("主角=艾莉/旅人")
        );
        assert!(
            !local.contains_key("误写入"),
            "untaken {{#if}} branch must NOT mutate variables"
        );
    }

    #[test]
    fn supports_macro_2_0_bare_if_and_setvar_blocks_for_prime_and_v1_presets() {
        let ctx = CbsContext {
            char_name: "艾莉",
            user_name: "旅人",
            session_id: "sess_macro2",
            turn_index: 4,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        local.insert("VOID_after_protocols".into(), "true".into());
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            stat_data: None,
            last_user_message: "",
            last_char_message: "",
            generation_type: "normal",
            model_name: "gemini",
        };

        // Prime-1.18 pattern: outer `{{#if}}` containing inner bare `{{if}}...{{else}}...{{/if}}`
        let prime_tpl = concat!(
            "{{#if {{getvar::本轮场外讨论}}}}",
            "场外讨论模板",
            "{{else}}",
            "正文开始|",
            "{{if {{getvar::VOID_after_protocols}}}}",
            "启用VOID协议",
            "{{else}}",
            "默认协议",
            "{{/if}}",
            "|正文结束",
            "{{/if}}"
        );
        let prime_out = expand_cbs_macros_stateful(prime_tpl, &ctx, &mut state);
        assert_eq!(prime_out, "正文开始|启用VOID协议|正文结束");
        assert!(!prime_out.contains("{{"));
        assert!(!prime_out.contains("}}"));

        // v1.0.0 pattern: top-level bare `{{if}}` + nested bare `{{if}}` + untaken `{{#setvar}}`
        let mut local2 = BTreeMap::new();
        let mut global2 = BTreeMap::new();
        local2.insert("额外变量启用".into(), "1".into());
        let mut state2 = CbsRuntimeState {
            local_vars: &mut local2,
            card_vars: None,
            global_vars: &mut global2,
            stat_data: None,
            last_user_message: "",
            last_char_message: "",
            generation_type: "normal",
            model_name: "gemini",
        };
        let v1_tpl = concat!(
            "{{if {{getvar::主变量启用}}}}",
            "{{#setvar 变量规划}}主协议{{/setvar}}主分支",
            "{{else}}",
            "{{if {{getvar::额外变量启用}}}}",
            "{{setvar 额外协议}}{{setvar::内联标记::ok}}仅额外协议{{/setvar}}",
            "额外分支:{{getvar::额外协议}}/{{getvar::内联标记}}",
            "{{/if}}",
            "{{/if}}"
        );
        let v1_out = expand_cbs_macros_stateful(v1_tpl, &ctx, &mut state2);
        assert_eq!(v1_out, "额外分支:仅额外协议/ok");
        assert!(!local2.contains_key("变量规划"));
        assert_eq!(local2.get("额外协议").map(String::as_str), Some("仅额外协议"));
        assert_eq!(local2.get("内联标记").map(String::as_str), Some("ok"));
    }

    #[test]
    fn getvar_falls_back_through_local_card_and_global_vars_with_strict_precedence() {
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "旅人",
            session_id: "sess_card_vars",
            turn_index: 1,
        };
        let mut local = BTreeMap::from([("shared".into(), "from_local".into())]);
        let card = BTreeMap::from([
            ("shared".into(), "from_card".into()),
            ("card_only".into(), "card_val".into()),
            ("card_over_global".into(), "card_wins".into()),
        ]);
        let mut global = BTreeMap::from([
            ("shared".into(), "from_global".into()),
            ("card_over_global".into(), "global_loses".into()),
            ("global_only".into(), "global_val".into()),
        ]);
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: Some(&card),
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "normal",
            model_name: "",
        };

        let out = expand_cbs_macros_stateful(
            "s={{getvar::shared}}|c={{getvar::card_only}}|cg={{getvar::card_over_global}}|g={{getvar::global_only}}|d={{getvar::missing::fallback}}|has={{hasvar::card_only}}/{{hasvar::missing}}",
            &ctx,
            &mut state,
        );
        assert_eq!(
            out,
            "s=from_local|c=card_val|cg=card_wins|g=global_val|d=fallback|has=true/false"
        );
    }

    #[test]
    fn roll_macros_support_space_single_colon_and_double_colon_syntax() {
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "旅人",
            session_id: "sess_roll_variants",
            turn_index: 4,
        };
        let out = expand_cbs_macros(
            "sp={{roll 1d100}}|dc={{roll::1d100}}|sc={{roll:1d100}}|ws={{roll  1d6}}|mod={{roll 1d20+5}}",
            &ctx,
        );
        assert!(!out.contains("{{roll"), "no raw roll macro should remain: {out}");
        let parts: BTreeMap<&str, u64> = out
            .split('|')
            .map(|seg| {
                let (k, v) = seg.split_once('=').unwrap();
                (k, v.parse::<u64>().expect("numeric roll output"))
            })
            .collect();
        assert!((1..=100).contains(&parts["sp"]));
        assert!((1..=100).contains(&parts["dc"]));
        assert!((1..=100).contains(&parts["sc"]));
        assert!((1..=6).contains(&parts["ws"]));
        assert!((6..=25).contains(&parts["mod"]));
    }

    #[test]
    fn last_generation_type_and_stray_else_tags_expand_cleanly() {
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "旅人",
            session_id: "sess_gen_else",
            turn_index: 1,
        };
        // Default stateless helper returns "normal"
        assert_eq!(
            expand_cbs_macros("mode={{lastGenerationType}}/{{lastgenerationtype}}", &ctx),
            "mode=normal/normal"
        );

        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut empty_gen_state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "   ",
            model_name: "",
        };
        assert_eq!(
            expand_cbs_macros_stateful("{{lastGenerationType}}", &ctx, &mut empty_gen_state),
            "normal"
        );

        let mut swipe_state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            generation_type: "swipe",
            model_name: "",
        };
        assert_eq!(
            expand_cbs_macros_stateful("gen={{lastGenerationType}}", &ctx, &mut swipe_state),
            "gen=swipe"
        );

        // Stray {{else}} and {{/if}} outside an active conditional block must not leak raw tags
        assert_eq!(
            expand_cbs_macros("前缀{{else}}中间{{/if}}后缀", &ctx),
            "前缀中间后缀"
        );
    }

    #[test]
    fn expands_extended_st_macros_and_outlets() {
        let ctx = CbsContext {
            char_name: "Elaina",
            user_name: "旅人",
            session_id: "sess_ext",
            turn_index: 5,
        };
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let mut state = CbsRuntimeState {
            local_vars: &mut local,
            card_vars: None,
            global_vars: &mut global,
            last_user_message: "hi",
            last_char_message: "hello",
            stat_data: None,
            generation_type: "normal",
            model_name: "gpt-4o",
        };
        let mut outlets = HashMap::new();
        outlets.insert("InventorySlot".to_string(), "星尘胸针、法杖".to_string());
        outlets.insert("UnusedSlot".to_string(), "绝不泄露".to_string());
        let consumed = RefCell::new(HashSet::new());
        let extras = CbsMacroExtras {
            last_message_id: Some(7),
            user_avatar_path: "/avatars/traveler.png",
            outlets: Some(&outlets),
            consumed_outlets: Some(&consumed),
            idle_duration: "5 minutes",
            char_description: "灰之魔女",
            char_personality: "自信从容",
            char_scenario: "黄昏港口",
            mes_examples: "<START>\nElaina: 你好。",
            user_persona: "游历四方的记录者",
            original: "原始主指令",
        };
        let mut seq = 0;
        let out = expand_cbs_macros_stateful_with_extras(
            "id={{lastMessageId}}|av={{userAvatarPath}}|out={{outlet::inventoryslot}}|idle={{idle_duration}}|desc={{description}}|pers={{personality}}|sc={{scenario}}|ex={{mesExamples}}|p={{persona}}|orig={{original}}|t={{isotime}}|d={{isodate}}|skip={{#if false}}{{outlet::UnusedSlot}}{{/if}}|cmt={{// {{outlet::UnusedSlot}} }}|miss={{outlet::NoSuchOutlet}}",
            &ctx,
            &mut state,
            &extras,
            &mut seq,
        );
        assert!(out.contains("id=7"));
        assert!(out.contains("av=/avatars/traveler.png"));
        assert!(out.contains("out=星尘胸针、法杖"));
        assert!(out.contains("idle=5 minutes"));
        assert!(out.contains("desc=灰之魔女"));
        assert!(out.contains("pers=自信从容"));
        assert!(out.contains("sc=黄昏港口"));
        assert!(out.contains("ex=<START>\nElaina: 你好。"));
        assert!(out.contains("p=游历四方的记录者"));
        assert!(out.contains("orig=原始主指令"));
        assert!(!out.contains("{{isotime}}"));
        assert!(!out.contains("{{isodate}}"));
        assert!(!out.contains("绝不泄露"));
        let consumed_set = consumed.into_inner();
        assert!(consumed_set.contains("inventoryslot"));
        assert!(!consumed_set.contains("unusedslot"));
        assert!(!consumed_set.contains("nosuchoutlet"));
    }
}
