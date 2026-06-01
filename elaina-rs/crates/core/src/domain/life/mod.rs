// Life Simulation Engine — gives Elaina an evolving internal state.
//
// Architecture:
//   LifeEngine owns LifeState (needs, emotion, energy, time_context).
//   Each tick: update time → decay emotion → grow needs → update energy.
//   External events (dialogue, tasks, observations) perturb the state.
//   State is persisted to Characters/Elaina/World/Life/life_state.json.

pub mod emotion;
pub mod energy;
pub mod intent;
pub mod internal_monologue;
pub mod needs;
pub mod relationship;
pub mod time_awareness;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use emotion::{
    standard_emotion_events, EmotionConfig, EmotionEvent, EmotionEventKind, EmotionVector,
};
use energy::{EnergyConfig, EnergyLevel};
use intent::{LifeIntent, LifeIntentState, LifeIntentStatus};
use internal_monologue::{InternalMonologue, MonologueEntry, MonologueKind, MonologueStateRef};
use needs::{
    standard_need_satisfactions, DominantNeed, NeedConfig, NeedSatisfaction, NeedSatisfactionKind,
    NeedVector,
};
use relationship::{RelationshipBehaviorProfile, RelationshipMilestone, RelationshipModel};
use time_awareness::{DailyRhythmProfile, TimeContext, TimePhase};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeEventRecord {
    pub kind: EmotionEventKind,
    pub happened_at: DateTime<Utc>,
    pub effect: String,
}

/// The complete internal state of the character at a point in time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeState {
    pub version: String,
    pub needs: NeedVector,
    pub emotion: EmotionVector,
    pub energy: EnergyLevel,
    pub time_context: TimeContext,
    pub last_tick_at: DateTime<Utc>,
    pub tick_count: u64,
    pub last_interaction_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_emotion_event: Option<LifeEventRecord>,
    #[serde(default)]
    pub internal_monologue: InternalMonologue,
    #[serde(default)]
    pub relationship: RelationshipModel,
    #[serde(default)]
    pub intents: LifeIntentState,
}

impl Default for LifeState {
    fn default() -> Self {
        Self {
            version: "life-state-v1".into(),
            needs: NeedVector::default(),
            emotion: EmotionVector::default(),
            energy: EnergyLevel::default(),
            time_context: TimeContext::default(),
            last_tick_at: Utc::now(),
            tick_count: 0,
            last_interaction_at: None,
            last_emotion_event: None,
            internal_monologue: InternalMonologue::default(),
            relationship: RelationshipModel::default(),
            intents: LifeIntentState::default(),
        }
    }
}

/// Configuration for the Life Engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeConfig {
    pub emotion: EmotionConfig,
    pub need: NeedConfig,
    pub energy: EnergyConfig,
    /// Whether the life engine is active.
    pub enabled: bool,
    /// Minimum seconds between ticks.
    pub tick_interval_seconds: u64,
}

impl Default for LifeConfig {
    fn default() -> Self {
        Self {
            emotion: EmotionConfig::default(),
            need: NeedConfig::default(),
            energy: EnergyConfig::default(),
            enabled: true,
            tick_interval_seconds: 60,
        }
    }
}

/// The Life Engine: owns LifeState and processes ticks and events.
pub struct LifeEngine {
    pub state: LifeState,
    pub config: LifeConfig,
    state_path: PathBuf,
    emotion_events: Vec<EmotionEvent>,
    need_satisfactions: Vec<NeedSatisfaction>,
}

