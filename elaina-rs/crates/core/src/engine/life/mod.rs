// Lumos Simulation Engine — gives Elaina an evolving internal state.
//
// Architecture:
//   LumosEngine owns LifeState (needs, emotion, energy, time_context).
//   Each tick: update time → decay emotion → grow needs → update energy.
//   External events (dialogue, tasks, observations) perturb the state.
//   Persistence is delegated to infra::life_persistence.

use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};

use crate::domain::life::emotion::{standard_emotion_events, EmotionEvent, EmotionEventKind};
use crate::domain::life::intent::{LifeIntent, LifeIntentStatus};
use crate::domain::life::internal_monologue::{MonologueEntry, MonologueKind, MonologueStateRef};
use crate::domain::life::interruption::{
    evaluate_interruption, InterruptionImpact, InterruptionPolicyContext, InterruptionPolicyMode,
    InterruptionRequest,
};
use crate::domain::life::needs::{
    standard_need_satisfactions, DominantNeed, NeedSatisfaction, NeedSatisfactionKind,
};
use crate::domain::life::relationship::RelationshipMilestone;
use crate::domain::life::rules::{
    dialogue_style_for_state, effect_label_for_emotion_event, expression_id_for_mood,
    monologue_for_emotion_event, need_value, rhythm_weighted_dominant_need,
};
use crate::domain::life::state::{
    InterruptionCue, LifeConfig, LifeEventRecord, LifeState, OfflineTravelBridge,
    OfflineTravelScene, RecentInterruption,
};
use crate::domain::life::time_awareness::TimePhase;
use crate::infra::life_persistence;

/// The Lumos Engine: owns LifeState and processes ticks and events.
pub struct LumosEngine {
    pub state: LifeState,
    pub config: LifeConfig,
    pub state_path: PathBuf,
    pub persistence_status: life_persistence::LifePersistenceStatus,
    emotion_events: Vec<EmotionEvent>,
    need_satisfactions: Vec<NeedSatisfaction>,
    expired_intents: Vec<LifeIntent>,
}

impl LumosEngine {
    /// Create a new LumosEngine, restoring state from disk if available.
    pub fn new(world_dir: &Path, config: LifeConfig) -> Self {
        Self::new_at(world_dir, config, Utc::now())
    }

    fn new_at(world_dir: &Path, config: LifeConfig, now: DateTime<Utc>) -> Self {
        let life_dir = world_dir.join("Life");
        let state_path = life_dir.join("life_state.json");
        let loaded = life_persistence::load_life_state(&state_path);
        let had_saved_state = loaded.state.is_some();
        let mut state = loaded.state.unwrap_or_default();
        let idle = state.last_interaction_at.map(|last| (now - last).num_minutes().max(0));
        state.time_context = config.clock.context(now, idle);
        state.internal_monologue.enforce_capacity();
        state.relationship.normalize_after_load();
        state.intents.enforce_capacity();
        if state.accounted_dialogue_turns.len() > 128 {
            let overflow = state.accounted_dialogue_turns.len() - 128;
            state.accounted_dialogue_turns.drain(..overflow);
        }
        state.narrative.enforce_capacity();
        let recovered_tasks = state.lumos_task_queue.recover_stale_running();
        let emotion_events = standard_emotion_events();
        let need_satisfactions = standard_need_satisfactions();

        let mut engine = Self {
            state,
            config,
            state_path,
            persistence_status: loaded.status,
            emotion_events,
            need_satisfactions,
            expired_intents: Vec::new(),
        };
        let resumed_from_gap = had_saved_state && engine.reconcile_unobserved_time(now);
        if recovered_tasks > 0 || resumed_from_gap {
            if let Err(error) = engine.persist_state() {
                tracing::warn!("Failed to persist restored Lumos state: {error}");
            }
        }
        engine
    }

    /// Advance only broad rhythms through a process absence. No missed ticks,
    /// diary entries, intents, or private thoughts are replayed as observations.
    fn reconcile_unobserved_time(&mut self, now: DateTime<Utc>) -> bool {
        const MIN_GAP_MINUTES: i64 = 5;

        let observed_at = self
            .state
            .last_interaction_at
            .map(|interaction| interaction.max(self.state.last_tick_at))
            .unwrap_or(self.state.last_tick_at);
        let gap = now.signed_duration_since(observed_at);
        if gap.num_minutes() < MIN_GAP_MINUTES {
            return false;
        }

        let from_phase = self.config.clock.context(observed_at, None).phase;
        let minutes_since_interaction = self
            .state
            .last_interaction_at
            .map(|last| now.signed_duration_since(last).num_minutes().max(0));
        self.state.time_context = self.config.clock.context(now, minutes_since_interaction);
        let to_phase = self.state.time_context.phase;

        let mut activity_timeline = None;
        if self.config.enabled {
            let mut emotion_config = self.config.emotion.clone();
            emotion_config.baseline_valence = self
                .state
                .time_context
                .rhythm_profile()
                .emotion_baseline_valence;
            emotion_config.baseline_arousal = self
                .state
                .time_context
                .rhythm_profile()
                .emotion_baseline_arousal;
            self.state
                .emotion
                .decay(&emotion_config, gap.num_seconds() as f64);

            activity_timeline = Some(crate::domain::life::activity::advance_offline(
                &mut self.state, &self.config, observed_at, now));
        }

        let scene = if gap.num_hours() >= 48 {
            OfflineTravelScene::LongJourney
        } else {
            match (from_phase, to_phase) {
                (_, TimePhase::Night) if from_phase != TimePhase::Night => {
                    OfflineTravelScene::EveningStop
                }
                (TimePhase::Night, TimePhase::Morning | TimePhase::Afternoon) => {
                    OfflineTravelScene::MorningDeparture
                }
                _ => OfflineTravelScene::RoadsidePause,
            }
        };
        self.state.last_tick_at = now;
        let endpoint = self.config.enabled.then(||
            crate::domain::life::presentation::HistoricalLifeState::from_state(&self.state));
        self.state.offline_travel_bridge = Some(OfflineTravelBridge {
            last_observed_at: observed_at,
            resumed_at: now,
            scene,
            friend_thread: None,
            story: None,
            endpoint,
            activity_timeline,
        });
        tracing::info!(
            gap_minutes = gap.num_minutes(),
            scene = ?scene,
            "Elaina travel continuity reconciled after unobserved runtime gap"
        );
        true
    }

