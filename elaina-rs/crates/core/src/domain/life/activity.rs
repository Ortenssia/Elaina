//! Pure resource transitions shared by online presence and inferred journeys.
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use super::state::{LifeConfig, LifeState};
use super::time_awareness::{TimeContext, TimeContextOverrides};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LifeActivity {
    Sleep,
    Rest,
    #[default]
    QuietCompanionship,
    Conversation,
    Travel,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LifeClock {
    pub timezone_offset_minutes: Option<i32>,
    pub custom_time_enabled: bool,
    pub custom_hour: Option<u8>,
    pub custom_day_of_week: Option<u8>,
    pub custom_season: Option<String>,
}

impl LifeClock {
    pub fn context(&self, now: DateTime<Utc>, idle: Option<i64>) -> TimeContext {
        TimeContext::from_overrides(now, idle, TimeContextOverrides {
            timezone_offset_minutes: self.timezone_offset_minutes,
            custom_time_enabled: self.custom_time_enabled,
            custom_hour: self.custom_hour,
            custom_day_of_week: self.custom_day_of_week,
            custom_season: self.custom_season.as_deref(),
        })
    }
}

/// Repeated pieces describe a daily template, not continuously repeated activity.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivitySegment {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub activity: LifeActivity,
    pub repeats: u64,
    pub repeat_every_seconds: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivityTimeline {
    pub segments: Vec<ActivitySegment>,
    pub sleep_seconds: i64,
    pub rest_seconds: i64,
    pub travel_seconds: i64,
}

fn sleep_hour(config: &LifeConfig, hour: u8) -> bool {
    super::energy::is_recharge_hour(hour, config.energy.recharge_start_hour,
        config.energy.drain_start_hour)
}

fn offline_activity(config: &LifeConfig, hour: u8) -> LifeActivity {
    if sleep_hour(config, hour) { LifeActivity::Sleep }
    else if (8..12).contains(&hour) || (14..18).contains(&hour) { LifeActivity::Travel }
    else { LifeActivity::Rest }
}

pub fn online_activity(state: &LifeState, config: &LifeConfig, at: DateTime<Utc>) -> LifeActivity {
    if state.last_interaction_at.is_some_and(|last| at >= last && at - last < Duration::minutes(5)) {
        LifeActivity::Conversation
    } else if sleep_hour(config, config.clock.context(at, None).local_hour) {
        LifeActivity::Sleep
    } else if state.energy.level <= 0.4 || state.needs.rest >= 0.65 {
        LifeActivity::Rest
    } else {
        LifeActivity::QuietCompanionship
    }
}

/// A clamped translation f(x)=clamp(x+delta, low, high). This representation
/// is closed under composition, including saturation at either bound.
#[derive(Clone, Copy)]
struct ResourceMap { delta: f64, low: f64, high: f64 }

impl ResourceMap {
    fn identity() -> Self { Self { delta: 0.0, low: 0.0, high: 1.0 } }
    fn apply(self, value: f64) -> f64 {
        let value = if value.is_finite() { value } else { 0.5 };
        (value + self.delta).clamp(self.low, self.high)
    }
    /// Apply self, then next.
    fn then(self, next: Self) -> Self {
        Self { delta: self.delta + next.delta,
            low: next.apply(self.low), high: next.apply(self.high) }
    }
    fn repeat(self, mut count: u64) -> Self {
        let mut result = Self::identity();
        let mut power = self;
        while count > 0 {
            if count & 1 == 1 { result = result.then(power); }
            power = power.then(power);
            count >>= 1;
        }
        result
    }
}

#[derive(Clone, Copy)]
struct Resources([ResourceMap; 5]);

impl Resources {
    fn identity() -> Self { Self([ResourceMap::identity(); 5]) }
    fn piece(config: &LifeConfig, activity: LifeActivity, seconds: f64) -> Self {
        let recharge = config.energy.recharge_per_second.max(0.0);
        let drain = config.energy.drain_per_second.max(0.0);
        let energy_rate = match activity {
            LifeActivity::Sleep => recharge,
            LifeActivity::Rest => recharge * 0.5,
            LifeActivity::QuietCompanionship => recharge * 0.1,
            LifeActivity::Conversation => -drain * 0.75,
            LifeActivity::Travel => -drain,
        };
        let rest_rate = if energy_rate > 0.0 { -energy_rate }
            else { config.need.rest_growth_per_second.max(0.0) };
        let rates = [energy_rate, rest_rate, config.need.curiosity_growth_per_second,
            config.need.expression_growth_per_second, config.need.connection_growth_per_second];
        Self(std::array::from_fn(|index| ResourceMap {
            delta: rates[index] * seconds, low: 0.0,
            high: if index == 0 { 1.0 } else { config.need.max_need.clamp(0.0, 1.0) },
        }))
    }
    fn then(self, next: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i].then(next.0[i])))
    }
    fn repeat(self, count: u64) -> Self {
        Self(std::array::from_fn(|i| self.0[i].repeat(count)))
    }
    fn apply(self, state: &mut LifeState) {
        state.energy.level = self.0[0].apply(state.energy.level);
        state.needs.rest = self.0[1].apply(state.needs.rest);
        state.needs.curiosity = self.0[2].apply(state.needs.curiosity);
        state.needs.expression = self.0[3].apply(state.needs.expression);
        state.needs.connection = self.0[4].apply(state.needs.connection);
    }
}

