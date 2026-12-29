//! Bounded SillyTavern-compatible Regex Script execution engine.
//!
//! Supports JS-style `/pattern/flags` literals as well as plain Rust regex strings.
//! Runs on linear-time `regex` by default (`size_limit = 128 KB`), and automatically
//! falls back to bounded `fancy-regex` (`backtrack_limit = 100_000`) when a SillyTavern
//! script uses PCRE lookaround (`(?=...)` / `(?<=...)`) or backreferences (`\1`).

use std::collections::HashSet;

use regex::RegexBuilder;

use crate::domain::stage::{RegexPlacement, RegexScript};
use crate::service::performance::cbs_macros::{
    expand_cbs_macros_stateful_with_seq, CbsContext, CbsRuntimeState,
};

#[derive(Debug, Clone, Default)]
pub struct RegexRunReport {
    pub output: String,
    pub applied_names: Vec<String>,
    pub warnings: Vec<String>,
}

enum CompiledScriptRegex {
    Linear(regex::Regex),
    Fancy(fancy_regex::Regex),
    BoaJs { pattern: String, flags: String },
}

const REGEX_SIZE_LIMIT_BYTES: usize = 2 * 1024 * 1024;
const FANCY_BACKTRACK_LIMIT: usize = 250_000;
const BOA_REGEX_LOOP_LIMIT: u64 = 100_000;
const BOA_REGEX_RECURSION_LIMIT: usize = 64;
const COMPILED_REGEX_CACHE_CAP: usize = 512;

thread_local! {
    static BOA_REGEX_CTX: std::cell::RefCell<boa_engine::Context> = std::cell::RefCell::new({
        let mut ctx = boa_engine::Context::default();
        ctx.runtime_limits_mut()
            .set_loop_iteration_limit(BOA_REGEX_LOOP_LIMIT);
        ctx.runtime_limits_mut()
            .set_recursion_limit(BOA_REGEX_RECURSION_LIMIT);
        ctx
    });
}

fn with_boa_regex_ctx<T>(f: impl FnOnce(&mut boa_engine::Context) -> T) -> T {
    BOA_REGEX_CTX.with(|cell| {
        let mut ctx = cell.borrow_mut();
        f(&mut ctx)
    })
}

fn validate_boa_js_regex(pattern: &str, flags: &str) -> Result<(), String> {
    let pat_js = serde_json::to_string(pattern).map_err(|e| e.to_string())?;
    let flags_js = serde_json::to_string(flags).map_err(|e| e.to_string())?;
    let script = format!("new RegExp({pat_js}, {flags_js}); true");
    with_boa_regex_ctx(|ctx| {
        ctx.eval(boa_engine::Source::from_bytes(script.as_bytes()))
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
}

fn strip_trim_strings(raw: &str, trim_strings: &[String]) -> String {
    let mut out = raw.to_string();
    for tok in trim_strings {
        if !tok.is_empty() {
            out = out.replace(tok, "");
        }
    }
    out
}

/// Expands a JS-style `replaceString` (`$$`, `$&`, `$1..$99`, `$<name>`) using trimmed match &
/// capture strings so SillyTavern `trimStrings` only strip tokens inside matched captures rather
/// than mutating unrelated prose outside the match.
fn expand_js_replacement_with_trimmed_captures<'a>(
    raw_js_replacement: &str,
    full_match: &str,
    groups: &[Option<&str>],
    named_lookup: impl Fn(&str) -> Option<&'a str>,
    trim_strings: &[String],
) -> String {
    let bytes = raw_js_replacement.as_bytes();
    let mut out = String::with_capacity(raw_js_replacement.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if next == b'$' {
                out.push('$');
                i += 2;
                continue;
            }
            if next == b'&' {
                out.push_str(&strip_trim_strings(full_match, trim_strings));
                i += 2;
                continue;
            }
            if next == b'<' {
                if let Some(rel_close) = raw_js_replacement[i + 2..].find('>') {
                    let name = &raw_js_replacement[i + 2..i + 2 + rel_close];
                    if !name.is_empty()
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    {
                        if let Some(cap) = named_lookup(name) {
                            out.push_str(&strip_trim_strings(cap, trim_strings));
                        }
                        i = i + 2 + rel_close + 1;
                        continue;
                    }
                }
            }
            if next.is_ascii_digit() {
                let two_digit = (i + 2 < bytes.len() && bytes[i + 2].is_ascii_digit())
                    .then(|| raw_js_replacement[i + 1..i + 3].parse::<usize>().ok())
                    .flatten();
                if let Some(n) = two_digit.filter(|&n| n >= 1 && n <= groups.len()) {
                    if let Some(Some(cap)) = groups.get(n - 1) {
                        out.push_str(&strip_trim_strings(cap, trim_strings));
                    }
                    i += 3;
                    continue;
                }
                let one_digit = (next - b'0') as usize;
                if one_digit >= 1 && one_digit <= groups.len() {
                    if let Some(Some(cap)) = groups.get(one_digit - 1) {
                        out.push_str(&strip_trim_strings(cap, trim_strings));
                    }
                    i += 2;
                    continue;
                }
                // Non-existent capture group (e.g. `$100` currency or `$0`) -> preserve literal `$`.
                out.push('$');
                i += 1;
                continue;
            }
        }
        let ch = raw_js_replacement[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn apply_boa_js_regex(
    input: &str,
    pattern: &str,
    flags: &str,
    raw_replacement: &str,
    trim_strings: &[String],
) -> Result<String, String> {
    let input_js = serde_json::to_string(input).map_err(|e| e.to_string())?;
    let pat_js = serde_json::to_string(pattern).map_err(|e| e.to_string())?;
    let flags_js = serde_json::to_string(flags).map_err(|e| e.to_string())?;
    let repl_js = serde_json::to_string(raw_replacement).map_err(|e| e.to_string())?;
    let script = if trim_strings.is_empty() {
        format!(
            "(function() {{ const re = new RegExp({pat_js}, {flags_js}); return ({input_js}).replace(re, {repl_js}); }})()"
        )
    } else {
        let trims_js = serde_json::to_string(trim_strings).map_err(|e| e.to_string())?;
        format!(
            "(function() {{ const re = new RegExp({pat_js}, {flags_js}); const trims = {trims_js}; const tpl = {repl_js}; const trimVal = (s) => {{ let v = String(s ?? ''); for (const t of trims) {{ if (t) v = v.split(t).join(''); }} return v; }}; return ({input_js}).replace(re, function() {{ const full = arguments[0]; const lastArg = arguments[arguments.length - 1]; const hasNamed = lastArg !== null && typeof lastArg === 'object'; const named = hasNamed ? lastArg : null; const groupsEnd = hasNamed ? arguments.length - 3 : arguments.length - 2; const groups = Array.prototype.slice.call(arguments, 1, groupsEnd); return tpl.replace(/\\$(\\$|&|\\d{{1,2}}|<([A-Za-z0-9_]+)>)/g, function(_, tok, namedKey) {{ if (tok === '$') return '$'; if (tok === '&') return trimVal(full); if (namedKey) return named && named[namedKey] !== undefined ? trimVal(named[namedKey]) : ''; const n = Number(tok); if (tok.length === 2 && (n === 0 || n > groups.length)) {{ const d1 = Number(tok[0]); if (d1 >= 1 && d1 <= groups.length) return (groups[d1 - 1] !== undefined ? trimVal(groups[d1 - 1]) : '') + tok[1]; }} if (n === 0 || n > groups.length) return '$' + tok; return groups[n - 1] !== undefined ? trimVal(groups[n - 1]) : ''; }}); }}); }})()"
        )
    };
    with_boa_regex_ctx(|ctx| {
        let val = ctx
            .eval(boa_engine::Source::from_bytes(script.as_bytes()))
            .map_err(|e| e.to_string())?;
        val.to_string(ctx)
            .map(|s| s.to_std_string_escaped())
            .map_err(|e| e.to_string())
    })
}

impl CompiledScriptRegex {
    fn compile_cached(
        pattern: &str,
        case_insensitive: bool,
        multi_line: bool,
        dot_matches_new_line: bool,
        global: bool,
        unicode: bool,
    ) -> Result<std::sync::Arc<Self>, String> {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex, OnceLock};

        type CacheKey = (String, bool, bool, bool, bool, bool);
        static CACHE: OnceLock<Mutex<HashMap<CacheKey, Result<Arc<CompiledScriptRegex>, String>>>> =
            OnceLock::new();

        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let key = (
            pattern.to_string(),
            case_insensitive,
            multi_line,
            dot_matches_new_line,
            global,
            unicode,
        );
        if let Ok(guard) = cache.lock() {
            if let Some(hit) = guard.get(&key) {
                return hit.clone();
            }
        }

        let compiled = Self::compile(
            pattern,
            case_insensitive,
            multi_line,
            dot_matches_new_line,
            global,
            unicode,
        )
        .map(Arc::new);

        if let Ok(mut guard) = cache.lock() {
            if guard.len() >= COMPILED_REGEX_CACHE_CAP {
                guard.clear();
            }
            guard.insert(key, compiled.clone());
        }
        compiled
    }
    fn compile(
        pattern: &str,
        case_insensitive: bool,
        multi_line: bool,
        dot_matches_new_line: bool,
        global: bool,
        unicode: bool,
    ) -> Result<Self, String> {
        if let Ok(re) = RegexBuilder::new(pattern)
            .size_limit(REGEX_SIZE_LIMIT_BYTES)
            .case_insensitive(case_insensitive)
            .multi_line(multi_line)
            .dot_matches_new_line(dot_matches_new_line)
            .build()
        {
            return Ok(Self::Linear(re));
        }

        let mut flags = String::new();
        if case_insensitive {
            flags.push('i');
        }
        if multi_line {
            flags.push('m');
        }
        if dot_matches_new_line {
            flags.push('s');
        }
        let fancy_pat = if flags.is_empty() {
            pattern.to_string()
        } else {
            format!("(?{flags}){pattern}")
        };

        match fancy_regex::RegexBuilder::new(&fancy_pat)
            .backtrack_limit(FANCY_BACKTRACK_LIMIT)
            .delegate_size_limit(REGEX_SIZE_LIMIT_BYTES)
            .build()
        {
            Ok(re) => Ok(Self::Fancy(re)),
            Err(fancy_err) => {
                // Fallback to bounded ES2018 JS RegExp via `boa_engine` for SillyTavern scripts
                // using variable-length lookbehind `(?<!...)`, Unicode `\p{...}` escapes, or large NFAs.
                let mut js_flags = String::new();
                if global {
                    js_flags.push('g');
                }
                if case_insensitive {
                    js_flags.push('i');
                }
                if multi_line {
                    js_flags.push('m');
                }
                if dot_matches_new_line {
                    js_flags.push('s');
                }
                if unicode {
                    js_flags.push('u');
                }
                match validate_boa_js_regex(pattern, &js_flags) {
                    Ok(()) => Ok(Self::BoaJs {
                        pattern: pattern.to_string(),
                        flags: js_flags,
                    }),
                    Err(_) => Err(fancy_err.to_string()),
                }
            }
        }
    }

    fn capture_groups_count(&self) -> usize {
        match self {
            Self::Linear(re) => re.captures_len().saturating_sub(1),
            Self::Fancy(re) => re.captures_len().saturating_sub(1),
            Self::BoaJs { .. } => 0,
        }
    }

    fn apply(
        &self,
        input: &str,
        rust_replacement: &str,
        raw_js_replacement: &str,
        global: bool,
        trim_strings: &[String],
    ) -> String {
        let has_trims = trim_strings.iter().any(|t| !t.is_empty());
        match self {
            Self::Linear(re) => {
                if !has_trims {
                    if global {
                        re.replace_all(input, rust_replacement).into_owned()
                    } else {
                        re.replace(input, rust_replacement).into_owned()
                    }
                } else {
                    let replacer = |caps: &regex::Captures<'_>| {
                        let full = caps.get(0).map(|m| m.as_str()).unwrap_or("");
                        let groups: Vec<Option<&str>> = (1..caps.len())
                            .map(|idx| caps.get(idx).map(|m| m.as_str()))
                            .collect();
                        expand_js_replacement_with_trimmed_captures(
                            raw_js_replacement,
                            full,
                            &groups,
                            |name| caps.name(name).map(|m| m.as_str()),
                            trim_strings,
                        )
                    };
                    if global {
                        re.replace_all(input, replacer).into_owned()
                    } else {
                        re.replace(input, replacer).into_owned()
                    }
                }
            }
            Self::Fancy(re) => {
                if !has_trims {
                    if global {
                        re.replace_all(input, rust_replacement).into_owned()
                    } else {
                        re.replace(input, rust_replacement).into_owned()
                    }
                } else {
                    let replacer = |caps: &fancy_regex::Captures<'_>| {
                        let full = caps.get(0).map(|m| m.as_str()).unwrap_or("");
                        let groups: Vec<Option<&str>> = (1..caps.len())
                            .map(|idx| caps.get(idx).map(|m| m.as_str()))
                            .collect();
                        expand_js_replacement_with_trimmed_captures(
                            raw_js_replacement,
                            full,
                            &groups,
                            |name| caps.name(name).map(|m| m.as_str()),
                            trim_strings,
                        )
                    };
                    if global {
                        re.replace_all(input, replacer).into_owned()
                    } else {
                        re.replace(input, replacer).into_owned()
                    }
                }
            }
            Self::BoaJs { pattern, flags } => {
                apply_boa_js_regex(input, pattern, flags, raw_js_replacement, trim_strings)
                    .unwrap_or_else(|_| input.to_string())
            }
        }
    }
}

