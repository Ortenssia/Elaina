use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::{json, Value};

use crate::infra::audio::wav::wav_duration_ms;
use crate::infra::loader::character::VoiceDescriptor;
use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
use crate::infra::loader::outfit_profile::OutfitProfile;
use crate::infra::loader::paths::{get_elaina_world_dir, get_project_root};
use crate::interface::capability::{Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput};
use crate::interface::command::{AppCommand, CommandHandler, CommandKind, CommandResult};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::provider::StyleBertVoiceTuning;
#[cfg(feature = "local-tts")]
use crate::interface::provider::TtsSynthesisContext;
use crate::interface::registry::ObjectRegistry;
use crate::service::speech::tts_preflight::{
    validate_kokoro_zh_text, validate_voice_text, VoiceTextValidationResult,
};
use crate::Result;

const MAX_CACHE_FILES: usize = 256;
const MAX_CACHE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_SYNTHESIS_LOG_BYTES: u64 = 2 * 1024 * 1024;

pub const NATIVE_TTS_PROVIDER_ID: &str = "elaina-native-tts";
pub use crate::infra::providers::tts_indextts25::INDEXTTS25_PROVIDER_ID;
pub use crate::infra::providers::tts_kokoro_zh::KOKORO_ZH_PROVIDER_ID;

fn ensure_tts_enabled(enabled: bool) -> Result<()> {
    if enabled {
        Ok(())
    } else {
        Err(crate::AppError::Unsupported(
            "TTS synthesis is disabled for this session".into(),
        ))
    }
}

pub fn is_retired_local_python_tts(provider: &str) -> bool {
    matches!(
        provider.trim().to_ascii_lowercase().replace('_', "-").as_str(),
        "gpt-sovits-v5dev"
            | "gpt-sovits-v5-dev"
            | "gpt-sovits-v5turbo"
            | "gpt-sovits-v5-turbo"
            | "style-bert-vits2-jpextra"
            | "style-bert-vits2-extra"
            | "style-bert-vits2"
            | "style-bert-vits"
    )
}

pub fn is_native_tts_provider(provider: &str) -> bool {
    matches!(
        provider.trim().to_ascii_lowercase().replace('_', "-").as_str(),
        "elaina-native-tts" | "elaina-trt" | "tts-trt" | "elaina-native"
    )
}

pub fn is_kokoro_zh_provider(provider: &str) -> bool {
    matches!(
        provider.trim().to_ascii_lowercase().replace('_', "-").as_str(),
        "kokoro-zh-native" | "kokoro-zh" | "kokoro"
    )
}

pub fn is_indextts25_provider(provider: &str) -> bool {
    matches!(
        provider.trim().to_ascii_lowercase().replace('_', "-").as_str(),
        "indextts25-native" | "indextts25" | "indextts-2.5" | "index-tts-2.5" | "index-tts-25"
    )
}

pub fn should_route_to_kokoro_zh(provider: &str, voice_lang: &str) -> bool {
    let trimmed = provider.trim();
    if is_indextts25_provider(trimmed) {
        return false;
    }
    is_kokoro_zh_provider(trimmed)
        || (voice_lang == "zh" && (trimmed.is_empty() || is_native_tts_provider(trimmed)))
}

fn parse_indextts25_emo_vector(params: Option<&Value>) -> Result<Option<[f32; 8]>> {
    let Some(raw) = params.and_then(|p| p.get("emo_vector").or_else(|| p.get("emoVector"))) else {
        return Ok(None);
    };
    if raw.is_null() {
        return Ok(None);
    }
    let arr = raw.as_array().ok_or_else(|| {
        crate::AppError::Parse("emo_vector must be an array of 8 numbers in 0.0..=1.0".into())
    })?;
    if arr.len() != 8 {
        return Err(crate::AppError::Parse(format!(
            "emo_vector must contain exactly 8 elements, got {}",
            arr.len()
        )));
    }
    let mut vec8 = [0.0f32; 8];
    for (i, item) in arr.iter().enumerate() {
        let val = item.as_f64().filter(|v| v.is_finite()).ok_or_else(|| {
            crate::AppError::Parse(format!("emo_vector[{i}] must be a finite number"))
        })?;
        vec8[i] = val.clamp(0.0, 1.0) as f32;
    }
    Ok(Some(vec8))
}

fn parse_indextts25_emo_alpha(params: Option<&Value>) -> f32 {
    params
        .and_then(|p| p.get("emo_alpha").or_else(|| p.get("emoAlpha")))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.0, 1.0) as f32)
        .unwrap_or(0.65)
}

fn build_indextts25_cache_suffix(
    ref_audio: &Path,
    emo_vector: Option<&[f32; 8]>,
    emo_alpha: f32,
    emo_audio: Option<&Path>,
) -> String {
    let ref_str = ref_audio.to_string_lossy().replace('\\', "/");
    let vec_str = emo_vector
        .map(|v| {
            format!(
                "{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}",
                v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]
            )
        })
        .unwrap_or_else(|| "none".into());
    let emo_audio_str = emo_audio
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| "none".into());
    format!(
        "|ref={ref_str}|emo_alpha={emo_alpha:.3}|emo_vec={vec_str}|emo_audio={emo_audio_str}"
    )
}

