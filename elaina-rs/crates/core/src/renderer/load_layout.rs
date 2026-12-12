use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::Result;

/// Normalized avatar rig payload emitted by Rust (single source of truth) to WebView and D3D11 consumers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MascotLayout {
    pub avatar_id: String,
    pub model_name: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub preview: String,
    pub bones: serde_json::Value,
    pub layers: serde_json::Value,
    #[serde(default)]
    pub cache_dir: String,
    #[serde(default)]
    pub effects: serde_json::Value,
    #[serde(default)]
    pub mouth_variants: serde_json::Value,
    #[serde(default)]
    pub eye_variant_mode: String,
    #[serde(default)]
    pub eye_variants: serde_json::Value,
    #[serde(default)]
    pub blush_layer: serde_json::Value,
    #[serde(default)]
    pub pose_groups: serde_json::Value,
    #[serde(default)]
    pub expressions: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct RawManifest {
    id: String,
    display_name: String,
    canvas: RawCanvas,
    preview: String,
    rig: RawRig,
    #[serde(default)]
    variants: RawVariants,
}

#[derive(Debug, Deserialize)]
struct RawCanvas {
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize)]
struct RawRig {
    bones: serde_json::Value,
    layers: Vec<RawLayer>,
}

#[derive(Debug, Deserialize)]
struct RawLayer {
    id: String,
    filename: String,
    rect: [f64; 4],
    z_index: i32,
    depth: f64,
    #[serde(default = "default_true")]
    visible: bool,
    #[serde(default = "default_one")]
    opacity: f64,
    #[serde(default = "default_normal")]
    blend_mode: String,
    role: String,
    side: String,
    bone: String,
    hit_zone: String,
    #[serde(default)]
    deformer: serde_json::Value,
}

#[derive(Debug, Default, Deserialize)]
struct RawVariants {
    #[serde(default)]
    mouth: serde_json::Value,
    #[serde(default)]
    eye: Option<RawEyeVariants>,
    #[serde(default)]
    blush: serde_json::Value,
    #[serde(default)]
    pose_groups: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct RawEyeVariants {
    #[serde(default = "default_composite")]
    mode: String,
    #[serde(default)]
    presets: serde_json::Value,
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

fn default_composite() -> String {
    "composite".to_string()
}

/// Load a strong-contract avatar `manifest.json` from an avatar directory.
pub fn load_layout(avatar_dir: &Path) -> Result<MascotLayout> {
    let manifest_path = avatar_dir.join("manifest.json");
    if !manifest_path.is_file() {
        return Err(crate::AppError::NotFound(format!(
            "Avatar manifest not found at {:?}",
            manifest_path
        )));
    }
    let content = std::fs::read_to_string(&manifest_path)?;
    let raw: RawManifest = serde_json::from_str(&content)?;

    let normalized_layers: Vec<serde_json::Value> = raw
        .rig
        .layers
        .into_iter()
        .map(|l| {
            serde_json::json!({
                "id": l.id,
                "name": l.id,
                "filename": l.filename,
                "x": l.rect[0],
                "y": l.rect[1],
                "width": l.rect[2],
                "height": l.rect[3],
                "z_index": l.z_index,
                "depth": l.depth,
                "visible": l.visible,
                "opacity": l.opacity,
                "blend_mode": l.blend_mode,
                "role": l.role,
                "side": l.side,
                "bone": l.bone,
                "hit_zone": l.hit_zone,
                "deformer": l.deformer,
            })
        })
        .collect();

    let (eye_variant_mode, eye_variants) = match raw.variants.eye {
        Some(eye) => (eye.mode, eye.presets),
        None => ("composite".to_string(), serde_json::Value::Null),
    };

    let expressions = load_character_expressions(avatar_dir);

    Ok(MascotLayout {
        avatar_id: raw.id,
        model_name: raw.display_name,
        canvas_width: raw.canvas.width,
        canvas_height: raw.canvas.height,
        preview: raw.preview,
        bones: raw.rig.bones,
        layers: serde_json::Value::Array(normalized_layers),
        cache_dir: avatar_dir.to_string_lossy().replace('\\', "/"),
        effects: serde_json::Value::Null,
        mouth_variants: raw.variants.mouth,
        eye_variant_mode,
        eye_variants,
        blush_layer: raw.variants.blush,
        pose_groups: raw.variants.pose_groups,
        expressions,
    })
}

fn load_character_expressions(avatar_dir: &Path) -> serde_json::Value {
    let Some(avatars_root) = avatar_dir.parent() else {
        return serde_json::Value::Null;
    };
    let expr_path = avatars_root.join("expressions.json");
    let Ok(raw) = std::fs::read_to_string(expr_path) else {
        return serde_json::Value::Null;
    };
    serde_json::from_str::<serde_json::Value>(&raw)
        .ok()
        .and_then(|doc| doc.get("expressions").cloned())
        .unwrap_or(serde_json::Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_layout_reads_manifest_bones_roles_and_variants() {
        let root = std::env::temp_dir().join(format!(
            "elaina_avatar_layout_test_{}",
            std::process::id()
        ));
        let avatar_dir = root.join("classic");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&avatar_dir).unwrap();
        std::fs::write(
            root.join("expressions.json"),
            r#"{"expressions":{"Normal":{"mouth_smile":0.18}}}"#,
        )
        .unwrap();
        std::fs::write(
            avatar_dir.join("manifest.json"),
            r#"{
              "id": "classic",
              "display_name": "经典",
              "canvas": {"width": 1664, "height": 2496},
              "preview": "assets/preview.png",
              "rig": {
                "bones": [{"id":"feet","parent":null,"pivot":[832,2496],"kind":"root"}],
                "layers": [{
                  "id":"face","filename":"assets/layers/23_face.png","rect":[700,301,267,329],
                  "z_index":23,"depth":0.41,"visible":true,"opacity":1.0,"blend_mode":"normal",
                  "role":"face","side":"center","bone":"feet","hit_zone":"cheek","deformer":{"type":"none"}
                }]
              },
              "variants": {
                "mouth": {"a": "assets/mouth/a.png"},
                "eye": {"mode": "composite", "presets": {"jitome": {"left":"assets/eye/jitome_left.png","right":"assets/eye/jitome_right.png"}}},
                "blush": {"layer_id": "blush", "max_opacity": 0.9},
                "pose_groups": {"default": ["arm_l"]}
              }
            }"#,
        )
        .unwrap();

        let layout = load_layout(&avatar_dir).unwrap();
        assert_eq!(layout.avatar_id, "classic");
        assert_eq!(layout.eye_variant_mode, "composite");
        assert_eq!(layout.mouth_variants["a"], "assets/mouth/a.png");
        assert_eq!(layout.eye_variants["jitome"]["left"], "assets/eye/jitome_left.png");
        assert_eq!(layout.blush_layer["layer_id"], "blush");
        assert_eq!(layout.layers[0]["role"], "face");
        assert_eq!(layout.layers[0]["bone"], "feet");
        assert_eq!(layout.expressions["Normal"]["mouth_smile"], 0.18);

        let _ = std::fs::remove_dir_all(&root);
    }
}