/// Apply ordered regex scripts matching `placement` (`UserInput`, `AiOutput`, `PromptOnly`).
/// When `for_display` is true, scripts flagged `prompt_only` are skipped;
/// when false, scripts flagged `markdown_only` are skipped.
pub fn apply_regex_scripts(
    input: &str,
    scripts: &[RegexScript],
    placement: RegexPlacement,
    for_display: bool,
) -> RegexRunReport {
    apply_regex_scripts_with_depth(input, scripts, placement, for_display, None)
}

/// Apply ordered regex scripts matching `placement`, honoring SillyTavern `min_depth` / `max_depth`
/// when `message_depth` is supplied (`0` = newest turn, `1` = previous turn, ...), `{{match}}`
/// replacement macros, and `trim_strings`.
pub fn apply_regex_scripts_with_depth(
    input: &str,
    scripts: &[RegexScript],
    placement: RegexPlacement,
    for_display: bool,
    message_depth: Option<usize>,
) -> RegexRunReport {
    apply_regex_scripts_with_context(input, scripts, placement, for_display, message_depth, None)
}

/// Full SillyTavern-compatible regex script runner supporting depth bounds, CBS macro expansion
/// inside `replace_string`, and `substitute_regex` (`1`=raw, `2`=escaped) macro expansion inside
/// `find_regex`.
pub fn apply_regex_scripts_with_context(
    input: &str,
    scripts: &[RegexScript],
    placement: RegexPlacement,
    for_display: bool,
    message_depth: Option<usize>,
    mut cbs: Option<(&CbsContext<'_>, &mut CbsRuntimeState<'_>, &mut usize)>,
) -> RegexRunReport {
    let mut current = input.to_string();
    let mut applied_names = Vec::new();
    let mut warnings = Vec::new();

    let declared_display_tags = if !for_display && placement == RegexPlacement::AiOutput {
        collect_declared_display_bracket_tags(scripts)
    } else {
        HashSet::new()
    };

    for script in scripts {
        if !script.enabled || script.find_regex.trim().is_empty() {
            continue;
        }
        if !script.placement.contains(&placement) {
            continue;
        }
        if script.min_depth.is_some() || script.max_depth.is_some() {
            let Some(depth) = message_depth else {
                continue;
            };
            if script.min_depth.is_some_and(|min| depth < min) {
                continue;
            }
            if script.max_depth.is_some_and(|max| depth > max) {
                continue;
            }
        }
        if for_display && script.prompt_only && !script.markdown_only {
            continue;
        }
        if !for_display && script.markdown_only && !script.prompt_only {
            continue;
        }

        let spec = parse_js_or_plain_regex(script.find_regex.trim());
        let mut pattern_owned: Option<String> =
            if matches!(script.substitute_regex, 1 | 2) && spec.pattern.contains("{{") {
                if let Some((ctx, ref mut state, ref mut roll_seq)) = cbs.as_mut() {
                    Some(expand_find_regex_macros(
                        spec.pattern.as_ref(),
                        script.substitute_regex == 2,
                        ctx,
                        state,
                        roll_seq,
                    ))
                } else {
                    None
                }
            } else {
                None
            };

        if !for_display
            && placement == RegexPlacement::AiOutput
            && !declared_display_tags.is_empty()
            && script.prompt_only
            && !script.markdown_only
            && script.replace_string.trim().is_empty()
        {
            let active_pattern = pattern_owned.as_deref().unwrap_or(spec.pattern.as_ref());
            if active_pattern.contains(r"\[") {
                if let Some(neutralized) =
                    neutralize_prompt_only_shell_strip(active_pattern, &declared_display_tags)
                {
                    let script_label = if script.name.is_empty() {
                        script.id.as_str()
                    } else {
                        script.name.as_str()
                    };
                    match neutralized.pattern {
                        Some(rebuilt) => {
                            warnings.push(format!(
                                "已自动保留历史标签外壳 [{}]（拦截仅剥壳 promptOnly 规则「{}」，保留正文清理分支）",
                                neutralized.protected_tags.join("/"),
                                script_label
                            ));
                            pattern_owned = Some(rebuilt);
                        }
                        None => {
                            warnings.push(format!(
                                "已自动保留历史标签外壳 [{}]（拦截仅剥壳 promptOnly 规则「{}」，已跳过整条剥壳规则）",
                                neutralized.protected_tags.join("/"),
                                script_label
                            ));
                            continue;
                        }
                    }
                }
            }
        }

        let pattern = pattern_owned.as_deref().unwrap_or(spec.pattern.as_ref());

        let re = match CompiledScriptRegex::compile_cached(
            pattern,
            spec.case_insensitive,
            spec.multi_line,
            spec.dot_matches_new_line,
            spec.global,
            spec.unicode,
        ) {
            Ok(r) => r,
            Err(err) => {
                warnings.push(format!(
                    "正则脚本「{}」跳过（语法错误或超出复杂度限制）: {err}",
                    if script.name.is_empty() {
                        &script.id
                    } else {
                        &script.name
                    }
                ));
                continue;
            }
        };

        let expanded_replace_owned: Option<String> = if script.replace_string.contains("{{") {
            if let Some((ctx, ref mut state, ref mut roll_seq)) = cbs.as_mut() {
                Some(expand_cbs_macros_stateful_with_seq(
                    &script.replace_string,
                    ctx,
                    state,
                    roll_seq,
                ))
            } else {
                None
            }
        } else {
            None
        };
        let replace_source = expanded_replace_owned
            .as_deref()
            .unwrap_or(&script.replace_string);

        let js_replacement = expand_match_macro_for_js(replace_source);
        let rust_replacement =
            normalize_js_replacement(&js_replacement, re.capture_groups_count());
        let next = re.apply(
            &current,
            rust_replacement.as_str(),
            js_replacement.as_str(),
            spec.global,
            &script.trim_strings,
        );

        if next != current {
            current = next;
            applied_names.push(if script.name.is_empty() {
                script.id.clone()
            } else {
                script.name.clone()
            });
        }
    }

    RegexRunReport {
        output: current,
        applied_names,
        warnings,
    }
}

