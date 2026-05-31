use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::interface::object::AppObject;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Bounds {
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.x
            && point.x <= self.x + self.width
            && point.y >= self.y
            && point.y <= self.y + self.height
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HitBehavior {
    PassThrough,
    Interactive,
    Drag,
    Block,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HitRegion {
    pub id: String,
    pub bounds: Bounds,
    pub behavior: HitBehavior,
    #[serde(default)]
    pub alpha_threshold: Option<u8>,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderState {
    pub object_id: String,
    pub visible: bool,
    pub z_index: i32,
    #[serde(default)]
    pub bounds: Option<Bounds>,
    #[serde(default)]
    pub hit_regions: Vec<HitRegion>,
    #[serde(default)]
    pub payload: Value,
}

pub trait RenderableObject: AppObject {
    fn render_state(&self) -> RenderState;
    fn update_render_state(
        &self,
        visible: bool,
        z_index: i32,
        bounds: Option<Bounds>,
        hit_regions: Vec<HitRegion>,
    ) -> crate::Result<()>;
}

pub trait HitTestSource: Send + Sync {
    fn hit_regions(&self) -> Vec<HitRegion>;
    fn hit_test(&self, point: Point) -> Option<HitRegion>;
}
