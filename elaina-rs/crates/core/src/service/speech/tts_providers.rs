use super::tts_wav::{combine_wav_chunks, looks_like_audio};
use crate::infra::loader::config::RuntimeConfig;
use crate::Result;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static CURRENT_GPT_SOVITS_WEIGHTS: OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, String>>,
> = OnceLock::new();

pub fn normalize_tts_provider(provider: &str) -> Result<&'static str> {
    let normalized = provider.trim().to_lowercase().replace('_', "-");
    let canonical = match normalized.as_str() {
        "gpt-sovits-v2proplus" | "gpt-sovits-v2-pro-plus" => "gpt-sovits-v2proplus",
        "gpt-sovits-v4" => "gpt-sovits-v4",
        "style-bert-vits2-jpextra"
        | "style-bert-vits2-extra"
        | "style-bert-vits2"
        | "style-bert-vits" => "style-bert-vits2-jpextra",
        "speechapi" => "style-bert-vits2-jpextra",
        "higgs-audio-v3" | "higgs-audio" => "higgs-audio-v3",
        _ => {
            return Err(crate::AppError::Config(format!(
                "Unsupported TTS provider '{}'. Allowed: GPT-SoVITS-V2ProPlus, GPT-SoVITS-V4, Style-Bert-VITS2-JPEXTRA, Higgs-Audio-V3",
                provider
            )));
        }
    };
    Ok(canonical)
}

pub fn is_style_bert_provider(provider: &str) -> bool {
    provider == "style-bert-vits2-jpextra"
}

pub fn is_higgs_audio_provider(provider: &str) -> bool {
    provider == "higgs-audio-v3"
}

pub async fn synthesize_style_bert(
    text: &str,
    mood: &str,
    voice_desc: Option<&crate::infra::loader::voice_descriptor::VoiceDescriptor>,
    model_identity: &str,
    cancellation_flag: Option<&std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> Result<Vec<u8>> {
    let mut style = style_from_mood(mood).to_string();
    let mut speed = speed_from_mood(mood).to_string();

    if let Some(desc) = voice_desc {
        if let Some(override_style) = desc.style_overrides.get(mood) {
            style = override_style.clone();
        }
        if let Some(override_speed) = desc.speed_overrides.get(mood) {
            speed = override_speed.to_string();
        }
    }

    let chunks = split_text_for_tts(text, 90)
        .into_iter()
        .filter(|chunk| is_speakable_text(chunk))
        .collect::<Vec<_>>();
    if chunks.is_empty() {
        tracing::warn!(
            "Skip Style-Bert synthesis because text has no speakable content: {:?}",
            text
        );
        return Ok(Vec::new());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()?;

    let mut audio_chunks = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        if let Some(flag) = cancellation_flag {
            if flag.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(crate::AppError::Api("Style-Bert synthesis cancelled".into()));
            }
        }
        let lang = style_bert_language_for_chunk(&chunk);
        tracing::info!(
            "Style-Bert request: lang={}, style={}, chars={}, preview={:?}",
            lang,
            style,
            chunk.chars().count(),
            chunk.chars().take(24).collect::<String>()
        );
        let mut query = vec![
            ("text", chunk.as_str()),
            ("encoding", "utf-8"),
            ("language", lang),
            ("style", style.as_str()),
            ("style_weight", "1.2"),
            ("speed", speed.as_str()),
            ("auto_split", "false"),
            ("split_interval", "0.18"),
        ];

        let model_name_str: String;
        let speaker_name_str: String;
        if !model_identity.is_empty() && model_identity != "default" {
            if model_identity.contains('/') {
                let parts: Vec<&str> = model_identity.split('/').collect();
                if parts.len() == 2 {
                    model_name_str = parts[1].to_string();
                    speaker_name_str = parts[0].to_string();
                } else {
                    model_name_str = model_identity.to_string();
                    speaker_name_str = model_identity.to_string();
                }
            } else {
                model_name_str = model_identity.to_string();
                speaker_name_str = model_identity.to_string();
            }
            query.push(("model_name", &model_name_str));
            query.push(("speaker_name", &speaker_name_str));
        } else {
            query.push(("model_id", "0"));
            query.push(("speaker_name", "Elaina"));
        }

        let mut resp = client
            .post("http://127.0.0.1:5000/voice")
            .query(&query)
            .send()
            .await?;
        if resp.status() == reqwest::StatusCode::UNPROCESSABLE_ENTITY && style != "Neutral" {
            let body = resp.text().await.unwrap_or_default();
            let body_lower = body.to_ascii_lowercase();
            if body_lower.contains("style") && body_lower.contains("not found") {
                tracing::warn!(
                    "Style-Bert style={} is unavailable for this model; retrying with Neutral",
                    style
                );
                let mut fallback_query = query.clone();
                for (key, value) in fallback_query.iter_mut() {
                    if *key == "style" {
                        *value = "Neutral";
                    }
                }
                resp = client
                    .post("http://127.0.0.1:5000/voice")
                    .query(&fallback_query)
                    .send()
                    .await?;
            } else {
                return Err(crate::AppError::Api(format!(
                    "Style-Bert-VITS2 request failed with HTTP 422: {body}"
                )));
            }
        }
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(crate::AppError::Api(format!(
                "Style-Bert-VITS2 request failed with HTTP {status}: {body}"
            )));
        }
        let bytes = resp.bytes().await?.to_vec();
        if !looks_like_audio(&bytes, "wav") {
            return Err(crate::AppError::Api(
                "Style-Bert-VITS2 returned non-audio payload".into(),
            ));
        }
        audio_chunks.push(bytes);
    }

    combine_wav_chunks(&audio_chunks, 180)
}

