//! Scene snapshot: the recovery and resynchronization mechanism.
//!
//! A [`SceneSnapshot`] fully describes the renderer-visible scene so the host
//! can resynchronize after a renderer restart or protocol fault by sending a
//! single `ApplySceneSnapshot` command. It carries only durable semantic state
//! — never per-frame transforms, mouth values, or raw geometry.

use serde::{Deserialize, Serialize};

pub const PRESENTATION_LAYOUT_SCHEMA_ID: &str = "elaina.renderer.presentation_layout";
pub const PRESENTATION_LAYOUT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SceneSnapshot {
    pub session_id: String,
    pub sequence: u64,
    pub character: CharacterSnapshot,
    pub window: WindowSnapshot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentation_layout: Option<PresentationLayoutSnapshot>,
    pub speech: Option<SpeechSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CharacterSnapshot {
    pub bundle_root: String,
    pub outfit_id: String,
    pub mood: String,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub mode: String,
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentationLayoutSnapshot {
    #[serde(default = "default_presentation_layout_schema_id")]
    pub schema_id: String,
    #[serde(default = "default_presentation_layout_schema_version")]
    pub schema_version: u32,
    pub revision: u64,
    pub window: WindowSnapshot,
    pub character: CharacterLayoutSnapshot,
    pub bubble: BubbleLayoutSnapshot,
}

impl Default for PresentationLayoutSnapshot {
    fn default() -> Self {
        Self {
            schema_id: default_presentation_layout_schema_id(),
            schema_version: default_presentation_layout_schema_version(),
            revision: 0,
            window: WindowSnapshot::default(),
            character: CharacterLayoutSnapshot::default(),
            bubble: BubbleLayoutSnapshot::default(),
        }
    }
}

fn default_presentation_layout_schema_id() -> String {
    PRESENTATION_LAYOUT_SCHEMA_ID.into()
}

fn default_presentation_layout_schema_version() -> u32 {
    PRESENTATION_LAYOUT_SCHEMA_VERSION
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterLayoutSnapshot {
    pub offset_x: i32,
    pub offset_y: i32,
    pub scale_permille: u32,
}

impl Default for CharacterLayoutSnapshot {
    fn default() -> Self {
        Self {
            offset_x: 0,
            offset_y: 0,
            scale_permille: 1000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BubbleLayoutSnapshot {
    pub offset_x: i32,
    pub offset_y: i32,
    pub max_width: u32,
}

impl Default for BubbleLayoutSnapshot {
    fn default() -> Self {
        Self {
            offset_x: 0,
            offset_y: 0,
            max_width: 360,
        }
    }
}

/// In-flight speech state at snapshot time. On resync, the host reissues
/// approved segments in order; the renderer must not infer ordering from the
/// snapshot's segment list ordering alone but it MAY use it as a recovery hint.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpeechSnapshot {
    pub turn_id: String,
    pub speech_id: String,
    pub finalized: bool,
    pub last_played_segment_id: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_round_trips_through_json() {
        let snap = SceneSnapshot {
            session_id: "s1".into(),
            sequence: 7,
            character: CharacterSnapshot {
                bundle_root: "bundle://elaina/default".into(),
                outfit_id: "private".into(),
                mood: "happy".into(),
                visible: true,
            },
            window: WindowSnapshot {
                mode: "overlay".into(),
                anchor_x: 100,
                anchor_y: 200,
                width: 400,
                height: 600,
            },
            presentation_layout: Some(PresentationLayoutSnapshot {
                schema_id: PRESENTATION_LAYOUT_SCHEMA_ID.into(),
                schema_version: PRESENTATION_LAYOUT_SCHEMA_VERSION,
                revision: 3,
                window: WindowSnapshot {
                    mode: "overlay".into(),
                    anchor_x: 100,
                    anchor_y: 200,
                    width: 400,
                    height: 600,
                },
                character: CharacterLayoutSnapshot {
                    offset_x: 20,
                    offset_y: -10,
                    scale_permille: 1100,
                },
                bubble: BubbleLayoutSnapshot {
                    offset_x: 5,
                    offset_y: 10,
                    max_width: 420,
                },
            }),
            speech: Some(SpeechSnapshot {
                turn_id: "t1".into(),
                speech_id: "sp1".into(),
                finalized: false,
                last_played_segment_id: 2,
            }),
        };
        let json = serde_json::to_string(&snap).unwrap();
        let back: SceneSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(snap, back);
    }

    #[test]
    fn layout_snapshot_is_optional_for_legacy_recovery_frames() {
        let json = r#"{
            "session_id":"legacy",
            "sequence":1,
            "character":{"bundle_root":"","outfit_id":"","mood":"","visible":true},
            "window":{"mode":"overlay","anchor_x":1,"anchor_y":2,"width":720,"height":720},
            "speech":null
        }"#;
        let snapshot: SceneSnapshot = serde_json::from_str(json).unwrap();
        assert!(snapshot.presentation_layout.is_none());
    }
}
