//! Deterministic, strictly bounded SillyTavern Slash Command lexer and pipe evaluator.
//! Supports the interactive card command subset (`/send`, `/sendas`, `/trigger`, `/setvar`,
//! `/getvar`, `/addvar`, `/echo`, `/hide`, `/unhide`, `/sys`, `/setinput`) with `|` pipes
//! and `{{pipe}}` substitution. Explicit non-goal: full STscript closures/control-flow VM.

use std::collections::BTreeMap;

use crate::{AppError, Result};

const MAX_PIPELINE_COMMANDS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommandKind {
    Send,
    SendAs,
    Trigger,
    SetVar,
    GetVar,
    AddVar,
    Echo,
    Hide,
    Unhide,
    Sys,
    SetInput,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSlashCommand {
    pub kind: SlashCommandKind,
    pub raw_name: String,
    pub named_args: BTreeMap<String, String>,
    pub positional: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedSlashSend {
    pub text: String,
    pub speaker: Option<String>,
    pub as_sys: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlashEvalOutcome {
    pub pipe_output: String,
    pub echoes: Vec<String>,
    pub set_input: Option<String>,
    pub queued_sends: Vec<QueuedSlashSend>,
    pub trigger_requested: bool,
    pub variables_mutated: bool,
    pub messages_mutated: bool,
    pub unsupported_commands: Vec<String>,
}

/// Pure host adapter trait implemented by the Theater runtime bridge so `slash_engine`
/// stays cleanly inside the `service` layer without depending on `runtime`.
pub trait SlashExecutionHost {
    fn get_var(&mut self, scope: &str, key: &str) -> Result<String>;
    fn set_var(&mut self, scope: &str, key: &str, value: &str) -> Result<()>;
    fn add_var(&mut self, scope: &str, key: &str, delta: &str) -> Result<String>;
    fn set_message_hidden(&mut self, target: &str, hidden: bool) -> Result<usize>;
}

/// Splits a slash pipeline on unquoted, unescaped `|` characters.
fn split_pipeline_segments(input: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut chars = input.chars().peekable();
    let mut in_quote: Option<char> = None;

    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if next == '|' || next == '"' || next == '\'' || next == '\\' {
                    current.push(chars.next().unwrap());
                    continue;
                }
            }
            current.push(ch);
            continue;
        }
        if let Some(q) = in_quote {
            if ch == q {
                in_quote = None;
            }
            current.push(ch);
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_quote = Some(ch);
                current.push(ch);
            }
            '|' => {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    segments.push(trimmed.to_string());
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    let tail = current.trim();
    if !tail.is_empty() {
        segments.push(tail.to_string());
    }
    segments
}

fn unquote_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        return trimmed[1..trimmed.len() - 1].to_string();
    }
    trimmed.to_string()
}

/// Parses leading `key=value` / `key="quoted value"` named args before the freeform positional tail.
fn parse_args_and_positional(rest: &str) -> (BTreeMap<String, String>, String) {
    let mut named = BTreeMap::new();
    let bytes = rest.as_bytes();
    let mut idx = 0;

    while idx < bytes.len() {
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= bytes.len() {
            break;
        }

        // Probe whether the next token is a valid `ident=value` named arg.
        let token_start = idx;
        let mut eq_pos = None;
        let mut scan = idx;
        while scan < bytes.len() && !bytes[scan].is_ascii_whitespace() {
            let b = bytes[scan];
            if b == b'=' {
                eq_pos = Some(scan);
                break;
            }
            if !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                break;
            }
            scan += 1;
        }

        let Some(eq) = eq_pos else {
            break;
        };
        if eq == token_start {
            break;
        }
        let key = rest[token_start..eq].to_ascii_lowercase();
        let val_start = eq + 1;
        if val_start >= bytes.len() {
            named.insert(key, String::new());
            idx = val_start;
            continue;
        }

        let val_end = if bytes[val_start] == b'"' || bytes[val_start] == b'\'' {
            let quote = bytes[val_start];
            let mut end = val_start + 1;
            while end < bytes.len() {
                if bytes[end] == b'\\' && end + 1 < bytes.len() {
                    end += 2;
                    continue;
                }
                if bytes[end] == quote {
                    end += 1;
                    break;
                }
                end += 1;
            }
            end
        } else {
            let mut end = val_start;
            while end < bytes.len() && !bytes[end].is_ascii_whitespace() {
                end += 1;
            }
            end
        };

        named.insert(key, unquote_value(&rest[val_start..val_end]));
        idx = val_end;
    }

    let positional = rest[idx..].trim().to_string();
    (named, positional)
}

