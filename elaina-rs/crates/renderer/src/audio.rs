//! Renderer-local segmented audio playback queue and lip sync (Slice 7.4).
//!
//! This module owns the renderer-side half of incremental speech: an ordered
//! segment queue, the two-segment startup buffer enforcement, gapless joins,
//! rebuffer decisions, and mouth-open envelope driving. It is **always-on**
//! pure Rust (no audio-device dependency): the specific native audio crate
//! (`kira`/`rodio`/`cpal` or equivalent) is a prototype decision landed in a
//! later sub-slice once Windows/Linux latency, gapless segment behavior, and
//! device switching are measured. The pure playback clock and lip-sync
//! envelope here are what the audio backend drives.
//!
//! Mouth parameters are driven from renderer-local envelope/phoneme timing,
//! never React state or per-frame process messages (the planning record's
//! hard rule for native mode).

use std::collections::VecDeque;

/// An ordered, approved audio segment ready for playback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackSegment {
    pub segment_id: u32,
    /// Host-authorized relative audio resource reference.
    pub audio_resource: String,
    pub duration_ms: u32,
    /// Optional crossfade with the previous segment.
    pub crossfade_ms: u32,
}

/// State of a segment in the playback queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    /// Buffered and waiting for its turn.
    Buffered,
    /// Handed to the audio backend, but not yet active.
    Scheduled,
    /// Currently playing.
    Playing,
    /// Finished playing.
    Finished,
}

#[derive(Debug, Clone)]
struct QueuedPlayback {
    segment: PlaybackSegment,
    state: PlaybackState,
}

/// What the playback queue wants the audio backend to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackAction {
    /// Begin playing these ordered segments now. The startup pair (or the
    /// finalized single segment) is delivered together.
    Start { segment_ids: Vec<u32> },
    /// Advance to the next buffered segment now (the current one finished).
    Advance { segment_id: u32 },
    /// Rebuffer at a segment boundary until the ahead buffer is healthy.
    Rebuffer { reason: String },
    /// Resume from a rebuffered boundary once the ahead buffer recovers.
    Resume { segment_id: u32 },
    /// Nothing to do; wait for more segments or for the current one to finish.
    Wait,
    /// The speech finished playing all segments.
    SpeechFinished,
}

/// Ordered segment playback queue. Enforces:
/// - multi-segment playback begins only with the startup pair (2 ordered
///   segments delivered together);
/// - a finalized single segment begins immediately (the exception);
/// - gapless joins: the next segment starts when the current finishes, with an
///   optional bounded crossfade;
/// - rebuffer when the ahead buffer drops below the threshold.
#[derive(Debug, Clone)]
pub struct PlaybackQueue {
    /// Number of completed segments required before multi-segment start.
    pub startup_segments: u32,
    /// Minimum buffered segments to maintain ahead of the active one.
    pub ahead_buffer: u32,
    segments: VecDeque<QueuedPlayback>,
    started: bool,
    finalized: bool,
    active: Option<u32>,
    awaiting_active: Option<u32>,
    rebuffering: bool,
}

impl PlaybackQueue {
    pub fn new(startup_segments: u32, ahead_buffer: u32) -> Self {
        Self {
            startup_segments,
            ahead_buffer,
            segments: VecDeque::new(),
            started: false,
            finalized: false,
            active: None,
            awaiting_active: None,
            rebuffering: false,
        }
    }

    /// Mark the speech finalized: no more segments will be enqueued.
    pub fn finalize(&mut self) {
        self.finalized = true;
    }

    /// Enqueue a synthesized, approved segment in order.
    pub fn enqueue(&mut self, segment: PlaybackSegment) -> bool {
        if self
            .segments
            .iter()
            .any(|queued| queued.segment.segment_id == segment.segment_id)
        {
            return false;
        }
        let position = self
            .segments
            .iter()
            .position(|queued| queued.segment.segment_id > segment.segment_id)
            .unwrap_or(self.segments.len());
        self.segments.insert(
            position,
            QueuedPlayback {
                segment,
                state: PlaybackState::Buffered,
            },
        );
        true
    }

    /// Report that the active segment finished playing.
    pub fn active_finished(&mut self) {
        if let Some(id) = self.active.take() {
            if let Some(q) = self
                .segments
                .iter_mut()
                .find(|q| q.segment.segment_id == id)
            {
                q.state = PlaybackState::Finished;
            }
        }
    }

