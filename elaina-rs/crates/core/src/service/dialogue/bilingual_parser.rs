use regex::Regex;
use std::sync::LazyLock;

use crate::service::dialogue::reply_pipeline::parsed_reply::ParsedReply;
use crate::service::dialogue::reply_pipeline::sanitize_action::sanitize_action_text;
use crate::service::dialogue::reply_pipeline::validate_japanese::is_speakable_text;
pub type BilingualReply = ParsedReply;

/// Parse a complete LLM response into its JA/ZH/MOOD components.
/// Missing display-language regions stay empty instead of borrowing text from
/// another language.
pub fn parse_bilingual(raw: &str, target_voice_lang: &str) -> ParsedReply {
    // Extract MOOD
    let mood_re = LazyLock::new(|| Regex::new(r"【MOOD】\s*\n?([a-zA-Z\s]+)(【|\[|$)").unwrap());
    let mut mood = "Normal".to_string();
    let mut stripped = raw.to_string();
    if let Some(caps) = mood_re.captures(raw) {
        let m = caps.get(1).unwrap().as_str().trim();
        let allowed = [
            "Happy", "Teasing", "Sulking", "Angry", "Proud", "Normal", "Neutral",
        ];
        for a in &allowed {
            if a.eq_ignore_ascii_case(m) {
                mood = a.to_string();
                break;
            }
        }
        // Remove the MOOD block from the text
        stripped = mood_re.replace(raw, "$2").to_string();
    }

    let action_re = LazyLock::new(|| {
        Regex::new(r"【ACTION】\s*\n?([\s\S]*?)(【JA】|\[JA\]|JA:|JP:|【ZH】|\[ZH\]|ZH:|CN:|【EN】|\[EN\]|EN:|US:|$)")
            .unwrap()
    });
    let mut action_text = "none".to_string();
    if let Some(caps) = action_re.captures(&stripped) {
        action_text = sanitize_action_text(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
        stripped = action_re.replace(&stripped, "$2").to_string();
    }

    let mut ja = String::new();
    let mut zh = String::new();
    let mut en = String::new();
    let mut voice = String::new();

    // Layer 1: structural tag matching. Accept both legacy JA→ZH and
    // display-first ZH→JA order; streaming now prefers ZH first for Chinese UI.
    let language_tags = [
        ("【JA】", "ja"),
        ("[JA]", "ja"),
        ("JA:", "ja"),
        ("JP:", "ja"),
        ("日文:", "ja"),
        ("日语:", "ja"),
        ("【ZH】", "zh"),
        ("[ZH]", "zh"),
        ("ZH:", "zh"),
        ("CN:", "zh"),
        ("中文:", "zh"),
        ("国语:", "zh"),
        ("【EN】", "en"),
        ("[EN]", "en"),
        ("EN:", "en"),
        ("US:", "en"),
        ("英文:", "en"),
        ("英语:", "en"),
        ("【VOICE】", "voice"),
        ("[VOICE]", "voice"),
        ("VOICE:", "voice"),
    ];
    let mut positions: Vec<(usize, &str, &str)> = Vec::new();
    for (tag, region) in &language_tags {
        let mut start = 0;
        while let Some(pos) = stripped[start..].find(tag) {
            let abs = start + pos;
            positions.push((abs, *tag, *region));
            start = abs + tag.len();
        }
    }
    positions.sort_by_key(|(pos, _, _)| *pos);

    let mut current_region = "";
    let mut last_end = 0;
    for (pos, tag, region) in &positions {
        let text = &stripped[last_end..*pos];
        match current_region {
            "ja" => ja.push_str(text),
            "zh" => zh.push_str(text),
            "en" => en.push_str(text),
            "voice" => voice.push_str(text),
            _ => {}
        }
        current_region = region;
        last_end = pos + tag.len();
    }
    let remaining = &stripped[last_end..];
    match current_region {
        "ja" => ja.push_str(remaining),
        "zh" => zh.push_str(remaining),
        "en" => en.push_str(remaining),
        "voice" => voice.push_str(remaining),
        _ => {}
    }
    ja = ja.trim().to_string();
    zh = zh.trim().to_string();
    en = en.trim().to_string();
    voice = voice.trim().to_string();

    // Layer 2: two-paragraph heuristic
    if ja.is_empty() && zh.is_empty() && en.is_empty() {
        let paragraphs: Vec<&str> = stripped.split("\n\n").collect();
        if paragraphs.len() == 2 {
            let has_kana = |s: &str| s.chars().any(|c| ('\u{3040}'..='\u{309F}').contains(&c));
            if has_kana(paragraphs[0]) && !has_kana(paragraphs[1]) {
                ja = paragraphs[0].trim().to_string();
                zh = paragraphs[1].trim().to_string();
            } else if has_kana(paragraphs[1]) && !has_kana(paragraphs[0]) {
                ja = paragraphs[1].trim().to_string();
                zh = paragraphs[0].trim().to_string();
            }
        }
    }

    // Layer 3: raw text
    if ja.is_empty() && zh.is_empty() && en.is_empty() {
        let has_kana = stripped
            .chars()
            .any(|c| ('\u{3040}'..='\u{309F}').contains(&c));
        if has_kana {
            ja = stripped.trim().to_string();
        } else {
            zh = stripped.trim().to_string();
        }
    }

    if !is_speakable_text(&ja) {
        ja.clear();
    }
    if !is_speakable_text(&zh) {
        zh.clear();
    }
    if !is_speakable_text(&en) {
        en.clear();
    }

    // A mislabeled Japanese response must not reach the Chinese display field.
    // The threshold deliberately tolerates isolated kana in Chinese prose,
    // such as a character name, while rejecting Japanese-dominant passages.
    if looks_like_japanese(&zh) {
        zh.clear();
    }

    let voice_language = target_voice_lang.trim().to_lowercase();
    // Prefer explicit 【VOICE】 region when present and speakable.
    let voice_text = if is_speakable_text(&voice) {
        voice.clone()
    } else {
        match voice_language.as_str() {
            "zh" => {
                if zh.is_empty() {
                    ja.clone()
                } else {
                    zh.clone()
                }
            }
            "en" => {
                if en.is_empty() {
                    if !zh.is_empty() {
                        zh.clone()
                    } else {
                        ja.clone()
                    }
                } else {
                    en.clone()
                }
            }
            _ => {
                if ja.is_empty() {
                    zh.clone()
                } else {
                    ja.clone()
                }
            }
        }
    };
    let action_labels = action_text
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "none")
        .collect::<Vec<_>>();

    ParsedReply {
        display_zh: zh.clone(),
        display_ja: ja.clone(),
        display_en: en.clone(),
        voice_text,
        voice_language,
        mood,
        action_labels,
        raw: raw.to_string(),
        metadata: std::collections::HashMap::new(),
        ja_text: ja,
        zh_text: zh,
        action_text,
        origin: crate::interface::reply::TurnOrigin::Unknown,
        tool_executed: false,
    }
}

