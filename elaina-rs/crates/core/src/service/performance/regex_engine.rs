//! Bounded SillyTavern-compatible Regex Script execution engine.
//!
//! Supports JS-style `/pattern/flags` literals as well as plain Rust regex strings.
//! Runs on linear-time `regex` by default (`size_limit = 128 KB`), and automatically
//! falls back to bounded `fancy-regex` (`backtrack_limit = 100_000`) when a SillyTavern
//! script uses PCRE lookaround (`(?=...)` / `(?<=...)`) or backreferences (`\1`).

use regex::RegexBuilder;

use crate::domain::stage::{RegexPlacement, RegexScript};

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

fn apply_boa_js_regex(
    input: &str,
    pattern: &str,
    flags: &str,
    raw_replacement: &str,
) -> Result<String, String> {
    let input_js = serde_json::to_string(input).map_err(|e| e.to_string())?;
    let pat_js = serde_json::to_string(pattern).map_err(|e| e.to_string())?;
    let flags_js = serde_json::to_string(flags).map_err(|e| e.to_string())?;
    let repl_js = serde_json::to_string(raw_replacement).map_err(|e| e.to_string())?;
    let script = format!(
        "(function() {{ const re = new RegExp({pat_js}, {flags_js}); return ({input_js}).replace(re, {repl_js}); }})()"
    );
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
    ) -> Result<std::sync::Arc<Self>, String> {
        use std::collections::HashMap;
        use std::sync::{Arc, Mutex, OnceLock};

        type CacheKey = (String, bool, bool, bool, bool);
        static CACHE: OnceLock<Mutex<HashMap<CacheKey, Result<Arc<CompiledScriptRegex>, String>>>> =
            OnceLock::new();

        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let key = (
            pattern.to_string(),
            case_insensitive,
            multi_line,
            dot_matches_new_line,
            global,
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
                // using variable-length lookbehind `(?<!...)` or large NFA patterns.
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

    fn apply(&self, input: &str, rust_replacement: &str, raw_js_replacement: &str, global: bool) -> String {
        match self {
            Self::Linear(re) => {
                if global {
                    re.replace_all(input, rust_replacement).into_owned()
                } else {
                    re.replace(input, rust_replacement).into_owned()
                }
            }
            Self::Fancy(re) => {
                if global {
                    re.replace_all(input, rust_replacement).into_owned()
                } else {
                    re.replace(input, rust_replacement).into_owned()
                }
            }
            Self::BoaJs { pattern, flags } => {
                apply_boa_js_regex(input, pattern, flags, raw_js_replacement)
                    .unwrap_or_else(|_| input.to_string())
            }
        }
    }
}

/// Detect SillyTavern `markdownOnly` UI/widget regex scripts that inject rich HTML/CSS/JS
/// (such as status dashboards or interactive `<StatusPlaceHolderImpl/>` widgets).
/// These scripts are evaluated live inside the sandboxed frontend iframe renderer rather than
/// mutating stored backend plain-text prose.
pub fn is_html_ui_regex_script(script: &RegexScript) -> bool {
    if !script.markdown_only || script.prompt_only {
        return false;
    }
    let lower = script.replace_string.to_ascii_lowercase();
    lower.contains("<!doctype")
        || lower.contains("<html")
        || lower.contains("<style")
        || lower.contains("<script")
        || lower.contains("<div")
        || lower.contains("<iframe")
        || lower.contains("<table")
        || lower.contains("<svg")
}

/// Apply ordered regex scripts matching `placement` (`UserInput`, `AiOutput`, `PromptOnly`).
/// When `for_display` is true, scripts flagged `prompt_only` and HTML/CSS/JS UI widget
/// `markdown_only` scripts are skipped; when false, scripts flagged `markdown_only` are skipped.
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
    let mut current = input.to_string();
    let mut applied_names = Vec::new();
    let mut warnings = Vec::new();

    for script in scripts {
        if !script.enabled || script.find_regex.trim().is_empty() {
            continue;
        }
        if !script.placement.contains(&placement) {
            continue;
        }
        if let Some(depth) = message_depth {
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
        if for_display && is_html_ui_regex_script(script) {
            continue;
        }
        if !for_display && script.markdown_only && !script.prompt_only {
            continue;
        }

        let (pattern, case_insensitive, multi_line, dot_matches_new_line, global) =
            parse_js_or_plain_regex(script.find_regex.trim());

        let re = match CompiledScriptRegex::compile_cached(
            pattern,
            case_insensitive,
            multi_line,
            dot_matches_new_line,
            global,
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

        let js_replacement = expand_match_macro_for_js(&script.replace_string);
        let rust_replacement = normalize_js_replacement(&js_replacement);
        let mut next = re.apply(&current, rust_replacement.as_str(), js_replacement.as_str(), global);
        if next != current && !script.trim_strings.is_empty() {
            for trim_tok in &script.trim_strings {
                if !trim_tok.is_empty() {
                    next = next.replace(trim_tok, "");
                }
            }
        }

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

fn expand_match_macro_for_js(raw: &str) -> String {
    if !raw.contains("{{") {
        return raw.to_string();
    }
    static MATCH_MACRO_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\{\{\s*match\s*\}\}").expect("valid {{match}} regex")
    });
    MATCH_MACRO_RE.replace_all(raw, "$$&").into_owned()
}

fn parse_js_or_plain_regex(raw: &str) -> (&str, bool, bool, bool, bool) {
    if let Some(after_first) = raw.strip_prefix('/') {
        if let Some(last_slash) = after_first.rfind('/') {
            if last_slash > 0 {
                let pat = &after_first[..last_slash];
                let flags = &after_first[last_slash + 1..];
                if flags
                    .bytes()
                    .all(|b| matches!(b, b'i' | b'g' | b'm' | b'u' | b's'))
                {
                    return (
                        pat,
                        flags.contains('i'),
                        flags.contains('m'),
                        flags.contains('s'),
                        flags.contains('g') || flags.is_empty(),
                    );
                }
            }
        }
    }
    (raw, false, false, false, true)
}

/// Convert common JS replacement sequences (`$1`, `$&`) into Rust regex syntax (`${1}`, `${0}`).
fn normalize_js_replacement(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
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
                b'0'..=b'9' => {
                    let start = i + 1;
                    let mut end = start + 1;
                    while end < bytes.len() && bytes[end].is_ascii_digit() {
                        end += 1;
                    }
                    out.push_str("${");
                    out.push_str(&raw[start..end]);
                    out.push('}');
                    i = end;
                    continue;
                }
                _ => {}
            }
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
    fn skips_markdown_only_html_ui_widget_scripts_in_backend_text_pass() {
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
        };
        assert!(is_html_ui_regex_script(&html_widget));

        let report = apply_regex_scripts(
            "旅途继续。<StatusPlaceHolderImpl/>",
            &[html_widget],
            RegexPlacement::AiOutput,
            true,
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
}
