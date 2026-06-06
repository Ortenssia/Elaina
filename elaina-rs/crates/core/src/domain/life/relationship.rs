use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationshipModel {
    pub intimacy: f64,
    pub trust: f64,
    pub shared_experience_count: u32,
    #[serde(default)]
    pub interaction_density_today: u32,
    pub interaction_streak_days: u32,
    pub longest_interaction_streak_days: u32,
    pub last_interaction_date: Option<NaiveDate>,
    pub phase: RelationshipPhase,
    pub key_shared_memories: Vec<RelationshipMemory>,
    pub milestones: Vec<RelationshipMilestone>,
}

impl Default for RelationshipModel {
    fn default() -> Self {
        let mut model = Self {
            intimacy: 20.0,
            trust: 25.0,
            shared_experience_count: 0,
            interaction_density_today: 0,
            interaction_streak_days: 0,
            longest_interaction_streak_days: 0,
            last_interaction_date: None,
            phase: RelationshipPhase::Acquaintance,
            key_shared_memories: Vec::new(),
            milestones: Vec::new(),
        };
        model.refresh_phase();
        model
    }
}

impl RelationshipModel {
    pub fn record_interaction(&mut self, now: DateTime<Utc>) -> Vec<RelationshipMilestone> {
        self.update_streak(now.date_naive());
        self.intimacy = (self.intimacy + 0.9).min(100.0);
        self.trust = (self.trust + 0.25).min(100.0);
        self.shared_experience_count = self.shared_experience_count.saturating_add(1);
        self.refresh_phase();
        let mut milestones = self.detect_streak_milestones(now);
        if self.interaction_density_today >= 6 {
            milestones.extend(self.add_milestone_once(
                RelationshipMilestoneKind::FirstLongConversation,
                "First long conversation",
                "A dense conversation became the first long shared exchange.",
                now,
            ));
        }
        milestones
    }

    pub fn record_compliment(&mut self, now: DateTime<Utc>) -> Vec<RelationshipMilestone> {
        self.intimacy = (self.intimacy + 3.0).min(100.0);
        self.trust = (self.trust + 1.5).min(100.0);
        self.remember(
            "first_compliment",
            "The user offered a compliment that made the relationship warmer.",
            now,
        );
        self.refresh_phase();
        self.add_milestone_once(
            RelationshipMilestoneKind::FirstCompliment,
            "First compliment",
            "The first explicit compliment became a warm relationship marker.",
            now,
        )
        .into_iter()
        .collect()
    }

    pub fn record_shared_task(&mut self, now: DateTime<Utc>) -> Vec<RelationshipMilestone> {
        self.shared_experience_count = self.shared_experience_count.saturating_add(1);
        self.intimacy = (self.intimacy + 1.4).min(100.0);
        self.trust = (self.trust + 2.4).min(100.0);
        self.remember(
            "first_shared_task",
            "A shared task was completed reliably together.",
            now,
        );
        self.refresh_phase();
        self.add_milestone_once(
            RelationshipMilestoneKind::FirstSharedTask,
            "First shared task",
            "Completing a task together raised trust and shared history.",
            now,
        )
        .into_iter()
        .collect()
    }

    pub fn record_task_failure(&mut self) {
        self.trust = (self.trust - 1.8).max(0.0);
        self.refresh_phase();
    }

    pub fn apply_interruption_impact(&mut self, intimacy_loss: f64, trust_loss: f64) {
        self.intimacy = (self.intimacy - intimacy_loss.max(0.0)).max(0.0);
        self.trust = (self.trust - trust_loss.max(0.0)).max(0.0);
        self.refresh_phase();
    }

    pub fn force_metrics_for_test(&mut self, intimacy: f64, trust: f64) {
        self.intimacy = intimacy.clamp(0.0, 100.0);
        self.trust = trust.clamp(0.0, 100.0);
        self.refresh_phase();
    }

    pub fn normalize_after_load(&mut self) {
        self.refresh_phase();
        if self.key_shared_memories.len() > 12 {
            let overflow = self.key_shared_memories.len() - 12;
            self.key_shared_memories.drain(0..overflow);
        }
    }

    pub fn behavior_profile(&self) -> RelationshipBehaviorProfile {
        self.phase.behavior_profile()
    }

    pub fn thresholds() -> Vec<RelationshipThreshold> {
        vec![
            RelationshipThreshold {
                phase: RelationshipPhase::Stranger,
                min_score: 0.0,
                description: "Reserved fallback for unknown or reset relationship state.",
            },
            RelationshipThreshold {
                phase: RelationshipPhase::Acquaintance,
                min_score: 5.0,
                description: "Default fresh Elaina state: she already knows the user exists.",
            },
            RelationshipThreshold {
                phase: RelationshipPhase::Companion,
                min_score: 32.0,
                description: "Regular interaction and reliability make her noticeably warmer.",
            },
            RelationshipThreshold {
                phase: RelationshipPhase::CloseFriend,
                min_score: 58.0,
                description: "High intimacy and trust unlock stronger warmth and self-disclosure.",
            },
            RelationshipThreshold {
                phase: RelationshipPhase::Intimate,
                min_score: 84.0,
                description: "Deep shared history and trust support very soft, personal presence.",
            },
        ]
    }

