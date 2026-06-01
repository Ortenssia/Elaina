use crate::interface::provider::Provider;
use crate::infra::loader::voice_descriptor::VoiceDescriptor;
use crate::Result;
use futures::future::BoxFuture;

pub trait TtsProvider: Provider {
    fn synthesize<'a>(
        &'a self,
        text: &'a str,
        mood: &'a str,
        voice: &'a VoiceDescriptor,
    ) -> BoxFuture<'a, Result<Vec<u8>>>;
    fn supported_languages(&self) -> Vec<String>;
}
