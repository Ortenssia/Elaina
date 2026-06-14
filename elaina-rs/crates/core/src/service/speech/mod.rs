pub mod asr;
pub mod interactive_voice;
pub mod tts;
pub mod tts_activation;
// Slice 7.1: additive incremental-speech contracts (ordered segment DTOs,
// lifecycle events, correlation identities, provider capability/status,
// bounded-cache config/metrics). Does not touch the legacy complete-WAV path.
pub mod tts_incremental;
// Slice 7.2: stable-sentence committer, speech planner, and the bounded
// invariant-enforcing synthesis queue (1 active / 2-segment startup buffer /
// >=1 ahead / <=1 extra in inference). Pure state machine; legacy path intact.
pub mod tts_incremental_planner;
// Slice 7.3: bounded LRU/TTL/size speech cache, circuit-breaker health tracker,
// hot/warm/cold model-lifecycle engine, and provider router. Pure; legacy
// unbounded cache and provider adapters unchanged until Slice 7.5.
pub mod tts_incremental_lifecycle;
// Slice 7.5: incremental speech runtime facade. Coordinates the committer,
// planner, synthesis queue, bounded cache, breaker, lifecycle, and router
// behind an evidence-gated acceptance flag. The legacy complete-WAV path
// remains the only live speech path until acceptance_closed is flipped by the
// maintainer.
pub mod tts_incremental_runtime;
pub mod tts_preflight;
pub mod tts_providers;
pub mod tts_service_manager;
pub mod tts_wav;
