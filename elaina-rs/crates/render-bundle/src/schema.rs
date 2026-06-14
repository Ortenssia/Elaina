//! Typed character render bundle schema (v1).
//!
//! The schema is the durable contract between the compiler, the validator, and
//! the renderer. It supports sprite nodes from the first release and declares
//! optional mesh/bone/mask/constraint/parameter-graph/physics contracts so
//! later slices can implement them without changing the base format.
//!
//! Serialization is canonical JSON: keys are emitted in the order they are
//! declared (struct field order) so bundle generation is deterministic.

use serde::{Deserialize, Serialize};

/// Bundle schema version. v1 supports sprite nodes plus declared optional
/// capabilities.
pub const SCHEMA_VERSION: SchemaVersion = SchemaVersion { major: 1, minor: 0 };

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaVersion {
    pub major: u32,
    pub minor: u32,
}

/// The top-level bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterRenderBundle {
    pub manifest: BundleManifest,
    /// Relative texture atlas page references (no absolute paths).
    pub texture_atlas_pages: Vec<TextureAtlasPage>,
    /// Semantic node graph (sprite nodes first; optional kinds declared but
    /// minimal in v1).
    pub nodes: Vec<SceneNode>,
    /// Semantic hit masks / hit zones.
    pub hit_masks: Vec<HitMask>,
    /// Animation parameter definitions referenced by nodes and the renderer's
    /// parameter model.
    pub parameters: Vec<ParameterDefinition>,
    /// Declared optional expression capabilities. A sprite-only bundle has an
    /// empty list here and the renderer takes the smallest sprite-scene path.
    pub optional_expression: Vec<OptionalExpression>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BundleManifest {
    pub schema_version: SchemaVersion,
    /// Source identifier (character/outfit) this bundle was compiled from.
    pub source_character: String,
    pub source_outfit: String,
    /// Stable content hash of the source assets used to compile this bundle.
    /// Two bundles with equal `source_content_hash` are byte-identical.
    pub source_content_hash: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    /// Compiler that produced this bundle, for diagnostics.
    pub compiler_name: String,
    pub compiler_version: String,
}

/// A texture atlas page. `reference` is relative to the bundle root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextureAtlasPage {
    /// Stable id referenced by nodes.
    pub page_id: String,
    /// Relative path within the bundle root (e.g. `textures/01_backhair.png`).
    pub reference: String,
    pub width: u32,
    pub height: u32,
}

/// Stable node identifier. Drawn from the source layer filename stem to keep
/// bundles debuggable.
pub type NodeId = String;

/// Discriminant for [`SceneNode::kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// A textured quad. The base, always-supported node kind.
    Sprite,
    /// Declared but minimal in v1: a deformable mesh attached to a sprite.
    Mesh,
    /// Declared but minimal in v1: a skeletal bone.
    Bone,
    /// Declared but minimal in v1: a mask region.
    Mask,
}

/// A scene node. v1 ships sprite nodes; the other kinds are declared so the
/// schema is stable when Slice 11 implements them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneNode {
    pub id: NodeId,
    pub kind: NodeKind,
    /// Z-order; ascending = back-to-front, mirroring the source `z_index`.
    pub z_index: i32,
    pub visible: bool,
    pub opacity: f64,
    pub blend_mode: BlendMode,
    /// The layer node payload (sprite data, etc.).
    pub layer: LayerNode,
    /// Optional pivot for parallax / rotation. Absent on plain sprite bundles.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub pivot: Option<Pivot>,
}

/// The sprite-layer payload. Matches the source layer entry exactly so the
/// compiler is a faithful, lossless conversion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerNode {
    /// Human-readable source layer name (debugging).
    pub name: String,
    /// Atlas page id this layer samples.
    pub page_id: String,
    /// Absolute canvas coordinates of the cropped layer's top-left (matches
    /// source `x`/`y`).
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Parallax depth (advisory; never replaces z-order).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub depth: Option<f64>,
}

/// A parallax/rotation pivot on a layer. Optional v1 contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pivot {
    /// Pivot in layer-local normalized coordinates [0..1].
    pub u: f64,
    pub v: f64,
}

