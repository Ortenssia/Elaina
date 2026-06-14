pub mod asr;
pub mod interactive_voice;
pub mod tts;
pub mod tts_activation;
// Slice 7.1: additive incremental-speech contracts (ordered segment DTOs,
// lifecycle events, correlation identities, provider capability/status,
// bounded-cache config/metrics). Does not touch the legacy complete-WAV path.
pub mod tts_incremental;
pub mod tts_preflight;
pub mod tts_providers;
pub mod tts_service_manager;
pub mod tts_wav;
