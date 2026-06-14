//! Bundle validator.
//!
//! Confirms a compiled bundle is internally consistent and resolvable against
//! its declared bundle root. The validator never reads files; it only checks
//! references and invariants. The loader (in the renderer crate, later slices)
//! resolves actual bytes.

use crate::error::{BundleError, Result};
use crate::schema::{CharacterRenderBundle, NodeKind, SCHEMA_VERSION};

/// Validate a compiled bundle in memory.
///
/// Checks:
/// - Schema version is compatible (same major).
/// - Every node's `page_id` resolves to a declared atlas page.
/// - Every hit-mask `node_id` resolves to a declared node.
/// - Z-order has no duplicate `z_index` within the same kind (warn-only is not
///   an option here; the compiler must de-duplicate).
/// - Opacity is in `[0,1]`.
/// - Optional capabilities are well-formed.
pub fn validate(bundle: &CharacterRenderBundle) -> Result<()> {
    // Schema version.
    let bundle_v = bundle.manifest.schema_version;
    if bundle_v.major != SCHEMA_VERSION.major {
        return Err(BundleError::IncompatibleVersion {
            bundle: (bundle_v.major, bundle_v.minor),
            supported: (SCHEMA_VERSION.major, SCHEMA_VERSION.minor),
        });
    }

    let mut page_ids: std::collections::HashSet<&str> = bundle
        .texture_atlas_pages
        .iter()
        .map(|p| p.page_id.as_str())
        .collect();
    if page_ids.len() != bundle.texture_atlas_pages.len() {
        return Err(BundleError::InvalidSource {
            what: "texture_atlas_pages".into(),
            reason: "duplicate page_id".into(),
        });
    }

    let mut node_ids: std::collections::HashSet<&str> =
        bundle.nodes.iter().map(|n| n.id.as_str()).collect();
    if node_ids.len() != bundle.nodes.len() {
        return Err(BundleError::InvalidSource {
            what: "nodes".into(),
            reason: "duplicate node id".into(),
        });
    }

    let mut sprite_z: std::collections::HashSet<i32> = std::collections::HashSet::new();
    for node in &bundle.nodes {
        if !page_ids.contains(node.layer.page_id.as_str()) {
            return Err(BundleError::UnresolvedTexture {
                reference: format!("node {} -> page {}", node.id, node.layer.page_id),
            });
        }
        if !(0.0..=1.0).contains(&node.opacity) {
            return Err(BundleError::InvalidSource {
                what: format!("node {}", node.id),
                reason: format!("opacity {} out of [0,1]", node.opacity),
            });
        }
        // Only sprite z-order is enforced to be unique in v1; other kinds are
        // declared and may share z-order with their parent sprite.
        if matches!(node.kind, NodeKind::Sprite) {
            if !sprite_z.insert(node.z_index) {
                return Err(BundleError::InvalidSource {
                    what: "nodes".into(),
                    reason: format!("duplicate sprite z_index {}", node.z_index),
                });
            }
        }
        if node.layer.width == 0 || node.layer.height == 0 {
            return Err(BundleError::InvalidSource {
                what: format!("node {}", node.id),
                reason: "zero-size layer".into(),
            });
        }
    }
    // Drop unused mutability signal.
    page_ids.clear();
    node_ids.clear();

    for mask in &bundle.hit_masks {
        for nid in &mask.node_ids {
            if !bundle.nodes.iter().any(|n| &n.id == nid) {
                return Err(BundleError::InvalidSource {
                    what: format!("hit_mask {}", mask.zone),
                    reason: format!("unresolved node id {nid}"),
                });
            }
        }
    }

    for cap in &bundle.optional_expression {
        if cap.capability.trim().is_empty() {
            return Err(BundleError::InvalidCapability {
                capability: "<empty>".into(),
                reason: "empty capability name".into(),
            });
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::*;

    fn minimal_valid_bundle() -> CharacterRenderBundle {
        CharacterRenderBundle {
            manifest: BundleManifest {
                schema_version: SCHEMA_VERSION,
                source_character: "elaina".into(),
                source_outfit: "private".into(),
                source_content_hash: "h".into(),
                canvas_width: 10,
                canvas_height: 10,
                compiler_name: "elaina-render-bundle".into(),
                compiler_version: "0.1.0".into(),
            },
            texture_atlas_pages: vec![TextureAtlasPage {
                page_id: "p0".into(),
                reference: "textures/a.png".into(),
                width: 1,
                height: 1,
            }],
            nodes: vec![SceneNode {
                id: "n0".into(),
                kind: NodeKind::Sprite,
                z_index: 0,
                visible: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                layer: LayerNode {
                    name: "a".into(),
                    page_id: "p0".into(),
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    depth: None,
                },
                pivot: None,
            }],
            hit_masks: vec![],
            parameters: vec![],
            optional_expression: vec![],
        }
    }

    #[test]
    fn minimal_bundle_validates() {
        assert!(validate(&minimal_valid_bundle()).is_ok());
    }

    #[test]
    fn rejects_incompatible_schema_major() {
        let mut b = minimal_valid_bundle();
        b.manifest.schema_version = crate::schema::SchemaVersion { major: 2, minor: 0 };
        assert!(validate(&b).is_err());
    }

    #[test]
    fn rejects_unresolved_texture_reference() {
        let mut b = minimal_valid_bundle();
        b.nodes[0].layer.page_id = "no-such-page".into();
        assert!(validate(&b).is_err());
    }

    #[test]
    fn rejects_out_of_range_opacity() {
        let mut b = minimal_valid_bundle();
        b.nodes[0].opacity = 1.5;
        assert!(validate(&b).is_err());
    }

    #[test]
    fn rejects_duplicate_sprite_z() {
        let mut b = minimal_valid_bundle();
        b.nodes.push(SceneNode {
            id: "n1".into(),
            kind: NodeKind::Sprite,
            z_index: 0,
            visible: true,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            layer: LayerNode {
                name: "a".into(),
                page_id: "p0".into(),
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                depth: None,
            },
            pivot: None,
        });
        assert!(validate(&b).is_err());
    }

    #[test]
    fn rejects_unresolved_hit_mask_node() {
        let mut b = minimal_valid_bundle();
        b.hit_masks.push(HitMask {
            zone: "face".into(),
            node_ids: vec!["missing".into()],
        });
        assert!(validate(&b).is_err());
    }
}
