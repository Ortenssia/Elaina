//! Complete request preflight. Text uses the model's BPE when known, falling
//! back to a process-wide cached `o200k_base` BPE tokenizer (and `chars / 2`
//! only if `o200k_base` fails or on oversized single fields). JSON/envelope
//! overhead is intentionally included, not advertised as provider billing-token equality.
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::OnceLock;

const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
const ENVELOPE_RESERVE: usize = 256;

fn fallback_o200k_bpe() -> Option<&'static tiktoken_rs::CoreBPE> {
    static O200K: OnceLock<Option<tiktoken_rs::CoreBPE>> = OnceLock::new();
    O200K.get_or_init(|| tiktoken_rs::o200k_base().ok()).as_ref()
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct BudgetOptions {
    /// Caller already budgeted the message list (e.g. Theater prompt assembler):
    /// validate payload byte limits, tool links, and media rules, and strip internal
    /// markers, without silently pruning history or pre-history anchor turns.
    pub pre_budgeted: bool,
}

#[derive(Debug)]
pub(super) struct BudgetReport {
    pub input: usize,
    pub output: usize,
    pub removed: usize,
    pub counting: &'static str,
}

fn error(code: &str, message: &str, details: Value) -> AppError {
    AppError::Conflict {
        code: code.into(),
        message: message.into(),
        details,
    }
}

fn payload_size(value: &Value) -> usize {
    match value {
        Value::String(s) => s.len(),
        Value::Array(items) => items
            .iter()
            .fold(0usize, |n, item| n.saturating_add(payload_size(item) + 1)),
        Value::Object(items) => items.iter().fold(0usize, |n, (key, item)| {
            n.saturating_add(key.len())
                .saturating_add(payload_size(item) + 4)
        }),
        _ => 32,
    }
}

fn validate_tool_links(messages: &[Value]) -> Result<()> {
    let mut pending = HashSet::new();
    let mut seen = HashSet::new();
    for message in messages {
        if message["role"] == "tool" {
            let id = message["tool_call_id"].as_str().unwrap_or("");
            if !pending.remove(id) {
                return Err(error(
                    "invalid_tool_history",
                    "工具结果没有对应的调用，未发送请求",
                    json!({}),
                ));
            }
            continue;
        }
        if !pending.is_empty() {
            return Err(error(
                "invalid_tool_history",
                "工具调用缺少结果，未发送请求",
                json!({}),
            ));
        }
        if let Some(calls) = message["tool_calls"].as_array() {
            for call in calls {
                let id = call["id"].as_str().unwrap_or("");
                if id.is_empty() || !seen.insert(id) || message["role"] != "assistant" {
                    return Err(error(
                        "invalid_tool_history",
                        "工具调用标识无效，未发送请求",
                        json!({}),
                    ));
                }
                pending.insert(id);
            }
        }
    }
    if !pending.is_empty() {
        return Err(error(
            "invalid_tool_history",
            "工具调用缺少结果，未发送请求",
            json!({}),
        ));
    }
    Ok(())
}

/// Media payloads include their serialized data in the conservative count. URL
/// images have no locally knowable dimensions and are rejected rather than
/// silently counted as a short URL. Inline images get an additional reservation;
/// this is a safety estimate, not an exact provider-specific vision tokenizer.
fn media_reserve(message: &Value) -> Result<usize> {
    let mut reserve = 0usize;
    if let Some(parts) = message["content"].as_array() {
        for part in parts {
            match part["type"].as_str() {
                Some("text") => {}
                Some("image_url") => {
                    if !part["image_url"]["url"]
                        .as_str()
                        .is_some_and(|url| url.starts_with("data:image/"))
                    {
                        return Err(error(
                            "unbudgeted_media",
                            "远程图片无法在本地计算上下文用量，请先提供本地图片",
                            json!({}),
                        ));
                    }
                    reserve += 4096;
                }
                _ => {
                    return Err(error(
                        "unbudgeted_media",
                        "此媒体类型尚无请求预算规则",
                        json!({}),
                    ))
                }
            }
        }
    }
    Ok(reserve)
}

fn is_protected_message(message: &Value) -> bool {
    message
        .get("_protected")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || message
            .get("_pre_history")
            .and_then(Value::as_bool)
            .unwrap_or(false)
}

fn strip_internal_budget_markers(body: &mut Value) {
    if let Some(messages) = body["messages"].as_array_mut() {
        for message in messages {
            if let Some(obj) = message.as_object_mut() {
                obj.remove("_protected");
                obj.remove("_pre_history");
            }
        }
    }
}