fn next_hour(config: &LifeConfig, cursor: DateTime<Utc>) -> DateTime<Utc> {
    let offset = config.clock.context(cursor, None).utc_offset_minutes as i64 * 60;
    let local_seconds = cursor.timestamp() + offset;
    cursor + Duration::seconds(3600 - local_seconds.rem_euclid(3600))
        - Duration::nanoseconds(cursor.timestamp_subsec_nanos() as i64)
}

fn add_piece(timeline: &mut ActivityTimeline, from: DateTime<Utc>, to: DateTime<Utc>,
    activity: LifeActivity, repeats: u64) {
    let seconds = (to - from).num_seconds() * repeats as i64;
    match activity {
        LifeActivity::Sleep => timeline.sleep_seconds += seconds,
        LifeActivity::Rest => timeline.rest_seconds += seconds,
        LifeActivity::Travel => timeline.travel_seconds += seconds,
        _ => {}
    }
    timeline.segments.push(ActivitySegment { from, to, activity, repeats,
        repeat_every_seconds: if repeats > 1 { 86400 } else { 0 } });
}

/// Full elapsed interval, O(24 + log(days)) work, with no discarded nights.
pub fn advance_offline(state: &mut LifeState, config: &LifeConfig,
    from: DateTime<Utc>, to: DateTime<Utc>) -> ActivityTimeline {
    let mut timeline = ActivityTimeline::default();
    if !config.enabled || to <= from { return timeline; }
    let mut cursor = from;
    let boundary = next_hour(config, cursor).min(to);
    if boundary > cursor {
        let activity = offline_activity(config, config.clock.context(cursor, None).local_hour);
        Resources::piece(config, activity, (boundary - cursor).num_milliseconds() as f64 / 1000.0).apply(state);
        add_piece(&mut timeline, cursor, boundary, activity, 1);
        cursor = boundary;
    }
    let days = (to - cursor).num_days().max(0) as u64;
    if days > 0 {
        let mut cycle = Resources::identity();
        for hour in 0..24 {
            let at = cursor + Duration::hours(hour);
            let activity = offline_activity(config, config.clock.context(at, None).local_hour);
            cycle = cycle.then(Resources::piece(config, activity, 3600.0));
            add_piece(&mut timeline, at, at + Duration::hours(1), activity, days);
        }
        cycle.repeat(days).apply(state);
        cursor += Duration::days(days as i64);
    }
    while cursor < to {
        let next = next_hour(config, cursor).min(to);
        let activity = offline_activity(config, config.clock.context(cursor, None).local_hour);
        Resources::piece(config, activity, (next - cursor).num_milliseconds() as f64 / 1000.0).apply(state);
        add_piece(&mut timeline, cursor, next, activity, 1);
        cursor = next;
    }
    state.activity = offline_activity(config, config.clock.context(to, None).local_hour);
    state.resources_updated_at = Some(to);
    timeline
}