/// Semantic hit mask / zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitMask {
    /// Stable semantic zone name the renderer emits on hit events.
    pub zone: String,
    /// Node ids participating in this zone, in priority order.
    pub node_ids: Vec<NodeId>,
}

/// Animation parameter definition. Names match the renderer's parameter model
/// (`gaze_x`, `breath`, `blink_left`, `mouth_open`, ...).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterDefinition {
    pub name: String,
    /// Minimum, default, maximum values.
    pub min: f64,
    pub default: f64,
    pub max: f64,
}

/// A declared optional expression capability. Slice 11 implements them; v1
/// only declares the contract so a renderer can degrade visibly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionalExpression {
    pub capability: String,
    /// Whether this bundle actually supplies data for the capability. The
    /// renderer reports `supported` when `declared=true`, otherwise
    /// `unsupported` with a safe sprite fallback.
    pub declared: bool,
}

/// Blend mode mirror of the PSD/Canvas2D set used by the source. Default is
/// `Normal`. Unknown blend modes at compile time map to `Normal` and the
/// compiler records a warning rather than failing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl Default for BlendMode {
    fn default() -> Self {
        BlendMode::Normal
    }
}

impl BlendMode {
    /// Parse the source `blend_mode` string (PSD enum lowercased, `_`→`-`).
    /// Unknown values map to `Normal`.
    pub fn from_source_str(s: &str) -> Self {
        match s {
            "normal" => BlendMode::Normal,
            "multiply" => BlendMode::Multiply,
            "screen" => BlendMode::Screen,
            "overlay" => BlendMode::Overlay,
            "darken" => BlendMode::Darken,
            "lighten" => BlendMode::Lighten,
            "color-dodge" | "colordodge" => BlendMode::ColorDodge,
            "color-burn" | "colorburn" => BlendMode::ColorBurn,
            "hard-light" | "hardlight" => BlendMode::HardLight,
            "soft-light" | "softlight" => BlendMode::SoftLight,
            "difference" => BlendMode::Difference,
            "exclusion" => BlendMode::Exclusion,
            "hue" => BlendMode::Hue,
            "saturation" => BlendMode::Saturation,
            "color" => BlendMode::Color,
            "luminosity" => BlendMode::Luminosity,
            _ => BlendMode::Normal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_version_is_v1_0() {
        assert_eq!(SCHEMA_VERSION.major, 1);
        assert_eq!(SCHEMA_VERSION.minor, 0);
    }

    #[test]
    fn bundle_round_trips_through_json() {
        let bundle = CharacterRenderBundle {
            manifest: BundleManifest {
                schema_version: SCHEMA_VERSION,
                source_character: "elaina".into(),
                source_outfit: "private".into(),
                source_content_hash: "abc".into(),
                canvas_width: 1280,
                canvas_height: 1280,
                compiler_name: "elaina-render-bundle".into(),
                compiler_version: "0.1.0".into(),
            },
            texture_atlas_pages: vec![TextureAtlasPage {
                page_id: "p0".into(),
                reference: "textures/00_base.png".into(),
                width: 100,
                height: 100,
            }],
            nodes: vec![SceneNode {
                id: "00_base".into(),
                kind: NodeKind::Sprite,
                z_index: 0,
                visible: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                layer: LayerNode {
                    name: "base".into(),
                    page_id: "p0".into(),
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 100,
                    depth: Some(0.5),
                },
                pivot: None,
            }],
            hit_masks: vec![HitMask {
                zone: "face".into(),
                node_ids: vec!["00_base".into()],
            }],
            parameters: vec![ParameterDefinition {
                name: "breath".into(),
                min: 0.0,
                default: 0.0,
                max: 1.0,
            }],
            optional_expression: vec![],
        };
        let json = serde_json::to_string_pretty(&bundle).unwrap();
        let back: CharacterRenderBundle = serde_json::from_str(&json).unwrap();
        assert_eq!(bundle, back);
    }

    #[test]
    fn unknown_blend_mode_falls_back_to_normal() {
        assert_eq!(BlendMode::from_source_str("not-a-mode"), BlendMode::Normal);
        assert_eq!(
            BlendMode::from_source_str("color-dodge"),
            BlendMode::ColorDodge
        );
    }
}
