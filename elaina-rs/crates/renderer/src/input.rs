//! Renderer-local hit testing, dragging, and semantic input events.
//!
//! This module performs z-aware hit testing against the renderer-local scene
//! and owns the drag state machine. It emits semantic [`InputEvent`]s the host
//! forwards as protocol events. The planning record's core rule for this slice
//! is "do not use periodic geometry synchronization": hit testing runs against
//! renderer-owned bundle geometry and texture alpha, never geometry polled
//! from the host.

use std::collections::HashMap;

use elaina_render_bundle::{CharacterRenderBundle, HitMask, NodeKind, SceneNode};

/// A point in canvas coordinates (matching the bundle's `x`/`y` convention).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanvasPoint {
    pub x: f32,
    pub y: f32,
}

/// A semantic input event the renderer emits locally. The host forwards these
/// as protocol `Hit` / `DragStarted` / `DragMoved` / `DragFinished` events.
#[derive(Debug, Clone, PartialEq)]
pub enum InputEvent {
    /// A click/tap landed on a hit zone.
    Hit { zone: String, point: CanvasPoint },
    /// A drag began on a hit zone.
    DragStarted { zone: String, origin: CanvasPoint },
    /// A drag moved; delta is relative to the previous move.
    DragMoved { delta_x: i32, delta_y: i32 },
    /// A drag ended.
    DragFinished { final_point: CanvasPoint },
}

/// The hit tester. Constructed from a bundle; recomputed only when the bundle
/// changes (character/outfit load), not per-frame.
#[derive(Debug, Clone)]
pub struct HitTester {
    /// Visible sprite nodes in back-to-front order (front first for hit
    /// priority).
    nodes_front_first: Vec<NodeRect>,
    /// Semantic hit masks from the bundle.
    masks: Vec<HitMask>,
}

#[derive(Debug, Clone, PartialEq)]
struct NodeRect {
    node_id: String,
    z_index: i32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    alpha: Option<NodeAlphaMask>,
}

/// A compact one-bit alpha mask for a single rendered node.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeAlphaMask {
    node_id: String,
    width: u32,
    height: u32,
    opaque_bits: Vec<u8>,
}

impl NodeAlphaMask {
    /// Build a compact mask from RGBA8 texture bytes. Very low alpha values
    /// remain click-through so filtered transparent edges do not trap input.
    pub fn from_rgba8(
        node_id: impl Into<String>,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Option<Self> {
        let pixel_count = width.checked_mul(height)? as usize;
        if rgba.len() != pixel_count.checked_mul(4)? {
            return None;
        }
        let mut opaque_bits = vec![0u8; pixel_count.div_ceil(8)];
        for (index, pixel) in rgba.chunks_exact(4).enumerate() {
            if pixel[3] > 8 {
                opaque_bits[index / 8] |= 1 << (index % 8);
            }
        }
        Some(Self {
            node_id: node_id.into(),
            width,
            height,
            opaque_bits,
        })
    }

    fn is_opaque(&self, x: u32, y: u32) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let index = (y * self.width + x) as usize;
        self.opaque_bits
            .get(index / 8)
            .map(|byte| byte & (1 << (index % 8)) != 0)
            .unwrap_or(false)
    }
}

impl HitTester {
    /// Build a hit tester from a bundle. Only visible sprite nodes participate.
    pub fn from_bundle(bundle: &CharacterRenderBundle) -> Self {
        Self::from_bundle_with_alpha(bundle, Vec::new())
    }

    /// Build a hit tester with renderer-decoded per-node alpha masks.
    pub fn from_bundle_with_alpha(
        bundle: &CharacterRenderBundle,
        alpha_masks: Vec<NodeAlphaMask>,
    ) -> Self {
        let mut alpha_by_node: HashMap<String, NodeAlphaMask> = alpha_masks
            .into_iter()
            .map(|mask| (mask.node_id.clone(), mask))
            .collect();
        let mut rects: Vec<NodeRect> = bundle
            .nodes
            .iter()
            .filter(|n| is_hittable(n))
            .map(|n| NodeRect {
                node_id: n.id.clone(),
                z_index: n.z_index,
                x: n.layer.x,
                y: n.layer.y,
                width: n.layer.width,
                height: n.layer.height,
                alpha: alpha_by_node.remove(&n.id),
            })
            .collect();
        // Front-first: higher z_index wins on overlapping hits.
        rects.sort_by(|a, b| b.z_index.cmp(&a.z_index));
        Self {
            nodes_front_first: rects,
            masks: bundle.hit_masks.clone(),
        }
    }

