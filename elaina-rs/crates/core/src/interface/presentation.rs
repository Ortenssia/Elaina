use serde::{Deserialize, Serialize};

pub const PRESENTATION_LAYOUT_SCHEMA_ID: &str = "elaina.renderer.presentation_layout";
pub const PRESENTATION_LAYOUT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionPresentationLayout {
    pub revision: u64,
    pub window: PresentationWindowLayout,
    pub character: PresentationCharacterLayout,
    pub bubble: PresentationBubbleLayout,
}

impl Default for CompanionPresentationLayout {
    fn default() -> Self {
        Self {
            revision: 0,
            window: PresentationWindowLayout::default(),
            character: PresentationCharacterLayout::default(),
            bubble: PresentationBubbleLayout::default(),
        }
    }
}

impl CompanionPresentationLayout {
    pub fn validate(&self) -> std::result::Result<(), String> {
        if self.window.anchor_x.is_some() != self.window.anchor_y.is_some() {
            return Err("window anchors must either both be set or both be omitted".into());
        }
        if !(240..=3840).contains(&self.window.width) {
            return Err("window width must be between 240 and 3840 pixels".into());
        }
        if !(240..=2160).contains(&self.window.height) {
            return Err("window height must be between 240 and 2160 pixels".into());
        }
        if !(-4096..=4096).contains(&self.character.offset_x)
            || !(-4096..=4096).contains(&self.character.offset_y)
        {
            return Err("character offsets must be between -4096 and 4096 pixels".into());
        }
        if !(250..=3000).contains(&self.character.scale_permille) {
            return Err("character scale must be between 250 and 3000 permille".into());
        }
        if !(-4096..=4096).contains(&self.bubble.offset_x)
            || !(-4096..=4096).contains(&self.bubble.offset_y)
        {
            return Err("bubble offsets must be between -4096 and 4096 pixels".into());
        }
        if !(160..=1600).contains(&self.bubble.max_width) {
            return Err("bubble max width must be between 160 and 1600 pixels".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationWindowLayout {
    pub anchor_x: Option<i32>,
    pub anchor_y: Option<i32>,
    pub width: u32,
    pub height: u32,
}

impl Default for PresentationWindowLayout {
    fn default() -> Self {
        Self {
            anchor_x: None,
            anchor_y: None,
            width: 720,
            height: 720,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationCharacterLayout {
    pub offset_x: i32,
    pub offset_y: i32,
    pub scale_permille: u32,
}

impl Default for PresentationCharacterLayout {
    fn default() -> Self {
        Self {
            offset_x: 0,
            offset_y: 0,
            scale_permille: 1000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationBubbleLayout {
    pub offset_x: i32,
    pub offset_y: i32,
    pub max_width: u32,
}

impl Default for PresentationBubbleLayout {
    fn default() -> Self {
        Self {
            offset_x: 0,
            offset_y: 0,
            max_width: 360,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_layout_defaults_and_wire_shape_stay_stable() {
        let layout = CompanionPresentationLayout::default();
        assert!(layout.validate().is_ok());
        let value = serde_json::to_value(layout).unwrap();
        assert_eq!(value["revision"], 0);
        assert_eq!(value["window"]["width"], 720);
        assert_eq!(PRESENTATION_LAYOUT_SCHEMA_VERSION, 1);
    }

    #[test]
    fn presentation_layout_validation_rejects_partial_anchor_and_bad_bounds() {
        let mut layout = CompanionPresentationLayout::default();
        layout.window.anchor_x = Some(10);
        assert!(layout.validate().is_err());
        layout.window.anchor_y = Some(20);
        layout.bubble.max_width = 159;
        assert!(layout.validate().is_err());
    }
}