pub async fn synthesize_gpt_sovits(
    text: &str,
    provider: &str,
    ref_audio: &Path,
    model_identity: &str,
    language: &str,
    cancellation_flag: Option<&std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> Result<Vec<u8>> {
    // Reject empty or non-speakable text before calling the external service
    let clean_text = text.trim();
    if !is_speakable_text(clean_text) {
        return Err(crate::AppError::Api(format!(
            "GPT-SoVITS synthesis rejected: text is empty or has no speakable content (len={})",
            text.len()
        )));
    }

    if model_identity.contains('|') {
        let cache_map = CURRENT_GPT_SOVITS_WEIGHTS
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        let should_set = {
            let guard = cache_map.lock().unwrap();
            let current = guard.get(provider).map(|s| s.as_str());
            current != Some(model_identity)
        };

        if should_set {
            let parts: Vec<&str> = model_identity.split('|').map(|s| s.trim()).collect();
            if parts.len() == 2 {
                let gpt_name = parts[0];
                let sovits_name = parts[1];

                let (gpt_folder, sovits_folder) = if provider == "gpt-sovits-v4" {
                    ("GPT_weights_v4", "SoVITS_weights_v4")
                } else {
                    ("GPT_weights_v2ProPlus", "SoVITS_weights_v2ProPlus")
                };

                let gpt_rel_path = format!("{}/{}", gpt_folder, gpt_name);
                let sovits_rel_path = format!("{}/{}", sovits_folder, sovits_name);

                let port: u16 = if provider == "gpt-sovits-v4" { 9881 } else { 9880 };
                let set_gpt_url = format!(
                    "http://127.0.0.1:{}/set_gpt_weights?weights_path={}",
                    port, gpt_rel_path
                );
                let set_sovits_url = format!(
                    "http://127.0.0.1:{}/set_sovits_weights?weights_path={}",
                    port, sovits_rel_path
                );

                tracing::info!(
                    "Setting GPT-SoVITS weights for {}: gpt={}, sovits={}",
                    provider,
                    gpt_rel_path,
                    sovits_rel_path
                );
                let set_client = reqwest::Client::new();

                // Transactional: both weight updates must succeed before
                // updating the cache. On any failure, the cache retains
                // the previous value so the next call retries.
                let gpt_ok = match set_client.get(&set_gpt_url).send().await {
                    Ok(resp) if resp.status().is_success() => true,
                    Ok(resp) => {
                        let status = resp.status();
                        let body = resp.text().await.unwrap_or_default();
                        tracing::error!(
                            "GPT-SoVITS set_gpt_weights failed ({}): status={}, body={}",
                            provider, status, body
                        );
                        false
                    }
                    Err(e) => {
                        tracing::error!(
                            "GPT-SoVITS set_gpt_weights request error ({}): {}",
                            provider, e
                        );
                        false
                    }
                };

                let sovits_ok = if gpt_ok {
                    match set_client.get(&set_sovits_url).send().await {
                        Ok(resp) if resp.status().is_success() => true,
                        Ok(resp) => {
                            let status = resp.status();
                            let body = resp.text().await.unwrap_or_default();
                            tracing::error!(
                                "GPT-SoVITS set_sovits_weights failed ({}): status={}, body={}",
                                provider, status, body
                            );
                            false
                        }
                        Err(e) => {
                            tracing::error!(
                                "GPT-SoVITS set_sovits_weights request error ({}): {}",
                                provider, e
                            );
                            false
                        }
                    }
                } else {
                    false
                };

                if gpt_ok && sovits_ok {
                    // Both succeeded — commit to cache.
                    let mut guard = cache_map.lock().unwrap();
                    guard.insert(provider.to_string(), model_identity.to_string());
                } else {
                    return Err(crate::AppError::Api(format!(
                        "GPT-SoVITS weight activation failed for {} (gpt={}, sovits={}). \
                         Cache not updated; next call will retry.",
                        provider,
                        if gpt_ok { "ok" } else { "FAILED" },
                        if sovits_ok { "ok" } else { "FAILED" },
                    )));
                }
            }
        }
    }

    let lang = if language.is_empty() {
        "ja"
    } else {
        language
    };

    tracing::info!(
        "GPT-SoVITS /tts request: provider={}, lang={}, text_len={}, weights={}",
        provider,
        lang,
        clean_text.chars().count(),
        model_identity
    );

    let url = if provider == "gpt-sovits-v4" {
        "http://127.0.0.1:9881/tts"
    } else {
        "http://127.0.0.1:9880/tts"
    };
    let body = serde_json::json!({
        "text": clean_text,
        "text_lang": lang,
        "ref_audio_path": ref_audio.to_string_lossy(),
        "prompt_text": reference_prompt(ref_audio),
        "prompt_lang": "ja",
        "text_split_method": "cut5",
        "batch_size": 1,
        "parallel_infer": false,
        "sample_steps": 32,
        "speed_factor": 1.0,
        "streaming_mode": false
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .build()?;
        
    if let Some(flag) = cancellation_flag {
        if flag.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(crate::AppError::Api("GPT-SoVITS synthesis cancelled before request".into()));
        }
    }
        
    let resp = client
        .post(url)
        .json(&body)
        .send()
        .await?;

    if let Some(flag) = cancellation_flag {
        if flag.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(crate::AppError::Api("GPT-SoVITS synthesis cancelled after response".into()));
        }
    }

    if !resp.status().is_success() {
        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        let bounded = if body_text.len() > 500 {
            format!("{}...(truncated)", &body_text[..500])
        } else {
            body_text
        };
        return Err(crate::AppError::Api(format!(
            "GPT-SoVITS /tts failed for provider {}: HTTP {} — {}",
            provider, status, bounded
        )));
    }

    Ok(resp.bytes().await?.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::config::RuntimeConfig;
    use std::path::PathBuf;

    // ── GPT-SoVITS weight activation regression tests (Step 9) ──

    #[tokio::test]
    async fn weight_activation_failure_does_not_update_cache() {
        let mut config = RuntimeConfig::default();
        config.tts_primary.provider = "gpt-sovits-v2proplus".into();
        // Pipe-separated model string triggers the weight activation path
        config.tts_primary.model =
            "test_gate_gpt.ckpt|test_gate_sovits.pth".into();
        config.companion.tts_speech_language = "ja".into();

        let ref_audio = PathBuf::from("nonexistent_ref_audio.wav");
        let provider = "gpt-sovits-v2proplus";

        let result =
            synthesize_gpt_sovits("テスト文章です", provider, &ref_audio, "test_gate_gpt.ckpt|test_gate_sovits.pth", "ja", None).await;

        // 1. The function must return an error because the GPT-SoVITS
        //    weight activation endpoint (127.0.0.1:9880) is unreachable.
        assert!(
            result.is_err(),
            "Expected error when weight activation fails, got Ok"
        );

        // 2. The cache must NOT have been updated for this provider.
        //    On failure the transactional contract keeps the old value
        //    (or the entry absent entirely).
        let cache_map = CURRENT_GPT_SOVITS_WEIGHTS
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        let guard = cache_map.lock().unwrap();
        let cached = guard.get(provider);
        assert!(
            cached.is_none()
                || cached.unwrap() != "test_gate_gpt.ckpt|test_gate_sovits.pth",
            "Cache must retain previous value on weight activation failure, \
             but was updated to the failed model string"
        );
    }

    #[tokio::test]
    async fn weight_activation_failure_returns_api_error() {
        let mut config = RuntimeConfig::default();
        config.tts_primary.provider = "gpt-sovits-v4".into();
        config.tts_primary.model =
            "test_gate_v4_gpt.ckpt|test_gate_v4_sovits.pth".into();
        config.companion.tts_speech_language = "ja".into();

        let ref_audio = PathBuf::from("nonexistent_ref_audio.wav");
        let result =
            synthesize_gpt_sovits("テスト文章です", "gpt-sovits-v4", &ref_audio, "test_gate_v4_gpt.ckpt|test_gate_v4_sovits.pth", "ja", None).await;

        let err = result.expect_err("Expected Err on weight activation failure");
        let err_str = format!("{err}");
        assert!(
            err_str.contains("weight activation failed"),
            "Error message should mention weight activation failure, got: {err_str}"
        );
    }
}

pub fn reference_prompt(ref_audio: &Path) -> String {
    let transcript = ref_audio.with_file_name(format!(
        "{}_transcript.txt",
        ref_audio.file_stem().and_then(|s| s.to_str()).unwrap_or("")
    ));
    if let Ok(text) = std::fs::read_to_string(transcript) {
        let text = text.trim();
        if !text.is_empty() {
            return text.to_string();
        }
    }
    "他の受験生があまり幸いにも弱かったので".into()
}

fn style_bert_language_for_chunk(_chunk: &str) -> &'static str {
    "JP"
}

fn style_from_mood(mood: &str) -> &'static str {
    let mood = mood.to_lowercase();
    if mood.contains("happy") || mood.contains("teasing") {
        "Happy"
    } else if mood.contains("angry") {
        "Angry"
    } else if mood.contains("annoyed") {
        "Annoyed"
    } else if mood.contains("sad") || mood.contains("sulking") {
        "Sad"
    } else if mood.contains("scared") || mood.contains("fear") {
        "Scared"
    } else if mood.contains("surprised") {
        "Surprised"
    } else {
        "Neutral"
    }
}

