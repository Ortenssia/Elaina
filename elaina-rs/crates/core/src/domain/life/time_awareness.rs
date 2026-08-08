// Time awareness model for Elaina's internal state.
// The character knows what part of the day it is, what season,
// and how long since the last user interaction.

use chrono::{DateTime, Datelike, FixedOffset, Local, Timelike, Utc};
use serde::{Deserialize, Serialize};

/// Pure time overrides supplied by an application boundary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TimeContextOverrides<'a> {
    pub timezone_offset_minutes: Option<i32>,
    pub custom_time_enabled: bool,
    pub custom_hour: Option<u8>,
    pub custom_day_of_week: Option<u8>,
    pub custom_season: Option<&'a str>,
}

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
    /// Whole days since last user interaction, if known.
    #[serde(default)]
    pub days_since_last_interaction: Option<i64>,
    /// Local hour used to derive the time phase.
    #[serde(default)]
    pub local_hour: u8,
    /// Local UTC offset in minutes.
    #[serde(default)]
    pub utc_offset_minutes: i32,
    /// Absence bucket for greeting and prompt adaptation.
    #[serde(default)]
    pub absence: AbsenceLevel,
    /// ISO week number.
    pub week_number: u32,
}

impl Default for TimeContext {
    fn default() -> Self {
        Self::from_utc_local(Utc::now(), None)
    }
}

impl TimeContext {
    pub fn from_utc_local(now: DateTime<Utc>, minutes_since_last_interaction: Option<i64>) -> Self {
        let offset_minutes = Local::now().offset().local_minus_utc() / 60;
        Self::from_utc_with_offset(now, minutes_since_last_interaction, offset_minutes)
    }

    pub fn from_utc(now: DateTime<Utc>, minutes_since_last_interaction: Option<i64>) -> Self {
        Self::from_utc_with_offset(now, minutes_since_last_interaction, 0)
    }

    /// Create a TimeContext with optional application-supplied time overrides.
    pub fn from_overrides(
        now: DateTime<Utc>,
        minutes_since_last_interaction: Option<i64>,
        overrides: TimeContextOverrides<'_>,
    ) -> Self {
        let offset = overrides
            .timezone_offset_minutes
            .unwrap_or_else(|| Local::now().offset().local_minus_utc() / 60);
        let mut ctx = Self::from_utc_with_offset(now, minutes_since_last_interaction, offset);

        if overrides.custom_time_enabled {
            if let Some(h) = overrides.custom_hour {
                ctx.local_hour = h.min(23);
                ctx.phase = TimePhase::from_hour(h as u32);
            }
            if let Some(dow) = overrides.custom_day_of_week {
                ctx.day_of_week = dow.min(6);
            }
            if let Some(season) = overrides.custom_season {
                ctx.season = match season {
                    "spring" => Season::Spring,
                    "summer" => Season::Summer,
                    "autumn" => Season::Autumn,
                    "winter" => Season::Winter,
                    _ => ctx.season,
                };
            }
        }

        ctx
    }

    pub fn from_utc_with_offset(
        now: DateTime<Utc>,
        minutes_since_last_interaction: Option<i64>,
        utc_offset_minutes: i32,
    ) -> Self {
        let offset = FixedOffset::east_opt(utc_offset_minutes * 60)
            .unwrap_or_else(|| FixedOffset::east_opt(0).expect("zero UTC offset should be valid"));
        let local_now = now.with_timezone(&offset);
        Self::from_local(local_now, minutes_since_last_interaction)
    }

