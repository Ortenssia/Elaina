//! Renderer-local scene state.
//!
//! This slice owns only the durable scene summary the lifecycle needs. The
//! full semantic node graph, animation parameters, and (later) GPU resources
//! arrive in Slice 3 (`render-bundle`) and Slice 5 (GPU parity). Keeping the
//! scene minimal here lets the lifecycle/host handshake land without coupling
//! to asset loading.

use elaina_render_protocol::snapshot::SceneSnapshot;

/// High-level scene state. The core mutates this in response to commands and
/// derives a recovery snapshot from it on resync.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub state: SceneState,
    /// Character bundle root last applied, if any. Resolved and authorized by
    /// the host.
    pub bundle_root: Option<String>,
    /// Active outfit id, if any.
    pub outfit_id: Option<String>,
    /// Whether the character is visible.
    pub visible: bool,
}

/// Coarse visibility/animation state driving the frame scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SceneState {
    /// No character loaded yet.
    #[default]
    Empty,
    /// Loaded but not visible.
    Hidden,
    /// Visible and static; no motion required.
    Static,
    /// Visible with idle breathing/blink.
    Idle,
    /// Visible with active motion, speech, or drag.
    Active,
}

impl Scene {
    /// Apply a recovery snapshot. Used on resync after a renderer restart.
    pub fn apply_snapshot(&mut self, snapshot: &SceneSnapshot) {
        self.bundle_root = Some(snapshot.character.bundle_root.clone());
        self.outfit_id = Some(snapshot.character.outfit_id.clone());
        self.visible = snapshot.character.visible;
        self.state = if snapshot.character.visible {
            SceneState::Idle
        } else {
            SceneState::Hidden
        };
    }

    /// Derive a recovery snapshot from the current scene. The host fills in
    /// session/sequence/window/speech fields it owns.
    pub fn derive_snapshot(&self) -> SceneSnapshot {
        SceneSnapshot {
            session_id: String::new(),
            sequence: 0,
            character: elaina_render_protocol::snapshot::CharacterSnapshot {
                bundle_root: self.bundle_root.clone().unwrap_or_default(),
                outfit_id: self.outfit_id.clone().unwrap_or_default(),
                mood: String::new(),
                visible: self.visible,
            },
            window: Default::default(),
            presentation_layout: None,
            speech: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaina_render_protocol::snapshot::CharacterSnapshot;

    #[test]
    fn snapshot_round_trips_through_scene() {
        let mut scene = Scene::default();
        let snap = SceneSnapshot {
            session_id: "s".into(),
            sequence: 1,
            character: CharacterSnapshot {
                bundle_root: "bundle://elaina/default".into(),
                outfit_id: "private".into(),
                mood: "happy".into(),
                visible: true,
            },
            window: Default::default(),
            presentation_layout: None,
            speech: None,
        };
        scene.apply_snapshot(&snap);
        assert_eq!(scene.state, SceneState::Idle);
        assert!(scene.visible);
        let back = scene.derive_snapshot();
        assert_eq!(back.character.bundle_root, "bundle://elaina/default");
        assert_eq!(back.character.outfit_id, "private");
    }
}
