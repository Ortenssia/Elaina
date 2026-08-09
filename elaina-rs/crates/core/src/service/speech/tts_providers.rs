use super::tts_wav::{combine_wav_chunks, combine_wav_chunks_with_pauses, looks_like_audio};
use crate::interface::{StyleBertVoiceTuning, VoiceDescriptor};
use crate::Result;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static CURRENT_GPT_SOVITS_WEIGHTS: OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, String>>,
> = OnceLock::new();
static GPT_SOVITS_TRANSITION_LOCKS: OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
> = OnceLock::new();
static STYLE_BERT_CLIENT: OnceLock<std::result::Result<reqwest::Client, String>> = OnceLock::new();
static STYLE_BERT_STYLE_CACHE: OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, String>>,
> = OnceLock::new();

fn style_bert_client() -> Result<reqwest::Client> {
    match STYLE_BERT_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .build()
            .map_err(|error| error.to_string())
    }) {
        Ok(client) => Ok(client.clone()),
        Err(error) => Err(crate::AppError::Api(format!(
            "Failed to initialize Style-Bert HTTP client: {error}"
        ))),
    }
}

pub fn normalize_tts_provider(provider: &str) -> Result<&'static str> {
    let normalized = provider.trim().to_lowercase().replace('_', "-");
    let canonical = match normalized.as_str() {
        "gpt-sovits-v2proplus" | "gpt-sovits-v2-pro-plus" => "gpt-sovits-v2proplus",
        "style-bert-vits2-jpextra"
        | "style-bert-vits2-extra"
        | "style-bert-vits2"
        | "style-bert-vits" => "style-bert-vits2-jpextra",
        _ => {
            return Err(crate::AppError::Config(format!(
                "Unsupported TTS provider '{}'. Allowed: GPT-SoVITS-V2ProPlus, Style-Bert-VITS2-JPEXTRA",
                provider
            )));
        }
    };
    Ok(canonical)
}

pub fn is_style_bert_provider(provider: &str) -> bool {
    provider == "style-bert-vits2-jpextra"
}

pub async fn prewarm_style_bert(model_identity: &str) -> Result<()> {
    let client = style_bert_client()?;
    let resolved = resolve_style_bert_style(&client, model_identity, "Neutral").await;
    tracing::info!(model = model_identity, style = %resolved, "Style-Bert capability cache prewarmed");
    Ok(())
}

pub async fn synthesize_style_bert(
    text: &str,
    mood: &str,
    voice_desc: Option<&VoiceDescriptor>,
    model_identity: &str,
    cancellation_flag: Option<&std::sync::Arc<std::sync::atomic::AtomicBool>>,
    outfit_speed: Option<f64>,
    outfit_style_weight: Option<f64>,
    outfit_tuning: Option<StyleBertVoiceTuning>,
) -> Result<Vec<u8>> {
    let requested_style = style_from_mood(mood).to_string();
    let mut style = requested_style.clone();
    let mut speed = speed_from_mood(mood).to_string();

    if let Some(desc) = voice_desc {
        if let Some(override_style) = desc.style_overrides.get(mood) {
            style = override_style.clone();
        }
        if let Some(override_speed) = desc.speed_overrides.get(mood) {
            speed = override_speed.to_string();
        }
    }
    if let Some(ospeed) = outfit_speed {
        let base: f64 = speed.parse().unwrap_or(1.0);
        let merged = (base + ospeed - 1.0).clamp(0.75, 1.25);
        speed = format!("{:.4}", merged);
    }

    let style_weight =
        outfit_style_weight.map_or("1.2".to_string(), |w| format!("{:.2}", w.clamp(0.0, 2.0)));
    let (length, rhythm_variation, voice_variation, pause_variation) =
        style_bert_request_values(&speed, outfit_tuning);

    let prosody_segments = plan_style_bert_prosody(text, 90, outfit_tuning);
    if prosody_segments.is_empty() {
        tracing::warn!(
            "Skip Style-Bert synthesis because text has no speakable content: {:?}",
            text
        );
        return Ok(Vec::new());
    }

    let client = style_bert_client()?;
    let requested_style = style;
    let mut style = resolve_style_bert_style(&client, model_identity, &requested_style).await;
    if style != requested_style {
        tracing::info!(
            "Style-Bert model does not expose requested style={}; using supported style={}",
            requested_style,
            style
        );
    }

    let mut audio_chunks = Vec::with_capacity(prosody_segments.len());
    for segment in &prosody_segments {
        let chunk = &segment.text;
        if let Some(flag) = cancellation_flag {
            if flag.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(crate::AppError::Api(
                    "Style-Bert synthesis cancelled".into(),
                ));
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
            ("style_weight", style_weight.as_str()),
            ("length", length.as_str()),
            ("sdp_ratio", rhythm_variation.as_str()),
            ("noise", voice_variation.as_str()),
            ("noisew", pause_variation.as_str()),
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
                style = "Neutral".to_string();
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

    let pauses_after_ms = prosody_segments
        .iter()
        .map(|segment| segment.pause_after_ms)
        .collect::<Vec<_>>();
    combine_wav_chunks_with_pauses(&audio_chunks, &pauses_after_ms)
}

async fn resolve_style_bert_style(
    client: &reqwest::Client,
    model_identity: &str,
    requested_style: &str,
) -> String {
    let cache_key = format!(
        "{}\0{}",
        model_identity,
        requested_style.to_ascii_lowercase()
    );
    let cache = STYLE_BERT_STYLE_CACHE
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Some(style) = cache.lock().unwrap().get(&cache_key).cloned() {
        return style;
    }
    let response = match client.get("http://127.0.0.1:5000/models/info").send().await {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            tracing::debug!(
                "Style-Bert model capability query returned HTTP {}; preserving requested style={}",
                response.status(),
                requested_style
            );
            return requested_style.to_string();
        }
        Err(error) => {
            tracing::debug!(
                "Style-Bert model capability query failed: {}; preserving requested style={}",
                error,
                requested_style
            );
            return requested_style.to_string();
        }
    };

    match response.json::<serde_json::Value>().await {
        Ok(models_info) => {
            let resolved =
                resolve_style_bert_style_from_models(&models_info, model_identity, requested_style)
                    .unwrap_or_else(|| requested_style.to_string());
            cache.lock().unwrap().insert(cache_key, resolved.clone());
            resolved
        }
        Err(error) => {
            tracing::debug!(
                "Style-Bert model capability response was invalid: {}; preserving requested style={}",
                error,
                requested_style
            );
            requested_style.to_string()
        }
    }
}

fn resolve_style_bert_style_from_models(
    models_info: &serde_json::Value,
    model_identity: &str,
    requested_style: &str,
) -> Option<String> {
    let models = models_info.as_object()?;
    let model = if model_identity.is_empty() || model_identity == "default" {
        models.get("0")
    } else {
        let model_name = model_identity
            .rsplit_once('/')
            .map(|(_, name)| name)
            .unwrap_or(model_identity);
        models.values().find(|model| {
            model
                .get("model_path")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|path| style_bert_model_path_matches(path, model_name))
        })
    }?;

    let styles = model.get("style2id")?.as_object()?;
    if let Some((style, _)) = styles
        .iter()
        .find(|(style, _)| style.eq_ignore_ascii_case(requested_style))
    {
        return Some(style.clone());
    }
    if let Some((style, _)) = styles
        .iter()
        .find(|(style, _)| style.eq_ignore_ascii_case("Neutral"))
    {
        return Some(style.clone());
    }

    let mut supported = styles.keys().cloned().collect::<Vec<_>>();
    supported.sort();
    supported.into_iter().next()
}

