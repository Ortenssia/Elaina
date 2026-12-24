//! Single-pass, non-backtracking SillyTavern CBS (Curly Braced Syntax) macro expander.
//!
//! Supports `{{char}}`, `{{user}}`, `{{pick::A::B}}`, `{{random::A::B}}`,
//! `{{roll:NdM}}`, `{{// comment}}`, `{{time}}`, `{{date}}`, `{{newline}}`,
//! `{{trim}}`, `{{lastUserMessage}}`, `{{lastCharMessage}}`, and stateful
//! local/global variables (`{{setvar::k::v}}`, `{{getvar::k}}`, `{{addvar::k::n}}`,
//! `{{incvar::k}}`, `{{decvar::k}}`, `{{setglobalvar::k::v}}`, `{{getglobalvar::k}}`).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::domain::memory::semantic::stable_text_hash;
use crate::service::performance::mvu_engine::{format_stat_data_for_prompt, get_stat_data_path};

pub struct CbsContext<'a> {
    pub char_name: &'a str,
    pub user_name: &'a str,
    pub session_id: &'a str,
    pub turn_index: usize,
}

pub struct CbsRuntimeState<'a> {
    pub local_vars: &'a mut BTreeMap<String, String>,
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
    let expanded = expand_cbs_macros_inner(input, ctx, state, roll_seq, 0);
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

fn expand_cbs_macros_inner(
    input: &str,
    ctx: &CbsContext<'_>,
    state: &mut CbsRuntimeState<'_>,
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
        if raw_inner.trim_start().starts_with("//") {
            // Comment macro `{{// ...}}` (including nested `{{user}}` examples inside comment):
            // strip the entire balanced comment span without evaluating its contents.
            rest = &after_open[end + 2..];
            continue;
        }
        let expanded_inner = if raw_inner.contains("{{") && depth < MAX_MACRO_NESTING_DEPTH {
            expand_cbs_macros_inner(raw_inner, ctx, state, roll_seq, depth + 1)
        } else {
            raw_inner.to_string()
        };
        let token = expanded_inner.trim();
        if token.eq_ignore_ascii_case("trim") {
            let trimmed_len = out.trim_end().len();
            out.truncate(trimmed_len);
            trim_next = true;
        } else if let Some(replacement) = evaluate_macro_token(token, ctx, state, roll_seq) {
            out.push_str(&replacement);
        } else {
            out.push_str("{{");
            out.push_str(&expanded_inner);
            out.push_str("}}");
        }
        rest = &after_open[end + 2..];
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
    roll_seq: &mut usize,
) -> Option<String> {
    if token.starts_with("//") {
        return Some(String::new());
    }
    if token.eq_ignore_ascii_case("char") {
        return Some(ctx.char_name.to_string());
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
    if token.eq_ignore_ascii_case("date") {
        return Some(chrono::Local::now().format("%Y-%m-%d").to_string());
    }
    if token.eq_ignore_ascii_case("weekday") {
        return Some(chrono::Local::now().format("%A").to_string());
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
            .or_else(|| state.global_vars.get(k))
            .filter(|v| !v.is_empty())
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
        let exists = state.local_vars.get(k).is_some_and(|v| !v.is_empty());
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
    if let Some(dice_raw) = strip_macro_prefix(token, "roll:")
        .or_else(|| strip_macro_prefix(token, "roll "))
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
    let (count_str, sides_str) = lower.split_once('d')?;
    let count: u64 = if count_str.trim().is_empty() {
        1
    } else {
        count_str.trim().parse().ok()?
    };
    let sides: u64 = sides_str.trim().parse().ok()?;
    if !(1..=20).contains(&count) || !(2..=1000).contains(&sides) {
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
    Some(sum)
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
}
