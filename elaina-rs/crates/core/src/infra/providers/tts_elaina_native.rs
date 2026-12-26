#[cfg(feature = "local-tts")]
use std::path::PathBuf;
#[cfg(feature = "local-tts")]
use std::sync::OnceLock;

#[cfg(feature = "local-tts")]
use elaina_tts_native::{
    discover_bundle, probe_runtime_capability, CapabilityStatus, ExecutionProviderPreference,
    NativeTtsConfig, NativeTtsStatus, OrtStockSbv2Backend, SynthesisRequest, TtsActorHandle,
    UnavailableBackend,
};
use futures::future::BoxFuture;
use serde_json::json;

#[cfg(feature = "local-tts")]
use crate::infra::loader::config::{load_runtime_config, MAX_TTS_IDLE_UNLOAD_MINUTES};
#[cfg(feature = "local-tts")]
use crate::infra::loader::paths::get_project_root;
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::provider::{
    Provider, ProviderDescriptor, ProviderKind, TtsProvider, TtsSynthesisContext,
};
use crate::Result;

#[cfg(feature = "local-tts")]
static SHARED_NATIVE_ACTOR: OnceLock<TtsActorHandle> = OnceLock::new();

#[cfg(feature = "local-tts")]
fn init_shared_actor() -> TtsActorHandle {
    let root = get_project_root();
    let custom_dir = std::env::var_os("ELAINA_NATIVE_TTS_DIR").map(PathBuf::from);
    let bundle = discover_bundle(&root, custom_dir.as_deref());
    let mut probe_dirs: Vec<PathBuf> = vec![root.join("Voice/Engines/ElainaNative")];
    if let Some(ref paths) = bundle.paths {
        probe_dirs.push(paths.root_dir.clone());
        if let Some(ref dml_dir) = paths.ort_dml_dylib_dir {
            probe_dirs.push(dml_dir.clone());
        }
        if let Some(ref dylib_dir) = paths.ort_dylib_dir {
            probe_dirs.push(dylib_dir.clone());
        }
    }
    let probe_refs: Vec<&std::path::Path> = probe_dirs.iter().map(PathBuf::as_path).collect();
    let runtime = probe_runtime_capability(&probe_refs);

    let loaded_cfg = load_runtime_config(&root.join("Config")).ok();
    let device_str = std::env::var("ELAINA_NATIVE_TTS_DEVICE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| loaded_cfg.as_ref().map(|c| c.companion.tts_native_device.clone()))
        .unwrap_or_else(|| "cuda".into());
    let preference = ExecutionProviderPreference::from_config_str(&device_str);
    let dml_device_id = std::env::var("ELAINA_NATIVE_TTS_DML_DEVICE_ID")
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or(0);
    let prefer_fp16_acoustic = std::env::var("ELAINA_NATIVE_TTS_PREFER_FP16_ACOUSTIC")
        .ok()
        .map(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(true);
    let mut tts_cfg = NativeTtsConfig::default();
    if let Some(ref cfg) = loaded_cfg {
        let mins = cfg
            .companion
            .tts_idle_unload_minutes
            .min(MAX_TTS_IDLE_UNLOAD_MINUTES);
        tts_cfg.idle_unload_secs = mins.saturating_mul(60);
    }

    if let Some(ref paths) = bundle.paths {
        if paths.acoustic_onnx.is_some()
            && paths.jpreprocess_dict_dir.is_some()
            && runtime.status != CapabilityStatus::Unsupported
        {
            let backend = OrtStockSbv2Backend::with_preference(
                paths.ort_dylib_dir.clone(),
                paths.ort_dml_dylib_dir.clone(),
                preference,
                dml_device_id,
                prefer_fp16_acoustic,
            );
            return TtsActorHandle::spawn(tts_cfg, bundle, backend);
        }
    }

    let reason = if !bundle.ready {
        format!(
            "Native ONNX bundle not ready (missing: {})",
            bundle.missing_files.join(", ")
        )
    } else if bundle
        .paths
        .as_ref()
        .is_some_and(|p| p.acoustic_onnx.is_some() && p.jpreprocess_dict_dir.is_none())
    {
        "jpreprocess naist-jdic dictionary missing under Voice/Engines/ElainaNative/jpreprocess-dict (or Style-Bert-VITS2/onnx-runtime/jpreprocess-dict)".into()
    } else if runtime.status == CapabilityStatus::Unsupported {
        runtime.detail
    } else {
        format!(
            "Split-graph ONNX bundle detected ({}); split-graph FFI executor pending activation",
            runtime.detail
        )
    };
    TtsActorHandle::spawn(tts_cfg, bundle, UnavailableBackend::new(reason))
}

#[cfg(feature = "local-tts")]
pub fn shared_native_tts_actor() -> &'static TtsActorHandle {
    SHARED_NATIVE_ACTOR.get_or_init(init_shared_actor)
}

pub struct TtsElainaNative {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
    #[cfg(feature = "local-tts")]
    actor: TtsActorHandle,
}

impl Default for TtsElainaNative {
    fn default() -> Self {
        Self::new()
    }
}

impl TtsElainaNative {
    pub fn new() -> Self {
        let descriptor = ProviderDescriptor {
            id: "provider.elaina-native-tts".into(),
            kind: ProviderKind::Tts,
            name: "elaina-native-tts".into(),
            vendor: Some("elaina-tts-native".into()),
            kinds: vec![],
            supported_capabilities: vec!["capability.speech_synthesis".into()],
            config_schema: json!({}),
            description: "In-process split-graph TensorRT/ORT Japanese TTS Provider".into(),
        };
        Self {
            metadata: ObjectMetadata::new(
                "provider.elaina-native-tts",
                ObjectType::Provider,
                "Elaina Native TTS",
            ),
            descriptor,
            #[cfg(feature = "local-tts")]
            actor: shared_native_tts_actor().clone(),
        }
    }

    pub fn prewarm_async(&self) {
        #[cfg(feature = "local-tts")]
        self.actor.prewarm_async();
    }

    pub fn interrupt(&self) -> u64 {
        #[cfg(feature = "local-tts")]
        {
            self.actor.interrupt()
        }
        #[cfg(not(feature = "local-tts"))]
        {
            0
        }
    }

    #[cfg(feature = "local-tts")]
    pub fn status(&self) -> Result<NativeTtsStatus> {
        self.actor
            .status()
            .map_err(|error| crate::AppError::Other(error.to_string()))
    }
}

impl AppObject for TtsElainaNative {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_tts_provider(&self) -> Option<&dyn TtsProvider> {
        Some(self)
    }
}

impl Provider for TtsElainaNative {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }
}

