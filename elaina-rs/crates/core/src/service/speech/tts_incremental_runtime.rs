//! Incremental speech runtime facade (Slice 7.5).
//!
//! Coordinates the stable-sentence committer (7.2), bounded synthesis queue
//! (7.2), provider lifecycle/router/bounded cache (7.3), and the renderer-side
//! playback queue (7.4, in `elaina-renderer`) into a single incremental speech
//! runtime. Pure coordination logic; the live TTS provider call and the audio
//! backend are wired by the runtime owner after the acceptance matrix closes.
//!
//! **Acceptance gate.** The facade exposes `acceptance_closed: bool`, default
//! `false`. Until the maintainer closes every Slice 7 acceptance item against
//! real hardware (audible matrix, provider soak, cache soak, idle-unload
//! behavior), `acceptance_closed` stays `false` and:
//! - the incremental path is **not** the accepted native-renderer speech path;
//! - the legacy complete-WAV path remains the only live speech path;
//! - the unbounded legacy cache is **not** retired.
//!
//! This is the explicit, evidence-gated cutover the planning record requires.
//! Flipping `acceptance_closed` to `true` is a maintainer action recorded in
//! this plan's Result Record, not an automated one.

use std::collections::HashMap;
use std::time::Instant;

use crate::service::speech::tts_incremental::{
    IncrementalProviderCapability, SegmentId, SpeechCacheConfig, SpeechRuntimeMetrics,
    SynthesisSchedulePolicy,
};
use crate::service::speech::tts_incremental_lifecycle::{
    BoundedSpeechCache, CircuitBreaker, ModelLifecycleEngine, ProviderRouter,
};
use crate::service::speech::tts_incremental_planner::{
    PlannedSegmentLite, QueueAction, SpeechPlanner, StableSentenceCommitter, SynthesisQueue,
};

struct SpeechStreamState {
    turn_id: String,
    committer: StableSentenceCommitter,
}

/// Configuration for the incremental speech runtime.
#[derive(Debug, Clone)]
pub struct IncrementalSpeechConfig {
    pub schedule: SynthesisSchedulePolicy,
    pub cache: SpeechCacheConfig,
    /// Ordered provider preference; primary first.
    pub provider_preference: Vec<String>,
    /// Whether the incremental path is accepted as the native-renderer speech
    /// path. Default `false`; the maintainer flips this after the Slice 7
    /// acceptance matrix closes.
    pub acceptance_closed: bool,
}

impl Default for IncrementalSpeechConfig {
    fn default() -> Self {
        Self {
            schedule: SynthesisSchedulePolicy::default(),
            cache: SpeechCacheConfig::default(),
            provider_preference: Vec::new(),
            acceptance_closed: false,
        }
    }
}

/// The incremental speech runtime. Owns the committer, planner, per-speech
/// synthesis queues, bounded cache, circuit breaker, lifecycle engine, and
/// router. The renderer-side playback queue lives in `elaina-renderer`.
pub struct IncrementalSpeechRuntime {
    config: IncrementalSpeechConfig,
    streams: HashMap<String, SpeechStreamState>,
    planner: SpeechPlanner,
    queues: HashMap<String, SynthesisQueue>,
    cache: BoundedSpeechCache,
    breaker: CircuitBreaker,
    lifecycle: ModelLifecycleEngine,
    router: ProviderRouter,
    capabilities: HashMap<String, IncrementalProviderCapability>,
}

impl IncrementalSpeechRuntime {
    pub fn new(config: IncrementalSpeechConfig) -> Self {
        let router = ProviderRouter::new(config.provider_preference.clone());
        Self {
            streams: HashMap::new(),
            planner: SpeechPlanner::default(),
            queues: HashMap::new(),
            cache: BoundedSpeechCache::new(config.cache.clone()),
            breaker: CircuitBreaker::default(),
            lifecycle: ModelLifecycleEngine::default(),
            router,
            config,
            capabilities: HashMap::new(),
        }
    }

    /// Whether the incremental path is accepted as the native-renderer speech
    /// path. Until this returns `true`, the legacy complete-WAV path remains
    /// the only live speech path and the unbounded legacy cache is not retired.
    pub fn acceptance_closed(&self) -> bool {
        self.config.acceptance_closed
    }

    /// Register a provider's incremental capability (additive; existing
    /// providers default to `legacy_complete_wav` until 7.5 upgrades them).
    pub fn register_capability(&mut self, cap: IncrementalProviderCapability) {
        self.capabilities.insert(cap.provider_id.clone(), cap);
    }