fn style_bert_model_path_matches(model_path: &str, model_name: &str) -> bool {
    let filename = model_path.rsplit(['/', '\\']).next().unwrap_or(model_path);
    let stem = filename
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(filename);
    let parent = model_path
        .trim_end_matches(filename)
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("");
    stem == model_name || parent == model_name
}

pub async fn synthesize_gpt_sovits(
    text: &str,
    provider: &str,
    ref_audio: &Path,
    model_identity: &str,
    language: &str,
    cancellation_flag: Option<&std::sync::Arc<std::sync::atomic::AtomicBool>>,
    outfit_speed: Option<f64>,
) -> Result<Vec<u8>> {
    // ── Step 1: Server health pre-check ──
    // Avoid blind weight-loading attempts against a dead server.
    if !crate::service::speech::tts_service_manager::is_port_online(9880) {
        tracing::warn!("GPT-SoVITS server unreachable at port 9880.");
        return Err(crate::AppError::Api(
            "GPT-SoVITS service is not reachable (port 9880). \
             Please start the service in Settings > TTS."
                .into(),
        ));
    }

    let clean_text = text.trim();
    let lang = if language.is_empty() { "ja" } else { language };

    // ── Step 3: Validate reference audio before synthesis ──
    let ref_size = std::fs::metadata(ref_audio).map(|m| m.len()).unwrap_or(0);
    if ref_size < 1024 {
        return Err(crate::AppError::Api(format!(
            "Reference audio at {} is missing or too small ({} bytes). \
             Please check Characters/Elaina/Voice/ref/.",
            ref_audio.display(),
            ref_size
        )));
    }
    let transcript_path = ref_audio.with_file_name(format!(
        "{}_transcript.txt",
        ref_audio.file_stem().and_then(|s| s.to_str()).unwrap_or("")
    ));
    if !transcript_path.exists() {
        tracing::warn!(
            "Transcript file missing for ref audio {}: using default prompt. \
             Create {} for better synthesis quality.",
            ref_audio.display(),
            transcript_path.display()
        );
    }

    // ── Step 5: Sentence-based chunking with 200-char upper limit ──
    let chunks = split_text_for_tts(clean_text, 200)
        .into_iter()
        .filter(|chunk| {
            if !is_speakable_text(chunk) {
                return false;
            }
            // For Japanese-language chunks, require at least some kana.
            // For Chinese/English chunks, no kana check needed.
            let chunk_lang = detect_chunk_language(chunk, lang);
            if chunk_lang == "ja"
                && !chunk.chars().any(|c| {
                    matches!(c,
                        '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}'
                        | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9F}'
                    )
                })
            {
                return false;
            }
            true
        })
        .collect::<Vec<_>>();

    if chunks.is_empty() {
        tracing::warn!(
            "Skip GPT-SoVITS synthesis because text has no valid speakable content: {:?}",
            text
        );
        return Ok(Vec::new());
    }

    let base_url = "http://127.0.0.1:9880";
    ensure_gpt_sovits_weights(provider, model_identity, base_url).await?;

    // ── Step 6: Extended HTTP timeout (180s for GPT-SoVITS) ──
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(180))
        .build()?;

    let mut audio_chunks = Vec::with_capacity(chunks.len());
    let url = format!("{base_url}/tts");

    for chunk in chunks {
        if let Some(flag) = cancellation_flag {
            if flag.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(crate::AppError::Api(
                    "GPT-SoVITS synthesis cancelled before request".into(),
                ));
            }
        }

        let chunk_lang = detect_chunk_language(&chunk, lang);
        tracing::info!(
            "GPT-SoVITS /tts request: provider={}, configured_lang={}, chunk_lang={}, text_len={}, weights={}, preview={:?}",
            provider,
            lang,
            chunk_lang,
            chunk.chars().count(),
            model_identity,
            chunk.chars().take(24).collect::<String>()
        );

        // ⚠️ CRITICAL INVARIANT: prompt_lang and prompt_text MUST match the spoken
        // language of ref_audio, NOT the target synthesis language (text_lang).
        //
        // GPT-SoVITS uses prompt_lang + prompt_text to perform timbre extraction
        // from ref_audio. If prompt_lang doesn't match the actual audio content,
        // the timbre extraction fails and output quality degrades catastrophically.
        //
        // Since all reference audio for Elaina is Japanese:
        //   prompt_lang  = "ja"          (ALWAYS, regardless of text_lang)
        //   prompt_text  = Japanese transcript of ref_audio
        //   text_lang    = varies ("ja", "zh", "en") per chunk content
        //
        // Do NOT change prompt_lang to track text_lang or tts_speech_language.
        // See Design Decision D-3 in the repair plan for rationale.
        let body = serde_json::json!({
            "text": chunk,
            "text_lang": chunk_lang,
            "ref_audio_path": ref_audio.to_string_lossy(),
            "prompt_text": reference_prompt(ref_audio),
            "prompt_lang": "ja",
            "text_split_method": "cut5",
            "batch_size": 1,
            "parallel_infer": false,
            "sample_steps": 32,
            "speed_factor": outfit_speed.map(|s| s.clamp(0.75, 1.25)).unwrap_or(1.0),
            "streaming_mode": false
        });

        let resp = client.post(&url).json(&body).send().await?;

        if let Some(flag) = cancellation_flag {
            if flag.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(crate::AppError::Api(
                    "GPT-SoVITS synthesis cancelled after response".into(),
                ));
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

        let bytes = resp.bytes().await?.to_vec();
        if !looks_like_audio(&bytes, "wav") {
            return Err(crate::AppError::Api(
                "GPT-SoVITS returned non-audio payload".into(),
            ));
        }
        audio_chunks.push(bytes);
    }

    combine_wav_chunks(&audio_chunks, 180)
}

