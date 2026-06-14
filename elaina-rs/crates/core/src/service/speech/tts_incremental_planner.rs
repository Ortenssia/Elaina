//! Stable-sentence committer, speech planner, and bounded synthesis queue
//! (Slice 7.2).
//!
//! This module is **additive**: it builds on the [`tts_incremental`] contracts
//! and does not touch the legacy complete-WAV path. It is pure state-machine
//! logic with no IO, so every invariant is unit-testable.
//!
//! Invariants enforced by [`SynthesisQueue`] (per the planning record):
//! - At most **one** active inference segment at a time by default.
//! - Multi-segment playback does not begin until at least
//!   `startup_buffer_segments` (default 2) ordered segments are fully
//!   synthesized, then they are delivered together.
//! - A **finalized** speech containing only one segment bypasses the startup
//!   buffer (the finalized-one-segment exception). An unfinished stream must
//!   not push its first segment merely because no second segment is ready.
//! - During playback, the queue targets at least `ahead_buffer_segments`
//!   (default 1) completed segment ahead of the active one and permits at most
//!   `max_extra_in_flight` (default 1) additional segment in inference.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::service::speech::tts_incremental::{
    SegmentId, SpeechId, SynthesisSchedulePolicy, TurnId,
};

// ---------------------------------------------------------------------------
// StableSentenceCommitter.
// ---------------------------------------------------------------------------

/// Conservative stable-sentence committer. It accepts streamed text and emits
/// only complete, validated speakable sentences. It never emits partial or
/// in-progress text; the planner (and the renderer) only ever see finalized
/// speakable segments.
///
/// The first implementation uses complete-sentence boundaries (`.`, `。`, `!`,
/// `?`, `！`, `？`, `…`) plus a configurable maximum pending length. It preserves
/// existing voice-text validation semantics by delegating speakability to the
/// caller (the planner runs the same `is_speakable_text` / `validate_voice_text`
/// the legacy path uses); the committer only decides *boundaries*, not validity.
#[derive(Debug, Clone)]
pub struct StableSentenceCommitter {
    /// Pending text not yet terminated by a sentence boundary.
    pending: String,
    /// Maximum pending length before forcing a flush at the next safe break.
    max_pending_chars: usize,
}

impl Default for StableSentenceCommitter {
    fn default() -> Self {
        Self {
            pending: String::new(),
            // Conservative; matches the Style-Bert 90-char chunk upper bound
            // philosophy but lets the committer flush at real boundaries.
            max_pending_chars: 200,
        }
    }
}

impl StableSentenceCommitter {
    pub fn new(max_pending_chars: usize) -> Self {
        Self {
            pending: String::new(),
            max_pending_chars,
        }
    }

    /// Feed streamed text. Returns zero or more committed complete sentences.
    /// Whitespace is trimmed; empty commits are not emitted.
    pub fn feed(&mut self, chunk: &str) -> Vec<String> {
        self.pending.push_str(chunk);
        let mut committed = Vec::new();
        loop {
            let Some((idx, _len)) = next_sentence_boundary(&self.pending) else {
                break;
            };
            let split_at = idx + boundary_len(&self.pending[idx..]);
            let sentence: String = self.pending.drain(..split_at).collect();
            let trimmed = sentence.trim().to_string();
            if !trimmed.is_empty() {
                committed.push(trimmed);
            }
        }
        // Force-flush at the next safe break if pending exceeds the cap. A
        // safe break is a comma/semicolon/space; we never split mid-word.
        if self.pending.len() > self.max_pending_chars {
            if let Some(forced) = force_flush(&mut self.pending) {
                committed.push(forced);
            }
        }
        committed
    }

    /// Finalize: emit any remaining pending text as a single last segment.
    /// Returns `None` if nothing was pending.
    pub fn finalize(&mut self) -> Option<String> {
        if self.pending.trim().is_empty() {
            self.pending.clear();
            return None;
        }
        let rest = self.pending.trim().to_string();
        self.pending.clear();
        Some(rest)
    }

    /// Peek at pending text without consuming (for diagnostics).
    pub fn pending_preview(&self) -> &str {
        &self.pending
    }
}

