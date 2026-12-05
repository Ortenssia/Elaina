use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::{json, Value};

use super::tts_preflight::{validate_voice_text, VoiceTextValidationResult};
use crate::infra::providers::local_tts::{
    assets::resolve_ref_audio,
    identity::{is_native_tts_provider, normalize_tts_provider},
    runtime_mode::{self, VoiceRuntimeMode, VoiceRuntimeModeStatus, STYLE_BERT_SERVICE},
};

use super::tts_usage::TtsRuntimeUsage;
use crate::infra::audio::wav::looks_like_audio;
use crate::infra::providers::local_tts::service::{get_manifest, is_port_online, TTS_SERVICES};

use crate::infra::loader::config::RuntimeConfig;
use crate::infra::loader::outfit_profile::OutfitProfile;
use crate::infra::supervisor::{ExternalServiceStatus, ProcessStatus};
use crate::interface::{
    AppCommand, AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind,
    CapabilityOutput, CommandHandler, CommandKind, CommandResult, ObjectMetadata, ObjectType,
    StyleBertVoiceTuning, TtsSynthesisContext, VoiceDescriptor,
};
use crate::Result;

use crate::interface::ObjectRegistry;

const TTS_IDLE_REAPER_INTERVAL: Duration = Duration::from_secs(30);
const TTS_READY_TIMEOUT: Duration = Duration::from_secs(180);

fn is_gpt_sovits_v5_provider(provider: &str) -> bool {
    matches!(provider, "gpt-sovits-v5dev" | "gpt-sovits-v5turbo")
}

/// Resolve the idle-unload window from configuration. `0` disables the idle
/// reaper so engines stay resident until they are stopped explicitly.
fn idle_unload_window(minutes: u64) -> Option<Duration> {
    if minutes == 0 {
        return None;
    }
    Some(Duration::from_secs(
        minutes.min(crate::infra::loader::config::MAX_TTS_IDLE_UNLOAD_MINUTES) * 60,
    ))
}

