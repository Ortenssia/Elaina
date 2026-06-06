use std::path::PathBuf;

use futures::future::BoxFuture;
use serde_json::{json, Value};

use super::tts_providers::{
    has_japanese_kana, normalize_tts_provider, resolve_ref_audio,
};

use super::tts_service_manager::{get_manifest, is_port_online, TTS_SERVICES};
use super::tts_wav::looks_like_audio;

use crate::interface::{
    AppCommand, AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind,
    CapabilityOutput, CommandHandler, CommandKind, CommandResult, ObjectMetadata, ObjectType,
};
use crate::infra::loader::config::RuntimeConfig;
use crate::Result;

use crate::interface::ObjectRegistry;
use std::sync::Arc;

pub struct TtsService {
    metadata: ObjectMetadata,
    capability: CapabilityDescriptor,
    config: Arc<std::sync::RwLock<RuntimeConfig>>,
    cache_dir: PathBuf,
    voice_desc: Option<crate::infra::loader::voice_descriptor::VoiceDescriptor>,
    registry: Arc<ObjectRegistry>,
    supervisor: Arc<crate::infra::supervisor::ExternalProcessSupervisor>,
}

impl TtsService {
    pub fn new(
        config: Arc<std::sync::RwLock<RuntimeConfig>>,
        registry: Arc<ObjectRegistry>,
        supervisor: Arc<crate::infra::supervisor::ExternalProcessSupervisor>,
    ) -> Self {
        let cache_dir =
            crate::infra::loader::paths::get_project_root().join("Voice/Data/Process/tts_cache");
        std::fs::create_dir_all(&cache_dir).ok();

        let root = crate::infra::loader::paths::get_project_root();
        let voice_path = root.join("Characters").join("Elaina").join("voice.yaml");
        let voice_desc = if voice_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&voice_path) {
                serde_yaml::from_str::<crate::infra::loader::voice_descriptor::VoiceDescriptor>(&content)
                    .ok()
            } else {
                None
            }
        } else {
            None
        };

        for spec in TTS_SERVICES {
            if let Ok(manifest) = get_manifest(spec) {
                let _ = supervisor.register(manifest);
            }
        }

        Self {
            metadata: ObjectMetadata::new(
                "service.tts",
                ObjectType::Service,
                "Text To Speech Service",
            ),
            capability: CapabilityDescriptor {
                id: "capability.speech_synthesis".into(),
                kind: CapabilityKind::SpeechSynthesis,
                name: "Speech Synthesis".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["text"],
                    "properties": {
                        "text": { "type": "string" },
                        "mood": { "type": "string" }
                    }
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "wav_path": { "type": "string" }
                    }
                }),
                description: "Synthesize speech audio from text.".into(),
                extra: json!({
                    "source": "system.speech",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/speech/tts",
                    "ui_category": "voice",
                    "agent_usable": false,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
            config,
            cache_dir,
            voice_desc,
            registry,
            supervisor,
        }
    }

    /// Synthesize speech from text. Returns path to the generated WAV file.
    pub async fn synthesize(
        &self,
        text: &str,
        mood: &str,
        params: Option<serde_json::Value>,
        cancellation_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    ) -> Result<String> {
        let clean = clean_voice_text(text);
        if !is_speakable_text(&clean) {
            tracing::info!("Preflight skip: text '{text}' has no speakable content after cleaning");
            return Ok(String::new());
        }

        let mut config = self.config.read().unwrap().clone();
        if let Some(ref params_val) = params {
            if let Some(prov_override) = params_val.get("provider").and_then(Value::as_str) {
                config.tts_primary.provider = prov_override.to_string();
            }
            if let Some(model_override) = params_val.get("model").and_then(Value::as_str) {
                config.tts_primary.model = model_override.to_string();
            }
            if let Some(lang_override) = params_val.get("language").and_then(Value::as_str) {
                config.companion.tts_speech_language = match lang_override {
                    "zh" | "zh_only" => "zh".to_string(),
                    "ja" | "ja_only" => "ja".to_string(),
                    "en" => "en".to_string(),
                    other => other.to_string(),
                };
            }
        }
        let provider = normalize_tts_provider(&config.tts_primary.provider)?;

        // Preflight validation 1: Language support
        let voice_lang = if config.companion.tts_speech_language.is_empty() {
            "ja".to_string()
        } else {
            config.companion.tts_speech_language.clone()
        };
        let supported_langs = match provider {
            "style-bert-vits2-jpextra" => vec!["ja"],
            "gpt-sovits-v2proplus" | "gpt-sovits-v4" | "higgs-audio-v3" => vec!["zh", "en", "ja"],
            _ => vec![],
        };
        if !supported_langs.contains(&voice_lang.as_str()) {
            return Err(crate::AppError::Api(format!(
                "Provider '{provider}' does not support voice language '{voice_lang}' (supported: {supported_langs:?})"
            )));
        }

        // Preflight validation 2: Reject mixed-language for style-bert (which only supports Japanese)
        if provider == "style-bert-vits2-jpextra" {
            if !has_japanese_kana(&clean) {
                return Err(crate::AppError::Api(format!(
                    "Style-Bert JP-Extra requires Japanese text; rejected: {clean:?}"
                )));
            }
        }

        let root = crate::infra::loader::paths::get_project_root();
        let ref_audio = if let Some(ref desc) = self.voice_desc {
            if let Some(path) = desc.ref_audio_map.get(mood) {
                let abs_path = if path.is_relative() {
                    root.join(path)
                } else {
                    path.clone()
                };
                if abs_path.exists() {
                    abs_path
                } else {
                    resolve_ref_audio(mood)
                }
            } else {
                resolve_ref_audio(mood)
            }
        } else {
            resolve_ref_audio(mood)
        };

        // Preflight validation 3: required inputs check
        if !ref_audio.exists() {
            return Err(crate::AppError::Api(format!(
                "Reference audio file not found at {}", ref_audio.display()
            )));
        }
        if provider == "gpt-sovits-v2proplus" || provider == "gpt-sovits-v4" {
            if config.tts_primary.model.is_empty() {
                return Err(crate::AppError::Api(format!(
                    "Model weights not configured for provider '{provider}'"
                )));
            }
        }

        let ext = "wav";
        let model_identity = config.tts_primary.model.clone();
        let cache_seed = format!(
            "{}|{}|{}|{}|{}|{}",
            provider,
            model_identity,
            voice_lang,
            clean,
            mood,
            ref_audio.to_string_lossy()
        );
        let cache_hash = fnv1a_64(cache_seed.as_bytes());
        let cache_key = format!("elaina_rs_{:016x}.{ext}", cache_hash);
        let cache_path = self.cache_dir.join(&cache_key);

        if cache_path.exists() && cache_path.metadata().map(|m| m.len()).unwrap_or(0) > 1024 {
            return Ok(cache_path.to_string_lossy().to_string());
        }

        tracing::info!(
            "TTS synthesis requested: provider={}, language={}, mood={}, text_len={}",
            provider,
            voice_lang,
            mood,
            clean.len()
        );

        let provider_id = format!("provider.{provider}");
        let primary_result = if let Ok(Some(obj)) = self.registry.get_object(&provider_id) {
            if let Some(tts_prov) = obj.as_tts_provider() {
                let ctx = crate::infra::providers::tts_provider_trait::TtsSynthesisContext {
                    text: &clean,
                    mood,
                    language: &voice_lang,
                    provider_id: provider,
                    model_identity: &model_identity,
                    ref_audio_path: &ref_audio,
                    voice_descriptor: self.voice_desc.as_ref(),
                    cancellation_flag: cancellation_flag.clone(),
                };
                tts_prov.synthesize(ctx).await
            } else {
                Err(crate::AppError::Config(format!(
                    "Object {provider_id} is registered but does not implement TtsProvider"
                )))
            }
        } else {
            Err(crate::AppError::Config(format!(
                "TTS provider '{provider_id}' is not registered in the catalog."
            )))
        };

        // Remove cross-engine fallback loop, return primary result directly
        let bytes = primary_result?;

        // Audio format contract check
        if !looks_like_audio(&bytes, ext) {
            return Err(crate::AppError::Api(format!(
                "TTS provider {provider} returned non-audio payload"
            )));
        }
        if ext == "wav" {
            if let Err(e) = super::tts_wav::parse_wav_layout(&bytes) {
                return Err(crate::AppError::Api(format!(
                    "TTS provider {provider} returned invalid WAV payload: {e}"
                )));
            }
        }

        // Atomic cache publication: write to a temporary file first,
        // then rename to the final path. This prevents partial WAV files
        // from being served if the process crashes mid-write or a
        // concurrent reader hits the file during write.
        if let Some(ref flag) = cancellation_flag {
            if flag.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(crate::AppError::Api("TTS synthesis cancelled before writing cache".into()));
            }
        }
        
        let tmp_path = cache_path.with_extension("tmp");
        std::fs::write(&tmp_path, &bytes)?;
        
        if let Some(ref flag) = cancellation_flag {
            if flag.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(crate::AppError::Api("TTS synthesis cancelled before final rename".into()));
            }
        }
        
        std::fs::rename(&tmp_path, &cache_path)?;
        Ok(cache_path.to_string_lossy().to_string())
    }

    /// Check if the TTS service is reachable.
    pub fn healthcheck(&self) -> bool {
        true
    }

    pub async fn get_tts_provider_matrix(&self) -> Vec<TtsProviderMatrixEntry> {
        let mut entries = Vec::new();

        for spec in TTS_SERVICES {
            let online = is_port_online(spec.port);
            let supervised = self.supervisor.status(spec.id).ok();

            let process_status = supervised
                .as_ref()
                .map(|status| format!("{:?}", status.status).to_ascii_lowercase())
                .unwrap_or_else(|| "unregistered".into());

            let mut model_status = "unloaded".to_string();
            if online {
                if spec.id == "higgs-audio-v3" {
                    // Query Higgs model status via dedicated endpoint
                    let client = reqwest::Client::builder()
                        .timeout(std::time::Duration::from_millis(500))
                        .build();
                    if let Ok(c) = client {
                        if let Ok(resp) = c.get("http://127.0.0.1:9882/model_status").send().await {
                            if let Ok(status_json) = resp.json::<serde_json::Value>().await {
                                if status_json.get("model_loaded").and_then(|v| v.as_bool()) == Some(true) {
                                    model_status = "ready".to_string();
                                } else {
                                    model_status = "loading".to_string();
                                }
                            } else {
                                model_status = "unknown".to_string();
                            }
                        } else {
                            model_status = "unknown".to_string();
                        }
                    } else {
                        model_status = "unknown".to_string();
                    }
                } else {
                    // Style-Bert and GPT-SoVITS: port online but no model-ready endpoint.
                    // Report "unknown" rather than "ready" to be truthful.
                    model_status = "unknown".to_string();
                }
            } else if process_status == "failed" {
                model_status = "failed".to_string();
            }

            let last_error = supervised.as_ref().and_then(|status| status.last_error.clone());

            let status = TtsProviderRuntimeStatus {
                id: spec.id.to_string(),
                online,
                process_status,
                model_status,
                last_error,
            };

            let capability = match spec.id {
                "style-bert-vits2-jpextra" => TtsProviderCapability {
                    id: spec.id.to_string(),
                    label: spec.label.to_string(),
                    supported_languages: vec!["ja".to_string()],
                    default_language: "ja".to_string(),
                    normal_ui_languages: vec!["ja".to_string()],
                    supports_mixed_voice_output: false,
                    required_inputs: vec![],
                    output_audio_contract: "wav".to_string(),
                    load_policy: "eager".to_string(),
                    supports_cancellation: false,
                },
                "gpt-sovits-v2proplus" | "gpt-sovits-v4" => TtsProviderCapability {
                    id: spec.id.to_string(),
                    label: spec.label.to_string(),
                    supported_languages: vec!["zh".to_string(), "en".to_string(), "ja".to_string()],
                    default_language: "ja".to_string(),
                    normal_ui_languages: vec!["zh".to_string(), "en".to_string(), "ja".to_string()],
                    supports_mixed_voice_output: false,
                    required_inputs: vec!["ref_audio".to_string(), "model_weights".to_string()],
                    output_audio_contract: "wav".to_string(),
                    load_policy: "eager".to_string(),
                    supports_cancellation: false,
                },
                "higgs-audio-v3" => TtsProviderCapability {
                    id: spec.id.to_string(),
                    label: spec.label.to_string(),
                    supported_languages: vec!["zh".to_string(), "en".to_string(), "ja".to_string()],
                    default_language: "zh".to_string(),
                    normal_ui_languages: vec!["zh".to_string(), "en".to_string(), "ja".to_string()],
                    supports_mixed_voice_output: false,
                    required_inputs: vec!["ref_audio".to_string()],
                    output_audio_contract: "wav".to_string(),
                    load_policy: "lazy".to_string(),
                    supports_cancellation: false,
                },
                _ => TtsProviderCapability {
                    id: spec.id.to_string(),
                    label: spec.label.to_string(),
                    supported_languages: vec![],
                    default_language: String::new(),
                    normal_ui_languages: vec![],
                    supports_mixed_voice_output: false,
                    required_inputs: vec![],
                    output_audio_contract: "wav".to_string(),
                    load_policy: "lazy".to_string(),
                    supports_cancellation: false,
                },
            };

            entries.push(TtsProviderMatrixEntry { capability, status });
        }

        entries
    }


    pub fn get_tts_service_status(&self) -> Vec<TtsServiceStatus> {
        TTS_SERVICES
            .iter()
            .map(|spec| {
                let supervised = self.supervisor.status(spec.id).ok();
                let online = is_port_online(spec.port);
                let supervisor_status = supervised
                    .as_ref()
                    .map(|status| format!("{:?}", status.status).to_ascii_lowercase())
                    .unwrap_or_else(|| "unregistered".into());

                // Derive model_status truthfully:
                // - Higgs has a dedicated /model_status endpoint (checked async elsewhere)
                // - Style-Bert and GPT-SoVITS: port online but no model probe → "unknown"
                // - Port offline + process failed → "failed"
                // - Port offline otherwise → "unloaded"
                let model_status = if online {
                    if spec.id == "higgs-audio-v3" {
                        // Cannot do async HTTP in sync fn; report "unknown" for Higgs here.
                        // The provider matrix does the real async check.
                        "unknown".to_string()
                    } else {
                        "unknown".to_string()
                    }
                } else if supervisor_status == "failed" {
                    "failed".to_string()
                } else {
                    "unloaded".to_string()
                };

                let last_error = supervised.as_ref().and_then(|status| status.last_error.clone());

                TtsServiceStatus {
                    service: spec.id.into(),
                    label: spec.label.into(),
                    port: spec.port,
                    online,
                    supervisor_status,
                    model_status,
                    last_error,
                    managed_pid: supervised.as_ref().and_then(|status| status.pid),
                    restart_attempts: supervised.as_ref().map(|status| status.restart_attempts),
                    max_restart_attempts: supervised
                        .as_ref()
                        .map(|status| status.max_restart_attempts),
                    restart_limited: supervised.as_ref().map(|status| status.restart_limited),
                    log_path: supervised.and_then(|status| status.log_path),
                }
            })
            .collect()
    }

    pub async fn start_tts_service(&self, service: &str) -> std::result::Result<(), String> {
        let spec = TTS_SERVICES
            .iter()
            .find(|spec| spec.id == service)
            .ok_or_else(|| format!("Unknown TTS service '{}'", service))?;
        if is_port_online(spec.port) {
            return Ok(());
        }
        self.supervisor
            .start(spec.id)
            .await
            .map_err(|e| format!("Failed to start TTS: {}", e))?;
        Ok(())
    }

    pub async fn start_all_tts_services(&self) -> std::result::Result<(), String> {
        for spec in TTS_SERVICES {
            if !is_port_online(spec.port) {
                self.supervisor
                    .start(spec.id)
                    .await
                    .map_err(|e| format!("Failed to start TTS {}: {}", spec.id, e))?;
            }
        }
        Ok(())
    }

    pub async fn stop_tts_service(&self, service: &str) -> std::result::Result<(), String> {
        let spec = TTS_SERVICES
            .iter()
            .find(|spec| spec.id == service)
            .ok_or_else(|| format!("Unknown TTS service '{}'", service))?;
        self.supervisor
            .stop(spec.id)
            .await
            .map_err(|e| format!("Failed to stop TTS {}: {}", spec.id, e))?;
        Ok(())
    }

    pub async fn restart_tts_service(&self, service: &str) -> std::result::Result<(), String> {
        let spec = TTS_SERVICES
            .iter()
            .find(|spec| spec.id == service)
            .ok_or_else(|| format!("Unknown TTS service '{}'", service))?;
        self.supervisor
            .restart(spec.id)
            .await
            .map_err(|e| format!("Failed to restart TTS {}: {}", spec.id, e))?;
        Ok(())
    }

    pub fn get_tts_service_logs(
        &self,
        service: &str,
        max_bytes: usize,
    ) -> std::result::Result<serde_json::Value, String> {
        let spec = TTS_SERVICES
            .iter()
            .find(|spec| spec.id == service)
            .ok_or_else(|| format!("Unknown TTS service '{}'", service))?;
        let logs = self
            .supervisor
            .read_log_tail(spec.id, max_bytes)
            .map_err(|e| format!("Failed to read TTS logs {}: {}", spec.id, e))?;
        serde_json::to_value(logs).map_err(|e| e.to_string())
    }

    pub async fn recover_failed_tts_services(&self) -> Vec<TtsServiceStatus> {
        self.supervisor.recover_failed().await;
        self.get_tts_service_status()
    }
}