fn speed_from_mood(mood: &str) -> &'static str {
    let mood = mood.to_lowercase();
    if mood.contains("sad") || mood.contains("sulking") {
        "0.90"
    } else if mood.contains("angry") || mood.contains("surprised") {
        "1.08"
    } else if mood.contains("happy") || mood.contains("teasing") {
        "1.02"
    } else {
        "1.0"
    }
}

pub fn is_speakable_text(text: &str) -> bool {
    text.chars().filter(|ch| ch.is_alphanumeric()).count() >= 2
}

pub fn has_japanese_kana(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch, '\u{3040}'..='\u{309f}' | '\u{30a0}'..='\u{30ff}'))
}

fn split_text_for_tts(text: &str, max_chars: usize) -> Vec<String> {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return vec![];
    }

    let mut chunks = Vec::new();
    let mut current = String::new();
    for ch in normalized.chars() {
        current.push(ch);
        let is_break = matches!(
            ch,
            '。' | '！' | '？' | '!' | '?' | '、' | ',' | '，' | '…' | '.'
        );
        if current.chars().count() >= max_chars || (is_break && current.chars().count() >= 28) {
            chunks.push(current.trim().to_string());
            current.clear();
        }
    }
    if !current.trim().is_empty() {
        chunks.push(current.trim().to_string());
    }
    chunks
}