    pub fn persist_state(&mut self) -> Result<(), String> {
        if !self.persistence_status.writable
            && matches!(
                self.persistence_status.kind,
                life_persistence::LifePersistenceKind::Corrupt
                    | life_persistence::LifePersistenceKind::UnsupportedFuture
            )
        {
            return Err(format!(
                "life state writes are locked: {}",
                self.persistence_status.detail
            ));
        }
        match life_persistence::save_life_state(&self.state, &self.state_path) {
            Ok(status) => {
                self.persistence_status = status;
                Ok(())
            }
            Err(error) => {
                self.persistence_status = life_persistence::LifePersistenceStatus {
                    kind: life_persistence::LifePersistenceKind::SaveFailed,
                    writable: false,
                    detail: error.clone(),
                    backup_path: self.persistence_status.backup_path.clone(),
                    preserved_corrupt_path: self.persistence_status.preserved_corrupt_path.clone(),
                };
                Err(error)
            }
        }
    }

    /// Run one tick: update time, decay emotion, grow needs, update energy, persist.
    /// Returns true if the state actually changed.
    pub fn tick(&mut self, now: DateTime<Utc>) -> bool {
        if !self.config.enabled {
            return false;
        }

        let elapsed_seconds = (now - self.state.last_tick_at).num_seconds().max(0) as f64;

        // Don't tick if not enough time has passed
        if elapsed_seconds < self.config.tick_interval_seconds as f64 {
            return false;
        }

        let minutes_since_interaction = self
            .state
            .last_interaction_at
            .map(|last| (now - last).num_minutes().max(0));
        let previous_mood = self.state.emotion.mood_label().to_string();
        let previous_need = self.state.needs.dominant();
        let previous_energy = self.state.energy.label().to_string();
        let previous_phase = self.state.time_context.phase;

        // 1. Update local time context and rhythm profile
        self.state.time_context = self.config.clock.context(now, minutes_since_interaction);
        let rhythm = self.state.time_context.rhythm_profile();

        // 2. Decay emotion toward the current rhythm baseline
        let mut rhythm_emotion_config = self.config.emotion.clone();
        rhythm_emotion_config.baseline_valence = rhythm.emotion_baseline_valence;
        rhythm_emotion_config.baseline_arousal = rhythm.emotion_baseline_arousal;
        self.state
            .emotion
            .decay(&rhythm_emotion_config, elapsed_seconds);

        // Activity elapsed time owns both energy and rest urgency.
        crate::domain::life::activity::advance_online(&mut self.state, &self.config, now);

        // 5. Long idle perturbs emotion
        if minutes_since_interaction.unwrap_or(0) > 120 {
            if let Some(idle_event) = self
                .emotion_events
                .iter()
                .find(|e| e.kind == EmotionEventKind::LongIdle)
                .cloned()
            {
                if self.state.tick_count % 30 == 0 {
                    self.apply_emotion_event(
                        &idle_event,
                        now,
                        "idle timeout shifted emotion toward quieter presence",
                    );
                }
            }
        }

        // 7. Apply time-of-day emotion modulation
        self.apply_time_phase_emotion();

        // 8. Housekeeping
        self.state.last_tick_at = now;
        self.state.tick_count += 1;

        // 9. Private thought stream
        self.generate_tick_monologue(
            now,
            &previous_mood,
            previous_need,
            &previous_energy,
            previous_phase,
            minutes_since_interaction,
        );

        // 10. Autonomous intention generation
        let intent_source = self.state.clone();
        let expired = self.state.intents.tick(&intent_source, now);
        self.expired_intents.extend(expired);

        // 11. Persist — delegated to infra
        if let Err(error) = self.persist_state() {
            tracing::warn!("Failed to persist life state: {error}");
        }

        true
    }