struct NeutralizedPattern {
    /// `None` when every branch was dropped so the caller skips running an empty regex.
    pattern: Option<String>,
    /// Deduplicated protected tag names in original casing / discovery order.
    protected_tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellSlashKind {
    Optional,
    OpenOnly,
    CloseOnly,
}

struct ShellOnlyBranch<'a> {
    prefix: &'a str,
    slash_token: &'a str,
    slash_kind: ShellSlashKind,
    group_open: &'a str,
    group_close: &'a str,
    tags: Vec<&'a str>,
    suffix: &'a str,
}

fn is_cjk_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{4E00}'..='\u{9FFF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{F900}'..='\u{FAFF}'
    )
}

fn is_tag_name_start_char(ch: char) -> bool {
    ch.is_ascii_alphabetic() || is_cjk_char(ch)
}

fn is_tag_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || is_cjk_char(ch)
}

fn is_valid_bracket_tag_name(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !is_tag_name_start_char(first) {
        return false;
    }
    let mut len = 1usize;
    for ch in chars {
        if !is_tag_name_char(ch) {
            return false;
        }
        len += 1;
        if len > 32 {
            return false;
        }
    }
    true
}

fn is_whitespace_or_anchor_regex(s: &str) -> bool {
    static WS_ANCHOR_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^(?:[\^$\s]|\\[srn]|\[(?:[ \t]|\\[srn])+\]|[?*+])*$")
            .expect("valid ws/anchor regex")
    });
    WS_ANCHOR_RE.is_match(s)
}

fn count_preceding_backslashes(s: &str, idx: usize) -> usize {
    let bytes = s.as_bytes();
    let mut count = 0usize;
    let mut pos = idx;
    while pos > 0 && bytes[pos - 1] == b'\\' {
        count += 1;
        pos -= 1;
    }
    count
}

fn peel_inline_flag_prefix(pattern: &str) -> (&str, &str) {
    static INLINE_FLAGS_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^\(\?[imsuxU-]+\)").expect("valid inline flag prefix regex")
    });
    if let Some(m) = INLINE_FLAGS_RE.find(pattern) {
        (&pattern[..m.end()], &pattern[m.end()..])
    } else {
        ("", pattern)
    }
}

fn unwrap_outer_non_capturing_group(mut pattern: &str) -> (&str, usize) {
    let mut unwrapped_count = 0usize;
    while pattern.starts_with("(?:") && pattern.ends_with(')') {
        let bytes = pattern.as_bytes();
        let mut escaped = false;
        let mut in_char_class = false;
        let mut depth = 0usize;
        let mut closes_at_end = false;
        for (i, &b) in bytes.iter().enumerate() {
            if escaped {
                escaped = false;
                continue;
            }
            if b == b'\\' {
                escaped = true;
                continue;
            }
            if in_char_class {
                if b == b']' {
                    in_char_class = false;
                }
                continue;
            }
            match b {
                b'[' => in_char_class = true,
                b'(' => depth += 1,
                b')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        closes_at_end = i == bytes.len() - 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        if closes_at_end {
            pattern = &pattern[3..pattern.len() - 1];
            unwrapped_count += 1;
        } else {
            break;
        }
    }
    (pattern, unwrapped_count)
}

fn split_top_level_alternations(pattern: &str) -> Vec<&str> {
    let bytes = pattern.as_bytes();
    let mut branches = Vec::new();
    let mut start = 0usize;
    let mut escaped = false;
    let mut in_char_class = false;
    let mut paren_depth = 0usize;

    for (i, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            continue;
        }
        if in_char_class {
            if b == b']' {
                in_char_class = false;
            }
            continue;
        }
        match b {
            b'[' => in_char_class = true,
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'|' if paren_depth == 0 => {
                branches.push(&pattern[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    branches.push(&pattern[start..]);
    branches
}

fn skip_optional_regex_ws(s: &str) -> &str {
    let mut rest = s;
    loop {
        if let Some(next) = rest
            .strip_prefix(r"\s*")
            .or_else(|| rest.strip_prefix(r"\s?"))
            .or_else(|| rest.strip_prefix(r"\s+"))
        {
            rest = next;
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            if ch.is_whitespace() {
                rest = &rest[ch.len_utf8()..];
                continue;
            }
        }
        return rest;
    }
}

/// Scans forward from inside an opening `\[...` tag to locate its matching literal `\]`
/// outside any regex character classes (`[...]`). Returns the byte offset immediately after `\]`.
fn find_escaped_bracket_close_outside_char_class(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut escaped = false;
    let mut in_char_class = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_char_class {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b']' {
                in_char_class = false;
            }
            continue;
        }
        if escaped {
            if b == b']' {
                return Some(i + 1);
            }
            if b == b'[' {
                // Another literal `\[` opened before this tag closed.
                return None;
            }
            escaped = false;
            continue;
        }
        if b == b'\\' {
            escaped = true;
        } else if b == b'[' {
            in_char_class = true;
        }
    }
    None
}

fn prefix_has_paired_opening_tag_with_body(prefix: &str, tag: &str) -> bool {
    for (open_idx, _) in prefix.match_indices(r"\[") {
        if count_preceding_backslashes(prefix, open_idx) % 2 != 0 {
            continue;
        }
        let after_open = skip_optional_regex_ws(&prefix[open_idx + 2..]);
        if after_open.len() < tag.len() || !after_open.is_char_boundary(tag.len()) {
            continue;
        }
        let candidate = &after_open[..tag.len()];
        if !candidate.eq_ignore_ascii_case(tag) {
            continue;
        }
        let after_tag = &after_open[tag.len()..];
        if let Some(next_ch) = after_tag.chars().next() {
            if is_tag_name_char(next_ch) {
                continue;
            }
        }
        let Some(rel_end) = find_escaped_bracket_close_outside_char_class(after_tag) else {
            continue;
        };
        let between = &after_tag[rel_end..];
        if !is_whitespace_or_anchor_regex(between) {
            return true;
        }
    }
    false
}

/// Extracts lowercased bracket tag names that appear as paired `\[TAG\]...\[\/TAG\]`
/// (with a non-trivial body matcher between open and close) inside a single alternation branch.
fn extract_paired_bracket_tags_in_branch(branch: &str, out: &mut HashSet<String>) {
    if !branch.contains(r"\[") || !branch.contains(r"\]") {
        return;
    }

    static CLOSING_SINGLE_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\\\[\\?/(?:\\s\*|\s)*([A-Za-z\p{Han}][A-Za-z0-9_\-\p{Han}]{0,31})(?:\\s\*|\s)*\\\]",
        )
        .expect("valid single closing bracket tag regex")
    });
    static CLOSING_GROUP_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\\\[\\?/(?:\\s\*|\s)*\((?:\?:)?([A-Za-z0-9_\-\p{Han}|]+)\)(?:\\s\*|\s)*\\\]",
        )
        .expect("valid grouped closing bracket tag regex")
    });
    static OPENING_GROUP_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\\\[(?:\\s\*|\s)*\((?:\?:)?([A-Za-z0-9_\-\p{Han}|]+)\)")
            .expect("valid grouped opening bracket tag regex")
    });
    static BACKREF_PAIR_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\\\[\(([A-Za-z0-9_\-\p{Han}|]+)\)\\\]([\s\S]+?)\\\[\\?/\\[1-9]\\\]",
        )
        .expect("valid backref paired bracket tag regex")
    });

    for caps in CLOSING_SINGLE_RE.captures_iter(branch) {
        let Some(full) = caps.get(0) else { continue };
        let Some(tag_m) = caps.get(1) else { continue };
        if count_preceding_backslashes(branch, full.start()) % 2 != 0 {
            continue;
        }
        let tag = tag_m.as_str();
        if is_valid_bracket_tag_name(tag)
            && prefix_has_paired_opening_tag_with_body(&branch[..full.start()], tag)
        {
            out.insert(tag.to_ascii_lowercase());
        }
    }

    for caps in CLOSING_GROUP_RE.captures_iter(branch) {
        let Some(full) = caps.get(0) else { continue };
        let Some(group_m) = caps.get(1) else { continue };
        if count_preceding_backslashes(branch, full.start()) % 2 != 0 {
            continue;
        }
        let closing_tags: HashSet<String> = group_m
            .as_str()
            .split('|')
            .filter(|t| is_valid_bracket_tag_name(t))
            .map(|t| t.to_ascii_lowercase())
            .collect();
        if closing_tags.is_empty() {
            continue;
        }
        let prefix = &branch[..full.start()];
        for open_caps in OPENING_GROUP_RE.captures_iter(prefix) {
            let Some(open_full) = open_caps.get(0) else { continue };
            let Some(open_group) = open_caps.get(1) else { continue };
            if count_preceding_backslashes(prefix, open_full.start()) % 2 != 0 {
                continue;
            }
            let after_open = &prefix[open_full.end()..];
            let Some(rel_end) = find_escaped_bracket_close_outside_char_class(after_open) else {
                continue;
            };
            let between = &after_open[rel_end..];
            if is_whitespace_or_anchor_regex(between) {
                continue;
            }
            for t in open_group.as_str().split('|') {
                let lower = t.to_ascii_lowercase();
                if closing_tags.contains(&lower) {
                    out.insert(lower);
                }
            }
        }
    }

    for caps in BACKREF_PAIR_RE.captures_iter(branch) {
        let Some(full) = caps.get(0) else { continue };
        let Some(group_m) = caps.get(1) else { continue };
        let Some(between_m) = caps.get(2) else { continue };
        if count_preceding_backslashes(branch, full.start()) % 2 != 0 {
            continue;
        }
        if is_whitespace_or_anchor_regex(between_m.as_str()) {
            continue;
        }
        for t in group_m.as_str().split('|') {
            if is_valid_bracket_tag_name(t) {
                out.insert(t.to_ascii_lowercase());
            }
        }
    }
}