fn gpt_sovits_transition_lock(provider: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    let locks = GPT_SOVITS_TRANSITION_LOCKS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = locks.lock().unwrap();
    guard
        .entry(provider.to_string())
        .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

async fn ensure_gpt_sovits_weights(
    provider: &str,
    model_identity: &str,
    base_url: &str,
) -> Result<()> {
    if !model_identity.contains('|') {
        return Err(crate::AppError::Config(format!(
            "GPT-SoVITS provider '{provider}' requires an explicit 'GPT.ckpt | SoVITS.pth' model pair"
        )));
    }

    let transition_lock = gpt_sovits_transition_lock(provider);
    let _transition_guard = transition_lock.lock().await;
    let cache_map = CURRENT_GPT_SOVITS_WEIGHTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if cache_map
        .lock()
        .unwrap()
        .get(provider)
        .is_some_and(|current| current == model_identity)
    {
        return Ok(());
    }

    let parts: Vec<&str> = model_identity.split('|').map(str::trim).collect();
    if parts.len() != 2 || parts.iter().any(|part| part.is_empty()) {
        return Err(crate::AppError::Config(format!(
            "GPT-SoVITS model identity for '{provider}' must contain one GPT and one SoVITS weight"
        )));
    }

    let (gpt_folder, sovits_folder) = ("GPT_weights_v2ProPlus", "SoVITS_weights_v2ProPlus");
    let gpt_rel_path = format!("{}/{}", gpt_folder, parts[0]);
    let sovits_rel_path = format!("{}/{}", sovits_folder, parts[1]);

    // Log whether weight files exist on disk for diagnostics.
    // Path must match TTS_SERVICES working_dir_rel for gpt-sovits-v2proplus.
    let root = crate::infra::loader::paths::get_project_root();
    let engine_dir = root.join("Voice").join("Engines").join("GPT-SoVITS");
    let gpt_disk = engine_dir.join(&gpt_rel_path);
    let sovits_disk = engine_dir.join(&sovits_rel_path);
    let previous_loaded = cache_map.lock().unwrap().get(provider).cloned();

    tracing::info!(
        "GPT-SoVITS weight activation for {provider}:\n\
         \x20 GPT weight: {gpt_rel_path} (exists: {})\n\
         \x20 SoVITS weight: {sovits_rel_path} (exists: {})\n\
         \x20 Previously loaded: {:?}",
        gpt_disk.exists(),
        sovits_disk.exists(),
        previous_loaded
    );

    let base_url = base_url.trim_end_matches('/');
    let set_gpt_url = format!("{base_url}/set_gpt_weights?weights_path={gpt_rel_path}");
    let set_sovits_url = format!("{base_url}/set_sovits_weights?weights_path={sovits_rel_path}");

    let client = reqwest::Client::new();
    let gpt_result = weight_update_with_diagnostics(&client, provider, "gpt", &set_gpt_url).await;
    let sovits_result = if gpt_result.is_ok() {
        weight_update_with_diagnostics(&client, provider, "sovits", &set_sovits_url).await
    } else {
        Err(format!(
            "GPT weight activation failed; SoVITS not attempted"
        ))
    };

    if gpt_result.is_err() || sovits_result.is_err() {
        let gpt_status = match &gpt_result {
            Ok(()) => "ok".to_string(),
            Err(e) => format!("FAILED — {e}"),
        };
        let sovits_status = match &sovits_result {
            Ok(()) => "ok".to_string(),
            Err(e) => format!("FAILED — {e}"),
        };
        return Err(crate::AppError::Api(format!(
            "GPT-SoVITS weight activation failed for {provider}:\n\
             \x20 GPT weight ({gpt_rel_path}): {gpt_status}\n\
             \x20 SoVITS weight ({sovits_rel_path}): {sovits_status}\n\
             \x20 GPT file exists on disk: {}\n\
             \x20 SoVITS file exists on disk: {}\n\
             \x20 Previously loaded: {:?}\n\
             \x20 Cache not updated; next call will retry.",
            gpt_disk.exists(),
            sovits_disk.exists(),
            previous_loaded
        )));
    }

    cache_map
        .lock()
        .unwrap()
        .insert(provider.to_string(), model_identity.to_string());
    Ok(())
}

/// Attempt a weight update and return detailed diagnostics on failure.
async fn weight_update_with_diagnostics(
    client: &reqwest::Client,
    provider: &str,
    weight_kind: &str,
    url: &str,
) -> std::result::Result<(), String> {
    match client.get(url).send().await {
        Ok(response) if response.status().is_success() => Ok(()),
        Ok(response) => {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            let detail = format!("HTTP {status} — {body}");
            tracing::error!(
                "GPT-SoVITS set_{}_weights failed ({}): {}",
                weight_kind,
                provider,
                detail
            );
            Err(detail)
        }
        Err(error) => {
            let detail = format!("{error}");
            tracing::error!(
                "GPT-SoVITS set_{}_weights request error ({}): {}",
                weight_kind,
                provider,
                detail
            );
            Err(detail)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn outfit_semantic_moods_reach_provider_specific_styles_and_audio() {
        assert_eq!(style_from_mood("Gentle"), "Gentle");
        assert_eq!(style_from_mood("Proud"), "Proud");
        assert_eq!(
            resolve_ref_audio("Gentle")
                .parent()
                .and_then(std::path::Path::file_name)
                .and_then(|name| name.to_str()),
            Some("Gentle")
        );
        assert_eq!(
            resolve_ref_audio("Proud")
                .parent()
                .and_then(std::path::Path::file_name)
                .and_then(|name| name.to_str()),
            Some("Sumg")
        );
    }

    // ── GPT-SoVITS weight activation regression tests (Step 9) ──

    #[tokio::test]
    async fn ambiguous_gpt_sovits_default_is_rejected_before_dispatch() {
        let error =
            ensure_gpt_sovits_weights("gpt-sovits-v2proplus", "default", "http://127.0.0.1:1")
                .await
                .unwrap_err();
        assert!(error.to_string().contains("explicit"));
    }

    #[tokio::test]
    async fn weight_activation_failure_does_not_update_cache() {
        let provider = "test-weight-failure-v2";
        let model_identity = "test_gate_gpt.ckpt|test_gate_sovits.pth";
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let result =
            ensure_gpt_sovits_weights(provider, model_identity, &format!("http://{address}")).await;

        assert!(
            result.is_err(),
            "Expected error when weight activation fails, got Ok"
        );

        let cache_map = CURRENT_GPT_SOVITS_WEIGHTS
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        let guard = cache_map.lock().unwrap();
        let cached = guard.get(provider);
        assert!(
            cached.is_none() || cached.unwrap() != model_identity,
            "Cache must retain previous value on weight activation failure, \
             but was updated to the failed model string"
        );
    }

    #[tokio::test]
    async fn weight_activation_failure_returns_api_error() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let result = ensure_gpt_sovits_weights(
            "test-weight-failure-other",
            "test_gate_other_gpt.ckpt|test_gate_other_sovits.pth",
            &format!("http://{address}"),
        )
        .await;

        let err = result.expect_err("Expected Err on weight activation failure");
        let err_str = format!("{err}");
        assert!(
            err_str.contains("weight activation failed"),
            "Error message should mention weight activation failure, got: {err_str}"
        );
    }

    #[tokio::test]
    async fn concurrent_weight_pairs_are_serialized_per_provider() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));
        let server_requests = requests.clone();
        let server = tokio::spawn(async move {
            let mut handlers = Vec::new();
            for _ in 0..4 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let requests = server_requests.clone();
                handlers.push(tokio::spawn(async move {
                    let mut buffer = vec![0_u8; 4096];
                    let read = socket.read(&mut buffer).await.unwrap();
                    let request = String::from_utf8_lossy(&buffer[..read]);
                    let request_line = request.lines().next().unwrap_or_default().to_string();
                    requests.lock().await.push(request_line.clone());
                    if request_line.contains("/set_gpt_weights") {
                        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                    }
                    socket
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await
                        .unwrap();
                }));
            }
            for handler in handlers {
                handler.await.unwrap();
            }
        });

        let provider = format!("test-serialized-{}", address.port());
        let base_url = format!("http://{address}");
        let first = ensure_gpt_sovits_weights(&provider, "a_gpt.ckpt|a_sovits.pth", &base_url);
        let second = ensure_gpt_sovits_weights(&provider, "b_gpt.ckpt|b_sovits.pth", &base_url);
        let (first_result, second_result) = tokio::join!(first, second);
        first_result.unwrap();
        second_result.unwrap();
        server.await.unwrap();

        let requests = requests.lock().await;
        assert_eq!(requests.len(), 4);
        let pair = |request: &str| {
            if request.contains("a_gpt") || request.contains("a_sovits") {
                'a'
            } else if request.contains("b_gpt") || request.contains("b_sovits") {
                'b'
            } else {
                '?'
            }
        };
        assert_eq!(pair(&requests[0]), pair(&requests[1]));
        assert_eq!(pair(&requests[2]), pair(&requests[3]));
        assert_ne!(pair(&requests[0]), pair(&requests[2]));
        assert!(requests[0].contains("/set_gpt_weights"));
        assert!(requests[1].contains("/set_sovits_weights"));
        assert!(requests[2].contains("/set_gpt_weights"));
        assert!(requests[3].contains("/set_sovits_weights"));
    }

    #[test]
    fn style_bert_single_style_model_resolves_mood_to_neutral() {
        let models = serde_json::json!({
            "0": {
                "model_path": "model_assets\\Elaina\\Elaina_e100_s41000.safetensors",
                "style2id": { "Neutral": 0 }
            }
        });

        assert_eq!(
            resolve_style_bert_style_from_models(&models, "Elaina/Elaina_e100_s41000", "Happy")
                .as_deref(),
            Some("Neutral")
        );
    }

    #[test]
    fn style_bert_multi_style_model_preserves_supported_mood() {
        let models = serde_json::json!({
            "4": {
                "model_path": "model_assets/Elaina/Elaina_multi.safetensors",
                "style2id": { "Neutral": 0, "Happy": 1, "Sad": 2 }
            }
        });

        assert_eq!(
            resolve_style_bert_style_from_models(&models, "Elaina/Elaina_multi", "Happy")
                .as_deref(),
            Some("Happy")
        );
    }

    #[test]
    fn style_bert_unknown_model_preserves_requested_style_for_compatibility() {
        let models = serde_json::json!({
            "0": {
                "model_path": "model_assets/Elaina/Elaina_default.safetensors",
                "style2id": { "Neutral": 0 }
            }
        });

        assert_eq!(
            resolve_style_bert_style_from_models(&models, "Elaina/missing", "Happy"),
            None
        );
    }

    #[test]
    fn style_bert_maps_product_voice_details_to_request_values() {
        let values = style_bert_request_values(
            "1.25",
            Some(StyleBertVoiceTuning {
                rhythm_variation: 0.35,
                voice_variation: 0.55,
                pause_variation: 0.75,
            }),
        );
        assert_eq!(values.0, "0.8000");
        assert_eq!(values.1, "0.35");
        assert_eq!(values.2, "0.55");
        assert_eq!(values.3, "0.75");
    }

    #[test]
    fn style_bert_request_values_use_safe_defaults_and_clamps() {
        assert_eq!(
            style_bert_request_values("invalid", None),
            (
                "1.0000".to_string(),
                "0.20".to_string(),
                "0.60".to_string(),
                "0.80".to_string(),
            )
        );
        assert_eq!(
            style_bert_request_values(
                "0.5",
                Some(StyleBertVoiceTuning {
                    rhythm_variation: 2.0,
                    voice_variation: 0.0,
                    pause_variation: 3.0,
                }),
            ),
            (
                "1.3333".to_string(),
                "1.00".to_string(),
                "0.10".to_string(),
                "2.00".to_string(),
            )
        );
    }

    #[test]
    fn test_normalize_tts_provider() {
        assert_eq!(
            normalize_tts_provider("gpt-sovits-v2proplus").unwrap(),
            "gpt-sovits-v2proplus"
        );
        assert_eq!(
            normalize_tts_provider("GPT-SoVITS-V2ProPlus").unwrap(),
            "gpt-sovits-v2proplus"
        );

        assert_eq!(
            normalize_tts_provider("style-bert-vits2-jpextra").unwrap(),
            "style-bert-vits2-jpextra"
        );
        assert_eq!(
            normalize_tts_provider("Style-Bert-VITS2-JPEXTRA").unwrap(),
            "style-bert-vits2-jpextra"
        );

        assert!(normalize_tts_provider("GPT-SoVITS-V4").is_err());
        assert!(normalize_tts_provider("unknown-provider").is_err());
    }

    // ── detect_chunk_language tests ──

    #[test]
    fn chunk_language_pure_japanese_with_kana() {
        assert_eq!(detect_chunk_language("こんにちは、旅人さん。", "ja"), "ja");
    }

    #[test]
    fn chunk_language_japanese_with_kanji_and_kana() {
        assert_eq!(
            detect_chunk_language("今日はAIについて話します。", "ja"),
            "ja"
        );
    }

    #[test]
    fn chunk_language_pure_chinese_no_kana() {
        assert_eq!(detect_chunk_language("你好，旅行者。", "ja"), "zh");
    }

    #[test]
    fn chunk_language_pure_chinese_configured_ja_still_detects_zh() {
        // This is the critical bug case: text is Chinese but config says "ja"
        assert_eq!(detect_chunk_language("这是语音引擎启动验证。", "ja"), "zh");
    }

    #[test]
    fn chunk_language_pure_english() {
        assert_eq!(
            detect_chunk_language("Hello, how are you today?", "ja"),
            "en"
        );
    }

    #[test]
    fn chunk_language_katakana_is_japanese() {
        assert_eq!(detect_chunk_language("エレイナ", "zh"), "ja");
    }

    #[test]
    fn chunk_language_punctuation_only_falls_back() {
        assert_eq!(detect_chunk_language("。！？", "ja"), "ja");
        assert_eq!(detect_chunk_language("。！？", "zh"), "zh");
    }

    #[test]
    fn chunk_language_empty_falls_back() {
        assert_eq!(detect_chunk_language("", "en"), "en");
    }

    #[test]
    fn chunk_language_mixed_kanji_kana_is_japanese() {
        // Kanji + kana = Japanese (not Chinese)
        assert_eq!(detect_chunk_language("魔女の旅々", "zh"), "ja");
    }

    // ── Sentence-based chunking tests (Step 5) ──

    #[test]
    fn split_text_for_tts_respects_sentence_boundaries() {
        let text = "你好。今天天气真好！我们去散步吧？";
        let chunks = split_text_for_tts(text, 200);
        // Each sentence should be preserved as a complete unit
        assert_eq!(
            chunks.len(),
            1,
            "short multi-sentence text should fit in one chunk"
        );
        assert!(chunks[0].contains("你好。"));
        assert!(chunks[0].contains("今天天气真好！"));
        assert!(chunks[0].contains("我们去散步吧？"));
    }

    #[test]
    fn split_text_for_tts_enforces_upper_limit() {
        // Build text with sentences that collectively exceed 30 chars
        let text = "这是第一句话。这是第二句话很长很长很长很长很长很长很长很长。这是第三句话。";
        let chunks = split_text_for_tts(text, 30);
        for chunk in &chunks {
            assert!(
                chunk.chars().count() <= 30,
                "chunk should not exceed max_chars: {} chars → {:?}",
                chunk.chars().count(),
                chunk
            );
        }
        // Should produce multiple chunks since 30 chars is less than total
        assert!(chunks.len() >= 2, "should split into multiple chunks");
    }

    #[test]
    fn split_text_for_tts_single_oversized_sentence_is_split() {
        let text = "这是一个非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常非常长的句子。";
        let chunks = split_text_for_tts(text, 30);
        assert!(chunks.len() >= 2, "oversized sentence should be split");
        for chunk in &chunks {
            assert!(chunk.chars().count() <= 30);
        }
    }

    #[test]
    fn split_text_for_tts_preserves_punctuation() {
        let text = "こんにちは。元気ですか？はい！";
        let chunks = split_text_for_tts(text, 200);
        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].ends_with('！'));
    }

    #[test]
    fn style_bert_prosody_assigns_stronger_pauses_to_semantic_boundaries() {
        let segments = plan_style_bert_prosody(
            "旅の話をもう少し聞かせてくださいね、次はどこへ行きますか？……少し考えます。",
            90,
            None,
        );

        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0].text, "旅の話をもう少し聞かせてくださいね、");
        assert_eq!(segments[0].pause_after_ms, 90);
        assert_eq!(segments[1].text, "次はどこへ行きますか？……");
        assert_eq!(segments[1].pause_after_ms, 320);
        assert_eq!(segments[2].text, "少し考えます。");
        assert_eq!(segments[2].pause_after_ms, 0);
    }

    #[test]
    fn style_bert_prosody_keeps_short_clause_in_one_request() {
        let segments = plan_style_bert_prosody("はい、そうですね。", 90, None);

        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].text, "はい、そうですね。");
        assert_eq!(segments[0].pause_after_ms, 0);
    }

    #[test]
    fn style_bert_prosody_does_not_drop_short_sentences_from_valid_text() {
        let segments = plan_style_bert_prosody("あ。い。", 90, None);

        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].text, "あ。");
        assert_eq!(segments[1].text, "い。");
    }

    #[test]
    fn style_bert_prosody_preserves_closing_quote_with_previous_sentence() {
        let segments = plan_style_bert_prosody(
            "彼女は答えた。「もちろんです。」次へ行きましょう。",
            90,
            None,
        );

        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0].text, "彼女は答えた。");
        assert_eq!(segments[1].text, "「もちろんです。」");
        assert_eq!(segments[1].pause_after_ms, 220);
        assert_eq!(segments[2].text, "次へ行きましょう。");
    }

    #[test]
    fn style_bert_prosody_enforces_text_and_request_bounds() {
        let long_text = "はい。".repeat(60);
        let segments = plan_style_bert_prosody(&long_text, 90, None);

        assert!(segments.len() <= STYLE_BERT_MAX_PROSODY_SEGMENTS);
        assert_eq!(
            segments
                .iter()
                .map(|segment| segment.text.as_str())
                .collect::<String>(),
            long_text
        );
        assert!(segments
            .iter()
            .all(|segment| segment.text.chars().count() <= 90));
        assert_eq!(segments.last().unwrap().pause_after_ms, 0);
    }

    #[test]
    fn style_bert_prosody_pause_control_scales_deterministic_gaps() {
        let text = "这是一个足够长的前置分句内容，用来验证停顿变化控制。最后一句。";
        let low = plan_style_bert_prosody(
            text,
            90,
            Some(StyleBertVoiceTuning {
                pause_variation: 0.4,
                ..StyleBertVoiceTuning::default()
            }),
        );
        let default = plan_style_bert_prosody(text, 90, None);
        let high = plan_style_bert_prosody(
            text,
            90,
            Some(StyleBertVoiceTuning {
                pause_variation: 1.6,
                ..StyleBertVoiceTuning::default()
            }),
        );

        assert_eq!(low[0].pause_after_ms, 50);
        assert_eq!(default[0].pause_after_ms, 90);
        assert_eq!(high[0].pause_after_ms, 180);
    }

    // ── Kana range consistency test (Step 13) ──

    #[test]
    fn is_kana_ranges_are_consistent() {
        // validate_japanese::has_japanese_kana and tts_preflight::is_kana
        // must agree on all four kana blocks.
        let test_chars = [
            // Hiragana
            ('あ', true), // U+3042
            ('ん', true), // U+3093
            // Katakana
            ('ア', true), // U+30A2
            ('ン', true), // U+30F3
            // Katakana Phonetic Extensions
            ('ㇰ', true), // U+31F0
            ('ㇿ', true), // U+31FF
            // Halfwidth Katakana
            ('ｦ', true), // U+FF66
            ('ﾝ', true), // U+FF9D (halfwidth N)
            // Non-kana
            ('你', false),
            ('A', false),
        ];
        for (ch, expected) in test_chars {
            let result = has_japanese_kana(&ch.to_string());
            assert_eq!(
                result, expected,
                "has_japanese_kana('{ch}' U+{:04X}) should be {expected}",
                ch as u32
            );
        }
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
    } else if mood.contains("gentle") {
        "Gentle"
    } else if mood.contains("proud") || mood.contains("smug") {
        "Proud"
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

fn style_bert_request_values(
    speed: &str,
    tuning: Option<StyleBertVoiceTuning>,
) -> (String, String, String, String) {
    let speed = speed.parse::<f64>().unwrap_or(1.0).clamp(0.75, 1.25);
    let length = (1.0 / speed).clamp(0.8, 1.3334);
    let tuning = tuning.unwrap_or_default();
    (
        format!("{length:.4}"),
        format!("{:.2}", tuning.rhythm_variation.clamp(0.0, 1.0)),
        format!("{:.2}", tuning.voice_variation.clamp(0.1, 2.0)),
        format!("{:.2}", tuning.pause_variation.clamp(0.1, 2.0)),
    )
}

pub fn is_speakable_text(text: &str) -> bool {
    text.chars().filter(|ch| ch.is_alphanumeric()).count() >= 2
}

pub fn has_japanese_kana(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{3040}'..='\u{309f}'
                | '\u{30a0}'..='\u{30ff}'
                | '\u{31f0}'..='\u{31ff}'
                | '\u{ff66}'..='\u{ff9f}'
        )
    })
}

