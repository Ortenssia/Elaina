// Time awareness model for Elaina's internal state.
// The character knows what part of the day it is, what season,
// and how long since the last user interaction.

use chrono::{DateTime, Datelike, Timelike, Utc};
use serde::{Deserialize, Serialize};

/// The time context embedded in LifeState at each tick.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeContext {
    /// Time of day phase.
    pub phase: TimePhase,
    /// Day of week (0=Mon, 6=Sun).
    pub day_of_week: u8,
    /// Current season (Northern hemisphere).
    pub season: Season,
    /// Minutes since last user interaction, if known.
    pub minutes_since_last_interaction: Option<i64>,
    /// ISO week number.
    pub week_number: u32,
}

impl Default for TimeContext {
    fn default() -> Self {
        Self::from_utc(Utc::now(), None)
    }
}

impl TimeContext {
    pub fn from_utc(now: DateTime<Utc>, minutes_since_last_interaction: Option<i64>) -> Self {
        let hour = now.hour();
        let phase = TimePhase::from_hour(hour);
        let day_of_week = now.weekday().num_days_from_monday() as u8;
        let season = Season::from_month(now.month());
        let week_number = now.iso_week().week();

        Self {
            phase,
            day_of_week,
            season,
            minutes_since_last_interaction,
            week_number,
        }
    }

    /// Whether this is a weekend day.
    pub fn is_weekend(&self) -> bool {
        self.day_of_week >= 5
    }

    /// Human-readable description of the time context.
    pub fn description(&self) -> String {
        let phase_desc = self.phase.description();
        let season_desc = self.season.description();
        let interaction_desc = match self.minutes_since_last_interaction {
            None => String::new(),
            Some(0..=5) => " just saw you".to_string(),
            Some(m) if m < 30 => format!(" {} minutes since last chat", m),
            Some(m) if m < 120 => {
                let hours = m / 60;
                format!(" {} hour{} since last chat", hours, if hours > 1 { "s" } else { "" })
            }
            Some(m) => {
                let days = m / 1440;
                format!(
                    " {} day{} since last visit",
                    days,
                    if days > 1 { "s" } else { "" }
                )
            }
        };

        format!(
            "{} {}{}. {}.",
            self.day_name(),
            phase_desc,
            interaction_desc,
            season_desc
        )
    }

    fn day_name(&self) -> &'static str {
        match self.day_of_week {
            0 => "Monday",
            1 => "Tuesday",
            2 => "Wednesday",
            3 => "Thursday",
            4 => "Friday",
            5 => "Saturday",
            6 => "Sunday",
            _ => "Unknown",
        }
    }
}

/// Four phases of the day, each with different behavioral implications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimePhase {
    /// 06:00 – 10:00. Gentle, curious, waking up.
    Morning,
    /// 10:00 – 16:00. Focused, quieter, working hours.
    Afternoon,
    /// 16:00 – 21:00. Warm, reflective, social.
    Evening,
    /// 21:00 – 06:00. Minimal, soft, winding down.
    Night,
}

impl TimePhase {
    pub fn from_hour(hour: u32) -> Self {
        match hour {
            6..=9 => TimePhase::Morning,
            10..=15 => TimePhase::Afternoon,
            16..=20 => TimePhase::Evening,
            _ => TimePhase::Night,
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            TimePhase::Morning => "morning",
            TimePhase::Afternoon => "afternoon",
            TimePhase::Evening => "evening",
            TimePhase::Night => "night",
        }
    }

    /// Behavioral weight for proactive behavior at this time phase.
    /// Higher = more likely to initiate interaction.
    pub fn proactive_weight(&self) -> f64 {
        match self {
            TimePhase::Morning => 0.6,
            TimePhase::Afternoon => 0.3,
            TimePhase::Evening => 0.7,
            TimePhase::Night => 0.15,
        }
    }

    /// How the dialogue style should shift for this phase.
    pub fn dialogue_tone(&self) -> &'static str {
        match self {
            TimePhase::Morning => "gentle, curious, waking-up energy",
            TimePhase::Afternoon => "focused, concise, respectful of work time",
            TimePhase::Evening => "warm, reflective, open to longer conversation",
            TimePhase::Night => "soft, minimal, winding-down, quiet presence",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub fn from_month(month: u32) -> Self {
        match month {
            3..=5 => Season::Spring,
            6..=8 => Season::Summer,
            9..=11 => Season::Autumn,
            _ => Season::Winter,
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Season::Spring => "Spring is in the air",
            Season::Summer => "Summer warmth",
            Season::Autumn => "Autumn colors",
            Season::Winter => "Winter chill",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn time_phase_from_hour() {
        assert_eq!(TimePhase::from_hour(7), TimePhase::Morning);
        assert_eq!(TimePhase::from_hour(9), TimePhase::Morning);
        assert_eq!(TimePhase::from_hour(10), TimePhase::Afternoon);
        assert_eq!(TimePhase::from_hour(14), TimePhase::Afternoon);
        assert_eq!(TimePhase::from_hour(16), TimePhase::Evening);
        assert_eq!(TimePhase::from_hour(20), TimePhase::Evening);
        assert_eq!(TimePhase::from_hour(22), TimePhase::Night);
        assert_eq!(TimePhase::from_hour(3), TimePhase::Night);
    }

    #[test]
    fn morning_boundaries_are_exact() {
        // 5:59 is Night, 6:00 is Morning
        assert_eq!(TimePhase::from_hour(5), TimePhase::Night);
        assert_eq!(TimePhase::from_hour(6), TimePhase::Morning);
        // 9:59 is Morning, 10:00 is Afternoon
        assert_eq!(TimePhase::from_hour(9), TimePhase::Morning);
        assert_eq!(TimePhase::from_hour(10), TimePhase::Afternoon);
    }

    #[test]
    fn night_has_lowest_proactive_weight() {
        assert!(TimePhase::Night.proactive_weight() < TimePhase::Morning.proactive_weight());
        assert!(TimePhase::Night.proactive_weight() < TimePhase::Afternoon.proactive_weight());
        assert!(TimePhase::Night.proactive_weight() < TimePhase::Evening.proactive_weight());
    }

    #[test]
    fn season_from_month() {
        assert_eq!(Season::from_month(3), Season::Spring);
        assert_eq!(Season::from_month(7), Season::Summer);
        assert_eq!(Season::from_month(10), Season::Autumn);
        assert_eq!(Season::from_month(1), Season::Winter);
        assert_eq!(Season::from_month(12), Season::Winter);
    }

    #[test]
    fn weekend_detection() {
        let monday = TimeContext::from_utc(
            Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(),
            None,
        );
        assert!(!monday.is_weekend());

        let sunday = TimeContext::from_utc(
            Utc.with_ymd_and_hms(2026, 6, 7, 12, 0, 0).unwrap(),
            None,
        );
        assert!(sunday.is_weekend());
    }

    #[test]
    fn interaction_description_formats_correctly() {
        let ctx = TimeContext::from_utc(
            Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(),
            Some(3),
        );
        assert!(ctx.description().contains("just saw you"));

        let ctx = TimeContext::from_utc(
            Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(),
            Some(15),
        );
        assert!(ctx.description().contains("15 minutes"));

        let ctx = TimeContext::from_utc(
            Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(),
            Some(90),
        );
        assert!(ctx.description().contains("1 hour"));

        let ctx = TimeContext::from_utc(
            Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(),
            Some(3000),
        );
        assert!(ctx.description().contains("2 day"));
    }
}