/// Collects lowercased bracket tag names declared as paired `\[TAG\]...\[\/TAG\]` blocks
/// by enabled display regex scripts targeting AI output.
fn collect_declared_display_bracket_tags(scripts: &[RegexScript]) -> HashSet<String> {
    let mut declared = HashSet::new();
    for script in scripts {
        if !script.enabled || script.find_regex.trim().is_empty() {
            continue;
        }
        if !(script.markdown_only || !script.prompt_only) {
            continue;
        }
        if !script.placement.is_empty() && !script.placement.contains(&RegexPlacement::AiOutput) {
            continue;
        }
        let spec = parse_js_or_plain_regex(script.find_regex.trim());
        if !spec.pattern.contains(r"\[") {
            continue;
        }
        let (_, body) = peel_inline_flag_prefix(spec.pattern.as_ref());
        let (unwrapped, _) = unwrap_outer_non_capturing_group(body);
        for branch in split_top_level_alternations(unwrapped) {
            extract_paired_bracket_tags_in_branch(branch, &mut declared);
        }
    }
    declared
}

fn parse_shell_only_branch(branch: &str) -> Option<ShellOnlyBranch<'_>> {
    let open_idx = branch.find(r"\[")?;
    if count_preceding_backslashes(branch, open_idx) % 2 != 0 {
        return None;
    }
    let close_idx = branch.rfind(r"\]")?;
    if close_idx <= open_idx + 2 || count_preceding_backslashes(branch, close_idx) % 2 != 0 {
        return None;
    }

    let prefix = &branch[..open_idx];
    let inner = &branch[open_idx + 2..close_idx];
    let suffix = &branch[close_idx + 2..];

    if !is_whitespace_or_anchor_regex(prefix) || !is_whitespace_or_anchor_regex(suffix) {
        return None;
    }
    if inner.contains(r"\[") || inner.contains(r"\]") {
        return None;
    }

    const SLASH_PREFIXES: &[(&str, ShellSlashKind)] = &[
        (r"(?:\/)?", ShellSlashKind::Optional),
        (r"(?:\/?)", ShellSlashKind::Optional),
        (r"(?:/)?", ShellSlashKind::Optional),
        (r"(?:/?)", ShellSlashKind::Optional),
        (r"(\/)?", ShellSlashKind::Optional),
        (r"(\/?)", ShellSlashKind::Optional),
        (r"(/)?", ShellSlashKind::Optional),
        (r"(/?)", ShellSlashKind::Optional),
        (r"[\/]?", ShellSlashKind::Optional),
        (r"[/]?", ShellSlashKind::Optional),
        (r"\\?\/?", ShellSlashKind::Optional),
        (r"\/?", ShellSlashKind::Optional),
        (r"/?", ShellSlashKind::Optional),
        (r"[\/]", ShellSlashKind::CloseOnly),
        (r"[/]", ShellSlashKind::CloseOnly),
        (r"\\?\/", ShellSlashKind::CloseOnly),
        (r"\/", ShellSlashKind::CloseOnly),
        (r"/", ShellSlashKind::CloseOnly),
    ];

    let mut slash_len = 0usize;
    let mut slash_kind = ShellSlashKind::OpenOnly;
    for &(tok, kind) in SLASH_PREFIXES {
        if inner.starts_with(tok) {
            slash_len = tok.len();
            slash_kind = kind;
            break;
        }
    }

    let after_slash = &inner[slash_len..];
    let after_ws = skip_optional_regex_ws(after_slash);
    let ws_consumed = after_slash.len() - after_ws.len();
    let slash_token = &inner[..slash_len + ws_consumed];
    let rest = after_ws;

    let (group_open, group_close, tags_body) = if rest.starts_with("(?:") && rest.ends_with(')') {
        ("(?:", ")", &rest[3..rest.len() - 1])
    } else if rest.starts_with('(') && !rest.starts_with("(?") && rest.ends_with(')') {
        ("(", ")", &rest[1..rest.len() - 1])
    } else {
        ("", "", rest)
    };

    if tags_body.is_empty() {
        return None;
    }

    let tags: Vec<&str> = if group_open.is_empty() {
        if !is_valid_bracket_tag_name(tags_body) {
            return None;
        }
        vec![tags_body]
    } else {
        let mut parsed = Vec::new();
        for tok in tags_body.split('|') {
            if !is_valid_bracket_tag_name(tok) {
                return None;
            }
            parsed.push(tok);
        }
        if parsed.is_empty() {
            return None;
        }
        parsed
    };

    Some(ShellOnlyBranch {
        prefix,
        slash_token,
        slash_kind,
        group_open,
        group_close,
        tags,
        suffix,
    })
}

fn rebuild_shell_only_branch(shell: &ShellOnlyBranch<'_>, kept_tags: &[&str]) -> String {
    if kept_tags.len() == 1 {
        format!(
            "{}\\[{}{}\\]",
            shell.prefix, shell.slash_token, kept_tags[0]
        ) + shell.suffix
    } else {
        let open = if shell.group_open.is_empty() {
            "(?:"
        } else {
            shell.group_open
        };
        let close = if shell.group_close.is_empty() {
            ")"
        } else {
            shell.group_close
        };
        format!(
            "{}\\[{}{}{}{}\\]",
            shell.prefix,
            shell.slash_token,
            open,
            kept_tags.join("|"),
            close
        ) + shell.suffix
    }
}

/// Neutralizes shell-only `[TAG]` / `[/TAG]` stripping branches in a `promptOnly` cleanup script
/// for any tag that has a paired display script and does NOT already have a full-body strip branch
/// in the same script. All non-shell branches (`<style>...`, `<div>...`, `\[CG\][\s\S]*?\[\/CG\]`,
/// etc.) and full-body/non-display tags remain untouched.
fn neutralize_prompt_only_shell_strip(
    pattern: &str,
    declared_display_tags: &HashSet<String>,
) -> Option<NeutralizedPattern> {
    if declared_display_tags.is_empty() || !pattern.contains(r"\[") {
        return None;
    }

    let (inline_flags, body) = peel_inline_flag_prefix(pattern);
    let (unwrapped, outer_group_depth) = unwrap_outer_non_capturing_group(body);
    let branches = split_top_level_alternations(unwrapped);

    let mut full_body_stripped = HashSet::new();
    let mut parsed_shells = Vec::with_capacity(branches.len());
    let mut open_shell_tags = HashSet::new();
    let mut close_shell_tags = HashSet::new();

    for &branch in &branches {
        extract_paired_bracket_tags_in_branch(branch, &mut full_body_stripped);
        let parsed = parse_shell_only_branch(branch);
        if let Some(ref shell) = parsed {
            for &tag in &shell.tags {
                let lower = tag.to_ascii_lowercase();
                match shell.slash_kind {
                    ShellSlashKind::Optional => {
                        open_shell_tags.insert(lower.clone());
                        close_shell_tags.insert(lower);
                    }
                    ShellSlashKind::OpenOnly => {
                        open_shell_tags.insert(lower);
                    }
                    ShellSlashKind::CloseOnly => {
                        close_shell_tags.insert(lower);
                    }
                }
            }
        }
        parsed_shells.push(parsed);
    }

    let mut new_branches = Vec::with_capacity(branches.len());
    let mut protected_tags = Vec::new();
    let mut protected_seen = HashSet::new();
    let mut modified = false;

    for (&raw_branch, parsed_shell) in branches.iter().zip(parsed_shells.into_iter()) {
        let Some(shell) = parsed_shell else {
            new_branches.push(raw_branch.to_string());
            continue;
        };

        let mut kept_tags = Vec::with_capacity(shell.tags.len());
        let mut branch_modified = false;
        for &tag in &shell.tags {
            let lower = tag.to_ascii_lowercase();
            let should_protect = declared_display_tags.contains(&lower)
                && !full_body_stripped.contains(&lower)
                && open_shell_tags.contains(&lower)
                && close_shell_tags.contains(&lower);
            if should_protect {
                branch_modified = true;
                modified = true;
                if protected_seen.insert(lower) {
                    protected_tags.push(tag.to_string());
                }
            } else {
                kept_tags.push(tag);
            }
        }

        if !branch_modified {
            new_branches.push(raw_branch.to_string());
        } else if !kept_tags.is_empty() {
            new_branches.push(rebuild_shell_only_branch(&shell, &kept_tags));
        }
    }

    if !modified {
        return None;
    }

    if new_branches.is_empty() {
        return Some(NeutralizedPattern {
            pattern: None,
            protected_tags,
        });
    }

    let mut rebuilt = new_branches.join("|");
    for _ in 0..outer_group_depth {
        rebuilt = format!("(?:{rebuilt})");
    }
    if !inline_flags.is_empty() {
        rebuilt = format!("{inline_flags}{rebuilt}");
    }

    Some(NeutralizedPattern {
        pattern: Some(rebuilt),
        protected_tags,
    })
}