pub(super) fn looks_like_japanese(text: &str) -> bool {
    let mut kana = 0;
    let mut hiragana = 0;
    let mut han = 0;

    for ch in text.chars() {
        if matches!(ch, '\u{3040}'..='\u{309f}') {
            kana += 1;
            hiragana += 1;
        } else if matches!(
            ch,
            '\u{30a0}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{ff66}'..='\u{ff9f}'
        ) {
            kana += 1;
        } else if matches!(
            ch,
            '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        ) {
            han += 1;
        }
    }

    const GRAMMAR_MARKERS: &[&str] = &[
        "です",
        "ます",
        "でした",
        "ません",
        "ください",
        "ている",
        "でいる",
        "でしょう",
        "じゃない",
        "ではない",
        "だよ",
        "だね",
        "よね",
        "だ。",
        "だ！",
        "だ？",
    ];
    let has_japanese_grammar =
        hiragana >= 2 && GRAMMAR_MARKERS.iter().any(|marker| text.contains(marker));

    (kana >= 4 && kana > han) || has_japanese_grammar
}

// ── Streaming parser ───────────────────────────────────────────

pub struct BilingualStreamParser {
    buffer: String,
    ja_text: String,
    zh_text: String,
    en_text: String,
    action_text: String,
    mood_text: String,
    emitted_mood: Option<String>,
    emitted_action: Option<String>,
    last_zh_idx: usize,
    last_ja_idx: usize,
    last_en_idx: usize,
    zh_region_complete: bool,
}

