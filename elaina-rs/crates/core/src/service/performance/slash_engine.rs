//! Deterministic, strictly bounded SillyTavern Slash Command lexer and pipe evaluator.
//! Supports the interactive card command subset (`/send`, `/sendas`, `/trigger`, `/setvar`,
//! `/getvar`, `/addvar`, `/echo`, `/hide`, `/unhide`, `/sys`, `/setinput`, `/roll`, `/ruby`,
//! `/profile`, `/qr`, `/bgm`, `/music`, `/inject`, `/flushinject`, `/del`, `/cut`)
//! with `|` pipes and `{{pipe}}` substitution. Explicit non-goal: full STscript closures/control-flow VM.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{AppError, Result};

const MAX_PIPELINE_COMMANDS: usize = 32;
const MAX_ROLL_DICE: usize = 100;
const MIN_ROLL_SIDES: u32 = 2;
const MAX_ROLL_SIDES: u32 = 10_000;
const MAX_ROLL_MODIFIER: i64 = 100_000;
pub const MAX_INJECTION_CONTENT_CHARS: usize = 4_096;
pub const MAX_INJECTION_DEPTH: u32 = 64;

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
    Roll { expr: String },
    Ruby,
    Profile,
    Qr,
    Bgm,
    Inject,
    FlushInject,
    Del,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashBgmDirective {
    pub command: String,
    pub action: String,
    pub url: Option<String>,
    pub mood: Option<String>,
    pub volume: Option<String>,
    pub loop_enabled: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashPromptInjection {
    pub id: String,
    pub content: String,
    pub position: String,
    pub depth: u32,
    pub role: String,
    pub ephemeral: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RubyAction {
    Read,
    Write,
    Run,
    Reload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RubyCommandRequest {
    pub action: RubyAction,
    pub key: Option<String>,
    pub data: Option<String>,
    pub tasks: Vec<String>,
    pub comment: Option<String>,
    pub book: Option<String>,
    pub json: bool,
    pub all: bool,
    pub raw: bool,
    pub is_rpc: bool,
    pub constant: Option<bool>,
    pub disable: Option<bool>,
    pub order: Option<i32>,
    pub position: Option<u32>,
    pub depth: Option<u32>,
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
    /// Optional `@D0` ephemeral context hints produced by interactive commands (e.g. `/roll`).
    pub d0_injections: Vec<String>,
    /// Deferred async `/ruby ... run` invocations to execute after the synchronous pipeline.
    pub ruby_runs: Vec<RubyCommandRequest>,
    /// Structured BGM / music directives parsed from `/bgm` or `/music` commands.
    pub bgm_directives: Vec<SlashBgmDirective>,
}

/// Pure host adapter trait implemented by the Theater runtime bridge so `slash_engine`
/// stays cleanly inside the `service` layer without depending on `runtime`.
pub trait SlashExecutionHost {
    fn get_var(&mut self, scope: &str, key: &str) -> Result<String>;
    fn set_var(&mut self, scope: &str, key: &str, value: &str) -> Result<()>;
    fn add_var(&mut self, scope: &str, key: &str, delta: &str) -> Result<String>;
    fn set_message_hidden(&mut self, target: &str, hidden: bool) -> Result<usize>;
    fn exec_ruby(&mut self, _req: &RubyCommandRequest) -> Result<Option<String>> {
        Ok(None)
    }
    fn get_active_profile(&mut self) -> Result<String> {
        Ok("default".to_string())
    }
    fn upsert_prompt_injection(&mut self, _entry: &SlashPromptInjection) -> Result<usize> {
        Ok(1)
    }
    fn flush_prompt_injections(&mut self, _id: Option<&str>) -> Result<usize> {
        Ok(0)
    }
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
            "roll" => {
                let expr = if positional.trim().is_empty() {
                    "1d20".to_string()
                } else {
                    positional.trim().to_string()
                };
                SlashCommandKind::Roll { expr }
            }
            "ruby" => SlashCommandKind::Ruby,
            "profile" => SlashCommandKind::Profile,
            "qr" => SlashCommandKind::Qr,
            "bgm" | "music" => SlashCommandKind::Bgm,
            "inject" => SlashCommandKind::Inject,
            "flushinject" | "flushinjects" => SlashCommandKind::FlushInject,
            "del" | "cut" => SlashCommandKind::Del,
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

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn percent_decode_utf8(raw: &str) -> String {
    let bytes = raw.as_bytes();
    if !bytes.contains(&b'%') {
        return raw.to_string();
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_string())
}

/// Decodes a RUBY `key64` value which may be URL-percent-encoded UTF-8 (`encodeURIComponent`)
/// or standard/URL-safe Base64 UTF-8, while preserving plain ASCII keys without false positives.
pub fn decode_ruby_key64(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains('%') {
        let decoded = percent_decode_utf8(trimmed);
        if decoded != trimmed {
            return decoded;
        }
    }
    if !trimmed.is_ascii() {
        return trimmed.to_string();
    }
    let has_padding = trimmed.ends_with('=');
    let looks_b64 = trimmed.len() >= 4
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'-' | b'_' | b'='));
    if looks_b64 {
        use base64::Engine;
        let candidate = base64::engine::general_purpose::STANDARD
            .decode(trimmed)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed))
            .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(trimmed))
            .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(trimmed));
        if let Ok(bytes) = candidate {
            if let Ok(text) = String::from_utf8(bytes) {
                let printable = !text.is_empty()
                    && text
                        .chars()
                        .all(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'));
                if printable && (has_padding || !text.is_ascii()) {
                    return text;
                }
            }
        }
    }
    trimmed.to_string()
}