    /// Record a user interaction event — resets interaction timer and satisfies needs.
    pub fn record_interaction(&mut self, now: DateTime<Utc>) {
        if !self.config.enabled { return; }
        crate::domain::life::activity::advance_online(&mut self.state, &self.config, now);
        self.state.last_interaction_at = Some(now);
        self.state.time_context = self.config.clock.context(now, Some(0));
        self.state.activity = crate::domain::life::activity::LifeActivity::Conversation;
        let relationship_milestones = self.state.relationship.record_interaction(now);
        self.push_relationship_milestones(relationship_milestones, now);

        // Dialogue exchange satisfies connection, expression, and curiosity needs
        if let Some(dialogue_event) = self
            .need_satisfactions
            .iter()
            .find(|s| s.kind == NeedSatisfactionKind::DialogueExchange)
        {
            self.state.needs.satisfy(dialogue_event);
        }

        // Interaction burst perturbs emotion
        if let Some(burst_event) = self
            .emotion_events
            .iter()
            .find(|e| e.kind == EmotionEventKind::InteractionBurst)
            .cloned()
        {
            self.apply_emotion_event(
                &burst_event,
                now,
                "dialogue interaction raised connection and arousal",
            );
        }

        // Drain energy per interaction
        self.state.energy.drain_interaction(&self.config.energy);

        if let Err(error) = self.persist_state() {
            tracing::warn!("Failed to persist life state after interaction: {error}");
        }
    }

    /// Returns false for retry identities or disabled Lumos, before any state change.
    pub fn record_dialogue_turn(&mut self, turn_id: &str, now: DateTime<Utc>) -> bool {
        if !self.config.enabled || self.state.accounted_dialogue_turns.iter().any(|id| id == turn_id) {
            return false;
        }
        self.state.accounted_dialogue_turns.push(turn_id.to_string());
        if self.state.accounted_dialogue_turns.len() > 128 {
            self.state.accounted_dialogue_turns.remove(0);
        }
        self.record_interaction(now);
        true
    }

    /// Record a specific emotion event (compliment, criticism, task completion, etc.).
    pub fn record_emotion_event(&mut self, kind: EmotionEventKind) {
        if kind == EmotionEventKind::UserInterruption {
            self.record_interruption(InterruptionRequest::default());
            return;
        }

        let now = Utc::now();
        if let Some(event) = self.emotion_events.iter().find(|e| e.kind == kind).cloned() {
            self.apply_emotion_event(&event, now, effect_label_for_emotion_event(kind));
        }

        // Map certain emotion events to need satisfactions
        match kind {
            EmotionEventKind::UserCompliment => {
                if let Some(s) = self
                    .need_satisfactions
                    .iter()
                    .find(|s| s.kind == NeedSatisfactionKind::UserCompliment)
                {
                    self.state.needs.satisfy(s);
                }
            }
            EmotionEventKind::TaskCompleted => {
                if let Some(s) = self
                    .need_satisfactions
                    .iter()
                    .find(|s| s.kind == NeedSatisfactionKind::TaskCompleted)
                {
                    self.state.needs.satisfy(s);
                }
            }
            _ => {}
        }

        if let Some((entry_kind, thought)) = monologue_for_emotion_event(kind) {
            self.push_monologue(
                entry_kind,
                thought,
                now,
                effect_label_for_emotion_event(kind),
            );
        }

        let relationship_milestones = match kind {
            EmotionEventKind::UserCompliment => self.state.relationship.record_compliment(now),
            EmotionEventKind::TaskCompleted => self.state.relationship.record_shared_task(now),
            EmotionEventKind::TaskFailed => {
                self.state.relationship.record_task_failure();
                Vec::new()
            }
            EmotionEventKind::UserInterruption => Vec::new(),
            _ => Vec::new(),
        };
        self.push_relationship_milestones(relationship_milestones, now);

        if let Err(error) = self.persist_state() {
            tracing::warn!("Failed to persist life state after emotion event: {error}");
        }
    }

