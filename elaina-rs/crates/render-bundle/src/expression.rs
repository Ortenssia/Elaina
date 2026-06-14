//! Open PSD expression capability contracts (Slice 11).
//!
//! These types declare the optional advanced-expression data a bundle MAY
//! supply on top of sprite nodes: local deformable mesh nodes, bone
//! hierarchies, constraints, parameter-graph bindings, hair/clothing spring
//! physics, and phoneme-aware mouth shapes. The v1 schema in [`crate::schema`]
//! already declares `NodeKind::Mesh`/`Bone`/`Mask`; this module defines the
//! typed payloads and the capability descriptors.
//!
//! Every capability is **optional**: a sprite-only bundle omits them entirely
//! and the renderer takes the smallest sprite-scene path. Unsupported
//! capabilities degrade visibly to the closest supported sprite behavior
//! rather than failing the character. None of these introduce a proprietary
//! runtime dependency (see RENDERER_DEPENDENCY_POLICY.md).

use serde::{Deserialize, Serialize};

use crate::schema::{OptionalExpression, SceneNode};

/// Catalog of declared optional expression capabilities. A bundle lists the
/// ones it supplies via [`OptionalExpression`] entries; this enum is the
/// stable capability name set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpressionCapability {
    /// Explicit pivots and constraints on layers (parallax/rotation anchors).
    PivotsConstraints,
    /// Parameter mappings binding renderer parameters to node transforms.
    ParameterMappings,
    /// Local deformable mesh nodes for selected PSD parts.
    DeformableMesh,
    /// Skeletal bone hierarchy.
    Bones,
    /// Hair/clothing spring physics.
    SpringPhysics,
    /// Phoneme-aware mouth shapes (replaces single mouth_open scalar).
    PhonemeMouthShapes,
    /// Expression blend tree (multi-emotion blending, not single replacement).
    ExpressionBlend,
}

impl ExpressionCapability {
    pub fn as_str(self) -> &'static str {
        match self {
            ExpressionCapability::PivotsConstraints => "pivots_constraints",
            ExpressionCapability::ParameterMappings => "parameter_mappings",
            ExpressionCapability::DeformableMesh => "deformable_mesh",
            ExpressionCapability::Bones => "bones",
            ExpressionCapability::SpringPhysics => "spring_physics",
            ExpressionCapability::PhonemeMouthShapes => "phoneme_mouth_shapes",
            ExpressionCapability::ExpressionBlend => "expression_blend",
        }
    }
}

/// A deformable mesh attached to a sprite node. Vertices are in layer-local
/// normalized UV space; indices reference triangle corners. Deformation is
/// driven by parameter bindings (the renderer's parameter model).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshDeformation {
    pub node_id: String,
    /// Vertices: (u, v) in [0..1] layer-local.
    pub vertices: Vec<[f32; 2]>,
    /// Triangle indices into `vertices`.
    pub triangles: Vec<[u32; 3]>,
    /// Parameter bindings driving vertex offsets.
    pub bindings: Vec<MeshBinding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshBinding {
    pub parameter: String,
    /// Per-vertex offset multipliers (same length as `vertices`).
    pub offsets_u: Vec<f32>,
    pub offsets_v: Vec<f32>,
}

/// A skeletal bone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bone {
    pub id: String,
    pub parent_id: Option<String>,
    /// Rest pose: head and tail in canvas pixels.
    pub head: [f32; 2],
    pub tail: [f32; 2],
}

/// A hair/clothing spring physics region attached to a node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpringPhysics {
    pub node_id: String,
    /// Spring stiffness (0..1).
    pub stiffness: f32,
    /// Damping (0..1).
    pub damping: f32,
    /// Gravity influence (0..1).
    pub gravity: f32,
}

/// A phoneme-to-mouth-shape mapping for phoneme-aware lip sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhonemeMouthShape {
    /// Phoneme label (e.g. "a", "i", "u", "e", "o", "rest").
    pub phoneme: String,
    /// Atlas page id of the mouth shape for this phoneme.
    pub page_id: String,
}

/// An expression blend weight binding for multi-emotion blending.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExpressionBlendBinding {
    /// Emotion name (e.g. "happy", "sad").
    pub emotion: String,
    /// Parameter name driving the blend weight (0..1).
    pub weight_parameter: String,
    /// Nodes scaled/offset by this emotion's weight.
    pub affected_node_ids: Vec<String>,
}

/// The full optional-expression payload a bundle MAY attach. All fields are
/// optional; a sprite-only bundle supplies `None` for every field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OptionalExpressionPayload {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub meshes: Option<Vec<MeshDeformation>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bones: Option<Vec<Bone>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub springs: Option<Vec<SpringPhysics>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub phoneme_mouth_shapes: Option<Vec<PhonemeMouthShape>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub expression_blends: Option<Vec<ExpressionBlendBinding>>,
}

