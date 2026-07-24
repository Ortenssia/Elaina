use super::tts_service_manager::{PythonEnv, TtsServiceSpec, TTS_SERVICES};
use crate::infra::loader::paths::get_project_root;
use crate::interface::platform::CapabilitySupportStatus;

pub fn check_tts_engines_preflight() -> CapabilitySupportStatus {
    let mut details = Vec::new();
    let mut supported_count = 0;
    let mut total_count = 0;

    for spec in TTS_SERVICES {
        total_count += 1;
        match check_single_engine(spec) {
            Ok(_) => {
                supported_count += 1;
                details.push(format!("{}: OK", spec.label));
            }
            Err(err) => {
                details.push(format!("{}: Failed ({})", spec.label, err));
            }
        }
    }

    if supported_count == total_count {
        CapabilitySupportStatus {
            status: "supported".to_string(),
            detail: format!(
                "All local TTS engines passed preflight: {}",
                details.join("; ")
            ),
        }
    } else if supported_count > 0 {
        CapabilitySupportStatus {
            status: "degraded".to_string(),
            detail: format!("Some engines missing: {}", details.join("; ")),
        }
    } else {
        CapabilitySupportStatus {
            status: "unsupported".to_string(),
            detail: format!("No local TTS engines available: {}", details.join("; ")),
        }
    }
}

fn check_single_engine(spec: &TtsServiceSpec) -> Result<(), String> {
    let root = get_project_root();
    let engine_dir = root.join(spec.working_dir_rel);
    if !engine_dir.is_dir() {
        return Err("Engine directory not found".into());
    }

    // Resolve python path
    let python_path = match &spec.env_type {
        PythonEnv::LocalVenv { relative_dir } => {
            #[cfg(target_os = "windows")]
            {
                engine_dir.join(format!("{}/Scripts/python.exe", relative_dir))
            }
            #[cfg(not(target_os = "windows"))]
            {
                engine_dir.join(format!("{}/bin/python", relative_dir))
            }
        }
        PythonEnv::SharedConda { env_name } => {
            #[cfg(target_os = "windows")]
            {
                root.join(format!(".conda/envs/{}/python.exe", env_name))
            }
            #[cfg(not(target_os = "windows"))]
            {
                root.join(format!(".conda/envs/{}/bin/python", env_name))
            }
        }
    };

    if !python_path.exists() {
        return Err(format!(
            "Python executable not found at {}",
            python_path.display()
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = std::fs::metadata(&python_path) {
            if metadata.permissions().mode() & 0o111 == 0 {
                return Err("Python executable lacks execution permissions".into());
            }
        }
    }

    // Check model files
    match spec.id {
        "style-bert-vits2-jpextra" => {
            let sb_assets = engine_dir.join("model_assets");
            if !sb_assets.is_dir() {
                return Err("model_assets folder missing".into());
            }
        }
        "gpt-sovits-v2proplus" => {
            let v2_gpt = engine_dir.join("GPT_weights_v2ProPlus");
            let v2_sovits = engine_dir.join("SoVITS_weights_v2ProPlus");
            if !v2_gpt.is_dir() || !v2_sovits.is_dir() {
                return Err("Weights folder(s) for GPT-SoVITS V2 Pro Plus missing".into());
            }
        }
        _ => {}
    }

    Ok(())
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

pub fn clean_voice_text(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    let mut in_bracket = false;
    for ch in text.chars() {
        match ch {
            '*' | '~' | '`' => continue,
            '(' | '（' | '[' | '【' | '<' => {
                in_bracket = true;
                continue;
            }
            ')' | '）' | ']' | '】' | '>' => {
                in_bracket = false;
                continue;
            }
            _ => {}
        }
        if in_bracket {
            continue;
        }
        if ((ch as u32) > 0x1F300 && (ch as u32) < 0x1FAFF)
            || ((ch as u32) >= 0x2600 && (ch as u32) <= 0x27BF)
        {
            continue;
        }
        cleaned.push(ch);
    }
    cleaned.trim().to_string()
}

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
    fn test_clean_voice_text() {
        assert_eq!(clean_voice_text("Hello *world*"), "Hello world");
        assert_eq!(clean_voice_text("Smile 😊"), "Smile");
        assert_eq!(clean_voice_text("（laughing）Yes!"), "Yes!");
    }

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

    #[test]
    fn unsupported_language_is_skipped() {
        assert!(matches!(
            validate_voice_text("Bonjour", "fr"),
            VoiceTextValidationResult::SkipLanguageMismatch { .. }
        ));
    }

    #[test]
    fn emotion_decoration_stripped_from_voice_text() {
        // Emoji should be stripped (double space where emoji was)
        let cleaned = clean_voice_text("你好 😊 世界");
        assert_eq!(cleaned, "你好  世界");

        // Kaomoji in parentheses should be stripped entirely
        // (double space remains where the bracket content was removed)
        let cleaned = clean_voice_text("おはよう (^_^) 元気？");
        assert_eq!(cleaned, "おはよう  元気？");

        // Fullwidth bracket kaomoji should be stripped
        // (no space left between the adjacent words and bracket)
        let cleaned = clean_voice_text("Hello world（笑）today");
        assert_eq!(cleaned, "Hello worldtoday");

        // Asterisks are stripped but text inside them remains
        let cleaned = clean_voice_text("Hello *grins* world");
        assert_eq!(cleaned, "Hello grins world");
    }

    #[test]
    fn preflight_accepts_chinese_for_zh_mode() {
        assert!(matches!(
            validate_voice_text("你好，今天聊聊AI。", "zh"),
            VoiceTextValidationResult::Ready(_)
        ));
    }

    #[test]
    fn preflight_accepts_english_for_en_mode() {
        assert!(matches!(
            validate_voice_text("Hello there, how are you today?", "en"),
            VoiceTextValidationResult::Ready(_)
        ));
    }

    #[test]
    fn japanese_still_requires_kana() {
        // Pure Chinese text in ja mode should trigger rewrite
        assert!(matches!(
            validate_voice_text("你好世界", "ja"),
            VoiceTextValidationResult::RewriteRequired { .. }
        ));
    }
}
