use chrono::Utc;
use serde_json::Value;

use crate::domain::life::time_awareness::TimeContext;
use crate::domain::memory::models::MemoryContext;
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::loader::dialogue_prompts::{
    load_dialogue_prompt_catalog, DynamicStatePromptArgs,
};
use crate::service::dialogue::prompt_contract::DialoguePromptContract;

#[derive(Debug, Clone)]
pub struct DialoguePrompt {
    pub system_prompt: String,
    pub messages: Vec<Value>,
    pub user_payload: String,
    pub mood: String,
}

/// Build the full dialogue prompt from memory context, persona, and user input.
pub fn build_dialogue_prompt(
    config: &RuntimeConfig,
    base_system_prompt: &str,
    memory_context: &MemoryContext,
    user_prompt: &str,
    vision_context: &str,
    audio_context: &str,
) -> DialoguePrompt {
    let time_context = TimeContext::from_config(Utc::now(), None, &config.lumos);
    build_dialogue_prompt_with_time_context(
        config,
        base_system_prompt,
        memory_context,
        user_prompt,
        vision_context,
        audio_context,
        &time_context,
    )
}

/// Build the full dialogue prompt with an explicit public time context.
pub fn build_dialogue_prompt_with_time_context(
    config: &RuntimeConfig,
    base_system_prompt: &str,
    memory_context: &MemoryContext,
    user_prompt: &str,
    vision_context: &str,
    audio_context: &str,
    time_context: &TimeContext,
) -> DialoguePrompt {
    let prompt_catalog = load_dialogue_prompt_catalog();

    // Build user payload
    let user_payload = build_user_payload(user_prompt, audio_context, vision_context);

    // Extract intimacy
    let intimacy = memory_context
        .character_states
        .get("intimacy")
        .map(|s| s.val_num)
        .unwrap_or(20.0);
    let mood = memory_context
        .character_states
        .get("mood")
        .map(|s| s.val_text.clone())
        .unwrap_or_else(|| "Normal".to_string());

    // Format auxiliary sections
    let user_facts = format_user_facts(&config, &memory_context.user_facts);
    let relevant_history = format_relevant_history(&config, &memory_context.relevant_history);
    let relationship = prompt_catalog.relationship_for(intimacy, &config.traveler.name);
    let rhythm = time_context.rhythm_profile();

    let lore_before = get_lore_by_position(&memory_context.lore_entries, "before_system");
    let lore_after = get_lore_by_position(&memory_context.lore_entries, "after_system");
    let lore_in_context = get_lore_by_position(&memory_context.lore_entries, "in_context");

    let mut system_prompt = String::new();
    if !lore_before.is_empty() {
        system_prompt.push_str(&format!(
            "# 唤醒的世界背景设定知识 (World Book Lore - Before System)\n{}\n\n",
            lore_before
        ));
    }

    let intimacy_score = format!("{intimacy:.1}");
    let proactive_weight = format!("{:.2}", rhythm.proactive_weight);
    let time_summary = time_context.dialogue_context_summary();
    let absence_guidance = time_context.absence.guidance();
    let dynamic_state = prompt_catalog.render_dynamic_state(DynamicStatePromptArgs {
        intimacy_score: &intimacy_score,
        relationship_label: &relationship.label,
        mood: &mood,
        time_summary: &time_summary,
        rhythm_label: rhythm.label,
        rhythm_tone: rhythm.dialogue_tone,
        proactive_weight: &proactive_weight,
        absence_guidance: &absence_guidance,
        traveler_name: &config.traveler.name,
        user_facts: &user_facts,
        relationship_behavior: &relationship.behavior,
    });
    system_prompt.push_str(&dynamic_state);
    system_prompt.push_str("\n\n");

    if !lore_after.is_empty() {
        system_prompt.push_str(&format!(
            "# 唤醒的世界背景设定知识 (World Book Lore - After System)\n{}\n\n",
            lore_after
        ));
    }
    if !lore_in_context.is_empty() {
        system_prompt.push_str(&format!(
            "# 唤醒的世界背景设定知识 (World Book Lore)\n{}\n\n",
            lore_in_context
        ));
    }
    if !relevant_history.is_empty() {
        system_prompt.push_str(&format!(
            "# 检索出的相关记忆片段 (Relevant Long-Term Memories)\n{}\n\n",
            relevant_history
        ));
    }

    // Interruption cue: if the user interrupted during playback/reveal,
    // inject a hint so the LLM can naturally acknowledge it once.
    if let Some(cue_text) = extract_interruption_cue(audio_context) {
        system_prompt.push_str(&prompt_catalog.render_interruption(&cue_text));
        system_prompt.push_str("\n\n");
    }

    system_prompt.push_str("----------------------------------------\n");
    system_prompt.push_str(base_system_prompt);
    let voice_lang = &config.companion.tts_speech_language;
    system_prompt.push_str("\n\n");
    system_prompt.push_str(&prompt_catalog.render_interaction_language(
        interaction_language_label(&config.companion.interaction_language),
        voice_language_label(voice_lang),
    ));
    system_prompt.push_str("\n\n");
    system_prompt.push_str(
        prompt_catalog.emotion_style(config.companion.effective_emotion_decoration_style()),
    );
    DialoguePromptContract::for_voice_language(voice_lang).append_to(&mut system_prompt);

    let messages = build_messages(memory_context, &user_payload);

    DialoguePrompt {
        system_prompt,
        messages,
        user_payload,
        mood,
    }
}

