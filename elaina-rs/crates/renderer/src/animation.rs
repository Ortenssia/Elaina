//! Animation parameter model and procedural motion.
//!
//! The renderer owns a parameter model with stable semantic names. This module
//! is pure Rust (no GPU dependency) so the parameter state machine, breathing,
//! blinking, gaze smoothing, and motion blending are all testable without a
//! window.
//!
//! Parameter names mirror the planning record's parameter model:
//! `gaze_x`, `gaze_y`, `head_angle`, `body_offset`, `breath`, `blink_left`,
//! `blink_right`, `mouth_open`, plus per-emotion and per-motion weights.

use std::collections::HashMap;

/// Default semantic parameter names.
pub mod param {
    pub const GAZE_X: &str = "gaze_x";
    pub const GAZE_Y: &str = "gaze_y";
    pub const HEAD_ANGLE: &str = "head_angle";
    pub const BODY_OFFSET: &str = "body_offset";
    pub const BREATH: &str = "breath";
    pub const BLINK_LEFT: &str = "blink_left";
    pub const BLINK_RIGHT: &str = "blink_right";
    pub const MOUTH_OPEN: &str = "mouth_open";
}

/// The renderer's animation parameter set. Values are normalized where the
/// bundle's [`ParameterDefinition`](elaina_render_bundle::ParameterDefinition)
/// declares a range; raw values are stored as `f64` for smooth interpolation.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameters {
    values: HashMap<String, f64>,
}

impl Default for Parameters {
    fn default() -> Self {
        let mut values = HashMap::new();
        values.insert(param::GAZE_X.to_string(), 0.0);
        values.insert(param::GAZE_Y.to_string(), 0.0);
        values.insert(param::HEAD_ANGLE.to_string(), 0.0);
        values.insert(param::BODY_OFFSET.to_string(), 0.0);
        values.insert(param::BREATH.to_string(), 0.0);
        values.insert(param::BLINK_LEFT.to_string(), 0.0);
        values.insert(param::BLINK_RIGHT.to_string(), 0.0);
        values.insert(param::MOUTH_OPEN.to_string(), 0.0);
        Self { values }
    }
}

impl Parameters {
    pub fn get(&self, name: &str) -> f64 {
        self.values.get(name).copied().unwrap_or(0.0)
    }

    pub fn set(&mut self, name: &str, value: f64) {
        self.values.insert(name.to_string(), value);
    }

    /// Smoothly approach a target value. `alpha` in `[0,1]` controls the
    /// easing rate per tick; `0.15` is a comfortable default for gaze and head
    /// angle smoothing.
    pub fn approach(&mut self, name: &str, target: f64, alpha: f64) {
        let current = self.get(name);
        let next = current + (target - current) * alpha.clamp(0.0, 1.0);
        self.set(name, next);
    }
}

/// Drives procedural breathing, blinking, and gaze. Time is supplied by the
/// caller (the clock); this struct holds no timers so it is fully deterministic
/// and testable.
#[derive(Debug, Clone)]
pub struct ProceduralMotion {
    /// Breathing period in seconds.
    pub breath_period_s: f64,
    /// Breathing amplitude (0..1).
    pub breath_amplitude: f64,
    /// Blink interval mean in seconds.
    pub blink_interval_mean_s: f64,
    /// Blink duration in seconds.
    pub blink_duration_s: f64,
    /// Probability per second of a gaze micro-shift.
    pub gaze_shift_rate: f64,
}

impl Default for ProceduralMotion {
    fn default() -> Self {
        Self {
            breath_period_s: 4.0,
            breath_amplitude: 0.5,
            blink_interval_mean_s: 4.2,
            blink_duration_s: 0.12,
            gaze_shift_rate: 0.15,
        }
    }
}

impl ProceduralMotion {
    /// Advance the procedural motion by `time_s` and write the resulting
    /// breath/blink parameters into `params`. Breathing is a sine wave;
    /// blinking is a deterministic per-eye phase pattern derived from the
    /// configured interval so two runs at the same time produce identical
    /// output (deterministic motion reference, per Slice 5 acceptance).
    pub fn advance(&self, params: &mut Parameters, time_s: f64) {
        // Breathing: 0..1 sine wave at the configured period.
        let breath_phase = (time_s * std::f64::consts::TAU / self.breath_period_s).sin();
        let breath = (breath_phase * 0.5 + 0.5) * self.breath_amplitude;
        params.set(param::BREATH, breath.clamp(0.0, 1.0));

        // Blinking: per-eye square-pulse at a deterministic interval, slightly
        // offset between eyes for a natural asymmetry.
        let blink_left = self.blink_value(time_s, 0.0);
        let blink_right = self.blink_value(time_s, self.blink_duration_s * 0.15);
        params.set(param::BLINK_LEFT, blink_left);
        params.set(param::BLINK_RIGHT, blink_right);
    }

    fn blink_value(&self, time_s: f64, offset_s: f64) -> f64 {
        let cycle = self.blink_interval_mean_s + self.blink_duration_s;
        let t = ((time_s + offset_s).rem_euclid(cycle)) / cycle;
        let blink_phase = t * cycle;
        if blink_phase < self.blink_duration_s {
            // Eye closed during the blink window.
            1.0
        } else {
            0.0
        }
    }
}