    fn update_streak(&mut self, date: NaiveDate) {
        match self.last_interaction_date {
            None => {
                self.interaction_streak_days = 1;
                self.interaction_density_today = 1;
            }
            Some(last) if last == date => {
                self.interaction_density_today = self.interaction_density_today.saturating_add(1);
            }
            Some(last) if date.signed_duration_since(last).num_days() == 1 => {
                self.interaction_streak_days = self.interaction_streak_days.saturating_add(1);
                self.interaction_density_today = 1;
            }
            Some(last) if date > last => {
                self.interaction_streak_days = 1;
                self.interaction_density_today = 1;
            }
            Some(_) => {}
        }
        self.last_interaction_date = Some(date);
        self.longest_interaction_streak_days = self
            .longest_interaction_streak_days
            .max(self.interaction_streak_days);
    }

    fn detect_streak_milestones(&mut self, now: DateTime<Utc>) -> Vec<RelationshipMilestone> {
        let mut milestones = Vec::new();
        if self.interaction_streak_days >= 7 {
            milestones.extend(self.add_milestone_once(
                RelationshipMilestoneKind::SevenDayStreak,
                "Seven day streak",
                "Seven days of interaction made the relationship feel more continuous.",
                now,
            ));
        }
        if self.interaction_streak_days >= 30 {
            milestones.extend(self.add_milestone_once(
                RelationshipMilestoneKind::ThirtyDayStreak,
                "Thirty day streak",
                "A month-long streak became part of the shared history.",
                now,
            ));
        }
        milestones
    }

    fn add_milestone_once(
        &mut self,
        kind: RelationshipMilestoneKind,
        title: &'static str,
        description: &'static str,
        now: DateTime<Utc>,
    ) -> Option<RelationshipMilestone> {
        if self.milestones.iter().any(|m| m.kind == kind) {
            return None;
        }
        let milestone = RelationshipMilestone {
            id: format!("rel-{}-{}", kind.as_str(), now.timestamp_millis()),
            kind,
            title: title.to_string(),
            description: description.to_string(),
            occurred_at: now,
            phase_at_time: self.phase,
        };
        self.milestones.push(milestone.clone());
        Some(milestone)
    }

    fn remember(&mut self, key: &'static str, summary: &'static str, now: DateTime<Utc>) {
        if self
            .key_shared_memories
            .iter()
            .any(|memory| memory.key == key)
        {
            return;
        }
        self.key_shared_memories.push(RelationshipMemory {
            key: key.to_string(),
            summary: summary.to_string(),
            created_at: now,
        });
        if self.key_shared_memories.len() > 12 {
            self.key_shared_memories.remove(0);
        }
    }

    fn refresh_phase(&mut self) {
        self.phase = RelationshipPhase::from_score(self.relationship_score());
    }