    /// Feed streamed text into the committer for a speech and plan any
    /// committed sentences into the speech's synthesis queue.
    pub fn feed_stream(
        &mut self,
        turn_id: String,
        speech_id: String,
        chunk: &str,
    ) -> Vec<PlannedSegmentLite> {
        let stream = self
            .streams
            .entry(speech_id.clone())
            .or_insert_with(|| SpeechStreamState {
                turn_id,
                committer: StableSentenceCommitter::default(),
            });
        let sentences = stream.committer.feed(chunk);
        if sentences.is_empty() {
            return Vec::new();
        }
        let turn_id = stream.turn_id.clone();
        self.plan_and_enqueue(turn_id, speech_id, sentences)
    }

    fn plan_and_enqueue(
        &mut self,
        turn_id: String,
        speech_id: String,
        sentences: Vec<String>,
    ) -> Vec<PlannedSegmentLite> {
        let planned = self.planner.plan(turn_id, speech_id.clone(), sentences);
        let queue = self
            .queues
            .entry(speech_id)
            .or_insert_with(|| SynthesisQueue::new(self.config.schedule));
        let mut lites = Vec::new();
        for p in &planned {
            let lite = PlannedSegmentLite::from(p);
            queue.enqueue(lite.clone());
            lites.push(lite);
        }
        lites
    }

    /// Finalize a speech: flush and enqueue any remainder, then mark its queue
    /// finalized. Returns newly planned remainder segments.
    pub fn finalize_speech(&mut self, speech_id: &str) -> Vec<PlannedSegmentLite> {
        let remainder = self.streams.remove(speech_id).and_then(|mut stream| {
            stream
                .committer
                .finalize()
                .map(|text| (stream.turn_id, text))
        });
        let planned = remainder
            .map(|(turn_id, text)| {
                self.plan_and_enqueue(turn_id, speech_id.to_string(), vec![text])
            })
            .unwrap_or_default();
        if let Some(queue) = self.queues.get_mut(speech_id) {
            queue.finalize_speech();
        }
        self.planner.retire(&speech_id.to_string());
        planned
    }

    pub fn next_queue_action(&mut self, speech_id: &str) -> Option<QueueAction> {
        self.queues
            .get_mut(speech_id)
            .map(SynthesisQueue::next_action)
    }

    pub fn complete_inference(
        &mut self,
        speech_id: &str,
        segment_id: SegmentId,
        audio_resource: String,
        duration_ms: u32,
    ) {
        if let Some(queue) = self.queues.get_mut(speech_id) {
            queue.complete_inference(segment_id, audio_resource, duration_ms);
        }
    }

    pub fn fail_inference(&mut self, speech_id: &str, segment_id: SegmentId) {
        if let Some(queue) = self.queues.get_mut(speech_id) {
            queue.fail_inference(segment_id);
        }
    }

    pub fn mark_playing(&mut self, speech_id: &str, segment_id: SegmentId) {
        if let Some(queue) = self.queues.get_mut(speech_id) {
            queue.mark_playing(segment_id);
        }
    }

    pub fn advance_playback(&mut self, speech_id: &str) {
        if let Some(queue) = self.queues.get_mut(speech_id) {
            queue.advance_playback();
        }
    }

    pub fn retire_speech(&mut self, speech_id: &str) {
        self.streams.remove(speech_id);
        self.queues.remove(speech_id);
        self.planner.retire(&speech_id.to_string());
    }

    /// Route a synthesis request to the best provider given current circuit
    /// state. Returns `None` when every provider's circuit is open.
    pub fn route_provider(&mut self, now: Instant) -> Option<String> {
        self.router.route(&mut self.breaker, now)
    }

    /// Record a provider success (resets the circuit).
    pub fn record_provider_success(&mut self, provider_id: &str) {
        self.breaker.record_success(provider_id);
    }

    /// Record a provider failure (may open the circuit).
    pub fn record_provider_failure(&mut self, provider_id: &str, now: Instant) {
        self.breaker.record_failure(provider_id, now);
    }

    /// Bounded cache access (for the runtime to insert synthesized artifacts).
    pub fn cache_mut(&mut self) -> &mut BoundedSpeechCache {
        &mut self.cache
    }

    /// Model lifecycle control for the future live provider adapter.
    pub fn lifecycle_mut(&mut self) -> &mut ModelLifecycleEngine {
        &mut self.lifecycle
    }

