use super::connection::TtsConnection;
use super::text::*;
use crate::infra::audio::wav::{combine_wav_chunks, looks_like_audio};
use crate::interface::provider::TtsSynthesisContext;
use crate::Result;
use std::sync::OnceLock;

static STYLE_BERT_STYLE_CACHE: OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, String>>,
> = OnceLock::new();

pub async fn prewarm_style_bert(connection: &TtsConnection, model_identity: &str) -> Result<()> {
    let resolved = resolve_style_bert_style(connection, model_identity, "Neutral").await;
    tracing::info!(model = model_identity, style = %resolved, "Style-Bert capability cache prewarmed");
    Ok(())
}

pub async fn synthesize_style_bert(
    connection: &TtsConnection,
    ctx: TtsSynthesisContext<'_>,
) -> Result<Vec<u8>> {
    let TtsSynthesisContext {
        text,
        mood,
        voice_descriptor: voice_desc,
        model_identity,
        cancellation_flag,
        speed: outfit_speed,
        style_weight: outfit_style_weight,
        style_bert_tuning: outfit_tuning,
        assist_text,
        ..
    } = ctx;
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
    let (length, rhythm_variation, voice_variation, duration_noise) =
        style_bert_request_values(&speed, outfit_tuning);

    let text_chunks = split_style_bert_text(text, STYLE_BERT_MAX_CHARS);
    if text_chunks.is_empty() {
        tracing::warn!(
            "Skip Style-Bert synthesis because text has no speakable content: {:?}",
            text
        );
        return Ok(Vec::new());
    }

    let requested_style = style;
    let mut style = resolve_style_bert_style(connection, model_identity, &requested_style).await;
    if style != requested_style {
        tracing::info!(
            "Style-Bert model does not expose requested style={}; using supported style={}",
            requested_style,
            style
        );
    }

    let mut audio_chunks = Vec::with_capacity(text_chunks.len());
    for chunk in &text_chunks {
        if let Some(flag) = &cancellation_flag {
            if flag.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(crate::AppError::Api(
                    "Style-Bert synthesis cancelled".into(),
                ));
            }
        }
        let lang = style_bert_language_for_chunk(chunk);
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
            ("noisew", duration_noise.as_str()),
            ("auto_split", "false"),
        ];
        if let Some(assist) = assist_text.map(str::trim).filter(|value| !value.is_empty()) {
            query.push(("assist_text", assist));
            query.push(("assist_text_weight", "0.35"));
        }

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

        let mut resp = connection.post("voice").query(&query).send().await?;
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
                resp = connection
                    .post("voice")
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

    combine_wav_chunks(&audio_chunks, 0)
}

pub(super) async fn resolve_style_bert_style(
    connection: &TtsConnection,
    model_identity: &str,
    requested_style: &str,
) -> String {
    let cache_key = format!(
        "{}\0{}\0{}",
        connection.base_url(),
        model_identity,
        requested_style.to_ascii_lowercase()
    );
    let cache = STYLE_BERT_STYLE_CACHE
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Some(style) = cache.lock().unwrap().get(&cache_key).cloned() {
        return style;
    }
    let response = match connection.get("models/info").send().await {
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

pub(super) fn resolve_style_bert_style_from_models(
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

pub(super) fn style_bert_model_path_matches(model_path: &str, model_name: &str) -> bool {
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