/// Detect the dominant language of a text chunk for GPT-SoVITS `text_lang`.
///
/// GPT-SoVITS requires `text_lang` to match the actual script of the text;
/// sending Chinese text with `text_lang: "ja"` produces severely distorted
/// speech. This function inspects the Unicode script composition of each
/// chunk and returns the most appropriate language code.
fn detect_chunk_language(chunk: &str, configured_lang: &str) -> &'static str {
    let mut kana_count: usize = 0;
    let mut han_count: usize = 0;
    let mut latin_count: usize = 0;

    for ch in chunk.chars() {
        if matches!(ch, '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9F}')
        {
            kana_count += 1;
        } else if matches!(ch, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
        {
            han_count += 1;
        } else if ch.is_ascii_alphabetic() {
            latin_count += 1;
        }
    }

    // Japanese text almost always contains kana alongside kanji.
    // If kana is present, it is Japanese.
    if kana_count > 0 {
        return "ja";
    }
    // Pure CJK ideographs with no kana → Chinese
    if han_count > 0 {
        return "zh";
    }
    // Pure Latin letters → English
    if latin_count >= 2 {
        return "en";
    }
    // Fallback to configured language
    match configured_lang {
        "ja" => "ja",
        "zh" => "zh",
        "en" => "en",
        _ => "ja",
    }
}

