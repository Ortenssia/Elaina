use super::tts_provider_trait::TtsProvider;
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::provider::{Provider, ProviderDescriptor, ProviderKind};
use crate::infra::loader::voice_descriptor::VoiceDescriptor;
use crate::Result;
use futures::future::BoxFuture;
use serde_json::json;

pub struct TtsGptSovits {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
    config: crate::infra::loader::config::RuntimeConfig,
}

impl TtsGptSovits {
    pub fn new(config: crate::infra::loader::config::RuntimeConfig) -> Self {
        let descriptor = ProviderDescriptor {
            id: "provider.gpt_sovits".into(),
            kind: ProviderKind::Tts,
            name: "gpt-sovits-v2proplus".into(),
            vendor: None,
            kinds: vec![],
            supported_capabilities: vec!["capability.speech_synthesis".into()],
            config_schema: json!({}),
            description: "GPT-SoVITS TTS Provider".into(),
        };
        Self {
            metadata: ObjectMetadata::new(
                "provider.gpt_sovits",
                ObjectType::Provider,
                "GPT-SoVITS",
            ),
            descriptor,
            config,
        }
    }
}

impl AppObject for TtsGptSovits {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_tts_provider(&self) -> Option<&dyn TtsProvider> {
        Some(self)
    }
}

impl Provider for TtsGptSovits {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }
}

impl TtsProvider for TtsGptSovits {
    fn synthesize<'a>(
        &'a self,
        text: &'a str,
        mood: &'a str,
        voice: &'a VoiceDescriptor,
    ) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            let root = crate::infra::loader::paths::get_project_root();
            let ref_audio = if let Some(path) = voice.ref_audio_map.get(mood) {
                if path.is_relative() {
                    root.join(path)
                } else {
                    path.clone()
                }
            } else {
                crate::service::speech::tts_providers::resolve_ref_audio(mood)
            };

            let provider_name = "gpt-sovits-v2proplus";
            crate::service::speech::tts_providers::synthesize_gpt_sovits(
                text,
                provider_name,
                &ref_audio,
                &self.config,
            )
            .await
        })
    }

    fn supported_languages(&self) -> Vec<String> {
        vec!["zh".to_string(), "ja".to_string()]
    }
}
