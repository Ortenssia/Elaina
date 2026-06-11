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
            recharge_per_second: 0.000015, // ~5% per hour
            drain_per_second: 0.000025,    // ~9% per hour
            interaction_drain: 0.03,       // ~3% per interaction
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
fn is_recharge_hour(current_hour: u8, recharge_start: u8, drain_start: u8) -> bool {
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

    #[test]
    fn energy_recharges_during_night_hours() {
        let config = EnergyConfig::default();
        let mut energy = EnergyLevel { level: 0.5 };

        // Simulate 1 hour at 23:00 (recharge hour)
        energy.update(&config, 3600.0, 23);

        assert!(energy.level > 0.5);
    }

    #[test]
    fn energy_drains_during_day_hours() {
        let config = EnergyConfig::default();
        let mut energy = EnergyLevel { level: 0.8 };

        // Simulate 1 hour at 14:00 (drain hour)
        energy.update(&config, 3600.0, 14);

        assert!(energy.level < 0.8);
    }

    #[test]
    fn energy_clamps_at_bounds() {
        let config = EnergyConfig::default();

        let mut energy = EnergyLevel { level: 0.999 };
        energy.update(&config, 100000.0, 23); // recharge for a long time
        assert!((energy.level - 1.0).abs() < 0.001);

        let mut energy = EnergyLevel { level: 0.001 };
        energy.update(&config, 100000.0, 14); // drain for a long time
        assert!((energy.level - 0.0).abs() < 0.001);
    }

    #[test]
    fn interaction_drains_energy() {
        let config = EnergyConfig::default();
        let mut energy = EnergyLevel { level: 0.5 };

        energy.drain_interaction(&config);
        assert!(energy.level < 0.5);
    }

    #[test]
    fn low_energy_suppresses_proactive_behavior() {
        let config = EnergyConfig::default();
        let energetic = EnergyLevel { level: 0.8 };
        let exhausted = EnergyLevel { level: 0.05 };

        assert!(energetic.can_be_proactive(&config));
        assert!(!exhausted.can_be_proactive(&config));
    }

    #[test]
    fn recharge_hour_detection() {
        // Recharge: 22-8 (overnight)
        assert!(is_recharge_hour(23, 22, 8));
        assert!(is_recharge_hour(0, 22, 8));
        assert!(is_recharge_hour(7, 22, 8));
        assert!(!is_recharge_hour(10, 22, 8));
        assert!(!is_recharge_hour(14, 22, 8));
        assert!(is_recharge_hour(22, 22, 8));
        assert!(!is_recharge_hour(8, 22, 8));
    }

    #[test]
    fn energy_labels_are_correct() {
        assert_eq!(EnergyLevel { level: 0.9 }.label(), "Energetic");
        assert_eq!(EnergyLevel { level: 0.5 }.label(), "Normal");
        assert_eq!(EnergyLevel { level: 0.3 }.label(), "Tired");
        assert_eq!(EnergyLevel { level: 0.05 }.label(), "Exhausted");
    }
}