fn parse_bool_flag(raw: Option<&str>) -> Option<bool> {
    let val = raw?.trim();
    if val.eq_ignore_ascii_case("true") || val == "1" || val.eq_ignore_ascii_case("yes") {
        Some(true)
    } else if val.eq_ignore_ascii_case("false") || val == "0" || val.eq_ignore_ascii_case("no") {
        Some(false)
    } else {
        None
    }
}

fn parse_ruby_task_list(raw: &str) -> Vec<String> {
    raw.split([',', '，'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Parses a `/ruby` command invocation across standard named-arg syntax
/// (`/ruby key=... [data=...] [task=...] [all=true] [json=true] read|write|run|reload`),
/// positional YAML write shorthand (`/ruby key=... <raw_yaml>`), and
/// `RPC~read~key64=...` / `RPC~write~key64=...~data=...` envelopes.
pub fn parse_ruby_command(
    named_args: &BTreeMap<String, String>,
    positional: &str,
    pipe: &str,
) -> RubyCommandRequest {
    let mut args: BTreeMap<String, String> = named_args
        .iter()
        .map(|(k, v)| (k.clone(), expand_pipe(v, pipe)))
        .collect();
    let expanded_pos = expand_pipe(positional, pipe);
    let trimmed_pos = expanded_pos.trim();
    let unquoted_pos = unquote_value(trimmed_pos);

    // 1. Detect `RPC~<action>~k=v~...` payload (quoted or unquoted).
    if unquoted_pos
        .as_bytes()
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"rpc~"))
    {
        let mut parts = unquoted_pos.split('~');
        let _prefix = parts.next();
        let rpc_action = parts.next().unwrap_or("read").trim().to_ascii_lowercase();
        let mut rpc_key: Option<String> = None;
        let mut rpc_data: Option<String> = None;
        let mut rpc_comment: Option<String> = None;
        let mut rpc_task: Option<String> = None;

        for seg in parts {
            if let Some((rk, rv)) = seg.split_once('=') {
                let lk = rk.trim().to_ascii_lowercase();
                match lk.as_str() {
                    "key64" => rpc_key = Some(decode_ruby_key64(rv)),
                    "key" => rpc_key = Some(percent_decode_utf8(rv)),
                    "data" => rpc_data = Some(percent_decode_utf8(rv)),
                    "comment" | "name" => rpc_comment = Some(percent_decode_utf8(rv)),
                    "task" | "tasks" => rpc_task = Some(percent_decode_utf8(rv)),
                    _ => {
                        args.insert(lk, percent_decode_utf8(rv));
                    }
                }
            }
        }

        let action = match rpc_action.as_str() {
            "write" | "set" | "save" => RubyAction::Write,
            "run" | "analyze" => RubyAction::Run,
            "reload" | "sync" => RubyAction::Reload,
            _ => RubyAction::Read,
        };
        let key = rpc_key
            .or_else(|| args.get("key64").map(|v| decode_ruby_key64(v)))
            .or_else(|| args.get("key").cloned())
            .filter(|s| !s.trim().is_empty());
        let tasks = rpc_task
            .or_else(|| args.get("task").cloned())
            .map(|t| parse_ruby_task_list(&t))
            .unwrap_or_default();

        return RubyCommandRequest {
            action,
            key,
            data: rpc_data,
            tasks,
            comment: rpc_comment.filter(|s| !s.trim().is_empty()),
            book: args.get("book").cloned().filter(|s| !s.trim().is_empty()),
            json: parse_bool_flag(args.get("json").map(String::as_str)).unwrap_or(true),
            all: parse_bool_flag(args.get("all").map(String::as_str)).unwrap_or(false),
            raw: parse_bool_flag(args.get("raw").map(String::as_str)).unwrap_or(false),
            is_rpc: true,
            constant: parse_bool_flag(args.get("constant").map(String::as_str)),
            disable: parse_bool_flag(args.get("disable").map(String::as_str)),
            order: args.get("order").and_then(|v| v.trim().parse::<i32>().ok()),
            position: args
                .get("position")
                .and_then(|v| v.trim().parse::<u32>().ok()),
            depth: args.get("depth").and_then(|v| v.trim().parse::<u32>().ok()),
        };
    }

    // 2. Standard `/ruby key=... [data=...] [task=...] [all=true] [json=true] read|write|run|reload`
    //    and shorthand `/ruby key=... <raw_yaml>`.
    let key = args
        .get("key64")
        .map(|v| decode_ruby_key64(v))
        .or_else(|| args.get("key").cloned())
        .filter(|s| !s.trim().is_empty());
    let named_data = args.get("data").map(|v| percent_decode_utf8(v));
    let named_tasks = args
        .get("task")
        .or_else(|| args.get("tasks"))
        .map(|t| parse_ruby_task_list(t))
        .unwrap_or_default();

    let lower_pos = trimmed_pos.to_ascii_lowercase();
    let (action, data, tasks) = if lower_pos == "read" || lower_pos == "get" {
        (RubyAction::Read, named_data, named_tasks)
    } else if lower_pos == "write" || lower_pos == "set" || lower_pos == "save" {
        let body = named_data.or_else(|| {
            if !pipe.is_empty() {
                Some(pipe.to_string())
            } else {
                Some(String::new())
            }
        });
        (RubyAction::Write, body, named_tasks)
    } else if lower_pos == "run" || lower_pos == "analyze" {
        (RubyAction::Run, named_data, named_tasks)
    } else if lower_pos == "reload" || lower_pos == "sync" {
        (RubyAction::Reload, named_data, named_tasks)
    } else if let Some(rest_run) = trimmed_pos
        .strip_prefix("run ")
        .or_else(|| trimmed_pos.strip_prefix("RUN "))
    {
        let extra_tasks = if named_tasks.is_empty() {
            parse_ruby_task_list(&unquote_value(rest_run.trim()))
        } else {
            named_tasks
        };
        (RubyAction::Run, named_data, extra_tasks)
    } else if !trimmed_pos.is_empty() && key.is_some() && named_tasks.is_empty() {
        // Shorthand raw YAML / text write: `/ruby key="海棠_改造状态" <raw_yaml>`
        (RubyAction::Write, Some(expanded_pos.clone()), Vec::new())
    } else if named_data.is_some() && key.is_some() {
        (RubyAction::Write, named_data, named_tasks)
    } else if !named_tasks.is_empty() {
        (RubyAction::Run, named_data, named_tasks)
    } else {
        (RubyAction::Read, named_data, named_tasks)
    };

    RubyCommandRequest {
        action,
        key,
        data,
        tasks,
        comment: args
            .get("comment")
            .or_else(|| args.get("name"))
            .cloned()
            .filter(|s| !s.trim().is_empty()),
        book: args.get("book").cloned().filter(|s| !s.trim().is_empty()),
        json: parse_bool_flag(args.get("json").map(String::as_str)).unwrap_or(false),
        all: parse_bool_flag(args.get("all").map(String::as_str)).unwrap_or(false),
        raw: parse_bool_flag(args.get("raw").map(String::as_str)).unwrap_or(false),
        is_rpc: false,
        constant: parse_bool_flag(args.get("constant").map(String::as_str)),
        disable: parse_bool_flag(args.get("disable").map(String::as_str)),
        order: args.get("order").and_then(|v| v.trim().parse::<i32>().ok()),
        position: args
            .get("position")
            .and_then(|v| v.trim().parse::<u32>().ok()),
        depth: args.get("depth").and_then(|v| v.trim().parse::<u32>().ok()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedDiceRoll {
    count: usize,
    sides: u32,
    modifier: i64,
    label: Option<String>,
}

fn parse_dice_expression(raw: &str) -> Result<ParsedDiceRoll> {
    static DICE_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let trimmed = raw.trim();
    let effective = if trimmed.is_empty() { "1d20" } else { trimmed };
    let re = DICE_RE.get_or_init(|| {
        regex::Regex::new(r"^\s*(\d*)[dD](\d+)(?:\s*([+-])\s*(\d+))?(?:\s+(.+))?\s*$")
            .expect("valid dice regex")
    });
    let caps = re.captures(effective).ok_or_else(|| {
        AppError::Parse(format!(
            "无效的掷骰表达式「{effective}」，请使用如 1d20+3、2d6-1 或 d100 格式。"
        ))
    })?;
    let count: usize = match caps.get(1).map(|m| m.as_str()).unwrap_or("") {
        "" => 1,
        s => s.parse::<usize>().map_err(|_| {
            AppError::Parse(format!("掷骰数量超出范围（需为 1..={MAX_ROLL_DICE}）：{effective}"))
        })?,
    };
    if count == 0 || count > MAX_ROLL_DICE {
        return Err(AppError::Parse(format!(
            "掷骰数量需在 1..={MAX_ROLL_DICE} 之间，收到 {count}。"
        )));
    }
    let sides: u32 = caps
        .get(2)
        .map(|m| m.as_str())
        .unwrap_or("")
        .parse::<u32>()
        .map_err(|_| {
            AppError::Parse(format!(
                "骰子面数超出范围（需为 {MIN_ROLL_SIDES}..={MAX_ROLL_SIDES}）：{effective}"
            ))
        })?;
    if !(MIN_ROLL_SIDES..=MAX_ROLL_SIDES).contains(&sides) {
        return Err(AppError::Parse(format!(
            "骰子面数需在 {MIN_ROLL_SIDES}..={MAX_ROLL_SIDES} 之间，收到 d{sides}。"
        )));
    }
    let modifier: i64 = if let (Some(sign), Some(num)) = (caps.get(3), caps.get(4)) {
        let mag = num.as_str().parse::<i64>().map_err(|_| {
            AppError::Parse(format!("掷骰修正值超出范围：{effective}"))
        })?;
        if mag > MAX_ROLL_MODIFIER {
            return Err(AppError::Parse(format!(
                "掷骰修正值绝对值不能超过 {MAX_ROLL_MODIFIER}。"
            )));
        }
        if sign.as_str() == "-" {
            -mag
        } else {
            mag
        }
    } else {
        0
    };
    let label = caps
        .get(5)
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty());

    Ok(ParsedDiceRoll {
        count,
        sides,
        modifier,
        label,
    })
}

fn next_random_u64(sys_rng: &SystemRandom) -> u64 {
    static FALLBACK_COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let mut buf = [0u8; 8];
    if sys_rng.fill(&mut buf).is_ok() {
        return u64::from_le_bytes(buf);
    }
    // Non-deterministic fallback using wall-clock nanos + monotonic atomic counter + SplitMix64.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = FALLBACK_COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut z = nanos ^ seq;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn roll_unbiased_die(sys_rng: &SystemRandom, sides: u32) -> u32 {
    let bound = u64::from(sides);
    let limit = u64::MAX - (u64::MAX % bound);
    loop {
        let sample = next_random_u64(sys_rng);
        if sample < limit {
            return (sample % bound) as u32 + 1;
        }
    }
}

fn execute_dice_roll(raw_expr: &str) -> Result<(String, String, i64)> {
    let parsed = parse_dice_expression(raw_expr)?;
    let sys_rng = SystemRandom::new();
    let mut rolls = Vec::with_capacity(parsed.count);
    let mut sum_rolls: i64 = 0;
    for _ in 0..parsed.count {
        let val = roll_unbiased_die(&sys_rng, parsed.sides);
        sum_rolls += i64::from(val);
        rolls.push(val);
    }
    let total = sum_rolls + parsed.modifier;

    let canonical_expr = if parsed.modifier > 0 {
        format!("{}d{}+{}", parsed.count, parsed.sides, parsed.modifier)
    } else if parsed.modifier < 0 {
        format!("{}d{}{}", parsed.count, parsed.sides, parsed.modifier)
    } else {
        format!("{}d{}", parsed.count, parsed.sides)
    };
    let label_part = parsed
        .label
        .as_deref()
        .map(|l| format!("（{l}）"))
        .unwrap_or_default();
    let rolls_text = rolls
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let mod_part = if parsed.modifier > 0 {
        format!(" + {}", parsed.modifier)
    } else if parsed.modifier < 0 {
        format!(" - {}", -parsed.modifier)
    } else {
        String::new()
    };

    let echo = format!("🎲 掷骰 {canonical_expr}{label_part} = [{rolls_text}]{mod_part} = {total}");
    let d0_hint = format!(
        "[掷骰检定 @D0] {canonical_expr}{label_part} → [{rolls_text}]{mod_part} = {total}（请将本次公开掷骰结果自然纳入本幕剧情判定）"
    );
    Ok((echo, d0_hint, total))
}

fn looks_like_audio_url(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with('/')
        || lower.starts_with("./")
        || lower.starts_with("data:audio/")
        || lower.ends_with(".mp3")
        || lower.ends_with(".ogg")
        || lower.ends_with(".wav")
        || lower.ends_with(".m4a")
        || lower.ends_with(".flac")
        || lower.ends_with(".webm")
}

fn parse_bgm_directive(
    raw_name: &str,
    named_args: &BTreeMap<String, String>,
    positional: &str,
    pipe: &str,
) -> SlashBgmDirective {
    let mut action = named_args
        .get("action")
        .or_else(|| named_args.get("mode"))
        .map(|v| expand_pipe(v, pipe).trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let mut url = named_args
        .get("url")
        .or_else(|| named_args.get("src"))
        .or_else(|| named_args.get("track"))
        .map(|v| expand_pipe(v, pipe).trim().to_string())
        .filter(|s| !s.is_empty());
    let mut mood = named_args
        .get("mood")
        .or_else(|| named_args.get("tag"))
        .or_else(|| named_args.get("theme"))
        .map(|v| expand_pipe(v, pipe).trim().to_string())
        .filter(|s| !s.is_empty());
    let mut volume = named_args
        .get("volume")
        .or_else(|| named_args.get("vol"))
        .map(|v| expand_pipe(v, pipe).trim().to_string())
        .filter(|s| !s.is_empty());
    let loop_enabled = parse_bool_flag(named_args.get("loop").map(String::as_str));

    let pos = unquote_value(positional).trim().to_string();
    if !pos.is_empty() {
        let mut parts = pos.splitn(2, char::is_whitespace);
        let first = parts.next().unwrap_or("").trim();
        let rest = parts.next().map(|s| unquote_value(s).trim().to_string()).unwrap_or_default();
        match first.to_ascii_lowercase().as_str() {
            "stop" | "off" | "clear" | "none" => {
                action = Some("stop".to_string());
            }
            "pause" => {
                action = Some("pause".to_string());
            }
            "resume" | "unpause" => {
                action = Some("resume".to_string());
            }
            "mute" => {
                action = Some("stop".to_string());
                volume.get_or_insert_with(|| "0".to_string());
            }
            "status" | "get" => {
                action = Some("status".to_string());
            }
            "play" => {
                action = Some("play".to_string());
                if !rest.is_empty() {
                    if looks_like_audio_url(&rest) {
                        url = Some(rest);
                    } else {
                        mood = Some(rest);
                    }
                }
            }
            _ => {
                if action.is_none() {
                    action = Some("play".to_string());
                }
                if looks_like_audio_url(&pos) {
                    url.get_or_insert(pos);
                } else {
                    mood.get_or_insert(pos);
                }
            }
        }
    }

    let resolved_action = action.unwrap_or_else(|| {
        if url.is_some() || mood.is_some() {
            "play".to_string()
        } else {
            "status".to_string()
        }
    });

    SlashBgmDirective {
        command: raw_name.to_string(),
        action: resolved_action,
        url,
        mood,
        volume,
        loop_enabled,
    }
}

fn normalize_inject_position(raw: Option<&str>) -> String {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "before" | "before_prompt" => "before".to_string(),
        "after" | "after_prompt" => "after".to_string(),
        "none" => "none".to_string(),
        _ => "chat".to_string(),
    }
}

fn normalize_inject_role(raw: Option<&str>) -> String {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "user" => "user".to_string(),
        "assistant" | "char" | "model" => "assistant".to_string(),
        _ => "system".to_string(),
    }
}

fn clip_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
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
            SlashCommandKind::Roll { expr } => {
                let expanded_expr = expand_pipe(&expr, &pipe);
                let effective_expr = if cmd.positional.trim().is_empty()
                    && (pipe.contains('d') || pipe.contains('D'))
                    && parse_dice_expression(&pipe).is_ok()
                {
                    pipe.trim().to_string()
                } else {
                    expanded_expr
                };
                let (echo, d0_hint, total) = execute_dice_roll(&effective_expr)?;
                outcome.echoes.push(echo);
                outcome.d0_injections.push(d0_hint);
                pipe = total.to_string();
            }
            SlashCommandKind::Ruby => {
                let req = parse_ruby_command(&cmd.named_args, &cmd.positional, &pipe);
                if req.action == RubyAction::Run {
                    outcome.ruby_runs.push(req);
                } else if let Some(out) = host.exec_ruby(&req)? {
                    if matches!(req.action, RubyAction::Write | RubyAction::Reload) {
                        outcome.variables_mutated = true;
                    }
                    pipe = out;
                }
            }
            SlashCommandKind::Profile => {
                let active = host.get_active_profile()?;
                let requested = cmd
                    .named_args
                    .get("profile")
                    .or_else(|| cmd.named_args.get("name"))
                    .map(|s| expand_pipe(s, &pipe))
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        let t = unquote_value(&positional);
                        (!t.trim().is_empty()).then_some(t)
                    });
                if let Some(req_name) = requested {
                    if !req_name.trim().eq_ignore_ascii_case(active.trim()) {
                        outcome.echoes.push(format!(
                            "当前连接配置为「{active}」；已收到切换至「{}」请求（请在模型配置面板切换）",
                            req_name.trim()
                        ));
                    }
                }
                pipe = active;
            }
            SlashCommandKind::Qr => {
                let text = cmd
                    .named_args
                    .get("text")
                    .or_else(|| cmd.named_args.get("message"))
                    .or_else(|| cmd.named_args.get("label"))
                    .map(|s| expand_pipe(s, &pipe))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        let t = unquote_value(&positional);
                        if t.trim().is_empty() {
                            pipe.clone()
                        } else {
                            t
                        }
                    });
                let send_now = parse_bool_flag(
                    cmd.named_args
                        .get("send")
                        .or_else(|| cmd.named_args.get("autosend"))
                        .or_else(|| cmd.named_args.get("execute"))
                        .map(String::as_str),
                )
                .unwrap_or(false);
                if !text.trim().is_empty() {
                    if send_now {
                        outcome.queued_sends.push(QueuedSlashSend {
                            text: text.clone(),
                            speaker: None,
                            as_sys: false,
                        });
                    } else {
                        outcome.set_input = Some(text.clone());
                    }
                    pipe = text;
                } else if let Some(set_name) = cmd
                    .named_args
                    .get("set")
                    .map(|s| expand_pipe(s, &pipe))
                    .filter(|s| !s.trim().is_empty())
                {
                    outcome
                        .echoes
                        .push(format!("已定位快捷回复组「{}」", set_name.trim()));
                    pipe = set_name;
                } else {
                    outcome
                        .echoes
                        .push("快捷回复（/qr）未指定触发内容，已忽略".to_string());
                    pipe.clear();
                }
            }
            SlashCommandKind::Bgm => {
                let directive =
                    parse_bgm_directive(&cmd.raw_name, &cmd.named_args, &positional, &pipe);
                pipe = json!({
                    "ok": true,
                    "command": directive.command,
                    "action": directive.action,
                    "url": directive.url,
                    "mood": directive.mood,
                    "volume": directive.volume,
                    "loop": directive.loop_enabled,
                })
                .to_string();
                outcome.bgm_directives.push(directive);
            }
            SlashCommandKind::Inject => {
                let explicit_id = cmd
                    .named_args
                    .get("id")
                    .map(|s| expand_pipe(s, &pipe).trim().to_string())
                    .filter(|s| !s.is_empty());
                let raw_content = if !positional.trim().is_empty() {
                    positional
                } else {
                    pipe.clone()
                };
                let content = clip_chars(raw_content.trim(), MAX_INJECTION_CONTENT_CHARS);
                if content.is_empty() {
                    if let Some(id) = explicit_id {
                        let removed = host.flush_prompt_injections(Some(&id))?;
                        pipe = json!({
                            "ok": true,
                            "action": "remove",
                            "id": id,
                            "removed": removed,
                        })
                        .to_string();
                    } else {
                        pipe = json!({
                            "ok": true,
                            "action": "noop",
                            "reason": "empty_content",
                        })
                        .to_string();
                    }
                } else {
                    let id = explicit_id.unwrap_or_else(|| "default".to_string());
                    let position = normalize_inject_position(
                        cmd.named_args.get("position").map(String::as_str),
                    );
                    let depth = cmd
                        .named_args
                        .get("depth")
                        .and_then(|v| v.trim().parse::<u32>().ok())
                        .unwrap_or(4)
                        .min(MAX_INJECTION_DEPTH);
                    let role = normalize_inject_role(
                        cmd.named_args.get("role").map(String::as_str),
                    );
                    let ephemeral = parse_bool_flag(
                        cmd.named_args.get("ephemeral").map(String::as_str),
                    )
                    .unwrap_or(false);
                    let entry = SlashPromptInjection {
                        id: id.clone(),
                        content,
                        position: position.clone(),
                        depth,
                        role: role.clone(),
                        ephemeral,
                    };
                    let active_count = host.upsert_prompt_injection(&entry)?;
                    pipe = json!({
                        "ok": true,
                        "action": "inject",
                        "id": id,
                        "position": position,
                        "depth": depth,
                        "role": role,
                        "ephemeral": ephemeral,
                        "activeCount": active_count,
                    })
                    .to_string();
                }
            }
            SlashCommandKind::FlushInject => {
                let target_id = cmd
                    .named_args
                    .get("id")
                    .map(|s| expand_pipe(s, &pipe).trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        let t = unquote_value(&positional);
                        (!t.trim().is_empty()).then_some(t.trim().to_string())
                    });
                let removed = host.flush_prompt_injections(target_id.as_deref())?;
                pipe = json!({
                    "ok": true,
                    "action": "flushinject",
                    "id": target_id,
                    "removed": removed,
                })
                .to_string();
            }
            SlashCommandKind::Del => {
                let target = cmd
                    .named_args
                    .get("range")
                    .or_else(|| cmd.named_args.get("count"))
                    .map(|s| expand_pipe(s, &pipe).trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        let t = unquote_value(&positional);
                        (!t.trim().is_empty()).then_some(t.trim().to_string())
                    })
                    .unwrap_or_else(|| "1".to_string());
                let quiet = parse_bool_flag(cmd.named_args.get("quiet").map(String::as_str))
                    .unwrap_or(false);
                if !quiet {
                    outcome.echoes.push(format!(
                        "已安全拦截 /{}（目标 {}），未修改对话历史",
                        cmd.raw_name, target
                    ));
                }
                pipe = json!({
                    "ok": true,
                    "command": cmd.raw_name,
                    "noop": true,
                    "target": target,
                    "deleted": 0,
                })
                .to_string();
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
        active_profile: Option<String>,
        injections: Vec<SlashPromptInjection>,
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

        fn get_active_profile(&mut self) -> Result<String> {
            Ok(self
                .active_profile
                .clone()
                .unwrap_or_else(|| "deepseek-v4.1-flash".to_string()))
        }

        fn upsert_prompt_injection(&mut self, entry: &SlashPromptInjection) -> Result<usize> {
            if let Some(existing) = self.injections.iter_mut().find(|e| e.id == entry.id) {
                *existing = entry.clone();
            } else {
                self.injections.push(entry.clone());
            }
            Ok(self.injections.len())
        }

        fn flush_prompt_injections(&mut self, id: Option<&str>) -> Result<usize> {
            let before = self.injections.len();
            if let Some(target) = id {
                self.injections.retain(|e| e.id != target);
            } else {
                self.injections.clear();
            }
            Ok(before - self.injections.len())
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

    #[test]
    fn parses_and_evaluates_interactive_roll_commands_with_bounds_and_d0_hint() {
        let cmds = parse_slash_pipeline("/roll 1d20+3 | /roll 2d6-1 | /roll d100 | /roll").unwrap();
        assert_eq!(
            cmds[0].kind,
            SlashCommandKind::Roll {
                expr: "1d20+3".into()
            }
        );
        assert_eq!(
            cmds[1].kind,
            SlashCommandKind::Roll {
                expr: "2d6-1".into()
            }
        );
        assert_eq!(
            cmds[2].kind,
            SlashCommandKind::Roll {
                expr: "d100".into()
            }
        );
        assert_eq!(
            cmds[3].kind,
            SlashCommandKind::Roll {
                expr: "1d20".into()
            }
        );

        let mut host = MockHost::default();
        let out = evaluate_slash_pipeline(
            "/roll 2d6-1 潜行检定 | /setvar key=stealth_roll {{pipe}}",
            &mut host,
        )
        .unwrap();
        assert_eq!(out.echoes.len(), 1);
        assert!(out.echoes[0].contains("2d6-1（潜行检定）"));
        assert_eq!(out.d0_injections.len(), 1);
        assert!(out.d0_injections[0].contains("@D0"));
        assert!(out.d0_injections[0].contains("2d6-1（潜行检定）"));
        let total: i64 = out.pipe_output.parse().expect("numeric pipe total");
        assert!((1..=11).contains(&total), "2d6-1 must be in 1..=11, got {total}");
        assert_eq!(
            host.vars.get("chat:stealth_roll").map(String::as_str),
            Some(out.pipe_output.as_str())
        );

        // Default `/roll` uses 1d20 (1..=20)
        let default_out = evaluate_slash_pipeline("/roll", &mut host).unwrap();
        let d20: i64 = default_out.pipe_output.parse().unwrap();
        assert!((1..=20).contains(&d20));
        assert!(default_out.echoes[0].contains("1d20"));

        // Non-determinism check: 16 rolls of 1d10000 should not all be identical
        let mut distinct = std::collections::HashSet::new();
        for _ in 0..16 {
            let r = evaluate_slash_pipeline("/roll d10000", &mut host).unwrap();
            let v: i64 = r.pipe_output.parse().unwrap();
            assert!((1..=10_000).contains(&v));
            distinct.insert(v);
        }
        assert!(distinct.len() > 1, "interactive /roll must be non-deterministic");

        // Bounds enforcement
        assert!(evaluate_slash_pipeline("/roll 0d20", &mut host).is_err());
        assert!(evaluate_slash_pipeline("/roll 101d6", &mut host).is_err());
        assert!(evaluate_slash_pipeline("/roll 1d1", &mut host).is_err());
        assert!(evaluate_slash_pipeline("/roll 1d10001", &mut host).is_err());
        assert!(evaluate_slash_pipeline("/roll not_dice", &mut host).is_err());
    }

    #[test]
    fn parses_ruby_standard_shorthand_and_rpc_commands() {
        // 1. Standard read + all=true + json=true
        let cmds =
            parse_slash_pipeline(r#"/ruby key="性奴从属" json=true all=true read"#).unwrap();
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].kind, SlashCommandKind::Ruby);
        let req = parse_ruby_command(&cmds[0].named_args, &cmds[0].positional, "");
        assert_eq!(req.action, RubyAction::Read);
        assert_eq!(req.key.as_deref(), Some("性奴从属"));
        assert!(req.json);
        assert!(req.all);
        assert!(!req.is_rpc);

        // 2. Standard write with percent-encoded data
        let cmds = parse_slash_pipeline(
            r#"/ruby key=天府终端 comment=天府终端 book=chat constant=true order=100 position=0 depth=4 data=a%3A%201%0Ab%3A%202 json=true write"#,
        )
        .unwrap();
        let req = parse_ruby_command(&cmds[0].named_args, &cmds[0].positional, "");
        assert_eq!(req.action, RubyAction::Write);
        assert_eq!(req.key.as_deref(), Some("天府终端"));
        assert_eq!(req.comment.as_deref(), Some("天府终端"));
        assert_eq!(req.data.as_deref(), Some("a: 1\nb: 2"));
        assert_eq!(req.constant, Some(true));
        assert_eq!(req.order, Some(100));
        assert_eq!(req.position, Some(0));
        assert_eq!(req.depth, Some(4));

        // 3. Raw YAML positional write shorthand (海棠重置复仇版)
        let cmds = parse_slash_pipeline(
            "/ruby key=\"海棠_改造状态\" 身体改造:\n  - 项: 银环\n暴露风险:\n  等级: 50%",
        )
        .unwrap();
        let req = parse_ruby_command(&cmds[0].named_args, &cmds[0].positional, "");
        assert_eq!(req.action, RubyAction::Write);
        assert_eq!(req.key.as_deref(), Some("海棠_改造状态"));
        assert_eq!(
            req.data.as_deref(),
            Some("身体改造:\n  - 项: 银环\n暴露风险:\n  等级: 50%")
        );

        // 4. RPC~read with percent-encoded key64 (外包朋克) & real Base64 key64
        let cmds = parse_slash_pipeline(
            "/ruby RPC~read~key64=%E7%94%B5%E8%BD%A6%E6%94%B9%E8%A3%85%E5%BA%97~chatId=c1~book=chat~strict=true~json=true~raw=true",
        )
        .unwrap();
        let req = parse_ruby_command(&cmds[0].named_args, &cmds[0].positional, "");
        assert_eq!(req.action, RubyAction::Read);
        assert!(req.is_rpc);
        assert_eq!(req.key.as_deref(), Some("电车改装店"));
        assert!(req.json && req.raw);

        use base64::Engine;
        let b64_key = base64::engine::general_purpose::STANDARD.encode("性奴从属");
        let cmds = parse_slash_pipeline(&format!("/ruby RPC~read~key64={b64_key}~json=true"))
            .unwrap();
        let req = parse_ruby_command(&cmds[0].named_args, &cmds[0].positional, "");
        assert_eq!(req.key.as_deref(), Some("性奴从属"));

        // 5. Quoted RPC~write (放开那女妖)
        let cmds = parse_slash_pipeline(
            r#"/ruby "RPC~write~key=%E5%A4%A9%E5%BA%9C~comment=%E5%A4%A9%E5%BA%9C~constant=false~disable=true~order=850~data=%E5%86%85%E5%AE%B9%7E1~json=true""#,
        )
        .unwrap();
        let req = parse_ruby_command(&cmds[0].named_args, &cmds[0].positional, "");
        assert_eq!(req.action, RubyAction::Write);
        assert!(req.is_rpc);
        assert_eq!(req.key.as_deref(), Some("天府"));
        assert_eq!(req.data.as_deref(), Some("内容~1"));
        assert_eq!(req.constant, Some(false));
        assert_eq!(req.disable, Some(true));
        assert_eq!(req.order, Some(850));

        // 6. Run (comma-separated tasks) & reload
        let mut host = MockHost::default();
        let outcome =
            evaluate_slash_pipeline(r#"/ruby task="电车改装店,金融分析" json=true run"#, &mut host)
                .unwrap();
        assert!(outcome.unsupported_commands.is_empty());
        assert_eq!(outcome.ruby_runs.len(), 1);
        assert_eq!(outcome.ruby_runs[0].action, RubyAction::Run);
        assert_eq!(outcome.ruby_runs[0].tasks, vec!["电车改装店", "金融分析"]);

        let cmds = parse_slash_pipeline("/ruby json=true reload").unwrap();
        let req = parse_ruby_command(&cmds[0].named_args, &cmds[0].positional, "");
        assert_eq!(req.action, RubyAction::Reload);
        assert!(req.json);
    }

    #[test]
    fn handles_profile_qr_bgm_inject_flushinject_and_del_without_unknown() {
        let mut host = MockHost {
            active_profile: Some("gemini-2.5-pro".into()),
            ..Default::default()
        };

        // 1. /profile query & switch notice
        let prof_q = evaluate_slash_pipeline("/profile", &mut host).unwrap();
        assert!(prof_q.unsupported_commands.is_empty());
        assert_eq!(prof_q.pipe_output, "gemini-2.5-pro");
        assert!(prof_q.echoes.is_empty());

        let prof_sw =
            evaluate_slash_pipeline("/profile await=true Claude-Sonnet", &mut host).unwrap();
        assert!(prof_sw.unsupported_commands.is_empty());
        assert_eq!(prof_sw.pipe_output, "gemini-2.5-pro");
        assert_eq!(prof_sw.echoes.len(), 1);
        assert!(prof_sw.echoes[0].contains("Claude-Sonnet"));

        // 2. /qr default -> set_input, and send=true -> queued_sends
        let qr_in = evaluate_slash_pipeline("/qr 探索密室", &mut host).unwrap();
        assert!(qr_in.unsupported_commands.is_empty());
        assert_eq!(qr_in.set_input.as_deref(), Some("探索密室"));
        assert_eq!(qr_in.pipe_output, "探索密室");

        let qr_send = evaluate_slash_pipeline("/qr send=true 发动攻击", &mut host).unwrap();
        assert!(qr_send.unsupported_commands.is_empty());
        assert_eq!(qr_send.queued_sends.len(), 1);
        assert_eq!(qr_send.queued_sends[0].text, "发动攻击");

        // 3. /bgm & /music play/url/mood/stop
        let bgm_play = evaluate_slash_pipeline(
            "/bgm play https://cdn.example.com/theme.mp3 | /music stop",
            &mut host,
        )
        .unwrap();
        assert!(bgm_play.unsupported_commands.is_empty());
        assert_eq!(bgm_play.bgm_directives.len(), 2);
        assert_eq!(bgm_play.bgm_directives[0].action, "play");
        assert_eq!(
            bgm_play.bgm_directives[0].url.as_deref(),
            Some("https://cdn.example.com/theme.mp3")
        );
        assert_eq!(bgm_play.bgm_directives[1].command, "music");
        assert_eq!(bgm_play.bgm_directives[1].action, "stop");
        let bgm_mood = evaluate_slash_pipeline("/bgm mood=battle volume=0.6 loop=true", &mut host)
            .unwrap();
        let mood_json: serde_json::Value = serde_json::from_str(&bgm_mood.pipe_output).unwrap();
        assert_eq!(mood_json["ok"], true);
        assert_eq!(mood_json["action"], "play");
        assert_eq!(mood_json["mood"], "battle");
        assert_eq!(mood_json["volume"], "0.6");
        assert_eq!(mood_json["loop"], true);

        // 4. /inject & /flushinject
        let inj = evaluate_slash_pipeline(
            "/inject id=scene_tone position=chat depth=2 role=system ephemeral=true 保持悬疑氛围",
            &mut host,
        )
        .unwrap();
        assert!(inj.unsupported_commands.is_empty());
        assert_eq!(host.injections.len(), 1);
        assert_eq!(host.injections[0].id, "scene_tone");
        assert_eq!(host.injections[0].depth, 2);
        assert!(host.injections[0].ephemeral);
        let inj_json: serde_json::Value = serde_json::from_str(&inj.pipe_output).unwrap();
        assert_eq!(inj_json["activeCount"], 1);

        let flush_one = evaluate_slash_pipeline("/flushinject scene_tone", &mut host).unwrap();
        assert!(flush_one.unsupported_commands.is_empty());
        assert!(host.injections.is_empty());
        let flush_json: serde_json::Value = serde_json::from_str(&flush_one.pipe_output).unwrap();
        assert_eq!(flush_json["removed"], 1);

        // 5. /del & /cut safe bounded no-op
        let del_out = evaluate_slash_pipeline("/del 2 | /cut 0-1", &mut host).unwrap();
        assert!(del_out.unsupported_commands.is_empty());
        assert!(!del_out.messages_mutated);
        let del_json: serde_json::Value = serde_json::from_str(&del_out.pipe_output).unwrap();
        assert_eq!(del_json["ok"], true);
        assert_eq!(del_json["command"], "cut");
        assert_eq!(del_json["noop"], true);
        assert_eq!(del_json["deleted"], 0);
    }
}