    fn relationship_score(&self) -> f64 {
        (self.intimacy * 0.55)
            + (self.trust * 0.35)
            + ((self.shared_experience_count as f64).min(30.0) * 0.1)
            + ((self.longest_interaction_streak_days as f64).min(30.0) * 0.4)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipPhase {
    Stranger,
    Acquaintance,
    Companion,
    CloseFriend,
    Intimate,
}

impl RelationshipPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Stranger => "stranger",
            Self::Acquaintance => "acquaintance",
            Self::Companion => "companion",
            Self::CloseFriend => "close_friend",
            Self::Intimate => "intimate",
        }
    }

    pub fn from_score(score: f64) -> Self {
        if score >= 84.0 {
            Self::Intimate
        } else if score >= 58.0 {
            Self::CloseFriend
        } else if score >= 32.0 {
            Self::Companion
        } else if score >= 5.0 {
            Self::Acquaintance
        } else {
            Self::Stranger
        }
    }

    pub fn behavior_profile(&self) -> RelationshipBehaviorProfile {
        match self {
            Self::Stranger => RelationshipBehaviorProfile {
                warmth: 0.25,
                proactive_weight_multiplier: 0.5,
                self_disclosure: "minimal",
                teasing_allowed: false,
                physical_distance: "far",
                expression_bias: "reserved",
                dialogue_modifier: "keep extra distance and avoid assumptions",
            },
            Self::Acquaintance => RelationshipBehaviorProfile {
                warmth: 0.45,
                proactive_weight_multiplier: 0.8,
                self_disclosure: "light",
                teasing_allowed: false,
                physical_distance: "polite",
                expression_bias: "calm",
                dialogue_modifier: "warm but measured; gentle curiosity is safe",
            },
            Self::Companion => RelationshipBehaviorProfile {
                warmth: 0.65,
                proactive_weight_multiplier: 1.0,
                self_disclosure: "moderate",
                teasing_allowed: true,
                physical_distance: "near",
                expression_bias: "soft_smile",
                dialogue_modifier: "more familiar and companionable",
            },
            Self::CloseFriend => RelationshipBehaviorProfile {
                warmth: 0.82,
                proactive_weight_multiplier: 1.25,
                self_disclosure: "open",
                teasing_allowed: true,
                physical_distance: "close",
                expression_bias: "warm_smile",
                dialogue_modifier: "warmer, more proactive, and comfortable sharing feelings",
            },
            Self::Intimate => RelationshipBehaviorProfile {
                warmth: 0.95,
                proactive_weight_multiplier: 1.45,
                self_disclosure: "deep",
                teasing_allowed: true,
                physical_distance: "very_close",
                expression_bias: "tender",
                dialogue_modifier: "very soft, personally attentive, and emotionally present",
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RelationshipBehaviorProfile {
    pub warmth: f64,
    pub proactive_weight_multiplier: f64,
    pub self_disclosure: &'static str,
    pub teasing_allowed: bool,
    pub physical_distance: &'static str,
    pub expression_bias: &'static str,
    pub dialogue_modifier: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationshipThreshold {
    pub phase: RelationshipPhase,
    pub min_score: f64,
    pub description: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationshipMemory {
    pub key: String,
    pub summary: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationshipMilestone {
    pub id: String,
    pub kind: RelationshipMilestoneKind,
    pub title: String,
    pub description: String,
    pub occurred_at: DateTime<Utc>,
    pub phase_at_time: RelationshipPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipMilestoneKind {
    FirstCompliment,
    FirstSharedTask,
    SevenDayStreak,
    ThirtyDayStreak,
    FirstLongConversation,
}

impl RelationshipMilestoneKind {
    fn as_str(&self) -> &'static str {
        match self {
            Self::FirstCompliment => "first_compliment",
            Self::FirstSharedTask => "first_shared_task",
            Self::SevenDayStreak => "seven_day_streak",
            Self::ThirtyDayStreak => "thirty_day_streak",
            Self::FirstLongConversation => "first_long_conversation",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn fresh_relationship_starts_at_acquaintance() {
        let model = RelationshipModel::default();
        assert_eq!(model.phase, RelationshipPhase::Acquaintance);
    }

    #[test]
    fn seven_days_advances_relationship_measurably() {
        let mut model = RelationshipModel::default();
        let start = Utc::now();
        for day in 0..7 {
            model.record_interaction(start + Duration::days(day));
        }

        assert!(model.intimacy > 25.0);
        assert_eq!(model.interaction_streak_days, 7);
        assert!(model.trust > 26.0);
        assert!(model
            .milestones
            .iter()
            .any(|m| m.kind == RelationshipMilestoneKind::SevenDayStreak));
    }

    #[test]
    fn dense_same_day_interaction_creates_long_conversation_milestone() {
        let mut model = RelationshipModel::default();
        let start = Utc::now();
        for turn in 0..6 {
            model.record_interaction(start + Duration::minutes(turn));
        }

        assert_eq!(model.interaction_density_today, 6);
        assert!(model
            .milestones
            .iter()
            .any(|m| m.kind == RelationshipMilestoneKind::FirstLongConversation));
    }

    #[test]
    fn close_friend_profile_is_warmer_and_more_proactive() {
        let acquaintance = RelationshipPhase::Acquaintance.behavior_profile();
        let close_friend = RelationshipPhase::CloseFriend.behavior_profile();

        assert!(close_friend.warmth > acquaintance.warmth);
        assert!(
            close_friend.proactive_weight_multiplier > acquaintance.proactive_weight_multiplier
        );
        assert!(close_friend.teasing_allowed);
    }

    #[test]
    fn shared_task_and_compliment_create_milestones_once() {
        let mut model = RelationshipModel::default();
        let now = Utc::now();

        let compliment = model.record_compliment(now);
        let duplicate = model.record_compliment(now + Duration::seconds(1));
        let task = model.record_shared_task(now + Duration::seconds(2));

        assert_eq!(compliment.len(), 1);
        assert!(duplicate.is_empty());
        assert_eq!(task.len(), 1);
        assert_eq!(model.key_shared_memories.len(), 2);
    }

    #[test]
    fn interruption_impact_penalizes_intimacy_and_trust() {
        let mut model = RelationshipModel::default();
        let initial_intimacy = model.intimacy;
        let initial_trust = model.trust;

        model.apply_interruption_impact(0.3, 0.1);

        assert_eq!(model.intimacy, initial_intimacy - 0.3);
        assert_eq!(model.trust, initial_trust - 0.1);
    }
}
