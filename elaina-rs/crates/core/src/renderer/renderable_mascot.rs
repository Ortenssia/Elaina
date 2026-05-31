use serde_json::Value;
use std::sync::RwLock;

use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::renderer::{
    Bounds, HitRegion, HitTestSource, Point, RenderState, RenderableObject,
};

pub struct RenderableMascot {
    metadata: ObjectMetadata,
    state: RwLock<RenderState>,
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
            state: RwLock::new(initial_state),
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
            state.visible = visible;
            state.z_index = z_index;
            state.bounds = bounds;
            state.hit_regions = hit_regions;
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
        self.state.read().unwrap().clone()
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
        if state.visible {
            state.hit_regions.clone()
        } else {
            Vec::new()
        }
    }

    fn hit_test(&self, point: Point) -> Option<HitRegion> {
        let state = self.state.read().unwrap();
        if !state.visible {
            return None;
        }
        for region in &state.hit_regions {
            if region.bounds.contains(point) {
                return Some(region.clone());
            }
        }
        None
    }
}
