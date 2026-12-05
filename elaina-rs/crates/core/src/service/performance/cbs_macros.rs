//! Single-pass, non-backtracking SillyTavern CBS (Curly Braced Syntax) macro expander.
//!
//! Supports `{{char}}`, `{{user}}`, `{{pick::A::B}}`, `{{random::A::B}}`,
//! `{{roll:NdM}}`, and `{{// comment}}` without any regex engine or external runtime.

use crate::domain::memory::semantic::stable_text_hash;

pub struct CbsContext<'a> {
    pub char_name: &'a str,
    pub user_name: &'a str,
    pub session_id: &'a str,
    pub turn_index: usize,
}

/// Expand high-frequency SillyTavern CBS macros while preserving unknown tokens verbatim.
pub fn expand_cbs_macros(input: &str, ctx: &CbsContext<'_>) -> String {
    if !input.contains("{{") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = after_open[..end].trim();
        if let Some(replacement) = evaluate_macro_token(token, ctx) {
            out.push_str(&replacement);
        } else {
            out.push_str("{{");
            out.push_str(&after_open[..end]);
            out.push_str("}}");
        }
        rest = &after_open[end + 2..];
    }
    out.push_str(rest);
    out
}

fn evaluate_macro_token(token: &str, ctx: &CbsContext<'_>) -> Option<String> {
    if token.starts_with("//") {
        return Some(String::new());
    }
    if token.eq_ignore_ascii_case("char") {
        return Some(ctx.char_name.to_string());
    }
    if token.eq_ignore_ascii_case("user") {
        return Some(ctx.user_name.to_string());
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
    None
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
    (raw.len() >= prefix.len() && raw[..prefix.len()].eq_ignore_ascii_case(prefix))
        .then(|| &raw[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_char_user_pick_random_roll_and_comments_cleanly() {
        let ctx_turn_0 = CbsContext {
            char_name: "Elaina",
            user_name: "Traveler",
            session_id: "sess_alpha",
            turn_index: 0,
        };
        let ctx_turn_7 = CbsContext {
            turn_index: 7,
            ..ctx_turn_0
        };

        let sample = "{{// hidden note}}{{CHAR}} greets {{user}} with {{pick::black tea::coffee::lemonade}} and {{random::rain::sun::fog}} (d20={{roll:1d20}}).";
        let out0 = expand_cbs_macros(sample, &ctx_turn_0);
        let out0_repeat = expand_cbs_macros(sample, &ctx_turn_0);
        let out7 = expand_cbs_macros(sample, &ctx_turn_7);

        assert_eq!(out0, out0_repeat);
        assert!(out0.starts_with("Elaina greets Traveler with "));
        assert!(!out0.contains("hidden note"));

        // `{{pick::...}}` must stay invariant across turns in the same session.
        let picked0 = expand_cbs_macros("{{pick::tea::coffee::cider::milk::wine}}", &ctx_turn_0);
        let picked7 = expand_cbs_macros("{{pick::tea::coffee::cider::milk::wine}}", &ctx_turn_7);
        assert_eq!(picked0, picked7);
        assert!(["tea", "coffee", "cider", "milk", "wine"].contains(&picked0.as_str()));

        // `{{roll:2d6}}` produces an integer within 2..=12.
        let rolled: u64 = expand_cbs_macros("{{roll:2d6}}", &ctx_turn_0).parse().unwrap();
        assert!((2..=12).contains(&rolled));
        // Still valid on later turn output.
        assert!(out7.contains("Elaina greets Traveler"));
    }

    #[test]
    fn preserves_unclosed_or_unknown_braces_verbatim() {
        let ctx = CbsContext {
            char_name: "Saya",
            user_name: "Elaina",
            session_id: "s1",
            turn_index: 1,
        };
        assert_eq!(
            expand_cbs_macros("{{unknown_macro}} and {{char}} {{unclosed", &ctx),
            "{{unknown_macro}} and Saya {{unclosed"
        );
    }
}