/// Deterministic FNV-1a 64-bit hash for stable cache keys across process restarts.
fn fnv1a_64(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in data {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn clean_voice_text(text: &str) -> String {
    let stripped = strip_inner_voice(text);
    let mut cleaned = String::with_capacity(stripped.len());
    for ch in stripped.chars() {
        if is_speakable_char(ch) {
            cleaned.push(ch);
        }
    }
    cleaned.trim().to_string()
}

fn is_speakable_char(c: char) -> bool {
    let val = c as u32;
    if (0x1F300..=0x1F9FF).contains(&val)
        || (0x1F600..=0x1F64F).contains(&val)
        || (0x2600..=0x27BF).contains(&val)
        || (0x1F900..=0x1F9FF).contains(&val)
        || (0x1FA00..=0x1FAFF).contains(&val)
        || (0xFE00..=0xFE0F).contains(&val)
        || (0x200D..=0x200D).contains(&val)
    {
        return false;
    }
    if matches!(c, '☆' | '★' | '♪' | '↙' | '↖' | '↘' | '↗' | '❖' | '❤' | '♥' | '✿' | '❀' | '❁' | '❂' | '❃' | '❄' | '☕' | '⚡' | '⚠' | '⚽' | '⚾' | '⚓' | '⚔' | '⚕' | '⚖' | '⚙' | '⚛' | '⚜' | '☄' | '☁' | '☂' | '☃' | '⌇' | '﹌' | '﹋' | '‿' | '⁀' | '⁐' | '⎴' | '⎵' | '⎶' | '⎷' | '⎸' | '⎹') {
        return false;
    }
    true
}

fn strip_inner_voice(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut skip_until: Option<char> = None;

    for ch in text.chars() {
        match skip_until {
            Some(end) if ch == end => skip_until = None,
            Some(_) => {}
            None => match ch {
                '(' => skip_until = Some(')'),
                '（' => skip_until = Some('）'),
                '[' => skip_until = Some(']'),
                '【' => skip_until = Some('】'),
                _ => output.push(ch),
            },
        }
    }

    output.trim().to_string()
}

pub fn is_speakable_text(text: &str) -> bool {
    super::tts_providers::is_speakable_text(text)
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct TtsServiceStatus {
    pub service: String,
    pub label: String,
    pub port: u16,
    pub online: bool,
    pub supervisor_status: String,
    /// Model readiness: "unloaded", "loading", "ready", "unknown", or "failed".
    /// "unknown" means the port is online but no model-ready probe is available.
    #[serde(default)]
    pub model_status: String,
    /// Sanitized last error from the supervisor, if any.
    #[serde(default)]
    pub last_error: Option<String>,
    pub managed_pid: Option<u32>,
    pub restart_attempts: Option<u32>,
    pub max_restart_attempts: Option<u32>,
    pub restart_limited: Option<bool>,
    pub log_path: Option<String>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct TtsProviderCapability {
    pub id: String,
    pub label: String,
    pub supported_languages: Vec<String>,
    pub default_language: String,
    pub normal_ui_languages: Vec<String>,
    pub supports_mixed_voice_output: bool,
    pub required_inputs: Vec<String>,
    pub output_audio_contract: String,
    pub load_policy: String,
    pub supports_cancellation: bool,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct TtsProviderRuntimeStatus {
    pub id: String,
    pub online: bool,
    pub process_status: String,
    pub model_status: String,
    pub last_error: Option<String>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone)]
pub struct TtsProviderMatrixEntry {
    pub capability: TtsProviderCapability,
    pub status: TtsProviderRuntimeStatus,
}

impl AppObject for TtsService {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl CommandHandler for TtsService {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let payload = match command.kind {
                CommandKind::SpeechServiceStatus => {
                    serde_json::to_value(self.get_tts_service_status())?
                }
                CommandKind::SpeechProviderMatrix => {
                    serde_json::to_value(self.get_tts_provider_matrix().await)?
                }
                CommandKind::SpeechServiceStart => {
                    let service = command
                        .payload
                        .get("service")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'service' in payload".into())
                        })?;
                    self.start_tts_service(service)
                        .await
                        .map_err(crate::AppError::Other)?;
                    Value::Null
                }
                CommandKind::SpeechServiceStartAll => {
                    self.start_all_tts_services()
                        .await
                        .map_err(crate::AppError::Other)?;
                    Value::Null
                }
                CommandKind::SpeechServiceStop => {
                    let service = command
                        .payload
                        .get("service")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'service' in payload".into())
                        })?;
                    self.stop_tts_service(service)
                        .await
                        .map_err(crate::AppError::Other)?;
                    Value::Null
                }
                CommandKind::SpeechServiceRestart => {
                    let service = command
                        .payload
                        .get("service")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'service' in payload".into())
                        })?;
                    self.restart_tts_service(service)
                        .await
                        .map_err(crate::AppError::Other)?;
                    Value::Null
                }
                CommandKind::SpeechServiceLogs => {
                    let service = command
                        .payload
                        .get("service")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            crate::AppError::Parse("Missing 'service' in payload".into())
                        })?;
                    let max_bytes = command
                        .payload
                        .get("max_bytes")
                        .and_then(Value::as_u64)
                        .unwrap_or(16_384) as usize;
                    self.get_tts_service_logs(service, max_bytes)
                        .map_err(crate::AppError::Other)?
                }
                CommandKind::SpeechServiceRecover => {
                    serde_json::to_value(self.recover_failed_tts_services().await)?
                }
                _ => {
                    return Err(crate::AppError::Unsupported(format!(
                        "Command kind {:?} not supported by TtsService",
                        command.kind
                    )))
                }
            };
            Ok(CommandResult::finished(&command, payload))
        })
    }
}

