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
        let Some(end) = after_open.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = after_open[..end].trim();
        if token.eq_ignore_ascii_case("trim") {
            let trimmed_len = out.trim_end().len();
            out.truncate(trimmed_len);
            trim_next = true;
        } else if let Some(replacement) = evaluate_macro_token(token, ctx, state) {
            out.push_str(&replacement);
        } else {
            out.push_str("{{");
            out.push_str(&after_open[..end]);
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
        let msg = if !state.last_char_message.is_empty() {
            state.last_char_message
        } else {
            state.last_user_message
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
    if let Some(key) = strip_macro_prefix(token, "getvar::") {
        let k = key.trim();
        return Some(state.local_vars.get(k).cloned().unwrap_or_default());
    }
    if let Some(key) = strip_macro_prefix(token, "getglobalvar::") {
        let k = key.trim();
        return Some(state.global_vars.get(k).cloned().unwrap_or_default());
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
        let idx = stable_index(
            &format!("random|{}|{}|{choices_raw}", ctx.session_id, ctx.turn_index),
            items.len(),
        );
        return Some(items[idx].to_string());
    }
    if let Some(dice_raw) = strip_macro_prefix(token, "roll:")
        .or_else(|| strip_macro_prefix(token, "roll "))
    {
        return roll_dice(dice_raw.trim(), ctx).map(|total| total.to_string());
    }
    // Shorthand dice macros such as {{d100}}, {{d20}}, {{d6}}
    if let Some(rest) = token
        .strip_prefix('d')
        .or_else(|| token.strip_prefix('D'))
    {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            return roll_dice(&format!("1d{rest}"), ctx).map(|total| total.to_string());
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

fn roll_dice(expr: &str, ctx: &CbsContext<'_>) -> Option<u64> {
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
            "roll|{}|{}|{expr}|{die_idx}",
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
    }
}