/// Determine the set of capabilities a bundle declares from its
/// [`OptionalExpression`] list.
pub fn declared_capabilities(bundle_caps: &[OptionalExpression]) -> Vec<ExpressionCapability> {
    let mut out = Vec::new();
    for cap in bundle_caps {
        if !cap.declared {
            continue;
        }
        if let Some(c) = parse_capability(&cap.capability) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

fn parse_capability(name: &str) -> Option<ExpressionCapability> {
    match name {
        "pivots_constraints" => Some(ExpressionCapability::PivotsConstraints),
        "parameter_mappings" => Some(ExpressionCapability::ParameterMappings),
        "deformable_mesh" => Some(ExpressionCapability::DeformableMesh),
        "bones" => Some(ExpressionCapability::Bones),
        "spring_physics" => Some(ExpressionCapability::SpringPhysics),
        "phoneme_mouth_shapes" => Some(ExpressionCapability::PhonemeMouthShapes),
        "expression_blend" => Some(ExpressionCapability::ExpressionBlend),
        _ => None,
    }
}

/// Validate that a sprite-only bundle (no optional capabilities declared)
/// remains fully valid: every node is a Sprite and the optional payload is
/// empty/absent. This is the planning record's "sprite-only bundles remain
/// fully supported and attractive" guarantee.
pub fn sprite_only_bundle_is_valid(
    nodes: &[SceneNode],
    payload: &OptionalExpressionPayload,
) -> bool {
    let all_sprites = nodes
        .iter()
        .all(|n| matches!(n.kind, crate::schema::NodeKind::Sprite));
    let no_optional = payload.meshes.is_none()
        && payload.bones.is_none()
        && payload.springs.is_none()
        && payload.phoneme_mouth_shapes.is_none()
        && payload.expression_blends.is_none();
    all_sprites && no_optional
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_names_round_trip() {
        for cap in [
            ExpressionCapability::PivotsConstraints,
            ExpressionCapability::DeformableMesh,
            ExpressionCapability::Bones,
            ExpressionCapability::SpringPhysics,
            ExpressionCapability::PhonemeMouthShapes,
            ExpressionCapability::ExpressionBlend,
        ] {
            let s = cap.as_str();
            assert_eq!(parse_capability(s), Some(cap));
        }
    }

    #[test]
    fn declared_capabilities_dedupe_and_skip_undeclared() {
        let caps = vec![
            OptionalExpression {
                capability: "deformable_mesh".into(),
                declared: true,
            },
            OptionalExpression {
                capability: "deformable_mesh".into(),
                declared: true,
            },
            OptionalExpression {
                capability: "bones".into(),
                declared: false,
            },
            OptionalExpression {
                capability: "unknown_thing".into(),
                declared: true,
            },
        ];
        let parsed = declared_capabilities(&caps);
        assert_eq!(parsed, vec![ExpressionCapability::DeformableMesh]);
    }

    #[test]
    fn sprite_only_bundle_with_empty_payload_is_valid() {
        let nodes = vec![SceneNode {
            id: "n".into(),
            kind: crate::schema::NodeKind::Sprite,
            z_index: 0,
            visible: true,
            opacity: 1.0,
            blend_mode: crate::schema::BlendMode::Normal,
            layer: crate::schema::LayerNode {
                name: "n".into(),
                page_id: "p".into(),
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                depth: None,
            },
            pivot: None,
        }];
        let payload = OptionalExpressionPayload::default();
        assert!(sprite_only_bundle_is_valid(&nodes, &payload));
    }

    #[test]
    fn bundle_with_optional_payload_is_not_sprite_only() {
        let nodes = vec![SceneNode {
            id: "n".into(),
            kind: crate::schema::NodeKind::Sprite,
            z_index: 0,
            visible: true,
            opacity: 1.0,
            blend_mode: crate::schema::BlendMode::Normal,
            layer: crate::schema::LayerNode {
                name: "n".into(),
                page_id: "p".into(),
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                depth: None,
            },
            pivot: None,
        }];
        let payload = OptionalExpressionPayload {
            meshes: Some(vec![]),
            ..Default::default()
        };
        assert!(!sprite_only_bundle_is_valid(&nodes, &payload));
    }

    #[test]
    fn mesh_deformation_round_trips() {
        let mesh = MeshDeformation {
            node_id: "mouth".into(),
            vertices: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            bindings: vec![MeshBinding {
                parameter: "mouth_open".into(),
                offsets_u: vec![0.0, 0.0, 0.0, 0.0],
                offsets_v: vec![0.5, 0.5, -0.5, -0.5],
            }],
        };
        let json = serde_json::to_string(&mesh).unwrap();
        let back: MeshDeformation = serde_json::from_str(&json).unwrap();
        assert_eq!(mesh, back);
    }

    #[test]
    fn optional_payload_skips_empty_fields_when_serialized() {
        let payload = OptionalExpressionPayload {
            meshes: None,
            bones: Some(vec![Bone {
                id: "b".into(),
                parent_id: None,
                head: [0.0, 0.0],
                tail: [10.0, 0.0],
            }]),
            ..Default::default()
        };
        let json = serde_json::to_string(&payload).unwrap();
        assert!(json.contains("\"bones\""));
        assert!(!json.contains("\"meshes\""));
        assert!(!json.contains("\"springs\""));
    }
}
