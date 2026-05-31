use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct VoiceDescriptor {
    pub preferred_provider: String,
    pub ref_audio_map: HashMap<String, PathBuf>, // mood → ref audio path
    pub style_overrides: HashMap<String, String>,
    pub speed_overrides: HashMap<String, f64>,
}