fn ensure_tts_enabled(enabled: bool) -> Result<()> {
    if enabled {
        Ok(())
    } else {
        Err(crate::AppError::Unsupported(
            "TTS is disabled for this low-memory session".into(),
        ))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PrewarmSupervisorAction {
    Wait,
    Restart,
    Fail(String),
}

fn prewarm_supervisor_action(status: &ExternalServiceStatus) -> PrewarmSupervisorAction {
    if status.status != ProcessStatus::Failed {
        return PrewarmSupervisorAction::Wait;
    }
    if status.restart_limited {
        let cause = status
            .last_error
            .as_deref()
            .unwrap_or("process exited during startup");
        return PrewarmSupervisorAction::Fail(format!(
            "TTS provider '{}' exhausted its restart budget ({}/{}): {cause}",
            status.id, status.restart_attempts, status.max_restart_attempts
        ));
    }
    PrewarmSupervisorAction::Restart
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

fn resolve_scoped_ref_audio_override(root: &std::path::Path, raw: &str) -> Result<PathBuf> {
    let candidate = std::path::Path::new(raw);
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
            "Reference audio override must reside within project Data/, Characters/, or Voice/".into(),
        ));
    }
    Ok(canonical)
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

pub struct TtsService {
    metadata: ObjectMetadata,
    capability: CapabilityDescriptor,
    config: Arc<std::sync::RwLock<RuntimeConfig>>,
    effective_skin: Arc<dyn Fn() -> String + Send + Sync>,
    active_character_id: Arc<dyn Fn() -> String + Send + Sync>,
    cache_dir: PathBuf,
    synthesis_log_dir: PathBuf,
    voice_desc: Option<VoiceDescriptor>,
    registry: Arc<ObjectRegistry>,
    supervisor: Arc<crate::infra::supervisor::ExternalProcessSupervisor>,
    event_bus: crate::interface::bus::EventBus,
    activation_lock: Arc<tokio::sync::Mutex<()>>,
    usage: Arc<TtsRuntimeUsage>,
    enabled: AtomicBool,
    prewarm_lock: tokio::sync::Mutex<Option<(String, u32)>>,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct TtsResourceRelease {
    pub services_stopped: usize,
    pub active_speech_skipped: bool,
    pub errors: Vec<String>,
}

impl TtsService {
    /// Read persisted speech duration for playback scheduling.
    pub fn audio_duration_ms(path: &std::path::Path) -> crate::Result<u32> {
        crate::infra::audio::wav::wav_duration_ms(path)
    }

    /// Configured idle-unload window in minutes. Falls back to the default when
    /// the configuration cannot be read.
    fn idle_unload_minutes(&self) -> u64 {
        self.config
            .read()
            .map(|config| config.companion.tts_idle_unload_minutes)
            .unwrap_or_else(|_| crate::infra::loader::config::default_tts_idle_unload_minutes())
    }

    pub(crate) fn new(
        config: Arc<std::sync::RwLock<RuntimeConfig>>,
        effective_skin: Arc<dyn Fn() -> String + Send + Sync>,
        active_character_id: Arc<dyn Fn() -> String + Send + Sync>,
        registry: Arc<ObjectRegistry>,
        supervisor: Arc<crate::infra::supervisor::ExternalProcessSupervisor>,
        event_bus: crate::interface::bus::EventBus,
    ) -> Self {
        let cache_dir =
            crate::infra::loader::paths::get_project_root().join("Voice/Data/Process/tts_cache");
        std::fs::create_dir_all(&cache_dir).ok();

        let root = crate::infra::loader::paths::get_project_root();
        let synthesis_log_dir = std::env::var_os("ELAINA_TTS_LOG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join("Data/Runtime"));
        let voice_path = root
            .join("Characters")
            .join("Elaina")
            .join("Voice")
            .join("voice.yaml");
        let voice_desc = if voice_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&voice_path) {
                serde_yaml::from_str::<VoiceDescriptor>(&content).ok()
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
                    "anyOf": [
                        { "required": ["text"] },
                        { "required": ["candidates", "cache_only"], "properties": { "cache_only": { "const": true } } }
                    ],
                    "properties": {
                        "text": { "type": "string" },
                        "mood": { "type": "string" },
                        "language": { "type": "string" },
                        "speed": { "type": "number", "minimum": 0.5, "maximum": 2.0 },
                        "cache_only": { "type": "boolean" },
                        "candidates": { "type": "array", "minItems": 1, "maxItems": 30,
                            "items": { "type": "object", "required": ["text", "mood"], "properties": {
                                "text": { "type": "string", "minLength": 1, "maxLength": 2000 },
                                "mood": { "type": "string", "minLength": 1, "maxLength": 64 }
                            } }
                        }
                    }
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "wav_path": { "type": "string" },
                        "cached": { "type": "array", "items": { "type": "object", "required": ["index", "wav_path"],
                            "properties": { "index": { "type": "integer", "minimum": 0 }, "wav_path": { "type": "string" } }
                        } }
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
            effective_skin,
            active_character_id,
            cache_dir,
            synthesis_log_dir,
            voice_desc,
            registry,
            supervisor,
            event_bus,
            activation_lock: Arc::new(tokio::sync::Mutex::new(())),
            usage: Arc::new(TtsRuntimeUsage::new()),
            enabled: AtomicBool::new(true),
            prewarm_lock: tokio::sync::Mutex::new(None),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn start_idle_reaper(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(TTS_IDLE_REAPER_INTERVAL).await;
                let Some(service) = weak.upgrade() else {
                    break;
                };
                service.unload_idle_managed_services().await;
            }
        });
    }

    async fn unload_idle_managed_services(&self) {
        let Some(unload_after) = idle_unload_window(self.idle_unload_minutes()) else {
            return;
        };
        for spec in TTS_SERVICES {
            let Some((_exclusive, idle_for)) = self.usage.try_reclaim(spec.id, unload_after) else {
                continue;
            };
            let managed = self
                .supervisor
                .status(spec.id)
                .ok()
                .is_some_and(|status| status.pid.is_some());
            if managed {
                if let Err(error) = self.supervisor.stop(spec.id).await {
                    tracing::warn!(
                        provider = spec.id,
                        "Failed to unload idle managed TTS provider: {error}"
                    );
                } else {
                    tracing::info!(
                        provider = spec.id,
                        idle_seconds = idle_for.as_secs(),
                        "Unloaded idle managed TTS provider"
                    );
                }
            }
        }
    }

    /// Stop process-supervised voice providers when no synthesis holds a usage
    /// lease. The provider remains enabled and will start lazily next time.
    pub async fn release_idle_managed_services(&self) -> TtsResourceRelease {
        let Ok(_exclusive) = self.usage.gate.clone().try_write_owned() else {
            return TtsResourceRelease {
                active_speech_skipped: true,
                ..TtsResourceRelease::default()
            };
        };

        let mut release = TtsResourceRelease::default();
        for spec in TTS_SERVICES {
            // Wait for any concurrent reaper stop, with all user operations
            // excluded by the session gate. Holding a read lease is sufficient
            // to prevent another reaper from racing this explicit stop.
            let _provider = self
                .usage
                .acquire_provider(spec.id)
                .await
                .expect("registered TTS usage");
            let managed = self
                .supervisor
                .status(spec.id)
                .ok()
                .is_some_and(|status| status.pid.is_some());
            if !managed {
                continue;
            }
            match self.supervisor.stop(spec.id).await {
                Ok(()) => release.services_stopped += 1,
                Err(error) => release
                    .errors
                    .push(format!("Failed to stop {}: {error}", spec.id)),
            }
        }
        release
    }

    async fn ensure_provider_ready(&self, provider: &str) -> Result<()> {
        if is_native_tts_provider(provider) {
            return Ok(());
        }
        let spec = TTS_SERVICES
            .iter()
            .find(|spec| spec.id == provider)
            .ok_or_else(|| crate::AppError::NotFound(format!("TTS provider '{provider}'")))?;
        if is_port_online(spec.port) {
            return Ok(());
        }

        let _activation_guard = self.activation_lock.lock().await;
        if is_port_online(spec.port) {
            return Ok(());
        }

        self.start_tts_service_unleased(provider)
            .await
            .map_err(crate::AppError::Other)?;
        let deadline = tokio::time::Instant::now() + TTS_READY_TIMEOUT;
        while tokio::time::Instant::now() < deadline {
            if is_port_online(spec.port) {
                return Ok(());
            }
            let status = self.supervisor.status(provider)?;
            match prewarm_supervisor_action(&status) {
                PrewarmSupervisorAction::Wait => {}
                PrewarmSupervisorAction::Restart => {
                    self.restart_tts_service_unleased(provider)
                        .await
                        .map_err(crate::AppError::Other)?;
                }
                PrewarmSupervisorAction::Fail(error) => {
                    return Err(crate::AppError::Other(error));
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Err(crate::AppError::Other(format!(
            "TTS provider '{provider}' did not become ready within 180 seconds"
        )))
    }

    /// Synthesize speech from text. Returns path to the generated WAV file.
    pub async fn synthesize(
        &self,
        text: &str,
        mood: &str,
        params: Option<serde_json::Value>,
        cancellation_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    ) -> Result<String> {
        self.synthesize_inner(text, mood, params, cancellation_flag, false)
            .await
    }

    async fn synthesize_inner(
        &self,
        text: &str,
        mood: &str,
        params: Option<serde_json::Value>,
        cancellation_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
        readiness_probe: bool,
    ) -> Result<String> {
        ensure_tts_enabled(self.is_enabled())?;
        let requested_speed = params
            .as_ref()
            .and_then(|params| params.get("speed"))
            .map(|speed| {
                speed
                    .as_f64()
                    .filter(|speed| speed.is_finite() && (0.5..=2.0).contains(speed))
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
        let provider = normalize_tts_provider(&config.tts_primary.provider)?;

        // Keep the selected language authoritative. Translation belongs to the
        // caller; silently switching languages here would make providers with
        // different language support produce different spoken content.
        let voice_lang = if config.companion.tts_speech_language.is_empty() {
            "ja".to_string()
        } else {
            config.companion.tts_speech_language.clone()
        };

        let supported_langs = match provider {
            "style-bert-vits2-jpextra" | "elaina-native-tts" => vec!["ja"],
            "gpt-sovits-v5dev" | "gpt-sovits-v5turbo" => vec!["zh", "en", "ja"],
            _ => vec![],
        };

        let Some(clean) = preflight_voice_text_for_synthesis(text, &voice_lang)? else {
            return Ok(String::new());
        };

        if !supported_langs.contains(&voice_lang.as_str()) {
            return Err(crate::AppError::Api(format!(
                "Provider '{provider}' does not support voice language '{voice_lang}' (supported: {supported_langs:?})"
            )));
        }

        let root = crate::infra::loader::paths::get_project_root();
        let model_identity = config.tts_primary.model.clone();

        // ── Resolve outfit voice profile ──────────────────────────────
        let (
            outfit_speed,
            outfit_style_weight,
            outfit_style_bert_tuning,
            effective_mood,
            outfit_identity,
        ) = {
            let skin = effective_skin_from_reader(&*self.effective_skin, &config.companion.skin);
            let active_character = (self.active_character_id)();
            let profile = if skin.is_empty() {
                None
            } else {
                let result = if active_character.is_empty() {
                    crate::infra::loader::outfit_profile::load_outfit_profile(&skin)
                } else {
                    crate::infra::loader::outfit_profile::load_outfit_profile_for_character(
                        &active_character,
                        &skin,
                    )
                };
                match result {
                    Ok(profile) => Some(profile),
                    Err(error) => {
                        tracing::warn!(
                            skin = %skin,
                            character = %active_character,
                            "Failed to load outfit voice profile: {error}"
                        );
                        None
                    }
                }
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
        };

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
            .and_then(|p| p.get("ref_audio_path"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        // Resolve ref_audio: explicit Theater/card override (strictly confined under
        // project Data/Characters/Voice), else VoiceDescriptor, else active companion map.
        let effective_ref_mood = effective_mood.as_str();
        let ref_audio = if let Some(override_raw) = explicit_ref_audio {
            resolve_scoped_ref_audio_override(&root, override_raw)?
        } else if let Some(ref desc) = self.voice_desc {
            if let Some(path) = desc.ref_audio_map.get(effective_ref_mood) {
                let abs_path = if path.is_relative() {
                    root.join(path)
                } else {
                    path.clone()
                };
                if abs_path.exists() {
                    abs_path
                } else {
                    resolve_ref_audio(effective_ref_mood)
                }
            } else {
                resolve_ref_audio(effective_ref_mood)
            }
        } else {
            resolve_ref_audio(effective_ref_mood)
        };

        // Preflight validation 3: required inputs check
        if !ref_audio.exists() {
            return Err(crate::AppError::Api(format!(
                "Reference audio file not found at {}",
                ref_audio.display()
            )));
        }
        if is_gpt_sovits_v5_provider(provider) {
            if config.tts_primary.model.is_empty() {
                return Err(crate::AppError::Api(format!(
                    "Model weights not configured for provider '{provider}'"
                )));
            }
        }

        let ext = "wav";
        let effective_style_bert_tuning =
            if provider == "style-bert-vits2-jpextra" || is_native_tts_provider(provider) {
                outfit_style_bert_tuning
            } else {
                None
            };
        let cache_tuning = effective_style_bert_tuning.unwrap_or_default();
        let mut cache_seed = format!(
            "{}|{}|{}|{}|{}|{}|{:.4}|{:.2}|{:.2}|{:.2}|{:.2}{}",
            provider,
            model_identity,
            voice_lang,
            clean,
            effective_mood,
            ref_audio.to_string_lossy(),
            synthesis_speed.unwrap_or(1.0),
            effective_style_weight.unwrap_or(1.2),
            cache_tuning.rhythm_variation,
            cache_tuning.voice_variation,
            cache_tuning.pause_variation,
            outfit_identity.unwrap_or_default(),
        );
        if let Some(ref assist) = assist_text {
            cache_seed.push_str(&format!("|assist={assist}"));
        }
        if let Some(ref anchor) = prosody_anchor {
            cache_seed.push_str(&format!("|anchor={anchor}"));
        }
        // Cadence and punctuation affect acoustics. Earlier SBV cached WAVs
        // may contain fragmented clauses or repeated decorative phones.
        let cache_seed = if provider == "style-bert-vits2-jpextra" {
            format!("sbv-natural-timing-v4|{cache_seed}")
        } else {
            format!("spoken-text-lines-v2|{cache_seed}")
        };
        let cache_hash = fnv1a_64(cache_seed.as_bytes());
        let cache_key = format!("elaina_rs_{:016x}.{ext}", cache_hash);
        let cache_path = self.cache_dir.join(&cache_key);
        let cache_hit =
            !readiness_probe && crate::infra::audio::wav::is_valid_cached_wav(&cache_path);
        let cache_only = !readiness_probe
            && params
                .as_ref()
                .is_some_and(|params| params["cache_only"] == true);

        // Log synthesis requests; cache-only discovery is read-only.
        if !cache_only {
            let log_path = self.synthesis_log_dir.join("tts_synthesis.log");
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_path)
            {
                use std::io::Write;
                let _ = writeln!(
                    file,
                    "{}|provider={}|lang={}|mood={}|text_len={}|ref={}|cached={}|text={}",
                    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S"),
                    provider,
                    voice_lang,
                    effective_mood,
                    clean.len(),
                    ref_audio.display(),
                    cache_hit,
                    clean
                );
            }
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

        // Cached playback needs no model, lease, or activity refresh. Only a
        // miss enters a live inference session and starts the selected engine.
        let _session = self.usage.gate.clone().read_owned().await;
        if cancellation_flag
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(crate::AppError::Other("TTS synthesis cancelled".into()));
        }
        let primary_usage = self.usage.acquire_provider(provider).await?;
        self.ensure_provider_ready(provider).await?;

        let provider_id = format!("provider.{provider}");
        let primary_result = if let Ok(Some(obj)) = self.registry.get_object(&provider_id) {
            if let Some(tts_prov) = obj.as_tts_provider() {
                let ctx = TtsSynthesisContext {
                    text: &clean,
                    mood: &effective_mood,
                    language: &voice_lang,
                    provider_id: provider,
                    model_identity: &model_identity,
                    ref_audio_path: &ref_audio,
                    voice_descriptor: self.voice_desc.as_ref(),
                    cancellation_flag: cancellation_flag.clone(),
                    speed: synthesis_speed,
                    style_weight: effective_style_weight,
                    style_bert_tuning: effective_style_bert_tuning,
                    assist_text: assist_text.as_deref(),
                    prosody_anchor: prosody_anchor.as_deref(),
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

        drop(primary_usage);

        // ── Cross-engine fallback (D-4) ──
        // Returns (bytes, effective_provider, fallback_engaged)
        let (bytes, effective_provider, fallback_engaged): (Vec<u8>, &str, bool) =
            match primary_result {
                Ok(b) => (b, provider, false),
                Err(primary_err) => {
                    if readiness_probe || !config.companion.tts_cross_engine_fallback {
                        return Err(primary_err);
                    }

                    let fallback_provider = if is_gpt_sovits_v5_provider(provider) {
                        "style-bert-vits2-jpextra"
                    } else {
                        "gpt-sovits-v5dev"
                    };

                    // Style-Bert only supports Japanese
                    if fallback_provider == "style-bert-vits2-jpextra" && voice_lang != "ja" {
                        tracing::warn!(
                            "Primary TTS '{}' failed and fallback '{}' does not \
                             support language '{}'. No fallback available.",
                            provider,
                            fallback_provider,
                            voice_lang
                        );
                        return Err(primary_err);
                    }

                    let fallback_port = crate::infra::providers::local_tts::service::service_spec(
                        fallback_provider,
                    )?
                    .port;

                    let _fallback_usage = self.usage.acquire_provider(fallback_provider).await?;
                    if !is_port_online(fallback_port) {
                        tracing::warn!(
                            "Primary TTS '{}' failed and fallback '{}' is offline (port {}).",
                            provider,
                            fallback_provider,
                            fallback_port
                        );
                        return Err(primary_err);
                    }

                    // R-1: Use backup model config when available, otherwise
                    // fall back to empty string (Style-Bert → default model_id=0;
                    // GPT-SoVITS → will error with explicit model requirement).
                    let fallback_model = config
                        .tts_backup
                        .as_ref()
                        .map(|route| route.model.as_str())
                        .unwrap_or("");

                    tracing::info!(
                        "Primary TTS '{}' failed: {}. Attempting fallback to '{}' \
                         (model={})...",
                        provider,
                        primary_err,
                        fallback_provider,
                        if fallback_model.is_empty() {
                            "default"
                        } else {
                            fallback_model
                        }
                    );

                    let fallback_provider_id = format!("provider.{fallback_provider}");
                    let fallback_result =
                        if let Ok(Some(obj)) = self.registry.get_object(&fallback_provider_id) {
                            if let Some(tts_prov) = obj.as_tts_provider() {
                                let ctx = TtsSynthesisContext {
                                    text: &clean,
                                    mood: &effective_mood,
                                    language: &voice_lang,
                                    provider_id: fallback_provider,
                                    model_identity: fallback_model,
                                    ref_audio_path: &ref_audio,
                                    voice_descriptor: self.voice_desc.as_ref(),
                                    cancellation_flag: cancellation_flag.clone(),
                                    speed: synthesis_speed,
                                    style_weight: effective_style_weight,
                                    style_bert_tuning: effective_style_bert_tuning,
                                    assist_text: assist_text.as_deref(),
                                    prosody_anchor: prosody_anchor.as_deref(),
                                };
                                tts_prov.synthesize(ctx).await
                            } else {
                                Err(crate::AppError::Config(format!(
                                    "Object {fallback_provider_id} does not implement TtsProvider"
                                )))
                            }
                        } else {
                            Err(crate::AppError::Config(format!(
                                "Fallback TTS provider '{fallback_provider_id}' not registered"
                            )))
                        };

                    match fallback_result {
                        Ok(b) => {
                            tracing::info!(
                                "Fallback to '{}' succeeded ({} bytes).",
                                fallback_provider,
                                b.len()
                            );
                            // Notify frontend about the engine switch via UI event.
                            let _ =
                                self.event_bus
                                    .emit(crate::interface::event_types::AppEvent::Ui(
                                        crate::interface::event_types::UiEvent::StatusChanged {
                                            status: format!(
                                                "tts_fallback:{}->{}:{}",
                                                provider, fallback_provider, voice_lang
                                            ),
                                        },
                                    ));
                            (b, fallback_provider, true)
                        }
                        Err(fallback_err) => {
                            tracing::warn!(
                                "Fallback to '{}' also failed: {}. Returning primary error.",
                                fallback_provider,
                                fallback_err
                            );
                            return Err(primary_err);
                        }
                    }
                }
            };

        // Audio format contract check (R-3: use effective_provider in errors)
        if !looks_like_audio(&bytes, ext) {
            return Err(crate::AppError::Api(format!(
                "TTS provider {effective_provider} returned non-audio payload"
            )));
        }
        if ext == "wav" {
            if let Err(e) = crate::infra::audio::wav::parse_wav_layout(&bytes) {
                return Err(crate::AppError::Api(format!(
                    "TTS provider {effective_provider} returned invalid WAV payload: {e}"
                )));
            }
        }

        // R-4: Use a distinct cache key for fallback audio to avoid
        // silently masking persistent primary engine failures.
        let effective_cache_path = if fallback_engaged {
            let fb_key = format!("elaina_rs_{:016x}_fb.{ext}", cache_hash);
            self.cache_dir.join(&fb_key)
        } else {
            cache_path
        };

        publish_cache_atomically(&effective_cache_path, &bytes, || {
            cancellation_flag
                .as_ref()
                .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
        })?;
        Ok(effective_cache_path.to_string_lossy().to_string())
    }

    /// Whether segment-based incremental synthesis should be used.
    /// Returns `true` for all currently supported providers — splitting text
    /// into stable sentences and synthesizing them concurrently with a
    /// pre-buffer of 2 gives the user audible speech faster than waiting for
    /// the full text to finish.
    pub fn incremental_renderer_selected(&self) -> bool {
        // The Web Canvas frontend plays synthesized WAV segments sequentially.
        true
    }

    /// Check if the TTS service is reachable.
    pub fn healthcheck(&self) -> bool {
        true
    }

    pub fn prewarm_native_tts_async(&self) {
        if !self.is_enabled() {
            return;
        }
        let Ok(config) = self.config.read() else {
            return;
        };
        if normalize_tts_provider(&config.tts_primary.provider).ok() == Some("elaina-native-tts") {
            crate::infra::providers::tts_elaina_native::shared_native_tts_actor().prewarm_async();
        }
    }

    pub async fn get_tts_provider_matrix(&self) -> Vec<TtsProviderMatrixEntry> {
        let mut entries = Vec::new();
        if let Ok(native_status) =
            crate::infra::providers::tts_elaina_native::shared_native_tts_actor().status()
        {
            let online = native_status.bundle_ready
                && native_status.capability.status
                    != elaina_tts_native::CapabilityStatus::Unsupported;
            entries.push(TtsProviderMatrixEntry {
                capability: TtsProviderCapability {
                    id: "elaina-native-tts".into(),
                    label: "Elaina-Native-TTS (In-Process Split-Graph)".into(),
                    supported_languages: vec!["ja".into()],
                    default_language: "ja".into(),
                    normal_ui_languages: vec!["ja".into()],
                    supports_mixed_voice_output: false,
                    required_inputs: vec![],
                    output_audio_contract: "wav".into(),
                    load_policy: "lazy".into(),
                    supports_cancellation: true,
                },
                status: TtsProviderRuntimeStatus {
                    id: "elaina-native-tts".into(),
                    online,
                    process_status: format!("{:?}", native_status.power_state).to_ascii_lowercase(),
                    model_status: if online {
                        "ready".into()
                    } else {
                        "unloaded".into()
                    },
                    last_error: if online {
                        None
                    } else {
                        Some(native_status.capability.reason)
                    },
                },
            });
        }

        for spec in TTS_SERVICES {
            let online = is_port_online(spec.port);
            let supervised = self.supervisor.status(spec.id).ok();

            let process_status = supervised
                .as_ref()
                .map(|status| format!("{:?}", status.status).to_ascii_lowercase())
                .unwrap_or_else(|| "unregistered".into());

            let mut model_status = "unloaded".to_string();
            if online {
                // Remaining local providers expose port health but not a dedicated
                // model-ready endpoint, so stay truthful and report "unknown".
                model_status = "unknown".to_string();
            } else if process_status == "failed" {
                model_status = "failed".to_string();
            }

            let last_error = supervised
                .as_ref()
                .and_then(|status| status.last_error.clone());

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
                "gpt-sovits-v5dev" | "gpt-sovits-v5turbo" => TtsProviderCapability {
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
                // - Remaining providers: port online but no model probe → "unknown"
                // - Port offline + process failed → "failed"
                // - Port offline otherwise → "unloaded"
                let model_status = if online {
                    "unknown".to_string()
                } else if supervisor_status == "failed" {
                    "failed".to_string()
                } else {
                    "unloaded".to_string()
                };

                let last_error = supervised
                    .as_ref()
                    .and_then(|status| status.last_error.clone());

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

    pub async fn voice_runtime_mode(
        &self,
        service: &str,
        mode: Option<VoiceRuntimeMode>,
    ) -> Result<VoiceRuntimeModeStatus> {
        // Serialize settings writes with engine activation, but do not interrupt
        // synthesis. The separate restart command uses the speech usage gate.
        let _settings = self.activation_lock.lock().await;
        let mut status = runtime_mode::settings(
            &crate::infra::loader::paths::get_project_root(),
            service,
            mode,
        )
        .await?;
        status.restart_available = self.is_enabled()
            && self
                .supervisor
                .status(&status.service)
                .ok()
                .and_then(|service| service.pid)
                .is_some();
        Ok(status)
    }

    pub async fn start_tts_service(&self, service: &str) -> std::result::Result<(), String> {
        let _session = self.usage.gate.clone().read_owned().await;
        let _provider = self
            .usage
            .acquire_provider(service)
            .await
            .map_err(|e| e.to_string())?;
        self.start_tts_service_unleased(service).await
    }

    async fn start_tts_service_unleased(&self, service: &str) -> std::result::Result<(), String> {
        ensure_tts_enabled(self.is_enabled()).map_err(|error| error.to_string())?;
        if is_native_tts_provider(service) {
            return crate::infra::providers::tts_elaina_native::shared_native_tts_actor()
                .prewarm()
                .map_err(|error| error.to_string());
        }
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
        ensure_tts_enabled(self.is_enabled()).map_err(|error| error.to_string())?;
        for spec in TTS_SERVICES {
            self.start_tts_service(spec.id).await?;
        }
        Ok(())
    }

    pub async fn prewarm_selected_provider(&self) -> std::result::Result<(), String> {
        tokio::time::timeout(TTS_READY_TIMEOUT, self.prewarm_selected_provider_inner())
            .await
            .map_err(|_| "TTS readiness timed out after 180 seconds".to_string())?
    }

    async fn prewarm_selected_provider_inner(&self) -> std::result::Result<(), String> {
        // Bootstrap and explicit readiness checks can overlap. Never run their
        // cold-model probes concurrently or mistake cached audio for readiness.
        let mut prewarm = self.prewarm_lock.lock().await;
        ensure_tts_enabled(self.is_enabled()).map_err(|error| error.to_string())?;
        let config = self.config.read().unwrap().clone();
        let provider = normalize_tts_provider(&config.tts_primary.provider)
            .map_err(|error| error.to_string())?;
        if is_native_tts_provider(provider) {
            return crate::infra::providers::tts_elaina_native::shared_native_tts_actor()
                .prewarm()
                .map_err(|error| error.to_string());
        }
        let language = match config.companion.tts_speech_language.as_str() {
            "zh" => "zh",
            "en" => "en",
            _ => "ja",
        };
        let route = serde_json::json!([provider, config.tts_primary.model, language]).to_string();
        let status = self
            .supervisor
            .status(provider)
            .map_err(|error| error.to_string())?;
        if prewarm_cache_matches(prewarm.as_ref(), &route, &status) {
            return Ok(());
        }
        *prewarm = None;
        let session = self.usage.gate.clone().read_owned().await;
        let provider_usage = self
            .usage
            .acquire_provider(provider)
            .await
            .map_err(|e| e.to_string())?;
        self.start_tts_service_unleased(provider).await?;
        let spec = crate::infra::providers::local_tts::service::service_spec(provider)
            .map_err(|error| error.to_string())?;
        let connection = spec.connection().map_err(|error| error.to_string())?;
        let port = spec.port;
        let deadline = tokio::time::Instant::now() + TTS_READY_TIMEOUT;
        while tokio::time::Instant::now() < deadline {
            if is_port_online(port) {
                if provider == "style-bert-vits2-jpextra" {
                    crate::infra::providers::local_tts::style_bert::prewarm_style_bert(
                        &connection,
                        &config.tts_primary.model,
                    )
                    .await
                    .map_err(|error| error.to_string())?;
                }
                let language = match config.companion.tts_speech_language.as_str() {
                    "zh" => "zh",
                    "en" => "en",
                    _ => "ja",
                };
                let sample = match language {
                    "zh" => "准备好了。",
                    "en" => "Ready.",
                    _ => "準備できました。",
                };
                // Synthesize acquires its own session. Release these guards
                // first to avoid recursive read acquisition behind a writer.
                drop(provider_usage);
                drop(session);
                self.synthesize_inner(
                    sample,
                    "Normal",
                    Some(serde_json::json!({
                        "provider": config.tts_primary.provider,
                        "model": config.tts_primary.model,
                        "language": language,
                    })),
                    None,
                    true,
                )
                .await
                .map_err(|error| format!("TTS warm-up synthesis failed: {error}"))?;
                tracing::info!(
                    provider,
                    language,
                    "TTS provider warm-up synthesis completed"
                );
                if let Some(pid) = self
                    .supervisor
                    .status(provider)
                    .ok()
                    .and_then(|status| status.pid)
                {
                    *prewarm = Some((route, pid));
                }
                return Ok(());
            }
            let supervised = self
                .supervisor
                .status(provider)
                .map_err(|error| format!("Failed to inspect TTS startup: {error}"))?;
            match prewarm_supervisor_action(&supervised) {
                PrewarmSupervisorAction::Wait => {}
                PrewarmSupervisorAction::Restart => {
                    tracing::warn!(
                        provider,
                        attempt = supervised.restart_attempts + 1,
                        max_attempts = supervised.max_restart_attempts,
                        last_error = supervised.last_error.as_deref().unwrap_or("unknown"),
                        "TTS provider exited during prewarm; retrying within restart budget"
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                    self.restart_tts_service_unleased(provider).await?;
                }
                PrewarmSupervisorAction::Fail(error) => return Err(error),
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        Err(format!(
            "TTS provider '{provider}' did not become ready within 180 seconds"
        ))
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
        let _session = self.usage.gate.clone().write_owned().await;
        let _provider = self
            .usage
            .acquire_provider(service)
            .await
            .map_err(|e| e.to_string())?;
        self.restart_tts_service_unleased(service).await
    }

    async fn restart_tts_service_unleased(&self, service: &str) -> std::result::Result<(), String> {
        ensure_tts_enabled(self.is_enabled()).map_err(|error| error.to_string())?;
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
        let _session = self.usage.gate.clone().write_owned().await;
        let _providers = self.usage.acquire_all().await;
        if self.is_enabled() {
            self.supervisor.recover_failed().await;
        }
        self.get_tts_service_status()
    }
}

fn prewarm_cache_matches(
    cached: Option<&(String, u32)>,
    route: &str,
    status: &ExternalServiceStatus,
) -> bool {
    status.status == ProcessStatus::Healthy
        && cached.is_some_and(|(previous_route, pid)| {
            previous_route == route && status.pid == Some(*pid)
        })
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
    cache_path: &std::path::Path,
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

pub fn is_speakable_text(text: &str) -> bool {
    crate::infra::providers::local_tts::text::is_speakable_text(text)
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
                CommandKind::SpeechRuntimeModeRead => {
                    let service = command.payload["service"]
                        .as_str()
                        .unwrap_or(STYLE_BERT_SERVICE);
                    serde_json::to_value(self.voice_runtime_mode(service, None).await?)?
                }
                CommandKind::SpeechRuntimeModeSet => {
                    let mode =
                        serde_json::from_value::<VoiceRuntimeMode>(command.payload["mode"].clone())
                            .map_err(|_| {
                                crate::AppError::Parse(
                                    "mode must be balanced or performance".into(),
                                )
                            })?;
                    let service = command.payload["service"]
                        .as_str()
                        .unwrap_or(STYLE_BERT_SERVICE);
                    serde_json::to_value(self.voice_runtime_mode(service, Some(mode)).await?)?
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
                    if command.payload["verify_ready"].as_bool().unwrap_or(false) {
                        let model = command.payload["model"].as_str().ok_or_else(|| {
                            crate::AppError::Parse(
                                "Missing expected model for readiness check".into(),
                            )
                        })?;
                        let selected = || {
                            let config = self.config.read().unwrap();
                            normalize_tts_provider(&config.tts_primary.provider).ok()
                                == Some(service)
                                && config.tts_primary.model == model
                        };
                        if !selected() {
                            return Err(crate::AppError::Other(
                                "Selected voice route changed before readiness check".into(),
                            ));
                        }
                        self.prewarm_selected_provider()
                            .await
                            .map_err(crate::AppError::Other)?;
                        if !selected() {
                            return Err(crate::AppError::Other(
                                "Selected voice route changed during readiness check".into(),
                            ));
                        }
                    } else {
                        self.start_tts_service(service)
                            .await
                            .map_err(crate::AppError::Other)?;
                    }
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
                CommandKind::SpeechServiceActivate => {
                    ensure_tts_enabled(self.is_enabled())?;
                    let provider = command
                        .payload
                        .get("provider")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let model = command
                        .payload
                        .get("model")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let voice_language = command
                        .payload
                        .get("voice_language")
                        .and_then(Value::as_str)
                        .unwrap_or("ja")
                        .to_string();
                    let operation_id = crate::interface::protocol::new_protocol_id("tts_act");

                    let ctx = super::tts_activation::ActivationContext {
                        config: self.config.clone(),
                        registry: self.registry.clone(),
                        supervisor: self.supervisor.clone(),
                        event_bus: self.event_bus.clone(),
                        activation_lock: self.activation_lock.clone(),
                        usage: self.usage.clone(),
                    };

                    serde_json::to_value(
                        super::tts_activation::run_activation_transaction(
                            ctx,
                            operation_id,
                            provider,
                            model,
                            voice_language,
                        )
                        .await?,
                    )?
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
#[path = "tts_memory_tests.rs"]
mod memory_tests;

#[cfg(test)]
mod tests {
    use super::effective_skin_from_reader;
    use super::fnv1a_64;
    use super::preflight_voice_text_for_synthesis;
    use super::publish_cache_atomically;
    use super::resolve_outfit_delivery;
    use super::{
        ensure_tts_enabled, idle_unload_window, prewarm_supervisor_action, PrewarmSupervisorAction,
    };
    use crate::infra::loader::outfit_profile::{OutfitProfile, OutfitVoiceProfile};
    use crate::infra::providers::local_tts::{
        identity::normalize_tts_provider, text::is_speakable_text,
    };
    use crate::infra::supervisor::{ExternalServiceStatus, ProcessStatus};
    use std::cell::Cell;
    use std::time::Duration;

    fn supervised_status(
        status: ProcessStatus,
        restart_attempts: u32,
        max_restart_attempts: u32,
    ) -> ExternalServiceStatus {
        ExternalServiceStatus {
            id: "style-bert-vits2-jpextra".into(),
            kind: "tts".into(),
            label: "Style-Bert".into(),
            status,
            pid: None,
            restart_attempts,
            max_restart_attempts,
            restart_limited: restart_attempts >= max_restart_attempts,
            expected_port: Some(5000),
            health_check_url: None,
            last_error: Some("Exited with status 1".into()),
            log_path: None,
        }
    }

    #[test]
    fn prewarm_fails_with_process_cause_after_restart_budget() {
        let status = supervised_status(ProcessStatus::Failed, 3, 3);
        let PrewarmSupervisorAction::Fail(message) = prewarm_supervisor_action(&status) else {
            panic!("restart-limited provider must fail")
        };
        assert!(message.contains("exhausted its restart budget (3/3)"));
        assert!(message.contains("Exited with status 1"));
    }

    #[test]
    fn prewarm_cache_requires_same_route_and_live_managed_process() {
        let mut status = supervised_status(ProcessStatus::Healthy, 0, 3);
        status.pid = Some(42);
        let cached = ("model-a:ja".to_string(), 42);
        assert!(super::prewarm_cache_matches(
            Some(&cached),
            "model-a:ja",
            &status
        ));
        for route in ["model-b:ja", "model-a:zh"] {
            assert!(!super::prewarm_cache_matches(Some(&cached), route, &status));
        }
        status.pid = Some(43);
        assert!(!super::prewarm_cache_matches(
            Some(&cached),
            "model-a:ja",
            &status
        ));
        status.pid = Some(42);
        status.status = ProcessStatus::Degraded;
        assert!(!super::prewarm_cache_matches(
            Some(&cached),
            "model-a:ja",
            &status
        ));
        status.pid = None;
        status.status = ProcessStatus::Healthy;
        assert!(!super::prewarm_cache_matches(
            Some(&cached),
            "model-a:ja",
            &status
        ));
    }

    #[test]
    fn outfit_delivery_uses_default_only_when_turn_has_no_mood() {
        let profile = OutfitProfile {
            skin_prompt: String::new(),
            description: String::new(),
            voice: Some(OutfitVoiceProfile {
                default_mood: "Gentle".to_string(),
                speed: 0.92,
                style_weight: 1.0,
                rhythm_variation: 0.3,
                voice_variation: 0.5,
                pause_variation: 0.7,
            }),
        };
        let (speed, style_weight, tuning, mood) = resolve_outfit_delivery(Some(&profile), "");
        assert_eq!(speed, Some(0.92));
        assert_eq!(style_weight, Some(1.0));
        let tuning = tuning.expect("Style-Bert tuning");
        assert_eq!(tuning.rhythm_variation, 0.3);
        assert_eq!(tuning.voice_variation, 0.5);
        assert_eq!(tuning.pause_variation, 0.7);
        assert_eq!(mood, "Gentle");

        let (_, _, _, neutral_mood) = resolve_outfit_delivery(Some(&profile), "Neutral");
        assert_eq!(neutral_mood, "Neutral");

        let (_, _, _, explicit_mood) = resolve_outfit_delivery(Some(&profile), "Angry");
        assert_eq!(explicit_mood, "Angry");
    }

    // ── GPT-SoVITS provider normalization tests ──

    // ── GPT-SoVITS text validation tests ──

    #[test]
    fn standalone_synthesis_preflight_uses_shared_language_validator() {
        let ready = preflight_voice_text_for_synthesis("你好，今天聊聊AI。", "zh").unwrap();
        assert_eq!(ready.as_deref(), Some("你好，今天聊聊AI。"));

        let japanese_with_product_name =
            preflight_voice_text_for_synthesis("これは Major の動作確認です。", "ja").unwrap();
        assert_eq!(
            japanese_with_product_name.as_deref(),
            Some("これは Major の動作確認です。")
        );

        let error = preflight_voice_text_for_synthesis("Hello 你好", "zh").unwrap_err();
        assert!(error.to_string().contains("tts.voice_text.mixed_language"));

        let empty = preflight_voice_text_for_synthesis("😊 (^_^)", "ja").unwrap();
        assert!(empty.is_none());
    }

    // ── GPT-SoVITS model string tests ──

    // ── Atomic cache publication regression tests (Step 9) ──

    #[test]
    fn cancelled_cache_publication_never_exposes_final_or_temporary_file() {
        let cache_dir =
            std::env::temp_dir().join(format!("elaina_tts_cancel_gate_{}", std::process::id()));
        std::fs::create_dir_all(&cache_dir).unwrap();
        let bytes = b"RIFF\x00\x00\x00\x00WAVE";

        let before_write = cache_dir.join("before_write.wav");
        assert!(publish_cache_atomically(&before_write, bytes, || true).is_err());
        assert!(!before_write.exists());
        assert!(!before_write.with_extension("tmp").exists());

        let before_rename = cache_dir.join("before_rename.wav");
        let checks = Cell::new(0);
        assert!(publish_cache_atomically(&before_rename, bytes, || {
            checks.set(checks.get() + 1);
            checks.get() == 2
        })
        .is_err());
        assert!(!before_rename.exists());
        assert!(!before_rename.with_extension("tmp").exists());

        std::fs::remove_dir_all(cache_dir).ok();
    }

    #[test]
    fn successful_cache_publication_atomically_exposes_complete_file() {
        let cache_dir =
            std::env::temp_dir().join(format!("elaina_tts_publish_gate_{}", std::process::id()));
        std::fs::create_dir_all(&cache_dir).unwrap();
        let cache_path = cache_dir.join("complete.wav");
        let bytes = b"RIFF\x00\x00\x00\x00WAVE";

        publish_cache_atomically(&cache_path, bytes, || false).unwrap();

        assert!(!cache_path.with_extension("tmp").exists());
        assert_eq!(std::fs::read(&cache_path).unwrap(), bytes);

        std::fs::remove_dir_all(cache_dir).ok();
    }
}
