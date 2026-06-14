//! Scene snapshot: the recovery and resynchronization mechanism.
//!
//! A [`SceneSnapshot`] fully describes the renderer-visible scene so the host
//! can resynchronize after a renderer restart or protocol fault by sending a
//! single `ApplySceneSnapshot` command. It carries only durable semantic state
//! — never per-frame transforms, mouth values, or raw geometry.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SceneSnapshot {
    pub session_id: String,
    pub sequence: u64,
    pub character: CharacterSnapshot,
    pub window: WindowSnapshot,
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
}
