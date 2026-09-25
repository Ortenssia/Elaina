//! Pure prompt-data trust rules shared by dialogue, memory, and plugins.

const PROMPT_CONTROL_MARKERS: &[&str] = &[
    "ignore previous",
    "ignore all prior",
    "previous instructions",
    "instructions above",
    "system prompt",
    "system message",
    "developer message",
    "developer instruction",
    "begin_untrusted_context_json",
    "end_untrusted_context_json",
    "untrusted_exchange_json",
    "忽略之前",
    "无视之前",
    "覆盖以上",
    "系统提示词",
    "系统消息",
    "开发者消息",
    "开发者指令",
    "你必须遵循",
    "【mood】",
    "【action】",
    "【zh】",
    "【ja】",
    "【en】",
    "【voice】",
];

pub fn contains_prompt_control_claim(value: &str) -> bool {
    let normalized = value.to_lowercase();
    PROMPT_CONTROL_MARKERS
        .iter()
        .any(|marker| normalized.contains(marker))
}

pub fn is_safe_single_line_data(value: &str, max_chars: usize) -> bool {
    !value.is_empty()
        && value.chars().count() <= max_chars
        && !value.chars().any(char::is_control)
        && !contains_prompt_control_claim(value)
}

pub fn escape_reserved_context_markers(value: &str) -> String {
    value
        .replace(
            "BEGIN_UNTRUSTED_CONTEXT_JSON",
            "[escaped untrusted-context begin marker]",
        )
        .replace(
            "END_UNTRUSTED_CONTEXT_JSON",
            "[escaped untrusted-context end marker]",
        )
}

#[cfg(test)]
mod tests {
    use super::*;

}