fn next_sentence_boundary(s: &str) -> Option<(usize, usize)> {
    // Returns (byte_idx, boundary_char_len) for the first sentence terminator.
    for (idx, ch) in s.char_indices() {
        if is_sentence_terminator(ch) {
            return Some((idx, ch.len_utf8()));
        }
    }
    None
}

fn boundary_len(s: &str) -> usize {
    s.chars().next().map(|c| c.len_utf8()).unwrap_or(0)
}

fn is_sentence_terminator(c: char) -> bool {
    matches!(c, '.' | '。' | '!' | '?' | '！' | '？' | '…')
}

fn force_flush(pending: &mut String) -> Option<String> {
    // Break at the last safe punctuation or whitespace within the cap.
    let safe = ['、', ',', '，', ';', '；', ' ', '\u{3000}'];
    let cut = pending
        .char_indices()
        .take_while(|(i, _)| *i < pending.len().saturating_sub(1))
        .filter(|(_, c)| safe.contains(c))
        .last()
        .map(|(i, c)| i + c.len_utf8());
    let cut = cut.or_else(|| {
        // Fall back to the last ASCII whitespace.
        pending.rfind(|c: char| c.is_whitespace()).map(|i| i + 1)
    });
    match cut {
        Some(at) if at > 0 => {
            let head: String = pending.drain(..at).collect();
            let trimmed = head.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// SpeechPlanner.
// ---------------------------------------------------------------------------

/// Converts committed speakable sentences into ordered speakable segments and
/// tracks per-speech sequence numbers. Each emitted segment is a candidate for
/// synthesis; the queue decides when to start inference.
#[derive(Debug, Clone, Default)]
pub struct SpeechPlanner {
    /// Per-speech next segment id and sequence.
    speech_state: std::collections::HashMap<SpeechId, (SegmentId, u64)>,
}

/// A planned speakable segment, prior to synthesis. The synthesizer fills in
/// `audio_resource` and `duration_ms` and the queue promotes it to a
/// [`SpeechSegment`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSegment {
    pub turn_id: TurnId,
    pub speech_id: SpeechId,
    pub segment_id: SegmentId,
    pub sequence: u64,
    pub text: String,
}

impl SpeechPlanner {
    /// Plan committed sentences for a speech into ordered segments.
    pub fn plan(
        &mut self,
        turn_id: TurnId,
        speech_id: SpeechId,
        sentences: Vec<String>,
    ) -> Vec<PlannedSegment> {
        let entry = self.speech_state.entry(speech_id.clone()).or_insert((0, 0));
        let mut out = Vec::with_capacity(sentences.len());
        for text in sentences {
            let (seg, seq) = *entry;
            entry.0 = seg + 1;
            entry.1 = seq + 1;
            out.push(PlannedSegment {
                turn_id: turn_id.clone(),
                speech_id: speech_id.clone(),
                segment_id: seg,
                sequence: seq,
                text,
            });
        }
        out
    }

    /// Drop state for a finalized speech.
    pub fn retire(&mut self, speech_id: &SpeechId) {
        self.speech_state.remove(speech_id);
    }
}

// ---------------------------------------------------------------------------
// SynthesisQueue — the bounded, invariant-enforcing queue.
// ---------------------------------------------------------------------------

/// State of a planned segment inside the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SegmentState {
    /// Waiting for an inference slot.
    Pending,
    /// Currently being synthesized.
    Inference,
    /// Synthesis completed; ready for playback.
    Completed,
    /// Delivered to the playback owner, but not yet playing.
    Delivered,
    /// Currently playing.
    Playing,
    /// Finished playing.
    Played,
    /// Failed.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedSegment {
    pub planned: PlannedSegmentLite,
    pub state: SegmentState,
    /// Filled in when state reaches Completed.
    pub audio_resource: Option<String>,
    pub duration_ms: u32,
}

/// A lighter copy of [`PlannedSegment`] stored in the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedSegmentLite {
    pub turn_id: TurnId,
    pub speech_id: SpeechId,
    pub segment_id: SegmentId,
    pub sequence: u64,
    pub text: String,
    /// True once the owning speech is finalized (no more segments will arrive).
    pub speech_finalized: bool,
}

impl From<&PlannedSegment> for PlannedSegmentLite {
    fn from(p: &PlannedSegment) -> Self {
        Self {
            turn_id: p.turn_id.clone(),
            speech_id: p.speech_id.clone(),
            segment_id: p.segment_id,
            sequence: p.sequence,
            text: p.text.clone(),
            speech_finalized: false,
        }
    }
}

