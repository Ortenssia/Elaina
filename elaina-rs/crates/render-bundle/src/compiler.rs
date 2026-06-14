//! Deterministic PSD/cache-v3 → render-bundle compiler.
//!
//! The compiler is a pure function from a [`CacheV3Source`] (the parsed
//! `model_layout.json` + optional `effects.json`) to a
//! [`CharacterRenderBundle`]. It does not perform IO; the host reads source
//! bytes and supplies them. This keeps the compiler deterministic and
//! testable: the same source produces the same bundle byte-for-byte (canonical
//! JSON serialization).
//!
//! Source layer entries are fully closed: `name, filename, width, height, x,
//! y, z_index, depth, visible, opacity, blend_mode`. The compiler converts
//! each entry into a sprite [`SceneNode`](crate::schema::SceneNode) plus a
//! [`TextureAtlasPage`](crate::schema::TextureAtlasPage) whose reference is the
//! bare layer filename (relative to the bundle root, as the planning record
//! requires).
//!
//! Optional v1 capabilities (mesh, bone, mask, pivots, constraints, parameter
//! graphs, physics) are **declared** in the bundle but not populated from
//! cache-v3 source. A sprite-only bundle has an empty `optional_expression`
//! list and the renderer takes the smallest sprite-scene path.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{BundleError, Result};
use crate::schema::{
    BlendMode, BundleManifest, CharacterRenderBundle, HitMask, LayerNode, NodeId, NodeKind,
    OptionalExpression, ParameterDefinition, SceneNode, SchemaVersion, TextureAtlasPage,
    SCHEMA_VERSION,
};

/// The parsed cache-v3 source: the typed shape of `model_layout.json`.
///
/// Mirrors the source exactly. `layers` is typed here (unlike the runtime
/// loader's `serde_json::Value`) so the compiler can validate field-by-field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CacheV3Source {
    pub model_name: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    #[serde(default)]
    pub layers: Vec<SourceLayer>,
    /// Optional effects document (default Null when absent on disk).
    #[serde(default)]
    pub effects: serde_json::Value,
}

/// One source layer entry (the closed 10-key shape).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceLayer {
    pub name: String,
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub z_index: i32,
    #[serde(default)]
    pub depth: f64,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_one")]
    pub opacity: f64,
    #[serde(default = "default_normal")]
    pub blend_mode: String,
}

fn default_true() -> bool {
    true
}
fn default_one() -> f64 {
    1.0
}
fn default_normal() -> String {
    "normal".to_string()
}

/// Compile a parsed cache-v3 source into a validated character render bundle.
///
/// `source_content_hash` is supplied by the host (a stable hash of the source
/// bytes) so the compiler stays pure and IO-free. `source_character` and
/// `source_outfit` identify the origin for diagnostics.
pub fn compile_cache_v3(
    source: &CacheV3Source,
    source_character: &str,
    source_outfit: &str,
    source_content_hash: &str,
) -> Result<CharacterRenderBundle> {
    if source.layers.is_empty() {
        return Err(BundleError::InvalidSource {
            what: "model_layout.json".into(),
            reason: "no layers".into(),
        });
    }

    // Deterministic atlas pages: one page per layer, keyed by a stable page_id
    // derived from the filename stem so references survive renames of the
    // human-readable name.
    let mut texture_atlas_pages = Vec::with_capacity(source.layers.len());
    let mut page_index: BTreeMap<String, String> = BTreeMap::new();
    for layer in &source.layers {
        let page_id = page_id_for(layer);
        if !page_index.contains_key(&layer.filename) {
            page_index.insert(layer.filename.clone(), page_id.clone());
            texture_atlas_pages.push(TextureAtlasPage {
                page_id,
                reference: relative_texture_reference(&layer.filename),
                width: layer.width,
                height: layer.height,
            });
        }
    }

    // Deterministic sprite nodes: emit in source z_index order (the source is
    // already enumerated back-to-front; we preserve it exactly).
    let mut nodes = Vec::with_capacity(source.layers.len());
    for layer in &source.layers {
        let page_id = page_index
            .get(&layer.filename)
            .cloned()
            .expect("page registered above");
        let node = SceneNode {
            id: node_id_for(layer),
            kind: NodeKind::Sprite,
            z_index: layer.z_index,
            visible: layer.visible,
            opacity: layer.opacity,
            blend_mode: BlendMode::from_source_str(&layer.blend_mode),
            layer: LayerNode {
                name: layer.name.clone(),
                page_id,
                x: layer.x,
                y: layer.y,
                width: layer.width,
                height: layer.height,
                depth: Some(layer.depth),
            },
            pivot: None,
        };
        nodes.push(node);
    }

    let bundle = CharacterRenderBundle {
        manifest: BundleManifest {
            schema_version: SCHEMA_VERSION,
            source_character: source_character.to_string(),
            source_outfit: source_outfit.to_string(),
            source_content_hash: source_content_hash.to_string(),
            canvas_width: source.canvas_width,
            canvas_height: source.canvas_height,
            compiler_name: "elaina-render-bundle".to_string(),
            compiler_version: env!("CARGO_PKG_VERSION").to_string(),
        },
        texture_atlas_pages,
        nodes,
        hit_masks: default_hit_masks(source),
        parameters: default_parameters(),
        optional_expression: Vec::<OptionalExpression>::new(),
    };

    crate::validator::validate(&bundle)?;
    Ok(bundle)
}