pub fn parse_slash_pipeline(input: &str) -> Result<Vec<ParsedSlashCommand>> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let segments = split_pipeline_segments(trimmed);
    if segments.len() > MAX_PIPELINE_COMMANDS {
        return Err(AppError::Parse(format!(
            "Slash pipeline exceeds maximum bounded length ({MAX_PIPELINE_COMMANDS})"
        )));
    }

    let mut commands = Vec::with_capacity(segments.len());
    for seg in segments {
        if !seg.starts_with('/') {
            // Bare plain text in a pipeline behaves like `/send <text>`
            commands.push(ParsedSlashCommand {
                kind: SlashCommandKind::Send,
                raw_name: "send".into(),
                named_args: BTreeMap::new(),
                positional: seg,
            });
            continue;
        }

        let without_slash = &seg[1..];
        let mut split_idx = without_slash.len();
        for (i, ch) in without_slash.char_indices() {
            if ch.is_whitespace() {
                split_idx = i;
                break;
            }
        }
        let raw_name = without_slash[..split_idx].trim().to_ascii_lowercase();
        let rest = without_slash[split_idx..].trim();
        let (named_args, positional) = parse_args_and_positional(rest);

        let kind = match raw_name.as_str() {
            "send" => SlashCommandKind::Send,
            "sendas" => SlashCommandKind::SendAs,
            "trigger" | "gen" => SlashCommandKind::Trigger,
            "setvar" | "setglobalvar" => {
                let mut args = named_args;
                if raw_name == "setglobalvar" {
                    args.entry("scope".into()).or_insert_with(|| "global".into());
                }
                commands.push(ParsedSlashCommand {
                    kind: SlashCommandKind::SetVar,
                    raw_name,
                    named_args: args,
                    positional,
                });
                continue;
            }
            "getvar" | "getglobalvar" => {
                let mut args = named_args;
                if raw_name == "getglobalvar" {
                    args.entry("scope".into()).or_insert_with(|| "global".into());
                }
                commands.push(ParsedSlashCommand {
                    kind: SlashCommandKind::GetVar,
                    raw_name,
                    named_args: args,
                    positional,
                });
                continue;
            }
            "addvar" | "addglobalvar" => {
                let mut args = named_args;
                if raw_name == "addglobalvar" {
                    args.entry("scope".into()).or_insert_with(|| "global".into());
                }
                commands.push(ParsedSlashCommand {
                    kind: SlashCommandKind::AddVar,
                    raw_name,
                    named_args: args,
                    positional,
                });
                continue;
            }
            "echo" => SlashCommandKind::Echo,
            "hide" => SlashCommandKind::Hide,
            "unhide" => SlashCommandKind::Unhide,
            "sys" => SlashCommandKind::Sys,
            "setinput" => SlashCommandKind::SetInput,
            other => SlashCommandKind::Unknown(other.to_string()),
        };

        commands.push(ParsedSlashCommand {
            kind,
            raw_name,
            named_args,
            positional,
        });
    }

    Ok(commands)
}

fn expand_pipe(text: &str, pipe: &str) -> String {
    if text.contains("{{pipe}}") {
        text.replace("{{pipe}}", pipe)
    } else {
        text.to_string()
    }
}

