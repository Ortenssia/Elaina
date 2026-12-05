use crate::Result;

/// Service-facing control surface for incrementally synthesized speech.
///
/// Dialogue depends on this port instead of the concrete multimodal actor so
/// speech rendering can evolve without reversing the service/engine boundary.
pub trait SpeechStreamSink: Send + Sync {
    fn begin_stream(
        &self,
        causation_id: String,
        speech_id: String,
        turn_id: String,
        session_id: String,
        surface_mode: String,
        display_text: String,
        voice_language: String,
        lookahead: usize,
    ) -> Result<()>;

    fn append_beat(
        &self,
        speech_id: &str,
        sequence: u64,
        text: &str,
        mood: &str,
        pause_after_ms: u32,
    ) -> Result<()>;

    #[allow(clippy::too_many_arguments)]
    fn append_beat_with_prosody(
        &self,
        speech_id: &str,
        sequence: u64,
        text: &str,
        mood: &str,
        pause_after_ms: u32,
        _assist_text: Option<&str>,
        _prosody_anchor: Option<&str>,
        _style_weight: Option<f32>,
    ) -> Result<()> {
        self.append_beat(speech_id, sequence, text, mood, pause_after_ms)
    }

    fn commit_stream(&self, speech_id: &str) -> Result<()>;

    fn cancel_stream(&self, speech_id: &str, turn_id: Option<String>);
}
