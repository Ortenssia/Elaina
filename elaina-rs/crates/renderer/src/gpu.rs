//! GPU scene resources and sprite batching.
//!
//! This module maps a compiled [`CharacterRenderBundle`] onto GPU-side resource
//! descriptions and prepares sprite-batch draw instances. It is feature-gated
//! behind `platform` (it needs `wgpu` for texture descriptors) and is the
//! autonomously-testable half of Slice 5: bundle → GPU resource planning and
//! sprite batching are pure data transforms. The actual pixel output and visual
//! parity against the current Canvas2D renderer require the maintainer's
//! observation per the Slice 5 acceptance matrix.

use elaina_render_bundle::{CharacterRenderBundle, SceneNode, TextureAtlasPage};

/// One sprite draw instance. Matches the per-node data the GPU pipeline uploads
/// into the instance buffer: position, size, UV (full-page here; sub-rect
/// packing is a later optimization), opacity, and a packed blend mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawInstance {
    /// Top-left canvas position in pixels.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// UV rect in atlas-page-local coordinates (0..1). v1 uses full-page UVs.
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub opacity: f32,
    /// Blend mode index into a fixed lookup; 0 = Normal.
    pub blend_index: u32,
    /// Atlas page binding index.
    pub page_index: u32,
}

/// GPU-side resource plan for a scene: one texture per atlas page (uploaded
/// once at character load and retained), plus the ordered draw instances.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuSceneResources {
    pub pages: Vec<GpuTexturePlan>,
    pub instances: Vec<DrawInstance>,
    pub canvas_width: u32,
    pub canvas_height: u32,
}

/// A planned GPU texture. The renderer uploads these once and retains them
/// until the character/outfit changes.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuTexturePlan {
    pub page_id: String,
    pub reference: String,
    pub width: u32,
    pub height: u32,
    /// Premultiplied-alpha is the renderer's consistent blend contract.
    pub premultiplied_alpha: bool,
}

/// Plan GPU resources for a bundle: build the per-page texture plan and the
/// ordered sprite draw instances. Sprite nodes are emitted in ascending
/// z-order (back-to-front), mirroring the source layer stack. Plain sprite
/// bundles produce a single batch path; non-sprite node kinds are skipped in
/// v1 (their contracts are declared but minimal).
pub fn plan_resources(bundle: &CharacterRenderBundle) -> GpuSceneResources {
    let pages: Vec<GpuTexturePlan> = bundle
        .texture_atlas_pages
        .iter()
        .map(|p| texture_plan(p))
        .collect();

    let page_index_by_id: std::collections::HashMap<&str, u32> = bundle
        .texture_atlas_pages
        .iter()
        .enumerate()
        .map(|(i, p)| (p.page_id.as_str(), i as u32))
        .collect();

    let mut nodes: Vec<&SceneNode> = bundle
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, elaina_render_bundle::NodeKind::Sprite) && n.visible)
        .collect();
    nodes.sort_by_key(|n| n.z_index);

    let instances: Vec<DrawInstance> = nodes
        .iter()
        .map(|n| {
            let page_index = page_index_by_id
                .get(n.layer.page_id.as_str())
                .copied()
                .unwrap_or(0);
            DrawInstance {
                x: n.layer.x as f32,
                y: n.layer.y as f32,
                width: n.layer.width as f32,
                height: n.layer.height as f32,
                u0: 0.0,
                v0: 0.0,
                u1: 1.0,
                v1: 1.0,
                opacity: n.opacity as f32,
                blend_index: blend_index(n.blend_mode),
                page_index,
            }
        })
        .collect();

    GpuSceneResources {
        pages,
        instances,
        canvas_width: bundle.manifest.canvas_width,
        canvas_height: bundle.manifest.canvas_height,
    }
}

fn texture_plan(page: &TextureAtlasPage) -> GpuTexturePlan {
    GpuTexturePlan {
        page_id: page.page_id.clone(),
        reference: page.reference.clone(),
        width: page.width,
        height: page.height,
        premultiplied_alpha: true,
    }
}

