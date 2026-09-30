// Energy model for Elaina's internal state.
// Energy recharges during rest hours and depletes during active hours
// and high-interaction periods. Low energy suppresses proactive behavior.

use serde::{Deserialize, Serialize};

/// Energy level: 0.0 (exhausted) to 1.0 (fully energized).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EnergyLevel {
    pub level: f64,
}

impl Default for EnergyLevel {
    fn default() -> Self {
        Self { level: 0.8 } // start fairly energized
    }
}

/// Configuration for energy dynamics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnergyConfig {
    /// Per-second recharge rate during rest hours (night).
    pub recharge_per_second: f64,
    /// Per-second drain rate during active hours (day).
    pub drain_per_second: f64,
    /// Extra drain per interaction event.
    pub interaction_drain: f64,
    /// Hour of day when recharge phase begins (0-23).
    pub recharge_start_hour: u8,
    /// Hour of day when drain phase begins (0-23).
    pub drain_start_hour: u8,
    /// Minimum energy before proactive behavior is suppressed.
    pub proactive_threshold: f64,
}

impl Default for EnergyConfig {
    fn default() -> Self {
        Self {
            recharge_per_second: 0.10 / 3600.0, // sleep restores 10% per hour
            drain_per_second: 0.04 / 3600.0, // travel costs 4% per hour
            interaction_drain: 0.0015, // 0.15% per user turn
            recharge_start_hour: 22,       // 10 PM
            drain_start_hour: 8,           // 8 AM
            proactive_threshold: 0.15,     // suppress proactiveness below 15%
        }
    }
}

impl EnergyLevel {
    /// Update energy based on elapsed time and current hour.
    /// During recharge hours, energy increases. During drain hours, it decreases.
    pub fn update(&mut self, config: &EnergyConfig, elapsed_seconds: f64, current_hour: u8) {
        let is_recharge = is_recharge_hour(
            current_hour,
            config.recharge_start_hour,
            config.drain_start_hour,
        );

        if is_recharge {
            self.level = (self.level + config.recharge_per_second * elapsed_seconds).min(1.0);
        } else {
            self.level = (self.level - config.drain_per_second * elapsed_seconds).max(0.0);
        }
    }

    /// Drain energy due to an interaction event.
    pub fn drain_interaction(&mut self, config: &EnergyConfig) {
        self.level = (self.level - config.interaction_drain).max(0.0);
    }

    /// Whether the character has enough energy for proactive behavior.
    pub fn can_be_proactive(&self, config: &EnergyConfig) -> bool {
        self.level >= config.proactive_threshold
    }

    /// Human-readable energy label.
    pub fn label(&self) -> &'static str {
        if self.level > 0.7 {
            "Energetic"
        } else if self.level > 0.4 {
            "Normal"
        } else if self.level > 0.15 {
            "Tired"
        } else {
            "Exhausted"
        }
    }
}

/// Determine if the current hour is in the recharge window.
/// The recharge window is from recharge_start_hour to drain_start_hour
/// (overnight, e.g. 22:00 to 08:00).
pub(super) fn is_recharge_hour(current_hour: u8, recharge_start: u8, drain_start: u8) -> bool {
    if recharge_start > drain_start {
        // Recharge wraps around midnight, e.g. 22→8 (recharge 22:00 – 08:00)
        current_hour >= recharge_start || current_hour < drain_start
    } else {
        // Recharge within same day, e.g. 8→22 would mean recharge during day
        current_hour >= recharge_start && current_hour < drain_start
    }
}

#[cfg(test)]
mod tests {
    use super::*;

}