    /// Decide the next action for the audio backend.
    pub fn next_action(&mut self) -> PlaybackAction {
        if self.awaiting_active.is_some() {
            return PlaybackAction::Wait;
        }

        if !self.started {
            // Finalized single-segment exception.
            if self.finalized && self.segments.len() == 1 {
                let id = self.segments[0].segment.segment_id;
                if matches!(self.segments[0].state, PlaybackState::Buffered) {
                    self.schedule(&[id]);
                    self.started = true;
                    self.awaiting_active = Some(id);
                    return PlaybackAction::Start {
                        segment_ids: vec![id],
                    };
                }
            }
            let ids = self.contiguous_ready_ids(0);
            if (ids.len() as u32) >= self.startup_segments {
                let ids = ids
                    .into_iter()
                    .take(self.startup_segments as usize)
                    .collect::<Vec<_>>();
                self.schedule(&ids);
                self.started = true;
                self.awaiting_active = ids.first().copied();
                return PlaybackAction::Start { segment_ids: ids };
            }
            return PlaybackAction::Wait;
        }

        // Never interrupt an active segment to rebuffer. Rebuffering is a
        // deliberate boundary decision after the active segment finishes.
        if self.active.is_some() {
            return PlaybackAction::Wait;
        }

        let expected = self.finished_prefix_len() as u32;
        let ready = self.contiguous_ready_ids(expected);
        if let Some(segment_id) = ready.first().copied() {
            let required = if self.finalized {
                1
            } else {
                self.ahead_buffer.saturating_add(1).max(1)
            };
            if (ready.len() as u32) < required {
                if self.rebuffering {
                    return PlaybackAction::Wait;
                }
                self.rebuffering = true;
                return PlaybackAction::Rebuffer {
                    reason: format!(
                        "ready buffer {} below boundary requirement {required}",
                        ready.len()
                    ),
                };
            }

            self.schedule(&[segment_id]);
            self.awaiting_active = Some(segment_id);
            if self.rebuffering {
                self.rebuffering = false;
                return PlaybackAction::Resume { segment_id };
            }
            return PlaybackAction::Advance { segment_id };
        }

        // Nothing buffered. If finalized and nothing active, speech finished.
        if self.finalized {
            let any_unfinished = self
                .segments
                .iter()
                .any(|q| q.state != PlaybackState::Finished);
            if !any_unfinished {
                return PlaybackAction::SpeechFinished;
            }
            return PlaybackAction::Wait;
        }
        if !self.rebuffering {
            self.rebuffering = true;
            return PlaybackAction::Rebuffer {
                reason: "ready buffer 0 below boundary requirement".to_string(),
            };
        }
        PlaybackAction::Wait
    }

    /// Mark a segment as actively playing after the backend honors a Start,
    /// Advance, or Resume action.
    pub fn mark_active(&mut self, segment_id: u32) -> bool {
        if self.awaiting_active != Some(segment_id) {
            return false;
        }
        self.active = Some(segment_id);
        self.awaiting_active = None;
        if let Some(q) = self
            .segments
            .iter_mut()
            .find(|q| q.segment.segment_id == segment_id)
        {
            q.state = PlaybackState::Playing;
            return true;
        }
        false
    }

    /// Number of segments ready or scheduled but not yet played.
    pub fn buffered_count(&self) -> usize {
        self.segments
            .iter()
            .filter(|q| matches!(q.state, PlaybackState::Buffered | PlaybackState::Scheduled))
            .count()
    }

    pub fn is_rebuffering(&self) -> bool {
        self.rebuffering
    }

    pub fn segment(&self, segment_id: u32) -> Option<&PlaybackSegment> {
        self.segments
            .iter()
            .find(|queued| queued.segment.segment_id == segment_id)
            .map(|queued| &queued.segment)
    }

    pub fn total_duration_ms(&self) -> u32 {
        self.segments
            .iter()
            .map(|queued| queued.segment.duration_ms)
            .fold(0u32, u32::saturating_add)
    }