    /// Test a point against the scene. Returns the topmost node id whose
    /// rectangle contains the point, plus the semantic zone (if any) that node
    /// belongs to.
    pub fn hit_test(&self, point: CanvasPoint) -> Option<HitResult> {
        for rect in &self.nodes_front_first {
            if rect.contains(point) {
                let zone = self.zone_for_node(&rect.node_id);
                return Some(HitResult {
                    node_id: rect.node_id.clone(),
                    zone,
                });
            }
        }
        None
    }

    fn zone_for_node(&self, node_id: &str) -> Option<String> {
        // First mask that lists this node wins; masks are priority-ordered.
        for mask in &self.masks {
            if mask.node_ids.iter().any(|id| id == node_id) {
                return Some(mask.zone.clone());
            }
        }
        None
    }

    /// Number of hittable nodes (visible sprites) the tester was built from.
    pub fn hit_count(&self) -> usize {
        self.nodes_front_first.len()
    }

    /// Number of semantic hit masks/zones.
    pub fn mask_count(&self) -> usize {
        self.masks.len()
    }
}

impl NodeRect {
    fn contains(&self, p: CanvasPoint) -> bool {
        let x0 = self.x as f32;
        let y0 = self.y as f32;
        let x1 = x0 + self.width as f32;
        let y1 = y0 + self.height as f32;
        if !(p.x >= x0 && p.x < x1 && p.y >= y0 && p.y < y1) {
            return false;
        }
        let Some(alpha) = &self.alpha else {
            return true;
        };
        if self.width == 0 || self.height == 0 {
            return false;
        }
        let local_x = ((p.x - x0) / self.width as f32 * alpha.width as f32)
            .floor()
            .clamp(0.0, alpha.width.saturating_sub(1) as f32) as u32;
        let local_y = ((p.y - y0) / self.height as f32 * alpha.height as f32)
            .floor()
            .clamp(0.0, alpha.height.saturating_sub(1) as f32) as u32;
        alpha.is_opaque(local_x, local_y)
    }
}

fn is_hittable(n: &SceneNode) -> bool {
    matches!(n.kind, NodeKind::Sprite) && n.visible
}

/// A hit-test result.
#[derive(Debug, Clone, PartialEq)]
pub struct HitResult {
    pub node_id: String,
    pub zone: Option<String>,
}

/// Drag state machine. Owns whether a drag is active and translates raw
/// point input into semantic drag events.
#[derive(Debug, Clone, Default)]
pub struct DragState {
    active: Option<Drag>,
}

#[derive(Debug, Clone, PartialEq)]
struct Drag {
    zone: String,
    origin: CanvasPoint,
    last_point: CanvasPoint,
    phase: DragPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragPhase {
    Pressed,
    Dragging,
}

/// Drag gesture policy: a press starts a drag only if it lands on an opaque
/// rendered node, so transparent background clicks pass through.
#[derive(Debug, Clone, Copy)]
pub struct DragPolicy {
    /// Pixel movement before a press becomes a drag (dead-zone radius).
    pub start_threshold_px: f32,
}

impl Default for DragPolicy {
    fn default() -> Self {
        Self {
            start_threshold_px: 3.0,
        }
    }
}

impl DragState {
    /// Returns whether a drag is currently active.
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// Returns whether a pending press crossed the drag threshold.
    pub fn is_dragging(&self) -> bool {
        self.active
            .as_ref()
            .map(|drag| drag.phase == DragPhase::Dragging)
            .unwrap_or(false)
    }

    /// Process a press at `point`. If it lands on a zone, a potential drag is
    /// armed; the first move beyond the threshold starts it.
    pub fn on_press(
        &mut self,
        point: CanvasPoint,
        tester: &HitTester,
        _policy: DragPolicy,
    ) -> Option<InputEvent> {
        if let Some(hit) = tester.hit_test(point) {
            self.active = Some(Drag {
                zone: hit.zone.unwrap_or(hit.node_id),
                origin: point,
                last_point: point,
                phase: DragPhase::Pressed,
            });
            return None;
        }
        self.active = None;
        None
    }