impl BilingualStreamParser {
    pub fn new() -> Self {
        Self {
            buffer: String::new(),
            ja_text: String::new(),
            zh_text: String::new(),
            en_text: String::new(),
            action_text: String::new(),
            mood_text: String::new(),
            emitted_mood: None,
            emitted_action: None,
            last_zh_idx: 0,
            last_ja_idx: 0,
            last_en_idx: 0,
            zh_region_complete: false,
        }
    }

    /// Process a new chunk of raw text. Returns yielded events as Vec<(type, text)>.
    pub fn add_chunk(&mut self, chunk: &str) -> Vec<(String, String)> {
        self.buffer.push_str(chunk);
        self.reparse_buffer(true);
        let mut events = Vec::new();

        // Emit mood if detected
        if self.emitted_mood.is_none() && !self.mood_text.is_empty() {
            let mood = self.mood_text.trim().to_string();
            self.emitted_mood = Some(mood.clone());
            events.push(("mood".into(), mood));
        }
        if self.emitted_action.is_none() && !self.action_text.is_empty() {
            let action = sanitize_action_text(&self.action_text);
            if action != "none" {
                self.emitted_action = Some(action.clone());
                events.push(("action".into(), action));
            }
        }

        // A ZH region is buffered until its following tag arrives. This lets
        // us validate the whole language region before any mislabeled
        // Japanese text can reach the UI as a Chinese streaming token.
        if self.zh_region_complete {
            let zh_chars: Vec<char> = self.zh_text.chars().collect();
            if zh_chars.len() > self.last_zh_idx {
                let new_zh: String = zh_chars[self.last_zh_idx..].iter().collect();
                self.last_zh_idx = zh_chars.len();
                if is_speakable_text(&self.zh_text)
                    && !looks_like_japanese(&self.zh_text)
                    && !new_zh.is_empty()
                {
                    events.push(("zh_token".into(), new_zh));
                }
            }
        }

        // Emit new English text
        let en_chars: Vec<char> = self.en_text.chars().collect();
        if en_chars.len() > self.last_en_idx {
            let new_en: String = en_chars[self.last_en_idx..].iter().collect();
            self.last_en_idx = en_chars.len();
            if !new_en.is_empty() {
                events.push(("en_token".into(), new_en));
            }
        }

        // Emit complete Japanese sentences.
        // We only advance last_ja_idx past characters that formed a speakable
        // complete sentence. Unsent fragments stay in the buffer so they can
        // be matched when the next chunk provides the sentence-ending punctuation.
        let ja_chars: Vec<char> = self.ja_text.chars().collect();
        if ja_chars.len() > self.last_ja_idx {
            let base_idx = self.last_ja_idx;
            let new_ja: String = ja_chars[base_idx..].iter().collect();
            // Split by sentence-ending punctuation
            let sentence_re =
                LazyLock::new(|| Regex::new(r"([^。！？\.!\?]*[。！？\.!\?]+)").unwrap());
            for caps in sentence_re.captures_iter(&new_ja) {
                let full_match = caps.get(0).unwrap();
                let sentence = caps.get(1).unwrap().as_str().trim().to_string();
                if is_speakable_text(&sentence) {
                    // Advance past this sentence in absolute ja_text position
                    self.last_ja_idx = base_idx + full_match.end();
                    events.push(("ja_sentence".into(), sentence));
                }
            }
        }

        events
    }

    /// Finalize parsing. Return any remaining un-emitted content.
    pub fn finalize(&mut self) -> Vec<(String, String)> {
        self.reparse_buffer(false);
        let mut events = Vec::new();

        if self.emitted_mood.is_none() && !self.mood_text.is_empty() {
            let mood = self.mood_text.trim().to_string();
            events.push(("mood".into(), mood));
        }
        if self.emitted_action.is_none() && !self.action_text.is_empty() {
            let action = sanitize_action_text(&self.action_text);
            if action != "none" {
                events.push(("action".into(), action));
            }
        }

        let zh_chars: Vec<char> = self.zh_text.chars().collect();
        if zh_chars.len() > self.last_zh_idx {
            let new_zh: String = zh_chars[self.last_zh_idx..].iter().collect();
            self.last_zh_idx = zh_chars.len();
            if is_speakable_text(&self.zh_text)
                && !looks_like_japanese(&self.zh_text)
                && !new_zh.is_empty()
            {
                events.push(("zh_token".into(), new_zh));
            }
        }

        let en_chars: Vec<char> = self.en_text.chars().collect();
        if en_chars.len() > self.last_en_idx {
            let new_en: String = en_chars[self.last_en_idx..].iter().collect();
            if !new_en.is_empty() {
                events.push(("en_token".into(), new_en));
            }
        }

        events
    }

