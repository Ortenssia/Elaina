use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::emotion::{EmotionConfig, EmotionEventKind, EmotionVector};
use super::energy::{EnergyConfig, EnergyLevel};
use super::environment::EnvironmentState;
use super::intent::LifeIntentState;
use super::internal_monologue::InternalMonologue;
use super::narrative::{LifeNarrativeState, LumosTaskQueue};
use super::needs::{NeedConfig, NeedVector};
use super::relationship::RelationshipModel;
use super::time_awareness::TimeContext;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeEventRecord {
    pub kind: EmotionEventKind,
    pub happened_at: DateTime<Utc>,
    pub effect: String,
}

/// A fictional travel continuation for time that passed while the runtime was
/// absent. This is narrative interpolation, not an observed event log.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OfflineTravelBridge {
    pub last_observed_at: DateTime<Utc>,
    pub resumed_at: DateTime<Utc>,
    pub scene: OfflineTravelScene,
    #[serde(default)]
    pub friend_thread: Option<OfflineFriendThread>,
    #[serde(default)]
    pub story: Option<OfflineStory>,
    #[serde(default)]
    pub endpoint: Option<super::presentation::HistoricalLifeState>,
    #[serde(default)]
    pub activity_timeline: Option<super::activity::ActivityTimeline>,
}

/// A bounded, model-inferred outline of possible travel during an unobserved
/// interval. It is fictional continuity, never a log of executed actions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OfflineStory {
    pub premise: String,
    pub beats: Vec<String>,
    pub lingering_thought: String,
    #[serde(default)]
    pub based_on_chat_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OfflineFriendThread {
    SayaLetter,
    SayaEncounter,
    FranReply,
}

impl OfflineFriendThread {
    pub fn hint(self) -> &'static str {
        match self {
            Self::SayaLetter => "沙耶寄来一封热情的信，信纸边角还画了小小的星星；伊蕾娜读完后笑着把它收进旅行包",
            Self::SayaEncounter => {
                "伊蕾娜与沙耶在路上短暂重逢，沙耶兴冲冲地聊起近况，两人道别后又各自继续旅程；地点尚未设定"
            }
            Self::FranReply => {
                "芙兰老师回了一封措辞简短的信，叮嘱伊蕾娜别逞强；伊蕾娜把它夹在旅行日记里"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OfflineTravelScene {
    RoadsidePause,
    EveningStop,
    MorningDeparture,
    LongJourney,
}

impl OfflineTravelScene {
    /// Short chapter label for archived journey pages.
    pub fn label(self) -> &'static str {
        match self {
            Self::RoadsidePause => "路旁小憩",
            Self::EveningStop => "傍晚歇脚",
            Self::MorningDeparture => "清晨启程",
            Self::LongJourney => "漫长旅途",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::RoadsidePause => "沿途停步片刻，记下路上的小见闻，然后继续赶路",
            Self::EveningStop => "天色暗下来后结束一段旅程，找地方歇脚并整理旅行笔记",
            Self::MorningDeparture => "休息过后重新启程，留意下一段路的方向",
            Self::LongJourney => "几日间辗转在路上，时而赶路、时而休息；具体地点与际遇尚未记录",
        }
    }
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
    pub activity: super::activity::LifeActivity,
    #[serde(default)]
    pub resources_updated_at: Option<DateTime<Utc>>,
    /// Bounded retry identities; assistant responses and beats never charge energy.
    #[serde(default)]
    pub accounted_dialogue_turns: Vec<String>,
    #[serde(default)]
    pub offline_travel_bridge: Option<OfflineTravelBridge>,
    #[serde(default)]
    pub last_emotion_event: Option<LifeEventRecord>,
    #[serde(default)]
    pub internal_monologue: InternalMonologue,
    #[serde(default)]
    pub relationship: RelationshipModel,
    #[serde(default)]
    pub intents: LifeIntentState,
    #[serde(default)]
    pub narrative: LifeNarrativeState,
    #[serde(default)]
    pub environment: EnvironmentState,
    #[serde(default)]
    pub lumos_task_queue: LumosTaskQueue,
    /// One-shot cue set when the user interrupts during playback/reveal.
    /// Consumed by the next dialogue prompt to allow natural acknowledgment.
    /// Expired after use.
    #[serde(default)]
    pub interruption_cue: Option<InterruptionCue>,
    /// Persistent recent direct-interruption history used for policy escalation.
    /// This is separate from the one-shot cue, which is consumed by dialogue.
    #[serde(default)]
    pub recent_interruption: Option<RecentInterruption>,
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
            activity: super::activity::LifeActivity::default(),
            resources_updated_at: None,
            accounted_dialogue_turns: Vec::new(),
            offline_travel_bridge: None,
            last_emotion_event: None,
            internal_monologue: InternalMonologue::default(),
            relationship: RelationshipModel::default(),
            intents: LifeIntentState::default(),
            narrative: LifeNarrativeState::default(),
            environment: EnvironmentState::default(),
            lumos_task_queue: LumosTaskQueue::default(),
            interruption_cue: None,
            recent_interruption: None,
        }
    }
}

/// One-shot cue set when the user interrupts during playback/reveal.
/// Consumed by the next dialogue prompt to allow natural acknowledgment.
/// Expired after use.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterruptionCue {
    /// When the interruption happened.
    pub timestamp: DateTime<Utc>,
    /// The character's mood at the time of interruption.
    pub mood_at_interruption: String,
    /// The relationship phase at the time of interruption.
    pub relationship_phase: String,
    /// Running count of interruptions within the last 60 seconds (for escalation).
    #[serde(default)]
    pub consecutive_count: u32,
    #[serde(default)]
    pub played_ratio: f64,
    #[serde(default)]
    pub intimacy_loss: f64,
    #[serde(default)]
    pub trust_loss: f64,
    #[serde(default)]
    pub turn_id: Option<String>,
    #[serde(default)]
    pub speech_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentInterruption {
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub consecutive_count: u32,
}

/// Configuration for the Lumos Engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifeConfig {
    pub emotion: EmotionConfig,
    pub need: NeedConfig,
    pub energy: EnergyConfig,
    #[serde(default)]
    pub clock: super::activity::LifeClock,
    /// Whether the Lumos engine is active.
    pub enabled: bool,
    /// Minimum seconds between ticks.
    pub tick_interval_seconds: u64,
    /// The local hour of the day when diary generation is triggered.
    #[serde(default = "default_diary_hour")]
    pub diary_generation_hour: u32,
    #[serde(default = "default_diary_retention_months")]
    pub diary_retention_months: u32,
}

fn default_diary_hour() -> u32 {
    21
}

fn default_diary_retention_months() -> u32 {
    12
}

impl Default for LifeConfig {
    fn default() -> Self {
        Self {
            emotion: EmotionConfig::default(),
            need: NeedConfig::default(),
            energy: EnergyConfig::default(),
            clock: super::activity::LifeClock::default(),
            enabled: true,
            tick_interval_seconds: 60,
            diary_generation_hour: 21,
            diary_retention_months: 12,
        }
    }
}
