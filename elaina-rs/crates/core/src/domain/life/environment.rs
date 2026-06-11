use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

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
    #[serde(default)]
    pub observed_days: Vec<String>,
    #[serde(default)]
    pub current_session_ticks: u32,
    #[serde(default)]
    pub completed_session_ticks: Vec<u32>,
}

impl Default for ActivityPatterns {
    fn default() -> Self {
        Self {
            hourly_active_ticks: vec![0; 24],
            total_observed_ticks: 0,
            observed_days: Vec::new(),
            current_session_ticks: 0,
            completed_session_ticks: Vec::new(),
        }
    }
}

impl ActivityPatterns {
    pub fn observe(&mut self, presence: UserPresence, local_hour: usize, local_date: &str) {
        if self.hourly_active_ticks.len() != 24 {
            self.hourly_active_ticks.resize(24, 0);
        }
        self.total_observed_ticks = self.total_observed_ticks.saturating_add(1);
        if !self.observed_days.iter().any(|day| day == local_date) {
            self.observed_days.push(local_date.to_string());
            if self.observed_days.len() > 14 {
                self.observed_days.remove(0);
            }
        }
        match presence {
            UserPresence::Active | UserPresence::Passive | UserPresence::Returning => {
                if local_hour < 24 {
                    self.hourly_active_ticks[local_hour] =
                        self.hourly_active_ticks[local_hour].saturating_add(1);
                }
                self.current_session_ticks = self.current_session_ticks.saturating_add(1);
            }
            UserPresence::Away => {
                if self.current_session_ticks > 0 {
                    self.completed_session_ticks
                        .push(self.current_session_ticks);
                    if self.completed_session_ticks.len() > 32 {
                        self.completed_session_ticks.remove(0);
                    }
                    self.current_session_ticks = 0;
                }
            }
        }
    }

    pub fn learned_window(&self) -> Option<LearnedActiveWindow> {
        let max_ticks = self.hourly_active_ticks.iter().copied().max().unwrap_or(0);
        if max_ticks == 0 {
            return None;
        }
        let threshold = (max_ticks / 3).max(1);
        let active_hours: Vec<usize> = self
            .hourly_active_ticks
            .iter()
            .enumerate()
            .filter_map(|(hour, ticks)| (*ticks >= threshold).then_some(hour))
            .collect();
        let start_hour = *active_hours.first()? as u8;
        let end_hour = *active_hours.last()? as u8;
        let tick_confidence = (self.total_observed_ticks as f64 / 100.0).clamp(0.0, 1.0);
        let day_confidence = (self.observed_days.len() as f64 / 7.0).clamp(0.0, 1.0);
        let average_completed = if self.completed_session_ticks.is_empty() {
            self.current_session_ticks as f64
        } else {
            self.completed_session_ticks
                .iter()
                .copied()
                .map(f64::from)
                .sum::<f64>()
                / self.completed_session_ticks.len() as f64
        };
        Some(LearnedActiveWindow {
            start_hour,
            end_hour,
            confidence: tick_confidence.min(day_confidence),
            observed_days: self.observed_days.len() as u32,
            estimated_session_minutes: average_completed.round() as u32,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnedActiveWindow {
    pub start_hour: u8,
    pub end_hour: u8,
    pub confidence: f64,
    pub observed_days: u32,
    pub estimated_session_minutes: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentSupport {
    Supported,
    Disabled,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentPolicy {
    pub support: EnvironmentSupport,
    pub presence: UserPresence,
    pub classification: Option<String>,
    pub suppress_low_priority_interruptions: bool,
    pub allow_return_check_in: bool,
    pub reason: String,
    pub learned_active_window: Option<LearnedActiveWindow>,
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

impl EnvironmentState {
    pub fn policy(&self) -> EnvironmentPolicy {
        let support = if !self.permission_granted {
            EnvironmentSupport::Disabled
        } else if cfg!(target_os = "windows") {
            EnvironmentSupport::Supported
        } else {
            EnvironmentSupport::Unsupported
        };
        let editor_focus = support == EnvironmentSupport::Supported
            && self.screen_context.as_deref() == Some("Editor")
            && matches!(self.presence, UserPresence::Active | UserPresence::Passive);
        let reason = if editor_focus {
            "editor activity suppresses low-priority proactive interruptions"
        } else if self.presence == UserPresence::Returning {
            "returning presence permits one bounded check-in candidate"
        } else {
            match support {
                EnvironmentSupport::Disabled => {
                    "environment permission is disabled; neutral policy applies"
                }
                EnvironmentSupport::Unsupported => {
                    "foreground sensing is unsupported; neutral policy applies"
                }
                EnvironmentSupport::Supported => {
                    "no environment-specific interruption rule is active"
                }
            }
        };
        EnvironmentPolicy {
            support,
            presence: self.presence,
            classification: self.screen_context.clone(),
            suppress_low_priority_interruptions: editor_focus,
            allow_return_check_in: self.presence == UserPresence::Returning,
            reason: reason.into(),
            learned_active_window: self.activity_patterns.learned_window(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_policy_suppresses_only_when_supported_and_permitted() {
        let mut state = EnvironmentState::default();
        state.permission_granted = true;
        state.screen_context = Some("Editor".into());
        let policy = state.policy();
        assert_eq!(
            policy.suppress_low_priority_interruptions,
            cfg!(target_os = "windows")
        );
        state.permission_granted = false;
        assert!(!state.policy().suppress_low_priority_interruptions);
    }

    #[test]
    fn seven_days_produce_bounded_learned_window() {
        let mut patterns = ActivityPatterns::default();
        for day in 1..=7 {
            for _ in 0..20 {
                patterns.observe(UserPresence::Active, 9, &format!("2026-06-{day:02}"));
                patterns.observe(UserPresence::Active, 10, &format!("2026-06-{day:02}"));
            }
            patterns.observe(UserPresence::Away, 11, &format!("2026-06-{day:02}"));
        }
        let learned = patterns.learned_window().unwrap();
        assert_eq!(learned.start_hour, 9);
        assert_eq!(learned.end_hour, 10);
        assert_eq!(learned.observed_days, 7);
        assert!(learned.confidence > 0.9);
        assert_eq!(patterns.observed_days.len(), 7);
    }
}
