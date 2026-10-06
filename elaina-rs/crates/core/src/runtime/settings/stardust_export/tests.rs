use super::*;
use crate::domain::stardust::workbench::*;
use serde_json::json;
fn topic() -> ChatTopic {
    serde_json::from_value(json!({
        "id":"owned-topic","assistantId":"export-workspace","purpose":"chat","title":"<script>alert(1)</script>","settings":{},"revision":4,"createdAt":"now","updatedAt":"now","selectedRootId":"exchange",
        "exchanges":[{"id":"exchange","input":" literal user \n<script src=evil></script>","responses":[{"id":"answer","route":{"provider":"explicit","model":"fixture"},"status":"completed","text":"```rust\nlet x = 1;\n```\n数学 $x^2$ <img src=x onerror=alert(1)>","seq":2}],"selectedResponseId":"answer","createdAt":"now"}]
    })).unwrap()
}
#[test]
fn export_roundtrips_json_and_keeps_literal_markdown_and_comparison_identity() {
    let mut topic = topic();
    topic.pinned_position = Some(0);
    topic.opened_at = Some("now".into());
    topic.draft = "unsent local draft".into();
    let (bytes, mime, extension) = chat_bytes(&topic, ChatExportFormat::Json).unwrap();
    assert_eq!(mime, "application/json");
    assert_eq!(extension, "json");
    let exported = serde_json::from_slice::<serde_json::Value>(&bytes).unwrap();
    assert_eq!(exported, serde_json::to_value(topic.record()).unwrap());
    for local in ["pinnedPosition", "openedAt", "draft"] {
        assert!(exported.get(local).is_none(), "export carried {local}");
    }
    let (bytes, _, _) = chat_bytes(&topic, ChatExportFormat::Markdown).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains(&topic.draft));
    assert!(text.contains(&topic.exchanges[0].input));
    assert!(text.contains(&topic.exchanges[0].responses[0].text));
    assert!(text.contains("explicit / fixture · completed · 已选回复"));
}
#[test]
fn html_export_escapes_untrusted_text_and_has_no_active_source_markup_or_links() {
    let (bytes, mime, extension) = chat_bytes(&topic(), ChatExportFormat::Html).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(extension, "html");
    assert_eq!(mime, "text/html;charset=utf-8");
    assert!(!text.contains("<script"));
    assert!(!text.contains("<img"));
    assert!(!text.contains("href="));
    assert!(text.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(text.contains("&lt;img src=x onerror=alert(1)&gt;"));
    assert!(text.contains("default-src 'none'"));
}
#[test]
fn export_is_bounded_before_expansion_and_filename_is_a_leaf() {
    let mut buffer = Buffer(vec![0; MAX_STARDUST_EXPORT_BYTES - 4]);
    assert!(buffer.html("<&").is_err());
    assert!(buffer.0.len() <= MAX_STARDUST_EXPORT_BYTES);
    for title in ["../../escape", "CON", "nul", "a\\b:c", "\0\n", ""] {
        let name = filename(title, "md");
        assert!(name.starts_with("Stardust-"));
        assert!(!name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':')));
        assert!(name.ends_with(".md"));
    }
}
#[test]
fn export_requests_accept_native_save_flag_and_reject_client_supplied_bytes_or_path() {
    assert!(serde_json::from_value::<Request>(json!({"action":"stardust_chat_export","topic_id":"one","format":"html","save_as":true,"expected_revision":4})).is_ok());
    assert!(serde_json::from_value::<Request>(
        json!({"action":"stardust_drawing_export_original","job_id":"one","base64":"forged"})
    )
    .is_err());
    assert!(serde_json::from_value::<Request>(json!({"action":"stardust_chat_export","topic_id":"one","format":"json","path":"arbitrary"})).is_err());
}
#[test]
fn readable_exports_follow_the_active_path_and_json_keeps_every_branch() {
    let mut topic = topic();
    let mut branch = topic.exchanges[0].clone();
    branch.id = "abandoned".into();
    branch.input = "ABANDONED_BRANCH_INPUT".into();
    branch.responses[0].id = "abandoned-answer".into();
    topic.exchanges.insert(0, branch);
    for format in [ChatExportFormat::Markdown, ChatExportFormat::Html] {
        let (bytes, _, _) = chat_bytes(&topic, format).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains("ABANDONED_BRANCH_INPUT"));
        assert!(text.contains("用户 1") && !text.contains("用户 2"));
    }
    let (bytes, _, _) = chat_bytes(&topic, ChatExportFormat::Json).unwrap();
    assert!(String::from_utf8(bytes).unwrap().contains("ABANDONED_BRANCH_INPUT"));
}
#[test]
fn readable_exports_name_each_tool_call_under_its_answer() {
    let mut topic = topic();
    topic.exchanges[0].responses[0].tool_calls = vec![ChatToolCall {
        id: "tool".into(),
        call_id: "c".into(),
        name: "capability.stardust_web_search".into(),
        arguments: "{}".into(),
        status: ChatToolStatus::Completed,
        result: "RAW_TOOL_RESULT".into(),
        error: None,
        seq: 1,
        created_at: "now".into(),
    }];
    for format in [ChatExportFormat::Markdown, ChatExportFormat::Html] {
        let (bytes, _, _) = chat_bytes(&topic, format).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("工具：stardust_web_search · completed"));
        assert!(!text.contains("RAW_TOOL_RESULT"), "readable exports list calls, not raw results");
    }
    let (bytes, _, _) = chat_bytes(&topic, ChatExportFormat::Json).unwrap();
    assert!(String::from_utf8(bytes).unwrap().contains("RAW_TOOL_RESULT"));
}
