use super::tts_provider_trait::TtsProvider;
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::provider::{Provider, ProviderDescriptor, ProviderKind};
use crate::infra::loader::voice_descriptor::VoiceDescriptor;
use crate::Result;
use futures::future::BoxFuture;
use serde_json::json;

pub struct TtsStyleBert {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
    config: crate::infra::loader::config::RuntimeConfig,
}

impl TtsStyleBert {
    pub fn new(config: crate::infra::loader::config::RuntimeConfig) -> Self {
        let descriptor = ProviderDescriptor {
            id: "provider.style_bert".into(),
            kind: ProviderKind::Tts,
            name: "style-bert-vits2-jpextra".into(),
            vendor: None,
            kinds: vec![],
            supported_capabilities: vec!["capability.speech_synthesis".into()],
            config_schema: json!({}),
            description: "Style-Bert-VITS2 JP-Extra TTS Provider".into(),
        };
        Self {
            metadata: ObjectMetadata::new(
                "provider.style_bert",
                ObjectType::Provider,
                "Style-Bert-VITS2",
            ),
            descriptor,
            config,
        }
    }
}

impl AppObject for TtsStyleBert {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_tts_provider(&self) -> Option<&dyn TtsProvider> {
        Some(self)
    }
}

impl Provider for TtsStyleBert {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }
}

impl TtsProvider for TtsStyleBert {
    fn synthesize<'a>(
        &'a self,
        text: &'a str,
        mood: &'a str,
        voice: &'a VoiceDescriptor,
    ) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            crate::service::speech::tts_providers::synthesize_style_bert(
                text,
                mood,
                Some(voice),
                &self.config,
            )
            .await
        })
    }

    fn supported_languages(&self) -> Vec<String> {
        vec!["ja".to_string()]
    }
}
