use crate::interface::platform::CapabilitySupportStatus;

pub fn check_tts_engines_preflight() -> CapabilitySupportStatus {
    CapabilitySupportStatus {
        status: "unsupported".to_string(),
        detail: "Local Python TTS engines have been removed; use a remote TTS API or native ONNX (elaina-tts-native).".to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "detail")]
pub enum VoiceTextValidationResult {
    Ready(String),
    RewriteRequired {
        reason: String,
        target_language: String,
    },
    SkipEmpty {
        reason: String,
    },
    SkipLanguageMismatch {
        reason: String,
    },
    SkipMixedLanguage {
        reason: String,
    },
}

#[derive(Debug, Default, PartialEq, Eq)]
struct ScriptProfile {
    han: usize,
    kana: usize,
    latin_letters: usize,
    latin_words: usize,
    has_non_acronym_latin: bool,
}

pub fn validate_voice_text(text: &str, target_language: &str) -> VoiceTextValidationResult {
    let cleaned = clean_voice_text(text);
    let profile = script_profile(&cleaned);
    if cleaned.trim().is_empty() || profile.han + profile.kana + profile.latin_letters == 0 {
        return VoiceTextValidationResult::SkipEmpty {
            reason: "tts.voice_text.empty".to_string(),
        };
    }

    match target_language {
        "ja" => {
            if profile.kana == 0 {
                return rewrite_required("tts.voice_text.language_mismatch", "ja");
            }
            if profile.han > profile.kana.saturating_mul(3)
                || has_disallowed_latin(&profile, profile.han + profile.kana)
            {
                return rewrite_required("tts.voice_text.mixed_language", "ja");
            }
            VoiceTextValidationResult::Ready(cleaned)
        }
        "zh" => {
            if profile.han == 0 {
                return rewrite_required("tts.voice_text.language_mismatch", "zh");
            }
            if profile.kana > 0 || has_disallowed_latin(&profile, profile.han) {
                return rewrite_required("tts.voice_text.mixed_language", "zh");
            }
            VoiceTextValidationResult::Ready(cleaned)
        }
        "en" => {
            if profile.latin_letters < 2 {
                return rewrite_required("tts.voice_text.language_mismatch", "en");
            }
            if profile.kana > 0 || profile.han > 0 {
                return rewrite_required("tts.voice_text.mixed_language", "en");
            }
            VoiceTextValidationResult::Ready(cleaned)
        }
        _ => VoiceTextValidationResult::SkipLanguageMismatch {
            reason: "tts.provider.unsupported_language".to_string(),
        },
    }
}

pub fn validate_rewritten_voice_text(
    text: &str,
    target_language: &str,
) -> VoiceTextValidationResult {
    match validate_voice_text(text, target_language) {
        VoiceTextValidationResult::RewriteRequired { reason, .. }
            if reason == "tts.voice_text.mixed_language" =>
        {
            VoiceTextValidationResult::SkipMixedLanguage { reason }
        }
        VoiceTextValidationResult::RewriteRequired { reason, .. } => {
            VoiceTextValidationResult::SkipLanguageMismatch { reason }
        }
        result => result,
    }
}

/// Permissive preflight validator for `kokoro-zh-native`: preserves mixed Chinese + English
/// RP prose, numerals, and expressive punctuation (`……`, `——`, `~`, `～`, quotes) while
/// stripping control/invisible characters and skipping only empty or punctuation-only strings.
pub fn validate_kokoro_zh_text(text: &str) -> VoiceTextValidationResult {
    let mut cleaned = String::with_capacity(text.len());
    let mut prev_ws = false;
    for ch in text.chars() {
        if ch == '\r' || ch == '\n' {
            if !cleaned.is_empty() && !cleaned.ends_with('\n') {
                cleaned.push('\n');
            }
            prev_ws = true;
            continue;
        }
        if ch.is_control()
            || matches!(
                ch,
                '\u{200b}'..='\u{200d}'
                    | '\u{fe0e}'..='\u{fe0f}'
                    | '\u{1f000}'..='\u{1faff}'
                    | '\u{2600}'..='\u{27bf}'
                    | '`'
                    | '*'
            )
        {
            continue;
        }
        if ch.is_whitespace() {
            if !cleaned.is_empty() && !prev_ws {
                cleaned.push(' ');
                prev_ws = true;
            }
            continue;
        }
        prev_ws = false;
        cleaned.push(ch);
    }
    let trimmed = cleaned.trim().to_string();
    if trimmed.is_empty() || !trimmed.chars().any(|ch| ch.is_alphanumeric()) {
        return VoiceTextValidationResult::SkipEmpty {
            reason: "tts.voice_text.empty".to_string(),
        };
    }
    VoiceTextValidationResult::Ready(trimmed)
}

fn rewrite_required(reason: &str, target_language: &str) -> VoiceTextValidationResult {
    VoiceTextValidationResult::RewriteRequired {
        reason: reason.to_string(),
        target_language: target_language.to_string(),
    }
}

fn has_disallowed_latin(profile: &ScriptProfile, target_units: usize) -> bool {
    if profile.latin_letters == 0 {
        return false;
    }

    if !profile.has_non_acronym_latin {
        return profile.latin_letters > 12
            || profile.latin_letters > target_units.saturating_mul(3);
    }

    profile.latin_words > 2
        || profile.latin_letters > 16
        || target_units < 8
        || profile.latin_letters > target_units
}

