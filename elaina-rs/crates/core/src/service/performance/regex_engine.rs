//! Bounded SillyTavern-compatible Regex Script execution engine.
//!
//! Supports JS-style `/pattern/flags` literals as well as plain Rust regex strings,
//! strictly bounded with `RegexBuilder::size_limit` so malicious or pathological
//! scripts can never stall or OOM a theater turn.

use regex::RegexBuilder;

use crate::domain::stage::{RegexPlacement, RegexScript};

#[derive(Debug, Clone, Default)]
pub struct RegexRunReport {
    pub output: String,
    pub applied_names: Vec<String>,
    pub warnings: Vec<String>,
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

        let compiled = RegexBuilder::new(pattern)
            .size_limit(128 * 1024)
            .case_insensitive(case_insensitive)
            .multi_line(multi_line)
            .dot_matches_new_line(dot_matches_new_line)
            .build();

        let re = match compiled {
            Ok(r) => r,
            Err(err) => {
                warnings.push(format!(
                    "正则脚本「{}」跳过（不支持或语法错误）: {err}",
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
        let next = if global {
            re.replace_all(&current, replacement.as_str()).into_owned()
        } else {
            re.replace(&current, replacement.as_str()).into_owned()
        };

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
    fn applies_js_regex_scripts_and_reports_unsupported_lookaround_safely() {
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
                id: "bad_lookahead".into(),
                name: "PCRE Lookahead".into(),
                enabled: true,
                find_regex: "/(?=foo)bar/g".into(),
                replace_string: "baz".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: false,
                prompt_only: false,
                run_on_edit: false,
            },
        ];

        let report = apply_regex_scripts(
            "<thinking>draft</thinking>Hello [world]!",
            &scripts,
            RegexPlacement::AiOutput,
            true,
        );
        assert_eq!(report.output, "Hello 「world」!");
        assert_eq!(report.applied_names, vec!["Strip Thinking", "Wrap Quotes"]);
        assert_eq!(report.warnings.len(), 1);
    }
}