    /// Snapshot runtime metrics for diagnostics.
    pub fn metrics(&self) -> SpeechRuntimeMetrics {
        SpeechRuntimeMetrics {
            cache: self.cache.metrics().clone(),
            providers: HashMap::new(),
            active_speeches: self.queues.len() as u32,
            buffered_segments: self
                .queues
                .values()
                .map(SynthesisQueue::buffered_segments)
                .sum(),
            playing_segments: self
                .queues
                .values()
                .filter(|queue| queue.is_playing())
                .count() as u32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_default_is_not_accepted() {
        let rt = IncrementalSpeechRuntime::new(IncrementalSpeechConfig::default());
        assert!(!rt.acceptance_closed());
    }

    #[test]
    fn runtime_feeds_stream_and_plans_segments() {
        let mut rt = IncrementalSpeechRuntime::new(IncrementalSpeechConfig::default());
        let lites = rt.feed_stream("t1".into(), "s1".into(), "Hello. World.");
        assert_eq!(lites.len(), 2);
        assert_eq!(lites[0].segment_id, 0);
        assert_eq!(lites[1].segment_id, 1);
    }

    #[test]
    fn runtime_finalize_flushes_remainder() {
        let mut rt = IncrementalSpeechRuntime::new(IncrementalSpeechConfig::default());
        rt.feed_stream("t1".into(), "s1".into(), "No boundary here");
        let remainder = rt.finalize_speech("s1");
        assert_eq!(remainder.len(), 1);
        assert_eq!(remainder[0].text, "No boundary here");
        assert!(matches!(
            rt.next_queue_action("s1"),
            Some(QueueAction::StartInference { segment_id: 0 })
        ));
    }

    #[test]
    fn runtime_isolates_interleaved_speech_committers() {
        let mut rt = IncrementalSpeechRuntime::new(IncrementalSpeechConfig::default());
        assert!(rt.feed_stream("t1".into(), "s1".into(), "First").is_empty());
        assert!(rt
            .feed_stream("t2".into(), "s2".into(), "Second")
            .is_empty());
        let first = rt.feed_stream("t1".into(), "s1".into(), " speech.");
        let second = rt.feed_stream("t2".into(), "s2".into(), " speech.");
        assert_eq!(first[0].text, "First speech.");
        assert_eq!(second[0].text, "Second speech.");
    }

    #[test]
    fn runtime_finalized_remainder_creates_missing_queue() {
        let mut rt = IncrementalSpeechRuntime::new(IncrementalSpeechConfig::default());
        rt.feed_stream("t1".into(), "s1".into(), "Only remainder");
        let planned = rt.finalize_speech("s1");
        assert_eq!(planned.len(), 1);
        assert!(matches!(
            rt.next_queue_action("s1"),
            Some(QueueAction::StartInference { segment_id: 0 })
        ));
    }

    #[test]
    fn runtime_queue_controls_drive_speech_to_completion() {
        let mut rt = IncrementalSpeechRuntime::new(IncrementalSpeechConfig::default());
        rt.feed_stream("t1".into(), "s1".into(), "One. Two.");
        rt.finalize_speech("s1");
        for segment_id in 0..2 {
            assert!(matches!(
                rt.next_queue_action("s1"),
                Some(QueueAction::StartInference { segment_id: id }) if id == segment_id
            ));
            rt.complete_inference("s1", segment_id, format!("a{segment_id}"), 100);
        }
        assert!(matches!(
            rt.next_queue_action("s1"),
            Some(QueueAction::DeliverForPlayback { .. })
        ));
        rt.mark_playing("s1", 0);
        rt.advance_playback("s1");
        rt.mark_playing("s1", 1);
        rt.advance_playback("s1");
        assert!(matches!(
            rt.next_queue_action("s1"),
            Some(QueueAction::SpeechComplete)
        ));
    }

    #[test]
    fn runtime_routes_around_open_circuit() {
        let mut config = IncrementalSpeechConfig::default();
        config.provider_preference = vec!["primary".into(), "backup".into()];
        let mut rt = IncrementalSpeechRuntime::new(config);
        let now = Instant::now();
        // Force the primary circuit open (threshold 3 by default).
        for _ in 0..5 {
            rt.record_provider_failure("primary", now);
        }
        assert_eq!(rt.route_provider(now), Some("backup".into()));
    }

    #[test]
    fn acceptance_gate_controls_retirement() {
        // The facade documents the gate; the test confirms the flag is the
        // single switch the maintainer flips after acceptance.
        let mut config = IncrementalSpeechConfig::default();
        assert!(!config.acceptance_closed);
        config.acceptance_closed = true;
        let rt = IncrementalSpeechRuntime::new(config);
        assert!(rt.acceptance_closed());
    }

    #[test]
    fn runtime_registers_capability_additively() {
        let mut rt = IncrementalSpeechRuntime::new(IncrementalSpeechConfig::default());
        rt.register_capability(IncrementalProviderCapability::legacy_complete_wav(
            "style-bert-vits2-jpextra",
        ));
        assert!(rt.capabilities.contains_key("style-bert-vits2-jpextra"));
    }

    #[test]
    fn runtime_metrics_reports_cache_and_active_speeches() {
        let mut rt = IncrementalSpeechRuntime::new(IncrementalSpeechConfig::default());
        rt.feed_stream("t1".into(), "s1".into(), "One. Two.");
        let m = rt.metrics();
        assert_eq!(m.active_speeches, 1);
        assert_eq!(
            m.cache,
            crate::service::speech::tts_incremental::SpeechCacheMetrics::default()
        );
    }
}
