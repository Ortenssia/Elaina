//! Generalized Audio Surface Lease (`companion | theater`) and Multi-Speaker
//! Beat `N+1` Voice Prefetch Queue with epoch cancellation on skip/rewind.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use crate::domain::stage::{StageBeat, StageSurface, VoiceBinding};

/// Coordinates exclusive foreground audio ownership between Surface A (Companion)
/// and Surface B (Theater) so both never talk over each other.
#[derive(Debug, Clone, Default)]
pub struct AudioSurfaceLease {
    state: Arc<Mutex<LeaseState>>,
}

#[derive(Debug, Default)]
struct LeaseState {
    active: Option<(StageSurface, u64)>,
    next_token: u64,
}

impl AudioSurfaceLease {
    pub fn new() -> Self {
        Self::default()
    }

    /// Acquire foreground playback for `surface`, superseding any previous owner.
    pub fn acquire(&self, surface: StageSurface) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.next_token = state.next_token.saturating_add(1);
        let token = state.next_token;
        state.active = Some((surface, token));
        token
    }

    /// Check whether `(surface, token)` still holds the active audio lease.
    pub fn is_active(&self, surface: StageSurface, token: u64) -> bool {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.active == Some((surface, token))
    }

    pub fn active_surface(&self) -> Option<StageSurface> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.active.map(|(surface, _)| surface)
    }

    /// Release the lease only if the caller still owns the active token.
    pub fn release(&self, surface: StageSurface, token: u64) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.active == Some((surface, token)) {
            state.active = None;
            true
        } else {
            false
        }
    }

    /// Force-release the active lease if it currently belongs to `surface`,
    /// regardless of token. Used by host lifecycle paths (low-memory sleep,
    /// Theater close, main window destroy) to clear orphaned leases when the
    /// owning WebView disappears before sending an async release IPC.
    pub fn force_release_surface(&self, surface: StageSurface) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(state.active, Some((active_surface, _)) if active_surface == surface) {
            state.active = None;
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeatVoiceSlotState {
    Pending,
    Synthesizing,
    Ready { wav_path: String },
    Silent,
    Failed { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrefetchSpeechJob {
    pub epoch: u64,
    pub sequence: u64,
    pub speaker_id: String,
    pub speech_text: String,
    pub speech_language: String,
    pub emotion: String,
    pub voice_binding: Option<VoiceBinding>,
}

struct QueuedBeat {
    beat: StageBeat,
    state: BeatVoiceSlotState,
}

/// Multi-speaker lookahead voice prefetch planner.
///
/// While beat `N` is playing or displayed, `next_prefetch_jobs(current_seq)` returns
/// up to `lookahead` upcoming audible beats (`N..=N+lookahead`) to synthesize in
/// advance, each resolved to its speaker's `VoiceBinding`. Calling `invalidate_epoch()`
/// (on user skip, interrupt, or branch rewind) bumps the epoch so stale completions
/// are discarded cleanly.
pub struct BeatVoicePrefetchQueue {
    epoch: u64,
    lookahead: usize,
    speaker_voices: HashMap<String, VoiceBinding>,
    default_voice: Option<VoiceBinding>,
    beats: BTreeMap<u64, QueuedBeat>,
}

impl BeatVoicePrefetchQueue {
    pub fn new(lookahead: usize) -> Self {
        Self {
            epoch: 1,
            lookahead: lookahead.clamp(1, 4),
            speaker_voices: HashMap::new(),
            default_voice: None,
            beats: BTreeMap::new(),
        }
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn bind_speaker_voice(&mut self, speaker_id: impl Into<String>, voice: VoiceBinding) {
        self.speaker_voices.insert(speaker_id.into(), voice);
    }

    pub fn set_default_voice(&mut self, voice: Option<VoiceBinding>) {
        self.default_voice = voice;
    }

    pub fn enqueue(&mut self, beat: StageBeat) {
        let state = if beat.has_audible_speech() {
            BeatVoiceSlotState::Pending
        } else {
            BeatVoiceSlotState::Silent
        };
        self.beats.insert(beat.sequence, QueuedBeat { beat, state });
    }

    /// Claim up to `lookahead` pending audible beats starting from `playing_sequence`.
    pub fn claim_prefetch_jobs(&mut self, playing_sequence: u64) -> Vec<PrefetchSpeechJob> {
        let max_seq = playing_sequence.saturating_add(self.lookahead as u64);
        let mut jobs = Vec::new();
        for (&seq, entry) in self.beats.range_mut(playing_sequence..=max_seq) {
            if entry.state != BeatVoiceSlotState::Pending {
                continue;
            }
            entry.state = BeatVoiceSlotState::Synthesizing;
            let voice_binding = self
                .speaker_voices
                .get(&entry.beat.speaker_id)
                .cloned()
                .or_else(|| self.default_voice.clone());
            jobs.push(PrefetchSpeechJob {
                epoch: self.epoch,
                sequence: seq,
                speaker_id: entry.beat.speaker_id.clone(),
                speech_text: entry.beat.speech_text.clone(),
                speech_language: entry.beat.speech_language.clone(),
                emotion: entry.beat.emotion.clone(),
                voice_binding,
            });
        }
        jobs
    }

    /// Commit a completed synthesis result; returns `false` if stale (epoch mismatch).
    pub fn mark_ready(&mut self, epoch: u64, sequence: u64, wav_path: String) -> bool {
        if epoch != self.epoch {
            return false;
        }
        if let Some(entry) = self.beats.get_mut(&sequence) {
            entry.state = BeatVoiceSlotState::Ready { wav_path };
            return true;
        }
        false
    }

    pub fn mark_failed(&mut self, epoch: u64, sequence: u64, reason: String) -> bool {
        if epoch != self.epoch {
            return false;
        }
        if let Some(entry) = self.beats.get_mut(&sequence) {
            entry.state = BeatVoiceSlotState::Failed { reason };
            return true;
        }
        false
    }

    pub fn slot_state(&self, sequence: u64) -> Option<&BeatVoiceSlotState> {
        self.beats.get(&sequence).map(|entry| &entry.state)
    }

    /// Clear pending beats and bump epoch (e.g. user clicked skip, switched branch, or interrupted).
    pub fn invalidate_epoch(&mut self) -> u64 {
        self.epoch = self.epoch.saturating_add(1);
        self.beats.clear();
        self.epoch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::{PresenceLevel, STAGE_BEAT_SCHEMA_ID};

    fn beat(seq: u64, speaker: &str, speech: &str) -> StageBeat {
        StageBeat {
            schema_id: STAGE_BEAT_SCHEMA_ID.into(),
            sequence: seq,
            surface: StageSurface::Theater,
            speaker_id: speaker.into(),
            display_text: format!("line {seq}"),
            speech_text: speech.into(),
            speech_language: "ja".into(),
            emotion: "calm".into(),
            motion: "none".into(),
            posture: None,
            pause_after_ms: 200,
            presence_level: PresenceLevel::L3Dialogue,
            camera: None,
            scene_directive: None,
            final_beat: false,
        }
    }

    #[test]
    fn audio_surface_lease_is_mutually_exclusive() {
        let lease = AudioSurfaceLease::new();
        let comp = lease.acquire(StageSurface::Companion);
        assert!(lease.is_active(StageSurface::Companion, comp));

        let theater = lease.acquire(StageSurface::Theater);
        assert!(!lease.is_active(StageSurface::Companion, comp));
        assert!(lease.is_active(StageSurface::Theater, theater));
        assert_eq!(lease.active_surface(), Some(StageSurface::Theater));

        assert!(!lease.release(StageSurface::Companion, comp));
        assert!(lease.release(StageSurface::Theater, theater));
        assert_eq!(lease.active_surface(), None);
    }

    #[test]
    fn force_release_surface_clears_orphaned_theater_lease_without_token() {
        let lease = AudioSurfaceLease::new();
        let theater_token = lease.acquire(StageSurface::Theater);
        assert_eq!(lease.active_surface(), Some(StageSurface::Theater));
        assert!(lease.is_active(StageSurface::Theater, theater_token));

        // Force-releasing a non-matching surface must leave the active owner untouched.
        assert!(!lease.force_release_surface(StageSurface::Companion));
        assert_eq!(lease.active_surface(), Some(StageSurface::Theater));

        // Force-releasing Theater clears the orphaned lease without needing theater_token,
        // restoring Companion TTS eligibility.
        assert!(lease.force_release_surface(StageSurface::Theater));
        assert_eq!(lease.active_surface(), None);
        assert!(!lease.is_active(StageSurface::Theater, theater_token));
        assert!(!lease.force_release_surface(StageSurface::Theater));

        // Companion can immediately acquire the lease again, and a Theater force-release
        // will not evict Companion.
        let companion_token = lease.acquire(StageSurface::Companion);
        assert!(lease.is_active(StageSurface::Companion, companion_token));
        assert!(!lease.force_release_surface(StageSurface::Theater));
        assert_eq!(lease.active_surface(), Some(StageSurface::Companion));
    }

    #[test]
    fn prefetches_multi_speaker_lookahead_and_discards_stale_epoch_completions() {
        let mut queue = BeatVoicePrefetchQueue::new(1);
        queue.bind_speaker_voice(
            "elaina",
            VoiceBinding {
                provider: Some("style-bert-vits2-jpextra".into()),
                model: "Elaina".into(),
                language: "ja".into(),
                speaker: None,
                style: None,
                ref_audio_path: None,
            },
        );
        queue.bind_speaker_voice(
            "saya",
            VoiceBinding {
                provider: Some("style-bert-vits2-jpextra".into()),
                model: "Saya".into(),
                language: "ja".into(),
                speaker: None,
                style: None,
                ref_audio_path: None,
            },
        );

        queue.enqueue(beat(1, "narrator", ""));
        queue.enqueue(beat(2, "elaina", "雨ね。"));
        queue.enqueue(beat(3, "saya", "本当だ！"));
        queue.enqueue(beat(4, "elaina", "中に入りましょう。"));

        assert_eq!(queue.slot_state(1), Some(&BeatVoiceSlotState::Silent));

        let jobs = queue.claim_prefetch_jobs(2);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].sequence, 2);
        assert_eq!(jobs[0].voice_binding.as_ref().unwrap().model, "Elaina");
        assert_eq!(jobs[1].sequence, 3);
        assert_eq!(jobs[1].voice_binding.as_ref().unwrap().model, "Saya");

        let old_epoch = jobs[0].epoch;
        queue.invalidate_epoch();
        assert!(!queue.mark_ready(old_epoch, 2, "stale.wav".into()));
    }
}