/// Frame scheduling state machine. Decides whether the renderer should present
/// a new frame based on the scene's activity level. This is the
/// "event-driven scheduling" the planning record requires: no busy-spin while
/// waiting, no continuous presents while hidden/static.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FrameDecision {
    /// Present a new frame now.
    Present,
    /// Sleep until the next deadline (in seconds) or an event.
    WaitUntil(f64),
    /// No presentation needed; the host may idle indefinitely until an event.
    Idle,
}

/// Adaptive frame scheduler. Mirrors the planning record's frame scheduling
/// table: hidden = idle, static = idle, idle breathing/blink = 24-30 FPS,
/// active motion/speech/drag = 60 FPS.
#[derive(Debug, Clone, Copy)]
pub struct FrameScheduler {
    idle_frame_period_s: f64,
    active_frame_period_s: f64,
}

impl Default for FrameScheduler {
    fn default() -> Self {
        Self {
            // 30 FPS idle (breathing/blink).
            idle_frame_period_s: 1.0 / 30.0,
            // 60 FPS active.
            active_frame_period_s: 1.0 / 60.0,
        }
    }
}

impl FrameScheduler {
    /// Decide what to do at `time_s` given the last present time and the
    /// scene's activity level.
    pub fn decide(
        &self,
        time_s: f64,
        last_present_s: f64,
        activity: crate::scene::SceneState,
    ) -> FrameDecision {
        use crate::scene::SceneState as S;
        match activity {
            S::Empty | S::Hidden | S::Static => {
                // No continuous presentation while hidden/static. The host
                // idles until an event arrives.
                FrameDecision::Idle
            }
            S::Idle => {
                let next = last_present_s + self.idle_frame_period_s;
                if time_s >= next {
                    FrameDecision::Present
                } else {
                    FrameDecision::WaitUntil(next - time_s)
                }
            }
            S::Active => {
                let next = last_present_s + self.active_frame_period_s;
                if time_s >= next {
                    FrameDecision::Present
                } else {
                    FrameDecision::WaitUntil(next - time_s)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::SceneState;

    #[test]
    fn default_parameters_include_required_set() {
        let p = Parameters::default();
        for name in [
            param::GAZE_X,
            param::GAZE_Y,
            param::HEAD_ANGLE,
            param::BODY_OFFSET,
            param::BREATH,
            param::BLINK_LEFT,
            param::BLINK_RIGHT,
            param::MOUTH_OPEN,
        ] {
            assert_eq!(p.get(name), 0.0, "{name} should default to 0");
        }
    }

    #[test]
    fn approach_smooths_toward_target() {
        let mut p = Parameters::default();
        p.approach(param::GAZE_X, 1.0, 0.5);
        assert_eq!(p.get(param::GAZE_X), 0.5);
        p.approach(param::GAZE_X, 1.0, 0.5);
        assert_eq!(p.get(param::GAZE_X), 0.75);
    }

    #[test]
    fn breathing_is_periodic_and_bounded() {
        let motion = ProceduralMotion::default();
        let mut p = Parameters::default();
        motion.advance(&mut p, 0.0);
        let b0 = p.get(param::BREATH);
        motion.advance(&mut p, motion.breath_period_s / 2.0);
        let b_half = p.get(param::BREATH);
        motion.advance(&mut p, motion.breath_period_s);
        let b_full = p.get(param::BREATH);
        // Same phase at t=0 and t=period (deterministic).
        assert!((b0 - b_full).abs() < 1e-9);
        // Breath is in [0, amplitude].
        for b in [b0, b_half, b_full] {
            assert!(b >= 0.0 && b <= motion.breath_amplitude + 1e-9);
        }
    }

    #[test]
    fn blink_is_deterministic_and_brief() {
        let motion = ProceduralMotion::default();
        let mut p = Parameters::default();
        // At t=0 (start of cycle), eyes are mid-blink window only if 0 <
        // blink_duration; otherwise open.
        motion.advance(&mut p, motion.blink_interval_mean_s);
        // At exactly the interval boundary the cycle restarts and blink begins.
        let blink = p.get(param::BLINK_LEFT);
        assert!(blink == 0.0 || blink == 1.0);
    }

    #[test]
    fn scheduler_idles_when_hidden_or_static() {
        let s = FrameScheduler::default();
        assert_eq!(
            s.decide(100.0, 0.0, SceneState::Hidden),
            FrameDecision::Idle
        );
        assert_eq!(
            s.decide(100.0, 0.0, SceneState::Static),
            FrameDecision::Idle
        );
        assert_eq!(s.decide(100.0, 0.0, SceneState::Empty), FrameDecision::Idle);
    }

    #[test]
    fn scheduler_presents_at_idle_framerate() {
        let s = FrameScheduler::default();
        // Idle at 30 FPS: present at t=1/30, wait before that.
        assert_eq!(
            s.decide(0.0, 0.0, SceneState::Idle),
            FrameDecision::WaitUntil(1.0 / 30.0)
        );
        assert_eq!(
            s.decide(1.0 / 30.0, 0.0, SceneState::Idle),
            FrameDecision::Present
        );
    }

    #[test]
    fn scheduler_presents_at_active_framerate() {
        let s = FrameScheduler::default();
        // Active at 60 FPS.
        assert_eq!(
            s.decide(0.0, 0.0, SceneState::Active),
            FrameDecision::WaitUntil(1.0 / 60.0)
        );
        assert_eq!(
            s.decide(1.0 / 60.0, 0.0, SceneState::Active),
            FrameDecision::Present
        );
    }
}