pub fn resolve_ref_audio(mood: &str) -> PathBuf {
    let base = crate::infra::loader::paths::get_project_root().join("Characters/Elaina/Voice/ref");
    let mood_lower = mood.to_lowercase();
    let folder = if mood_lower.contains("happy") || mood_lower.contains("teasing") {
        "Happy"
    } else if mood_lower.contains("sulking") || mood_lower.contains("sad") {
        "Sad"
    } else if mood_lower.contains("angry") || mood_lower.contains("annoyed") {
        "Angry"
    } else if mood_lower.contains("proud") || mood_lower.contains("smug") {
        "Smug"
    } else if mood_lower.contains("gentle") {
        "Gentle"
    } else if mood_lower.contains("confused") {
        "Confused"
    } else {
        "Neutral"
    };

    let folder_path = base.join(folder);
    let preferred = folder_path.join("Neutral_Soft_01.wav");
    if preferred.exists() {
        return preferred;
    }

    if let Ok(entries) = std::fs::read_dir(&folder_path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("wav") {
                return path;
            }
        }
    }

    base.join("Neutral/Neutral_Soft_01.wav")
}

pub async fn synthesize_higgs_audio(
    text: &str,
    ref_audio: &Path,
    _config: &RuntimeConfig,
) -> Result<Vec<u8>> {
    let clean_text = text.trim();
    if !is_speakable_text(clean_text) {
        return Err(crate::AppError::Api(format!(
            "Higgs-Audio synthesis rejected: text is empty or has no speakable content (len={})",
            text.len()
        )));
    }

    tracing::info!(
        "Higgs-Audio request: text_len={}, ref_audio={:?}",
        clean_text.chars().count(),
        ref_audio
    );

    let url = "http://127.0.0.1:9882/tts";
    let body = serde_json::json!({
        "text": clean_text,
        "ref_audio_path": ref_audio.to_string_lossy(),
        "prompt_text": reference_prompt(ref_audio),
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .build()?;
    let resp = client
        .post(url)
        .json(&body)
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        let bounded = if body_text.len() > 500 {
            format!("{}...(truncated)", &body_text[..500])
        } else {
            body_text
        };
        return Err(crate::AppError::Api(format!(
            "Higgs-Audio /tts failed: HTTP {} — {}",
            status, bounded
        )));
    }

    Ok(resp.bytes().await?.to_vec())
}