    /// Expose the raw text buffer for final bilingual re‑parse when the
    /// streaming parser produced an empty or punctuation‑only JA section.
    pub fn buffer(&self) -> String {
        self.buffer.clone()
    }

    fn reparse_buffer(&mut self, allow_partial: bool) {
        self.zh_region_complete = false;
        let tags = [
            ("【MOOD】", "mood"),
            ("[MOOD]", "mood"),
            ("【ACTION】", "action"),
            ("[ACTION]", "action"),
            ("【JA】", "ja"),
            ("[JA]", "ja"),
            ("【ZH】", "zh"),
            ("[ZH]", "zh"),
            ("【EN】", "en"),
            ("[EN]", "en"),
            ("JA:", "ja"),
            ("JP:", "ja"),
            ("ZH:", "zh"),
            ("CN:", "zh"),
            ("EN:", "en"),
            ("US:", "en"),
        ];

        // Find all tag positions
        let mut positions: Vec<(usize, &str, &str)> = Vec::new();
        for (tag, region) in &tags {
            let mut start = 0;
            while let Some(pos) = self.buffer[start..].find(tag) {
                let abs = start + pos;
                positions.push((abs, *tag, *region));
                start = abs + tag.len();
            }
        }
        positions.sort_by_key(|(p, _, _)| *p);

        if positions.is_empty() {
            return;
        }

        let mut ja = String::new();
        let mut zh = String::new();
        let mut en = String::new();
        let mut action = String::new();
        let mut mood = String::new();
        let mut current_region = "";
        let mut last_end = 0;

        for (pos, tag, region) in &positions {
            let text = &self.buffer[last_end..*pos];
            match current_region {
                "ja" => ja.push_str(text),
                "zh" => zh.push_str(text),
                "en" => en.push_str(text),
                "action" => action.push_str(text),
                "mood" => mood.push_str(text),
                _ => {}
            }
            current_region = region;
            last_end = pos + tag.len();
        }

        // Remaining text after last tag
        let remaining = &self.buffer[last_end..];
        let cleaned = if allow_partial {
            strip_partial_tag(remaining)
        } else {
            remaining.to_string()
        };
        match current_region {
            "ja" => ja.push_str(&cleaned),
            "zh" => zh.push_str(&cleaned),
            "en" => en.push_str(&cleaned),
            "action" => action.push_str(&cleaned),
            "mood" => mood.push_str(&cleaned),
            _ => {}
        }

        self.ja_text = ja;
        self.zh_text = zh;
        self.en_text = en;
        self.action_text = sanitize_action_text(&action);
        self.mood_text = mood.trim().to_string();
        let has_zh_region = positions.iter().any(|(_, _, region)| *region == "zh");
        self.zh_region_complete = has_zh_region && (!allow_partial || current_region != "zh");
    }
}

