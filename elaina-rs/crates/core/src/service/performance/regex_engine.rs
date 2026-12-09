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
}

impl CompiledScriptRegex {
    fn compile(
        pattern: &str,
        case_insensitive: bool,
        multi_line: bool,
        dot_matches_new_line: bool,
    ) -> Result<Self, String> {
        if let Ok(re) = RegexBuilder::new(pattern)
            .size_limit(128 * 1024)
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

        fancy_regex::RegexBuilder::new(&fancy_pat)
            .backtrack_limit(100_000)
            .delegate_size_limit(128 * 1024)
            .build()
            .map(Self::Fancy)
            .map_err(|e| e.to_string())
    }

    fn apply(&self, input: &str, replacement: &str, global: bool) -> String {
        match self {
            Self::Linear(re) => {
                if global {
                    re.replace_all(input, replacement).into_owned()
                } else {
                    re.replace(input, replacement).into_owned()
                }
            }
            Self::Fancy(re) => {
                if global {
                    re.replace_all(input, replacement).into_owned()
                } else {
                    re.replace(input, replacement).into_owned()
                }
            }
        }
    }
}

/// Apply ordered regex scripts matching `placement` (`UserInput`, `AiOutput`, `PromptOnly`).
/// When `for_display` is true, scripts flagged `prompt_only` are skipped; when false,
/// scripts flagged `markdown_only` are skipped.
pub fn apply_regex_scripts(
    input: &str,
    scripts: &[RegexScript],
    placement: RegexPlacement,
    for_display: bool,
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
        if for_display && script.prompt_only && !script.markdown_only {
            continue;
        }
        if !for_display && script.markdown_only && !script.prompt_only {
            continue;
        }

        let (pattern, case_insensitive, multi_line, dot_matches_new_line, global) =
            parse_js_or_plain_regex(script.find_regex.trim());

        let re = match CompiledScriptRegex::compile(
            pattern,
            case_insensitive,
            multi_line,
            dot_matches_new_line,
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

        let replacement = normalize_js_replacement(&script.replace_string);
        let next = re.apply(&current, replacement.as_str(), global);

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
}
