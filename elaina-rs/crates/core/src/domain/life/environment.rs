use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserPresence {
    Active,    // Input in the last 60s
    Passive,   // No input in last 60s but screen on (idle < 5m)
    Away,      // No input in last 5m (idle >= 5m)
    Returning, // Transition state: was Away, but input just resumed
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityPatterns {
    pub hourly_active_ticks: Vec<u32>, // 24 entries mapping to hours 0-23
    pub total_observed_ticks: u32,
}

impl Default for ActivityPatterns {
    fn default() -> Self {
        Self {
            hourly_active_ticks: vec![0; 24],
            total_observed_ticks: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentState {
    pub presence: UserPresence,
    pub last_active_at: DateTime<Utc>,
    pub screen_context: Option<String>,
    pub permission_granted: bool,
    pub activity_patterns: ActivityPatterns,
}

impl Default for EnvironmentState {
    fn default() -> Self {
        Self {
            presence: UserPresence::Active,
            last_active_at: Utc::now(),
            screen_context: None,
            permission_granted: false,
            activity_patterns: ActivityPatterns::default(),
        }
    }
}