pub fn advance_online(state: &mut LifeState, config: &LifeConfig, to: DateTime<Utc>) {
    if !config.enabled { return; }
    let mut cursor = state.resources_updated_at.unwrap_or(state.last_tick_at);
    // An unexpectedly long process stall has no observed actions to replay.
    if to - cursor > Duration::days(2) {
        advance_offline(state, config, cursor, to);
        state.activity = online_activity(state, config, to);
        return;
    }
    while cursor < to {
        let mut next = next_hour(config, cursor).min(to);
        if let Some(until) = state.last_interaction_at.map(|at| at + Duration::minutes(5)) {
            if until > cursor { next = next.min(until); }
        }
        let activity = online_activity(state, config, cursor);
        Resources::piece(config, activity, (next - cursor).num_milliseconds() as f64 / 1000.0).apply(state);
        cursor = next;
    }
    if state.resources_updated_at.is_none_or(|last| to >= last) {
        state.resources_updated_at = Some(to);
        state.activity = online_activity(state, config, to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(day: u32, hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, day, hour, 0, 0).unwrap()
    }

    #[test]
    fn resting_and_sleeping_restore_energy_and_reduce_rest_need() {
        for hour in [12, 22] {
            let mut state = LifeState::default();
            state.energy.level = 0.1;
            state.needs.rest = 0.8;
            state.last_tick_at = at(1, hour);
            let mut config = LifeConfig::default(); config.clock.timezone_offset_minutes = Some(0);
            advance_online(&mut state, &config, at(1, hour) + Duration::hours(2));
            assert!(state.energy.level > 0.19);
            assert!(state.needs.rest < 0.71);
        }
    }

    #[test]
    fn compressed_cycles_equal_hourly_replay_over_thirty_days() {
        let mut config = LifeConfig::default(); config.clock.timezone_offset_minutes = Some(345);
        let from = at(1, 12) + Duration::minutes(13);
        let to = from + Duration::days(30) + Duration::minutes(30);
        let mut compressed = LifeState::default(); compressed.energy.level = 0.0;
        let mut replay = compressed.clone();
        let timeline = advance_offline(&mut compressed, &config, from, to);
        let mut cursor = from;
        while cursor < to {
            let next = next_hour(&config, cursor).min(to);
            advance_offline(&mut replay, &config, cursor, next);
            cursor = next;
        }
        assert!((compressed.energy.level - replay.energy.level).abs() < 1e-9);
        assert!((compressed.needs.rest - replay.needs.rest).abs() < 1e-9);
        assert!(compressed.energy.level > 0.6);
        assert!(timeline.segments.len() <= 49);
        assert_eq!(timeline.sleep_seconds + timeline.rest_seconds + timeline.travel_seconds,
            (to - from).num_seconds());
    }

    #[test]
    fn online_clock_crosses_sleep_boundary_and_custom_time_is_explicit() {
        let mut config = LifeConfig::default(); config.clock.timezone_offset_minutes = Some(480);
        let mut state = LifeState::default(); state.energy.level = 0.5;
        state.last_tick_at = at(1, 13); // 21:00 local
        advance_online(&mut state, &config, at(1, 15));
        assert!((state.energy.level - 0.61).abs() < 1e-9);
        assert_eq!(state.activity, LifeActivity::Sleep);
        config.clock.custom_time_enabled = true; config.clock.custom_hour = Some(12);
        advance_online(&mut state, &config, at(1, 16));
        assert_eq!(state.activity, LifeActivity::QuietCompanionship);
        assert!((state.energy.level - 0.62).abs() < 1e-9);
    }
}