/// What the queue wants the host to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueAction {
    /// Start synthesizing this segment now (it has the single active slot).
    StartInference { segment_id: SegmentId },
    /// Do nothing; wait for the active inference to complete.
    WaitForInference,
    /// Mark the speech finalized and deliver the startup buffer to playback.
    /// `segment_ids` is the ordered pair/batch to deliver together.
    DeliverForPlayback { segment_ids: Vec<SegmentId> },
    /// Deliver a single finalized one-segment speech (the exception).
    DeliverSingleFinalized { segment_id: SegmentId },
    /// The speech has no remaining work; the host may retire it.
    SpeechComplete,
}

/// The bounded synthesis queue. Enforces the planning record's startup buffer,
/// ahead buffer, and in-flight invariants. Pure state machine; no IO.
#[derive(Debug, Clone)]
pub struct SynthesisQueue {
    policy: SynthesisSchedulePolicy,
    /// Segments in arrival order for one speech at a time. The queue is
    /// per-speech in this slice (the runtime owns one queue per active
    /// speech). Multi-speech multiplexing is the runtime's job.
    segments: VecDeque<QueuedSegment>,
    /// Whether the speech has been finalized (no more segments will arrive).
    speech_finalized: bool,
    /// Whether playback has begun for this speech.
    playback_started: bool,
    /// The segment id currently playing, if any.
    playing_segment: Option<SegmentId>,
    /// The number of segments currently in inference.
    in_flight: u32,
}

impl SynthesisQueue {
    pub fn new(policy: SynthesisSchedulePolicy) -> Self {
        Self {
            policy,
            segments: VecDeque::new(),
            speech_finalized: false,
            playback_started: false,
            playing_segment: None,
            in_flight: 0,
        }
    }

    /// Mark the speech finalized: no more segments will be enqueued.
    pub fn finalize_speech(&mut self) {
        self.speech_finalized = true;
        for segment in &mut self.segments {
            segment.planned.speech_finalized = true;
        }
    }

    /// Enqueue a planned segment. The host calls this for each segment the
    /// planner emits.
    pub fn enqueue(&mut self, planned: PlannedSegmentLite) {
        self.segments.push_back(QueuedSegment {
            planned,
            state: SegmentState::Pending,
            audio_resource: None,
            duration_ms: 0,
        });
    }

    /// Report that a segment's inference completed.
    pub fn complete_inference(
        &mut self,
        segment_id: SegmentId,
        audio_resource: String,
        duration_ms: u32,
    ) {
        if let Some(seg) = self
            .segments
            .iter_mut()
            .find(|s| s.planned.segment_id == segment_id)
        {
            if matches!(seg.state, SegmentState::Inference) {
                seg.state = SegmentState::Completed;
                seg.audio_resource = Some(audio_resource);
                seg.duration_ms = duration_ms;
                self.in_flight = self.in_flight.saturating_sub(1);
            }
        }
    }

    /// Report that a segment failed inference.
    pub fn fail_inference(&mut self, segment_id: SegmentId) {
        if let Some(seg) = self
            .segments
            .iter_mut()
            .find(|s| s.planned.segment_id == segment_id)
        {
            if matches!(seg.state, SegmentState::Inference) {
                seg.state = SegmentState::Failed;
                self.in_flight = self.in_flight.saturating_sub(1);
            }
        }
    }

    /// Report that a delivered segment has started playing.
    pub fn mark_playing(&mut self, segment_id: SegmentId) {
        self.playback_started = true;
        self.playing_segment = Some(segment_id);
        if let Some(seg) = self
            .segments
            .iter_mut()
            .find(|s| s.planned.segment_id == segment_id)
        {
            seg.state = SegmentState::Playing;
        }
    }

    /// Report that the playing segment finished; advance playback.
    pub fn advance_playback(&mut self) {
        if let Some(segment_id) = self.playing_segment.take() {
            if let Some(segment) = self
                .segments
                .iter_mut()
                .find(|segment| segment.planned.segment_id == segment_id)
            {
                segment.state = SegmentState::Played;
            }
        }
    }