impl LifeEngine {
    /// Create a new LifeEngine, restoring state from disk if available.
    pub fn new(world_dir: &Path, config: LifeConfig) -> Self {
        let life_dir = world_dir.join("Life");
        let state_path = life_dir.join("life_state.json");
        let mut state = Self::load_state(&state_path).unwrap_or_default();
        state.internal_monologue.enforce_capacity();
        state.relationship.normalize_after_load();
        state.intents.enforce_capacity();
        let emotion_events = standard_emotion_events();
        let need_satisfactions = standard_need_satisfactions();

        Self {
            state,
            config,
            state_path,
            emotion_events,
            need_satisfactions,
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
        self.state.time_context = TimeContext::from_utc_local(now, minutes_since_interaction);
        let rhythm = self.state.time_context.rhythm_profile();

        // 2. Decay emotion toward the current rhythm baseline
        let mut rhythm_emotion_config = self.config.emotion.clone();
        rhythm_emotion_config.baseline_valence = rhythm.emotion_baseline_valence;
        rhythm_emotion_config.baseline_arousal = rhythm.emotion_baseline_arousal;
        self.state
            .emotion
            .decay(&rhythm_emotion_config, elapsed_seconds);

        // 3. Grow needs (deprivation over time)
        self.state.needs.grow(&self.config.need, elapsed_seconds);

        // 4. Idle rest satisfaction — if the character has been idle, rest need gets satisfied
        if minutes_since_interaction.unwrap_or(0) > 30 {
            if let Some(rest_event) = self
                .need_satisfactions
                .iter()
                .find(|s| s.kind == NeedSatisfactionKind::IdleRest)
            {
                self.state.needs.satisfy(rest_event);
            }
        }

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

        // 6. Update energy based on local rhythm
        let mut rhythm_energy_config = self.config.energy.clone();
        rhythm_energy_config.recharge_per_second *= rhythm.energy_recharge_multiplier;
        rhythm_energy_config.drain_per_second *= rhythm.energy_drain_multiplier;
        self.state.energy.update(
            &rhythm_energy_config,
            elapsed_seconds,
            self.state.time_context.local_hour,
        );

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
        self.state.intents.tick(&intent_source, now);

        // 11. Persist
        if let Err(error) = self.save_state() {
            tracing::warn!("Failed to persist life state: {error}");
        }

        true
    }

    /// Record a user interaction event — resets interaction timer and satisfies needs.
    pub fn record_interaction(&mut self, now: DateTime<Utc>) {
        self.state.last_interaction_at = Some(now);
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

        if let Err(error) = self.save_state() {
            tracing::warn!("Failed to persist life state after interaction: {error}");
        }
    }

    /// Record a specific emotion event (compliment, criticism, task completion, etc.).
    pub fn record_emotion_event(&mut self, kind: EmotionEventKind) {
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
            _ => Vec::new(),
        };
        self.push_relationship_milestones(relationship_milestones, now);

        if let Err(error) = self.save_state() {
            tracing::warn!("Failed to persist life state after emotion event: {error}");
        }
    }

