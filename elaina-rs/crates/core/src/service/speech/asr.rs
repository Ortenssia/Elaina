use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};

use crate::infra::loader::config::RuntimeConfig;
use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::Result;
use base64::Engine;

pub struct AsrService {
    metadata: ObjectMetadata,
    capability: CapabilityDescriptor,
    config: Arc<RwLock<RuntimeConfig>>,
}

impl AsrService {
    pub fn new(config: RuntimeConfig) -> Self {
        Self::new_shared(Arc::new(RwLock::new(config)))
    }

    pub fn new_shared(config: Arc<RwLock<RuntimeConfig>>) -> Self {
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

    fn current_config(&self) -> RuntimeConfig {
        self.config
            .read()
            .map(|config| config.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    fn enabled_config(&self) -> Result<RuntimeConfig> {
        let config = self.current_config();
        if !config.asr_primary.is_enabled() {
            return Err(crate::AppError::Config(
                "语音听写未启用，请在魔力回路中选择模型并保存。".into(),
            ));
        }
        Ok(config)
    }

    /// Transcribe raw PCM audio bytes to text.
    pub async fn transcribe_bytes(&self, pcm: &[u8], sample_rate: u32) -> Result<String> {
        self.enabled_config()?;
        tracing::info!("ASR transcribe_bytes called");
        if pcm.len() < (sample_rate as usize / 4) {
            return Ok(String::new());
        }
        let wav = pcm_to_wav(pcm, sample_rate);
        self.transcribe_audio_bytes(&wav, "wav").await
    }

    /// Transcribe an audio file to text.
    pub async fn transcribe_file(&self, path: &str) -> Result<String> {
        self.enabled_config()?;
        tracing::info!("ASR transcribe_file: {}", path);
        let bytes = std::fs::read(path)?;
        let ext = std::path::Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("wav");
        self.transcribe_audio_bytes(&bytes, ext).await
    }

    async fn transcribe_audio_bytes(&self, bytes: &[u8], ext: &str) -> Result<String> {
        let config = self.enabled_config()?;
        let route = &config.asr_primary;
        let provider = config.providers.get(&route.provider).ok_or_else(|| {
            crate::AppError::Config(format!("ASR provider {} is not configured", route.provider))
        })?;

        if provider.base_url.contains("dashscope.aliyuncs.com") {
            return transcribe_dashscope(
                bytes,
                ext,
                &provider.base_url,
                &provider.api_key,
                &route.model,
                provider.model_timeout_seconds(&route.model),
            )
            .await;
        }

        Err(crate::AppError::Api(
            "OpenAI-compatible multipart ASR is not enabled in this Rust build; configure a DashScope MultimodelAPI route for voice dialogue.".into(),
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
    timeout_seconds: u32,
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
        .timeout(std::time::Duration::from_secs(u64::from(timeout_seconds)))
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
    // 1. If it's a string, return it.
    if let Some(s) = value.as_str() {
        return s.to_string();
    }

    // 2. If it's an array, look for strings or objects.
    if let Some(arr) = value.as_array() {
        for item in arr {
            let res = extract_text(item);
            if !res.is_empty() {
                return res;
            }
        }
        return String::new();
    }

    // 3. If it's an object, check structure.
    if let Some(obj) = value.as_object() {
        // First check choices under output or root
        let choices = obj
            .get("output")
            .and_then(|o| o.get("choices"))
            .or_else(|| obj.get("choices"));

        if let Some(choices_val) = choices {
            if let Some(choices_arr) = choices_val.as_array() {
                for choice in choices_arr {
                    if let Some(choice_obj) = choice.as_object() {
                        if let Some(message) = choice_obj.get("message") {
                            if let Some(message_obj) = message.as_object() {
                                if let Some(content) = message_obj.get("content") {
                                    if let Some(s) = content.as_str() {
                                        if !s.trim().is_empty() {
                                            return s.to_string();
                                        }
                                    } else if let Some(content_arr) = content.as_array() {
                                        for part in content_arr {
                                            if let Some(part_obj) = part.as_object() {
                                                for key in ["text", "transcript", "sentence"] {
                                                    if let Some(v) =
                                                        part_obj.get(key).and_then(|v| v.as_str())
                                                    {
                                                        if !v.trim().is_empty() {
                                                            return v.to_string();
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Also check "output" directly
        if let Some(output) = obj.get("output") {
            if let Some(output_obj) = output.as_object() {
                for key in ["text", "transcript", "sentence"] {
                    if let Some(v) = output_obj.get(key).and_then(|v| v.as_str()) {
                        if !v.trim().is_empty() {
                            return v.to_string();
                        }
                    }
                }
            } else if let Some(s) = output.as_str() {
                if !s.trim().is_empty() {
                    return s.to_string();
                }
            }
        }

        // Check root level keys
        for key in ["text", "transcript", "sentence"] {
            if let Some(v) = obj.get(key).and_then(|v| v.as_str()) {
                if !v.trim().is_empty() {
                    return v.to_string();
                }
            }
        }
    }

    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shared_config_switches_the_next_asr_route_without_restart() {
        let config = Arc::new(RwLock::new(RuntimeConfig::default()));
        let service = AsrService::new_shared(config.clone());

        config.write().unwrap().asr_primary.model = "asr-hot-model".into();

        assert_eq!(service.current_config().asr_primary.model, "asr-hot-model");
    }

    #[tokio::test]
    async fn disabled_asr_route_rejects_before_file_or_network_access() {
        let config = Arc::new(RwLock::new(RuntimeConfig::default()));
        let service = AsrService::new_shared(config.clone());
        for (provider, model) in [("", ""), ("configured", " "), (" ", "asr-model")] {
            let mut route = config.write().unwrap();
            route.asr_primary.provider = provider.into();
            route.asr_primary.model = model.into();
            drop(route);
            for error in [
                service
                    .transcribe_file("nonexistent.wav")
                    .await
                    .unwrap_err(),
                service.transcribe_bytes(&[], 16000).await.unwrap_err(),
                service
                    .transcribe_audio_bytes(&[0; 8000], "wav")
                    .await
                    .unwrap_err(),
            ] {
                assert!(error.to_string().contains("语音听写未启用"));
            }
        }
    }

    #[test]
    fn test_extract_text_dashscope_multimodal() {
        let response = json!({
            "output": {
                "choices": [
                    {
                        "finish_reason": "stop",
                        "message": {
                            "role": "assistant",
                            "content": [
                                { "text": "你好，这是一段测试音频。" }
                            ]
                        }
                    }
                ]
            },
            "usage": {
                "duration": 2
            },
            "request_id": "test_request_123"
        });

        assert_eq!(extract_text(&response), "你好，这是一段测试音频。");
    }

    #[test]
    fn test_extract_text_openai_compatible() {
        let response = json!({
            "choices": [
                {
                    "finish_reason": "stop",
                    "message": {
                        "role": "assistant",
                        "content": "Hello, this is a test."
                    }
                }
            ]
        });

        assert_eq!(extract_text(&response), "Hello, this is a test.");
    }

    #[test]
    fn test_extract_text_metadata_safety() {
        let response = json!({
            "finish_reason": "stop",
            "message": {
                "role": "assistant"
            }
        });

        assert_eq!(extract_text(&response), "");
    }

    #[test]
    fn test_extract_text_flat() {
        let response = json!({
            "text": "Hello world"
        });

        assert_eq!(extract_text(&response), "Hello world");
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