fn expand_find_regex_macros(
    pattern: &str,
    escape_substituted: bool,
    ctx: &CbsContext<'_>,
    state: &mut CbsRuntimeState<'_>,
    roll_seq: &mut usize,
) -> String {
    if !escape_substituted {
        return expand_cbs_macros_stateful_with_seq(pattern, ctx, state, roll_seq);
    }
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let bytes = after.as_bytes();
        let mut depth = 1usize;
        let mut i = 0usize;
        let mut end = None;
        while i + 1 < bytes.len() {
            if bytes[i] == b'{' && bytes[i + 1] == b'{' {
                depth += 1;
                i += 2;
                continue;
            }
            if bytes[i] == b'}' && bytes[i + 1] == b'}' {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
                i += 2;
                continue;
            }
            i += 1;
        }
        let Some(close_idx) = end else {
            out.push_str("{{");
            rest = after;
            continue;
        };
        let raw_macro = &rest[start..start + 2 + close_idx + 2];
        let expanded = expand_cbs_macros_stateful_with_seq(raw_macro, ctx, state, roll_seq);
        if expanded != raw_macro {
            out.push_str(&regex::escape(&expanded));
        } else {
            out.push_str(raw_macro);
        }
        rest = &after[close_idx + 2..];
    }
    out.push_str(rest);
    out
}

fn expand_match_macro_for_js(raw: &str) -> String {
    if !raw.contains("{{") {
        return raw.to_string();
    }
    static MATCH_MACRO_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\{\{\s*match\s*\}\}").expect("valid {{match}} regex")
    });
    MATCH_MACRO_RE.replace_all(raw, "$$&").into_owned()
}

fn is_double_escaped_shorthand_trigger(byte: u8) -> bool {
    matches!(byte, b's' | b'S' | b'd' | b'D' | b'w' | b'W' | b'/')
}

fn is_standard_regex_escape_meta(byte: u8) -> bool {
    matches!(
        byte,
        b's' | b'S'
            | b'd'
            | b'D'
            | b'w'
            | b'W'
            | b'b'
            | b'B'
            | b't'
            | b'r'
            | b'n'
            | b'v'
            | b'/'
            | b'('
            | b')'
            | b'['
            | b']'
            | b'{'
            | b'}'
            | b'?'
            | b'*'
            | b'+'
            | b'.'
            | b'^'
            | b'$'
            | b'|'
    )
}

fn build_repaired_double_escaped_js_regex_candidate(pattern: &str) -> Option<String> {
    if !pattern.contains(r"\\") {
        return None;
    }

    let bytes = pattern.as_bytes();
    let mut has_double_escaped_shorthand = false;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        let run_start = i;
        while i < bytes.len() && bytes[i] == b'\\' {
            i += 1;
        }
        let slash_count = i - run_start;
        if let Some(&next) = bytes.get(i) {
            if slash_count % 2 == 1 && is_standard_regex_escape_meta(next) {
                // Legitimate single-escaped regex token (including odd runs like `\\\w` =
                // literal `\` followed by `\w`) proves the pattern was not uniformly double-escaped.
                return None;
            }
            if slash_count == 2 && is_double_escaped_shorthand_trigger(next) {
                has_double_escaped_shorthand = true;
            }
        }
    }

    if !has_double_escaped_shorthand {
        return None;
    }

    let mut out = String::with_capacity(pattern.len());
    let mut cursor = 0usize;
    i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        let run_start = i;
        while i < bytes.len() && bytes[i] == b'\\' {
            i += 1;
        }
        let slash_count = i - run_start;
        if slash_count == 2 && bytes.get(i).copied().is_some_and(is_standard_regex_escape_meta) {
            out.push_str(&pattern[cursor..run_start]);
            out.push('\\');
            cursor = i;
        }
    }
    out.push_str(&pattern[cursor..]);
    (out != pattern).then_some(out)
}

/// Conservatively repairs a JS `/.../` regex pattern that was uniformly double-escaped
/// (for example via copy-pasting raw JSON into a SillyTavern regex field, turning `[\s\S]`
/// into `[\\s\\S]` and `<\/summary>` into `<\\/summary>`).
///
/// Triggers ONLY when:
/// 1. The pattern contains at least one double-escaped shorthand/slash token (`\\s`, `\\S`,
///    `\\d`, `\\D`, `\\w`, `\\W`, `\\/`);
/// 2. The pattern contains NO legitimate single-escaped standard regex metacharacter tokens
///    (odd backslash runs like `\s`, `\/`, `\\\w`), avoiding false positives on literal-backslash
///    regexes;
/// 3. Unescaping one layer of `\\` before standard regex metacharacters
///    (`sSdDwWbBtrnv/()[]{}?*+.^$|`) compiles cleanly under `CompiledScriptRegex` (including
///    the `BoaJs` variable-length lookbehind tier).
pub fn repair_double_escaped_js_regex_pattern(pattern: &str) -> Option<String> {
    let candidate = build_repaired_double_escaped_js_regex_candidate(pattern)?;
    let compiles =
        CompiledScriptRegex::compile_cached(&candidate, false, false, false, true, false).is_ok()
            || CompiledScriptRegex::compile_cached(&candidate, false, false, false, true, true)
                .is_ok();
    compiles.then_some(candidate)
}

fn repair_double_escaped_js_regex_pattern_with_flags(
    pattern: &str,
    case_insensitive: bool,
    multi_line: bool,
    dot_matches_new_line: bool,
    global: bool,
    unicode: bool,
) -> Option<String> {
    let candidate = build_repaired_double_escaped_js_regex_candidate(pattern)?;
    let compiles = CompiledScriptRegex::compile_cached(
        &candidate,
        case_insensitive,
        multi_line,
        dot_matches_new_line,
        global,
        unicode,
    )
    .is_ok();
    compiles.then_some(candidate)
}

struct ParsedRegexSpec<'a> {
    pattern: std::borrow::Cow<'a, str>,
    case_insensitive: bool,
    multi_line: bool,
    dot_matches_new_line: bool,
    global: bool,
    unicode: bool,
}

fn parse_js_or_plain_regex(raw: &str) -> ParsedRegexSpec<'_> {
    if let Some(after_first) = raw.strip_prefix('/') {
        if let Some(last_slash) = after_first.rfind('/') {
            if last_slash > 0 {
                let pat = &after_first[..last_slash];
                let flags = &after_first[last_slash + 1..];
                if flags
                    .bytes()
                    .all(|b| matches!(b, b'i' | b'g' | b'm' | b'u' | b's' | b'y' | b'd' | b'v'))
                {
                    let case_insensitive = flags.contains('i');
                    let multi_line = flags.contains('m');
                    let dot_matches_new_line = flags.contains('s');
                    // Match JS non-global semantics when `/pat/` omits `g`.
                    let global = flags.contains('g');
                    let unicode = flags.contains('u') || flags.contains('v');
                    let pattern = repair_double_escaped_js_regex_pattern_with_flags(
                        pat,
                        case_insensitive,
                        multi_line,
                        dot_matches_new_line,
                        global,
                        unicode,
                    )
                    .map(std::borrow::Cow::Owned)
                    .unwrap_or(std::borrow::Cow::Borrowed(pat));
                    return ParsedRegexSpec {
                        pattern,
                        case_insensitive,
                        multi_line,
                        dot_matches_new_line,
                        global,
                        unicode,
                    };
                }
            }
        }
    }
    ParsedRegexSpec {
        pattern: std::borrow::Cow::Borrowed(raw),
        case_insensitive: false,
        multi_line: false,
        dot_matches_new_line: false,
        global: true,
        unicode: false,
    }
}

