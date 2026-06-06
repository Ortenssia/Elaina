use super::tts_provider_trait::{TtsProvider, TtsSynthesisContext};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::provider::{Provider, ProviderDescriptor, ProviderKind};
use crate::Result;
use futures::future::BoxFuture;
use serde_json::json;

pub struct TtsGptSovits {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
}

impl TtsGptSovits {
    pub fn new(provider_id: &str) -> Self {
        let descriptor = ProviderDescriptor {
            id: format!("provider.{}", provider_id),
            kind: ProviderKind::Tts,
            name: provider_id.to_string(),
            vendor: None,
            kinds: vec![],
            supported_capabilities: vec!["capability.speech_synthesis".into()],
            config_schema: json!({}),
            description: format!("{} TTS Provider", provider_id),
        };
        Self {
            metadata: ObjectMetadata::new(
                format!("provider.{}", provider_id),
                ObjectType::Provider,
                provider_id,
            ),
            descriptor,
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
        ctx: TtsSynthesisContext<'a>,
    ) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            let root = crate::infra::loader::paths::get_project_root();
            let ref_audio = if let Some(path) = ctx.voice_descriptor.and_then(|vd| vd.ref_audio_map.get(ctx.mood)) {
                if path.is_relative() {
                    root.join(path)
                } else {
                    path.clone()
                }
            } else {
                crate::service::speech::tts_providers::resolve_ref_audio(ctx.mood)
            };

            crate::service::speech::tts_providers::synthesize_gpt_sovits(
                ctx.text,
                ctx.provider_id,
                &ref_audio,
                ctx.model_identity,
                ctx.language,
                ctx.cancellation_flag.as_ref(),
            )
            .await
        })
    }

    fn supported_languages(&self) -> Vec<String> {
        vec!["zh".to_string(), "en".to_string(), "ja".to_string()]
    }
}
