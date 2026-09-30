// Need/Drive model for Elaina's internal state.
// Four core drives that deplete and satisfy over time,
// producing behavioral hints about what the character "wants."

use serde::{Deserialize, Serialize};

/// Four core drives that govern the character's internal motivation.
///
/// Each need ranges from 0.0 (fully satisfied) to 1.0 (urgently needed).
/// Needs grow over time (deprivation) and are reduced by satisfaction events.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct NeedVector {
    /// Desire to explore, learn, ask questions, browse the web.
    pub curiosity: f64,
    /// Desire to share thoughts, write, speak, express oneself.
    pub expression: f64,
    /// Desire to interact with and feel connected to the user.
    pub connection: f64,
    /// Desire to be quiet, passive, low-energy (need for rest).
    pub rest: f64,
}

impl Default for NeedVector {
    fn default() -> Self {
        Self {
            curiosity: 0.3,
            expression: 0.2,
            connection: 0.1, // starts low — connection builds with interaction
            rest: 0.1,       // starts rested
        }
    }
}

/// Configuration for need dynamics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeedConfig {
    /// Per-second growth rate for each need (how fast deprivation builds).
    /// curiosity_growth: 0.00003 ≈ fully deprived in ~9 hours.
    pub curiosity_growth_per_second: f64,
    pub expression_growth_per_second: f64,
    pub connection_growth_per_second: f64,
    pub rest_growth_per_second: f64,
    /// Maximum value any need can reach.
    pub max_need: f64,
}

impl Default for NeedConfig {
    fn default() -> Self {
        Self {
            curiosity_growth_per_second: 0.00003,
            expression_growth_per_second: 0.000025,
            connection_growth_per_second: 0.00004, // connection builds faster
            rest_growth_per_second: 0.015 / 3600.0, // active rest urgency grows 1.5% per hour
            max_need: 1.0,
        }
    }
}

/// An event that satisfies (reduces) specific needs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeedSatisfaction {
    pub kind: NeedSatisfactionKind,
    /// How much to reduce each need (0.0–1.0).
    pub curiosity_reduction: f64,
    pub expression_reduction: f64,
    pub connection_reduction: f64,
    pub rest_reduction: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedSatisfactionKind {
    DialogueExchange,
    UserCompliment,
    TaskCompleted,
    WebBrowsing,
    WritingDiary,
    IdleRest,
    Observation,
    ProactiveGreeting,
    LongConversation,
}

impl NeedVector {
    /// Grow needs over elapsed time (deprivation).
    pub fn grow(&mut self, config: &NeedConfig, elapsed_seconds: f64) {
        self.curiosity = (self.curiosity + config.curiosity_growth_per_second * elapsed_seconds)
            .min(config.max_need);
        self.expression = (self.expression + config.expression_growth_per_second * elapsed_seconds)
            .min(config.max_need);
        self.connection = (self.connection + config.connection_growth_per_second * elapsed_seconds)
            .min(config.max_need);
        self.rest =
            (self.rest + config.rest_growth_per_second * elapsed_seconds).min(config.max_need);
    }

    /// Satisfy needs (reduce toward 0.0).
    pub fn satisfy(&mut self, event: &NeedSatisfaction) {
        self.curiosity = (self.curiosity - event.curiosity_reduction).max(0.0);
        self.expression = (self.expression - event.expression_reduction).max(0.0);
        self.connection = (self.connection - event.connection_reduction).max(0.0);
        self.rest = (self.rest - event.rest_reduction).max(0.0);
    }

    /// The dominant need — which one is most urgent right now.
    pub fn dominant(&self) -> DominantNeed {
        let needs = [
            ("curiosity", self.curiosity),
            ("expression", self.expression),
            ("connection", self.connection),
            ("rest", self.rest),
        ];
        let (label, _value) = needs
            .iter()
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(&("rest", 0.0));

        match *label {
            "curiosity" => DominantNeed::Curiosity,
            "expression" => DominantNeed::Expression,
            "connection" => DominantNeed::Connection,
            _ => DominantNeed::Rest,
        }
    }

    /// Behavioral hint derived from the current need state.
    pub fn behavioral_hint(&self) -> &'static str {
        match self.dominant() {
            DominantNeed::Curiosity if self.curiosity > 0.6 => {
                "curious: wants to explore, ask questions, or browse"
            }
            DominantNeed::Expression if self.expression > 0.6 => {
                "expressive: wants to share thoughts or write"
            }
            DominantNeed::Connection if self.connection > 0.6 => {
                "connecting: wants to interact and feel close"
            }
            DominantNeed::Rest if self.rest > 0.6 => "tired: prefers quiet, passive presence",
            DominantNeed::Curiosity => "mildly curious",
            DominantNeed::Expression => "mildly expressive",
            DominantNeed::Connection => "open to connection",
            DominantNeed::Rest => "rested and available",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DominantNeed {
    Curiosity,
    Expression,
    Connection,
    Rest,
}

/// Standard need satisfaction events.
pub fn standard_need_satisfactions() -> Vec<NeedSatisfaction> {
    vec![
        NeedSatisfaction {
            kind: NeedSatisfactionKind::DialogueExchange,
            curiosity_reduction: 0.05,
            expression_reduction: 0.10,
            connection_reduction: 0.15,
            rest_reduction: 0.0,
        },
        NeedSatisfaction {
            kind: NeedSatisfactionKind::UserCompliment,
            curiosity_reduction: 0.0,
            expression_reduction: 0.10,
            connection_reduction: 0.20,
            rest_reduction: 0.0,
        },
        NeedSatisfaction {
            kind: NeedSatisfactionKind::TaskCompleted,
            curiosity_reduction: 0.10,
            expression_reduction: 0.05,
            connection_reduction: 0.05,
            rest_reduction: 0.0,
        },
        NeedSatisfaction {
            kind: NeedSatisfactionKind::WebBrowsing,
            curiosity_reduction: 0.20,
            expression_reduction: 0.0,
            connection_reduction: 0.0,
            rest_reduction: 0.0,
        },
        NeedSatisfaction {
            kind: NeedSatisfactionKind::WritingDiary,
            curiosity_reduction: 0.0,
            expression_reduction: 0.20,
            connection_reduction: 0.0,
            rest_reduction: 0.0,
        },
        NeedSatisfaction {
            kind: NeedSatisfactionKind::IdleRest,
            curiosity_reduction: 0.0,
            expression_reduction: 0.0,
            connection_reduction: 0.0,
            rest_reduction: 0.15,
        },
        NeedSatisfaction {
            kind: NeedSatisfactionKind::Observation,
            curiosity_reduction: 0.10,
            expression_reduction: 0.0,
            connection_reduction: 0.0,
            rest_reduction: 0.0,
        },
        NeedSatisfaction {
            kind: NeedSatisfactionKind::ProactiveGreeting,
            curiosity_reduction: 0.0,
            expression_reduction: 0.10,
            connection_reduction: 0.10,
            rest_reduction: 0.0,
        },
        NeedSatisfaction {
            kind: NeedSatisfactionKind::LongConversation,
            curiosity_reduction: 0.10,
            expression_reduction: 0.20,
            connection_reduction: 0.25,
            rest_reduction: 0.0,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

}