/// Split text into chunks suitable for TTS synthesis.
///
/// Strategy: accumulate complete sentences until the chunk reaches
/// `max_chars`. If a single sentence exceeds `max_chars`, split it
/// at punctuation sub-boundaries (、，,…) or character boundaries.
/// Never splits mid-sentence when the sentence fits within the limit.
fn split_text_for_tts(text: &str, max_chars: usize) -> Vec<String> {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return vec![];
    }

    // Step 1: split into sentences by terminal punctuation.
    // Preserve the punctuation with its sentence.
    let sentence_endings = ['。', '！', '？', '!', '?', '.'];
    let mut sentences: Vec<String> = Vec::new();
    let mut current_sentence = String::new();
    for ch in normalized.chars() {
        current_sentence.push(ch);
        if sentence_endings.contains(&ch) {
            sentences.push(current_sentence.trim().to_string());
            current_sentence.clear();
        }
    }
    if !current_sentence.trim().is_empty() {
        sentences.push(current_sentence.trim().to_string());
    }

    // Step 2: accumulate sentences into chunks up to max_chars.
    let mut chunks: Vec<String> = Vec::new();
    let mut current_chunk = String::new();
    for sentence in sentences {
        let sentence_len = sentence.chars().count();

        // If a single sentence exceeds max_chars, split it at
        // sub-boundaries (、，,…) or character boundaries.
        if sentence_len > max_chars {
            // Flush current chunk first.
            if !current_chunk.trim().is_empty() {
                chunks.push(current_chunk.trim().to_string());
                current_chunk.clear();
            }
            // Split the oversized sentence.
            let sub_chunks = split_oversized_sentence(&sentence, max_chars);
            chunks.extend(sub_chunks);
            continue;
        }

        // If adding this sentence would exceed max_chars, start a new chunk.
        if current_chunk.chars().count() + sentence_len > max_chars
            && !current_chunk.trim().is_empty()
        {
            chunks.push(current_chunk.trim().to_string());
            current_chunk.clear();
        }

        current_chunk.push_str(&sentence);
    }

    if !current_chunk.trim().is_empty() {
        chunks.push(current_chunk.trim().to_string());
    }

    chunks
}