/// Produce the bundle's canonical JSON serialization. Two compilations of the
/// same source produce identical JSON.
pub fn serialize_bundle(bundle: &CharacterRenderBundle) -> Result<String> {
    // serde_json::to_string_pretty is deterministic for a given struct because
    // field order is fixed by the struct definition.
    Ok(serde_json::to_string_pretty(bundle)?)
}

fn page_id_for(layer: &SourceLayer) -> String {
    // Stable id from the filename stem (e.g. `00_base.png` -> `page_00_base`).
    let stem = layer
        .filename
        .strip_suffix(".png")
        .unwrap_or(&layer.filename);
    format!("page_{stem}")
}

fn node_id_for(layer: &SourceLayer) -> NodeId {
    let stem = layer
        .filename
        .strip_suffix(".png")
        .unwrap_or(&layer.filename);
    stem.to_string()
}

fn relative_texture_reference(filename: &str) -> String {
    // Relative to the bundle root; the renderer loads textures as
    // `<bundle_root>/textures/<filename>`. No absolute path.
    format!("textures/{filename}")
}

/// Default semantic hit masks derived from layer-name keywords. These are
/// advisory; Slice 6 replaces them with explicit masks/zones authored in the
/// bundle. Keyword mapping mirrors the current frontend's classification.
fn default_hit_masks(source: &CacheV3Source) -> Vec<HitMask> {
    let mut masks: Vec<HitMask> = Vec::new();
    let face_ids: Vec<NodeId> = source
        .layers
        .iter()
        .filter(|l| is_face_layer(&l.name))
        .map(|l| node_id_for(l))
        .collect();
    if !face_ids.is_empty() {
        masks.push(HitMask {
            zone: "face".into(),
            node_ids: face_ids,
        });
    }
    masks
}

fn is_face_layer(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("face")
        || lower.contains("eye")
        || lower.contains("mouth")
        || lower.contains("脸")
}

/// Default animation parameter definitions. These mirror the renderer's
/// parameter model and are present on every v1 bundle so the renderer always
/// has a baseline parameter set.
fn default_parameters() -> Vec<ParameterDefinition> {
    vec![
        param("gaze_x", -1.0, 0.0, 1.0),
        param("gaze_y", -1.0, 0.0, 1.0),
        param("head_angle", -30.0, 0.0, 30.0),
        param("body_offset", -1.0, 0.0, 1.0),
        param("breath", 0.0, 0.0, 1.0),
        param("blink_left", 0.0, 0.0, 1.0),
        param("blink_right", 0.0, 0.0, 1.0),
        param("mouth_open", 0.0, 0.0, 1.0),
    ]
}

fn param(name: &str, min: f64, default: f64, max: f64) -> ParameterDefinition {
    ParameterDefinition {
        name: name.into(),
        min,
        default,
        max,
    }
}

/// Re-export the schema version for host handshake.
pub fn current_schema_version() -> SchemaVersion {
    SCHEMA_VERSION
}