pub fn evaluate_slash_pipeline(
    input: &str,
    host: &mut dyn SlashExecutionHost,
) -> Result<SlashEvalOutcome> {
    let commands = parse_slash_pipeline(input)?;
    let mut outcome = SlashEvalOutcome::default();
    let mut pipe = String::new();

    for cmd in commands {
        let scope = cmd
            .named_args
            .get("scope")
            .map(String::as_str)
            .unwrap_or("chat");
        let positional = expand_pipe(&cmd.positional, &pipe);

        match cmd.kind {
            SlashCommandKind::SetVar => {
                let key = cmd
                    .named_args
                    .get("key")
                    .or_else(|| cmd.named_args.get("name"))
                    .map(|s| expand_pipe(s, &pipe));
                let (var_key, var_val) = if let Some(k) = key {
                    let v = if !positional.is_empty() {
                        positional
                    } else {
                        pipe.clone()
                    };
                    (k, v)
                } else {
                    // Positional form: `/setvar key value`
                    let mut parts = positional.splitn(2, char::is_whitespace);
                    let k = parts.next().unwrap_or("").trim().to_string();
                    let v = parts
                        .next()
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|| pipe.clone());
                    (k, v)
                };
                if !var_key.is_empty() {
                    host.set_var(scope, &var_key, &var_val)?;
                    outcome.variables_mutated = true;
                    pipe = var_val;
                }
            }
            SlashCommandKind::GetVar => {
                let key = cmd
                    .named_args
                    .get("key")
                    .or_else(|| cmd.named_args.get("name"))
                    .map(|s| expand_pipe(s, &pipe))
                    .unwrap_or_else(|| positional.trim().to_string());
                if !key.is_empty() {
                    pipe = host.get_var(scope, &key)?;
                }
            }
            SlashCommandKind::AddVar => {
                let key = cmd
                    .named_args
                    .get("key")
                    .or_else(|| cmd.named_args.get("name"))
                    .map(|s| expand_pipe(s, &pipe));
                let (var_key, delta) = if let Some(k) = key {
                    let d = if !positional.is_empty() {
                        positional
                    } else {
                        pipe.clone()
                    };
                    (k, d)
                } else {
                    let mut parts = positional.splitn(2, char::is_whitespace);
                    let k = parts.next().unwrap_or("").trim().to_string();
                    let d = parts
                        .next()
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|| pipe.clone());
                    (k, d)
                };
                if !var_key.is_empty() {
                    pipe = host.add_var(scope, &var_key, &delta)?;
                    outcome.variables_mutated = true;
                }
            }
            SlashCommandKind::Echo => {
                let msg = if positional.is_empty() {
                    pipe.clone()
                } else {
                    positional
                };
                if !msg.is_empty() {
                    outcome.echoes.push(msg.clone());
                    pipe = msg;
                }
            }
            SlashCommandKind::Hide => {
                let target = if positional.is_empty() {
                    pipe.clone()
                } else {
                    positional
                };
                if host.set_message_hidden(&target, true)? > 0 {
                    outcome.messages_mutated = true;
                }
            }
            SlashCommandKind::Unhide => {
                let target = if positional.is_empty() {
                    pipe.clone()
                } else {
                    positional
                };
                if host.set_message_hidden(&target, false)? > 0 {
                    outcome.messages_mutated = true;
                }
            }
            SlashCommandKind::Send => {
                let text = if positional.is_empty() {
                    pipe.clone()
                } else {
                    positional
                };
                if !text.trim().is_empty() {
                    outcome.queued_sends.push(QueuedSlashSend {
                        text: text.clone(),
                        speaker: None,
                        as_sys: false,
                    });
                    pipe = text;
                }
            }
            SlashCommandKind::SendAs => {
                let speaker = cmd
                    .named_args
                    .get("name")
                    .map(|s| expand_pipe(s, &pipe))
                    .filter(|s| !s.is_empty());
                let text = if positional.is_empty() {
                    pipe.clone()
                } else {
                    positional
                };
                if !text.trim().is_empty() {
                    outcome.queued_sends.push(QueuedSlashSend {
                        text: text.clone(),
                        speaker,
                        as_sys: false,
                    });
                    pipe = text;
                }
            }
            SlashCommandKind::Sys => {
                let text = if positional.is_empty() {
                    pipe.clone()
                } else {
                    positional
                };
                if !text.trim().is_empty() {
                    outcome.queued_sends.push(QueuedSlashSend {
                        text: text.clone(),
                        speaker: Some("System".into()),
                        as_sys: true,
                    });
                    pipe = text;
                }
            }
            SlashCommandKind::Trigger => {
                outcome.trigger_requested = true;
            }
            SlashCommandKind::SetInput => {
                let text = if positional.is_empty() {
                    pipe.clone()
                } else {
                    positional
                };
                outcome.set_input = Some(text.clone());
                pipe = text;
            }
            SlashCommandKind::Unknown(name) => {
                outcome.unsupported_commands.push(name);
            }
        }
    }

    outcome.pipe_output = pipe;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MockHost {
        vars: BTreeMap<String, String>,
        hidden_targets: Vec<(String, bool)>,
    }

    impl SlashExecutionHost for MockHost {
        fn get_var(&mut self, scope: &str, key: &str) -> Result<String> {
            Ok(self
                .vars
                .get(&format!("{scope}:{key}"))
                .cloned()
                .unwrap_or_default())
        }

        fn set_var(&mut self, scope: &str, key: &str, value: &str) -> Result<()> {
            self.vars.insert(format!("{scope}:{key}"), value.to_string());
            Ok(())
        }

        fn add_var(&mut self, scope: &str, key: &str, delta: &str) -> Result<String> {
            let cur = self.get_var(scope, key)?;
            let next = match (cur.trim().parse::<f64>(), delta.trim().parse::<f64>()) {
                (Ok(a), Ok(b)) => {
                    let sum = a + b;
                    if sum.fract() == 0.0 {
                        format!("{}", sum as i64)
                    } else {
                        sum.to_string()
                    }
                }
                _ => format!("{cur}{delta}"),
            };
            self.set_var(scope, key, &next)?;
            Ok(next)
        }

        fn set_message_hidden(&mut self, target: &str, hidden: bool) -> Result<usize> {
            self.hidden_targets.push((target.to_string(), hidden));
            Ok(1)
        }
    }

    #[test]
    fn parses_quoted_pipes_and_named_arguments_deterministically() {
        let cmds = parse_slash_pipeline(
            r#"/setvar key=gold 50 | /sendas name="伊蕾娜" 携带 {{pipe}} 枚金币 \| 继续前进 | /trigger"#,
        )
        .unwrap();
        assert_eq!(cmds.len(), 3);
        assert_eq!(cmds[0].kind, SlashCommandKind::SetVar);
        assert_eq!(cmds[0].named_args.get("key").map(String::as_str), Some("gold"));
        assert_eq!(cmds[0].positional, "50");

        assert_eq!(cmds[1].kind, SlashCommandKind::SendAs);
        assert_eq!(
            cmds[1].named_args.get("name").map(String::as_str),
            Some("伊蕾娜")
        );
        assert_eq!(cmds[1].positional, "携带 {{pipe}} 枚金币 | 继续前进");

        assert_eq!(cmds[2].kind, SlashCommandKind::Trigger);
    }

    #[test]
    fn evaluates_full_var_hide_echo_send_trigger_pipeline() {
        let mut host = MockHost::default();
        let outcome = evaluate_slash_pipeline(
            r#"/setvar key=hp 80 | /addvar key=hp 15 | /getvar hp | /echo 当前生命={{pipe}} | /hide 0-1 | /send 推开酒馆木门（生命 {{pipe}}） | /trigger"#,
            &mut host,
        )
        .unwrap();

        assert_eq!(host.vars.get("chat:hp").map(String::as_str), Some("95"));
        assert_eq!(outcome.echoes, vec!["当前生命=95"]);
        assert_eq!(host.hidden_targets, vec![("0-1".into(), true)]);
        assert_eq!(outcome.queued_sends.len(), 1);
        assert_eq!(outcome.queued_sends[0].text, "推开酒馆木门（生命 当前生命=95）");
        assert!(outcome.trigger_requested);
        assert!(outcome.variables_mutated);
        assert!(outcome.messages_mutated);
    }

    #[test]
    fn supports_global_var_shortcuts_and_records_unknown_commands() {
        let mut host = MockHost::default();
        let outcome = evaluate_slash_pipeline(
            r#"/setglobalvar chapter 3 | /getglobalvar chapter | /unknowncmd foo"#,
            &mut host,
        )
        .unwrap();

        assert_eq!(host.vars.get("global:chapter").map(String::as_str), Some("3"));
        assert_eq!(outcome.pipe_output, "3");
        assert_eq!(outcome.unsupported_commands, vec!["unknowncmd"]);
    }
}
