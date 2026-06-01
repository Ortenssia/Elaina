use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::emotion::{EmotionConfig, EmotionEventKind, EmotionVector};
use super::energy::{EnergyConfig, EnergyLevel};
use super::intent::LifeIntentState;
use super::internal_monologue::InternalMonologue;
use super::needs::{NeedConfig, NeedVector};
use super::relationship::RelationshipModel;
use super::time_awareness::TimeContext;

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
