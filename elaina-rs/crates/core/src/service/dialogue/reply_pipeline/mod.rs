pub mod emotion_decoration;
pub mod normalize_chinese;
pub mod parsed_reply;
pub mod sanitize_action;
pub mod strip_inner_voice;
pub mod validate_japanese;

pub use emotion_decoration::EmotionDecoration;
pub use normalize_chinese::NormalizeChinese;
pub use parsed_reply::ParsedReply;
pub use sanitize_action::SanitizeAction;
pub use strip_inner_voice::StripInnerVoice;
pub use validate_japanese::ValidateJapanese;

use crate::infra::loader::config::RuntimeConfig;
use crate::Result;

pub trait ReplyProcessor: Send + Sync {
    fn process(&self, reply: &mut ParsedReply) -> Result<()>;
}

pub struct ReplyPipeline {
    processors: Vec<Box<dyn ReplyProcessor>>,
}

impl ReplyPipeline {
    pub fn new() -> Self {
        Self::with_style("natural")
    }

    pub fn with_style(style: &str) -> Self {
        Self {
            processors: vec![
                Box::new(StripInnerVoice),
                Box::new(NormalizeChinese),
                Box::new(ValidateJapanese),
                Box::new(SanitizeAction),
                Box::new(EmotionDecoration::new(style)),
            ],
        }
    }

    pub fn with_config(config: &RuntimeConfig) -> Self {
        Self::with_style(config.companion.effective_emotion_decoration_style())
    }

    pub fn process(&self, reply: &mut ParsedReply) -> Result<()> {
        for processor in &self.processors {
            processor.process(reply)?;
        }
        // Sync compatibility fields
        reply.ja_text = reply.display_ja.clone();
        reply.zh_text = reply.display_zh.clone();
        reply.action_text = if reply.action_labels.is_empty() {
            "none".to_string()
        } else {
            reply.action_labels.join(",")
        };
        Ok(())
    }
}

impl Default for ReplyPipeline {
    fn default() -> Self {
        Self::new()
    }
}
