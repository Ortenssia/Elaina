use std::sync::Arc;

use crate::service::dialogue::service::DialogueService;
use crate::service::speech::asr::AsrService;
use crate::service::speech::tts::TtsService;
use crate::service::vision::service::VisionService;
use crate::Result;

#[derive(Debug, Default)]
pub struct RouterResult {
    pub zh_text: String,
    pub ja_text: String,
    pub audio_payload: String,
}

pub struct TaskRouter {
    pub reasoner: Arc<DialogueService>,
    pub vision: Arc<VisionService>,
    pub asr: Arc<AsrService>,
    pub tts: Arc<TtsService>,
}

impl TaskRouter {
    /// Pure text chat flow: text → reasoner → TTS synthesis.
    pub async fn text_chat(&self, user_text: &str) -> Result<RouterResult> {
        let reply = self.reasoner.reply_bilingual(user_text, "", "").await?;
        let wav = self
            .tts
            .synthesize(&reply.ja_text, &reply.mood, None, None)
            .await
            .ok()
            .unwrap_or_default();
        Ok(RouterResult {
            zh_text: reply.zh_text,
            ja_text: reply.ja_text,
            audio_payload: wav,
        })
    }

    /// Vision + reasoning flow: capture → describe → reason.
    pub async fn vision_then_reason(
        &self,
        user_text: &str,
        vision_request: &str,
        image_paths: &[String],
    ) -> Result<RouterResult> {
        let summary = self.vision.describe(vision_request, image_paths).await?;
        let reply = self
            .reasoner
            .reply_bilingual(user_text, "", &summary)
            .await?;
        let wav = self
            .tts
            .synthesize(&reply.ja_text, &reply.mood, None, None)
            .await
            .ok()
            .unwrap_or_default();
        Ok(RouterResult {
            zh_text: reply.zh_text,
            ja_text: reply.ja_text,
            audio_payload: wav,
        })
    }

    /// ASR + reasoning flow: transcribe → reason.
    pub async fn asr_then_reason(&self, audio_file: &str) -> Result<RouterResult> {
        let asr_text = self.asr.transcribe_file(audio_file).await?;
        let reply = self
            .reasoner
            .reply_bilingual(&asr_text, &asr_text, "")
            .await?;
        let wav = self
            .tts
            .synthesize(&reply.ja_text, &reply.mood, None, None)
            .await
            .ok()
            .unwrap_or_default();
        Ok(RouterResult {
            zh_text: reply.zh_text,
            ja_text: reply.ja_text,
            audio_payload: wav,
        })
    }
}