fn strip_partial_tag(s: &str) -> String {
    let possible_prefixes = [
        "【MOOD", "【JA", "【ZH", "【EN", "[MOOD", "[JA", "[ZH", "[EN", "JA:", "JP:", "ZH:", "CN:",
        "EN:", "US:", "日文:", "日语:", "中文:", "国语:", "英文:", "英语:",
    ];
    for prefix in &possible_prefixes {
        if s.ends_with(prefix) {
            return s[..s.len() - prefix.len()].to_string();
        }
        // Check partial prefix by char (not byte) boundaries
        for cp in 1..prefix.chars().count() {
            let partial: String = prefix.chars().take(cp).collect();
            if s.ends_with(&partial) {
                return s[..s.len() - partial.len()].to_string();
            }
        }
    }
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_standard_format() {
        let raw = "【MOOD】\nHappy\n【JA】\nこんにちは、旅人さん。\n【ZH】\n你好，旅行者。";
        let result = parse_bilingual(raw, "ja");
        assert_eq!(result.mood, "Happy");
        assert!(result.ja_text.contains("こんにちは"));
        assert!(result.zh_text.contains("你好"));
    }

    #[test]
    fn test_parse_display_first_format() {
        let raw = "【MOOD】\nHappy\n【ACTION】\nsmile\n【ZH】\n你好，旅行者。\n【JA】\nこんにちは、旅人さん。";
        let result = parse_bilingual(raw, "ja");

        assert_eq!(result.mood, "Happy");
        assert_eq!(result.action_text, "smile");
        assert!(result.zh_text.contains("你好"));
        assert!(result.ja_text.contains("こんにちは"));
    }

    #[test]
    fn japanese_only_tag_does_not_fill_chinese_display() {
        let raw = "【MOOD】\nNormal\n【JA】\nこんにちは、旅人さん。";
        let result = parse_bilingual(raw, "ja");

        assert_eq!(result.ja_text, "こんにちは、旅人さん。");
        assert!(result.zh_text.is_empty());
        assert_eq!(result.voice_text, "こんにちは、旅人さん。");
    }

    #[test]
    fn untagged_japanese_is_only_japanese() {
        let result = parse_bilingual("お疲れさまです。少し休みましょう。", "ja");

        assert_eq!(result.ja_text, "お疲れさまです。少し休みましょう。");
        assert!(result.zh_text.is_empty());
    }

    #[test]
    fn japanese_dominant_chinese_region_is_rejected() {
        let raw = "【ZH】\nおっと、疲れたなら私の肩に少し寄りかかってもいいですよ。\n【JA】\nおっと、疲れたなら休んでください。";
        let result = parse_bilingual(raw, "ja");

        assert!(result.zh_text.is_empty());
        assert!(result.ja_text.contains("休んでください"));
    }

    #[test]
    fn kanji_heavy_japanese_grammar_in_chinese_region_is_rejected() {
        let raw = "【ZH】\n本日は魔法学院休校です。\n【JA】\n本日は魔法学院休校です。";
        let result = parse_bilingual(raw, "ja");

        assert!(result.zh_text.is_empty());
        assert_eq!(result.ja_text, "本日は魔法学院休校です。");
    }

    #[test]
    fn chinese_with_incidental_kana_remains_chinese() {
        let raw = "【ZH】\n我喜欢《魔女の旅々》，也认识伊蕾娜（イレイナ）。";
        let result = parse_bilingual(raw, "ja");

        assert_eq!(
            result.zh_text,
            "我喜欢《魔女の旅々》，也认识伊蕾娜（イレイナ）。"
        );
        assert!(result.ja_text.is_empty());
    }

    #[test]
    fn test_parse_english_format() {
        let raw = "【MOOD】\nHappy\n【ZH】\n你好，旅行者。\n【JA】\nこんにちは。\n【EN】\nHello, traveler.";
        let result = parse_bilingual(raw, "en");
        assert_eq!(result.mood, "Happy");
        assert_eq!(result.display_en, "Hello, traveler.");
        assert_eq!(result.voice_language, "en");
        assert_eq!(result.voice_text, "Hello, traveler.");
    }

    #[test]
    fn test_stream_parser() {
        let mut parser = BilingualStreamParser::new();
        let events = parser.add_chunk("【MOOD】\nHappy\n【ZH】\n你好。\n【JA】\nこんにちは。");
        assert!(events.iter().any(|(t, _)| t == "mood"));
        assert!(events.iter().any(|(t, _)| t == "zh_token"));
    }

    #[test]
    fn stream_parser_holds_chinese_until_its_region_is_closed() {
        let mut parser = BilingualStreamParser::new();

        let first = parser.add_chunk("【ZH】\n你好，旅行者。\n【J");
        assert!(!first.iter().any(|(event, _)| event == "zh_token"));

        let second = parser.add_chunk("A】\nこんにちは、旅人さん。");
        let zh_events = second
            .iter()
            .filter(|(event, _)| event == "zh_token")
            .collect::<Vec<_>>();
        assert_eq!(zh_events.len(), 1);
        assert!(zh_events[0].1.contains("你好，旅行者。"));
    }

    #[test]
    fn stream_parser_never_emits_japanese_mislabeled_as_chinese() {
        let mut parser = BilingualStreamParser::new();
        let mut events = Vec::new();

        for chunk in [
            "【MOOD】\nNormal\n【ZH】\nおっと、疲れたなら",
            "私の肩に少し寄りかかってもいいですよ。\n【J",
            "A】\nおっと、疲れたなら休んでください。",
        ] {
            let chunk_events = parser.add_chunk(chunk);
            assert!(!chunk_events.iter().any(|(event, _)| event == "zh_token"));
            events.extend(chunk_events);
        }
        events.extend(parser.finalize());

        assert!(!events.iter().any(|(event, _)| event == "zh_token"));
        assert!(parse_bilingual(&parser.buffer(), "ja").zh_text.is_empty());
    }

    #[test]
    fn test_punctuation_only_ja_is_rejected() {
        let raw = "【MOOD】\nNormal\n【JA】\n。。。！\n【ZH】\n你好，旅行者。";
        let result = parse_bilingual(raw, "ja");
        assert!(result.ja_text.is_empty());
        assert!(result.zh_text.contains("你好"));
    }

    #[test]
    fn test_stream_parser_ignores_punctuation_only_ja() {
        let mut parser = BilingualStreamParser::new();
        let mut events = parser.add_chunk("【JA】\n。。。！\n【ZH】\n你好。");
        events.extend(parser.finalize());
        assert!(!events.iter().any(|(t, _)| t == "ja_sentence"));
        assert!(events.iter().any(|(t, _)| t == "zh_token"));
    }

    #[test]
    fn test_parse_action_block() {
        let raw = "【MOOD】\nProud\n【ACTION】\nraise_chin, smile_proud\n【JA】\nもちろんです。\n【ZH】\n当然。";
        let result = parse_bilingual(raw, "ja");
        assert_eq!(result.action_text, "raise_chin,smile_proud");
        assert!(result.ja_text.contains("もちろん"));
    }

    #[test]
    fn test_stream_parser_emits_action() {
        let mut parser = BilingualStreamParser::new();
        let events =
            parser.add_chunk("【ACTION】\nraise_chin\n【JA】\nもちろんです。\n【ZH】\n当然。");
        assert!(events
            .iter()
            .any(|(t, v)| t == "action" && v == "raise_chin"));
    }

    #[test]
    fn missing_ja_block_keeps_chinese_display_out_of_voice_text() {
        let raw = "【MOOD】\nNormal\n【ZH】\n你好，旅行者。";
        let mut result = parse_bilingual(raw, "ja");
        crate::service::dialogue::reply_pipeline::ReplyPipeline::new()
            .process(&mut result)
            .unwrap();

        assert!(result.voice_text.is_empty());
        assert!(result.display_zh.contains("你好"));
    }

    #[test]
    fn chinese_inside_ja_block_is_not_sent_to_voice_text() {
        let raw = "【MOOD】\nNormal\n【JA】\n你好，旅行者。\n【ZH】\n你好，旅行者。";
        let mut result = parse_bilingual(raw, "ja");
        crate::service::dialogue::reply_pipeline::ReplyPipeline::new()
            .process(&mut result)
            .unwrap();

        assert!(result.voice_text.is_empty());
    }

    #[test]
    fn unsafe_action_ids_are_sanitized() {
        let raw =
            "【ACTION】\nraise_chin; rm -rf /, smile/proud\n【JA】\nもちろんです。\n【ZH】\n当然。";
        let result = parse_bilingual(raw, "ja");

        assert_eq!(result.action_text, "raise_chinrm-rf,smileproud");
    }

    #[test]
    fn explicit_voice_tag_takes_priority_over_display_region() {
        let raw = "【MOOD】\nHappy\n【ZH】\n你好，旅行者！🎉\n【JA】\nこんにちは、旅人さん！\n【VOICE】\nこんにちは、旅人さん";
        let result = parse_bilingual(raw, "ja");

        assert_eq!(
            result.voice_text, "こんにちは、旅人さん",
            "VOICE region must take priority over display regions"
        );
        assert_eq!(result.display_zh, "你好，旅行者！🎉");
        assert_eq!(result.display_ja, "こんにちは、旅人さん！");
    }

    #[test]
    fn voice_region_falls_back_to_display_when_missing() {
        let raw = "【MOOD】\nNormal\n【ZH】\n你好\n【JA】\nこんにちは";
        let result = parse_bilingual(raw, "ja");

        assert_eq!(
            result.voice_text, "こんにちは",
            "Without VOICE region, voice_text derives from display region"
        );
    }
}