/// Convert common JS replacement sequences (`$1`, `$&`, `$<name>`) into Rust regex syntax
/// (`${1}`, `${0}`, `${name}`), only rewriting `$N`/`$NN` when that capture group exists
/// (`1..=max_group`) and escaping any other `$` (e.g. JS template literals `${price}`,
/// jQuery `$el`, `$USD`, `$0`, `$100` currency) as `$$` so Rust `regex`/`fancy_regex`
/// preserves it literally instead of erasing it as a missing capture group.
fn normalize_js_replacement(raw: &str, max_group: usize) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() {
                match bytes[i + 1] {
                    b'&' => {
                        out.push_str("${0}");
                        i += 2;
                        continue;
                    }
                    b'$' => {
                        out.push_str("$$");
                        i += 2;
                        continue;
                    }
                    b'<' => {
                        if let Some(rel_close) = raw[i + 2..].find('>') {
                            let name = &raw[i + 2..i + 2 + rel_close];
                            if !name.is_empty()
                                && name
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                            {
                                out.push_str("${");
                                out.push_str(name);
                                out.push('}');
                                i = i + 2 + rel_close + 1;
                                continue;
                            }
                        }
                    }
                    b'0'..=b'9' => {
                        let two_digit = (i + 2 < bytes.len() && bytes[i + 2].is_ascii_digit())
                            .then(|| raw[i + 1..i + 3].parse::<usize>().ok())
                            .flatten();
                        if let Some(n) = two_digit.filter(|&n| n >= 1 && n <= max_group) {
                            out.push_str("${");
                            out.push_str(&n.to_string());
                            out.push('}');
                            i += 3;
                            continue;
                        }
                        let one_digit = (bytes[i + 1] - b'0') as usize;
                        if one_digit >= 1 && one_digit <= max_group {
                            out.push_str("${");
                            out.push(bytes[i + 1] as char);
                            out.push('}');
                            i += 2;
                            continue;
                        }
                    }
                    _ => {}
                }
            }
            // Any unmatched `$` (`${expr}`, `$ident`, `$0`, out-of-range `$N`, malformed `$<...`,
            // or trailing `$`) must be escaped as `$$` so Rust `regex`/`fancy_regex` keeps `$`.
            out.push_str("$$");
            i += 1;
            continue;
        }
        let ch = raw[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_js_regex_scripts_with_fancy_lookaround_and_backreference_fallback() {
        let scripts = vec![
            RegexScript {
                id: "strip_think".into(),
                name: "Strip Thinking".into(),
                enabled: true,
                find_regex: "/<thinking>[\\s\\S]*?<\\/thinking>/gis".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: true,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "wrap_tag".into(),
                name: "Wrap Quotes".into(),
                enabled: true,
                find_regex: "/\\[(.*?)\\]/g".into(),
                replace_string: "「$1」".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "pcre_lookaround".into(),
                name: "PCRE Lookbehind".into(),
                enabled: true,
                find_regex: "/(?<=「)world(?=」)/g".into(),
                replace_string: "Elaina".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "pcre_backref".into(),
                name: "Dedup Word".into(),
                enabled: true,
                find_regex: "/\\b(\\w+)\\s+\\1\\b/gi".into(),
                replace_string: "$1".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "invalid_syntax".into(),
                name: "Broken Bracket".into(),
                enabled: true,
                find_regex: "/[unclosed/g".into(),
                replace_string: "x".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let report = apply_regex_scripts(
            "<thinking>draft</thinking>Hello Hello [world]!",
            &scripts,
            RegexPlacement::AiOutput,
            true,
        );
        assert_eq!(report.output, "Hello 「Elaina」!");
        assert_eq!(
            report.applied_names,
            vec!["Strip Thinking", "Wrap Quotes", "PCRE Lookbehind", "Dedup Word"]
        );
        assert_eq!(report.warnings.len(), 1);
    }

    #[test]
    fn skips_markdown_only_html_ui_widget_scripts_in_prompt_only_pass() {
        let html_widget = RegexScript {
            id: "status_panel".into(),
            name: "Status HTML Panel".into(),
            enabled: true,
            find_regex: "/<StatusPlaceHolderImpl\\/>/g".into(),
            replace_string: "```html\n<!DOCTYPE html><html><style>.box{}</style><div>UI</div><script>window.Mvu</script></html>\n```".into(),
            placement: vec![RegexPlacement::AiOutput],
            markdown_only: true,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        };

        // Backend prompt pass (`for_display = false`) always skips `markdown_only` scripts,
        // leaving display-regex HTML rendering strictly to the frontend display engine.
        let report = apply_regex_scripts(
            "旅途继续。<StatusPlaceHolderImpl/>",
            &[html_widget],
            RegexPlacement::AiOutput,
            false,
        );
        assert_eq!(report.output, "旅途继续。<StatusPlaceHolderImpl/>");
        assert!(report.applied_names.is_empty());
    }

    #[test]
    fn falls_back_to_bounded_boa_js_regex_for_variable_length_lookbehind() {
        // Variable-length lookbehind `(?<!['"`]|[:=][ \t]+['"])` is rejected by fancy-regex
        // ("Look-behind assertion without constant size") but valid in ES2018 JS RegExp.
        let script = RegexScript {
            id: "var_lb".into(),
            name: "ES2018 Variable Lookbehind".into(),
            enabled: true,
            find_regex: r#"/(?<!`|[=:]\s+")<note>([^<]+)<\/note>/g"#.into(),
            replace_string: "($1)".into(),
            placement: vec![RegexPlacement::PromptOnly],
            markdown_only: false,
            prompt_only: true,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        };
        let report = apply_regex_scripts(
            r#"正常文本 <note>保留括号</note> 以及示例 = "<note>不替换</note>""#,
            &[script],
            RegexPlacement::PromptOnly,
            false,
        );
        assert!(report.warnings.is_empty(), "warnings: {:?}", report.warnings);
        assert_eq!(
            report.output,
            r#"正常文本 (保留括号) 以及示例 = "<note>不替换</note>""#
        );
        assert_eq!(report.applied_names, vec!["ES2018 Variable Lookbehind"]);
    }

    #[test]
    fn expands_match_macro_and_respects_min_max_depth() {
        let scripts = vec![
            RegexScript {
                id: "wrap_match".into(),
                name: "Wrap Match Macro".into(),
                enabled: true,
                find_regex: "/secret_word/gi".into(),
                replace_string: "«{{match}}»".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "prune_old_summary".into(),
                name: "Prune Older Than Depth 2".into(),
                enabled: true,
                find_regex: "/<summary>[\\s\\S]*?<\\/summary>/gi".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: Some(2),
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let wrapped = apply_regex_scripts_with_depth(
            "Keep SECRET_WORD safe",
            &scripts,
            RegexPlacement::PromptOnly,
            false,
            Some(0),
        );
        assert_eq!(wrapped.output, "Keep «SECRET_WORD» safe");

        let recent = apply_regex_scripts_with_depth(
            "正文。<summary>近期小结</summary>",
            &scripts,
            RegexPlacement::AiOutput,
            false,
            Some(1),
        );
        assert!(recent.output.contains("<summary>近期小结</summary>"));
        let older = apply_regex_scripts_with_depth(
            "旧正文。<summary>陈旧小结</summary>",
            &scripts,
            RegexPlacement::AiOutput,
            false,
            Some(2),
        );
        assert_eq!(older.output, "旧正文。");
    }

    #[test]
    fn trim_strings_only_strip_matched_captures_without_corrupting_outer_prose() {
        let scripts = vec![RegexScript {
            id: "trim_fence_inside_tag".into(),
            name: "Unwrap Fenced Block".into(),
            enabled: true,
            find_regex: "/<panel>([\\s\\S]*?)<\\/panel>/g".into(),
            replace_string: "<div>$1</div>".into(),
            placement: vec![RegexPlacement::AiOutput],
            markdown_only: false,
            prompt_only: false,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: vec!["```".into()],
            substitute_regex: 0,
        }];

        let input = "正文代码块：\n```rust\nfn main() {}\n```\n<panel>```状态内容```</panel>";
        let report = apply_regex_scripts(input, &scripts, RegexPlacement::AiOutput, false);
        assert!(
            report.output.contains("```rust\nfn main() {}\n```"),
            "outer unrelated code fence must remain intact: {}",
            report.output
        );
        assert!(
            report.output.contains("<div>状态内容</div>"),
            "trim_strings must strip fences inside captured group: {}",
            report.output
        );
    }

    #[test]
    fn supports_js_named_capture_groups_and_cbs_macro_substitution_in_regex() {
        use std::collections::BTreeMap;

        let ctx = CbsContext {
            char_name: "顾清澜",
            user_name: "A.B (1)",
            session_id: "sess_rx",
            turn_index: 1,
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
        let mut roll_seq = 0usize;

        let scripts = vec![
            RegexScript {
                id: "meow_escape".into(),
                name: "思维链标签转义".into(),
                enabled: true,
                find_regex: "/<(?<tag>/?think_nya)>/gi".into(),
                replace_string: "&lt;&#8203;$<tag>&gt;".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "sub_escaped".into(),
                name: "Escaped User Find + CBS Replace".into(),
                enabled: true,
                find_regex: "/{{user}}/g".into(),
                replace_string: "[{{char}}→{{match}}]".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 2,
            },
        ];

        // "AXB (1)" must NOT match escaped "A.B (1)"; literal "A.B (1)" MUST match!
        let report = apply_regex_scripts_with_context(
            "<think_nya>hi</think_nya> AXB (1) vs A.B (1)",
            &scripts,
            RegexPlacement::AiOutput,
            false,
            Some(1),
            Some((&ctx, &mut state, &mut roll_seq)),
        );
        assert!(report.warnings.is_empty(), "warnings: {:?}", report.warnings);
        assert_eq!(
            report.output,
            "&lt;&#8203;think_nya&gt;hi&lt;&#8203;/think_nya&gt; AXB (1) vs [顾清澜→A.B (1)]"
        );
    }

    #[test]
    fn skips_depth_gated_scripts_when_message_depth_is_none() {
        let scripts = vec![
            RegexScript {
                id: "min_d1".into(),
                name: "Min Depth 1".into(),
                enabled: true,
                find_regex: "/OLD_TAG/g".into(),
                replace_string: "STRIPPED".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: Some(1),
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "unbounded".into(),
                name: "Unbounded".into(),
                enabled: true,
                find_regex: "/ALWAYS/g".into(),
                replace_string: "DONE".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        // When message_depth is None (e.g. System/preset block), depth-gated script MUST be skipped
        // while unbounded script still executes.
        let none_rep = apply_regex_scripts_with_depth(
            "OLD_TAG ALWAYS",
            &scripts,
            RegexPlacement::PromptOnly,
            false,
            None,
        );
        assert_eq!(none_rep.output, "OLD_TAG DONE");

        let d1_rep = apply_regex_scripts_with_depth(
            "OLD_TAG ALWAYS",
            &scripts,
            RegexPlacement::PromptOnly,
            false,
            Some(1),
        );
        assert_eq!(d1_rep.output, "STRIPPED DONE");
    }

    #[test]
    fn supports_es_flags_dv_non_global_empty_flags_boa_unicode_and_literal_currency_dollars() {
        let scripts = vec![
            // 1. Empty flags `/foo/` must replace ONLY the first match (JS non-global semantics).
            RegexScript {
                id: "non_global".into(),
                name: "First Only".into(),
                enabled: true,
                find_regex: "/foo/".into(),
                replace_string: "BAR".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            // 2. ES `d` / `v` flags accepted cleanly rather than falling back to literal `/.../`.
            RegexScript {
                id: "es_dv".into(),
                name: "ES d/v Flags".into(),
                enabled: true,
                find_regex: "/alpha/gd".into(),
                replace_string: "ALPHA".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            // 3. `$100` currency in replacement with 0 capture groups must NOT be erased!
            RegexScript {
                id: "currency".into(),
                name: "Price Currency".into(),
                enabled: true,
                find_regex: "/PRICE/g".into(),
                replace_string: "$100".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            // 4. BoaJs fallback (variable-length lookbehind) preserves `u` flag for `\p{Script=Han}`.
            RegexScript {
                id: "boa_unicode".into(),
                name: "Boa Unicode Lookbehind".into(),
                enabled: true,
                find_regex: r"/(?<!「\s*|\p{Script=Han})\p{Script=Han}+/gu".into(),
                replace_string: "[$&]".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let rep = apply_regex_scripts(
            "foo foo alpha alpha PRICE 汉字 「保留」",
            &scripts,
            RegexPlacement::PromptOnly,
            false,
        );
        assert!(rep.warnings.is_empty(), "warnings: {:?}", rep.warnings);
        assert_eq!(rep.output, "BAR foo ALPHA ALPHA $100 [汉字] 「保留」");
    }

    #[test]
    fn preserves_js_template_dollars_identifiers_and_out_of_range_refs_across_all_engines() {
        // Verify each pattern compiles to the intended engine tier (Linear / Fancy / BoaJs).
        assert!(matches!(
            *CompiledScriptRegex::compile_cached(r"ITEM:(\[?\w+\]?)", false, false, false, true, false)
                .unwrap(),
            CompiledScriptRegex::Linear(_)
        ));
        assert!(matches!(
            *CompiledScriptRegex::compile_cached(r"(?<=TAG:)(\[?\w+\]?)", false, false, false, true, false)
                .unwrap(),
            CompiledScriptRegex::Fancy(_)
        ));
        assert!(matches!(
            *CompiledScriptRegex::compile_cached(
                r#"(?<!`|[=:]\s+")ITEM:(\[?\w+\]?)"#,
                false,
                false,
                false,
                true,
                false
            )
            .unwrap(),
            CompiledScriptRegex::BoaJs { .. }
        ));
        assert!(matches!(
            *CompiledScriptRegex::compile_cached(
                r#"(?<!`|[=:]\s+")PRICE"#,
                false,
                false,
                false,
                true,
                false
            )
            .unwrap(),
            CompiledScriptRegex::BoaJs { .. }
        ));

        let make_script = |id: &str, find_regex: &str, replace_string: &str, trims: Vec<String>| {
            RegexScript {
                id: id.into(),
                name: id.into(),
                enabled: true,
                find_regex: find_regex.into(),
                replace_string: replace_string.into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: trims,
                substitute_regex: 0,
            }
        };

        // 1. 0-capture patterns: `${price}`, `$el`, `$USD`, `$0`, `$100`, plus real `$&` and `$$`
        let zero_cap_repl = "const s = `${price}`; $el.text('$USD $0 $100 $$ $&');";
        for (engine_name, find_regex, input, trims, expected_match) in [
            ("linear", "/PRICE/g", "PRICE", vec![], "PRICE"),
            ("linear_trim", "/\\[PRICE\\]/g", "[PRICE]", vec!["[".into(), "]".into()], "PRICE"),
            ("fancy", "/(?<=TAG:)PRICE/g", "TAG:PRICE", vec![], "PRICE"),
            (
                "fancy_trim",
                "/(?<=TAG:)\\[PRICE\\]/g",
                "TAG:[PRICE]",
                vec!["[".into(), "]".into()],
                "PRICE",
            ),
            (
                "boa",
                r#"/(?<!`|[=:]\s+")PRICE/g"#,
                "PRICE",
                vec![],
                "PRICE",
            ),
            (
                "boa_trim",
                r#"/(?<!`|[=:]\s+")\[PRICE\]/g"#,
                "[PRICE]",
                vec!["[".into(), "]".into()],
                "PRICE",
            ),
        ] {
            let rep = apply_regex_scripts(
                input,
                &[make_script(engine_name, find_regex, zero_cap_repl, trims)],
                RegexPlacement::AiOutput,
                true,
            );
            assert!(
                rep.warnings.is_empty(),
                "{engine_name} warnings: {:?}",
                rep.warnings
            );
            let prefix = if input.starts_with("TAG:") { "TAG:" } else { "" };
            let expected = format!(
                "{prefix}const s = `${{price}}`; $el.text('$USD $0 $100 $ {expected_match}');"
            );
            assert_eq!(rep.output, expected, "0-capture failed on {engine_name}");
        }

        // 2. 1-capture patterns: real `$1`, `$&`, `$$`, alongside `${price}`, `$el`, `$USD`, `$0`, `$200`
        let one_cap_repl = "`${price}` $el $USD $0 $200 $$ [$1|$&]";
        for (engine_name, find_regex, input, trims, expected_cap, expected_full) in [
            ("linear", r"/ITEM:(\w+)/g", "ITEM:sword", vec![], "sword", "ITEM:sword"),
            (
                "linear_trim",
                r"/ITEM:(\[\w+\])/g",
                "ITEM:[sword]",
                vec!["[".into(), "]".into()],
                "sword",
                "ITEM:sword",
            ),
            (
                "fancy",
                r"/(?<=TAG:)(\w+)/g",
                "TAG:sword",
                vec![],
                "sword",
                "sword",
            ),
            (
                "fancy_trim",
                r"/(?<=TAG:)(\[\w+\])/g",
                "TAG:[sword]",
                vec!["[".into(), "]".into()],
                "sword",
                "sword",
            ),
            (
                "boa",
                r#"/(?<!`|[=:]\s+")ITEM:(\w+)/g"#,
                "ITEM:sword",
                vec![],
                "sword",
                "ITEM:sword",
            ),
            (
                "boa_trim",
                r#"/(?<!`|[=:]\s+")ITEM:(\[\w+\])/g"#,
                "ITEM:[sword]",
                vec!["[".into(), "]".into()],
                "sword",
                "ITEM:sword",
            ),
        ] {
            let rep = apply_regex_scripts(
                input,
                &[make_script(engine_name, find_regex, one_cap_repl, trims)],
                RegexPlacement::AiOutput,
                true,
            );
            assert!(
                rep.warnings.is_empty(),
                "{engine_name} warnings: {:?}",
                rep.warnings
            );
            let prefix = if input.starts_with("TAG:") { "TAG:" } else { "" };
            let expected = format!(
                "{prefix}`${{price}}` $el $USD $0 $200 $ [{expected_cap}|{expected_full}]"
            );
            assert_eq!(rep.output, expected, "1-capture failed on {engine_name}");
        }
    }

    #[test]
    fn neutralizes_prompt_only_shell_strip_while_preserving_full_body_and_style_cleanup() {
        let scripts = vec![
            RegexScript {
                id: "disp_sys".into(),
                name: "渲染 SYS 面板".into(),
                enabled: true,
                find_regex: r"/\[SYS\]([\s\S]*?)\[\/SYS\]/g".into(),
                replace_string: "<div class=\"sys\">$1</div>".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: true,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "disp_chat".into(),
                name: "渲染 CHAT 面板".into(),
                enabled: true,
                find_regex: r"/\[CHAT\]([\s\S]*?)\[\/CHAT\]/g".into(),
                replace_string: "<div class=\"chat\">$1</div>".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: true,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "disp_cg".into(),
                name: "渲染 CG 卡片".into(),
                enabled: true,
                find_regex: r"/\[CG\]([\s\S]*?)\[\/CG\]/g".into(),
                replace_string: "<div class=\"gds-cg-card\">$1</div>".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: true,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "hide_ext_panel_tags".into(),
                name: "对AI隐藏扩展面板标记".into(),
                enabled: true,
                find_regex: r#"/<style>\.gds-cg-card[\s\S]*?<\/style>|<div class="gds-cg-card"[\s\S]*?<\/div><\/div><\/div>|\[CG\][\s\S]*?\[\/CG\]|\[\/?(?:SYS|QUEST|SHOP|STAGE|CHAT|FORUM|CG)\]/g"#.into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let history_turn = concat!(
            "<style>.gds-cg-card{color:red;}</style>",
            "<div class=\"gds-cg-card\"><div><div>card</div></div></div>",
            "[CG]柳若曦|SFW|4trix0[/CG]",
            "正文开始。\n",
            "[SYS]播报|标题|正文[/SYS]\n",
            "[CHAT]白玉兰|在线\n右|龙傲天|你好[/CHAT]\n",
            "[QUEST]无展示脚本的标签[/QUEST]"
        );

        let report =
            apply_regex_scripts(history_turn, &scripts, RegexPlacement::AiOutput, false);

        assert!(
            !report.output.contains(".gds-cg-card"),
            "style and div card branches must still be stripped: {}",
            report.output
        );
        assert!(
            !report.output.contains("柳若曦") && !report.output.contains("[CG]"),
            "full-body [CG]...[/CG] branch must still be stripped: {}",
            report.output
        );
        assert!(
            report.output.contains("[SYS]播报|标题|正文[/SYS]"),
            "[SYS] shell must remain intact in prompt history: {}",
            report.output
        );
        assert!(
            report
                .output
                .contains("[CHAT]白玉兰|在线\n右|龙傲天|你好[/CHAT]"),
            "[CHAT] shell must remain intact in prompt history: {}",
            report.output
        );
        // QUEST had no display script, so its shell branch remains active.
        assert!(
            !report.output.contains("[QUEST]") && !report.output.contains("[/QUEST]"),
            "non-display [QUEST] shell should remain untouched by neutralizer: {}",
            report.output
        );
        assert_eq!(report.warnings.len(), 1, "warnings: {:?}", report.warnings);
        assert!(
            report.warnings[0].contains("SYS")
                && report.warnings[0].contains("CHAT")
                && report.warnings[0].contains("对AI隐藏扩展面板标记"),
            "warning should list protected tags and script name: {}",
            report.warnings[0]
        );
    }

    #[test]
    fn preserves_full_body_strips_and_scripts_without_matching_display_scripts() {
        let scripts = vec![
            RegexScript {
                id: "disp_gds".into(),
                name: "渲染 GDS".into(),
                enabled: true,
                find_regex: r"/\[GDS\]([\s\S]*?)\[\/GDS\]/g".into(),
                replace_string: "<div>$1</div>".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: true,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "strip_gds_full".into(),
                name: "清理 GDS 正文".into(),
                enabled: true,
                find_regex: r"/\[GDS\][\s\S]*?\[\/GDS\]/g".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "strip_update_var".into(),
                name: "清理变量更新块".into(),
                enabled: true,
                find_regex: r"/<UpdateVariable>[\s\S]*?<\/UpdateVariable>/g".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "strip_unregistered_shell".into(),
                name: "清理无展示脚本外壳".into(),
                enabled: true,
                find_regex: r"/\[\/?(?:NOTE|META)\]/g".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let input = "开头[GDS]隐藏状态[/GDS]<UpdateVariable>x=1</UpdateVariable>[NOTE]保留正文[/NOTE]";
        let report = apply_regex_scripts(input, &scripts, RegexPlacement::AiOutput, false);
        assert_eq!(report.output, "开头保留正文");
        assert!(
            report.warnings.is_empty(),
            "full-body strips and scripts without matching display scripts must emit no warnings: {:?}",
            report.warnings
        );
    }

    #[test]
    fn neutralizes_paired_open_and_close_shell_branches_and_skips_when_empty() {
        let scripts = vec![
            RegexScript {
                id: "disp_sys".into(),
                name: "渲染 SYS".into(),
                enabled: true,
                find_regex: r"/\[SYS\]([\s\S]*?)\[\/SYS\]/g".into(),
                replace_string: "<section>$1</section>".into(),
                placement: Vec::new(), // empty placement applies to all placements including AiOutput
                markdown_only: true,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "paired_shell_only".into(),
                name: "分离式剥壳规则".into(),
                enabled: true,
                find_regex: r"/\[SYS\]|\[\/SYS\]/g".into(),
                replace_string: "".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let input = "前文[SYS]内容[/SYS]后文";
        let report = apply_regex_scripts(input, &scripts, RegexPlacement::AiOutput, false);
        assert_eq!(report.output, input);
        assert!(report.applied_names.is_empty());
        assert_eq!(report.warnings.len(), 1);
        assert!(
            report.warnings[0].contains("[SYS]") && report.warnings[0].contains("分离式剥壳规则"),
            "warning: {:?}",
            report.warnings
        );
    }

    #[test]
    fn repairs_double_escaped_summary_pruner_with_min_depth_and_skips_details_foldouts() {
        let double_escaped_find =
            "/[\\\\s\\\\S]*?(?<!<details>\\\\s*)<summary>([\\\\s\\\\S]*?)<\\\\/summary>[\\\\s\\\\S]*/g";
        let expected_repaired =
            r"[\s\S]*?(?<!<details>\s*)<summary>([\s\S]*?)<\/summary>[\s\S]*";

        assert_eq!(
            repair_double_escaped_js_regex_pattern(
                r"[\\s\\S]*?(?<!<details>\\s*)<summary>([\\s\\S]*?)<\\/summary>[\\s\\S]*"
            )
            .as_deref(),
            Some(expected_repaired)
        );
        // Already single-escaped pattern must return None (no redundant rewrite).
        assert_eq!(
            repair_double_escaped_js_regex_pattern(expected_repaired),
            None
        );

        let scripts = vec![RegexScript {
            id: "prune_summary_double_escaped".into(),
            name: "修剪小总结".into(),
            enabled: true,
            find_regex: double_escaped_find.into(),
            replace_string: "<summary>$1</summary>".into(),
            placement: vec![RegexPlacement::AiOutput],
            markdown_only: false,
            prompt_only: true,
            run_on_edit: false,
            min_depth: Some(24),
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        }];

        let story_turn = "长篇剧情正文第一段。\n第二段对话。\n<summary>角色在图书馆交换了线索</summary>\n<status>HP 100</status>";

        // Below min_depth=24: untouched.
        let recent = apply_regex_scripts_with_depth(
            story_turn,
            &scripts,
            RegexPlacement::AiOutput,
            false,
            Some(23),
        );
        assert!(recent.warnings.is_empty(), "warnings: {:?}", recent.warnings);
        assert_eq!(recent.output, story_turn);
        assert!(recent.applied_names.is_empty());

        // At min_depth=24: repaired pattern compiles via BoaJs and compresses to <summary>.
        let deep = apply_regex_scripts_with_depth(
            story_turn,
            &scripts,
            RegexPlacement::AiOutput,
            false,
            Some(24),
        );
        assert!(deep.warnings.is_empty(), "warnings: {:?}", deep.warnings);
        assert_eq!(deep.output, "<summary>角色在图书馆交换了线索</summary>");
        assert_eq!(deep.applied_names, vec!["修剪小总结"]);

        // UI foldout `<details><summary>...</summary>...</details>` alone must NOT be matched.
        let foldout_only = "正文描述。\n<details>\n  <summary>点击展开角色状态</summary>\n  <div>好感度 80</div>\n</details>";
        let foldout_rep = apply_regex_scripts_with_depth(
            foldout_only,
            &scripts,
            RegexPlacement::AiOutput,
            false,
            Some(25),
        );
        assert!(
            foldout_rep.warnings.is_empty(),
            "warnings: {:?}",
            foldout_rep.warnings
        );
        assert_eq!(foldout_rep.output, foldout_only);
        assert!(foldout_rep.applied_names.is_empty());

        // Mixed turn: skips `<details><summary>` foldout and compresses to the standalone `<summary>`.
        let mixed_turn = concat!(
            "<details>\n  <summary>点击展开状态栏</summary>\n  <div>状态</div>\n</details>\n",
            "主线剧情推进。\n",
            "<summary>真正的小总结内容</summary>\n",
            "尾注"
        );
        let mixed_rep = apply_regex_scripts_with_depth(
            mixed_turn,
            &scripts,
            RegexPlacement::AiOutput,
            false,
            Some(24),
        );
        assert!(
            mixed_rep.warnings.is_empty(),
            "warnings: {:?}",
            mixed_rep.warnings
        );
        assert_eq!(mixed_rep.output, "<summary>真正的小总结内容</summary>");
    }

    #[test]
    fn double_escaped_repair_preserves_literal_backslash_plain_and_invalid_regexes() {
        // 1. Legitimate literal-backslash + shorthand (`C:\\Users\\\w+`) must NOT be repaired.
        assert_eq!(
            repair_double_escaped_js_regex_pattern(r"C:\\Users\\\w+"),
            None
        );
        // 2. Legitimate literal backslashes (`/\\\\/` and `/\\/`) must NOT be repaired.
        assert_eq!(repair_double_escaped_js_regex_pattern(r"\\\\"), None);
        assert_eq!(repair_double_escaped_js_regex_pattern(r"\\"), None);
        // 3. Mixed single-escaped + double-escaped tokens must NOT be repaired.
        assert_eq!(
            repair_double_escaped_js_regex_pattern(r"C:\\src\/\w+"),
            None
        );
        assert_eq!(
            repair_double_escaped_js_regex_pattern(r"C:\\Users\\docs\\file\.txt"),
            None
        );
        // 4. Invalid syntax after unescaping must return None.
        assert_eq!(
            repair_double_escaped_js_regex_pattern(r"[\\s\\S]*?((unclosed"),
            None
        );

        let scripts = vec![
            RegexScript {
                id: "win_path".into(),
                name: "Windows Path".into(),
                enabled: true,
                find_regex: r"/C:\\Users\\\w+/g".into(),
                replace_string: "<PATH>".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            RegexScript {
                id: "double_bs".into(),
                name: "Literal Double Backslash".into(),
                enabled: true,
                find_regex: r"/\\\\/g".into(),
                replace_string: "/".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            // Plain (non-`/…/`) regex must NOT trigger JS double-escape repair.
            RegexScript {
                id: "plain_non_js".into(),
                name: "Plain Non-JS Regex".into(),
                enabled: true,
                find_regex: r"<tag>[\\s\\S]*?<\\/tag>".into(),
                replace_string: "REPLACED".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
            // Double-escaped JS regex with multiple standard metacharacters repairs cleanly.
            RegexScript {
                id: "double_escaped_meta".into(),
                name: "Double Escaped Meta".into(),
                enabled: true,
                find_regex: r"/\\[TURN\\s+\\d+\\]\\b(\\w+)/g".into(),
                replace_string: "T:$1".into(),
                placement: vec![RegexPlacement::PromptOnly],
                markdown_only: false,
                prompt_only: true,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            },
        ];

        let rep = apply_regex_scripts(
            r"Path C:\Users\alice keeps \single and turns \\ into slash; <tag>中文不动</tag> [TURN 12]hero",
            &scripts,
            RegexPlacement::PromptOnly,
            false,
        );
        assert!(rep.warnings.is_empty(), "warnings: {:?}", rep.warnings);
        assert_eq!(
            rep.output,
            r"Path <PATH> keeps \single and turns / into slash; <tag>中文不动</tag> T:hero"
        );
    }
}