    pub fn from_local<Tz: chrono::TimeZone>(
        now: DateTime<Tz>,
        minutes_since_last_interaction: Option<i64>,
    ) -> Self
    where
        Tz::Offset: std::fmt::Display,
    {
        let local_hour = now.hour() as u8;
        let phase = TimePhase::from_hour(local_hour as u32);
        let day_of_week = now.weekday().num_days_from_monday() as u8;
        let season = Season::from_month(now.month());
        let week_number = now.iso_week().week();
        let days_since_last_interaction = minutes_since_last_interaction.map(|m| m / 1440);
        let absence = AbsenceLevel::from_minutes(minutes_since_last_interaction);
        let utc_offset_minutes = parse_offset_minutes(&now.offset().to_string());

        Self {
            phase,
            day_of_week,
            season,
            minutes_since_last_interaction,
            days_since_last_interaction,
            local_hour,
            utc_offset_minutes,
            absence,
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
        let interaction_desc = self
            .absence
            .short_description(self.minutes_since_last_interaction);

        format!(
            "{} {} at {:02}:00 local{}. {}.",
            self.day_name(),
            phase_desc,
            self.local_hour,
            interaction_desc,
            season_desc
        )
    }

    pub fn rhythm_profile(&self) -> DailyRhythmProfile {
        self.phase.rhythm_profile()
    }

    pub fn dialogue_context_summary(&self) -> String {
        let rhythm = self.rhythm_profile();
        format!(
            "{}; {}; {}; {}",
            self.description(),
            rhythm.dialogue_tone,
            self.absence.guidance(),
            self.season.cultural_hint()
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
        self.rhythm_profile().proactive_weight
    }

    /// How the dialogue style should shift for this phase.
    pub fn dialogue_tone(&self) -> &'static str {
        self.rhythm_profile().dialogue_tone
    }

    pub fn rhythm_profile(&self) -> DailyRhythmProfile {
        match self {
            TimePhase::Morning => DailyRhythmProfile {
                id: "morning",
                label: "Morning - gentle curiosity",
                dialogue_tone: "gentle, curious, waking-up energy",
                greeting_style: "light morning check-in",
                emotion_baseline_valence: 0.28,
                emotion_baseline_arousal: 0.42,
                proactive_weight: 0.6,
                curiosity_weight: 1.25,
                expression_weight: 1.0,
                connection_weight: 1.05,
                rest_weight: 0.85,
                energy_recharge_multiplier: 0.85,
                energy_drain_multiplier: 0.95,
            },
            TimePhase::Afternoon => DailyRhythmProfile {
                id: "afternoon",
                label: "Afternoon - focused presence",
                dialogue_tone: "focused, concise, respectful of work time",
                greeting_style: "brief work-aware check-in",
                emotion_baseline_valence: 0.22,
                emotion_baseline_arousal: 0.34,
                proactive_weight: 0.3,
                curiosity_weight: 1.0,
                expression_weight: 0.9,
                connection_weight: 0.85,
                rest_weight: 0.9,
                energy_recharge_multiplier: 0.75,
                energy_drain_multiplier: 1.15,
            },
            TimePhase::Evening => DailyRhythmProfile {
                id: "evening",
                label: "Evening - warm reflection",
                dialogue_tone: "warm, reflective, open to longer conversation",
                greeting_style: "warm evening return",
                emotion_baseline_valence: 0.32,
                emotion_baseline_arousal: 0.28,
                proactive_weight: 0.7,
                curiosity_weight: 0.9,
                expression_weight: 1.2,
                connection_weight: 1.25,
                rest_weight: 1.0,
                energy_recharge_multiplier: 1.05,
                energy_drain_multiplier: 0.9,
            },
            TimePhase::Night => DailyRhythmProfile {
                id: "night",
                label: "Night - quiet minimal presence",
                dialogue_tone: "soft, minimal, winding-down, quiet presence",
                greeting_style: "minimal night whisper",
                emotion_baseline_valence: 0.18,
                emotion_baseline_arousal: 0.18,
                proactive_weight: 0.15,
                curiosity_weight: 0.7,
                expression_weight: 0.75,
                connection_weight: 0.85,
                rest_weight: 1.45,
                energy_recharge_multiplier: 1.3,
                energy_drain_multiplier: 0.6,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DailyRhythmProfile {
    pub id: &'static str,
    pub label: &'static str,
    pub dialogue_tone: &'static str,
    pub greeting_style: &'static str,
    pub emotion_baseline_valence: f64,
    pub emotion_baseline_arousal: f64,
    pub proactive_weight: f64,
    pub curiosity_weight: f64,
    pub expression_weight: f64,
    pub connection_weight: f64,
    pub rest_weight: f64,
    pub energy_recharge_multiplier: f64,
    pub energy_drain_multiplier: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AbsenceLevel {
    #[default]
    Unknown,
    JustSeen,
    ShortIdle,
    LongIdle,
    DayAbsence,
    MultiDayAbsence,
}

impl AbsenceLevel {
    pub fn from_minutes(minutes: Option<i64>) -> Self {
        match minutes {
            None => Self::Unknown,
            Some(0..=5) => Self::JustSeen,
            Some(6..=119) => Self::ShortIdle,
            Some(120..=1439) => Self::LongIdle,
            Some(1440..=4319) => Self::DayAbsence,
            Some(_) => Self::MultiDayAbsence,
        }
    }

    pub fn guidance(&self) -> &'static str {
        match self {
            Self::Unknown => "do not assume how long the user has been away",
            Self::JustSeen => "continue naturally; no return greeting needed",
            Self::ShortIdle => "acknowledge lightly only if useful",
            Self::LongIdle => "offer a gentle low-pressure check-in",
            Self::DayAbsence => "warmly notice the return without guilt",
            Self::MultiDayAbsence => "treat the return as meaningful and extra warm",
        }
    }

    fn short_description(&self, minutes: Option<i64>) -> String {
        match (self, minutes) {
            (Self::Unknown, _) => String::new(),
            (Self::JustSeen, _) => " just saw you".to_string(),
            (Self::ShortIdle, Some(m)) if m < 30 => format!(" {} minutes since last chat", m),
            (Self::ShortIdle, Some(m)) => {
                let hours = m / 60;
                format!(
                    " {} hour{} since last chat",
                    hours,
                    if hours > 1 { "s" } else { "" }
                )
            }
            (Self::LongIdle, Some(m)) => {
                let hours = (m / 60).max(2);
                format!(" {} hours since last chat", hours)
            }
            (Self::DayAbsence | Self::MultiDayAbsence, Some(m)) => {
                let days = (m / 1440).max(1);
                format!(
                    " {} day{} since last visit",
                    days,
                    if days > 1 { "s" } else { "" }
                )
            }
            _ => String::new(),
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

    pub fn cultural_hint(&self) -> &'static str {
        match self {
            Season::Spring => "spring cues: renewal, lighter walks, fresh plans",
            Season::Summer => "summer cues: heat, brightness, slower pacing",
            Season::Autumn => "autumn cues: reflection, harvest, changing color",
            Season::Winter => "winter cues: quiet, warmth, shorter days",
        }
    }
}

fn parse_offset_minutes(offset: &str) -> i32 {
    if offset == "UTC" || offset == "Z" {
        return 0;
    }
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let trimmed = offset.trim_start_matches(['+', '-']);
    let mut parts = trimmed.split(':');
    let hours = parts
        .next()
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0);
    let minutes = parts
        .next()
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0);
    sign * (hours * 60 + minutes)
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
    fn time_context_phase_uses_local_offset() {
        let utc = Utc.with_ymd_and_hms(2026, 6, 1, 23, 30, 0).unwrap();
        let shanghai = TimeContext::from_utc_with_offset(utc, None, 8 * 60);
        let pacific = TimeContext::from_utc_with_offset(utc, None, -7 * 60);

        assert_eq!(shanghai.local_hour, 7);
        assert_eq!(shanghai.phase, TimePhase::Morning);
        assert_eq!(pacific.local_hour, 16);
        assert_eq!(pacific.phase, TimePhase::Evening);
    }

    #[test]
    fn configured_overrides_preserve_offset_and_clamp_custom_time() {
        let utc = Utc.with_ymd_and_hms(2026, 6, 1, 23, 30, 0).unwrap();
        let context = TimeContext::from_overrides(
            utc,
            Some(1440),
            TimeContextOverrides {
                timezone_offset_minutes: Some(8 * 60),
                custom_time_enabled: true,
                custom_hour: Some(27),
                custom_day_of_week: Some(9),
                custom_season: Some("winter"),
            },
        );

        assert_eq!(context.utc_offset_minutes, 8 * 60);
        assert_eq!(context.local_hour, 23);
        assert_eq!(context.phase, TimePhase::Night);
        assert_eq!(context.day_of_week, 6);
        assert_eq!(context.season, Season::Winter);
        assert_eq!(context.days_since_last_interaction, Some(1));
    }

    #[test]
    fn disabled_custom_time_keeps_offset_derived_values() {
        let utc = Utc.with_ymd_and_hms(2026, 6, 1, 23, 30, 0).unwrap();
        let context = TimeContext::from_overrides(
            utc,
            None,
            TimeContextOverrides {
                timezone_offset_minutes: Some(8 * 60),
                custom_time_enabled: false,
                custom_hour: Some(22),
                custom_day_of_week: Some(6),
                custom_season: Some("winter"),
            },
        );

        assert_eq!(context.local_hour, 7);
        assert_eq!(context.phase, TimePhase::Morning);
        assert_eq!(context.day_of_week, 1);
        assert_eq!(context.season, Season::Summer);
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
    fn rhythm_profiles_shape_dialogue_and_energy() {
        let morning = TimePhase::Morning.rhythm_profile();
        let afternoon = TimePhase::Afternoon.rhythm_profile();
        let evening = TimePhase::Evening.rhythm_profile();
        let night = TimePhase::Night.rhythm_profile();

        assert!(morning.dialogue_tone.contains("curious"));
        assert!(afternoon.dialogue_tone.contains("focused"));
        assert!(evening.connection_weight > afternoon.connection_weight);
        assert!(night.rest_weight > morning.rest_weight);
        assert!(night.energy_recharge_multiplier > afternoon.energy_recharge_multiplier);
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
        let monday =
            TimeContext::from_utc(Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(), None);
        assert!(!monday.is_weekend());

        let sunday =
            TimeContext::from_utc(Utc.with_ymd_and_hms(2026, 6, 7, 12, 0, 0).unwrap(), None);
        assert!(sunday.is_weekend());
    }

    #[test]
    fn interaction_description_formats_correctly() {
        let ctx =
            TimeContext::from_utc(Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(), Some(3));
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

    #[test]
    fn absence_levels_distinguish_half_hour_and_three_days() {
        let short = TimeContext::from_utc(
            Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(),
            Some(30),
        );
        let long = TimeContext::from_utc(
            Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap(),
            Some(3 * 1440),
        );

        assert_eq!(short.absence, AbsenceLevel::ShortIdle);
        assert_eq!(long.absence, AbsenceLevel::MultiDayAbsence);
        assert_ne!(short.absence.guidance(), long.absence.guidance());
        assert_eq!(long.days_since_last_interaction, Some(3));
    }
}