    pub fn record_interruption(&mut self, request: InterruptionRequest) -> InterruptionImpact {
        let now = Utc::now();
        if request.kind != crate::domain::life::interruption::InterruptionKind::DirectSend {
            return evaluate_interruption(&InterruptionPolicyContext {
                request: &request,
                mood: self.state.emotion.mood_label(),
                relationship_phase: self.state.relationship.phase,
                consecutive_count: 0,
                mode: InterruptionPolicyMode::Normal,
            });
        }

        let mood = self.state.emotion.mood_label().to_string();
        let relationship_phase = self.state.relationship.phase;
        if let Some(event) = self
            .emotion_events
            .iter()
            .find(|event| event.kind == EmotionEventKind::UserInterruption)
            .cloned()
        {
            self.apply_emotion_event(
                &event,
                now,
                effect_label_for_emotion_event(EmotionEventKind::UserInterruption),
            );
        }
        if let Some((entry_kind, thought)) =
            monologue_for_emotion_event(EmotionEventKind::UserInterruption)
        {
            self.push_monologue(
                entry_kind,
                thought,
                now,
                effect_label_for_emotion_event(EmotionEventKind::UserInterruption),
            );
        }

        let consecutive_count = self
            .state
            .recent_interruption
            .as_ref()
            .map(|recent| {
                if (now - recent.timestamp).num_seconds() <= 60 {
                    recent.consecutive_count.saturating_add(1)
                } else {
                    1
                }
            })
            .unwrap_or(1);
        let impact = evaluate_interruption(&InterruptionPolicyContext {
            request: &request,
            mood: &mood,
            relationship_phase,
            consecutive_count,
            mode: InterruptionPolicyMode::Normal,
        });
        self.state
            .relationship
            .apply_interruption_impact(impact.intimacy_loss, impact.trust_loss);
        self.state.recent_interruption = Some(RecentInterruption {
            timestamp: now,
            consecutive_count,
        });

        if impact.cue_required {
            self.state.interruption_cue = Some(InterruptionCue {
                timestamp: now,
                mood_at_interruption: mood,
                relationship_phase: relationship_phase.as_str().to_string(),
                consecutive_count,
                played_ratio: request.resolved_played_ratio(),
                intimacy_loss: impact.intimacy_loss,
                trust_loss: impact.trust_loss,
                turn_id: request.turn_id,
                speech_id: request.speech_id,
            });
        }

        if let Err(error) = self.persist_state() {
            tracing::warn!("Failed to persist life state after interruption: {error}");
        }
        impact
    }

    /// Take and clear the one-shot interruption cue, if present.
    /// Returns a human-readable context string suitable for the dialogue prompt,
    /// or `None` if no cue is pending.
    pub fn take_interruption_cue(&mut self) -> Option<String> {
        let cue = self.state.interruption_cue.take()?;
        // Persist the cleared state
        if let Err(error) = self.persist_state() {
            tracing::warn!(
                "Failed to persist life state after consuming interruption cue: {error}"
            );
        }
        let consecutive_note = if cue.consecutive_count > 1 {
            format!(", consecutive {}", cue.consecutive_count)
        } else {
            String::new()
        };
        Some(format!(
            "user interrupted during playback (mood: {}, phase: {}, played: {:.0}%, intimacy impact: -{:.2}, trust impact: -{:.2}{})",
            cue.mood_at_interruption,
            cue.relationship_phase,
            cue.played_ratio * 100.0,
            cue.intimacy_loss,
            cue.trust_loss,
            consecutive_note,
        ))
    }

