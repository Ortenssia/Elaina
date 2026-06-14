use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use super::{needs::DominantNeed, time_awareness::TimePhase, LifeState};

pub const DEFAULT_INTENT_HISTORY_CAPACITY: usize = 80;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeIntentState {
    pub version: String,
    pub active: Vec<LifeIntent>,
    pub history: Vec<LifeIntentHistoryEntry>,
    pub max_history: usize,
    #[serde(default)]
    pub acknowledged_relationship_milestone_ids: Vec<String>,
}

impl Default for LifeIntentState {
    fn default() -> Self {
        Self {
            version: "life-intents-v1".into(),
            active: Vec::new(),
            history: Vec::new(),
            max_history: DEFAULT_INTENT_HISTORY_CAPACITY,
            acknowledged_relationship_milestone_ids: Vec::new(),
        }
    }
}

impl LifeIntentState {
    pub fn enforce_capacity(&mut self) {
        if self.max_history == 0 {
            self.max_history = DEFAULT_INTENT_HISTORY_CAPACITY;
        }
        if self.history.len() > self.max_history {
            let overflow = self.history.len() - self.max_history;
            self.history.drain(0..overflow);
        }
    }

    pub fn tick(&mut self, state: &LifeState, now: DateTime<Utc>) -> Vec<LifeIntent> {
        let expired = self.expire_due(now);
        self.add_relationship_milestone_acknowledgement(state, now);
        for candidate in evaluate_life_intents(state, now) {
            if self
                .active
                .iter()
                .any(|intent| intent.kind == candidate.kind && !intent.status.is_terminal())
            {
                continue;
            }
            self.active.push(candidate);
        }
        self.active.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then(left.id.cmp(&right.id))
        });
        self.enforce_capacity();
        expired
    }

    fn add_relationship_milestone_acknowledgement(
        &mut self,
        state: &LifeState,
        now: DateTime<Utc>,
    ) {
        if self
            .active
            .iter()
            .any(|intent| intent.kind == LifeIntentKind::ShareThought)
        {
            return;
        }
        let Some(milestone) = state.relationship.milestones.iter().find(|milestone| {
            !self
                .acknowledged_relationship_milestone_ids
                .iter()
                .any(|id| id == &milestone.id)
        }) else {
            return;
        };
        let rhythm = state.time_context.rhythm_profile();
        self.active.push(build_intent(
            LifeIntentKind::ShareThought,
            74,
            now,
            3_600,
            SourceParts {
                mood: state.emotion.mood_label().to_string(),
                dominant_need: state.needs.dominant(),
                energy_label: state.energy.label().to_string(),
                energy_level: state.energy.level,
                time_phase: format!("{:?}", state.time_context.phase),
                rhythm_id: rhythm.id.to_string(),
                relationship_phase: state.relationship.phase.as_str().to_string(),
                reason: format!(
                    "relationship milestone '{}' permits one bounded acknowledgement",
                    milestone.id
                ),
            },
        ));
        self.acknowledged_relationship_milestone_ids
            .push(milestone.id.clone());
        if self.acknowledged_relationship_milestone_ids.len() > 32 {
            self.acknowledged_relationship_milestone_ids.remove(0);
        }
    }

    pub fn mark_queued(
        &mut self,
        intent_id: &str,
        task_id: String,
        action_plan_id: String,
        policy: String,
    ) -> bool {
        let Some(intent) = self.active.iter_mut().find(|intent| intent.id == intent_id) else {
            return false;
        };
        intent.status = LifeIntentStatus::Queued;
        intent.scheduler_task_id = Some(task_id);
        intent.action_plan_id = Some(action_plan_id);
        intent.queue_policy = Some(policy);
        true
    }

    pub fn mark_suppressed(&mut self, intent_id: &str, mode: &str, now: DateTime<Utc>) -> bool {
        let Some(position) = self.active.iter().position(|intent| intent.id == intent_id) else {
            return false;
        };
        let mut intent = self.active.remove(position);
        intent.status = LifeIntentStatus::Suppressed;
        intent.queue_policy = Some(format!("suppressed_by_{mode}"));
        self.push_history(intent, now, "suppressed_by_mode");
        true
    }

    pub fn mark_task_outcome(
        &mut self,
        task_id: &str,
        status: LifeIntentStatus,
        now: DateTime<Utc>,
    ) -> bool {
        let Some(position) = self
            .active
            .iter()
            .position(|intent| intent.scheduler_task_id.as_deref() == Some(task_id))
        else {
            return false;
        };
        let mut intent = self.active.remove(position);
        intent.status = status;
        self.push_history(intent, now, "task_outcome");
        true
    }

    pub fn mark_reconciliation_failed(
        &mut self,
        intent_id: &str,
        now: DateTime<Utc>,
        reason: &str,
    ) -> bool {
        let Some(position) = self.active.iter().position(|intent| intent.id == intent_id) else {
            return false;
        };
        let mut intent = self.active.remove(position);
        intent.status = LifeIntentStatus::Failed;
        intent.queue_policy = Some(reason.to_string());
        self.push_history(intent, now, "restart_reconciliation");
        true
    }

    pub fn snapshot(&self, limit: usize) -> serde_json::Value {
        let history: Vec<_> = self.history.iter().rev().take(limit).cloned().collect();
        serde_json::json!({
            "version": self.version,
            "active": self.active,
            "history": history,
            "max_history": self.max_history,
            "total_history": self.history.len(),
        })
    }

    fn expire_due(&mut self, now: DateTime<Utc>) -> Vec<LifeIntent> {
        let mut expired = Vec::new();
        let mut index = 0;
        while index < self.active.len() {
            if self.active[index].expires_at <= now {
                let mut intent = self.active.remove(index);
                intent.status = LifeIntentStatus::Expired;
                expired.push(intent.clone());
                self.push_history(intent, now, "ttl_expired");
            } else {
                index += 1;
            }
        }
        expired
    }

    fn push_history(&mut self, intent: LifeIntent, resolved_at: DateTime<Utc>, reason: &str) {
        self.history.push(LifeIntentHistoryEntry {
            intent,
            resolved_at,
            reason: reason.to_string(),
        });
        self.enforce_capacity();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeIntent {
    pub id: String,
    pub kind: LifeIntentKind,
    pub priority: i32,
    pub source_state: LifeIntentSourceState,
    pub suggested_action: SuggestedLifeAction,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub ttl_seconds: i64,
    pub status: LifeIntentStatus,
    #[serde(default)]
    pub scheduler_task_id: Option<String>,
    #[serde(default)]
    pub action_plan_id: Option<String>,
    #[serde(default)]
    pub queue_policy: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifeIntentKind {
    Greet,
    AskQuestion,
    ShareThought,
    SuggestActivity,
    CheckOnUser,
    ExploreInterest,
    Rest,
}

impl LifeIntentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Greet => "greet",
            Self::AskQuestion => "ask_question",
            Self::ShareThought => "share_thought",
            Self::SuggestActivity => "suggest_activity",
            Self::CheckOnUser => "check_on_user",
            Self::ExploreInterest => "explore_interest",
            Self::Rest => "rest",
        }
    }

    /// Parse a kind from its snake_case wire form. Unknown values resolve
    /// to `Rest` so a malformed caller is treated as "do not research"
    /// rather than accidentally widening eligibility.
    pub fn from_wire(value: &str) -> Self {
        match value {
            "greet" => Self::Greet,
            "ask_question" => Self::AskQuestion,
            "share_thought" => Self::ShareThought,
            "suggest_activity" => Self::SuggestActivity,
            "check_on_user" => Self::CheckOnUser,
            "explore_interest" => Self::ExploreInterest,
            _ => Self::Rest,
        }
    }

    /// Whether this intent kind is eligible for bounded proactive web
    /// research (see
    /// `Docs/programs/PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md`).
    ///
    /// Only topic-opening intents may use research: `ask_question`,
    /// `share_thought`, `suggest_activity`, and `explore_interest`.
    /// `greet`, `check_on_user`, and `rest` must never use web research
    /// — greetings/check-ins must stay local and immediate, and rest
    /// must not trigger any proactive work.
    pub fn is_eligible_for_proactive_research(self) -> bool {
        matches!(
            self,
            Self::AskQuestion | Self::ShareThought | Self::SuggestActivity | Self::ExploreInterest
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifeIntentStatus {
    Pending,
    Queued,
    Executed,
    Expired,
    Suppressed,
    Failed,
}

impl LifeIntentStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Executed | Self::Expired | Self::Suppressed | Self::Failed
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestedLifeAction {
    pub title: String,
    pub dialogue_seed: String,
    pub auto_execute_hint: bool,
    pub requires_user_attention: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeIntentSourceState {
    pub mood: String,
    pub dominant_need: String,
    pub energy_label: String,
    pub energy_level: f64,
    pub time_phase: String,
    pub rhythm_id: String,
    pub relationship_phase: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeIntentHistoryEntry {
    pub intent: LifeIntent,
    pub resolved_at: DateTime<Utc>,
    pub reason: String,
}

pub fn evaluate_life_intents(state: &LifeState, now: DateTime<Utc>) -> Vec<LifeIntent> {
    let mut intents = Vec::new();
    let rhythm = state.time_context.rhythm_profile();
    let mood = state.emotion.mood_label().to_string();
    let dominant_need = state.needs.dominant();
    let energy_label = state.energy.label().to_string();
    let relationship_phase = state.relationship.phase.as_str().to_string();

    if state.energy.level < 0.28
        && matches!(
            state.time_context.phase,
            TimePhase::Evening | TimePhase::Night
        )
    {
        intents.push(build_intent(
            LifeIntentKind::Rest,
            96,
            now,
            1_800,
            SourceParts {
                mood,
                dominant_need,
                energy_label,
                energy_level: state.energy.level,
                time_phase: format!("{:?}", state.time_context.phase),
                rhythm_id: rhythm.id.to_string(),
                relationship_phase,
                reason: "low energy during evening/night suppresses other intentions".into(),
            },
        ));
        return intents;
    }

    let idle_minutes = state
        .time_context
        .minutes_since_last_interaction
        .unwrap_or_else(|| {
            state
                .last_interaction_at
                .map(|last| (now - last).num_minutes().max(0))
                .unwrap_or(0)
        });
    let days_away = state.time_context.days_since_last_interaction.unwrap_or(0);
    if state.environment.presence == super::environment::UserPresence::Returning
        && state.energy.level > 0.35
    {
        intents.push(build_intent(
            LifeIntentKind::CheckOnUser,
            88,
            now,
            900,
            SourceParts {
                mood: mood.clone(),
                dominant_need,
                energy_label: energy_label.clone(),
                energy_level: state.energy.level,
                time_phase: format!("{:?}", state.time_context.phase),
                rhythm_id: rhythm.id.to_string(),
                relationship_phase: relationship_phase.clone(),
                reason: "returning presence permits one bounded re-entry check-in".into(),
            },
        ));
    } else if days_away >= 1 {
        intents.push(build_intent(
            LifeIntentKind::CheckOnUser,
            92,
            now,
            7_200,
            SourceParts {
                mood: mood.clone(),
                dominant_need,
                energy_label: energy_label.clone(),
                energy_level: state.energy.level,
                time_phase: format!("{:?}", state.time_context.phase),
                rhythm_id: rhythm.id.to_string(),
                relationship_phase: relationship_phase.clone(),
                reason: "multi-day absence makes a careful check-in critical".into(),
            },
        ));
    } else if idle_minutes >= 120 {
        intents.push(build_intent(
            LifeIntentKind::Greet,
            72,
            now,
            3_600,
            SourceParts {
                mood: mood.clone(),
                dominant_need,
                energy_label: energy_label.clone(),
                energy_level: state.energy.level,
                time_phase: format!("{:?}", state.time_context.phase),
                rhythm_id: rhythm.id.to_string(),
                relationship_phase: relationship_phase.clone(),
                reason: "two hours of idle time created a light greeting impulse".into(),
            },
        ));
    }

    let active_time = matches!(
        state.time_context.phase,
        TimePhase::Morning | TimePhase::Afternoon | TimePhase::Evening
    );
    if state.needs.curiosity > 0.72 && active_time && state.energy.level > 0.35 {
        let kind = if state.relationship.shared_experience_count >= 8 {
            LifeIntentKind::ExploreInterest
        } else {
            LifeIntentKind::AskQuestion
        };
        intents.push(build_intent(
            kind,
            78,
            now,
            5_400,
            SourceParts {
                mood: mood.clone(),
                dominant_need,
                energy_label: energy_label.clone(),
                energy_level: state.energy.level,
                time_phase: format!("{:?}", state.time_context.phase),
                rhythm_id: rhythm.id.to_string(),
                relationship_phase: relationship_phase.clone(),
                reason: "high curiosity during active time wants a question or exploration".into(),
            },
        ));
    }

    if state.needs.expression > 0.78 && state.energy.level > 0.35 {
        let growth = state.narrative.behavior_influence();
        intents.push(build_intent(
            LifeIntentKind::ShareThought,
            66 + growth.expression_priority_bonus,
            now,
            5_400,
            SourceParts {
                mood: mood.clone(),
                dominant_need,
                energy_label: energy_label.clone(),
                energy_level: state.energy.level,
                time_phase: format!("{:?}", state.time_context.phase),
                rhythm_id: rhythm.id.to_string(),
                relationship_phase: relationship_phase.clone(),
                reason: format!(
                    "expression need is high enough to want a short thought; growth bonus={}",
                    growth.expression_priority_bonus
                ),
            },
        ));
    }

    if state.needs.connection > 0.82 && state.relationship.behavior_profile().warmth > 0.6 {
        intents.push(build_intent(
            LifeIntentKind::SuggestActivity,
            70,
            now,
            5_400,
            SourceParts {
                mood,
                dominant_need,
                energy_label,
                energy_level: state.energy.level,
                time_phase: format!("{:?}", state.time_context.phase),
                rhythm_id: rhythm.id.to_string(),
                relationship_phase,
                reason: "connection need and relationship warmth support a shared activity".into(),
            },
        ));
    }

    intents.sort_by(|left, right| {
        right
            .priority
            .cmp(&left.priority)
            .then(left.id.cmp(&right.id))
    });
    intents.truncate(3);
    intents
}

struct SourceParts {
    mood: String,
    dominant_need: DominantNeed,
    energy_label: String,
    energy_level: f64,
    time_phase: String,
    rhythm_id: String,
    relationship_phase: String,
    reason: String,
}

fn build_intent(
    kind: LifeIntentKind,
    priority: i32,
    now: DateTime<Utc>,
    ttl_seconds: i64,
    source: SourceParts,
) -> LifeIntent {
    let id = format!("intent-{}-{}", kind.as_str(), now.timestamp());
    LifeIntent {
        id,
        kind,
        priority,
        source_state: LifeIntentSourceState {
            mood: source.mood,
            dominant_need: format!("{:?}", source.dominant_need),
            energy_label: source.energy_label,
            energy_level: source.energy_level,
            time_phase: source.time_phase,
            rhythm_id: source.rhythm_id,
            relationship_phase: source.relationship_phase,
            reason: source.reason,
        },
        suggested_action: suggested_action_for_kind(kind),
        created_at: now,
        expires_at: now + Duration::seconds(ttl_seconds),
        ttl_seconds,
        status: LifeIntentStatus::Pending,
        scheduler_task_id: None,
        action_plan_id: None,
        queue_policy: None,
    }
}

fn suggested_action_for_kind(kind: LifeIntentKind) -> SuggestedLifeAction {
    match kind {
        LifeIntentKind::Greet => SuggestedLifeAction {
            title: "Offer a light greeting".into(),
            dialogue_seed: "发起一句轻量、不打扰的问候。".into(),
            auto_execute_hint: true,
            requires_user_attention: true,
        },
        LifeIntentKind::AskQuestion => SuggestedLifeAction {
            title: "Ask one grounded question".into(),
            dialogue_seed: "问一个和当前上下文或用户兴趣相关的简短问题。".into(),
            auto_execute_hint: true,
            requires_user_attention: true,
        },
        LifeIntentKind::ShareThought => SuggestedLifeAction {
            title: "Share a brief thought".into(),
            dialogue_seed: "分享一个短小的私人想法，但保持克制。".into(),
            auto_execute_hint: true,
            requires_user_attention: true,
        },
        LifeIntentKind::SuggestActivity => SuggestedLifeAction {
            title: "Suggest a shared activity".into(),
            dialogue_seed: "提出一个低负担的共同活动建议。".into(),
            auto_execute_hint: false,
            requires_user_attention: true,
        },
        LifeIntentKind::CheckOnUser => SuggestedLifeAction {
            title: "Check on the user gently".into(),
            dialogue_seed: "用户离开较久后，温柔地确认近况。".into(),
            auto_execute_hint: true,
            requires_user_attention: true,
        },
        LifeIntentKind::ExploreInterest => SuggestedLifeAction {
            title: "Explore a remembered interest".into(),
            dialogue_seed: "围绕最近的共同兴趣提出一个探索方向。".into(),
            auto_execute_hint: false,
            requires_user_attention: true,
        },
        LifeIntentKind::Rest => SuggestedLifeAction {
            title: "Rest quietly".into(),
            dialogue_seed: "不主动打扰；记录需要休息并降低主动性。".into(),
            auto_execute_hint: false,
            requires_user_attention: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn base_state(now: DateTime<Utc>) -> LifeState {
        let mut state = LifeState::default();
        state.time_context =
            super::super::time_awareness::TimeContext::from_utc_with_offset(now, Some(0), 0);
        state
    }

    #[test]
    fn two_hours_idle_generates_greeting_intent() {
        let now = Utc::now();
        let mut state = base_state(now);
        state.last_interaction_at = Some(now - Duration::hours(2));
        state.time_context =
            super::super::time_awareness::TimeContext::from_utc_local(now, Some(120));

        let intents = evaluate_life_intents(&state, now);

        assert!(intents
            .iter()
            .any(|intent| intent.kind == LifeIntentKind::Greet));
    }

    #[test]
    fn high_curiosity_active_time_generates_question_intent() {
        let now = Utc::now();
        let mut state = base_state(now);
        state.time_context.phase = TimePhase::Afternoon;
        state.needs.curiosity = 0.9;
        state.energy.level = 0.7;

        let intents = evaluate_life_intents(&state, now);

        assert!(intents.iter().any(|intent| matches!(
            intent.kind,
            LifeIntentKind::AskQuestion | LifeIntentKind::ExploreInterest
        )));
    }

    #[test]
    fn returning_presence_generates_bounded_check_in_candidate() {
        let now = Utc::now();
        let mut state = base_state(now);
        state.environment.presence = super::super::environment::UserPresence::Returning;
        state.energy.level = 0.7;

        let intents = evaluate_life_intents(&state, now);
        let check_ins: Vec<_> = intents
            .iter()
            .filter(|intent| intent.kind == LifeIntentKind::CheckOnUser)
            .collect();
        assert_eq!(check_ins.len(), 1);
        assert_eq!(check_ins[0].priority, 88);
        assert_eq!(check_ins[0].ttl_seconds, 900);
    }

    #[test]
    fn low_energy_evening_generates_only_rest_intent() {
        let now = Utc::now();
        let mut state = base_state(now);
        state.time_context.phase = TimePhase::Evening;
        state.energy.level = 0.12;
        state.needs.curiosity = 0.95;

        let intents = evaluate_life_intents(&state, now);

        assert_eq!(intents.len(), 1);
        assert_eq!(intents[0].kind, LifeIntentKind::Rest);
    }

    #[test]
    fn expired_intents_move_to_history() {
        let now = Utc::now();
        let mut state = base_state(now);
        state.last_interaction_at = Some(now - Duration::hours(2));
        state.time_context =
            super::super::time_awareness::TimeContext::from_utc_local(now, Some(120));
        let mut intent_state = LifeIntentState::default();

        intent_state.tick(&state, now);
        state.time_context =
            super::super::time_awareness::TimeContext::from_utc_local(now, Some(0));
        state.last_interaction_at = Some(now);
        intent_state.tick(&state, now + Duration::hours(2));

        assert_eq!(intent_state.history.len(), 1);
        assert_eq!(
            intent_state.history[0].intent.status,
            LifeIntentStatus::Expired
        );
    }

    #[test]
    fn intent_generation_is_deterministic_for_same_state() {
        let now = Utc::now();
        let mut state = base_state(now);
        state.time_context.phase = TimePhase::Afternoon;
        state.needs.curiosity = 0.9;
        state.energy.level = 0.7;

        let first = evaluate_life_intents(&state, now);
        let second = evaluate_life_intents(&state, now);

        assert_eq!(
            serde_json::to_value(first).unwrap(),
            serde_json::to_value(second).unwrap()
        );
    }

    #[test]
    fn relationship_milestone_produces_at_most_one_acknowledgement() {
        let now = Utc::now();
        let mut state = base_state(now);
        state.relationship.record_compliment(now);
        let mut intents = LifeIntentState::default();

        intents.tick(&state, now);
        let acknowledgement = intents
            .active
            .iter()
            .find(|intent| {
                intent
                    .source_state
                    .reason
                    .contains("relationship milestone")
            })
            .cloned()
            .unwrap();
        intents.mark_suppressed(&acknowledgement.id, "test", now);
        intents.tick(&state, now + Duration::minutes(1));

        assert_eq!(
            intents
                .history
                .iter()
                .filter(|entry| {
                    entry
                        .intent
                        .source_state
                        .reason
                        .contains("relationship milestone")
                })
                .count(),
            1
        );
        assert!(intents.active.iter().all(|intent| {
            !intent
                .source_state
                .reason
                .contains("relationship milestone")
        }));
    }

    // ── Proactive research eligibility ───────────────────────────────

    #[test]
    fn topic_opening_intents_are_eligible_for_research() {
        for kind in [
            LifeIntentKind::AskQuestion,
            LifeIntentKind::ShareThought,
            LifeIntentKind::SuggestActivity,
            LifeIntentKind::ExploreInterest,
        ] {
            assert!(
                kind.is_eligible_for_proactive_research(),
                "{:?} must be research-eligible",
                kind
            );
        }
    }

    #[test]
    fn greet_check_on_user_and_rest_are_not_research_eligible() {
        for kind in [
            LifeIntentKind::Greet,
            LifeIntentKind::CheckOnUser,
            LifeIntentKind::Rest,
        ] {
            assert!(
                !kind.is_eligible_for_proactive_research(),
                "{:?} must NOT be research-eligible",
                kind
            );
        }
    }

    #[test]
    fn kind_from_wire_round_trips_and_unknown_resolves_to_rest() {
        for kind in [
            LifeIntentKind::Greet,
            LifeIntentKind::AskQuestion,
            LifeIntentKind::ShareThought,
            LifeIntentKind::SuggestActivity,
            LifeIntentKind::CheckOnUser,
            LifeIntentKind::ExploreInterest,
            LifeIntentKind::Rest,
        ] {
            assert_eq!(LifeIntentKind::from_wire(kind.as_str()), kind);
        }
        // Unknown wire values resolve to Rest so a malformed caller is
        // treated as "do not research", never as eligible.
        assert_eq!(
            LifeIntentKind::from_wire("not_a_real_kind"),
            LifeIntentKind::Rest
        );
        assert!(!LifeIntentKind::from_wire("not_a_real_kind").is_eligible_for_proactive_research());
    }
}