fn resolve_kokoro_voice_expr(params: Option<&Value>, configured_model: &str) -> String {
    let from_params = params.and_then(|p| {
        p.get("voice")
            .or_else(|| p.get("style"))
            .or_else(|| p.get("model"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    });
    if let Some(expr) = from_params {
        return expr.to_string();
    }
    let cfg = configured_model.trim();
    if !cfg.is_empty()
        && !matches!(
            cfg.to_ascii_lowercase().as_str(),
            "tts-1" | "tts-1-hd" | "gpt-4o-mini-tts" | "elaina-native-tts"
        )
    {
        return cfg.to_string();
    }
    #[cfg(feature = "local-tts")]
    {
        elaina_tts_native::KOKORO_DEFAULT_NARRATOR_VOICE.to_string()
    }
    #[cfg(not(feature = "local-tts"))]
    {
        crate::infra::providers::tts_kokoro_zh::KOKORO_DEFAULT_NARRATOR_VOICE.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn build_tts_cache_seed(
    provider_name: &str,
    model_identity: &str,
    voice_lang: &str,
    clean: &str,
    effective_mood: &str,
    synthesis_speed: Option<f64>,
    effective_style_weight: Option<f64>,
    cache_tuning: &StyleBertVoiceTuning,
    outfit_identity: Option<&str>,
    assist_text: Option<&str>,
    prosody_anchor: Option<&str>,
    voice_override: Option<&str>,
    ref_audio_override: Option<&Path>,
) -> String {
    let mut cache_seed = format!(
        "tts-v3|{}|{}|{}|{}|{}|{:.4}|{:.2}|{:.2}|{:.2}|{:.2}{}",
        provider_name,
        model_identity,
        voice_lang,
        clean,
        effective_mood,
        synthesis_speed.unwrap_or(1.0),
        effective_style_weight.unwrap_or(1.2),
        cache_tuning.rhythm_variation,
        cache_tuning.voice_variation,
        cache_tuning.pause_variation,
        outfit_identity.unwrap_or_default(),
    );
    if let Some(assist) = assist_text {
        cache_seed.push_str(&format!("|assist={assist}"));
    }
    if let Some(anchor) = prosody_anchor {
        cache_seed.push_str(&format!("|anchor={anchor}"));
    }
    if let Some(voice) = voice_override.map(str::trim).filter(|s| !s.is_empty()) {
        cache_seed.push_str(&format!("|voice={voice}"));
    }
    if let Some(ref_path) = ref_audio_override {
        let ref_str = ref_path.to_string_lossy().replace('\\', "/");
        if !ref_str.trim().is_empty() {
            cache_seed.push_str(&format!("|ref={ref_str}"));
        }
    }
    cache_seed
}

fn effective_skin_from_reader(
    effective_skin: &dyn Fn() -> String,
    configured_skin: &str,
) -> String {
    let skin = effective_skin();
    if skin.trim().is_empty() {
        configured_skin.to_string()
    } else {
        skin
    }
}

#[cfg(feature = "local-tts")]
fn resolve_scoped_ref_audio_override(root: &Path, raw: &str) -> Result<PathBuf> {
    let candidate = Path::new(raw);
    let joined = if candidate.is_relative() {
        root.join(candidate)
    } else {
        candidate.to_path_buf()
    };
    let canonical = std::fs::canonicalize(&joined).map_err(|_| {
        crate::AppError::NotFound(format!(
            "Reference audio override not found at {}",
            joined.display()
        ))
    })?;
    let ext = canonical
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "wav" | "mp3" | "flac" | "ogg") {
        return Err(crate::AppError::Parse(
            "Reference audio override must be .wav, .mp3, .flac, or .ogg".into(),
        ));
    }
    let allowed_roots = [root.join("Data"), root.join("Characters"), root.join("Voice")];
    let within_allowed = allowed_roots.iter().any(|allowed| {
        std::fs::canonicalize(allowed)
            .map(|canon_root| canonical.starts_with(&canon_root))
            .unwrap_or(false)
    });
    if !within_allowed {
        return Err(crate::AppError::PermissionDenied(
            "Reference audio override must reside within project Data/, Characters/, or Voice/"
                .into(),
        ));
    }
    Ok(canonical)
}

fn resolve_default_ref_audio(root: &Path, mood: &str) -> PathBuf {
    let voice_dir = root.join("Characters").join("Elaina").join("Voice");
    let mood_candidate = voice_dir.join(format!("{mood}.wav"));
    if mood_candidate.exists() {
        return mood_candidate;
    }
    let default_candidate = voice_dir.join("Normal.wav");
    if default_candidate.exists() {
        return default_candidate;
    }
    voice_dir.join("ref.wav")
}

fn resolve_outfit_delivery(
    profile: Option<&OutfitProfile>,
    mood: &str,
) -> (
    Option<f64>,
    Option<f64>,
    Option<StyleBertVoiceTuning>,
    String,
) {
    let voice = profile.and_then(|profile| profile.voice.as_ref());
    let speed = voice.map(|voice| voice.speed.clamp(0.75, 1.25));
    let style_weight = voice.map(|voice| voice.style_weight.clamp(0.0, 2.0));
    let style_bert_tuning = voice.map(|voice| StyleBertVoiceTuning {
        rhythm_variation: voice.rhythm_variation.clamp(0.0, 1.0),
        voice_variation: voice.voice_variation.clamp(0.1, 2.0),
        pause_variation: voice.pause_variation.clamp(0.1, 2.0),
    });
    let effective_mood = if mood.trim().is_empty() {
        voice
            .map(|voice| voice.default_mood.as_str())
            .unwrap_or(mood)
            .to_string()
    } else {
        mood.to_string()
    };
    (speed, style_weight, style_bert_tuning, effective_mood)
}

fn looks_like_audio(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    (&bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE")
        || &bytes[0..3] == b"ID3"
        || (bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
        || &bytes[0..4] == b"OggS"
        || &bytes[0..4] == b"fLaC"
}

pub fn is_speakable_text(text: &str) -> bool {
    text.chars().any(|ch| ch.is_alphanumeric())
}

pub struct TtsResourceRelease {
    pub services_stopped: usize,
    pub active_speech_skipped: bool,
    pub errors: Vec<String>,
}

pub type RemoteTtsPeerResolver = Arc<dyn Fn() -> Option<(String, String)> + Send + Sync>;

pub struct TtsService {
    metadata: ObjectMetadata,
    capability: CapabilityDescriptor,
    config: Arc<std::sync::RwLock<RuntimeConfig>>,
    effective_skin: Arc<dyn Fn() -> String + Send + Sync>,
    active_character_id: Arc<dyn Fn() -> String + Send + Sync>,
    cache_dir: PathBuf,
    synthesis_log_dir: PathBuf,
    voice_desc: Option<VoiceDescriptor>,
    #[cfg_attr(not(feature = "local-tts"), allow(dead_code))]
    registry: Arc<ObjectRegistry>,
    http_client: reqwest::Client,
    #[cfg(not(feature = "local-tts"))]
    remote_tts_client: reqwest::Client,
    #[allow(dead_code)]
    remote_tts_peer: Option<RemoteTtsPeerResolver>,
    enabled: AtomicBool,
}

impl TtsService {
    pub fn audio_duration_ms(path: &Path) -> Result<u32> {
        wav_duration_ms(path)
    }

    pub fn new(
        config: Arc<std::sync::RwLock<RuntimeConfig>>,
        effective_skin: Arc<dyn Fn() -> String + Send + Sync>,
        active_character_id: Arc<dyn Fn() -> String + Send + Sync>,
        registry: Arc<ObjectRegistry>,
    ) -> Self {
        let cache_dir = get_project_root().join("Data").join("tts_cache");
        let _ = std::fs::create_dir_all(&cache_dir);
        let synthesis_log_dir = get_elaina_world_dir().join("Runtime").join("logs");
        let _ = std::fs::create_dir_all(&synthesis_log_dir);
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        #[cfg(not(feature = "local-tts"))]
        let remote_tts_client = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(45))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            metadata: ObjectMetadata::new("service.tts", ObjectType::Service, "TTS Speech Service"),
            capability: CapabilityDescriptor {
                id: "capability.speech_synthesis".into(),
                kind: CapabilityKind::SpeechSynthesis,
                name: "Speech Synthesis".into(),
                description: "Synthesize character voice via Remote TTS API or native Rust ONNX (elaina-tts-native).".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" },
                        "mood": { "type": "string" },
                        "speed": { "type": "number" },
                        "provider": { "type": "string" },
                        "model": { "type": "string" },
                        "language": { "type": "string" }
                    },
                    "required": ["text"]
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": { "wav_path": { "type": "string" } }
                }),
                extra: json!({}),
            },
            config,
            effective_skin,
            active_character_id,
            cache_dir,
            synthesis_log_dir,
            voice_desc: None,
            registry,
            http_client,
            #[cfg(not(feature = "local-tts"))]
            remote_tts_client,
            remote_tts_peer: None,
            enabled: AtomicBool::new(true),
        }
    }

    pub fn with_remote_tts_peer(mut self, resolver: RemoteTtsPeerResolver) -> Self {
        self.remote_tts_peer = Some(resolver);
        self
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn incremental_renderer_selected(&self) -> bool {
        true
    }

    pub fn prewarm_native_tts_async(&self) {
        let config = self.config.read().unwrap().clone();
        if !is_native_tts_provider(&config.tts_primary.provider) {
            return;
        }
        #[cfg(feature = "local-tts")]
        crate::infra::providers::tts_elaina_native::shared_native_tts_actor().prewarm_async();
    }

    pub async fn release_idle_managed_services(&self) -> TtsResourceRelease {
        prune_tts_cache(&self.cache_dir, MAX_CACHE_FILES, MAX_CACHE_BYTES);
        #[allow(unused_mut)]
        let mut services_stopped = 0usize;
        #[allow(unused_mut)]
        let mut errors = Vec::new();
        #[cfg(feature = "local-tts")]
        {
            let actor = crate::infra::providers::tts_elaina_native::shared_native_tts_actor();
            let was_loaded = actor
                .status()
                .map(|s| s.power_state != elaina_tts_native::PowerState::L2DeepSleep)
                .unwrap_or(false);
            if was_loaded {
                match actor.unload_l2() {
                    Ok(()) => services_stopped += 1,
                    Err(err) => errors.push(err.to_string()),
                }
            }
        }
        if crate::infra::providers::tts_kokoro_zh::unload_shared_kokoro_zh() {
            services_stopped += 1;
        }
        if crate::infra::providers::tts_indextts25::unload_shared_indextts25() {
            services_stopped += 1;
        }
        TtsResourceRelease {
            services_stopped,
            active_speech_skipped: false,
            errors,
        }
    }

    pub async fn synthesize(
        &self,
        text: &str,
        mood: &str,
        params: Option<Value>,
        cancellation_flag: Option<Arc<AtomicBool>>,
    ) -> Result<String> {
        ensure_tts_enabled(self.is_enabled())?;
        let requested_speed = params
            .as_ref()
            .and_then(|p| p.get("speed"))
            .map(|speed| {
                speed
                    .as_f64()
                    .filter(|s| s.is_finite() && (0.5..=2.0).contains(s))
                    .ok_or_else(|| {
                        crate::AppError::Parse(
                            "TTS speed must be a number between 0.5 and 2.0".into(),
                        )
                    })
            })
            .transpose()?;

        if cancellation_flag
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(crate::AppError::Other("TTS synthesis cancelled".into()));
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

        let provider_raw = config.tts_primary.provider.trim().to_string();
        let voice_lang = if config.companion.tts_speech_language.is_empty() {
            "ja".to_string()
        } else {
            config.companion.tts_speech_language.clone()
        };

        let is_indextts25 = is_indextts25_provider(&provider_raw);
        let is_kokoro_zh = !is_indextts25 && should_route_to_kokoro_zh(&provider_raw, &voice_lang);
        if !is_indextts25 && !is_kokoro_zh && provider_raw.is_empty() {
            return Ok(String::new());
        }
        if !is_indextts25 && !is_kokoro_zh && is_retired_local_python_tts(&provider_raw) {
            return Err(crate::AppError::Config(format!(
                "Local Python TTS provider '{provider_raw}' has been removed. Select a configured remote TTS API provider or '{NATIVE_TTS_PROVIDER_ID}' (native ONNX) in Settings."
            )));
        }

        let is_native = !is_indextts25 && !is_kokoro_zh && is_native_tts_provider(&provider_raw);
        let provider_name = if is_indextts25 {
            INDEXTTS25_PROVIDER_ID.to_string()
        } else if is_kokoro_zh {
            KOKORO_ZH_PROVIDER_ID.to_string()
        } else if is_native {
            NATIVE_TTS_PROVIDER_ID.to_string()
        } else {
            provider_raw.clone()
        };

        let Some(clean) = (if is_kokoro_zh || is_indextts25 {
            preflight_voice_text_for_kokoro_zh(text)?
        } else {
            preflight_voice_text_for_synthesis(text, &voice_lang)?
        }) else {
            return Ok(String::new());
        };

        if is_native && voice_lang != "ja" {
            return Err(crate::AppError::Api(format!(
                "Provider '{NATIVE_TTS_PROVIDER_ID}' currently supports Japanese ('ja'), requested '{voice_lang}'"
            )));
        }

        let root = get_project_root();
        let model_identity = if is_kokoro_zh {
            resolve_kokoro_voice_expr(params.as_ref(), &config.tts_primary.model)
        } else if is_indextts25 {
            "indextts-2.5-fp16".to_string()
        } else {
            config.tts_primary.model.clone()
        };

        let (
            outfit_speed,
            outfit_style_weight,
            outfit_style_bert_tuning,
            effective_mood,
            outfit_identity,
        ) = self.resolve_outfit_voice(&config, mood);

        let assist_text = params
            .as_ref()
            .and_then(|p| p.get("assist_text"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let prosody_anchor = params
            .as_ref()
            .and_then(|p| p.get("prosody_anchor"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let param_style_weight = params
            .as_ref()
            .and_then(|p| p.get("style_weight"))
            .and_then(Value::as_f64)
            .filter(|w| w.is_finite() && (0.0..=2.0).contains(w));
        let effective_style_weight = param_style_weight.or(outfit_style_weight);
        let synthesis_speed = requested_speed.or(outfit_speed);

        let explicit_ref_audio = params
            .as_ref()
            .and_then(|p| p.get("ref_audio_path").or_else(|| p.get("refAudioPath")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let ref_audio = if let Some(override_raw) = explicit_ref_audio {
            #[cfg(feature = "local-tts")]
            {
                resolve_scoped_ref_audio_override(&root, override_raw)?
            }
            #[cfg(not(feature = "local-tts"))]
            {
                PathBuf::from(override_raw)
            }
        } else if is_indextts25 {
            crate::infra::providers::tts_indextts25::default_indextts25_ref_audio(&root)
                .map(|rel| root.join(rel))
                .unwrap_or_else(|| resolve_default_ref_audio(&root, &effective_mood))
        } else if let Some(ref desc) = self.voice_desc {
            desc.ref_audio_map
                .get(effective_mood.as_str())
                .map(|path| {
                    if path.is_relative() {
                        root.join(path)
                    } else {
                        path.clone()
                    }
                })
                .filter(|path| path.exists())
                .unwrap_or_else(|| resolve_default_ref_audio(&root, &effective_mood))
        } else {
            resolve_default_ref_audio(&root, &effective_mood)
        };

        let emo_vector = if is_indextts25 {
            parse_indextts25_emo_vector(params.as_ref())?
        } else {
            None
        };
        let emo_alpha = if is_indextts25 {
            parse_indextts25_emo_alpha(params.as_ref())
        } else {
            0.0
        };
        let explicit_emo_audio = params
            .as_ref()
            .and_then(|p| p.get("emo_audio_path").or_else(|| p.get("emoAudioPath")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let emo_audio_path = if is_indextts25 {
            #[cfg(feature = "local-tts")]
            {
                explicit_emo_audio
                    .map(|raw| resolve_scoped_ref_audio_override(&root, raw))
                    .transpose()?
            }
            #[cfg(not(feature = "local-tts"))]
            {
                explicit_emo_audio.map(PathBuf::from)
            }
        } else {
            None
        };

        let voice_override = params
            .as_ref()
            .and_then(|p| p.get("voice"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let ref_audio_cache_override = explicit_ref_audio.map(|_| ref_audio.as_path());
        let cache_tuning = outfit_style_bert_tuning.unwrap_or_default();
        let mut cache_seed = build_tts_cache_seed(
            &provider_name,
            &model_identity,
            &voice_lang,
            &clean,
            &effective_mood,
            synthesis_speed,
            effective_style_weight,
            &cache_tuning,
            outfit_identity.as_deref(),
            assist_text.as_deref(),
            prosody_anchor.as_deref(),
            voice_override,
            ref_audio_cache_override,
        );
        if is_indextts25 {
            cache_seed.push_str(&build_indextts25_cache_suffix(
                &ref_audio,
                emo_vector.as_ref(),
                emo_alpha,
                emo_audio_path.as_deref(),
            ));
        }

        let cache_hash = fnv1a_64(cache_seed.as_bytes());
        let cache_path = self.cache_dir.join(format!("elaina_rs_{:016x}.wav", cache_hash));
        let cache_hit = crate::infra::audio::wav::is_valid_cached_wav(&cache_path);
        let cache_only = params
            .as_ref()
            .is_some_and(|params| params["cache_only"] == true);

        if !cache_only {
            append_synthesis_log(
                &self.synthesis_log_dir,
                &provider_name,
                &voice_lang,
                &effective_mood,
                clean.len(),
                cache_hit,
                &clean,
            );
        }

        if cancellation_flag
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(crate::AppError::Other("TTS synthesis cancelled".into()));
        }
        if cache_hit {
            return Ok(cache_path.to_string_lossy().to_string());
        }
        if cache_only {
            return Ok(String::new());
        }

        let bytes = if is_indextts25 {
            #[cfg(feature = "local-tts")]
            {
                if !ref_audio.is_file() {
                    return Err(crate::AppError::NotFound(format!(
                        "IndexTTS-2.5 reference audio not found at {}",
                        ref_audio.display()
                    )));
                }
                let engine =
                    Arc::clone(crate::infra::providers::tts_indextts25::shared_indextts25_engine());
                let mut req =
                    elaina_tts_native::IndexTts25Request::new(clean.clone(), ref_audio.clone());
                req.lang = match voice_lang.as_str() {
                    "en" => "en".into(),
                    "ja" => "ja".into(),
                    _ => "zh".into(),
                };
                req.emo_vector = emo_vector;
                req.emo_alpha = emo_alpha;
                req.emo_audio_path = emo_audio_path.clone();
                req.speed = synthesis_speed.unwrap_or(1.0).clamp(0.6, 1.6) as f32;
                let cancel = cancellation_flag.clone();
                let out = tokio::task::spawn_blocking(move || engine.synthesize(&req, cancel))
                    .await
                    .map_err(|error| {
                        crate::AppError::Api(format!("IndexTTS-2.5 TTS join error: {error}"))
                    })?
                    .map_err(|error| crate::AppError::Api(error.to_string()))?;
                out.wav_bytes
            }
            #[cfg(not(feature = "local-tts"))]
            {
                let Some(remote_bytes) = self
                    .synthesize_via_remote_pc_peer(
                        &clean,
                        &effective_mood,
                        &provider_name,
                        &model_identity,
                        &voice_lang,
                        synthesis_speed,
                        params.as_ref(),
                        voice_override,
                        explicit_ref_audio,
                        emo_vector,
                        Some(emo_alpha),
                        explicit_emo_audio,
                        cancellation_flag.as_ref(),
                    )
                    .await?
                else {
                    return Ok(String::new());
                };
                remote_bytes
            }
        } else if is_kokoro_zh {
            #[cfg(feature = "local-tts")]
            {
                let engine =
                    Arc::clone(crate::infra::providers::tts_kokoro_zh::shared_kokoro_zh_engine());
                let clean_owned = clean.clone();
                let voice_expr_owned = model_identity.clone();
                let speed_f32 = synthesis_speed.unwrap_or(1.0).clamp(0.6, 1.6) as f32;
                let cancel = cancellation_flag.clone();
                let out = tokio::task::spawn_blocking(move || {
                    engine.synthesize(&clean_owned, &voice_expr_owned, speed_f32, cancel)
                })
                .await
                .map_err(|error| {
                    crate::AppError::Api(format!("Kokoro ZH TTS join error: {error}"))
                })?
                .map_err(|error| crate::AppError::Api(error.to_string()))?;
                out.wav_bytes
            }
            #[cfg(not(feature = "local-tts"))]
            {
                let Some(remote_bytes) = self
                    .synthesize_via_remote_pc_peer(
                        &clean,
                        &effective_mood,
                        &provider_name,
                        &model_identity,
                        &voice_lang,
                        synthesis_speed,
                        params.as_ref(),
                        voice_override,
                        explicit_ref_audio,
                        None,
                        None,
                        None,
                        cancellation_flag.as_ref(),
                    )
                    .await?
                else {
                    return Ok(String::new());
                };
                remote_bytes
            }
        } else if is_native {
            #[cfg(feature = "local-tts")]
            {
                let provider_id = format!("provider.{NATIVE_TTS_PROVIDER_ID}");
                let obj = self
                    .registry
                    .get_object(&provider_id)?
                    .ok_or_else(|| {
                        crate::AppError::Config(format!(
                            "Native ONNX TTS provider '{provider_id}' is not registered"
                        ))
                    })?;
                let tts_prov = obj.as_tts_provider().ok_or_else(|| {
                    crate::AppError::Config(format!(
                        "Object '{provider_id}' does not implement TtsProvider"
                    ))
                })?;
                let ctx = TtsSynthesisContext {
                    text: &clean,
                    mood: &effective_mood,
                    language: &voice_lang,
                    provider_id: NATIVE_TTS_PROVIDER_ID,
                    model_identity: &model_identity,
                    ref_audio_path: &ref_audio,
                    voice_descriptor: self.voice_desc.as_ref(),
                    cancellation_flag: cancellation_flag.clone(),
                    speed: synthesis_speed,
                    style_weight: effective_style_weight,
                    style_bert_tuning: outfit_style_bert_tuning,
                    assist_text: assist_text.as_deref(),
                    prosody_anchor: prosody_anchor.as_deref(),
                };
                tts_prov.synthesize(ctx).await?
            }
            #[cfg(not(feature = "local-tts"))]
            {
                let Some(remote_bytes) = self
                    .synthesize_via_remote_pc_peer(
                        &clean,
                        &effective_mood,
                        &provider_name,
                        &model_identity,
                        &voice_lang,
                        synthesis_speed,
                        params.as_ref(),
                        voice_override,
                        explicit_ref_audio,
                        None,
                        None,
                        None,
                        cancellation_flag.as_ref(),
                    )
                    .await?
                else {
                    return Ok(String::new());
                };
                remote_bytes
            }
        } else {
            let provider_cfg = config.providers.get(&provider_name).ok_or_else(|| {
                crate::AppError::Config(format!(
                    "TTS provider '{provider_name}' is not configured. Configure a remote OpenAI-compatible TTS provider or select '{NATIVE_TTS_PROVIDER_ID}'."
                ))
            })?;
            self.synthesize_remote_api(
                provider_cfg,
                &provider_name,
                &model_identity,
                &clean,
                synthesis_speed.unwrap_or(1.0),
                voice_override,
            )
            .await?
        };

        if !looks_like_audio(&bytes) {
            return Err(crate::AppError::Api(format!(
                "TTS provider '{provider_name}' returned non-audio payload"
            )));
        }

        publish_cache_atomically(&cache_path, &bytes, || {
            cancellation_flag
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
        })?;
        // Prune TTS cache asynchronously every 16 cache writes so TTFA never blocks on
        // scanning up to 256 files on disk.
        static TTS_CACHE_WRITE_COUNTER: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        if TTS_CACHE_WRITE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 16 == 0 {
            let prune_dir = self.cache_dir.clone();
            tokio::task::spawn_blocking(move || {
                prune_tts_cache(&prune_dir, MAX_CACHE_FILES, MAX_CACHE_BYTES);
            });
        }
        Ok(cache_path.to_string_lossy().to_string())
    }

    #[cfg(not(feature = "local-tts"))]
    #[allow(clippy::too_many_arguments)]
    async fn synthesize_via_remote_pc_peer(
        &self,
        text: &str,
        mood: &str,
        provider: &str,
        model: &str,
        language: &str,
        speed: Option<f64>,
        params: Option<&Value>,
        voice_override: Option<&str>,
        ref_audio_path: Option<&str>,
        emo_vector: Option<[f32; 8]>,
        emo_alpha: Option<f32>,
        emo_audio_path: Option<&str>,
        cancellation_flag: Option<&Arc<AtomicBool>>,
    ) -> Result<Option<Vec<u8>>> {
        let Some((raw_url, raw_token)) = self.remote_tts_peer.as_ref().and_then(|resolver| resolver())
        else {
            return Err(crate::AppError::Unsupported(
                "PC 语音服务离线或未配对，当前仅支持文本游玩".into(),
            ));
        };
        let base_url = raw_url.trim().trim_end_matches('/');
        let token = raw_token.trim();
        if base_url.is_empty() || token.is_empty() {
            return Err(crate::AppError::Unsupported(
                "PC 语音服务离线或未配对，当前仅支持文本游玩".into(),
            ));
        }

        let mut body = serde_json::Map::new();
        body.insert("text".into(), json!(text));
        body.insert("mood".into(), json!(mood));
        body.insert("provider".into(), json!(provider));
        if !model.trim().is_empty() {
            body.insert("model".into(), json!(model));
        }
        if !language.trim().is_empty() {
            body.insert("language".into(), json!(language));
        }
        if let Some(spd) = speed {
            body.insert("speed".into(), json!(spd));
        }
        if let Some(speaker) = params
            .and_then(|p| p.get("speaker"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            body.insert("speaker".into(), json!(speaker));
        }
        if let Some(style) = params
            .and_then(|p| p.get("style"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            body.insert("style".into(), json!(style));
        }
        if let Some(voice) = voice_override {
            body.insert("voice".into(), json!(voice));
        }
        if let Some(ref_audio) = ref_audio_path {
            body.insert("ref_audio_path".into(), json!(ref_audio));
        }
        if let Some(vec8) = emo_vector {
            body.insert("emo_vector".into(), json!(vec8));
        }
        if let Some(alpha) = emo_alpha {
            body.insert("emo_alpha".into(), json!(alpha));
        }
        if let Some(emo_audio) = emo_audio_path {
            body.insert("emo_audio_path".into(), json!(emo_audio));
        }

        let endpoint = format!("{base_url}/api/sync/tts/synthesize");
        let resp = self
            .remote_tts_client
            .post(&endpoint)
            .bearer_auth(token)
            .json(&Value::Object(body))
            .send()
            .await
            .map_err(|_| {
                crate::AppError::Unsupported(
                    "PC 语音服务离线或未配对，当前仅支持文本游玩".into(),
                )
            })?;

        if cancellation_flag.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(crate::AppError::Other("TTS synthesis cancelled".into()));
        }

        let status = resp.status();
        if status == reqwest::StatusCode::NO_CONTENT {
            return Ok(None);
        }
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(crate::AppError::PermissionDenied(
                "PC 语音服务鉴权失败，请重新扫码配对".into(),
            ));
        }
        if status.is_server_error() {
            return Err(crate::AppError::Unsupported(
                "PC 语音服务暂不可用，当前仅支持文本游玩".into(),
            ));
        }
        if !status.is_success() {
            let detail = resp.text().await.unwrap_or_default();
            return Err(crate::AppError::Api(format!(
                "PC 语音合成请求失败 (HTTP {status}): {}",
                detail.chars().take(180).collect::<String>()
            )));
        }
        let bytes = resp.bytes().await.map_err(|_| {
            crate::AppError::Unsupported(
                "PC 语音服务离线或连接中断，当前仅支持文本游玩".into(),
            )
        })?;
        Ok(Some(bytes.to_vec()))
    }

    async fn synthesize_remote_api(
        &self,
        provider_cfg: &ProviderConfig,
        provider_name: &str,
        model: &str,
        text: &str,
        speed: f64,
        voice_override: Option<&str>,
    ) -> Result<Vec<u8>> {
        let base_url = provider_cfg.base_url.trim().trim_end_matches('/');
        if base_url.is_empty() {
            return Err(crate::AppError::Config(format!(
                "Remote TTS provider '{provider_name}' has an empty base_url"
            )));
        }
        let endpoint = if base_url.ends_with("/audio/speech") {
            base_url.to_string()
        } else {
            format!("{base_url}/audio/speech")
        };
        let model_name = if model.trim().is_empty() {
            "tts-1"
        } else {
            model.trim()
        };
        let voice = voice_override
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("alloy");
        let body = json!({
            "model": model_name,
            "input": text,
            "voice": voice,
            "response_format": "wav",
            "speed": speed.clamp(0.5, 2.0),
        });

        let mut req = self.http_client.post(&endpoint).json(&body);
        if !provider_cfg.api_key.trim().is_empty() {
            req = req.bearer_auth(provider_cfg.api_key.trim());
        }
        let resp = req.send().await.map_err(|error| {
            crate::AppError::Api(format!(
                "Remote TTS request to '{provider_name}' failed: {error}"
            ))
        })?;
        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            return Err(crate::AppError::Api(format!(
                "Remote TTS provider '{provider_name}' returned HTTP {status}: {}",
                detail.chars().take(240).collect::<String>()
            )));
        }
        let bytes = resp.bytes().await.map_err(|error| {
            crate::AppError::Api(format!(
                "Failed reading remote TTS audio from '{provider_name}': {error}"
            ))
        })?;
        Ok(bytes.to_vec())
    }

    fn resolve_outfit_voice(
        &self,
        config: &RuntimeConfig,
        mood: &str,
    ) -> (
        Option<f64>,
        Option<f64>,
        Option<StyleBertVoiceTuning>,
        String,
        Option<String>,
    ) {
        let skin = effective_skin_from_reader(&*self.effective_skin, &config.companion.skin);
        let active_character = (self.active_character_id)();
        let profile = if skin.is_empty() {
            None
        } else {
            cached_outfit_profile(&active_character, &skin)
        };
        let (speed, style_weight, style_bert_tuning, effective_mood) =
            resolve_outfit_delivery(profile.as_ref(), mood);
        let outfit_identity = profile
            .as_ref()
            .map(|_| format!("|outfit={}", skin.replace('\\', "/")));
        (
            speed,
            style_weight,
            style_bert_tuning,
            effective_mood,
            outfit_identity,
        )
    }

    pub async fn get_tts_provider_matrix(&self) -> Vec<TtsProviderMatrixEntry> {
        let mut entries = Vec::new();
        #[cfg(feature = "local-tts")]
        let (native_online, native_error) = {
            let native_status = crate::infra::providers::tts_elaina_native::shared_native_tts_actor()
                .status()
                .ok();
            let online = native_status.as_ref().is_some_and(|s| s.bundle_ready);
            let err = native_status
                .as_ref()
                .filter(|s| !s.bundle_ready)
                .map(|s| s.capability.reason.clone());
            (online, err)
        };
        #[cfg(not(feature = "local-tts"))]
        let (native_online, native_error) = (
            false,
            Some("Local TTS disabled on mobile build".to_string()),
        );
        entries.push(TtsProviderMatrixEntry {
            capability: TtsProviderCapability {
                id: NATIVE_TTS_PROVIDER_ID.into(),
                label: "Elaina Native ONNX (Local Rust)".into(),
                supported_languages: vec!["ja".into()],
                default_language: "ja".into(),
                normal_ui_languages: vec!["ja".into()],
                supports_mixed_voice_output: false,
                required_inputs: vec!["text".into()],
                output_audio_contract: "wav".into(),
                load_policy: "in_process_onnx".into(),
                supports_cancellation: true,
            },
            status: TtsProviderRuntimeStatus {
                id: NATIVE_TTS_PROVIDER_ID.into(),
                online: native_online,
                process_status: if native_online { "ready" } else { "unconfigured" }.into(),
                model_status: if native_online { "ready" } else { "missing_bundle" }.into(),
                last_error: native_error,
            },
        });

        #[cfg(feature = "local-tts")]
        let (kokoro_online, kokoro_error) = {
            let kokoro_status =
                crate::infra::providers::tts_kokoro_zh::shared_kokoro_zh_engine().bundle_status();
            let online = kokoro_status.ready;
            let err = if online {
                None
            } else {
                Some(format!(
                    "Kokoro-82M-v1.1-zh bundle missing: {}",
                    kokoro_status.missing_files.join(", ")
                ))
            };
            (online, err)
        };
        #[cfg(not(feature = "local-tts"))]
        let (kokoro_online, kokoro_error) = (
            false,
            Some("Local TTS disabled on mobile build".to_string()),
        );
        entries.push(TtsProviderMatrixEntry {
            capability: TtsProviderCapability {
                id: KOKORO_ZH_PROVIDER_ID.into(),
                label: "Kokoro-82M-v1.1-zh (Local Rust CPU)".into(),
                supported_languages: vec!["zh".into(), "en".into()],
                default_language: "zh".into(),
                normal_ui_languages: vec!["zh".into(), "en".into()],
                supports_mixed_voice_output: true,
                required_inputs: vec!["text".into()],
                output_audio_contract: "wav".into(),
                load_policy: "in_process_onnx_cpu".into(),
                supports_cancellation: true,
            },
            status: TtsProviderRuntimeStatus {
                id: KOKORO_ZH_PROVIDER_ID.into(),
                online: kokoro_online,
                process_status: if kokoro_online { "ready" } else { "unconfigured" }.into(),
                model_status: if kokoro_online { "ready" } else { "missing_bundle" }.into(),
                last_error: kokoro_error,
            },
        });

        #[cfg(feature = "local-tts")]
        let (index_online, index_error) = {
            let index_status =
                crate::infra::providers::tts_indextts25::shared_indextts25_engine().bundle_status();
            let online = index_status.ready;
            let err = if online {
                None
            } else {
                Some(format!(
                    "IndexTTS-2.5 bundle missing: {}",
                    index_status.missing_files.join(", ")
                ))
            };
            (online, err)
        };
        #[cfg(not(feature = "local-tts"))]
        let (index_online, index_error) = (
            false,
            Some("Local TTS disabled on mobile build".to_string()),
        );
        entries.push(TtsProviderMatrixEntry {
            capability: TtsProviderCapability {
                id: INDEXTTS25_PROVIDER_ID.into(),
                label: "IndexTTS-2.5 (Local Rust CUDA Voice Cloning)".into(),
                supported_languages: vec!["zh".into(), "en".into(), "ja".into()],
                default_language: "zh".into(),
                normal_ui_languages: vec!["zh".into(), "en".into(), "ja".into()],
                supports_mixed_voice_output: true,
                required_inputs: vec!["text".into()],
                output_audio_contract: "wav".into(),
                load_policy: "in_process_onnx_cuda".into(),
                supports_cancellation: true,
            },
            status: TtsProviderRuntimeStatus {
                id: INDEXTTS25_PROVIDER_ID.into(),
                online: index_online,
                process_status: if index_online { "ready" } else { "unconfigured" }.into(),
                model_status: if index_online { "ready" } else { "missing_bundle" }.into(),
                last_error: index_error,
            },
        });

        let config = self.config.read().unwrap().clone();
        let mut provider_names: Vec<String> = config.providers.keys().cloned().collect();
        provider_names.sort();
        for name in provider_names {
            let Some(cfg) = config.providers.get(&name) else {
                continue;
            };
            let configured = !cfg.base_url.trim().is_empty() && !cfg.api_key.trim().is_empty();
            entries.push(TtsProviderMatrixEntry {
                capability: TtsProviderCapability {
                    id: name.clone(),
                    label: format!("{name} (Remote API)"),
                    supported_languages: vec!["zh".into(), "ja".into(), "en".into()],
                    default_language: "ja".into(),
                    normal_ui_languages: vec!["zh".into(), "ja".into(), "en".into()],
                    supports_mixed_voice_output: true,
                    required_inputs: vec!["text".into(), "api_key".into()],
                    output_audio_contract: "wav".into(),
                    load_policy: "remote_http_api".into(),
                    supports_cancellation: true,
                },
                status: TtsProviderRuntimeStatus {
                    id: name,
                    online: configured,
                    process_status: if configured { "remote_api" } else { "unconfigured" }.into(),
                    model_status: if configured { "ready" } else { "missing_api_key" }.into(),
                    last_error: None,
                },
            });
        }
        entries
    }

    pub fn get_tts_service_status(&self) -> Vec<TtsServiceStatus> {
        #[cfg(feature = "local-tts")]
        let (native_ready, native_error, kokoro_ready, kokoro_error, index_ready, index_error) = {
            let native_status =
                crate::infra::providers::tts_elaina_native::shared_native_tts_actor()
                    .status()
                    .ok();
            let native_ready = native_status.as_ref().is_some_and(|s| s.bundle_ready);
            let native_error = native_status
                .filter(|s| !s.bundle_ready)
                .map(|s| s.capability.reason);
            let kokoro_status =
                crate::infra::providers::tts_kokoro_zh::shared_kokoro_zh_engine().bundle_status();
            let kokoro_ready = kokoro_status.ready;
            let kokoro_error = if kokoro_ready {
                None
            } else {
                Some(format!(
                    "Missing files: {}",
                    kokoro_status.missing_files.join(", ")
                ))
            };
            let index_status =
                crate::infra::providers::tts_indextts25::shared_indextts25_engine().bundle_status();
            let index_ready = index_status.ready;
            let index_error = if index_ready {
                None
            } else {
                Some(format!(
                    "Missing files: {}",
                    index_status.missing_files.join(", ")
                ))
            };
            (
                native_ready,
                native_error,
                kokoro_ready,
                kokoro_error,
                index_ready,
                index_error,
            )
        };
        #[cfg(not(feature = "local-tts"))]
        let (native_ready, native_error, kokoro_ready, kokoro_error, index_ready, index_error) = (
            false,
            Some("Local TTS disabled on mobile build".to_string()),
            false,
            Some("Local TTS disabled on mobile build".to_string()),
            false,
            Some("Local TTS disabled on mobile build".to_string()),
        );
        vec![
            TtsServiceStatus {
                service: NATIVE_TTS_PROVIDER_ID.into(),
                label: "Elaina Native ONNX".into(),
                port: 0,
                online: native_ready,
                supervisor_status: if native_ready { "in_process" } else { "unconfigured" }.into(),
                model_status: if native_ready { "ready" } else { "missing_bundle" }.into(),
                last_error: native_error,
                managed_pid: None,
                restart_attempts: Some(0),
                max_restart_attempts: Some(0),
                restart_limited: Some(false),
                log_path: None,
            },
            TtsServiceStatus {
                service: KOKORO_ZH_PROVIDER_ID.into(),
                label: "Kokoro-82M-v1.1-zh (Local CPU)".into(),
                port: 0,
                online: kokoro_ready,
                supervisor_status: if kokoro_ready { "in_process" } else { "unconfigured" }.into(),
                model_status: if kokoro_ready { "ready" } else { "missing_bundle" }.into(),
                last_error: kokoro_error,
                managed_pid: None,
                restart_attempts: Some(0),
                max_restart_attempts: Some(0),
                restart_limited: Some(false),
                log_path: None,
            },
            TtsServiceStatus {
                service: INDEXTTS25_PROVIDER_ID.into(),
                label: "IndexTTS-2.5 (Local CUDA)".into(),
                port: 0,
                online: index_ready,
                supervisor_status: if index_ready { "in_process" } else { "unconfigured" }.into(),
                model_status: if index_ready { "ready" } else { "missing_bundle" }.into(),
                last_error: index_error,
                managed_pid: None,
                restart_attempts: Some(0),
                max_restart_attempts: Some(0),
                restart_limited: Some(false),
                log_path: None,
            },
        ]
    }
}

fn cached_outfit_profile(
    active_character: &str,
    skin: &str,
) -> Option<crate::infra::loader::outfit_profile::OutfitProfile> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    const OUTFIT_PROFILE_TTL: Duration = Duration::from_secs(10);
    type CacheMap = HashMap<
        (String, String),
        (Instant, Option<crate::infra::loader::outfit_profile::OutfitProfile>),
    >;
    static CACHE: OnceLock<Mutex<CacheMap>> = OnceLock::new();

    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (active_character.to_string(), skin.to_string());
    if let Ok(guard) = cache.lock() {
        if let Some((fetched_at, profile)) = guard.get(&key) {
            if fetched_at.elapsed() < OUTFIT_PROFILE_TTL {
                return profile.clone();
            }
        }
    }
    let loaded = if active_character.is_empty() {
        crate::infra::loader::outfit_profile::load_outfit_profile(skin).ok()
    } else {
        crate::infra::loader::outfit_profile::load_outfit_profile_for_character(
            active_character,
            skin,
        )
        .ok()
    };
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 32 {
            guard.clear();
        }
        guard.insert(key, (Instant::now(), loaded.clone()));
    }
    loaded
}

fn append_synthesis_log(
    dir: &Path,
    provider: &str,
    lang: &str,
    mood: &str,
    text_len: usize,
    cached: bool,
    clean: &str,
) {
    let log_path = dir.join("tts_synthesis.log");
    if let Ok(meta) = std::fs::metadata(&log_path) {
        if meta.len() >= MAX_SYNTHESIS_LOG_BYTES {
            let rotated = dir.join("tts_synthesis.log.1");
            let _ = std::fs::remove_file(&rotated);
            let _ = std::fs::rename(&log_path, &rotated);
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        use std::io::Write;
        let _ = writeln!(
            file,
            "{}|provider={}|lang={}|mood={}|text_len={}|cached={}|text={}",
            chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S"),
            provider,
            lang,
            mood,
            text_len,
            cached,
            clean
        );
    }
}

fn prune_tts_cache(cache_dir: &Path, max_files: usize, max_bytes: u64) {
    let Ok(entries) = std::fs::read_dir(cache_dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("wav") {
                return None;
            }
            let meta = entry.metadata().ok()?;
            let modified = meta
                .modified()
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            Some((path, meta.len(), modified))
        })
        .collect();
    let mut total_bytes: u64 = files.iter().map(|(_, len, _)| *len).sum();
    if files.len() <= max_files && total_bytes <= max_bytes {
        return;
    }
    files.sort_by_key(|(_, _, modified)| *modified);
    let mut remaining = files.len();
    for (path, len, _) in files {
        if remaining <= max_files && total_bytes <= max_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            remaining = remaining.saturating_sub(1);
            total_bytes = total_bytes.saturating_sub(len);
        }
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

fn publish_cache_atomically(
    cache_path: &Path,
    bytes: &[u8],
    mut is_cancelled: impl FnMut() -> bool,
) -> Result<()> {
    if is_cancelled() {
        return Err(crate::AppError::Api(
            "TTS synthesis cancelled before writing cache".into(),
        ));
    }
    let tmp_path = cache_path.with_extension("tmp");
    std::fs::write(&tmp_path, bytes)?;
    if is_cancelled() {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(crate::AppError::Api(
            "TTS synthesis cancelled before final rename".into(),
        ));
    }
    std::fs::rename(&tmp_path, cache_path)?;
    Ok(())
}

fn preflight_voice_text_for_synthesis(text: &str, voice_language: &str) -> Result<Option<String>> {
    match validate_voice_text(text, voice_language) {
        VoiceTextValidationResult::Ready(cleaned) => Ok(Some(cleaned)),
        VoiceTextValidationResult::SkipEmpty { reason } => {
            tracing::info!(reason, "TTS preflight skipped empty voice text");
            Ok(None)
        }
        VoiceTextValidationResult::RewriteRequired { reason, .. }
        | VoiceTextValidationResult::SkipLanguageMismatch { reason }
        | VoiceTextValidationResult::SkipMixedLanguage { reason } => Err(crate::AppError::Api(
            format!("{reason}: rejected voice text for language '{voice_language}'"),
        )),
    }
}

fn preflight_voice_text_for_kokoro_zh(text: &str) -> Result<Option<String>> {
    match validate_kokoro_zh_text(text) {
        VoiceTextValidationResult::Ready(cleaned) => Ok(Some(cleaned)),
        VoiceTextValidationResult::SkipEmpty { reason } => {
            tracing::info!(reason, "Kokoro ZH preflight skipped empty/punctuation-only text");
            Ok(None)
        }
        VoiceTextValidationResult::RewriteRequired { reason, .. }
        | VoiceTextValidationResult::SkipLanguageMismatch { reason }
        | VoiceTextValidationResult::SkipMixedLanguage { reason } => {
            Err(crate::AppError::Api(format!("{reason}: rejected Kokoro ZH voice text")))
        }
    }
}

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct TtsServiceStatus {
    pub service: String,
    pub label: String,
    pub port: u16,
    pub online: bool,
    pub supervisor_status: String,
    #[serde(default)]
    pub model_status: String,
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
                CommandKind::SpeechSynthesize => {
                    self.execute(CapabilityInput {
                        payload: command.payload.clone(),
                        context: json!({
                            "command_id": command.id,
                            "source": command.source,
                        }),
                    })
                    .await?
                    .payload
                }
                CommandKind::SpeechServiceStatus => {
                    serde_json::to_value(self.get_tts_service_status())?
                }
                CommandKind::SpeechProviderMatrix => {
                    serde_json::to_value(self.get_tts_provider_matrix().await)?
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
            if let Some(candidates) = input.payload.get("candidates") {
                let candidates = candidates
                    .as_array()
                    .filter(|items| !items.is_empty() && items.len() <= 30)
                    .ok_or_else(|| {
                        crate::AppError::Parse("Expected 1 to 30 cached speech candidates".into())
                    })?;
                if input.payload["cache_only"] != true
                    || candidates.iter().any(|item| {
                        !item["text"]
                            .as_str()
                            .is_some_and(|text| !text.is_empty() && text.chars().count() <= 2000)
                            || !item["mood"]
                                .as_str()
                                .is_some_and(|mood| !mood.is_empty() && mood.len() <= 64)
                    })
                {
                    return Err(crate::AppError::Parse(
                        "Speech candidates require cache_only and valid text/mood".into(),
                    ));
                }
                let mut cached = Vec::new();
                for (index, candidate) in candidates.iter().enumerate() {
                    let path = self
                        .synthesize(
                            candidate["text"].as_str().unwrap(),
                            candidate["mood"].as_str().unwrap(),
                            Some(input.payload.clone()),
                            None,
                        )
                        .await?;
                    if !path.is_empty() {
                        cached.push(json!({ "index": index, "wav_path": path }));
                    }
                }
                return Ok(CapabilityOutput {
                    payload: json!({ "cached": cached }),
                    artifacts: vec![],
                });
            }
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
    use super::*;
    use crate::infra::loader::outfit_profile::OutfitVoiceProfile;

    #[test]
    fn outfit_delivery_uses_default_only_when_turn_has_no_mood() {
        let profile = OutfitProfile {
            description: String::new(),
            skin_prompt: String::new(),
            voice: Some(OutfitVoiceProfile {
                default_mood: "Happy".into(),
                speed: 1.12,
                style_weight: 1.35,
                rhythm_variation: 0.25,
                voice_variation: 0.65,
                pause_variation: 0.85,
            }),
        };
        let (speed, style_weight, tuning, mood) = resolve_outfit_delivery(Some(&profile), "Sad");
        assert_eq!(speed, Some(1.12));
        assert_eq!(style_weight, Some(1.35));
        assert_eq!(mood, "Sad");
        assert!(tuning.is_some());

        let (_, _, _, fallback_mood) = resolve_outfit_delivery(Some(&profile), "  ");
        assert_eq!(fallback_mood, "Happy");
    }

    #[test]
    fn standalone_synthesis_preflight_uses_shared_language_validator() {
        assert_eq!(
            preflight_voice_text_for_synthesis("こんにちは。", "ja").unwrap(),
            Some("こんにちは。".to_string())
        );
        assert_eq!(
            preflight_voice_text_for_synthesis("（微笑）", "ja").unwrap(),
            None
        );
        let err = preflight_voice_text_for_synthesis("你好，旅人。", "ja").unwrap_err();
        assert!(err.to_string().contains("tts.voice_text.language_mismatch"));
    }

    #[test]
    fn cancelled_cache_publication_never_exposes_final_or_temporary_file() {
        let dir = std::env::temp_dir().join(format!(
            "elaina_tts_cancel_cache_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("cancelled.wav");
        let mut checks = 0;
        let err = publish_cache_atomically(&target, b"RIFF1234WAVE", || {
            checks += 1;
            checks > 1
        })
        .unwrap_err();
        assert!(err.to_string().contains("cancelled"));
        assert!(!target.exists());
        assert!(!target.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn successful_cache_publication_atomically_exposes_complete_file() {
        let dir = std::env::temp_dir().join(format!(
            "elaina_tts_ok_cache_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("complete.wav");
        publish_cache_atomically(&target, b"RIFF1234WAVE", || false).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"RIFF1234WAVE");
        assert!(!target.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn retired_local_python_providers_are_identified() {
        assert!(is_retired_local_python_tts("style-bert-vits2-jpextra"));
        assert!(is_retired_local_python_tts("GPT-SoVITS-V5Dev"));
        assert!(!is_retired_local_python_tts("elaina-native-tts"));
        assert!(!is_retired_local_python_tts("OpenAI"));
        assert!(is_native_tts_provider("elaina-native-tts"));
    }

    #[test]
    fn kokoro_zh_routing_cache_keys_and_mixed_preflight_work() {
        // Explicit aliases and zh fallback from empty or elaina-native-tts route to Kokoro ZH.
        assert!(is_kokoro_zh_provider("kokoro-zh-native"));
        assert!(is_kokoro_zh_provider("kokoro-zh"));
        assert!(should_route_to_kokoro_zh("kokoro-zh-native", "zh"));
        assert!(should_route_to_kokoro_zh("kokoro-zh", "en"));
        assert!(should_route_to_kokoro_zh("elaina-native-tts", "zh"));
        assert!(should_route_to_kokoro_zh("", "zh"));
        assert!(!should_route_to_kokoro_zh("elaina-native-tts", "ja"));
        assert!(!should_route_to_kokoro_zh("OpenAI", "zh"));

        // Mixed ZH+EN RP text passes preflight while punctuation-only skips cleanly.
        let mixed = preflight_voice_text_for_kokoro_zh("「别动……OK？温度18.5度～」").unwrap();
        assert_eq!(mixed.as_deref(), Some("「别动……OK？温度18.5度～」"));
        assert_eq!(
            preflight_voice_text_for_kokoro_zh("……——  ！？").unwrap(),
            None
        );

        // Cache seed must distinguish voice expression and speed.
        let tuning = StyleBertVoiceTuning::default();
        let seed_a = build_tts_cache_seed(
            KOKORO_ZH_PROVIDER_ID,
            "zf_001",
            "zh",
            "你好",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            None,
            None,
        );
        let seed_b = build_tts_cache_seed(
            KOKORO_ZH_PROVIDER_ID,
            "zf_001*0.55+zf_003*0.45",
            "zh",
            "你好",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            None,
            None,
        );
        let seed_c = build_tts_cache_seed(
            KOKORO_ZH_PROVIDER_ID,
            "zf_001",
            "zh",
            "你好",
            "Normal",
            Some(1.15),
            None,
            &tuning,
            None,
            None,
            None,
            None,
            None,
        );
        assert_ne!(fnv1a_64(seed_a.as_bytes()), fnv1a_64(seed_b.as_bytes()));
        assert_ne!(fnv1a_64(seed_a.as_bytes()), fnv1a_64(seed_c.as_bytes()));
    }

    #[test]
    fn tts_cache_seed_distinguishes_voice_override_and_ref_audio_path() {
        let tuning = StyleBertVoiceTuning::default();

        // Remote OpenAI-compatible TTS: distinct `voice` overrides must not collide on identical text.
        let remote_default = build_tts_cache_seed(
            "OpenAI",
            "tts-1",
            "zh",
            "同一句台词",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            None,
            None,
        );
        let remote_blank_voice = build_tts_cache_seed(
            "OpenAI",
            "tts-1",
            "zh",
            "同一句台词",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            Some("   "),
            None,
        );
        let remote_alloy = build_tts_cache_seed(
            "OpenAI",
            "tts-1",
            "zh",
            "同一句台词",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            Some("alloy"),
            None,
        );
        let remote_nova = build_tts_cache_seed(
            "OpenAI",
            "tts-1",
            "zh",
            "同一句台词",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            Some("nova"),
            None,
        );
        assert_eq!(remote_default, remote_blank_voice);
        assert!(remote_alloy.ends_with("|voice=alloy"));
        assert!(remote_nova.ends_with("|voice=nova"));
        assert_ne!(remote_alloy, remote_nova);
        assert_ne!(remote_default, remote_alloy);
        assert_ne!(fnv1a_64(remote_alloy.as_bytes()), fnv1a_64(remote_nova.as_bytes()));

        // Native/generic TTS: distinct explicit `ref_audio_path` values must not collide,
        // and Windows/POSIX path separators normalize identically.
        let ref_a = Path::new("Characters/Elaina/Voice/Normal.wav");
        let ref_a_win = Path::new(r"Characters\Elaina\Voice\Normal.wav");
        let ref_b = Path::new("Characters/Elaina/Voice/Sweet.wav");
        let native_no_ref = build_tts_cache_seed(
            NATIVE_TTS_PROVIDER_ID,
            "elaina-native",
            "ja",
            "こんにちは。",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            None,
            None,
        );
        let native_ref_a = build_tts_cache_seed(
            NATIVE_TTS_PROVIDER_ID,
            "elaina-native",
            "ja",
            "こんにちは。",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            None,
            Some(ref_a),
        );
        let native_ref_a_win = build_tts_cache_seed(
            NATIVE_TTS_PROVIDER_ID,
            "elaina-native",
            "ja",
            "こんにちは。",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            None,
            Some(ref_a_win),
        );
        let native_ref_b = build_tts_cache_seed(
            NATIVE_TTS_PROVIDER_ID,
            "elaina-native",
            "ja",
            "こんにちは。",
            "Normal",
            Some(1.0),
            None,
            &tuning,
            None,
            None,
            None,
            None,
            Some(ref_b),
        );
        assert_eq!(native_ref_a, native_ref_a_win);
        assert!(native_ref_a.ends_with("|ref=Characters/Elaina/Voice/Normal.wav"));
        assert!(native_ref_b.ends_with("|ref=Characters/Elaina/Voice/Sweet.wav"));
        assert_ne!(native_no_ref, native_ref_a);
        assert_ne!(native_ref_a, native_ref_b);
        assert_ne!(
            fnv1a_64(native_ref_a.as_bytes()),
            fnv1a_64(native_ref_b.as_bytes())
        );
    }

    #[test]
    fn indextts25_routing_cache_keys_and_voices_metadata_work() {
        // Provider aliases route cleanly to IndexTTS-2.5 and never hijack Kokoro.
        assert!(is_indextts25_provider("indextts25-native"));
        assert!(is_indextts25_provider("indextts25"));
        assert!(is_indextts25_provider("indextts-2.5"));
        assert!(is_indextts25_provider("IndexTTS_2.5"));
        assert!(!is_indextts25_provider("kokoro-zh-native"));
        assert!(!should_route_to_kokoro_zh("indextts25-native", "zh"));
        assert!(!should_route_to_kokoro_zh("indextts-2.5", "zh"));

        // Mixed ZH+EN+JA RP text passes preflight.
        let mixed = preflight_voice_text_for_kokoro_zh("「别动……OK？おはよう。」").unwrap();
        assert_eq!(mixed.as_deref(), Some("「别动……OK？おはよう。」"));

        // Emotion vector parsing validates length and clamps range.
        let parsed = parse_indextts25_emo_vector(Some(&json!({
            "emo_vector": [0.55, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25, 0.0]
        })))
        .unwrap();
        assert_eq!(parsed, Some([0.55, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25, 0.0]));
        assert!(parse_indextts25_emo_vector(Some(&json!({ "emo_vector": [0.1, 0.2] }))).is_err());

        // Cache key must distinguish ref_audio, emo_vector, emo_alpha, and emo_audio.
        let ref_a = PathBuf::from("Characters/Elaina/Voice/Normal.wav");
        let ref_b = PathBuf::from("Characters/Elaina/Voice/Sweet.wav");
        let v_a = [0.55f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25, 0.0];
        let v_b = [0.0f32, 0.65, 0.0, 0.0, 0.20, 0.0, 0.0, 0.0];
        let s1 = build_indextts25_cache_suffix(&ref_a, Some(&v_a), 0.70, None);
        let s2 = build_indextts25_cache_suffix(&ref_b, Some(&v_a), 0.70, None);
        let s3 = build_indextts25_cache_suffix(&ref_a, Some(&v_b), 0.70, None);
        let s4 = build_indextts25_cache_suffix(&ref_a, Some(&v_a), 0.35, None);
        let s5 = build_indextts25_cache_suffix(&ref_a, Some(&v_a), 0.70, Some(&ref_b));
        assert_ne!(fnv1a_64(s1.as_bytes()), fnv1a_64(s2.as_bytes()));
        assert_ne!(fnv1a_64(s1.as_bytes()), fnv1a_64(s3.as_bytes()));
        assert_ne!(fnv1a_64(s1.as_bytes()), fnv1a_64(s4.as_bytes()));
        assert_ne!(fnv1a_64(s1.as_bytes()), fnv1a_64(s5.as_bytes()));

        // Verify theater_tts_voices indexTts25 metadata schema.
        let temp = std::env::temp_dir().join(format!(
            "elaina_indextts25_voices_meta_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp);
        let char_voice = temp.join("Characters").join("Elaina").join("Voice");
        std::fs::create_dir_all(&char_voice).unwrap();
        std::fs::write(char_voice.join("Normal.wav"), b"RIFF0000WAVE").unwrap();

        let section = crate::infra::providers::tts_indextts25::indextts25_voices_section_for_root(
            &temp,
            true,
            Some("Voice/Engines/IndexTts25".into()),
        );
        assert_eq!(section["providerId"], INDEXTTS25_PROVIDER_ID);
        assert_eq!(section["ready"], true);
        assert_eq!(section["defaultRefAudioPath"], "Characters/Elaina/Voice/Normal.wav");
        assert_eq!(section["emotionLabels"].as_array().unwrap().len(), 8);
        assert_eq!(section["emotionPresets"].as_array().unwrap().len(), 6);
        assert_eq!(section["sampleRefAudios"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[cfg(not(feature = "local-tts"))]
    #[tokio::test]
    async fn mobile_remote_tts_proxy_fetches_caches_and_replays_offline() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let temp_cache = std::env::temp_dir().join(format!(
            "elaina_mobile_tts_proxy_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&temp_cache).unwrap();

        let cfg = Arc::new(std::sync::RwLock::new(RuntimeConfig::default()));
        let registry = Arc::new(ObjectRegistry::new());

        // 1. Unpaired mobile fails fast with clear offline Unsupported error.
        let mut unpaired = TtsService::new(
            cfg.clone(),
            Arc::new(|| String::new()),
            Arc::new(|| "Elaina".to_string()),
            registry.clone(),
        );
        unpaired.cache_dir = temp_cache.clone();
        let err = unpaired
            .synthesize(
                "你好，测试离线提示。",
                "Normal",
                Some(json!({ "provider": KOKORO_ZH_PROVIDER_ID, "language": "zh" })),
                None,
            )
            .await
            .unwrap_err();
        assert!(
            matches!(err, crate::AppError::Unsupported(_)),
            "Expected Unsupported error when unpaired, got: {err:?}"
        );

        // 2. Paired mobile proxies to PC sync server, caches WAV, and replays offline after peer disappears.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut req_buf = Vec::new();
            let mut chunk = [0u8; 1024];
            let mut expected_total: Option<usize> = None;
            loop {
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                req_buf.extend_from_slice(&chunk[..n]);
                if expected_total.is_none() {
                    if let Some(pos) = req_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let header_end = pos + 4;
                        let header_str = String::from_utf8_lossy(&req_buf[..header_end]);
                        let content_len = header_str
                            .lines()
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    v.trim().parse::<usize>().ok()
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        expected_total = Some(header_end + content_len);
                    }
                }
                if let Some(total) = expected_total {
                    if req_buf.len() >= total {
                        break;
                    }
                }
            }
            let req_text = String::from_utf8_lossy(&req_buf).to_string();
            assert!(req_text.contains("POST /api/sync/tts/synthesize HTTP/1.1"));
            assert!(
                req_text.contains("authorization: Bearer test_tok_123")
                    || req_text.contains("Authorization: Bearer test_tok_123")
            );
            let mut wav = Vec::with_capacity(44 + 3200);
            let data_len: u32 = 3200;
            let riff_len: u32 = 36 + data_len;
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&riff_len.to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&16000u32.to_le_bytes());
            wav.extend_from_slice(&32000u32.to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&data_len.to_le_bytes());
            wav.resize(44 + data_len as usize, 0u8);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                wav.len()
            );
            socket.write_all(header.as_bytes()).await.unwrap();
            socket.write_all(&wav).await.unwrap();
            let _ = socket.shutdown().await;
        });

        let peer_online = Arc::new(AtomicBool::new(true));
        let peer_flag = peer_online.clone();
        let peer_url = format!("http://{addr}");
        let mut paired = TtsService::new(
            cfg,
            Arc::new(|| String::new()),
            Arc::new(|| "Elaina".to_string()),
            registry,
        )
        .with_remote_tts_peer(Arc::new(move || {
            if peer_flag.load(Ordering::Relaxed) {
                Some((peer_url.clone(), "test_tok_123".to_string()))
            } else {
                None
            }
        }));
        paired.cache_dir = temp_cache.clone();

        let first_path = paired
            .synthesize(
                "远程合成并缓存这段语音。",
                "Normal",
                Some(json!({ "provider": KOKORO_ZH_PROVIDER_ID, "language": "zh" })),
                None,
            )
            .await
            .unwrap();
        server.await.unwrap();
        assert!(!first_path.is_empty());
        assert!(Path::new(&first_path).is_file());

        // Turn peer offline: identical request MUST hit local cache offline!
        peer_online.store(false, Ordering::Relaxed);
        let second_path = paired
            .synthesize(
                "远程合成并缓存这段语音。",
                "Normal",
                Some(json!({ "provider": KOKORO_ZH_PROVIDER_ID, "language": "zh" })),
                None,
            )
            .await
            .unwrap();
        assert_eq!(second_path, first_path);

        let _ = std::fs::remove_dir_all(&temp_cache);
    }
}