impl TtsProvider for TtsElainaNative {
    fn synthesize<'a>(&'a self, ctx: TtsSynthesisContext<'a>) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            #[cfg(feature = "local-tts")]
            {
                let actor = self.actor.clone();
                let req = SynthesisRequest {
                    text: ctx.text.to_string(),
                    mood: ctx.mood.to_string(),
                    assist_text: ctx.assist_text.map(str::to_string),
                    prosody_anchor: ctx.prosody_anchor.map(str::to_string),
                    style_weight: ctx.style_weight.map(|w| w as f32),
                    speed: ctx.speed.map(|s| s as f32),
                    tuning: ctx.style_bert_tuning.map(|t| {
                        (
                            t.rhythm_variation as f32,
                            t.voice_variation as f32,
                            t.pause_variation as f32,
                        )
                    }),
                };
                let cancel = ctx.cancellation_flag.clone();
                let output = tokio::task::spawn_blocking(move || actor.synthesize(req, cancel))
                    .await
                    .map_err(|error| {
                        crate::AppError::Api(format!("Native TTS join error: {error}"))
                    })?
                    .map_err(|error| crate::AppError::Api(error.to_string()))?;
                Ok(output.wav_bytes)
            }
            #[cfg(not(feature = "local-tts"))]
            {
                let _ = ctx;
                Err(crate::AppError::Unsupported(
                    "Local TTS disabled on mobile build".into(),
                ))
            }
        })
    }

    fn supported_languages(&self) -> Vec<String> {
        vec!["ja".to_string()]
    }
}
