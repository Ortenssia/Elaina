use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use crate::Result;

pub const PROSODY_DIM: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnchorEntry {
    pub name: String,
    pub vector: Vec<f32>,
    #[serde(default = "default_sdp_ratio")]
    pub sdp_ratio: f32,
    #[serde(default = "default_noise_scale")]
    pub noise_scale: f32,
    #[serde(default = "default_noise_scale_w")]
    pub noise_scale_w: f32,
    #[serde(default = "default_length_scale")]
    pub length_scale: f32,
}

fn default_sdp_ratio() -> f32 {
    0.2
}
fn default_noise_scale() -> f32 {
    0.6
}
fn default_noise_scale_w() -> f32 {
    0.8
}
fn default_length_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, Default)]
pub struct AnchorBank {
    entries: HashMap<String, AnchorEntry>,
}

impl AnchorBank {
    pub fn load_from_json(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        let parsed: serde_json::Value = serde_json::from_str(&raw)?;
        let mut entries = HashMap::new();
        if let Some(arr) = parsed.as_array() {
            for item in arr {
                if let Ok(entry) = serde_json::from_value::<AnchorEntry>(item.clone()) {
                    if entry.vector.len() == PROSODY_DIM {
                        entries.insert(entry.name.to_ascii_lowercase(), entry);
                    }
                }
            }
        } else if let Some(obj) = parsed.get("anchors").and_then(|v| v.as_object()) {
            for (key, item) in obj {
                if let Ok(mut entry) = serde_json::from_value::<AnchorEntry>(item.clone()) {
                    if entry.name.is_empty() {
                        entry.name = key.clone();
                    }
                    if entry.vector.len() == PROSODY_DIM {
                        entries.insert(key.to_ascii_lowercase(), entry);
                    }
                }
            }
        }
        Ok(Self { entries })
    }

    pub fn get(&self, name: &str) -> Option<&AnchorEntry> {
        self.entries.get(&name.trim().to_ascii_lowercase())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedProsody {
    pub anchor_name: String,
    pub sdp_ratio: f32,
    pub noise_scale: f32,
    pub noise_scale_w: f32,
    pub length_scale: f32,
    pub style_weight: f32,
}

/// Spherical linear interpolation on 256-D prosody anchor vectors with linear
/// fallback when vectors are nearly collinear or degenerate.
pub fn slerp_256(a: &[f32; PROSODY_DIM], b: &[f32; PROSODY_DIM], t: f32) -> [f32; PROSODY_DIM] {
    let t = t.clamp(0.0, 1.0);
    let norm_a = a.iter().map(|v| v * v).sum::<f32>().sqrt();
    let norm_b = b.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm_a < 1e-6 || norm_b < 1e-6 {
        let mut out = [0.0f32; PROSODY_DIM];
        for i in 0..PROSODY_DIM {
            out[i] = a[i] * (1.0 - t) + b[i] * t;
        }
        return out;
    }

    let mut dot = 0.0f32;
    for i in 0..PROSODY_DIM {
        dot += (a[i] / norm_a) * (b[i] / norm_b);
    }
    dot = dot.clamp(-1.0, 1.0);

    let mut out = [0.0f32; PROSODY_DIM];
    if dot > 0.9995 {
        for i in 0..PROSODY_DIM {
            out[i] = (a[i] / norm_a) * (1.0 - t) + (b[i] / norm_b) * t;
        }
        let n = out.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        for v in &mut out {
            *v /= n;
        }
        return out;
    }

    let theta_0 = dot.acos();
    let sin_theta_0 = theta_0.sin().max(1e-6);
    let theta = theta_0 * t;
    let s0 = (theta_0 - theta).sin() / sin_theta_0;
    let s1 = theta.sin() / sin_theta_0;

    for i in 0..PROSODY_DIM {
        out[i] = s0 * (a[i] / norm_a) + s1 * (b[i] / norm_b);
    }
    out
}

/// Map mood + optional explicit anchor/tuning into continuous unified acoustic parameters.
pub fn resolve_prosody_preset(
    mood: &str,
    prosody_anchor: Option<&str>,
    style_weight: Option<f32>,
    speed: Option<f32>,
    tuning: Option<(f32, f32, f32)>,
) -> ResolvedProsody {
    let mood_lower = mood.trim().to_ascii_lowercase();
    let (default_anchor, base_sdp, base_noise, base_noise_w, base_len, default_weight) =
        match mood_lower.as_str() {
            "smug" | "proud" => ("smug_tease", 0.45f32, 0.62f32, 0.80f32, 0.96f32, 0.85f32),
            "teasing" => ("teasing", 0.42, 0.60, 0.80, 0.96, 0.80),
            "deadpan" | "jitome" => ("deadpan_cold", 0.15, 0.48, 0.72, 0.88, 0.90),
            "sigh" | "annoyed" | "tired" => ("gentle_sigh", 0.50, 0.56, 0.82, 1.12, 0.80),
            "embarrassed" | "flustered" => ("flustered", 0.36, 0.70, 0.85, 0.92, 0.75),
            "curious" | "excited" | "happy" => ("happy_sparkle", 0.42, 0.62, 0.80, 0.94, 0.80),
            "angry" => ("polite_scold", 0.30, 0.66, 0.84, 0.91, 0.95),
            "sad" | "sulking" | "depressed" => ("somber", 0.48, 0.54, 0.78, 1.10, 0.75),
            "gentle" => ("warm_gentle", 0.35, 0.56, 0.76, 1.02, 0.70),
            "surprised" => ("surprised", 0.38, 0.68, 0.84, 0.92, 0.85),
            _ => ("neutral", 0.25, 0.58, 0.78, 1.00, 0.50),
        };

    let anchor_name = prosody_anchor
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default_anchor)
        .to_string();

    let speed_mult = speed.unwrap_or(1.0).clamp(0.75, 1.25);
    let length_scale = (base_len / speed_mult).clamp(0.68, 1.35);

    let (sdp_ratio, noise_scale, noise_scale_w) = match tuning {
        Some((rhythm, voice, pause)) => (
            ((base_sdp + rhythm) * 0.5).clamp(0.0, 1.0),
            ((base_noise + voice) * 0.5).clamp(0.1, 1.5),
            ((base_noise_w + pause) * 0.5).clamp(0.1, 1.5),
        ),
        None => (base_sdp, base_noise, base_noise_w),
    };

    ResolvedProsody {
        anchor_name,
        sdp_ratio,
        noise_scale,
        noise_scale_w,
        length_scale,
        style_weight: style_weight.unwrap_or(default_weight).clamp(0.0, 2.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slerp_256_interpolates_unit_sphere_endpoints_and_midpoint() {
        let mut a = [0.0f32; PROSODY_DIM];
        let mut b = [0.0f32; PROSODY_DIM];
        a[0] = 1.0;
        b[1] = 1.0;
        let mid = slerp_256(&a, &b, 0.5);
        assert!((mid[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
        assert!((mid[1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
    }

    #[test]
    fn resolve_prosody_preset_distinguishes_galgame_moods() {
        let smug = resolve_prosody_preset("Smug", None, None, None, None);
        let deadpan = resolve_prosody_preset("Deadpan", None, None, None, None);
        let sigh = resolve_prosody_preset("Sigh", None, None, None, None);
        assert_eq!(smug.anchor_name, "smug_tease");
        assert_eq!(deadpan.anchor_name, "deadpan_cold");
        assert_eq!(sigh.anchor_name, "gentle_sigh");
        assert!(deadpan.sdp_ratio < smug.sdp_ratio);
        assert!(sigh.length_scale > deadpan.length_scale);
    }
}
