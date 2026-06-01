use futures::future::BoxFuture;
use serde_json::{json, Value};

use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::infra::loader::config::RuntimeConfig;
use crate::Result;
use base64::Engine;

pub struct AsrService {
    metadata: ObjectMetadata,
    capability: CapabilityDescriptor,
    config: RuntimeConfig,
}

impl AsrService {
    pub fn new(config: RuntimeConfig) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "service.asr",
                ObjectType::Service,
                "Speech Recognition Service",
            ),
            capability: CapabilityDescriptor {
                id: "capability.speech_recognition".into(),
                kind: CapabilityKind::SpeechRecognition,
                name: "Speech Recognition".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "pcm_bytes": { "type": "array", "items": { "type": "integer" } },
                        "sample_rate": { "type": "integer" },
                        "audio_path": { "type": "string" }
                    }
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" }
                    }
                }),
                description: "Transcribe speech audio into text.".into(),
                extra: json!({
                    "source": "system.speech",
                    "sensitivity": "sensitive",
                    "owner_layer": "service",
                    "owner_path": "service/speech/asr",
                    "ui_category": "voice",
                    "agent_usable": false,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
            config,
        }
    }

    /// Transcribe raw PCM audio bytes to text.
    pub async fn transcribe_bytes(&self, pcm: &[u8], sample_rate: u32) -> Result<String> {
        tracing::info!("ASR transcribe_bytes called");
        if pcm.len() < (sample_rate as usize / 4) {
            return Ok(String::new());
        }
        let wav = pcm_to_wav(pcm, sample_rate);
        self.transcribe_audio_bytes(&wav, "wav").await
    }

    /// Transcribe an audio file to text.
    pub async fn transcribe_file(&self, path: &str) -> Result<String> {
        tracing::info!("ASR transcribe_file: {}", path);
        let bytes = std::fs::read(path)?;
        let ext = std::path::Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("wav");
        self.transcribe_audio_bytes(&bytes, ext).await
    }

    async fn transcribe_audio_bytes(&self, bytes: &[u8], ext: &str) -> Result<String> {
        let route = &self.config.asr_primary;
        let provider = self.config.providers.get(&route.provider).ok_or_else(|| {
            crate::AppError::Config(format!("ASR provider {} is not configured", route.provider))
        })?;

        if provider.base_url.contains("dashscope.aliyuncs.com") {
            return transcribe_dashscope(
                bytes,
                ext,
                &provider.base_url,
                &provider.api_key,
                &route.model,
            )
            .await;
        }

        Err(crate::AppError::Api(
            "OpenAI-compatible multipart ASR is not enabled in this Rust build; configure DashScope SpeechAPI for voice dialogue.".into(),
        ))
    }
}

fn pcm_to_wav(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

async fn transcribe_dashscope(
    bytes: &[u8],
    ext: &str,
    base_url: &str,
    api_key: &str,
    model_name: &str,
) -> Result<String> {
    let api_url = if base_url.contains("/compatible-mode") {
        format!(
            "{}/api/v1/services/aigc/multimodal-generation/generation",
            base_url
                .split("/compatible-mode")
                .next()
                .unwrap_or("https://dashscope.aliyuncs.com")
        )
    } else {
        "https://dashscope.aliyuncs.com/api/v1/services/aigc/multimodal-generation/generation"
            .into()
    };
    let model = if model_name.to_lowercase().contains("omni") {
        "qwen3-asr-flash"
    } else {
        model_name
    };
    let audio = format!(
        "data:audio/{};base64,{}",
        ext.trim_start_matches('.'),
        base64::engine::general_purpose::STANDARD.encode(bytes)
    );
    let body = serde_json::json!({
        "model": model,
        "input": {
            "messages": [{
                "role": "user",
                "content": [{ "audio": audio }]
            }]
        }
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()?;
    let data: serde_json::Value = client
        .post(api_url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(extract_text(&data).trim().to_string())
}

fn extract_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(items) => items
            .iter()
            .map(extract_text)
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        serde_json::Value::Object(map) => {
            for key in ["text", "transcript", "sentence"] {
                if let Some(v) = map.get(key).and_then(|v| v.as_str()) {
                    if !v.trim().is_empty() {
                        return v.to_string();
                    }
                }
            }
            map.values()
                .map(extract_text)
                .find(|s| !s.is_empty())
                .unwrap_or_default()
        }
        _ => String::new(),
    }
}

impl AppObject for AsrService {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for AsrService {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.capability
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let text = if let Some(path) = input.payload.get("audio_path").and_then(Value::as_str) {
                self.transcribe_file(path).await?
            } else {
                let audio_val = input
                    .payload
                    .get("pcm_bytes")
                    .or_else(|| input.payload.get("audio"))
                    .ok_or_else(|| {
                        crate::AppError::Parse(
                            "Missing 'pcm_bytes', 'audio', or 'audio_path' in payload".into(),
                        )
                    })?;
                let bytes: Vec<u8> = serde_json::from_value(audio_val.clone())?;
                let sample_rate = input
                    .payload
                    .get("sample_rate")
                    .and_then(Value::as_u64)
                    .unwrap_or(16000) as u32;
                self.transcribe_bytes(&bytes, sample_rate).await?
            };
            Ok(CapabilityOutput {
                payload: json!({ "text": text }),
                artifacts: Vec::new(),
            })
        })
    }
}