    /// Process a move. The first threshold crossing emits DragStarted;
    /// subsequent moves emit deltas relative to the previous accepted point.
    pub fn on_move(&mut self, point: CanvasPoint, policy: DragPolicy) -> Option<InputEvent> {
        let drag = self.active.as_mut()?;
        let dx = point.x - drag.last_point.x;
        let dy = point.y - drag.last_point.y;
        if dx.abs() < policy.start_threshold_px && dy.abs() < policy.start_threshold_px {
            return None;
        }
        if drag.phase == DragPhase::Pressed {
            drag.phase = DragPhase::Dragging;
            drag.last_point = point;
            return Some(InputEvent::DragStarted {
                zone: drag.zone.clone(),
                origin: drag.origin,
            });
        }
        let delta_x = dx.round() as i32;
        let delta_y = dy.round() as i32;
        drag.last_point = point;
        Some(InputEvent::DragMoved { delta_x, delta_y })
    }

    /// Process a release. A press that never crossed the threshold is a Hit;
    /// an active drag finishes instead.
    pub fn on_release(&mut self, point: CanvasPoint) -> Option<InputEvent> {
        let drag = self.active.take()?;
        match drag.phase {
            DragPhase::Pressed => Some(InputEvent::Hit {
                zone: drag.zone,
                point,
            }),
            DragPhase::Dragging => Some(InputEvent::DragFinished { final_point: point }),
        }
    }

