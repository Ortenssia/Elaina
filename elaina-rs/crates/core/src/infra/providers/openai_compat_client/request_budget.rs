//! Complete request preflight. Text uses the model's BPE when known; unknown
//! encodings use conservative UTF-8 byte accounting. JSON/envelope overhead is
//! intentionally included, not advertised as provider billing-token equality.
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::collections::HashSet;

const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
const ENVELOPE_RESERVE: usize = 256;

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

pub(super) fn enforce(
    body: &mut Value,
    context: Option<u32>,
    reserved_output: u32,
) -> Result<BudgetReport> {
    if payload_size(body) > MAX_REQUEST_BYTES {
        return Err(error(
            "context_budget_exceeded",
            "请求内容超过本地预检大小上限",
            json!({"max_bytes":MAX_REQUEST_BYTES}),
        ));
    }
    let model = body["model"].as_str().unwrap_or("");
    let bpe = tiktoken_rs::bpe_for_model(model).ok();
    let counting = if bpe.is_some() {
        "model_bpe_with_envelope_reserve"
    } else {
        "conservative_utf8_bytes"
    };
    let large_field_fallback = std::cell::Cell::new(false);
    let count = |value: &Value| -> usize {
        let text = value.to_string();
        if text.len() > 65_536 {
            // Avoid pathological BPE work on huge unbroken tool/attachment data.
            large_field_fallback.set(true);
            text.len()
        } else {
            bpe.map_or(text.len(), |bpe| bpe.count_ordinary(&text))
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
            && context.is_some_and(|limit| input.saturating_add(output) > limit as usize)
        {
            let end = ((start + 1)..=last_user)
                .find(|&i| messages[i]["role"] == "user")
                .unwrap_or(last_user);
            // Instructions may appear mid-history. Never discard a group that
            // contains an instruction or leave half a tool exchange behind.
            let removable = !messages[start..end]
                .iter()
                .any(|m| matches!(m["role"].as_str(), Some("system" | "developer")));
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
    if context.is_some_and(|limit| input.saturating_add(output) > limit as usize) {
        return Err(error(
            "context_budget_exceeded",
            "完整请求超过显式配置的请求上限，请检查请求预算设置（含系统提示和工具信息）",
            json!({
                "input_tokens":input,"reserved_output_tokens":output,"context_window_tokens":context,"counting":counting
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
    let counting = if bpe.is_some() && large_field_fallback.get() {
        "model_bpe_with_large_field_byte_fallback"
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
