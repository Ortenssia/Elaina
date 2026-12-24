//! Native in-process split-graph TTS runtime for Elaina.
//!
//! Designed around the Phase 4/5 exported three-model ONNX/TensorRT pipeline:
//! - Distilled fused DeBERTa (`deberta_fused_192.onnx` or `deberta_base6_fast_fused_192.onnx`)
//! - Latent-`z` front-end + SDP/DP + Flow (`engine1_latent_z.onnx`)
//! - Fixed 64-frame (+16-frame context) sliding-chunk vocoder (`engine2_vocoder_64f.onnx`)
//! - 256-D continuous prosody anchor bank (`reference_anchors.json`) with slerp interpolation
//! - Dedicated single-OS-thread actor with `L0Active` / `L1WarmStandby` / `L2DeepSleep`
//!   power lifecycle and `AtomicU64` epoch barge-in cancellation.

pub mod backend;
pub mod bundle;
pub mod chunk_ola;
pub mod indextts25;
pub mod jp_g2p;
pub mod kokoro_zh;
pub mod lifecycle;
#[cfg(feature = "ort-runtime")]
pub mod ort_backend;
pub mod prosody;
pub mod text_frontend;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use backend::{
    BackendCapability, CapabilityStatus, MockTestBackend, NativeTtsBackend, UnavailableBackend,
};
pub use bundle::{
    discover_bundle, discover_ort_dml_dylib_dir, discover_ort_dylib_dir, engine_cache_filename,
    probe_runtime_capability, BundleStatus, ExportManifestMeta, NativeBundlePaths, RuntimeProbe,
};
#[cfg(feature = "ort-runtime")]
pub use ort_backend::{ExecutionProviderPreference, OrtStockSbv2Backend};
pub use chunk_ola::{
    encode_pcm_f32_to_wav, extract_lip_sync_frames, plan_sliding_chunks, stitch_chunk_waveforms,
    stitch_clauses_crossfade, ChunkWindow, LipSyncFrame,
};
pub use indextts25::{
    apply_emotion_vector, discover_indextts25_bundle, IndexTts25BundlePaths,
    IndexTts25BundleStatus, IndexTts25EmotionMatrix, IndexTts25Engine, IndexTts25Request,
    IndexTts25SynthesisOutput, IndexTts25Tokenizer, INDEXTTS25_EMOTION_LABELS,
    INDEXTTS25_SAMPLE_RATE,
};
pub use kokoro_zh::{
    discover_kokoro_zh_bundle, parse_kokoro_voice_expression, resolve_kokoro_speaker_index,
    split_rp_prosody_clauses, verbalize_numbers_and_normalize_rp, KokoroBundlePaths,
    KokoroBundleStatus, KokoroLexicon, KokoroPhonemeChunk, KokoroSynthesisOutput,
    KokoroVoiceBank, KokoroVoicePreset, KokoroZhEngine, KOKORO_CURATED_PRESETS,
    KOKORO_DEFAULT_DIALOGUE_VOICE, KOKORO_DEFAULT_NARRATOR_VOICE, KOKORO_NUM_SPEAKERS,
    KOKORO_SPEAKER_NAMES, KOKORO_ZH_SAMPLE_RATE,
};
pub use lifecycle::{NativeTtsStatus, PowerState, TtsActorHandle};
pub use prosody::{resolve_prosody_preset, slerp_256, AnchorBank, AnchorEntry, ResolvedProsody};
pub use text_frontend::{
    normalize_v4_punctuation, sanitize_en_to_katakana, split_clauses_with_context, ClauseWindow,
};

pub const DEFAULT_SAMPLE_RATE: u32 = 44_100;
pub const DEFAULT_CORE_FRAMES: usize = 64;
pub const DEFAULT_CONTEXT_FRAMES: usize = 16;
pub const DEFAULT_HOP_LENGTH: usize = 512;
pub const DEFAULT_FADE_SAMPLES: usize = 256;
pub const DEFAULT_IDLE_UNLOAD_SECS: u64 = 180;
#[derive(Debug, Error)]
pub enum NativeTtsError {
    #[error("Native TTS bundle unavailable: {0}")]
    BundleUnavailable(String),
    #[error("Native TTS runtime unsupported: {0}")]
    RuntimeUnsupported(String),
    #[error("Native TTS synthesis cancelled")]
    Cancelled,
    #[error("Native TTS I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Native TTS serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Native TTS backend error: {0}")]
    Backend(String),
}

pub type Result<T> = std::result::Result<T, NativeTtsError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeTtsConfig {
    pub custom_bundle_dir: Option<std::path::PathBuf>,
    pub cache_dir: Option<std::path::PathBuf>,
    pub core_frames: usize,
    pub context_frames: usize,
    pub hop_length: usize,
    pub fade_samples: usize,
    pub sample_rate: u32,
    /// Seconds of synthesis inactivity before automatically unloading ONNX/CUDA
    /// sessions and G2P dictionaries to `L2DeepSleep` (`0` = stay resident).
    #[serde(default = "default_idle_unload_secs")]
    pub idle_unload_secs: u64,
}

fn default_idle_unload_secs() -> u64 {
    DEFAULT_IDLE_UNLOAD_SECS
}

impl Default for NativeTtsConfig {
    fn default() -> Self {
        Self {
            custom_bundle_dir: None,
            cache_dir: None,
            core_frames: DEFAULT_CORE_FRAMES,
            context_frames: DEFAULT_CONTEXT_FRAMES,
            hop_length: DEFAULT_HOP_LENGTH,
            fade_samples: DEFAULT_FADE_SAMPLES,
            sample_rate: DEFAULT_SAMPLE_RATE,
            idle_unload_secs: DEFAULT_IDLE_UNLOAD_SECS,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SynthesisRequest {
    pub text: String,
    pub mood: String,
    pub assist_text: Option<String>,
    pub prosody_anchor: Option<String>,
    pub style_weight: Option<f32>,
    pub speed: Option<f32>,
    pub tuning: Option<(f32, f32, f32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynthesisOutput {
    pub wav_bytes: Vec<u8>,
    pub sample_rate: u32,
    pub duration_ms: u32,
    pub lip_sync_frames: Vec<LipSyncFrame>,
    pub backend_used: String,
}