/// Split a single sentence that exceeds max_chars into smaller chunks.
/// Tries to break at sub-sentence punctuation (、，,…), falling back
/// to character-boundary splitting.
fn split_oversized_sentence(sentence: &str, max_chars: usize) -> Vec<String> {
    let sub_breaks = ['、', '，', ',', '…'];
    let mut chunks = Vec::new();
    let mut current = String::new();
    for ch in sentence.chars() {
        current.push(ch);
        if current.chars().count() >= max_chars
            || (sub_breaks.contains(&ch) && current.chars().count() >= max_chars / 2)
        {
            chunks.push(current.trim().to_string());
            current.clear();
        }
    }
    if !current.trim().is_empty() {
        chunks.push(current.trim().to_string());
    }
    chunks
}

const STYLE_BERT_DEFAULT_PAUSE_VARIATION: f64 = 0.8;
const STYLE_BERT_MIN_CLAUSE_CHARS: usize = 12;
const STYLE_BERT_MIN_REMAINING_CHARS: usize = 4;
const STYLE_BERT_MAX_PROSODY_SEGMENTS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
struct StyleBertProsodySegment {
    text: String,
    pause_after_ms: u32,
}

/// Plan deterministic cadence inside one spoken beat. The final segment has no
/// internal trailing pause because beat-level `pauseAfterMs` is applied by the
/// ordered playback layer after this complete WAV.
fn plan_style_bert_prosody(
    text: &str,
    max_chars: usize,
    tuning: Option<StyleBertVoiceTuning>,
) -> Vec<StyleBertProsodySegment> {
    if !is_speakable_text(text) {
        return Vec::new();
    }
    let pause_scale = style_bert_pause_scale(tuning);
    let mut segments: Vec<StyleBertProsodySegment> = Vec::new();

    for bounded_chunk in split_text_for_tts(text, max_chars) {
        let chars = bounded_chunk.chars().collect::<Vec<_>>();
        let mut current = String::new();
        let mut spoken_chars = 0usize;

        for (index, ch) in chars.iter().copied().enumerate() {
            if is_closing_prosody_punctuation(ch) && spoken_chars == 0 && current.trim().is_empty()
            {
                if let Some(previous) = segments.last_mut() {
                    previous.text.push(ch);
                    continue;
                }
            }
            current.push(ch);
            if ch.is_alphanumeric() {
                spoken_chars += 1;
            }

            let Some((base_pause_ms, minimum_clause_chars)) = prosody_boundary(ch) else {
                continue;
            };

            let next = chars.get(index + 1).copied();
            if matches!(ch, '…' | '.') && next == Some(ch) {
                continue;
            }

            if spoken_chars == 0 {
                if let Some(previous) = segments.last_mut() {
                    previous.text.push_str(&current);
                    previous.pause_after_ms = previous
                        .pause_after_ms
                        .max(scale_style_bert_pause(base_pause_ms, pause_scale));
                    current.clear();
                }
                continue;
            }

            let remaining_spoken_chars = chars[index + 1..]
                .iter()
                .filter(|candidate| candidate.is_alphanumeric())
                .count();
            if spoken_chars < minimum_clause_chars
                || (minimum_clause_chars > 1
                    && remaining_spoken_chars < STYLE_BERT_MIN_REMAINING_CHARS)
            {
                continue;
            }

            push_style_bert_prosody_segment(
                &mut segments,
                &mut current,
                scale_style_bert_pause(base_pause_ms, pause_scale),
            );
            spoken_chars = 0;
        }

        if has_style_bert_spoken_text(&current) {
            push_style_bert_prosody_segment(
                &mut segments,
                &mut current,
                scale_style_bert_pause(120, pause_scale),
            );
        } else if !current.is_empty() {
            if let Some(previous) = segments.last_mut() {
                previous.text.push_str(&current);
            }
        }
    }

    segments.retain(|segment| has_style_bert_spoken_text(&segment.text));
    compact_style_bert_prosody_segments(&mut segments, max_chars);
    if let Some(last) = segments.last_mut() {
        last.pause_after_ms = 0;
    }
    segments
}

