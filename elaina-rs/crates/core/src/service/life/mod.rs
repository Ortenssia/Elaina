// Life Simulation Engine — gives Elaina an evolving internal state.
//
// Architecture:
//   LifeEngine owns LifeState (needs, emotion, energy, time_context).
//   Each tick: update time → decay emotion → grow needs → update energy.
//   External events (dialogue, tasks, observations) perturb the state.
//   State is persisted to Characters/Elaina/World/Life/life_state.json.

pub mod emotion;
pub mod energy;
pub mod needs;
pub mod time_awareness;

use chrono::{DateTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use emotion::{EmotionConfig, EmotionEvent, EmotionEventKind, EmotionVector, standard_emotion_events};
use energy::{EnergyConfig, EnergyLevel};
use needs::{DominantNeed, NeedConfig, NeedSatisfaction, NeedSatisfactionKind, NeedVector, standard_need_satisfactions};
use time_awareness::{TimeContext, TimePhase};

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
        let state = Self::load_state(&state_path).unwrap_or_default();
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

        let elapsed_seconds = (now - self.state.last_tick_at)
            .num_seconds()
            .max(0) as f64;

        // Don't tick if not enough time has passed
        if elapsed_seconds < self.config.tick_interval_seconds as f64 {
            return false;
        }

        let minutes_since_interaction = self.state.last_interaction_at.map(|last| {
            (now - last).num_minutes().max(0)
        });

        // 1. Update time context
        self.state.time_context =
            TimeContext::from_utc(now, minutes_since_interaction);

        // 2. Decay emotion toward baseline
        self.state
            .emotion
            .decay(&self.config.emotion, elapsed_seconds);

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

        // 6. Update energy based on time of day
        self.state.energy.update(
            &self.config.energy,
            elapsed_seconds,
            now.hour() as u8,
        );

        // 7. Apply time-of-day emotion modulation
        self.apply_time_phase_emotion();

        // 8. Housekeeping
        self.state.last_tick_at = now;
        self.state.tick_count += 1;

        // 9. Persist
        if let Err(error) = self.save_state() {
            tracing::warn!("Failed to persist life state: {error}");
        }

        true
    }

    /// Record a user interaction event — resets interaction timer and satisfies needs.
    pub fn record_interaction(&mut self, now: DateTime<Utc>) {
        self.state.last_interaction_at = Some(now);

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
        if let Some(event) = self.emotion_events.iter().find(|e| e.kind == kind).cloned() {
            self.apply_emotion_event(
                &event,
                Utc::now(),
                effect_label_for_emotion_event(kind),
            );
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
                "dominant": format!("{:?}", self.state.needs.dominant()),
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
                "minutes_since_last_interaction": self.state.time_context.minutes_since_last_interaction,
                "description": self.state.time_context.description(),
            },
            "expression": self.expression_advice(),
        })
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
                self.apply_emotion_event(
                    &event,
                    Utc::now(),
                    "night rhythm reduced arousal",
                );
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
                self.apply_emotion_event(
                    &event,
                    Utc::now(),
                    "morning rhythm raised alertness",
                );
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
        let need = self.state.needs.dominant();
        serde_json::json!({
            "mood": mood,
            "expression_id": expression_id,
            "motion_group": format!("mood_{}", mood.to_ascii_lowercase()),
            "voice_tone": voice_tone,
            "dialogue_style": dialogue_style_for_state(mood, need, self.state.energy.label(), self.state.time_context.phase),
            "need_hint": self.state.needs.behavioral_hint(),
            "trace": {
                "emotion_event": self.state.last_emotion_event,
                "dominant_need": format!("{:?}", need),
                "energy": self.state.energy.label(),
                "time_phase": format!("{:?}", self.state.time_context.phase),
            }
        })
    }

    fn save_state(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.state)
            .map_err(|e| format!("serialize life state: {e}"))?;
        if let Some(parent) = self.state_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create life dir: {e}"))?;
        }
        std::fs::write(&self.state_path, json)
            .map_err(|e| format!("write life state: {e}"))?;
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
        "谢谢", "辛苦", "真棒", "厉害", "可爱", "喜欢你", "爱你", "做得好", "thank", "great",
        "good job", "well done", "cute", "love you",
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
    phase: TimePhase,
) -> String {
    let need_hint = match need {
        DominantNeed::Curiosity => "ask one grounded question",
        DominantNeed::Expression => "share a brief thought",
        DominantNeed::Connection => "show gentle interest in the user",
        DominantNeed::Rest => "keep responses quiet and low-effort",
    };
    format!(
        "{} mood; {}; {}; {}",
        mood,
        need_hint,
        energy,
        phase.dialogue_tone()
    )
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
        assert!(snapshot["version"].is_string());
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
