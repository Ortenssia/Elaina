use serde::{Deserialize, Serialize};

/// Live2D/PSD character rendering state — updated by EventBus events,
/// polled by the Tauri frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Live2DState {
    pub mouth_open: f64,
    pub mood: String,
    pub motion_group: String,
    pub tilt_x: f64,
    pub tilt_y: f64,
    pub blink_scale: f64,
    pub breath_phase: f64,
}

impl Default for Live2DState {
    fn default() -> Self {
        Self {
            mouth_open: 0.0,
            mood: "Normal".into(),
            motion_group: "Idle".into(),
            tilt_x: 0.0,
            tilt_y: 0.0,
            blink_scale: 1.0,
            breath_phase: 0.0,
        }
    }
}