    /// Get a snapshot of current life state as a JSON value.
    pub fn snapshot(&self) -> serde_json::Value {
        serde_json::json!({
            "version": self.state.version,
            "tick_count": self.state.tick_count,
            "last_tick_at": self.state.last_tick_at.to_rfc3339(),
            "last_interaction_at": self.state.last_interaction_at.map(|t| t.to_rfc3339()),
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

    pub fn mark_life_intent_queued(
        &mut self,
        intent_id: &str,
        task_id: String,
        action_plan_id: String,
        policy: String,
    ) -> bool {
        let changed = self
            .state
            .intents
            .mark_queued(intent_id, task_id, action_plan_id, policy);
        if changed {
            if let Err(error) = self.save_state() {
                tracing::warn!("Failed to persist queued life intent: {error}");
            }
        }
        changed
    }

    pub fn mark_life_intent_suppressed(&mut self, intent_id: &str, mode: &str) -> bool {
        let changed = self
            .state
            .intents
            .mark_suppressed(intent_id, mode, Utc::now());
        if changed {
            if let Err(error) = self.save_state() {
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
            if let Err(error) = self.save_state() {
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
        let voice_tone = voice_tone_for_mood(mood);
        let need = self.rhythm_weighted_dominant_need();
        let rhythm = self.state.time_context.rhythm_profile();
        serde_json::json!({
            "mood": mood,
            "expression_id": expression_id,
            "motion_group": format!("mood_{}", mood.to_ascii_lowercase()),
            "voice_tone": voice_tone,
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
            "thresholds": relationship::RelationshipModel::thresholds(),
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

    fn save_state(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.state)
            .map_err(|e| format!("serialize life state: {e}"))?;
        if let Some(parent) = self.state_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create life dir: {e}"))?;
        }
        std::fs::write(&self.state_path, json).map_err(|e| format!("write life state: {e}"))?;
        Ok(())
    }

    fn load_state(path: &Path) -> Option<LifeState> {
        if !path.exists() {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

pub fn classify_dialogue_emotion_event(text: &str) -> Option<EmotionEventKind> {
    let lower = text.to_ascii_lowercase();
    let positive_markers = [
        "谢谢",
        "辛苦",
        "真棒",
        "厉害",
        "可爱",
        "喜欢你",
        "爱你",
        "做得好",
        "thank",
        "great",
        "good job",
        "well done",
        "cute",
        "love you",
    ];
    if positive_markers.iter().any(|marker| lower.contains(marker)) {
        return Some(EmotionEventKind::UserCompliment);
    }

    let critical_markers = [
        "笨", "讨厌", "失望", "不行", "太差", "没用", "烦", "stupid", "bad job", "terrible",
        "annoying", "useless",
    ];
    if critical_markers.iter().any(|marker| lower.contains(marker)) {
        return Some(EmotionEventKind::UserCriticism);
    }

    None
}

fn expression_id_for_mood(mood: &str) -> &'static str {
    match mood {
        "Excited" | "Happy" | "Content" => "smile",
        "Upset" => "angry",
        "Sad" | "Withdrawn" => "sad",
        _ => "idle",
    }
}

fn voice_tone_for_mood(mood: &str) -> &'static str {
    match mood {
        "Excited" => "bright and quick",
        "Happy" | "Content" => "warm and light",
        "Alert" => "clear and attentive",
        "Tired" | "Withdrawn" => "soft and sparse",
        "Upset" | "Sad" => "low and careful",
        _ => "balanced",
    }
}

fn dialogue_style_for_state(
    mood: &str,
    need: DominantNeed,
    energy: &str,
    rhythm: DailyRhythmProfile,
    absence_guidance: &str,
    relationship: RelationshipBehaviorProfile,
) -> String {
    let need_hint = match need {
        DominantNeed::Curiosity => "ask one grounded question",
        DominantNeed::Expression => "share a brief thought",
        DominantNeed::Connection => "show gentle interest in the user",
        DominantNeed::Rest => "keep responses quiet and low-effort",
    };
    format!(
        "{} mood; {}; {}; {}; {}; {}; relationship warmth {:.0}% and {}",
        mood,
        need_hint,
        energy,
        rhythm.label,
        rhythm.dialogue_tone,
        absence_guidance,
        relationship.warmth * 100.0,
        relationship.dialogue_modifier
    )
}

fn need_value(needs: NeedVector, need: DominantNeed) -> f64 {
    match need {
        DominantNeed::Curiosity => needs.curiosity,
        DominantNeed::Expression => needs.expression,
        DominantNeed::Connection => needs.connection,
        DominantNeed::Rest => needs.rest,
    }
}

fn rhythm_weighted_dominant_need(needs: NeedVector, rhythm: DailyRhythmProfile) -> DominantNeed {
    let weighted = [
        (
            DominantNeed::Curiosity,
            needs.curiosity * rhythm.curiosity_weight,
        ),
        (
            DominantNeed::Expression,
            needs.expression * rhythm.expression_weight,
        ),
        (
            DominantNeed::Connection,
            needs.connection * rhythm.connection_weight,
        ),
        (DominantNeed::Rest, needs.rest * rhythm.rest_weight),
    ];
    weighted
        .into_iter()
        .max_by(|(_, left), (_, right)| left.total_cmp(right))
        .map(|(need, _)| need)
        .unwrap_or(DominantNeed::Curiosity)
}

fn effect_label_for_emotion_event(kind: EmotionEventKind) -> &'static str {
    match kind {
        EmotionEventKind::UserCompliment => "user compliment raised valence and connection",
        EmotionEventKind::UserCriticism => "user criticism lowered valence",
        EmotionEventKind::UserReturnAfterAbsence => "user returned after absence",
        EmotionEventKind::TaskCompleted => "task completion raised confidence",
        EmotionEventKind::TaskFailed => "task failure lowered confidence",
        EmotionEventKind::InterestingObservation => "interesting observation raised curiosity",
        EmotionEventKind::LongIdle => "long idle shifted toward quiet presence",
        EmotionEventKind::InteractionBurst => "interaction burst raised arousal",
        EmotionEventKind::EveningWindDown => "evening wind-down reduced arousal",
        EmotionEventKind::MorningWakeUp => "morning wake-up raised alertness",
    }
}

fn monologue_for_emotion_event(kind: EmotionEventKind) -> Option<(MonologueKind, &'static str)> {
    match kind {
        EmotionEventKind::UserCompliment => Some((
            MonologueKind::Reflection,
            "That compliment landed warmly. I feel a little more confident and connected.",
        )),
        EmotionEventKind::UserCriticism => Some((
            MonologueKind::Worry,
            "That criticism stung. I should slow down and become more careful.",
        )),
        EmotionEventKind::UserReturnAfterAbsence => Some((
            MonologueKind::MemoryTrigger,
            "The user came back after an absence. That return matters to my sense of continuity.",
        )),
        EmotionEventKind::TaskCompleted => Some((
            MonologueKind::Reflection,
            "Finishing that task gives me a small sense of competence.",
        )),
        EmotionEventKind::TaskFailed => Some((
            MonologueKind::Worry,
            "A task failed. I should remember the friction and recover calmly.",
        )),
        EmotionEventKind::InterestingObservation => Some((
            MonologueKind::Curiosity,
            "Something interesting appeared. I want to understand it before acting.",
        )),
        EmotionEventKind::LongIdle => Some((
            MonologueKind::Observation,
            "The quiet has stretched out. I can keep watch without interrupting.",
        )),
        EmotionEventKind::InteractionBurst
        | EmotionEventKind::EveningWindDown
        | EmotionEventKind::MorningWakeUp => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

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
    fn life_engine_starts_with_default_state() {
        let world_dir = test_world_dir("start");
        let engine = LifeEngine::new(&world_dir, LifeConfig::default());

        assert_eq!(engine.state.version, "life-state-v1");
        assert_eq!(engine.state.tick_count, 0);
        assert!(engine.state.emotion.valence > 0.0);
        assert!(engine.state.energy.level > 0.5);
    }

    #[test]
    fn tick_updates_state() {
        let world_dir = test_world_dir("tick");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());
        let initial_count = engine.state.tick_count;

        // Advance time by 120 seconds
        let now = engine.state.last_tick_at + Duration::seconds(120);
        let changed = engine.tick(now);

        assert!(changed);
        assert_eq!(engine.state.tick_count, initial_count + 1);
    }

    #[test]
    fn tick_skips_when_interval_not_met() {
        let world_dir = test_world_dir("skip");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

        // Only 30 seconds elapsed, interval is 60
        let now = engine.state.last_tick_at + Duration::seconds(30);
        let changed = engine.tick(now);

        assert!(!changed);
    }

    #[test]
    fn emotion_decays_during_idle_ticks() {
        let world_dir = test_world_dir("emotion_decay");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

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
    fn needs_grow_during_idle() {
        let world_dir = test_world_dir("needs_grow");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

        let curiosity_before = engine.state.needs.curiosity;
        let connection_before = engine.state.needs.connection;

        // Tick after 4 hours
        let now = engine.state.last_tick_at + Duration::seconds(14400);
        engine.tick(now);

        assert!(engine.state.needs.curiosity > curiosity_before);
        assert!(engine.state.needs.connection > connection_before);
    }

    #[test]
    fn interaction_satisfies_needs_and_perturbs_emotion() {
        let world_dir = test_world_dir("interaction");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

        // Make needs high
        engine.state.needs.connection = 0.8;
        engine.state.needs.expression = 0.7;

        let connection_before = engine.state.needs.connection;
        let expression_before = engine.state.needs.expression;

        engine.record_interaction(Utc::now());

        assert!(engine.state.needs.connection < connection_before);
        assert!(engine.state.needs.expression < expression_before);
        assert!(engine.state.last_interaction_at.is_some());
    }

    #[test]
    fn life_state_persists_across_engine_instances() {
        let world_dir = test_world_dir("persist");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

        engine.state.emotion.valence = 0.5;
        engine.state.needs.curiosity = 0.7;
        engine.state.tick_count = 42;

        // Tick to trigger persistence
        let now = engine.state.last_tick_at + Duration::seconds(120);
        engine.tick(now);

        // Create a new engine pointing at the same world dir
        let restored = LifeEngine::new(&world_dir, LifeConfig::default());
        assert!(restored.state.tick_count > 0);
        // The restored state should reflect persisted values
        assert!(restored.state.needs.curiosity > 0.0);
    }

    #[test]
    fn snapshot_contains_all_dimensions() {
        let world_dir = test_world_dir("snapshot");
        let engine = LifeEngine::new(&world_dir, LifeConfig::default());
        let snapshot = engine.snapshot();

        assert!(snapshot["needs"]["curiosity"].is_number());
        assert!(snapshot["needs"]["dominant"].is_string());
        assert!(snapshot["emotion"]["valence"].is_number());
        assert!(snapshot["emotion"]["mood"].is_string());
        assert!(snapshot["energy"]["level"].is_number());
        assert!(snapshot["energy"]["label"].is_string());
        assert!(snapshot["time"]["phase"].is_string());
        assert_eq!(snapshot["relationship"]["phase"], "acquaintance");
        assert!(snapshot["relationship"]["thresholds"].is_array());
        assert!(snapshot["version"].is_string());
    }

    #[test]
    fn seven_day_relationship_streak_persists() {
        let world_dir = test_world_dir("relationship_streak");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());
        let start = Utc::now();

        for day in 0..7 {
            engine.record_interaction(start + Duration::days(day));
        }

        let intimacy_after = engine.state.relationship.intimacy;
        let restored = LifeEngine::new(&world_dir, LifeConfig::default());

        assert!(intimacy_after > 25.0);
        assert_eq!(restored.state.relationship.interaction_streak_days, 7);
        assert!(restored
            .state
            .relationship
            .milestones
            .iter()
            .any(|milestone| {
                milestone.kind == relationship::RelationshipMilestoneKind::SevenDayStreak
            }));
    }

    #[test]
    fn relationship_milestones_create_private_memory_triggers() {
        let world_dir = test_world_dir("relationship_milestone_monologue");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

        engine.record_emotion_event(EmotionEventKind::UserCompliment);
        engine.record_emotion_event(EmotionEventKind::TaskCompleted);
        let snapshot = engine.internal_monologue_snapshot(10, Some(MonologueKind::MemoryTrigger));

        assert!(snapshot["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["trigger"] == "relationship_milestone"));
        assert!(engine.state.relationship.key_shared_memories.len() >= 2);
    }

    #[test]
    fn close_friend_relationship_changes_dialogue_style() {
        let world_dir = test_world_dir("relationship_style");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());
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
    fn record_emotion_event_perturbs_and_satisfies_needs() {
        let world_dir = test_world_dir("emotion_event");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());
        let valence_before = engine.state.emotion.valence;

        engine.record_emotion_event(EmotionEventKind::UserCompliment);

        assert!(engine.state.emotion.valence > valence_before);
    }

    #[test]
    fn compliment_creates_positive_private_reflection() {
        let world_dir = test_world_dir("compliment_monologue");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

        engine.record_emotion_event(EmotionEventKind::UserCompliment);
        let snapshot = engine.internal_monologue_snapshot(10, Some(MonologueKind::Reflection));

        assert_eq!(snapshot["private"], true);
        assert_eq!(snapshot["promoted_to_dialogue"], false);
        assert_eq!(snapshot["entries"][0]["kind"], "reflection");
        assert!(snapshot["entries"][0]["thought"]
            .as_str()
            .unwrap()
            .contains("compliment"));
    }

    #[test]
    fn long_idle_tick_creates_observation_monologue() {
        let world_dir = test_world_dir("idle_monologue");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());
        let idle_start = engine.state.last_tick_at - Duration::minutes(180);
        engine.state.last_interaction_at = Some(idle_start);
        engine.state.tick_count = 29;

        let now = engine.state.last_tick_at + Duration::minutes(5);
        engine.tick(now);

        assert!(engine
            .state
            .internal_monologue
            .entries
            .iter()
            .any(|entry| entry.kind == MonologueKind::Observation && entry.trigger == "long_idle"));
    }

    #[test]
    fn internal_monologue_respects_capacity_and_persists() {
        let world_dir = test_world_dir("monologue_capacity");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

        for index in 0..205 {
            engine.push_monologue(
                MonologueKind::Curiosity,
                format!("private thought {index}"),
                Utc::now() + Duration::milliseconds(index),
                "capacity_test",
            );
        }
        engine.save_state().expect("persist monologue");

        let restored = LifeEngine::new(&world_dir, LifeConfig::default());
        assert_eq!(restored.state.internal_monologue.entries.len(), 200);
        assert!(restored.state.internal_monologue.entries[0]
            .thought
            .contains("private thought 5"));
    }

    #[test]
    fn compliment_classifier_detects_positive_dialogue() {
        assert_eq!(
            classify_dialogue_emotion_event("谢谢你，今天做得好，真可爱"),
            Some(EmotionEventKind::UserCompliment)
        );
    }

    #[test]
    fn criticism_classifier_detects_negative_dialogue() {
        assert_eq!(
            classify_dialogue_emotion_event("这个结果太差了，bad job"),
            Some(EmotionEventKind::UserCriticism)
        );
    }

    #[test]
    fn emotion_event_records_trace_for_expression_advice() {
        let world_dir = test_world_dir("trace");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());

        engine.record_emotion_event(EmotionEventKind::TaskCompleted);
        let snapshot = engine.snapshot();

        assert_eq!(snapshot["emotion"]["last_event"]["kind"], "task_completed");
        assert!(snapshot["expression"]["dialogue_style"]
            .as_str()
            .unwrap()
            .contains("mood"));
    }

    #[test]
    fn expression_advice_maps_negative_mood_to_safe_expression() {
        let world_dir = test_world_dir("expression");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());
        engine.state.emotion.valence = -0.7;
        engine.state.emotion.arousal = 0.7;

        let snapshot = engine.snapshot();

        assert_eq!(snapshot["emotion"]["mood"], "Upset");
        assert_eq!(snapshot["expression"]["expression_id"], "angry");
        assert_eq!(snapshot["expression"]["voice_tone"], "low and careful");
    }

    #[test]
    fn rhythm_profile_shifts_dialogue_style_and_need_priority() {
        let world_dir = test_world_dir("rhythm_style");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());
        engine.state.needs.connection = 0.61;
        engine.state.needs.rest = 0.55;
        engine.state.time_context = TimeContext::from_utc_with_offset(Utc::now(), Some(30), 0);
        engine.state.time_context.phase = TimePhase::Evening;
        let evening = engine.snapshot();

        engine.state.time_context.phase = TimePhase::Night;
        let night = engine.snapshot();

        assert!(evening["expression"]["dialogue_style"]
            .as_str()
            .unwrap()
            .contains("Evening"));
        assert!(night["expression"]["dialogue_style"]
            .as_str()
            .unwrap()
            .contains("Night"));
        assert_ne!(evening["needs"]["dominant"], night["needs"]["dominant"]);
    }

    #[test]
    fn snapshot_exposes_absence_and_rhythm_context() {
        let world_dir = test_world_dir("time_snapshot");
        let mut engine = LifeEngine::new(&world_dir, LifeConfig::default());
        engine.state.last_interaction_at = Some(engine.state.last_tick_at - Duration::days(3));
        let now = engine.state.last_tick_at + Duration::minutes(2);

        engine.tick(now);
        let snapshot = engine.snapshot();

        assert_eq!(snapshot["time"]["days_since_last_interaction"], 3);
        assert_eq!(snapshot["time"]["absence"], "MultiDayAbsence");
        assert!(snapshot["time"]["rhythm"]["dialogue_tone"].is_string());
        assert!(snapshot["time"]["dialogue_context"]
            .as_str()
            .unwrap()
            .contains("meaningful"));
    }

    #[test]
    fn disabled_engine_does_not_tick() {
        let world_dir = test_world_dir("disabled");
        let mut config = LifeConfig::default();
        config.enabled = false;
        let mut engine = LifeEngine::new(&world_dir, config);

        let now = engine.state.last_tick_at + Duration::seconds(120);
        let changed = engine.tick(now);

        assert!(!changed);
    }
}