// ---------------------------------------------------------------------------
// Portable source loader (IO boundary).
//
// The compiler above is pure. The loader here is the IO boundary: it reads the
// source assets from an approved cache directory, computes a deterministic
// content hash, and invokes the pure compiler. It is the "additive runtime
// adapter" the planning record calls for; elaina-core delegates to it rather
// than re-implementing source parsing.
//
// Path policy: the cache directory is supplied by the caller and must already
// be resolved through the runtime's portable path helpers. The loader never
// embeds a workspace path, drive letter, or username. All texture references
// emitted in the bundle are relative to the bundle root (the cache dir).
// ---------------------------------------------------------------------------

use std::path::Path;

/// Load and compile a cache-v3 directory into a bundle.
///
/// `cache_dir` is the `.../<outfit>_cache_v3` directory containing
/// `model_layout.json` and the layer PNGs. The optional `effects_value` is the
/// parsed `effects.json` (Null when absent). The caller supplies the source
/// character/outfit ids for diagnostics.
pub fn load_and_compile(
    cache_dir: &Path,
    effects_value: serde_json::Value,
    source_character: &str,
    source_outfit: &str,
) -> Result<CharacterRenderBundle> {
    let layout_path = cache_dir.join("model_layout.json");
    let layout_bytes = std::fs::read(&layout_path).map_err(|_e| BundleError::MissingSource {
        what: "model_layout.json".into(),
        path: layout_path.to_string_lossy().to_string(),
    })?;
    let mut source: CacheV3Source = serde_json::from_slice(&layout_bytes)?;
    // The on-disk layout does not carry effects; the caller supplies them.
    source.effects = effects_value;

    // Deterministic content hash over the layout bytes (the canonical source).
    // Layer PNG bytes are not hashed here to keep compilation cheap; the
    // renderer verifies texture presence at load time. The hash uniquely
    // identifies the source layout two bundles were compiled from.
    let content_hash = content_hash(&layout_bytes);

    // Verify each declared layer PNG exists relative to the cache dir. Missing
    // PNGs are a hard error: a bundle that references non-existent textures
    // would fail at render time with a worse diagnostic.
    for layer in &source.layers {
        let png_path = cache_dir.join(&layer.filename);
        if !png_path.exists() {
            return Err(BundleError::MissingSource {
                what: format!("layer png `{}`", layer.filename),
                path: png_path.to_string_lossy().to_string(),
            });
        }
    }

    compile_cache_v3(&source, source_character, source_outfit, &content_hash)
}

/// Stable content hash for the source layout bytes. Uses a simple FNV-1a 64-bit
/// hasher so the bundle crate stays dependency-free (no sha2 dependency). The
/// hash only needs to be a stable identifier, not cryptographically strong.
fn content_hash(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("fnv1a64:{hash:016x}")
}

#[cfg(test)]
mod loader_tests {
    use super::*;
    use std::io::Write;

    fn write_fixture(dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let layout = serde_json::json!({
            "model_name": "test",
            "canvas_width": 100,
            "canvas_height": 100,
            "layers": [
                {
                    "name": "base", "filename": "00_base.png",
                    "width": 10, "height": 10, "x": 0, "y": 0, "z_index": 0,
                    "depth": 0.5, "visible": true, "opacity": 1.0,
                    "blend_mode": "normal"
                }
            ]
        });
        let mut f = std::fs::File::create(dir.join("model_layout.json"))?;
        f.write_all(&serde_json::to_vec(&layout).unwrap())?;
        // Minimal valid PNG (1x1) is not required; existence is what we check.
        std::fs::write(dir.join("00_base.png"), b"png-bytes")?;
        Ok(())
    }