    fn schedule(&mut self, segment_ids: &[u32]) {
        for queued in &mut self.segments {
            if segment_ids.contains(&queued.segment.segment_id)
                && matches!(queued.state, PlaybackState::Buffered)
            {
                queued.state = PlaybackState::Scheduled;
            }
        }
    }

    fn finished_prefix_len(&self) -> usize {
        self.segments
            .iter()
            .take_while(|queued| matches!(queued.state, PlaybackState::Finished))
            .count()
    }

    fn contiguous_ready_ids(&self, expected: u32) -> Vec<u32> {
        let mut ready = Vec::new();
        let mut next = expected;
        for queued in &self.segments {
            if queued.segment.segment_id < expected {
                continue;
            }
            if queued.segment.segment_id != next
                || !matches!(
                    queued.state,
                    PlaybackState::Buffered | PlaybackState::Scheduled
                )
            {
                break;
            }
            ready.push(queued.segment.segment_id);
            next = next.saturating_add(1);
        }
        ready
    }
}

// ---------------------------------------------------------------------------
// Lip-sync envelope driver.
// ---------------------------------------------------------------------------

/// Drives `mouth_open` from a renderer-local envelope. Pure; the audio backend
/// feeds amplitude samples (or phoneme timing) and the renderer reads
/// `mouth_open` each frame. Never React state, never per-frame IPC.
#[derive(Debug, Clone)]
pub struct LipSyncDriver {
    /// Smoothing factor for the mouth-open value (0..1).
    pub smoothing: f64,
    /// Number of envelope samples to average.
    pub window: usize,
    samples: VecDeque<f64>,
    current: f64,
}

impl Default for LipSyncDriver {
    fn default() -> Self {
        Self {
            smoothing: 0.3,
            window: 8,
            samples: VecDeque::with_capacity(8),
            current: 0.0,
        }
    }
}

impl LipSyncDriver {
    /// Feed one envelope amplitude sample (0..1) and return the smoothed
    /// `mouth_open` value.
    pub fn feed(&mut self, amplitude: f64) -> f64 {
        let amp = amplitude.clamp(0.0, 1.0);
        if self.samples.len() >= self.window {
            self.samples.pop_front();
        }
        self.samples.push_back(amp);
        let avg: f64 = self.samples.iter().copied().sum::<f64>() / self.samples.len() as f64;
        // Smooth toward the windowed average.
        self.current = self.current + (avg - self.current) * self.smoothing;
        self.current
    }

    /// Reset to silence (e.g. on speech stop).
    pub fn reset(&mut self) {
        self.samples.clear();
        self.current = 0.0;
    }