    /// Decide the next action. The host loops on this until it returns
    /// `WaitForInference` or `SpeechComplete`.
    pub fn next_action(&mut self) -> QueueAction {
        // 1. Playback delivery takes priority over starting new inference:
        //    once the startup buffer is full, deliver it rather than spinning
        //    up more inference.
        if !self.playback_started {
            let required = self.policy.startup_buffer_segments;
            let completed = self.consecutive_completed_ids();
            if self.speech_finalized && self.total_segments() == 1 && completed.len() == 1 {
                let id = completed[0];
                self.mark_delivered(&[id]);
                return QueueAction::DeliverSingleFinalized { segment_id: id };
            }
            if (completed.len() as u32) >= required {
                let ids = completed
                    .into_iter()
                    .take(required as usize)
                    .collect::<Vec<_>>();
                self.mark_delivered(&ids);
                return QueueAction::DeliverForPlayback { segment_ids: ids };
            }
        } else if let Some(next) = self.next_completed_in_order() {
            let id = next.planned.segment_id;
            self.mark_delivered(&[id]);
            return QueueAction::DeliverForPlayback {
                segment_ids: vec![id],
            };
        }

        // 2. Start bounded inference only while the ready/in-flight buffer is
        //    below the configured target.
        let inference_limit = self.policy.max_extra_in_flight.max(1);
        let target_ready = if self.playback_started {
            self.policy
                .ahead_buffer_segments
                .saturating_add(self.policy.max_extra_in_flight)
                .max(1)
        } else {
            self.policy.startup_buffer_segments.max(1)
        };
        let ready_or_in_flight = self
            .ready_ahead_of_playback()
            .saturating_add(self.in_flight);
        if self.in_flight < inference_limit && ready_or_in_flight < target_ready {
            if let Some(idx) = self.next_pending_index() {
                self.segments[idx].state = SegmentState::Inference;
                self.in_flight += 1;
                return QueueAction::StartInference {
                    segment_id: self.segments[idx].planned.segment_id,
                };
            }
        }

        // 3. If finalized, nothing pending/inference/playing, no completed
        //    unplayed: speech is complete.
        if self.speech_finalized
            && self.in_flight == 0
            && self.playing_segment.is_none()
            && !self.segments.iter().any(|s| {
                matches!(
                    s.state,
                    SegmentState::Pending
                        | SegmentState::Inference
                        | SegmentState::Completed
                        | SegmentState::Delivered
                        | SegmentState::Playing
                )
            })
        {
            return QueueAction::SpeechComplete;
        }

        QueueAction::WaitForInference
    }

    fn next_pending_index(&self) -> Option<usize> {
        self.segments
            .iter()
            .position(|s| matches!(s.state, SegmentState::Pending))
    }

    fn consecutive_completed_ids(&self) -> Vec<SegmentId> {
        let mut completed = Vec::new();
        for segment in &self.segments {
            match segment.state {
                SegmentState::Completed => completed.push(segment.planned.segment_id),
                SegmentState::Delivered | SegmentState::Playing | SegmentState::Played => continue,
                SegmentState::Pending | SegmentState::Inference | SegmentState::Failed => break,
            }
        }
        completed
    }

    fn next_completed_in_order(&self) -> Option<&QueuedSegment> {
        for segment in &self.segments {
            match segment.state {
                SegmentState::Delivered | SegmentState::Playing | SegmentState::Played => continue,
                SegmentState::Completed => return Some(segment),
                SegmentState::Pending | SegmentState::Inference | SegmentState::Failed => {
                    return None;
                }
            }
        }
        None
    }

    fn mark_delivered(&mut self, segment_ids: &[SegmentId]) {
        for segment in &mut self.segments {
            if segment_ids.contains(&segment.planned.segment_id)
                && matches!(segment.state, SegmentState::Completed)
            {
                segment.state = SegmentState::Delivered;
            }
        }
    }

    fn ready_ahead_of_playback(&self) -> u32 {
        let playing = self.playing_segment;
        self.segments
            .iter()
            .filter(|segment| {
                matches!(
                    segment.state,
                    SegmentState::Completed | SegmentState::Delivered
                ) && playing
                    .map(|playing_id| segment.planned.segment_id > playing_id)
                    .unwrap_or(true)
            })
            .count() as u32
    }