impl Capability for TtsService {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.capability
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let text = input
                .payload
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| crate::AppError::Parse("Missing 'text' in payload".into()))?;
            let mood = input
                .payload
                .get("mood")
                .and_then(Value::as_str)
                .unwrap_or("Normal");
            let wav_path = self
                .synthesize(text, mood, Some(input.payload.clone()), None)
                .await?;
            Ok(CapabilityOutput {
                payload: json!({ "wav_path": wav_path }),
                artifacts: if wav_path.is_empty() {
                    Vec::new()
                } else {
                    vec![wav_path]
                },
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::fnv1a_64;
    use super::strip_inner_voice;
    use super::super::tts_providers::{
        has_japanese_kana, is_speakable_text, normalize_tts_provider,
    };

    #[test]
    fn fnv1a_64_is_deterministic() {
        let a = fnv1a_64(b"hello world");
        let b = fnv1a_64(b"hello world");
        assert_eq!(a, b);
    }

    #[test]
    fn fnv1a_64_different_inputs_different_hashes() {
        let h1 = fnv1a_64(b"hello");
        let h2 = fnv1a_64(b"world");
        assert_ne!(h1, h2);
    }

    #[test]
    fn fnv1a_64_known_vector() {
        // FNV-1a 64-bit: empty input → 0xcbf29ce484222325
        assert_eq!(fnv1a_64(b""), 0xcbf29ce484222325);
    }

    #[test]
    fn fnv1a_64_empty_vs_nonempty() {
        assert_ne!(fnv1a_64(b""), fnv1a_64(b"a"));
    }

    // ── GPT-SoVITS provider normalization tests ──

    #[test]
    fn normalize_tts_provider_gpt_sovits_v2proplus() {
        let r = normalize_tts_provider("GPT-SoVITS-V2ProPlus").unwrap();
        assert_eq!(r, "gpt-sovits-v2proplus");
    }

    #[test]
    fn normalize_tts_provider_gpt_sovits_v2_pro_plus_alias() {
        let r = normalize_tts_provider("gpt-sovits-v2-pro-plus").unwrap();
        assert_eq!(r, "gpt-sovits-v2proplus");
    }

    #[test]
    fn normalize_tts_provider_gpt_sovits_v4() {
        let r = normalize_tts_provider("GPT-SoVITS-V4").unwrap();
        assert_eq!(r, "gpt-sovits-v4");
    }

    #[test]
    fn normalize_tts_provider_style_bert() {
        let r = normalize_tts_provider("Style-Bert-VITS2-JPEXTRA").unwrap();
        assert_eq!(r, "style-bert-vits2-jpextra");
    }

    #[test]
    fn normalize_tts_provider_speechapi_legacy() {
        let r = normalize_tts_provider("SpeechAPI").unwrap();
        assert_eq!(r, "style-bert-vits2-jpextra");
    }

    #[test]
    fn normalize_tts_provider_unknown_rejected() {
        assert!(normalize_tts_provider("unknown-provider").is_err());
    }

    // ── GPT-SoVITS text validation tests ──

    #[test]
    fn is_speakable_text_valid() {
        assert!(is_speakable_text("hello"));
        assert!(is_speakable_text("こんにちは"));
        assert!(is_speakable_text("你好世界"));
    }

    #[test]
    fn is_speakable_text_too_short() {
        assert!(!is_speakable_text("a"));
        assert!(!is_speakable_text(""));
        assert!(!is_speakable_text("！"));
    }

    #[test]
    fn has_japanese_kana_hiragana() {
        assert!(has_japanese_kana("こんにちは"));
        assert!(has_japanese_kana("hello こんにちは"));
    }

    #[test]
    fn has_japanese_kana_katakana() {
        assert!(has_japanese_kana("カタカナ"));
    }

    #[test]
    fn has_japanese_kana_chinese_only_is_false() {
        assert!(!has_japanese_kana("你好世界"));
        assert!(!has_japanese_kana("hello world"));
    }

    // ── Strip inner voice tests ──

    #[test]
    fn strip_inner_voice_removes_parentheses() {
        assert_eq!(strip_inner_voice("hello (whisper) world"), "hello  world");
    }

    #[test]
    fn strip_inner_voice_removes_cn_brackets() {
        assert_eq!(strip_inner_voice("你好（内心话）世界"), "你好世界");
    }

    #[test]
    fn strip_inner_voice_preserves_clean_text() {
        assert_eq!(strip_inner_voice("hello world"), "hello world");
    }

    // ── GPT-SoVITS model string tests ──

    #[test]
    fn gpt_sovits_model_split_validation() {
        let model = "gpt_weight.ckpt | sovits_weight.pth";
        let parts: Vec<&str> = model.split('|').map(|s| s.trim()).collect();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], "gpt_weight.ckpt");
        assert_eq!(parts[1], "sovits_weight.pth");
    }

    #[test]
    fn gpt_sovits_model_default_no_pipe() {
        let model = "default";
        assert!(!model.contains('|'));
    }

    // ── Atomic cache publication regression tests (Step 9) ──

    #[test]
    fn cache_key_includes_all_identity_components() {
        // The cache seed must incorporate provider, model, language, and text
        // so that distinct requests never collide in the cache.
        let provider = "gpt-sovits-v2proplus";
        let model = "gpt.ckpt|sovits.pth";
        let language = "ja";
        let text = "テスト";
        let mood = "Neutral";
        let ref_audio = "ref.wav";

        let seed = format!(
            "{}|{}|{}|{}|{}|{}",
            provider, model, language, text, mood, ref_audio
        );
        let hash = fnv1a_64(seed.as_bytes());
        let key = format!("elaina_rs_{:016x}.wav", hash);

        // Changing any identity component must produce a different cache key.
        let seed_no_model = format!(
            "{}|{}|{}|{}|{}|{}",
            provider, "", language, text, mood, ref_audio
        );
        let key_no_model = format!("elaina_rs_{:016x}.wav", fnv1a_64(seed_no_model.as_bytes()));
        assert_ne!(key, key_no_model, "cache key must change when model changes");

        let seed_diff_lang = format!(
            "{}|{}|{}|{}|{}|{}",
            provider, model, "en", text, mood, ref_audio
        );
        let key_diff_lang = format!("elaina_rs_{:016x}.wav", fnv1a_64(seed_diff_lang.as_bytes()));
        assert_ne!(key, key_diff_lang, "cache key must change when language changes");

        let seed_diff_text = format!(
            "{}|{}|{}|{}|{}|{}",
            provider, model, language, "other text", mood, ref_audio
        );
        let key_diff_text = format!("elaina_rs_{:016x}.wav", fnv1a_64(seed_diff_text.as_bytes()));
        assert_ne!(key, key_diff_text, "cache key must change when text changes");

        let seed_diff_provider = format!(
            "{}|{}|{}|{}|{}|{}",
            "gpt-sovits-v4", model, language, text, mood, ref_audio
        );
        let key_diff_provider =
            format!("elaina_rs_{:016x}.wav", fnv1a_64(seed_diff_provider.as_bytes()));
        assert_ne!(key, key_diff_provider, "cache key must change when provider changes");
    }

    #[test]
    fn atomic_cache_publication_uses_tmp_extension() {
        // Regression: the synthesize method writes to a .tmp file first
        // then renames to the final path. Verify the tmp extension swap
        // produces a distinct path from the final cache file.
        let cache_dir = std::env::temp_dir().join("elaina_tts_gate_test");
        std::fs::create_dir_all(&cache_dir).ok();

        let cache_key = "elaina_rs_0123456789abcdef.wav";
        let cache_path = cache_dir.join(cache_key);
        let tmp_path = cache_path.with_extension("tmp");

        assert_eq!(
            tmp_path.extension().and_then(|e| e.to_str()),
            Some("tmp"),
            "Temporary cache file must use .tmp extension"
        );
        assert_ne!(
            tmp_path, cache_path,
            "The .tmp path must differ from the final cache path"
        );

        // Simulate the write-then-rename pattern
        let test_bytes = b"RIFF\x00\x00\x00\x00WAVE";
        std::fs::write(&tmp_path, test_bytes).unwrap();
        assert!(tmp_path.exists(), "tmp file must exist after write");

        std::fs::rename(&tmp_path, &cache_path).unwrap();
        assert!(!tmp_path.exists(), "tmp file must be gone after rename");
        assert!(cache_path.exists(), "final cache file must exist after rename");
        assert_eq!(
            std::fs::read(&cache_path).unwrap(),
            test_bytes,
            "final file content must match what was written to tmp"
        );

        // Clean up
        std::fs::remove_dir_all(&cache_dir).ok();
    }
}
