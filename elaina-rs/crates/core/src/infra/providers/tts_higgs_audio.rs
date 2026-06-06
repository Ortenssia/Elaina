use super::tts_provider_trait::{TtsProvider, TtsSynthesisContext};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::provider::{Provider, ProviderDescriptor, ProviderKind};
use crate::Result;
use futures::future::BoxFuture;
use serde_json::json;

pub struct TtsHiggsAudio {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
}

impl TtsHiggsAudio {
    pub fn new() -> Self {
        let descriptor = ProviderDescriptor {
            id: "provider.higgs-audio-v3".into(),
            kind: ProviderKind::Tts,
            name: "higgs-audio-v3".into(),
            vendor: None,
            kinds: vec![],
            supported_capabilities: vec!["capability.speech_synthesis".into()],
            config_schema: json!({}),
            description: "Higgs-Audio-V3 TTS Provider".into(),
        };
        Self {
            metadata: ObjectMetadata::new(
                "provider.higgs-audio-v3",
                ObjectType::Provider,
                "Higgs-Audio",
            ),
            descriptor,
        }
    }
}

impl AppObject for TtsHiggsAudio {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_tts_provider(&self) -> Option<&dyn TtsProvider> {
        Some(self)
    }
}

impl Provider for TtsHiggsAudio {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }
}

impl TtsProvider for TtsHiggsAudio {
    fn synthesize<'a>(
        &'a self,
        ctx: TtsSynthesisContext<'a>,
    ) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            crate::service::speech::tts_providers::synthesize_higgs_audio(
                ctx.text,
                ctx.ref_audio_path,
                // config is no longer strictly passed to higgs, but let's check its signature later
                &crate::infra::loader::config::RuntimeConfig::default(), // we will refactor the tts_providers to not require config, or we'll update it
            )
            .await
        })
    }

    fn supported_languages(&self) -> Vec<String> {
        vec!["zh".to_string(), "en".to_string(), "ja".to_string()]
    }
}
