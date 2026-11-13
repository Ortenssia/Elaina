use super::connection::TtsConnection;
use super::{assets::reference_prompt, text::*};
use crate::infra::audio::wav::{combine_wav_chunks, looks_like_audio};
use crate::interface::provider::TtsSynthesisContext;
use crate::Result;
use std::sync::OnceLock;

pub(super) static CURRENT_GPT_SOVITS_WEIGHTS: OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, String>>,
> = OnceLock::new();
static GPT_SOVITS_TRANSITION_LOCKS: OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
> = OnceLock::new();
pub async fn synthesize_gpt_sovits(
    connection: &TtsConnection,
    ctx: TtsSynthesisContext<'_>,
) -> Result<Vec<u8>> {
    let TtsSynthesisContext {
        text,
        provider_id: provider,
        ref_audio_path: ref_audio,
        model_identity,
        language,
        cancellation_flag,
        speed: outfit_speed,
        ..
    } = ctx;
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

    ensure_gpt_sovits_weights(provider, model_identity, connection).await?;
    let mut audio_chunks = Vec::with_capacity(chunks.len());

    for chunk in chunks {
        if let Some(flag) = &cancellation_flag {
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

        let resp = connection.post("tts").json(&body).send().await?;

        if let Some(flag) = &cancellation_flag {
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
                format!(
                    "{}...(truncated)",
                    body_text.chars().take(500).collect::<String>()
                )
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

pub(super) fn gpt_sovits_transition_lock(endpoint: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    let locks = GPT_SOVITS_TRANSITION_LOCKS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = locks.lock().unwrap();
    guard
        .entry(endpoint.to_string())
        .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

pub(super) async fn ensure_gpt_sovits_weights(
    provider: &str,
    model_identity: &str,
    connection: &TtsConnection,
) -> Result<()> {
    if !model_identity.contains('|') {
        return Err(crate::AppError::Config(format!(
            "GPT-SoVITS provider '{provider}' requires an explicit 'GPT.ckpt | SoVITS.pth' model pair"
        )));
    }

    let transition_lock = gpt_sovits_transition_lock(connection.base_url());
    let _transition_guard = transition_lock.lock().await;
    let cache_map = CURRENT_GPT_SOVITS_WEIGHTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if cache_map
        .lock()
        .unwrap()
        .get(connection.base_url())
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

    let suffix = provider.strip_prefix("gpt-sovits-").unwrap_or(provider);
    let gpt_folder = format!("GPT_weights_{suffix}");
    let sovits_folder = format!("SoVITS_weights_{suffix}");
    let gpt_rel_path = format!("{}/{}", gpt_folder, parts[0]);
    let sovits_rel_path = format!("{}/{}", sovits_folder, parts[1]);

    // Log whether weight files exist on disk for diagnostics.
    // Path must match TTS_SERVICES working_dir_rel for the selected V5 service.
    let root = crate::infra::loader::paths::get_project_root();
    let engine_dir =
        root.join(super::service::service_spec(provider)?.working_dir_rel);
    let gpt_disk = engine_dir.join(&gpt_rel_path);
    let sovits_disk = engine_dir.join(&sovits_rel_path);
    let previous_loaded = cache_map
        .lock()
        .unwrap()
        .get(connection.base_url())
        .cloned();

    tracing::info!(
        "GPT-SoVITS weight activation for {provider}:\n\
         \x20 GPT weight: {gpt_rel_path} (exists: {})\n\
         \x20 SoVITS weight: {sovits_rel_path} (exists: {})\n\
         \x20 Previously loaded: {:?}",
        gpt_disk.exists(),
        sovits_disk.exists(),
        previous_loaded
    );

    // A partial transition changes server state: never reuse the previous cache entry.
    cache_map.lock().unwrap().remove(connection.base_url());
    let gpt_result =
        weight_update_with_diagnostics(connection, provider, "gpt", &gpt_rel_path).await;
    let sovits_result = if gpt_result.is_ok() {
        weight_update_with_diagnostics(connection, provider, "sovits", &sovits_rel_path).await
    } else {
        Err("GPT weight activation failed; SoVITS not attempted".to_string())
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

    cache_map.lock().unwrap().insert(
        connection.base_url().to_string(),
        model_identity.to_string(),
    );
    Ok(())
}

/// Attempt a weight update and return detailed diagnostics on failure.
pub(super) async fn weight_update_with_diagnostics(
    connection: &TtsConnection,
    provider: &str,
    weight_kind: &str,
    weight_path: &str,
) -> std::result::Result<(), String> {
    match connection
        .get(&format!("set_{weight_kind}_weights"))
        .query(&[("weights_path", weight_path)])
        .send()
        .await
    {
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
