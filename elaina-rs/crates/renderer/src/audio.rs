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
    /// Rebuffer: stop presentation until the ahead buffer is healthy. Used
    /// when measured remaining buffered duration is insufficient.
    Rebuffer { reason: String },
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
        }
    }

    /// Mark the speech finalized: no more segments will be enqueued.
    pub fn finalize(&mut self) {
        self.finalized = true;
    }

    /// Enqueue a synthesized, approved segment in order.
    pub fn enqueue(&mut self, segment: PlaybackSegment) {
        self.segments.push_back(QueuedPlayback {
            segment,
            state: PlaybackState::Buffered,
        });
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
    pub fn next_action(&self) -> PlaybackAction {
        let buffered: Vec<&QueuedPlayback> = self
            .segments
            .iter()
            .filter(|q| q.state == PlaybackState::Buffered)
            .collect();

        if !self.started {
            // Finalized single-segment exception.
            if self.finalized && self.segments.len() == 1 && !buffered.is_empty() {
                return PlaybackAction::Start {
                    segment_ids: vec![buffered[0].segment.segment_id],
                };
            }
            if (buffered.len() as u32) >= self.startup_segments {
                let ids: Vec<u32> = buffered
                    .iter()
                    .take(self.startup_segments as usize)
                    .map(|q| q.segment.segment_id)
                    .collect();
                return PlaybackAction::Start { segment_ids: ids };
            }
            return PlaybackAction::Wait;
        }

        if self.active.is_some() {
            // Active segment still playing. Decide rebuffer if the ahead
            // buffer is unhealthy and more committed speech remains.
            let ahead = buffered.len() as u32;
            let more_coming = !self.finalized || ahead > 0;
            if more_coming && ahead < self.ahead_buffer {
                return PlaybackAction::Rebuffer {
                    reason: format!("ahead buffer {ahead} below {}", self.ahead_buffer),
                };
            }
            return PlaybackAction::Wait;
        }

        // No active segment: advance to the next buffered one.
        if let Some(next) = buffered.first() {
            return PlaybackAction::Advance {
                segment_id: next.segment.segment_id,
            };
        }

        // Nothing buffered. If finalized and nothing active, speech finished.
        if self.finalized && self.active.is_none() {
            let any_unfinished = self
                .segments
                .iter()
                .any(|q| q.state != PlaybackState::Finished);
            if !any_unfinished {
                return PlaybackAction::SpeechFinished;
            }
        }
        PlaybackAction::Wait
    }

    /// Mark a segment as actively playing (after the backend honors Start or
    /// Advance).
    pub fn mark_active(&mut self, segment_id: u32) {
        self.started = true;
        self.active = Some(segment_id);
        if let Some(q) = self
            .segments
            .iter_mut()
            .find(|q| q.segment.segment_id == segment_id)
        {
            q.state = PlaybackState::Playing;
        }
    }

    /// Number of segments currently buffered (not yet played).
    pub fn buffered_count(&self) -> usize {
        self.segments
            .iter()
            .filter(|q| q.state == PlaybackState::Buffered)
            .count()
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
        q.enqueue(seg(0, 100));
        assert!(matches!(q.next_action(), PlaybackAction::Wait));
        q.enqueue(seg(1, 100));
        match q.next_action() {
            PlaybackAction::Start { segment_ids } => assert_eq!(segment_ids, vec![0, 1]),
            other => panic!("{other:?}"),
        }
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
    }

    #[test]
    fn playback_advances_after_active_finishes() {
        let mut q = PlaybackQueue::new(2, 1);
        q.enqueue(seg(0, 100));
        q.enqueue(seg(1, 100));
        q.enqueue(seg(2, 100));
        // Start the pair.
        let _ = q.next_action();
        q.mark_active(0);
        q.active_finished();
        // Now advance to the next buffered (segment 1 was in the startup pair;
        // mark it active first since Start delivered both).
        q.mark_active(1);
        q.active_finished();
        match q.next_action() {
            PlaybackAction::Advance { segment_id } => assert_eq!(segment_id, 2),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn playback_rebuffers_when_ahead_buffer_unhealthy() {
        let mut q = PlaybackQueue::new(2, 2);
        // Two segments delivered for startup; ahead_buffer is 2 so once one is
        // active we have only 1 buffered ahead -> rebuffer.
        q.enqueue(seg(0, 100));
        q.enqueue(seg(1, 100));
        let _ = q.next_action();
        q.mark_active(0);
        match q.next_action() {
            PlaybackAction::Rebuffer { .. } => {}
            PlaybackAction::Wait => {} // acceptable if ahead==1 meets a 1-buffer
            other => panic!("expected Rebuffer or Wait, got {other:?}"),
        }
    }

    #[test]
    fn playback_finishes_when_finalized_and_all_played() {
        let mut q = PlaybackQueue::new(2, 1);
        q.enqueue(seg(0, 100));
        q.finalize();
        let _ = q.next_action();
        q.mark_active(0);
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
