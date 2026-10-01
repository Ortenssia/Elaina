use super::companion::CompanionReplyPlan;
use crate::domain::life::presentation::CompanionStateSnapshot;
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::loader::dialogue_prompts::DialoguePromptCatalog;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct DialoguePrompt {
    pub system_prompt: String,
    pub messages: Vec<Value>,
    pub user_payload: String,
    pub mood: String,
    pub companion_reply_plan: Option<CompanionReplyPlan>,
    pub life_state: Option<CompanionStateSnapshot>,
}

pub(super) fn interaction_language_label(value: &str) -> &'static str {
    match value {
        "ja" => "日语",
        "bilingual" => "中日双语",
        _ => "中文",
    }
}

pub(super) fn voice_language_label(value: &str) -> &'static str {
    match value {
        "zh" => "中文 (Chinese)",
        "en" => "英文 (English)",
        _ => "日语 (Japanese)",
    }
}

pub(super) fn build_user_payload(user_prompt: &str, audio: &str, vision: &str) -> String {
    let mut payload = user_prompt.to_string();
    if !audio.is_empty() {
        payload.push_str(&format!("\n\n[ASRテキスト] {}", audio));
    }
    if !vision.is_empty() {
        payload.push_str(&format!("\n\n[視覚要約] {}", vision));
    }
    payload
}

pub(super) fn build_messages(user_payload: &str) -> Vec<Value> {
    vec![serde_json::json!({
        "role": "user",
        "content": user_payload,
    })]
}

pub(super) fn append_presentation_preferences(
    config: &RuntimeConfig,
    catalog: &DialoguePromptCatalog,
    system_prompt: &mut String,
) {
    system_prompt.push_str("\n\n");
    system_prompt.push_str(&catalog.render_interaction_language(
        interaction_language_label(&config.companion.interaction_language),
        voice_language_label(&config.companion.tts_speech_language),
    ));
    system_prompt.push_str("\n\n");
    system_prompt
        .push_str(catalog.emotion_style(config.companion.effective_emotion_decoration_style()));
}

pub(super) fn canonical_voice_language(value: &str) -> &'static str {
    match value {
        "zh" => "zh",
        "en" => "en",
        _ => "ja",
    }
}

pub(super) fn voice_language_name(value: &str) -> &'static str {
    match value {
        "zh" => "简体中文",
        "en" => "英语",
        _ => "自然日语",
    }
}