    /// Get a snapshot of current life state as a JSON value.
    pub fn companion_state(&self) -> crate::domain::life::presentation::CompanionStateSnapshot {
        crate::domain::life::presentation::CompanionStateSnapshot::from_state(&self.state)
    }

    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "companion_state": self.companion_state(),
            "version": self.state.version,
            "persistence": self.persistence_status,
            "tick_count": self.state.tick_count,
            "last_tick_at": self.state.last_tick_at.to_rfc3339(),
            "last_interaction_at": self.state.last_interaction_at.map(|t| t.to_rfc3339()),
            "offline_travel_bridge": self.state.offline_travel_bridge,
            "needs": {
                "curiosity": self.state.needs.curiosity,
                "expression": self.state.needs.expression,
                "connection": self.state.needs.connection,
                "rest": self.state.needs.rest,
                "dominant": format!("{:?}", self.rhythm_weighted_dominant_need()),
                "dominant_raw": format!("{:?}", self.state.needs.dominant()),
                "hint": self.state.needs.behavioral_hint(),
            },
            "emotion": {
                "valence": self.state.emotion.valence,
                "arousal": self.state.emotion.arousal,
                "mood": self.state.emotion.mood_label(),
                "last_event": self.state.last_emotion_event,
            },
            "energy": {
                "level": self.state.energy.level,
                "label": self.state.energy.label(),
                "can_be_proactive": self.state.energy.can_be_proactive(&self.config.energy),
            },
            "time": {
                "phase": format!("{:?}", self.state.time_context.phase),
                "phase_description": self.state.time_context.phase.description(),
                "day_of_week": self.state.time_context.day_of_week,
                "is_weekend": self.state.time_context.is_weekend(),
                "season": format!("{:?}", self.state.time_context.season),
                "local_hour": self.state.time_context.local_hour,
                "utc_offset_minutes": self.state.time_context.utc_offset_minutes,
                "minutes_since_last_interaction": self.state.time_context.minutes_since_last_interaction,
                "days_since_last_interaction": self.state.time_context.days_since_last_interaction,
                "absence": format!("{:?}", self.state.time_context.absence),
                "absence_guidance": self.state.time_context.absence.guidance(),
                "description": self.state.time_context.description(),
                "dialogue_context": self.state.time_context.dialogue_context_summary(),
                "season_hint": self.state.time_context.season.cultural_hint(),
                "rhythm": self.rhythm_snapshot(),
            },
            "expression": self.expression_advice(),
            "relationship": self.relationship_snapshot(),
        })
    }

    pub fn internal_monologue_snapshot(
        &self,
        limit: usize,
        kind: Option<MonologueKind>,
    ) -> serde_json::Value {
        let entries = self.state.internal_monologue.recent(limit, kind);
        serde_json::json!({
            "version": "internal-monologue-v1",
            "private": true,
            "promoted_to_dialogue": false,
            "max_entries": self.state.internal_monologue.max_entries,
            "total_entries": self.state.internal_monologue.entries.len(),
            "entries": entries,
        })
    }

    pub fn life_intents_snapshot(&self, limit: usize) -> serde_json::Value {
        self.state.intents.snapshot(limit)
    }

    pub fn pending_life_intents(&self) -> Vec<LifeIntent> {
        self.state
            .intents
            .active
            .iter()
            .filter(|intent| intent.status == LifeIntentStatus::Pending)
            .cloned()
            .collect()
    }

    pub fn take_expired_life_intents(&mut self) -> Vec<LifeIntent> {
        std::mem::take(&mut self.expired_intents)
    }

    pub fn mark_life_intent_queued(
        &mut self,
        intent_id: &str,
        task_id: String,
        action_plan_id: String,
        policy: String,
    ) -> Result<bool, String> {
        let changed = self
            .state
            .intents
            .mark_queued(intent_id, task_id, action_plan_id, policy);
        if changed {
            self.persist_state()?;
        }
        Ok(changed)
    }

    pub fn mark_life_intent_suppressed(&mut self, intent_id: &str, mode: &str) -> bool {
        let changed = self
            .state
            .intents
            .mark_suppressed(intent_id, mode, Utc::now());
        if changed {
            if let Err(error) = self.persist_state() {
                tracing::warn!("Failed to persist suppressed life intent: {error}");
            }
        }
        changed
    }

    pub fn mark_life_intent_task_outcome(
        &mut self,
        task_id: &str,
        status: LifeIntentStatus,
    ) -> bool {
        let changed = self
            .state
            .intents
            .mark_task_outcome(task_id, status, Utc::now());
        if changed {
            if let Err(error) = self.persist_state() {
                tracing::warn!("Failed to persist life intent outcome: {error}");
            }
        }
        changed
    }

    // ── private helpers ──

    fn apply_time_phase_emotion(&mut self) {
        // Evening wind-down: reduce arousal
        if self.state.time_context.phase == TimePhase::Night
            && self.state.emotion.arousal > 0.5
            && self.state.tick_count % 15 == 0
        {
            if let Some(event) = self
                .emotion_events
                .iter()
                .find(|e| e.kind == EmotionEventKind::EveningWindDown)
                .cloned()
            {
                self.apply_emotion_event(&event, Utc::now(), "night rhythm reduced arousal");
            }
        }

        // Morning wake-up: slight arousal boost
        if self.state.time_context.phase == TimePhase::Morning
            && self.state.emotion.arousal < 0.4
            && self.state.tick_count % 15 == 0
        {
            if let Some(event) = self
                .emotion_events
                .iter()
                .find(|e| e.kind == EmotionEventKind::MorningWakeUp)
                .cloned()
            {
                self.apply_emotion_event(&event, Utc::now(), "morning rhythm raised alertness");
            }
        }
    }

    fn apply_emotion_event(&mut self, event: &EmotionEvent, now: DateTime<Utc>, effect: &str) {
        self.state.emotion.perturb(event);
        self.state.last_emotion_event = Some(LifeEventRecord {
            kind: event.kind,
            happened_at: now,
            effect: effect.to_string(),
        });
    }

    fn expression_advice(&self) -> serde_json::Value {
        let mood = self.state.emotion.mood_label();
        let expression_id = expression_id_for_mood(mood);
        let presentation = self.companion_state();
        let voice_tone = presentation.voice_tone;
        let need = self.rhythm_weighted_dominant_need();
        let rhythm = self.state.time_context.rhythm_profile();
        serde_json::json!({
            "mood": mood,
            "expression_id": expression_id,
            "motion_group": format!("mood_{}", mood.to_ascii_lowercase()),
            "voice_tone": voice_tone,
            "max_motions_per_turn": presentation.max_motions_per_turn,
            "dialogue_style": dialogue_style_for_state(mood, need, self.state.energy.label(), rhythm, self.state.time_context.absence.guidance(), self.state.relationship.behavior_profile()),
            "need_hint": self.state.needs.behavioral_hint(),
            "trace": {
                "emotion_event": self.state.last_emotion_event,
                "dominant_need": format!("{:?}", need),
                "dominant_need_raw": format!("{:?}", self.state.needs.dominant()),
                "energy": self.state.energy.label(),
                "time_phase": format!("{:?}", self.state.time_context.phase),
                "rhythm_profile": rhythm.id,
                "relationship_phase": self.state.relationship.phase.as_str(),
            }
        })
    }

    fn relationship_snapshot(&self) -> serde_json::Value {
        let profile = self.state.relationship.behavior_profile();
        serde_json::json!({
            "phase": self.state.relationship.phase.as_str(),
            "intimacy": self.state.relationship.intimacy,
            "trust": self.state.relationship.trust,
            "shared_experience_count": self.state.relationship.shared_experience_count,
            "interaction_density_today": self.state.relationship.interaction_density_today,
            "interaction_streak_days": self.state.relationship.interaction_streak_days,
            "longest_interaction_streak_days": self.state.relationship.longest_interaction_streak_days,
            "last_interaction_date": self.state.relationship.last_interaction_date.map(|d| d.to_string()),
            "behavior": {
                "warmth": profile.warmth,
                "proactive_weight_multiplier": profile.proactive_weight_multiplier,
                "self_disclosure": profile.self_disclosure,
                "teasing_allowed": profile.teasing_allowed,
                "physical_distance": profile.physical_distance,
                "expression_bias": profile.expression_bias,
                "dialogue_modifier": profile.dialogue_modifier,
            },
            "version": "relationship-model-v1",
            "thresholds": crate::domain::life::relationship::RelationshipModel::thresholds(),
            "key_shared_memories": self.state.relationship.key_shared_memories.clone(),
            "milestones": self.state.relationship.milestones.clone(),
        })
    }

    fn rhythm_snapshot(&self) -> serde_json::Value {
        let rhythm = self.state.time_context.rhythm_profile();
        serde_json::json!({
            "id": rhythm.id,
            "label": rhythm.label,
            "dialogue_tone": rhythm.dialogue_tone,
            "greeting_style": rhythm.greeting_style,
            "proactive_weight": rhythm.proactive_weight,
            "emotion_baseline": {
                "valence": rhythm.emotion_baseline_valence,
                "arousal": rhythm.emotion_baseline_arousal,
            },
            "need_weights": {
                "curiosity": rhythm.curiosity_weight,
                "expression": rhythm.expression_weight,
                "connection": rhythm.connection_weight,
                "rest": rhythm.rest_weight,
            },
            "energy_multipliers": {
                "recharge": rhythm.energy_recharge_multiplier,
                "drain": rhythm.energy_drain_multiplier,
            },
        })
    }

    fn rhythm_weighted_dominant_need(&self) -> DominantNeed {
        rhythm_weighted_dominant_need(self.state.needs, self.state.time_context.rhythm_profile())
    }

    fn generate_tick_monologue(
        &mut self,
        now: DateTime<Utc>,
        previous_mood: &str,
        previous_need: DominantNeed,
        previous_energy: &str,
        previous_phase: TimePhase,
        minutes_since_interaction: Option<i64>,
    ) {
        if let Some(minutes) = minutes_since_interaction {
            if minutes >= 120 && self.state.tick_count % 30 == 0 {
                self.push_monologue(
                    MonologueKind::Observation,
                    format!("It has been quiet for about {minutes} minutes. I can stay present without demanding attention."),
                    now,
                    "long_idle",
                );
                return;
            }
        }

        let mood = self.state.emotion.mood_label();
        if mood != previous_mood {
            self.push_monologue(
                MonologueKind::Reflection,
                format!("My mood moved from {previous_mood} toward {mood}. I should notice that before I speak."),
                now,
                "emotion_shift",
            );
            return;
        }

        let need = self.state.needs.dominant();
        if need != previous_need && need_value(self.state.needs, need) >= 0.65 {
            self.push_monologue(
                MonologueKind::Desire,
                format!("The strongest pull right now is {need:?}; that says something about what I want next."),
                now,
                "dominant_need_shift",
            );
            return;
        }

        let energy = self.state.energy.label();
        if energy != previous_energy {
            self.push_monologue(
                MonologueKind::Observation,
                format!("My energy feels {energy} now; I should pace myself around that."),
                now,
                "energy_shift",
            );
            return;
        }

        if self.state.time_context.phase != previous_phase {
            self.push_monologue(
                MonologueKind::Observation,
                format!(
                    "The day moved into {:?}; my presence should follow that rhythm.",
                    self.state.time_context.phase
                ),
                now,
                "time_phase_shift",
            );
            return;
        }

        let need = self.state.needs.dominant();
        if need_value(self.state.needs, need) >= 0.9 && self.state.tick_count % 20 == 0 {
            self.push_monologue(
                MonologueKind::Desire,
                format!("{need:?} is getting intense. I should look for a gentle, useful outlet."),
                now,
                "need_peak",
            );
        }
    }

    fn push_monologue(
        &mut self,
        kind: MonologueKind,
        thought: impl Into<String>,
        now: DateTime<Utc>,
        trigger: impl Into<String>,
    ) {
        let entry = MonologueEntry {
            id: format!(
                "mono-{}-{}",
                now.timestamp_millis(),
                self.state.internal_monologue.entries.len()
            ),
            kind,
            thought: thought.into(),
            created_at: now,
            trigger: trigger.into(),
            state: self.monologue_state_ref(),
        };
        self.state.internal_monologue.push(entry);
    }

    fn push_relationship_milestones(
        &mut self,
        milestones: Vec<RelationshipMilestone>,
        now: DateTime<Utc>,
    ) {
        for milestone in milestones {
            self.push_monologue(
                MonologueKind::MemoryTrigger,
                format!(
                    "Relationship milestone: {}. {}",
                    milestone.title, milestone.description
                ),
                now,
                "relationship_milestone",
            );
        }
    }

    fn monologue_state_ref(&self) -> MonologueStateRef {
        MonologueStateRef {
            mood: self.state.emotion.mood_label().to_string(),
            valence: self.state.emotion.valence,
            arousal: self.state.emotion.arousal,
            dominant_need: format!("{:?}", self.state.needs.dominant()),
            curiosity: self.state.needs.curiosity,
            expression: self.state.needs.expression,
            connection: self.state.needs.connection,
            rest: self.state.needs.rest,
            energy_label: self.state.energy.label().to_string(),
            energy_level: self.state.energy.level,
            time_phase: format!("{:?}", self.state.time_context.phase),
            minutes_since_last_interaction: self.state.time_context.minutes_since_last_interaction,
            tick_count: self.state.tick_count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Local, TimeZone};

    fn test_world_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "elaina_life_test_{}_{}",
            label,
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&path).expect("create test dir");
        path
    }

    #[test]
    fn restart_bridges_afternoon_to_midnight_without_replaying_unseen_events() {
        let world_dir = test_world_dir("offline_bridge");
        let local_resume = Local.with_ymd_and_hms(2026, 9, 25, 0, 10, 0).unwrap();
        let resumed_at = local_resume.with_timezone(&Utc);
        let observed_at = (local_resume - Duration::hours(9)).with_timezone(&Utc);
        let mut saved = LifeState::default();
        saved.last_tick_at = observed_at;
        saved.last_interaction_at = Some(observed_at);
        saved.tick_count = 42;
        saved.emotion.arousal = 0.9;
        saved.energy.level = 0.8;
        life_persistence::save_life_state(&saved, &world_dir.join("Life").join("life_state.json"))
            .unwrap();

        let resumed = LumosEngine::new_at(&world_dir, LifeConfig::default(), resumed_at);
        let bridge = resumed.state.offline_travel_bridge.as_ref().unwrap();
        assert_eq!(bridge.last_observed_at, observed_at);
        assert_eq!(bridge.resumed_at, resumed_at);
        assert_eq!(bridge.scene, OfflineTravelScene::EveningStop);
        assert_eq!(resumed.state.time_context.phase, TimePhase::Night);
        assert_eq!(resumed.state.tick_count, 42);
        assert_eq!(resumed.state.last_tick_at, resumed_at);
        assert!(resumed.state.emotion.arousal < 0.9);
        assert_ne!(resumed.state.energy.level, 0.8);
        assert!(resumed.state.internal_monologue.entries.is_empty());
        assert!(resumed.state.intents.active.is_empty());
        let persisted =
            life_persistence::load_life_state(&world_dir.join("Life").join("life_state.json"));
        assert_eq!(
            persisted.state.unwrap().offline_travel_bridge,
            Some(bridge.clone())
        );
    }

    #[test]
    fn emotion_decays_during_idle_ticks() {
        let world_dir = test_world_dir("emotion_decay");
        let mut engine = LumosEngine::new(&world_dir, LifeConfig::default());

        // Set emotion high, then tick after a long idle
        engine.state.emotion.valence = 0.8;
        engine.state.emotion.arousal = 0.9;

        // Tick after 1 hour
        let now = engine.state.last_tick_at + Duration::seconds(3600);
        engine.tick(now);

        // Emotion should have moved toward baseline
        assert!(engine.state.emotion.valence < 0.8);
        assert!(engine.state.emotion.arousal < 0.9);
    }

    #[test]
    fn future_state_is_reported_and_tick_cannot_overwrite_it() {
        let world_dir = test_world_dir("future_schema");
        let state_path = world_dir.join("Life").join("life_state.json");
        std::fs::create_dir_all(state_path.parent().unwrap()).unwrap();
        let future = br#"{"version":"life-state-v99","future":true}"#;
        std::fs::write(&state_path, future).unwrap();

        let mut engine = LumosEngine::new(&world_dir, LifeConfig::default());
        assert_eq!(
            engine.persistence_status.kind,
            life_persistence::LifePersistenceKind::UnsupportedFuture
        );
        let now = engine.state.last_tick_at + Duration::seconds(120);
        assert!(engine.tick(now));
        assert_eq!(std::fs::read(&state_path).unwrap(), future);
        assert_eq!(
            engine.persistence_status.kind,
            life_persistence::LifePersistenceKind::UnsupportedFuture
        );
    }

    #[test]
    fn close_friend_relationship_changes_dialogue_style() {
        let world_dir = test_world_dir("relationship_style");
        let mut engine = LumosEngine::new(&world_dir, LifeConfig::default());
        engine.state.relationship.force_metrics_for_test(75.0, 75.0);
        let snapshot = engine.snapshot();

        assert_eq!(snapshot["relationship"]["phase"], "close_friend");
        assert!(
            snapshot["relationship"]["behavior"]["warmth"]
                .as_f64()
                .unwrap()
                > 0.8
        );
        assert!(snapshot["expression"]["dialogue_style"]
            .as_str()
            .unwrap()
            .contains("more proactive"));
    }

    #[test]
    fn dialogue_turn_is_charged_once_and_retry_identity_survives_restart() {
        let world = test_world_dir("turn_retry");
        let now = Utc.with_ymd_and_hms(2026, 9, 1, 12, 0, 0).unwrap();
        let mut config = LifeConfig::default(); config.clock.timezone_offset_minutes = Some(0);
        let mut engine = LumosEngine::new_at(&world, config.clone(), now);
        engine.state.last_tick_at = now;
        engine.state.energy.level = 0.8;
        assert!(engine.record_dialogue_turn("turn-one", now));
        let after = engine.state.energy.level;
        assert!((after - 0.7985).abs() < 1e-9);
        assert!(!engine.record_dialogue_turn("turn-one", now + Duration::seconds(1)));
        assert_eq!(engine.state.energy.level, after);
        let mut resumed = LumosEngine::new_at(&world, config, now + Duration::seconds(2));
        assert!(!resumed.record_dialogue_turn("turn-one", now + Duration::seconds(2)));
        assert_eq!(resumed.state.energy.level, after);
        resumed.config.enabled = false;
        assert!(!resumed.record_dialogue_turn("turn-two", now + Duration::hours(2)));
        assert_eq!(resumed.state.energy.level, after);
    }

    #[test]
    fn restart_settles_full_37_hour_gap_and_does_not_repeat_recovery() {
        let world = test_world_dir("whole_gap");
        let observed = Utc.with_ymd_and_hms(2026, 9, 1, 21, 45, 0).unwrap();
        let now = observed + Duration::minutes(2250);
        let mut config = LifeConfig::default(); config.clock.timezone_offset_minutes = Some(0);
        let mut saved = LifeState::default(); saved.last_tick_at = observed;
        saved.energy.level = 0.0; saved.needs.rest = 0.9;
        life_persistence::save_life_state(&saved, &world.join("Life/life_state.json")).unwrap();
        let resumed = LumosEngine::new_at(&world, config.clone(), now);
        assert!(resumed.state.energy.level > 0.85);
        assert!(resumed.state.needs.rest < 0.1);
        let bridge = resumed.state.offline_travel_bridge.as_ref().unwrap();
        let endpoint = bridge.endpoint.as_ref().unwrap();
        assert_eq!(endpoint.as_of, now);
        assert_eq!(endpoint.energy_basis_points, (resumed.state.energy.level * 10000.0).round() as u16);
        let timeline = bridge.activity_timeline.as_ref().unwrap();
        assert_eq!(timeline.sleep_seconds + timeline.rest_seconds + timeline.travel_seconds, 2250 * 60);
        let repeated = LumosEngine::new_at(&world, config, now);
        assert_eq!(repeated.state.energy.level, resumed.state.energy.level);
        assert_eq!(repeated.state.offline_travel_bridge, resumed.state.offline_travel_bridge);
    }

    #[test]
    fn sustainable_online_month_with_frequent_conversation_and_legacy_defaults() {
        let world = test_world_dir("online_month");
        let start = Utc.with_ymd_and_hms(2026, 9, 1, 0, 0, 0).unwrap();
        let mut config = LifeConfig::default(); config.clock.timezone_offset_minutes = Some(0);
        let mut engine = LumosEngine::new_at(&world, config, start);
        engine.state.last_tick_at = start;
        // Execute resources and user accounting in memory; persistence remains
        // covered by the retry/restart test above.
        for day in 0..30 {
            for turn in 0..100 {
                let now = start + Duration::days(day) + Duration::hours(8)
                    + Duration::minutes(turn * 6);
                crate::domain::life::activity::advance_online(&mut engine.state, &engine.config, now);
                engine.state.last_interaction_at = Some(now);
                engine.state.energy.drain_interaction(&engine.config.energy);
            }
            let end = start + Duration::days(day + 1);
            crate::domain::life::activity::advance_online(&mut engine.state, &engine.config, end);
            assert!(engine.state.energy.level > 0.5, "day {day}");
        }
        let mut legacy = serde_json::to_value(&engine.state).unwrap();
        for key in ["activity", "resources_updated_at", "accounted_dialogue_turns"] {
            legacy.as_object_mut().unwrap().remove(key);
        }
        let restored: LifeState = serde_json::from_value(legacy).unwrap();
        assert!(restored.accounted_dialogue_turns.is_empty());
        assert_eq!(restored.activity, crate::domain::life::activity::LifeActivity::QuietCompanionship);
    }

    #[test]
    fn configured_clock_is_current_on_initial_load_and_direct_interaction() {
        let world = test_world_dir("initial_clock");
        let now = Utc.with_ymd_and_hms(2026, 9, 1, 12, 0, 0).unwrap();
        let mut config = LifeConfig::default();
        config.clock.timezone_offset_minutes = Some(345);
        config.clock.custom_time_enabled = true; config.clock.custom_hour = Some(23);
        let mut engine = LumosEngine::new_at(&world, config, now);
        assert_eq!(engine.state.time_context.phase, TimePhase::Night);
        assert_eq!(engine.state.time_context.utc_offset_minutes, 345);
        engine.config.clock.custom_hour = Some(7);
        assert!(engine.record_dialogue_turn("clock-turn", now));
        assert_eq!(engine.state.time_context.phase, TimePhase::Morning);
        assert_eq!(engine.state.time_context.local_hour, 7);
    }

}
