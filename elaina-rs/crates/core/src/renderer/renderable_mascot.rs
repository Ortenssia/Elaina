use super::hit_index::HitLookup;
use serde_json::Value;
use std::sync::{Arc, Mutex, RwLock};

use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::renderer::{
    Bounds, HitRegion, HitTestSource, Point, RenderState, RenderableObject,
};

pub struct RenderableMascot {
    metadata: ObjectMetadata,
    state: RwLock<Arc<IndexedState>>,
}

struct IndexedState {
    render: RenderState,
    lookup: Arc<Mutex<HitLookup>>,
}

impl RenderableMascot {
    pub fn new() -> Self {
        let metadata = ObjectMetadata::new(
            "renderer.mascot",
            ObjectType::Component,
            "Mascot Rendering Component",
        );
        let initial_state = RenderState {
            object_id: "renderer.mascot".to_string(),
            visible: true,
            z_index: 10,
            bounds: None,
            hit_regions: Vec::new(),
            payload: Value::Null,
        };
        Self {
            metadata,
            state: RwLock::new(Arc::new(IndexedState {
                render: initial_state,
                lookup: Arc::new(Mutex::new(HitLookup::default())),
            })),
        }
    }

    pub fn update_state(
        &self,
        visible: bool,
        z_index: i32,
        bounds: Option<Bounds>,
        hit_regions: Vec<HitRegion>,
    ) {
        if let Ok(mut state) = self.state.write() {
            // The lookup stores indices only. Identical geometry can reuse it
            // across heartbeats while returned IDs/metadata come from new data.
            let unchanged = state.render.hit_regions.len() == hit_regions.len()
                && state
                    .render
                    .hit_regions
                    .iter()
                    .zip(&hit_regions)
                    .all(|(old, new)| old.bounds == new.bounds);
            let lookup = if unchanged {
                state.lookup.clone()
            } else {
                Arc::new(Mutex::new(HitLookup::default()))
            };
            *state = Arc::new(IndexedState {
                render: RenderState {
                    object_id: state.render.object_id.clone(),
                    visible,
                    z_index,
                    bounds,
                    hit_regions,
                    payload: state.render.payload.clone(),
                },
                lookup,
            });
        }
    }
}

impl AppObject for RenderableMascot {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_renderable(&self) -> Option<&dyn RenderableObject> {
        Some(self)
    }

    fn as_hit_test(&self) -> Option<&dyn HitTestSource> {
        Some(self)
    }
}

impl RenderableObject for RenderableMascot {
    fn render_state(&self) -> RenderState {
        self.state.read().unwrap().render.clone()
    }

    fn update_render_state(
        &self,
        visible: bool,
        z_index: i32,
        bounds: Option<Bounds>,
        hit_regions: Vec<HitRegion>,
    ) -> crate::Result<()> {
        self.update_state(visible, z_index, bounds, hit_regions);
        Ok(())
    }
}

impl HitTestSource for RenderableMascot {
    fn hit_regions(&self) -> Vec<HitRegion> {
        let state = self.state.read().unwrap();
        if state.render.visible {
            state.render.hit_regions.clone()
        } else {
            Vec::new()
        }
    }

    fn hit_test(&self, point: Point) -> Option<HitRegion> {
        // Keep a coherent immutable snapshot without holding the publication
        // lock during a scan or the occasional lazy index build.
        let state = self.state.read().unwrap().clone();
        if !state.render.visible {
            return None;
        }
        let hit = state
            .lookup
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .hit(&state.render.hit_regions, point)
            .cloned();
        hit
    }
}