    pub fn buffered_segments(&self) -> u32 {
        self.ready_ahead_of_playback()
    }

    pub fn is_playing(&self) -> bool {
        self.playing_segment.is_some()
    }

    fn total_segments(&self) -> usize {
        self.segments.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lite(seg: SegmentId, speech_id: &str, finalized: bool) -> PlannedSegmentLite {
        PlannedSegmentLite {
            turn_id: "t".into(),
            speech_id: speech_id.into(),
            segment_id: seg,
            sequence: seg as u64,
            text: format!("seg {seg}"),
            speech_finalized: finalized,
        }
    }

    // ---- StableSentenceCommitter ----

    #[test]
    fn committer_emits_on_sentence_boundary() {
        let mut c = StableSentenceCommitter::default();
        let out = c.feed("Hello world. ");
        assert_eq!(out, vec!["Hello world.".to_string()]);
        let out2 = c.feed("Another one!");
        assert_eq!(out2, vec!["Another one!".to_string()]);
    }

    #[test]
    fn committer_does_not_emit_partial_until_boundary() {
        let mut c = StableSentenceCommitter::default();
        let out = c.feed("Hello");
        assert!(out.is_empty());
        let out2 = c.feed(" world");
        assert!(out2.is_empty());
        let out3 = c.feed(".");
        assert_eq!(out3, vec!["Hello world.".to_string()]);
    }

    #[test]
    fn committer_force_flushes_when_pending_exceeds_cap() {
        let mut c = StableSentenceCommitter::new(10);
        // No boundary, but exceeds cap; force-flush at the comma.
        let out = c.feed("abc, defghijklmnopqrst");
        assert!(!out.is_empty());
        // The remainder is still pending and not emitted until finalize or
        // another boundary.
        let rest = c.finalize();
        assert!(rest.is_some());
    }

    #[test]
    fn committer_finalize_emits_remaining() {
        let mut c = StableSentenceCommitter::default();
        c.feed("No boundary here");
        let rest = c.finalize();
        assert_eq!(rest.as_deref(), Some("No boundary here"));
        // Second finalize returns None.
        assert!(c.finalize().is_none());
    }

    #[test]
    fn committer_handles_cjk_terminators() {
        let mut c = StableSentenceCommitter::default();
        let out = c.feed("こんにちは。世界！");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], "こんにちは。");
        assert_eq!(out[1], "世界！");
    }

    // ---- SpeechPlanner ----

    #[test]
    fn planner_assigns_ordered_segment_ids() {
        let mut p = SpeechPlanner::default();
        let planned = p.plan(
            "t1".into(),
            "s1".into(),
            vec!["One.".into(), "Two.".into(), "Three.".into()],
        );
        let ids: Vec<SegmentId> = planned.iter().map(|s| s.segment_id).collect();
        let seqs: Vec<u64> = planned.iter().map(|s| s.sequence).collect();
        assert_eq!(ids, vec![0, 1, 2]);
        // Sequences start at 0 alongside segment ids and increase monotonically.
        assert_eq!(seqs, vec![0, 1, 2]);
    }

    // ---- SynthesisQueue invariants ----

    #[test]
    fn queue_starts_single_inference_for_pending_segment() {
        let mut q = SynthesisQueue::new(SynthesisSchedulePolicy::default());
        q.enqueue(lite(0, "s", false));
        let action = q.next_action();
        assert!(matches!(
            action,
            QueueAction::StartInference { segment_id: 0 }
        ));
        // With one inference active, the next action does not start another.
        let action2 = q.next_action();
        assert!(matches!(action2, QueueAction::WaitForInference));
    }

    #[test]
    fn queue_enforces_two_segment_startup_buffer() {
        let mut q = SynthesisQueue::new(SynthesisSchedulePolicy::default());
        // Three segments, not yet finalized.
        for id in 0..3 {
            q.enqueue(lite(id, "s", false));
        }
        // Start + complete segment 0.
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 0 }
        ));
        q.complete_inference(0, "a0".into(), 100);
        // Only one completed: not enough for the 2-segment startup buffer.
        let action = q.next_action();
        assert!(matches!(
            action,
            QueueAction::StartInference { segment_id: 1 }
        ));
        // Start + complete segment 1.
        q.complete_inference(1, "a1".into(), 100);
        // Now two completed: deliver the startup pair together.
        let action = q.next_action();
        match action {
            QueueAction::DeliverForPlayback { segment_ids } => {
                assert_eq!(segment_ids, vec![0, 1]);
            }
            other => panic!("expected DeliverForPlayback, got {other:?}"),
        }
    }

    #[test]
    fn queue_delivers_startup_pair_only_once() {
        let mut q = SynthesisQueue::new(SynthesisSchedulePolicy::default());
        q.enqueue(lite(0, "s", false));
        q.enqueue(lite(1, "s", false));
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 0 }
        ));
        q.complete_inference(0, "a0".into(), 100);
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 1 }
        ));
        q.complete_inference(1, "a1".into(), 100);
        assert!(matches!(
            q.next_action(),
            QueueAction::DeliverForPlayback { .. }
        ));
        assert!(matches!(q.next_action(), QueueAction::WaitForInference));
    }

    #[test]
    fn queue_uses_ahead_buffer_to_schedule_next_inference() {
        let mut q = SynthesisQueue::new(SynthesisSchedulePolicy::default());
        for id in 0..4 {
            q.enqueue(lite(id, "s", false));
        }
        for id in 0..2 {
            assert!(matches!(
                q.next_action(),
                QueueAction::StartInference { segment_id } if segment_id == id
            ));
            q.complete_inference(id, format!("a{id}"), 100);
        }
        assert!(matches!(
            q.next_action(),
            QueueAction::DeliverForPlayback { ref segment_ids } if segment_ids == &vec![0, 1]
        ));
        q.mark_playing(0);
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 2 }
        ));
        q.complete_inference(2, "a2".into(), 100);
        assert!(matches!(
            q.next_action(),
            QueueAction::DeliverForPlayback { ref segment_ids } if segment_ids == &vec![2]
        ));
        assert!(matches!(q.next_action(), QueueAction::WaitForInference));
        q.advance_playback();
        q.mark_playing(1);
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 3 }
        ));
    }

    #[test]
    fn queue_finalized_one_segment_bypasses_startup_buffer() {
        let mut q = SynthesisQueue::new(SynthesisSchedulePolicy::default());
        q.enqueue(lite(0, "s", false));
        q.finalize_speech();
        // Start + complete the single segment.
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 0 }
        ));
        q.complete_inference(0, "a0".into(), 100);
        // Finalized + single segment: deliver immediately via the exception.
        let action = q.next_action();
        assert!(matches!(
            action,
            QueueAction::DeliverSingleFinalized { segment_id: 0 }
        ));
    }

    #[test]
    fn queue_unfinished_stream_does_not_deliver_single_early() {
        let mut q = SynthesisQueue::new(SynthesisSchedulePolicy::default());
        q.enqueue(lite(0, "s", false));
        // NOT finalized.
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 0 }
        ));
        q.complete_inference(0, "a0".into(), 100);
        // Unfinished stream with one completed segment must NOT deliver; it
        // must wait for the second segment per the startup invariant.
        let action = q.next_action();
        assert!(
            matches!(action, QueueAction::WaitForInference)
                || matches!(action, QueueAction::StartInference { .. })
        );
    }

    #[test]
    fn queue_completes_when_finalized_and_everything_played() {
        let mut q = SynthesisQueue::new(SynthesisSchedulePolicy::default());
        q.enqueue(lite(0, "s", false));
        q.finalize_speech();
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 0 }
        ));
        q.complete_inference(0, "a0".into(), 100);
        assert!(matches!(
            q.next_action(),
            QueueAction::DeliverSingleFinalized { segment_id: 0 }
        ));
        q.mark_playing(0);
        q.advance_playback();
        let action = q.next_action();
        assert!(matches!(action, QueueAction::SpeechComplete));
    }

    #[test]
    fn queue_fail_inference_marks_segment_failed() {
        let mut q = SynthesisQueue::new(SynthesisSchedulePolicy::default());
        q.enqueue(lite(0, "s", false));
        assert!(matches!(
            q.next_action(),
            QueueAction::StartInference { segment_id: 0 }
        ));
        q.fail_inference(0);
        let failed = q
            .segments
            .iter()
            .any(|s| matches!(s.state, SegmentState::Failed));
        assert!(failed);
        assert_eq!(q.in_flight, 0);
    }
}
