use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolbarState {
    pub keyboard_open: bool,
    pub voice_enabled: bool,
    pub mic_active: bool,
    pub show_settings: bool,
    pub window_hovered: bool,
    pub is_visible: bool,
}

impl ToolbarState {
    pub fn is_controls_visible(&self) -> bool {
        self.window_hovered || self.keyboard_open || self.show_settings
    }
}