fn script_profile(text: &str) -> ScriptProfile {
    let mut profile = ScriptProfile::default();
    let mut latin_word = String::new();

    let finish_latin_word = |word: &mut String, profile: &mut ScriptProfile| {
        if word.is_empty() {
            return;
        }
        profile.latin_words += 1;
        let letters = word.chars().filter(|ch| ch.is_ascii_alphabetic());
        let letter_count = letters.clone().count();
        let acronym = letter_count >= 2
            && letter_count <= 8
            && letters.clone().all(|ch| ch.is_ascii_uppercase());
        if !acronym {
            profile.has_non_acronym_latin = true;
        }
        word.clear();
    };

    for ch in text.chars() {
        if is_han(ch) {
            finish_latin_word(&mut latin_word, &mut profile);
            profile.han += 1;
        } else if is_kana(ch) {
            finish_latin_word(&mut latin_word, &mut profile);
            profile.kana += 1;
        } else if ch.is_ascii_alphabetic() {
            profile.latin_letters += 1;
            latin_word.push(ch);
        } else if ch == '-' && !latin_word.is_empty() {
            latin_word.push(ch);
        } else {
            finish_latin_word(&mut latin_word, &mut profile);
        }
    }
    finish_latin_word(&mut latin_word, &mut profile);
    profile
}

mod text;
pub use text::clean_voice_text;

pub fn has_japanese_kana(text: &str) -> bool {
    text.chars().any(is_kana)
}

pub fn has_cjk_ideographs(text: &str) -> bool {
    text.chars().any(is_han)
}

pub fn has_meaningful_latin_words(text: &str) -> bool {
    script_profile(text).latin_letters >= 2
}

/// Detect the most likely spoken language of `text` by counting kana, CJK
/// ideographs, and Latin letters.  Returns "ja" when kana are present, "zh"
/// when Han ideographs dominate, "en" when Latin letters form words, and "ja"
/// as a safe default otherwise (Elaina is a Japanese-speaking character).
pub fn detect_text_language(text: &str) -> &str {
    let profile = script_profile(text);
    if profile.kana > 0 {
        "ja"
    } else if profile.han > 0 {
        "zh"
    } else if profile.latin_letters >= 2 {
        "en"
    } else {
        "ja"
    }
}

fn is_kana(ch: char) -> bool {
    matches!(
        ch,
        '\u{3040}'..='\u{309f}'
            | '\u{30a0}'..='\u{30ff}'
            | '\u{31f0}'..='\u{31ff}'
            | '\u{ff66}'..='\u{ff9f}'
    )
}

fn is_han(ch: char) -> bool {
    matches!(
        ch,
        '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_language_validation_table() {
        let ready = [
            ("おはようございます。", "ja"),
            ("今日はAIについて話します。", "ja"),
            ("これは Major の動作確認です。", "ja"),
            ("次の Highlights を一緒に確認しましょう。", "ja"),
            ("你好，今天聊聊AI。", "zh"),
            ("Hello there, Elaina.", "en"),
            ("Version 4 is ready.", "en"),
            ("你好 😊", "zh"),
            ("こんにちは (^_^)", "ja"),
        ];
        for (text, language) in ready {
            assert!(
                matches!(
                    validate_voice_text(text, language),
                    VoiceTextValidationResult::Ready(_)
                ),
                "expected ready: {language} {text:?}"
            );
        }

        let rewrite = [
            ("你好世界", "ja", "tts.voice_text.language_mismatch"),
            ("你好世界は", "ja", "tts.voice_text.mixed_language"),
            ("Hello こんにちは", "ja", "tts.voice_text.mixed_language"),
            (
                "Major Highlights Agent Output こんにちは",
                "ja",
                "tts.voice_text.mixed_language",
            ),
            ("Hello 你好", "zh", "tts.voice_text.mixed_language"),
            ("おはよう", "zh", "tts.voice_text.language_mismatch"),
            ("你好 Hello", "en", "tts.voice_text.mixed_language"),
            ("こんにちは", "en", "tts.voice_text.language_mismatch"),
            ("Elaina", "zh", "tts.voice_text.language_mismatch"),
        ];
        for (text, language, expected_reason) in rewrite {
            match validate_voice_text(text, language) {
                VoiceTextValidationResult::RewriteRequired {
                    reason,
                    target_language,
                } => {
                    assert_eq!(reason, expected_reason);
                    assert_eq!(target_language, language);
                }
                result => panic!("expected rewrite for {language} {text:?}, got {result:?}"),
            }
        }
    }

    #[test]
    fn rewritten_text_is_skipped_after_second_validation_failure() {
        assert!(matches!(
            validate_rewritten_voice_text("Hello 你好", "zh"),
            VoiceTextValidationResult::SkipMixedLanguage { .. }
        ));
        assert!(matches!(
            validate_rewritten_voice_text("Hello", "ja"),
            VoiceTextValidationResult::SkipLanguageMismatch { .. }
        ));
    }

    #[test]
    fn japanese_dominant_text_allows_bounded_latin_terms() {
        for text in [
            "これは Major の動作確認です。",
            "次の Highlights を一緒に確認しましょう。",
            "Agent の結果を確認してから続きを話しましょう。",
        ] {
            assert!(
                matches!(
                    validate_voice_text(text, "ja"),
                    VoiceTextValidationResult::Ready(_)
                ),
                "expected bounded Latin term to remain speakable: {text:?}"
            );
        }
    }

    #[test]
    fn latin_heavy_japanese_candidate_still_requires_rewrite() {
        for text in [
            "Hello こんにちは",
            "Major Highlights Agent Output こんにちは",
            "Visual Studio Code Agent Highlights を確認します。",
        ] {
            assert!(
                matches!(
                    validate_voice_text(text, "ja"),
                    VoiceTextValidationResult::RewriteRequired { .. }
                ),
                "expected Latin-heavy candidate to require rewrite: {text:?}"
            );
        }
    }
}