    /// Current mouth-open value without feeding a new sample.
    pub fn current(&self) -> f64 {
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(id: u32, dur: u32) -> PlaybackSegment {
        PlaybackSegment {
            segment_id: id,
            audio_resource: format!("a{id}"),
            duration_ms: dur,
            crossfade_ms: 0,
        }
    }

    #[test]
    fn playback_starts_with_two_segment_buffer() {
        let mut q = PlaybackQueue::new(2, 1);
        assert!(q.enqueue(seg(0, 100)));
        assert!(matches!(q.next_action(), PlaybackAction::Wait));
        assert!(q.enqueue(seg(1, 100)));
        match q.next_action() {
            PlaybackAction::Start { segment_ids } => assert_eq!(segment_ids, vec![0, 1]),
            other => panic!("{other:?}"),
        }
        assert!(matches!(q.next_action(), PlaybackAction::Wait));
        assert!(q.mark_active(0));
    }

    #[test]
    fn playback_finalized_single_segment_starts_immediately() {
        let mut q = PlaybackQueue::new(2, 1);
        q.enqueue(seg(0, 100));
        q.finalize();
        match q.next_action() {
            PlaybackAction::Start { segment_ids } => assert_eq!(segment_ids, vec![0]),
            other => panic!("{other:?}"),
        }
        assert!(matches!(q.next_action(), PlaybackAction::Wait));
    }

    #[test]
    fn playback_advances_after_active_finishes() {
        let mut q = PlaybackQueue::new(2, 1);
        q.enqueue(seg(0, 100));
        q.enqueue(seg(1, 100));
        q.enqueue(seg(2, 100));
        q.enqueue(seg(3, 100));
        // Start the pair.
        let _ = q.next_action();
        assert!(q.mark_active(0));
        q.active_finished();
        match q.next_action() {
            PlaybackAction::Advance { segment_id } => assert_eq!(segment_id, 1),
            other => panic!("{other:?}"),
        }
        assert!(q.mark_active(1));
        q.active_finished();
        match q.next_action() {
            PlaybackAction::Advance { segment_id } => assert_eq!(segment_id, 2),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn playback_rebuffers_once_at_boundary_then_resumes() {
        let mut q = PlaybackQueue::new(2, 1);
        q.enqueue(seg(0, 100));
        q.enqueue(seg(1, 100));
        let _ = q.next_action();
        assert!(q.mark_active(0));
        assert!(matches!(q.next_action(), PlaybackAction::Wait));
        q.active_finished();
        match q.next_action() {
            PlaybackAction::Rebuffer { .. } => {}
            other => panic!("expected Rebuffer, got {other:?}"),
        }
        assert!(q.is_rebuffering());
        assert!(matches!(q.next_action(), PlaybackAction::Wait));
        q.enqueue(seg(2, 100));
        match q.next_action() {
            PlaybackAction::Resume { segment_id } => assert_eq!(segment_id, 1),
            other => panic!("expected Resume, got {other:?}"),
        }
        assert!(!q.is_rebuffering());
        assert!(matches!(q.next_action(), PlaybackAction::Wait));
        assert!(q.mark_active(1));
    }

    #[test]
    fn playback_finalized_queue_drains_without_rebuffering() {
        let mut q = PlaybackQueue::new(2, 1);
        q.enqueue(seg(0, 100));
        q.enqueue(seg(1, 100));
        let _ = q.next_action();
        assert!(q.mark_active(0));
        q.finalize();
        q.active_finished();
        match q.next_action() {
            PlaybackAction::Advance { segment_id } => assert_eq!(segment_id, 1),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn playback_zero_buffer_underflow_resumes_after_recovery() {
        let mut q = PlaybackQueue::new(1, 0);
        q.enqueue(seg(0, 100));
        let _ = q.next_action();
        assert!(q.mark_active(0));
        q.active_finished();
        match q.next_action() {
            PlaybackAction::Rebuffer { .. } => {}
            other => panic!("expected Rebuffer, got {other:?}"),
        }
        assert!(!q.mark_active(1));

        q.enqueue(seg(1, 100));
        match q.next_action() {
            PlaybackAction::Resume { segment_id } => assert_eq!(segment_id, 1),
            other => panic!("expected Resume, got {other:?}"),
        }
    }

    #[test]
    fn playback_orders_segments_and_rejects_duplicates() {
        let mut q = PlaybackQueue::new(2, 1);
        assert!(q.enqueue(seg(2, 100)));
        assert!(q.enqueue(seg(0, 100)));
        assert!(q.enqueue(seg(1, 100)));
        assert!(!q.enqueue(seg(1, 100)));
        match q.next_action() {
            PlaybackAction::Start { segment_ids } => assert_eq!(segment_ids, vec![0, 1]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn playback_finishes_when_finalized_and_all_played() {
        let mut q = PlaybackQueue::new(2, 1);
        q.enqueue(seg(0, 100));
        q.finalize();
        let _ = q.next_action();
        assert!(q.mark_active(0));
        q.active_finished();
        match q.next_action() {
            PlaybackAction::SpeechFinished => {}
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn lip_sync_smooths_amplitude_and_resets() {
        let mut ls = LipSyncDriver::default();
        let v0 = ls.feed(1.0);
        // After one sample of 1.0 with smoothing 0.3, current moves toward 1.0
        // but is not 1.0 yet.
        assert!(v0 > 0.0 && v0 < 1.0);
        for _ in 0..50 {
            ls.feed(1.0);
        }
        // Geometric smoothing converges toward 1.0; verify it's very close.
        assert!((ls.current() - 1.0).abs() < 1e-4);
        ls.reset();
        assert_eq!(ls.current(), 0.0);
    }

    #[test]
    fn lip_sync_clamps_out_of_range_amplitude() {
        let mut ls = LipSyncDriver::default();
        let v = ls.feed(5.0);
        assert!(v >= 0.0 && v <= 1.0);
        let v = ls.feed(-1.0);
        assert!(v >= 0.0 && v <= 1.0);
    }
}
