use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::interface::character_types::VoiceDescriptor;
use crate::interface::object::AppObject;

pub type ProviderId = String;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Llm,
    Multimodal,
    Tts,
    Asr,
    Vision,
    Storage,
    Renderer,
    Device,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDescriptor {
    pub id: ProviderId,
    pub kind: ProviderKind,
    pub name: String,
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub kinds: Vec<ProviderKind>,
    #[serde(default)]
    pub supported_capabilities: Vec<String>,
    #[serde(default)]
    pub config_schema: Value,
    #[serde(default)]
    pub description: String,
}

impl ProviderDescriptor {
    pub fn all_kinds(&self) -> Vec<&ProviderKind> {
        let mut kinds: Vec<&ProviderKind> = Vec::new();
        kinds.push(&self.kind);
        for k in &self.kinds {
            if k != &self.kind {
                kinds.push(k);
            }
        }
        kinds
    }

    pub fn has_kind(&self, kind: &ProviderKind) -> bool {
        self.kind == *kind || self.kinds.contains(kind)
    }
}

pub trait Provider: AppObject {
    fn descriptor(&self) -> &ProviderDescriptor;

    fn supports(&self, capability_id: &str) -> bool {
        self.descriptor()
            .supported_capabilities
            .iter()
            .any(|item| item == capability_id)
    }

    fn healthcheck(&self) -> futures::future::BoxFuture<'_, crate::Result<bool>> {
        Box::pin(async { Ok(true) })
    }

    fn configure(&mut self, _config: Value) -> crate::Result<()> {
        Ok(())
    }
}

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
    /// Optional short Japanese acting cue for DeBERTa Assist Text steering.
    pub assist_text: Option<&'a str>,
    /// Optional curated prosody anchor ID (e.g. "smug_tease", "deadpan_cold").
    pub prosody_anchor: Option<&'a str>,
}

pub trait TtsProvider: Provider {
    fn synthesize<'a>(
        &'a self,
        context: TtsSynthesisContext<'a>,
    ) -> BoxFuture<'a, crate::Result<Vec<u8>>>;

    fn supported_languages(&self) -> Vec<String>;
}