    #[test]
    fn loads_and_compiles_a_cache_directory() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina-bundle-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        write_fixture(&tmp).unwrap();
        let bundle = load_and_compile(&tmp, serde_json::Value::Null, "elaina", "test").unwrap();
        assert_eq!(bundle.nodes.len(), 1);
        assert_eq!(bundle.nodes[0].id, "00_base");
        assert!(bundle.manifest.source_content_hash.starts_with("fnv1a64:"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn missing_layout_is_a_clear_error() {
        let tmp = std::env::temp_dir().join("elaina-bundle-test-missing");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let err = load_and_compile(&tmp, serde_json::Value::Null, "elaina", "t").unwrap_err();
        assert!(matches!(err, BundleError::MissingSource { .. }));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn missing_layer_png_is_a_clear_error() {
        let tmp = std::env::temp_dir().join("elaina-bundle-test-no-png");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("model_layout.json"),
            serde_json::json!({
                "model_name": "t", "canvas_width": 1, "canvas_height": 1,
                "layers": [{
                    "name": "a", "filename": "00_a.png",
                    "width": 1, "height": 1, "x": 0, "y": 0, "z_index": 0
                }]
            })
            .to_string(),
        )
        .unwrap();
        let err = load_and_compile(&tmp, serde_json::Value::Null, "elaina", "t").unwrap_err();
        assert!(matches!(err, BundleError::MissingSource { .. }));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn content_hash_is_stable() {
        let a = content_hash(b"hello");
        let b = content_hash(b"hello");
        assert_eq!(a, b);
        let c = content_hash(b"world");
        assert_ne!(a, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validator::validate;

    fn sample_source() -> CacheV3Source {
        CacheV3Source {
            model_name: "test".into(),
            canvas_width: 1280,
            canvas_height: 1280,
            effects: serde_json::Value::Null,
            layers: vec![
                SourceLayer {
                    name: "back hair".into(),
                    filename: "00_backhair.png".into(),
                    width: 100,
                    height: 100,
                    x: 0,
                    y: 0,
                    z_index: 0,
                    depth: 0.4,
                    visible: true,
                    opacity: 1.0,
                    blend_mode: "normal".into(),
                },
                SourceLayer {
                    name: "eye".into(),
                    filename: "01_eye.png".into(),
                    width: 50,
                    height: 50,
                    x: 200,
                    y: 200,
                    z_index: 1,
                    depth: 0.6,
                    visible: true,
                    opacity: 1.0,
                    blend_mode: "normal".into(),
                },
            ],
        }
    }

    #[test]
    fn compiles_source_into_validated_bundle() {
        let source = sample_source();
        let bundle = compile_cache_v3(&source, "elaina", "test", "hash123").unwrap();
        validate(&bundle).unwrap();
        assert_eq!(bundle.nodes.len(), 2);
        assert_eq!(bundle.texture_atlas_pages.len(), 2);
        assert_eq!(bundle.nodes[0].id, "00_backhair");
        assert_eq!(bundle.nodes[0].layer.page_id, "page_00_backhair");
        assert_eq!(
            bundle.texture_atlas_pages[0].reference,
            "textures/00_backhair.png"
        );
        // Z-order preserved from source.
        assert_eq!(bundle.nodes[0].z_index, 0);
        assert_eq!(bundle.nodes[1].z_index, 1);
        // Default face hit mask derived from the eye layer.
        assert_eq!(bundle.hit_masks.len(), 1);
        assert_eq!(bundle.hit_masks[0].zone, "face");
    }

    #[test]
    fn compilation_is_deterministic() {
        let source = sample_source();
        let a = serialize_bundle(&compile_cache_v3(&source, "elaina", "t", "h").unwrap()).unwrap();
        let b = serialize_bundle(&compile_cache_v3(&source, "elaina", "t", "h").unwrap()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn rejects_empty_layers() {
        let mut source = sample_source();
        source.layers.clear();
        assert!(compile_cache_v3(&source, "elaina", "t", "h").is_err());
    }

    #[test]
    fn unknown_blend_mode_falls_back_to_normal() {
        let mut source = sample_source();
        source.layers[0].blend_mode = "mystery-mode".into();
        let bundle = compile_cache_v3(&source, "elaina", "t", "h").unwrap();
        assert_eq!(bundle.nodes[0].blend_mode, BlendMode::Normal);
    }

    #[test]
    fn parameters_include_required_animation_set() {
        let bundle = compile_cache_v3(&sample_source(), "elaina", "t", "h").unwrap();
        let names: Vec<&str> = bundle.parameters.iter().map(|p| p.name.as_str()).collect();
        for required in ["gaze_x", "gaze_y", "breath", "blink_left", "mouth_open"] {
            assert!(names.iter().any(|n| *n == required), "missing {required}");
        }
    }
}
