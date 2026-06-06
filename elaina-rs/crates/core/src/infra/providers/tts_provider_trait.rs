use crate::interface::provider::Provider;
use crate::infra::loader::voice_descriptor::VoiceDescriptor;
use crate::Result;
use futures::future::BoxFuture;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub struct TtsSynthesisContext<'a> {
    pub text: &'a str,
    pub mood: &'a str,
    pub language: &'a str,
    pub provider_id: &'a str,
    pub model_identity: &'a str,
    pub ref_audio_path: &'a Path,
    pub voice_descriptor: Option<&'a VoiceDescriptor>,
    pub cancellation_flag: Option<Arc<AtomicBool>>,
}

pub trait TtsProvider: Provider {
    fn synthesize<'a>(
        &'a self,
        ctx: TtsSynthesisContext<'a>,
    ) -> BoxFuture<'a, Result<Vec<u8>>>;
    fn supported_languages(&self) -> Vec<String>;
}