fn has_style_bert_spoken_text(text: &str) -> bool {
    text.chars().any(|ch| ch.is_alphanumeric())
}

fn compact_style_bert_prosody_segments(
    segments: &mut Vec<StyleBertProsodySegment>,
    max_chars: usize,
) {
    while segments.len() > STYLE_BERT_MAX_PROSODY_SEGMENTS {
        let Some(weakest_boundary) = segments[..segments.len() - 1]
            .iter()
            .enumerate()
            .filter(|(index, segment)| {
                segment.text.chars().count() + segments[*index + 1].text.chars().count()
                    <= max_chars
            })
            .min_by_key(|(_, segment)| segment.pause_after_ms)
            .map(|(index, _)| index)
        else {
            break;
        };
        let next = segments.remove(weakest_boundary + 1);
        segments[weakest_boundary].text.push_str(&next.text);
        segments[weakest_boundary].pause_after_ms = next.pause_after_ms;
    }
}

fn push_style_bert_prosody_segment(
    segments: &mut Vec<StyleBertProsodySegment>,
    current: &mut String,
    pause_after_ms: u32,
) {
    let text = current.trim().to_string();
    current.clear();
    if !text.is_empty() {
        segments.push(StyleBertProsodySegment {
            text,
            pause_after_ms,
        });
    }
}

fn prosody_boundary(ch: char) -> Option<(u32, usize)> {
    match ch {
        '。' | '.' => Some((220, 1)),
        '！' | '!' | '？' | '?' => Some((280, 1)),
        '…' => Some((320, 1)),
        '；' | ';' => Some((160, 8)),
        '：' | ':' => Some((130, 8)),
        '、' | '，' | ',' => Some((90, STYLE_BERT_MIN_CLAUSE_CHARS)),
        _ => None,
    }
}

fn is_closing_prosody_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '」' | '』' | '）' | ')' | '】' | ']' | '〉' | '》' | '”' | '’'
    )
}

fn style_bert_pause_scale(tuning: Option<StyleBertVoiceTuning>) -> f64 {
    let pause_variation = tuning.unwrap_or_default().pause_variation.clamp(0.1, 2.0);
    (pause_variation / STYLE_BERT_DEFAULT_PAUSE_VARIATION).clamp(0.5, 2.0)
}

fn scale_style_bert_pause(base_pause_ms: u32, pause_scale: f64) -> u32 {
    ((base_pause_ms as f64 * pause_scale).round() as u32).clamp(50, 600)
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
        "Sumg"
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