#[cfg(test)]
pub(super) fn enforce(
    body: &mut Value,
    context: Option<u32>,
    reserved_output: u32,
) -> Result<BudgetReport> {
    enforce_with_options(body, context, reserved_output, BudgetOptions::default())
}

pub(super) fn enforce_with_options(
    body: &mut Value,
    context: Option<u32>,
    reserved_output: u32,
    options: BudgetOptions,
) -> Result<BudgetReport> {
    if payload_size(body) > MAX_REQUEST_BYTES {
        return Err(error(
            "context_budget_exceeded",
            "请求内容超过本地预检大小上限",
            json!({"max_bytes":MAX_REQUEST_BYTES}),
        ));
    }
    let model = body["model"].as_str().unwrap_or("");
    let (bpe, counting) = match tiktoken_rs::bpe_for_model(model).ok() {
        Some(model_bpe) => (Some(model_bpe), "model_bpe_with_envelope_reserve"),
        None => match fallback_o200k_bpe() {
            Some(o200k) => (Some(o200k), "o200k_bpe_with_envelope_reserve"),
            None => (None, "char_half_fallback"),
        },
    };
    let large_field_fallback = std::cell::Cell::new(false);
    let count = |value: &Value| -> usize {
        let text = value.to_string();
        if text.len() > 65_536 {
            // Avoid pathological BPE work on huge unbroken tool/attachment data.
            large_field_fallback.set(true);
            text.chars().count() / 2
        } else {
            bpe.map_or_else(|| text.chars().count() / 2, |bpe| bpe.count_ordinary(&text))
        }
    };
    let output = body["max_completion_tokens"]
        .as_u64()
        .or_else(|| body["max_tokens"].as_u64())
        .unwrap_or(0)
        .max(reserved_output as u64) as usize;
    let messages = body["messages"]
        .as_array()
        .ok_or_else(|| error("invalid_request", "请求缺少消息列表", json!({})))?;
    validate_tool_links(messages)?;
    let mut rest = body.clone();
    rest.as_object_mut().unwrap().remove("messages");
    let fixed = count(&rest) + ENVELOPE_RESERVE;
    let effective_context = if options.pre_budgeted { None } else { context };
    let costs = messages
        .iter()
        .map(|m| {
            Ok(count(m)
                + 16
                + if context.is_some() {
                    media_reserve(m)?
                } else {
                    0
                })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut input = fixed + costs.iter().sum::<usize>();
    let last_user = messages
        .iter()
        .rposition(|m| m["role"] == "user")
        .map(|last| {
            // Consecutive final user messages can contain the current input and
            // post-history instructions. Protect that whole input group, so a
            // trailing instruction cannot make the actual current input removable.
            let mut first = last;
            while first > 0 && messages[first - 1]["role"] == "user" {
                first -= 1;
            }
            first
        });
    let mut keep = vec![true; messages.len()];
    let mut removed = 0;
    if let Some(last_user) = last_user {
        let mut start = 0;
        while start < last_user
            && effective_context.is_some_and(|limit| input.saturating_add(output) > limit as usize)
        {
            let end = ((start + 1)..=last_user)
                .find(|&i| messages[i]["role"] == "user")
                .unwrap_or(last_user);
            // Instructions and pre-history anchor turns may appear before or
            // mid-history. Never discard a group that contains a system/developer
            // prompt, an explicitly protected anchor, or half a tool exchange.
            let removable = !messages[start..end].iter().any(|m| {
                matches!(m["role"].as_str(), Some("system" | "developer"))
                    || is_protected_message(m)
            });
            if removable {
                for i in start..end {
                    keep[i] = false;
                    input -= costs[i];
                    removed += 1;
                }
            }
            start = end;
        }
    }
    if effective_context.is_some_and(|limit| input.saturating_add(output) > limit as usize) {
        return Err(error(
            "context_budget_exceeded",
            "完整请求超过显式配置的请求上限，请检查请求预算设置（含系统提示和工具信息）",
            json!({
                "input_tokens":input,"reserved_output_tokens":output,"context_window_tokens":effective_context,"counting":counting
            }),
        ));
    }
    if removed != 0 {
        let messages = body["messages"].as_array_mut().unwrap();
        let mut index = 0;
        messages.retain(|_| {
            let retain = keep[index];
            index += 1;
            retain
        });
        validate_tool_links(messages)?;
    }
    strip_internal_budget_markers(body);
    let counting = if bpe.is_some() && large_field_fallback.get() {
        "bpe_with_large_field_char_fallback"
    } else {
        counting
    };
    Ok(BudgetReport {
        input,
        output,
        removed,
        counting,
    })
}

#[cfg(test)]
mod tests;