    /// Cancel any in-flight drag (e.g. on device loss or renderer restart).
    pub fn cancel(&mut self) {
        self.active = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaina_render_bundle::{
        BlendMode, BundleManifest, LayerNode, NodeKind, OptionalExpression, ParameterDefinition,
        SceneNode, TextureAtlasPage, SCHEMA_VERSION,
    };

    fn bundle_with_nodes(nodes: Vec<SceneNode>, masks: Vec<HitMask>) -> CharacterRenderBundle {
        CharacterRenderBundle {
            manifest: BundleManifest {
                schema_version: SCHEMA_VERSION,
                source_character: "elaina".into(),
                source_outfit: "t".into(),
                source_content_hash: "h".into(),
                canvas_width: 1000,
                canvas_height: 1000,
                compiler_name: "test".into(),
                compiler_version: "0.1.0".into(),
            },
            texture_atlas_pages: vec![TextureAtlasPage {
                page_id: "p0".into(),
                reference: "textures/a.png".into(),
                width: 10,
                height: 10,
            }],
            nodes,
            hit_masks: masks,
            parameters: Vec::<ParameterDefinition>::new(),
            optional_expression: Vec::<OptionalExpression>::new(),
        }
    }

    fn sprite(id: &str, z: i32, x: i32, y: i32, w: u32, h: u32, visible: bool) -> SceneNode {
        SceneNode {
            id: id.into(),
            kind: NodeKind::Sprite,
            z_index: z,
            visible,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            layer: LayerNode {
                name: id.into(),
                page_id: "p0".into(),
                x,
                y,
                width: w,
                height: h,
                depth: None,
            },
            pivot: None,
        }
    }

    #[test]
    fn hit_test_returns_topmost_node_on_overlap() {
        // Back node z=0 covers (0,0)-(100,100); front node z=5 covers
        // (10,10)-(50,50). A click at (20,20) must hit the front node.
        let bundle = bundle_with_nodes(
            vec![
                sprite("back", 0, 0, 0, 100, 100, true),
                sprite("front", 5, 10, 10, 40, 40, true),
            ],
            vec![],
        );
        let tester = HitTester::from_bundle(&bundle);
        let hit = tester.hit_test(CanvasPoint { x: 20.0, y: 20.0 }).unwrap();
        assert_eq!(hit.node_id, "front");
    }

    #[test]
    fn hit_test_skips_invisible_nodes() {
        let bundle = bundle_with_nodes(
            vec![
                sprite("back", 0, 0, 0, 100, 100, true),
                sprite("hidden_front", 5, 10, 10, 40, 40, false),
            ],
            vec![],
        );
        let tester = HitTester::from_bundle(&bundle);
        let hit = tester.hit_test(CanvasPoint { x: 20.0, y: 20.0 }).unwrap();
        assert_eq!(hit.node_id, "back");
    }

    #[test]
    fn hit_test_miss_returns_none() {
        let bundle = bundle_with_nodes(vec![sprite("only", 0, 0, 0, 10, 10, true)], vec![]);
        let tester = HitTester::from_bundle(&bundle);
        assert!(tester
            .hit_test(CanvasPoint { x: 500.0, y: 500.0 })
            .is_none());
    }

    #[test]
    fn hit_test_resolves_semantic_zone_from_mask() {
        let bundle = bundle_with_nodes(
            vec![sprite("eye", 0, 100, 100, 20, 20, true)],
            vec![HitMask {
                zone: "face".into(),
                node_ids: vec!["eye".into()],
            }],
        );
        let tester = HitTester::from_bundle(&bundle);
        let hit = tester.hit_test(CanvasPoint { x: 105.0, y: 105.0 }).unwrap();
        assert_eq!(hit.zone.as_deref(), Some("face"));
    }

    #[test]
    fn alpha_mask_keeps_transparent_pixels_click_through() {
        let bundle = bundle_with_nodes(vec![sprite("body", 0, 0, 0, 2, 2, true)], vec![]);
        let rgba = [
            255, 255, 255, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0,
        ];
        let mask = NodeAlphaMask::from_rgba8("body", 2, 2, &rgba).unwrap();
        let tester = HitTester::from_bundle_with_alpha(&bundle, vec![mask]);
        assert!(tester.hit_test(CanvasPoint { x: 0.25, y: 0.25 }).is_none());
        assert_eq!(
            tester
                .hit_test(CanvasPoint { x: 1.25, y: 0.25 })
                .unwrap()
                .node_id,
            "body"
        );
    }

    #[test]
    fn drag_state_starts_after_threshold() {
        let bundle = bundle_with_nodes(
            vec![sprite("eye", 0, 0, 0, 50, 50, true)],
            vec![HitMask {
                zone: "face".into(),
                node_ids: vec!["eye".into()],
            }],
        );
        let tester = HitTester::from_bundle(&bundle);
        let mut drag = DragState::default();
        let policy = DragPolicy::default();

        // Press on the face zone arms a possible click/drag.
        let evt = drag.on_press(CanvasPoint { x: 10.0, y: 10.0 }, &tester, policy);
        assert!(evt.is_none());
        assert!(drag.is_active());
        assert!(!drag.is_dragging());

        // Small move under threshold emits nothing.
        assert!(drag
            .on_move(CanvasPoint { x: 11.0, y: 11.0 }, policy)
            .is_none());

        // The first larger move starts the drag without also reporting a
        // duplicate movement.
        let started = drag
            .on_move(CanvasPoint { x: 25.0, y: 10.0 }, policy)
            .unwrap();
        assert!(matches!(started, InputEvent::DragStarted { .. }));
        assert!(drag.is_dragging());

        // Later movement emits a delta from the threshold-crossing point.
        let moved = drag
            .on_move(CanvasPoint { x: 30.0, y: 12.0 }, policy)
            .unwrap();
        assert!(matches!(
            moved,
            InputEvent::DragMoved {
                delta_x: 5,
                delta_y: 2
            }
        ));

        // Release finishes the drag.
        let finished = drag.on_release(CanvasPoint { x: 32.0, y: 13.0 }).unwrap();
        assert!(matches!(finished, InputEvent::DragFinished { .. }));
        assert!(!drag.is_active());
    }

    #[test]
    fn release_without_drag_emits_node_hit() {
        let bundle = bundle_with_nodes(vec![sprite("bg", 0, 0, 0, 50, 50, true)], vec![]);
        let tester = HitTester::from_bundle(&bundle);
        let mut drag = DragState::default();
        let evt = drag.on_press(
            CanvasPoint { x: 10.0, y: 10.0 },
            &tester,
            DragPolicy::default(),
        );
        assert!(evt.is_none());
        assert!(drag.is_active());
        let hit = drag.on_release(CanvasPoint { x: 10.0, y: 10.0 }).unwrap();
        assert!(matches!(
            hit,
            InputEvent::Hit { zone, .. } if zone == "bg"
        ));
        assert!(!drag.is_active());
    }

    #[test]
    fn cancel_clears_in_flight_drag() {
        let bundle = bundle_with_nodes(
            vec![sprite("eye", 0, 0, 0, 50, 50, true)],
            vec![HitMask {
                zone: "face".into(),
                node_ids: vec!["eye".into()],
            }],
        );
        let tester = HitTester::from_bundle(&bundle);
        let mut drag = DragState::default();
        drag.on_press(
            CanvasPoint { x: 10.0, y: 10.0 },
            &tester,
            DragPolicy::default(),
        );
        assert!(drag.is_active());
        drag.cancel();
        assert!(!drag.is_active());
    }
}
