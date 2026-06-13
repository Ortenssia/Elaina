use chrono::Utc;
use serde_json::Value;

use crate::domain::life::time_awareness::TimeContext;
use crate::domain::memory::models::MemoryContext;
use crate::infra::loader::config::RuntimeConfig;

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
    let behavior = behavior_guideline(intimacy);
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

    system_prompt.push_str(&format!(
        "# 你当前的状态 (Dynamic State)\n\
         - 亲密度评分: {:.1}/100 (关系定位: {})\n\
         - 当前心情: {}\n\
         - 当前时间感知: {}\n\
         - 日节律策略: {}；{}；主动权重 {:.2}\n\
         - 回访/缺席提示: {}\n\
         - 关于 {}(用户) 的已知事实:\n{}\n\n\
         {}\n\n",
        intimacy,
        intimacy_level_zh(intimacy, &config.traveler.name),
        mood,
        time_context.dialogue_context_summary(),
        rhythm.label,
        rhythm.dialogue_tone,
        rhythm.proactive_weight,
        time_context.absence.guidance(),
        config.traveler.name,
        user_facts,
        behavior,
    ));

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
        system_prompt.push_str(&format!(
            "# 中断提示 (Interruption Cue)\n\
             用户刚才在你说话时中断了播放（{}）。你可以在回复开头自然地、简短地注意到这一点，\
             但不要重复提及、不要抱怨、不要过度道歉。语气取决于当前心情和亲密度。\n\n",
            cue_text
        ));
    }

    system_prompt.push_str("----------------------------------------\n");
    system_prompt.push_str(base_system_prompt);
    let voice_lang = &config.companion.tts_speech_language;
    system_prompt.push_str(&format!(
        "\n\n## 交互语言\n\
        - 当前界面交互语言偏好: {}\n\
        - 当前语音输出语言: {}\n\
        - 无论界面显示哪种语言，你仍必须同时输出 【ZH】、【JA】 与 【EN】 三段（分别作为中文、日语与英语的备选显示/语音来源）。",
        interaction_language_label(&config.companion.interaction_language),
        voice_language_label(voice_lang)
    ));

    system_prompt.push_str("\n\n## 情绪表达风格\n");
    match config.companion.effective_emotion_decoration_style() {
        "restrained" => system_prompt.push_str(
            "- 当前风格为「克制」。在【ZH】【JA】【EN】显示文本中不要使用 Emoji、颜文字、波浪号或括号式情绪/动作描写；用自然措辞表达情绪。\n\
             - 【VOICE】同样不得包含上述修饰。",
        ),
        "lively" => system_prompt.push_str(
            "- 当前风格为「活泼」。每次回复必须选择 1-2 种符合当前心情和亲密度的 Emoji 或颜文字，并在【ZH】【JA】【EN】三个显示段落中各自加入相同或语义对应的修饰；不要堆砌，不要影响可读性。\n\
             - 可以使用简短情绪语气词，但动作仍应通过【ACTION】表达。\n\
             - 【VOICE】必须保持纯朗读文本，不得包含 Emoji、颜文字、括号注释或动作描写。",
        ),
        _ => system_prompt.push_str(
            "- 当前风格为「自然」。仅在情境、心情与亲密度合适时，偶尔在【ZH】【JA】【EN】显示文本中加入最多 1 个 Emoji 或颜文字；不要求每次出现，也不要堆砌。\n\
             - 【VOICE】必须保持纯朗读文本，不得包含 Emoji、颜文字、括号注释或动作描写。",
        ),
    }

    if voice_lang == "en" {
        system_prompt.push_str("\n\n## 核心响应约束\n\
            1. 格式严格：【MOOD】→【ACTION】→【ZH】→【JA】→【EN】→【VOICE】；必须依次输出所有段。\n\
            2. 【ACTION】只能输出英文动作ID，多个用逗号分隔，例如 raise_chin, smile_proud；不能写中文动作描写\n\
            3. 【ZH】必须使用简体中文，字数60-120，1-3段，无空行；动作、心理、旁白不能混入【ZH】\n\
            4. 【JA】必须是一句或多句完整日语，至少包含2个日文假名或日文汉字\n\
            5. 【EN】必须是一句或多句完整英语，字数60-120，字词和语义与【ZH】/【JA】保持完全一致\n\
            6. 【VOICE】是专门的语音输出区域：必须适合朗读，不含 Markdown、emoji、括号注释或动作描写；\
            语义与显示文本一致但措辞可独立组织；使用当前语音输出语言（英语）书写\n\
            7. 如果你无法组织日语或英语，也必须输出可朗读、语义一致的内容，不能用占位符");
    } else {
        system_prompt.push_str("\n\n## 核心响应约束\n\
            1. 格式严格：【MOOD】→【ACTION】→【ZH】→【JA】→【EN】→【VOICE】；必须依次输出所有段。\n\
            2. 【ACTION】只能输出英文动作ID，多个用逗号分隔，例如 raise_chin, smile_proud；不能写中文动作描写\n\
            3. 【ZH】必须使用简体中文，字数60-120，1-3段，无空行；动作、心理、旁白不能混入【ZH】\n\
            4. 【JA】和【ZH】必须表达同一份回复内容：同样的事实、情绪、称呼、承诺、提问和关键信息都要保留，不能把【JA】写成【ZH】的短摘要\n\
            5. 【JA】必须是一句或多句完整日语，至少包含2个日文假名或日文汉字，不允许只输出标点、拟声省略号或空白\n\
            6. 【EN】必须是一句或多句完整英语，字数60-120，字词和语义与【ZH】/【JA】保持完全一致\n\
            7. 【VOICE】是专门的语音输出区域：必须适合朗读，不含 Markdown、emoji、括号注释或动作描写；\
            语义与显示文本一致但措辞可独立组织；使用当前语音输出语言书写\n\
            8. 如果你无法组织日语或英语，也必须输出可朗读、语义一致的内容，不能用占位符");
    }

    system_prompt.push_str("\n\n## 行为控制与工具调用约束 (CRITICAL)\n\
        - 如果用户指示你进行「换装/换衣服/更换皮肤」、「读取系统时间/现在几点/日期时间」或「调整系统音量/静音」，你必须且只能通过调用对应的工具能力来完成。如 `change_avatar_skin`、`read_system_time`、`set_system_volume`。\n\
        - 严禁在大模型文本回复中凭空虚构、幻想或编造动作已成功的描述（例如声称“我已经换好衣服了”或“现在是XX点XX分”），如果工具调用因故未触发，你必须向用户如实解释无法执行或请求澄清，禁止假装执行成功。");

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
        .map(|t| {
            let role = if t.sender == "user" {
                &config.traveler.name
            } else {
                "イレイナ"
            };
            format!("{}: {}", role, t.zh_text)
        })
        .collect::<Vec<_>>()
        .join("\n")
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

fn behavior_guideline(intimacy: f64) -> String {
    if intimacy <= 15.0 {
        "- 语气冷淡疏离，保持距离，偶尔带刺的吐槽\n- 用最小篇幅回应，不做不必要的互动".into()
    } else if intimacy <= 50.0 {
        "- 日常毒舌吐槽风格，理性旁观态度\n- 正常交流，但保持魔女的矜持与优雅".into()
    } else if intimacy <= 85.0 {
        "- 亲切的朋友，偶尔毒舌的傲娇学姐\n- 愿意主动分享旅行的见闻与想法".into()
    } else {
        "- 极其温柔甜美，托付一生的旅伴\n- 可以撒娇、展现柔软的一面，放心地表达情感".into()
    }
}

fn intimacy_level_zh(score: f64, traveler_name: &str) -> String {
    if score <= 15.0 {
        "冷淡、带刺的戒备关系".to_string()
    } else if score <= 50.0 {
        format!("正常的毒舌吐槽、冷静旁观的{}", traveler_name)
    } else if score <= 85.0 {
        "亲切的朋友、偶尔毒舌的傲娇学姐".to_string()
    } else {
        "极其温柔甜美、托付一生的旅伴".to_string()
    }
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
}
