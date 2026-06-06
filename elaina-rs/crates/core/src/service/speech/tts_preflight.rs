use crate::interface::platform::CapabilitySupportStatus;
use super::tts_service_manager::{TTS_SERVICES, TtsServiceSpec, PythonEnv};
use crate::infra::loader::paths::get_project_root;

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
            detail: format!("All local TTS engines passed preflight: {}", details.join("; ")),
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
            { engine_dir.join(format!("{}/Scripts/python.exe", relative_dir)) }
            #[cfg(not(target_os = "windows"))]
            { engine_dir.join(format!("{}/bin/python", relative_dir)) }
        }
        PythonEnv::SharedConda { env_name } => {
            #[cfg(target_os = "windows")]
            { root.join(format!(".conda/envs/{}/python.exe", env_name)) }
            #[cfg(not(target_os = "windows"))]
            { root.join(format!(".conda/envs/{}/bin/python", env_name)) }
        }
    };

    if !python_path.exists() {
        return Err(format!("Python executable not found at {}", python_path.display()));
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
        "gpt-sovits-v4" => {
            let v4_gpt = engine_dir.join("GPT_weights_v4");
            let v4_sovits = engine_dir.join("SoVITS_weights_v4");
            if !v4_gpt.is_dir() || !v4_sovits.is_dir() {
                return Err("Weights folder(s) for GPT-SoVITS V4 missing".into());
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
    RewriteRequired { reason: String, target_language: String },
    SkipEmpty { reason: String },
    SkipLanguageMismatch { reason: String },
    SkipMixedLanguage { reason: String },
}

pub fn validate_voice_text(text: &str, target_language: &str) -> VoiceTextValidationResult {
    let cleaned = clean_voice_text(text);
    if cleaned.trim().is_empty() {
        return VoiceTextValidationResult::SkipEmpty {
            reason: "tts.voice_text.empty".to_string(),
        };
    }

    let has_kana = has_japanese_kana(&cleaned);
    let has_han = has_cjk_ideographs(&cleaned);
    let has_latin = has_meaningful_latin_words(&cleaned);

    match target_language {
        "ja" => {
            if !has_kana {
                if has_han && !has_latin {
                    return VoiceTextValidationResult::RewriteRequired {
                        reason: "tts.voice_text.language_mismatch".to_string(),
                        target_language: "ja".to_string(),
                    };
                } else if has_latin && !has_han {
                    return VoiceTextValidationResult::RewriteRequired {
                        reason: "tts.voice_text.language_mismatch".to_string(),
                        target_language: "ja".to_string(),
                    };
                } else {
                    return VoiceTextValidationResult::RewriteRequired {
                        reason: "tts.voice_text.language_mismatch".to_string(),
                        target_language: "ja".to_string(),
                    };
                }
            }
            VoiceTextValidationResult::Ready(cleaned)
        }
        "zh" => {
            if has_kana {
                return VoiceTextValidationResult::RewriteRequired {
                    reason: "tts.voice_text.mixed_language".to_string(),
                    target_language: "zh".to_string(),
                };
            }
            if !has_han {
                return VoiceTextValidationResult::RewriteRequired {
                    reason: "tts.voice_text.language_mismatch".to_string(),
                    target_language: "zh".to_string(),
                };
            }
            VoiceTextValidationResult::Ready(cleaned)
        }
        "en" => {
            if has_kana || has_han {
                return VoiceTextValidationResult::RewriteRequired {
                    reason: "tts.voice_text.mixed_language".to_string(),
                    target_language: "en".to_string(),
                };
            }
            if !has_latin {
                return VoiceTextValidationResult::RewriteRequired {
                    reason: "tts.voice_text.language_mismatch".to_string(),
                    target_language: "en".to_string(),
                };
            }
            VoiceTextValidationResult::Ready(cleaned)
        }
        _ => {
            VoiceTextValidationResult::Ready(cleaned)
        }
    }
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
        if ((ch as u32) > 0x1F300 && (ch as u32) < 0x1FAFF) || ((ch as u32) >= 0x2600 && (ch as u32) <= 0x27BF) {
            continue;
        }
        cleaned.push(ch);
    }
    cleaned.trim().to_string()
}

pub fn has_japanese_kana(text: &str) -> bool {
    text.chars().any(|ch| matches!(ch, '\u{3040}'..='\u{309f}' | '\u{30a0}'..='\u{30ff}'))
}

pub fn has_cjk_ideographs(text: &str) -> bool {
    text.chars().any(|ch| matches!(ch, '\u{4e00}'..='\u{9fff}'))
}

pub fn has_meaningful_latin_words(text: &str) -> bool {
    text.chars().any(|ch| ch.is_ascii_alphabetic())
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
    fn test_validate_ja() {
        assert_eq!(validate_voice_text("おはよう", "ja"), VoiceTextValidationResult::Ready("おはよう".into()));
        if let VoiceTextValidationResult::RewriteRequired { target_language, .. } = validate_voice_text("你好", "ja") {
            assert_eq!(target_language, "ja");
        } else {
            panic!("Expected RewriteRequired");
        }
    }

    #[test]
    fn test_validate_zh() {
        assert_eq!(validate_voice_text("你好", "zh"), VoiceTextValidationResult::Ready("你好".into()));
        if let VoiceTextValidationResult::RewriteRequired { target_language, .. } = validate_voice_text("おはよう", "zh") {
            assert_eq!(target_language, "zh");
        } else {
            panic!("Expected RewriteRequired");
        }
    }

    #[test]
    fn test_validate_en() {
        assert_eq!(validate_voice_text("Hello there", "en"), VoiceTextValidationResult::Ready("Hello there".into()));
        if let VoiceTextValidationResult::RewriteRequired { target_language, .. } = validate_voice_text("你好 Hello", "en") {
            assert_eq!(target_language, "en");
        } else {
            panic!("Expected RewriteRequired");
        }
    }
}
