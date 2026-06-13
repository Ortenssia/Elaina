use super::tts_provider_trait::{TtsProvider, TtsSynthesisContext};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::provider::{Provider, ProviderDescriptor, ProviderKind};
use crate::Result;
use futures::future::BoxFuture;
use serde_json::json;

pub struct TtsStyleBert {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
}

impl TtsStyleBert {
    pub fn new() -> Self {
        let descriptor = ProviderDescriptor {
            id: "provider.style-bert-vits2-jpextra".into(),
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
                "provider.style-bert-vits2-jpextra",
                ObjectType::Provider,
                "Style-Bert-VITS2",
            ),
            descriptor,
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
    fn synthesize<'a>(&'a self, ctx: TtsSynthesisContext<'a>) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            crate::service::speech::tts_providers::synthesize_style_bert(
                ctx.text,
                ctx.mood,
                ctx.voice_descriptor,
                ctx.model_identity,
                ctx.cancellation_flag.as_ref(),
                ctx.speed,
                ctx.style_weight,
                ctx.style_bert_tuning,
            )
            .await
        })
    }

    fn supported_languages(&self) -> Vec<String> {
        vec!["ja".to_string()]
    }
}
