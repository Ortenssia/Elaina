//! One immutable Companion view of the state owned by Lumos.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::state::LifeState;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompanionStateSnapshot {
    pub schema_id: String,
    pub snapshot_id: String,
    pub as_of: DateTime<Utc>,
    pub mood: String,
    pub energy_level: f64,
    pub energy_label: String,
    pub rest_need: f64,
    #[serde(default)]
    pub activity: super::activity::LifeActivity,
    pub voice_tone: String,
    pub max_motions_per_turn: u8,
}

/// A historical endpoint. Integer basis points preserve exact archive equality.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoricalLifeState {
    pub snapshot_id: String,
    pub as_of: DateTime<Utc>,
    pub mood: String,
    pub energy_basis_points: u16,
    pub energy_label: String,
    pub rest_basis_points: u16,
    pub activity: super::activity::LifeActivity,
    pub local_hour: u8,
    pub utc_offset_minutes: i32,
}

impl HistoricalLifeState {
    pub fn from_state(state: &LifeState) -> Self {
        let view = CompanionStateSnapshot::from_state(state);
        Self {
            snapshot_id: view.snapshot_id,
            as_of: view.as_of,
            mood: view.mood,
            energy_basis_points: (view.energy_level * 10000.0).round() as u16,
            energy_label: view.energy_label,
            rest_basis_points: (view.rest_need.clamp(0.0, 1.0) * 10000.0).round() as u16,
            activity: view.activity,
            local_hour: state.time_context.local_hour,
            utc_offset_minutes: state.time_context.utc_offset_minutes,
        }
    }
}

impl CompanionStateSnapshot {
    pub fn from_state(state: &LifeState) -> Self {
        let as_of = state.last_interaction_at.unwrap_or(state.last_tick_at)
            .max(state.last_tick_at)
            .max(state.resources_updated_at.unwrap_or(state.last_tick_at))
            .max(state.last_emotion_event.as_ref().map(|event| event.happened_at)
                .unwrap_or(state.last_tick_at));
        let mood = state.emotion.mood_label().to_string();
        let energy_level = state.energy.level.clamp(0.0, 1.0);
        let max_motions_per_turn = if energy_level <= 0.15
            || state.activity == super::activity::LifeActivity::Sleep { 0 }
            else if energy_level <= 0.4 || state.activity == super::activity::LifeActivity::Rest { 1 }
            else { 6 };
        let voice_tone = if energy_level <= 0.4
            || matches!(state.activity, super::activity::LifeActivity::Sleep | super::activity::LifeActivity::Rest) {
            "gentle, unhurried; preserve the current emotion".to_string()
        } else {
            super::rules::voice_tone_for_mood(&mood).to_string()
        };
        Self {
            schema_id: "elaina.companion-state.v1".into(),
            snapshot_id: format!("{}:{}:{}:{:.6}:{:.6}", as_of.to_rfc3339(),
                state.tick_count, format!("{}:{:?}", mood, state.activity), energy_level, state.needs.rest),
            as_of,
            mood,
            energy_level,
            energy_label: state.energy.label().into(),
            rest_need: state.needs.rest,
            activity: state.activity,
            voice_tone,
            max_motions_per_turn,
        }
    }

    /// The six-emotion spoken-beat vocabulary remains a compatibility adapter.
    pub fn companion_mood(&self) -> &'static str {
        match self.mood.as_str() {
            "Excited" | "Happy" | "Content" => "Happy",
            "Upset" => "Angry",
            "Sad" | "Withdrawn" => "Sulking",
            _ => "Normal",
        }
    }

    /// Fatigue limits body actions, not facial emotion or direct conversation.
    pub fn constrain_motion<'a>(&self, motion: &'a str, used: &mut u8) -> &'a str {
        if motion == "none" { return motion; }
        let quiet = matches!(motion, "nod" | "small_nod" | "head_tilt" | "look_away");
        if *used >= self.max_motions_per_turn
            || ((self.energy_level <= 0.4 || self.activity == super::activity::LifeActivity::Rest) && !quiet) {
            return "none";
        }
        *used += 1;
        motion
    }

    pub fn prompt_instruction(&self) -> String {
        format!("## 当前 Lumos 状态（本轮固定）\n{}\n\
            以上是当前角色状态，优先于历史台词和旧旅途故事中的状态描述。\n\
            情绪与精力是不同维度：开心但疲惫时仍可微笑、调皮和正常回答。\n\
            energy_label 为 Tired 或 Exhausted 时保持轻缓，不声称现在精力充沛、已经完全恢复或能够持续赶路。\n\
            不主动逐项汇报数值，不把疲惫写成悲伤，不因低精力拒绝用户正常交流。\n\
            动作预算为 max_motions_per_turn；低精力仅使用 none、nod、small_nod、head_tilt、look_away。\n\
            台词或模型输出本身不能改变这些数值。\n\n",
            serde_json::to_string(self).expect("finite Lumos projection"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_exhausted_state_preserves_emotion_and_restricts_movement() {
        let mut state = LifeState::default();
        state.emotion.valence = 0.8;
        state.emotion.arousal = 0.8;
        state.energy.level = 0.0;
        let view = CompanionStateSnapshot::from_state(&state);
        assert_eq!(view.mood, "Excited");
        assert_eq!(view.companion_mood(), "Happy");
        assert_eq!(view.energy_label, "Exhausted");
        assert_eq!(view.constrain_motion("jump", &mut 0), "none");
        assert!(view.prompt_instruction().contains("不因低精力拒绝"));
    }
}
