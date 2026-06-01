use super::tts_provider_trait::TtsProvider;
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::provider::{Provider, ProviderDescriptor, ProviderKind};
use crate::infra::loader::voice_descriptor::VoiceDescriptor;
use crate::Result;
use futures::future::BoxFuture;
use serde_json::json;

pub struct TtsCosyvoice {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
}

impl TtsCosyvoice {
    pub fn new() -> Self {
        let descriptor = ProviderDescriptor {
            id: "provider.cosyvoice".into(),
            kind: ProviderKind::Tts,
            name: "cosyvoice3".into(),
            vendor: None,
            kinds: vec![],
            supported_capabilities: vec!["capability.speech_synthesis".into()],
            config_schema: json!({}),
            description: "CosyVoice3 TTS Provider".into(),
        };
        Self {
            metadata: ObjectMetadata::new("provider.cosyvoice", ObjectType::Provider, "CosyVoice"),
            descriptor,
        }
    }
}

impl AppObject for TtsCosyvoice {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_tts_provider(&self) -> Option<&dyn TtsProvider> {
        Some(self)
    }
}

impl Provider for TtsCosyvoice {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }
}

impl TtsProvider for TtsCosyvoice {
    fn synthesize<'a>(
        &'a self,
        text: &'a str,
        _mood: &'a str,
        _voice: &'a VoiceDescriptor,
    ) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(
            async move { crate::service::speech::tts_providers::synthesize_cosyvoice3(text).await },
        )
    }

    fn supported_languages(&self) -> Vec<String> {
        vec![
            "zh".to_string(),
            "en".to_string(),
            "ja".to_string(),
            "ko".to_string(),
            "cantonese".to_string(),
        ]
    }
}