fn blend_index(mode: elaina_render_bundle::BlendMode) -> u32 {
    use elaina_render_bundle::BlendMode as B;
    match mode {
        B::Normal => 0,
        B::Multiply => 1,
        B::Screen => 2,
        B::Overlay => 3,
        B::Darken => 4,
        B::Lighten => 5,
        B::ColorDodge => 6,
        B::ColorBurn => 7,
        B::HardLight => 8,
        B::SoftLight => 9,
        B::Difference => 10,
        B::Exclusion => 11,
        B::Hue => 12,
        B::Saturation => 13,
        B::Color => 14,
        B::Luminosity => 15,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaina_render_bundle::{
        BlendMode, BundleManifest, HitMask, LayerNode, NodeKind, OptionalExpression,
        ParameterDefinition, SceneNode, SchemaVersion, TextureAtlasPage, SCHEMA_VERSION,
    };

    fn fixture_bundle() -> CharacterRenderBundle {
        let pages = vec![
            TextureAtlasPage {
                page_id: "p0".into(),
                reference: "textures/a.png".into(),
                width: 100,
                height: 100,
            },
            TextureAtlasPage {
                page_id: "p1".into(),
                reference: "textures/b.png".into(),
                width: 50,
                height: 50,
            },
        ];
        // Deliberately out-of-order z to prove the planner sorts back-to-front.
        let nodes = vec![
            node("front", "p1", 5, 1.0, BlendMode::Normal, 200, 200, 50, 50),
            node("back", "p0", 0, 0.5, BlendMode::Multiply, 0, 0, 100, 100),
        ];
        CharacterRenderBundle {
            manifest: BundleManifest {
                schema_version: SCHEMA_VERSION,
                source_character: "elaina".into(),
                source_outfit: "t".into(),
                source_content_hash: "h".into(),
                canvas_width: 1280,
                canvas_height: 1280,
                compiler_name: "test".into(),
                compiler_version: "0.1.0".into(),
            },
            texture_atlas_pages: pages,
            nodes,
            hit_masks: Vec::<HitMask>::new(),
            parameters: Vec::<ParameterDefinition>::new(),
            optional_expression: Vec::<OptionalExpression>::new(),
        }
    }

    fn node(
        id: &str,
        page_id: &str,
        z: i32,
        opacity: f64,
        blend: BlendMode,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
    ) -> SceneNode {
        SceneNode {
            id: id.into(),
            kind: NodeKind::Sprite,
            z_index: z,
            visible: true,
            opacity,
            blend_mode: blend,
            layer: LayerNode {
                name: id.into(),
                page_id: page_id.into(),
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
    fn plans_one_texture_per_atlas_page() {
        let bundle = fixture_bundle();
        let plan = plan_resources(&bundle);
        assert_eq!(plan.pages.len(), 2);
        assert!(plan.pages.iter().all(|p| p.premultiplied_alpha));
    }

    #[test]
    fn sprite_instances_sorted_back_to_front() {
        let bundle = fixture_bundle();
        let plan = plan_resources(&bundle);
        // Source had front (z=5) first; planner should emit back (z=0) first.
        assert_eq!(plan.instances.len(), 2);
        assert_eq!(plan.instances[0].x, 0.0); // back layer at origin
        assert_eq!(plan.instances[1].x, 200.0); // front layer
    }

    #[test]
    fn opacity_and_blend_carry_through() {
        let bundle = fixture_bundle();
        let plan = plan_resources(&bundle);
        assert_eq!(plan.instances[0].opacity, 0.5);
        assert_eq!(plan.instances[0].blend_index, 1); // Multiply
        assert_eq!(plan.instances[1].blend_index, 0); // Normal
    }

    #[test]
    fn canvas_size_carried_through() {
        let bundle = fixture_bundle();
        let plan = plan_resources(&bundle);
        assert_eq!(plan.canvas_width, 1280);
        assert_eq!(plan.canvas_height, 1280);
    }

    #[test]
    fn schema_version_matches_v1() {
        assert_eq!(SCHEMA_VERSION, SchemaVersion { major: 1, minor: 0 });
    }
}
