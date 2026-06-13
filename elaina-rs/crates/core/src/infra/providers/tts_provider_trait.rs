use crate::infra::loader::voice_descriptor::VoiceDescriptor;
use crate::interface::provider::Provider;
use crate::Result;
use futures::future::BoxFuture;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct StyleBertVoiceTuning {
    pub rhythm_variation: f64,
    pub voice_variation: f64,
    pub pause_variation: f64,
}

impl Default for StyleBertVoiceTuning {
    fn default() -> Self {
        Self {
            rhythm_variation: 0.2,
            voice_variation: 0.6,
            pause_variation: 0.8,
        }
    }
}

pub struct TtsSynthesisContext<'a> {
    pub text: &'a str,
    pub mood: &'a str,
    pub language: &'a str,
    pub provider_id: &'a str,
    pub model_identity: &'a str,
    pub ref_audio_path: &'a Path,
    pub voice_descriptor: Option<&'a VoiceDescriptor>,
    pub cancellation_flag: Option<Arc<AtomicBool>>,
    /// Outfit voice speed multiplier (provider-neutral, clamped 0.75..1.25).
    /// Defaults to 1.0 when not set.
    pub speed: Option<f64>,
    /// Outfit style weight (Style-Bert only, clamped 0.0..2.0).
    /// Defaults to 1.2 when not set.
    pub style_weight: Option<f64>,
    /// Optional semantic Style-Bert voice detail controls.
    pub style_bert_tuning: Option<StyleBertVoiceTuning>,
}

pub trait TtsProvider: Provider {
    fn synthesize<'a>(&'a self, ctx: TtsSynthesisContext<'a>) -> BoxFuture<'a, Result<Vec<u8>>>;
    fn supported_languages(&self) -> Vec<String>;
}