fn interaction_language_label(value: &str) -> &'static str {
    match value {
        "ja" => "日语",
        "bilingual" => "中日双语",
        _ => "中文",
    }
}

fn voice_language_label(value: &str) -> &'static str {
    match value {
        "zh" => "中文 (Chinese)",
        "en" => "英文 (English)",
        _ => "日语 (Japanese)",
    }
}

fn build_user_payload(user_prompt: &str, audio: &str, vision: &str) -> String {
    let mut payload = user_prompt.to_string();
    if !audio.is_empty() {
        payload.push_str(&format!("\n\n[ASRテキスト] {}", audio));
    }
    if !vision.is_empty() {
        payload.push_str(&format!("\n\n[視覚要約] {}", vision));
    }
    payload
}

fn format_user_facts(
    config: &RuntimeConfig,
    facts: &[crate::infra::database::models::UserFact],
) -> String {
    let mut result = String::new();
    if !config.traveler.persona.is_empty() {
        result.push_str(&format!("  - 核心人设/档案: {}\n", config.traveler.persona));
    }
    if facts.is_empty() {
        if result.is_empty() {
            return "  (暂无)".to_string();
        }
        return result;
    }
    result.push_str(
        &facts
            .iter()
            .map(|f| format!("  - {}: {} (置信度: {:.2})", f.key, f.value, f.confidence))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    result
}

fn format_relevant_history(
    config: &RuntimeConfig,
    turns: &[crate::infra::database::models::DialogueTurn],
) -> String {
    if turns.is_empty() {
        return String::new();
    }
    turns
        .iter()
        .filter_map(|t| {
            if should_skip_assistant_history(t) {
                return None;
            }
            let role = if t.sender == "user" {
                &config.traveler.name
            } else {
                "イレイナ"
            };
            Some(format!("{}: {}", role, t.zh_text))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn should_skip_assistant_history(turn: &crate::infra::database::models::DialogueTurn) -> bool {
    turn.sender != "user"
        && (turn.zh_text.trim().is_empty()
            || super::bilingual_parser::looks_like_japanese(&turn.zh_text))
}

fn get_lore_by_position(
    entries: &[crate::infra::database::models::LoreEntry],
    pos: &str,
) -> String {
    let mut filtered: Vec<_> = entries
        .iter()
        .filter(|e| {
            let p = e.insertion_position.trim().to_lowercase();
            if pos == "in_context" {
                p == "in_context" || p.is_empty() || (p != "before_system" && p != "after_system")
            } else {
                p == pos
            }
        })
        .collect();
    if filtered.is_empty() {
        return String::new();
    }
    filtered.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.key.cmp(&b.key)));
    filtered
        .iter()
        .map(|e| format!("- 【设定名词: {}】: {}", e.key, e.value))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extract the interruption cue text from an audio context string, if present.
/// The cue is injected by the protocol handler as `[INTERRUPTION_CUE: ...]`.
fn extract_interruption_cue(audio_context: &str) -> Option<String> {
    let marker = "[INTERRUPTION_CUE: ";
    let start = audio_context.find(marker)?;
    let rest = &audio_context[start + marker.len()..];
    let end = rest.find(']')?;
    Some(rest[..end].to_string())
}

fn build_messages(memory_context: &MemoryContext, user_payload: &str) -> Vec<Value> {
    let mut messages = Vec::new();

    for turn in &memory_context.short_term_history {
        if turn.sender == "user" {
            messages.push(serde_json::json!({
                "role": "user",
                "content": turn.zh_text,
            }));
        } else {
            if should_skip_assistant_history(turn) {
                continue;
            }
            let content = format!(
                "【ACTION】\nnone\n【ZH】\n{}\n【JA】\n{}",
                turn.zh_text, turn.ja_text
            );
            messages.push(serde_json::json!({
                "role": "assistant",
                "content": content,
            }));
        }
    }

    messages.push(serde_json::json!({
        "role": "user",
        "content": user_payload,
    }));

    messages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::life::time_awareness::{AbsenceLevel, TimePhase};
    use crate::service::dialogue::prompt_contract::REQUIRED_RESPONSE_TAGS;
    use chrono::{TimeZone, Utc};
    use std::collections::HashMap;

    fn empty_memory_context() -> MemoryContext {
        MemoryContext {
            short_term_history: Vec::new(),
            user_facts: Vec::new(),
            character_states: HashMap::new(),
            relevant_history: Vec::new(),
            lore_entries: Vec::new(),
        }
    }

    #[test]
    fn polluted_japanese_zh_history_is_not_reinjected_as_chinese() {
        let mut memory = empty_memory_context();
        memory
            .short_term_history
            .push(crate::interface::memory_types::DialogueTurn {
                sender: "elaina".into(),
                zh_text: "本日は魔法学院休校です。".into(),
                ja_text: "本日は魔法学院休校です。".into(),
                timestamp: Utc::now().naive_utc(),
                mood_state: "Neutral".into(),
            });
        memory
            .short_term_history
            .push(crate::interface::memory_types::DialogueTurn {
                sender: "elaina".into(),
                zh_text: String::new(),
                ja_text: "中国語欄が欠けた応答です。".into(),
                timestamp: Utc::now().naive_utc(),
                mood_state: "Neutral".into(),
            });

        let messages = build_messages(&memory, "下一条消息");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["content"].as_str(), Some("下一条消息"));

        let relevant =
            format_relevant_history(&RuntimeConfig::default(), &memory.short_term_history);
        assert!(relevant.is_empty());
    }

    #[test]
    fn prompt_injects_time_context_without_user_payload_or_tts_leak() {
        let time_context = TimeContext::from_utc_with_offset(
            Utc.with_ymd_and_hms(2026, 6, 1, 23, 30, 0).unwrap(),
            Some(3 * 1440),
            8 * 60,
        );
        let prompt = build_dialogue_prompt_with_time_context(
            &RuntimeConfig::default(),
            "Base persona",
            &empty_memory_context(),
            "你好",
            "",
            "",
            &time_context,
        );

        assert!(prompt.system_prompt.contains("当前时间感知"));
        assert!(prompt.system_prompt.contains("Morning"));
        assert!(prompt.system_prompt.contains("meaningful"));
        assert_eq!(time_context.phase, TimePhase::Morning);
        assert_eq!(time_context.absence, AbsenceLevel::MultiDayAbsence);
        assert_eq!(prompt.user_payload, "你好");
        assert!(prompt.system_prompt.contains("【JA】"));
        assert!(prompt.system_prompt.contains("【ZH】"));
        assert!(prompt.system_prompt.contains("【ZH】→【JA】"));
    }

    #[test]
    fn prompt_keeps_vision_summary_as_context() {
        let prompt = build_dialogue_prompt_with_time_context(
            &RuntimeConfig::default(),
            "Base persona",
            &empty_memory_context(),
            "回应你刚才看到的画面。",
            "画面中有一个编辑器窗口和桌宠角色。",
            "",
            &TimeContext::default(),
        );

        assert!(prompt.user_payload.starts_with("回应你刚才看到的画面。"));
        assert!(prompt
            .user_payload
            .contains("\n\n[視覚要約] 画面中有一个编辑器窗口和桌宠角色。"));
        assert!(!prompt.user_payload.starts_with("画面中有一个编辑器窗口"));
    }

    #[test]
    fn prompt_injects_traveler_identity() {
        let mut config = RuntimeConfig::default();
        config.traveler.name = "星见旅人".into();
        config.traveler.persona = "喜欢安静记录魔法旅行的普通人。".into();

        let prompt = build_dialogue_prompt_with_time_context(
            &config,
            "Base persona",
            &empty_memory_context(),
            "你好",
            "",
            "",
            &TimeContext::default(),
        );

        assert!(prompt.system_prompt.contains("关于 星见旅人(用户)"));
        assert!(prompt.system_prompt.contains("核心人设/档案"));
        assert!(prompt
            .system_prompt
            .contains("喜欢安静记录魔法旅行的普通人"));
    }

    #[test]
    fn extract_interruption_cue_from_tagged_audio_context() {
        let ctx = "[INTERRUPTION_CUE: user interrupted during playback (mood: Happy, phase: acquaintance)]";
        let cue = extract_interruption_cue(ctx);
        assert!(cue.is_some());
        assert!(cue.unwrap().contains("mood: Happy"));
    }

    #[test]
    fn extract_interruption_cue_returns_none_without_tag() {
        assert!(extract_interruption_cue("some normal audio").is_none());
        assert!(extract_interruption_cue("").is_none());
    }

    #[test]
    fn prompt_injects_interruption_hint_when_cue_present() {
        let audio = "[INTERRUPTION_CUE: user interrupted during playback (mood: Happy, phase: acquaintance)]";
        let prompt = build_dialogue_prompt_with_time_context(
            &RuntimeConfig::default(),
            "Base persona",
            &empty_memory_context(),
            "你好",
            "",
            audio,
            &TimeContext::default(),
        );

        assert!(prompt.system_prompt.contains("中断提示"));
        assert!(prompt.system_prompt.contains("mood: Happy"));
    }

    #[test]
    fn prompt_omits_interruption_hint_without_cue() {
        let prompt = build_dialogue_prompt_with_time_context(
            &RuntimeConfig::default(),
            "Base persona",
            &empty_memory_context(),
            "你好",
            "",
            "",
            &TimeContext::default(),
        );

        assert!(!prompt.system_prompt.contains("中断提示"));
    }

    #[test]
    fn prompt_injects_restrained_emotion_decoration_contract() {
        let mut config = RuntimeConfig::default();
        config.companion.emotion_decoration_style = Some("restrained".into());
        let prompt = build_dialogue_prompt_with_time_context(
            &config,
            "Base persona",
            &empty_memory_context(),
            "你好",
            "",
            "",
            &TimeContext::default(),
        );

        assert!(prompt.system_prompt.contains("当前风格为「克制」"));
        assert!(prompt.system_prompt.contains("不要使用 Emoji"));
    }

    #[test]
    fn prompt_injects_natural_emotion_decoration_contract() {
        let prompt = build_dialogue_prompt_with_time_context(
            &RuntimeConfig::default(),
            "Base persona",
            &empty_memory_context(),
            "你好",
            "",
            "",
            &TimeContext::default(),
        );

        assert!(prompt.system_prompt.contains("当前风格为「自然」"));
        assert!(prompt.system_prompt.contains("不要求每次出现"));
    }

    #[test]
    fn prompt_injects_lively_emotion_decoration_contract() {
        let mut config = RuntimeConfig::default();
        config.companion.emotion_decoration_style = Some("lively".into());
        let prompt = build_dialogue_prompt_with_time_context(
            &config,
            "Base persona",
            &empty_memory_context(),
            "你好",
            "",
            "",
            &TimeContext::default(),
        );

        assert!(prompt.system_prompt.contains("当前风格为「活泼」"));
        assert!(prompt.system_prompt.contains("必须选择 1-2 种"));
        assert!(prompt.system_prompt.contains("三个显示段落中各自加入"));
    }

    #[test]
    fn dialogue_prompt_fixed_context_preserves_catalog_and_contract_order() {
        let time_context = TimeContext::from_utc_with_offset(
            Utc.with_ymd_and_hms(2026, 8, 7, 14, 30, 0).unwrap(),
            Some(90),
            8 * 60,
        );
        let prompt = build_dialogue_prompt_with_time_context(
            &RuntimeConfig::default(),
            "Base persona",
            &empty_memory_context(),
            "你好",
            "",
            "",
            &time_context,
        );

        let dynamic_state = prompt
            .system_prompt
            .find("# 你当前的状态 (Dynamic State)")
            .expect("dynamic-state catalog section");
        let persona = prompt
            .system_prompt
            .find("Base persona")
            .expect("base persona section");
        let interaction = prompt
            .system_prompt
            .find("## 交互语言")
            .expect("interaction-language catalog section");
        let emotion = prompt
            .system_prompt
            .find("## 情绪表达风格")
            .expect("emotion-style catalog section");
        let response_contract = prompt
            .system_prompt
            .find("## 核心响应约束")
            .expect("typed response contract");
        let tool_contract = prompt
            .system_prompt
            .find("## 行为控制与工具调用约束 (CRITICAL)")
            .expect("typed tool contract");

        assert!(dynamic_state < persona);
        assert!(persona < interaction);
        assert!(interaction < emotion);
        assert!(emotion < response_contract);
        assert!(response_contract < tool_contract);

        let contract_text = &prompt.system_prompt[response_contract..tool_contract];
        let mut cursor = 0;
        for tag in REQUIRED_RESPONSE_TAGS {
            let offset = contract_text[cursor..]
                .find(tag)
                .unwrap_or_else(|| panic!("missing response tag {tag}"));
            cursor += offset + tag.len();
        }
        assert!(prompt.system_prompt.contains("当前心情: Normal"));
        assert!(prompt.system_prompt.contains("主动权重"));
        assert!(prompt.system_prompt.contains("禁止假装执行成功"));
    }
}
