use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{Arc, RwLock};

use crate::infra::loader::config::RuntimeConfig;
use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::Result;

#[derive(Debug, Clone, Deserialize)]
pub struct InteractiveVoiceRequest {
    pub part_name: String,
    pub dialogue_key: Option<String>,
    pub intimacy: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct InteractiveVoiceResponse {
    pub wav_path: String,
    pub voice_key: String,
    pub voice_group: String,
    pub category: String,
    pub fallback_used: bool,
}

pub struct InteractiveVoiceCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    provider: Arc<dyn Fn() -> String + Send + Sync>,
}

impl InteractiveVoiceCapability {
    pub fn new(provider: impl Into<String>) -> Self {
        let provider = provider.into();
        Self::with_provider_reader(Arc::new(move || provider.clone()))
    }

    pub fn new_shared(config: Arc<RwLock<RuntimeConfig>>) -> Self {
        Self::with_provider_reader(Arc::new(move || {
            config
                .read()
                .map(|config| config.tts_primary.provider.clone())
                .unwrap_or_else(|poisoned| poisoned.into_inner().tts_primary.provider.clone())
        }))
    }

    fn with_provider_reader(provider: Arc<dyn Fn() -> String + Send + Sync>) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.interactive_voice",
                ObjectType::Capability,
                "Interactive Voice Lookup Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.interactive_voice".into(),
                kind: CapabilityKind::InteractiveVoiceLookup,
                name: "Interactive Voice Lookup".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["part_name", "intimacy"],
                    "properties": {
                        "part_name": { "type": "string" },
                        "dialogue_key": { "type": ["string", "null"] },
                        "intimacy": { "type": "number" }
                    }
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "wav_path": { "type": "string" },
                        "voice_key": { "type": "string" },
                        "voice_group": { "type": "string" },
                        "category": { "type": "string" },
                        "fallback_used": { "type": "boolean" }
                    }
                }),
                description:
                    "Resolve a pre-recorded interactive voice asset for mascot interactions.".into(),
                extra: json!({
                    "source": "system.speech",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/speech/interactive_voice",
                    "ui_category": "voice",
                    "agent_usable": false,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
            provider,
        }
    }

    pub fn resolve(&self, request: &InteractiveVoiceRequest) -> Result<InteractiveVoiceResponse> {
        resolve_interactive_voice(&(self.provider)(), request)
    }
}

impl AppObject for InteractiveVoiceCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for InteractiveVoiceCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let request: InteractiveVoiceRequest = serde_json::from_value(input.payload)?;
            let response = self.resolve(&request)?;
            Ok(CapabilityOutput {
                payload: serde_json::to_value(response)?,
                artifacts: vec![],
            })
        })
    }
}

pub fn resolve_from_voice_groups(
    voice_groups: &crate::infra::loader::character::OutfitVoiceGroups,
    request: &InteractiveVoiceRequest,
    provider: &str,
) -> Option<InteractiveVoiceResponse> {
    let group = voice_group_from_part(&request.part_name);
    let category = intimacy_category(request.intimacy);

    let keys = match group {
        "headpat" => &voice_groups.headpat,
        "badge" => &voice_groups.badge,
        "click" => &voice_groups.click,
        "idle" => &voice_groups.idle,
        _ => return None,
    };

    if keys.is_empty() {
        return None;
    }

    let base = interactive_voice_dir();
    let provider_dirs = provider_voice_dirs(provider);

    for key in keys {
        let key_with_category = format!("{key}_{category}");
        for provider_dir in &provider_dirs {
            let dir = provider_dir.map_or_else(|| base.clone(), |name| base.join(name));
            let path = dir.join(format!("{key_with_category}.wav"));
            if is_usable_wav(&path) {
                return Some(InteractiveVoiceResponse {
                    wav_path: path.to_string_lossy().to_string(),
                    voice_key: key_with_category,
                    voice_group: group.to_string(),
                    category: category.to_string(),
                    fallback_used: false,
                });
            }
        }
    }

    for key in keys {
        for provider_dir in &provider_dirs {
            let dir = provider_dir.map_or_else(|| base.clone(), |name| base.join(name));
            let path = dir.join(format!("{key}.wav"));
            if is_usable_wav(&path) {
                return Some(InteractiveVoiceResponse {
                    wav_path: path.to_string_lossy().to_string(),
                    voice_key: key.clone(),
                    voice_group: group.to_string(),
                    category: category.to_string(),
                    fallback_used: false,
                });
            }
        }
    }

    None
}

pub fn resolve_interactive_voice(
    provider: &str,
    request: &InteractiveVoiceRequest,
) -> Result<InteractiveVoiceResponse> {
    let category = intimacy_category(request.intimacy);
    let group = voice_group_from_part(&request.part_name);
    let preferred_key = request
        .dialogue_key
        .as_deref()
        .filter(|key| key_matches_group(key, group))
        .map(str::to_string)
        .unwrap_or_else(|| select_voice_key(group, category));

    let base = interactive_voice_dir();
    let provider_dirs = provider_voice_dirs(provider);
    let mut attempted = Vec::new();

    for provider_dir in &provider_dirs {
        let dir = provider_dir.map_or_else(|| base.clone(), |name| base.join(name));
        let path = dir.join(format!("{preferred_key}.wav"));
        attempted.push(path.clone());
        if is_usable_wav(&path) {
            return Ok(InteractiveVoiceResponse {
                wav_path: path.to_string_lossy().to_string(),
                voice_key: preferred_key,
                voice_group: group.to_string(),
                category: category.to_string(),
                fallback_used: false,
            });
        }
    }

    let fallback_key = select_voice_key("click", category);
    for provider_dir in &provider_dirs {
        let dir = provider_dir.map_or_else(|| base.clone(), |name| base.join(name));
        let path = dir.join(format!("{fallback_key}.wav"));
        attempted.push(path.clone());
        if is_usable_wav(&path) {
            return Ok(InteractiveVoiceResponse {
                wav_path: path.to_string_lossy().to_string(),
                voice_key: fallback_key,
                voice_group: "click".into(),
                category: category.to_string(),
                fallback_used: true,
            });
        }
    }

    Err(crate::AppError::NotFound(format!(
        "No interactive voice found for part='{}', group='{group}', category='{category}'. Tried: {}",
        request.part_name,
        attempted
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("; ")
    )))
}

fn interactive_voice_dir() -> PathBuf {
    crate::infra::loader::paths::get_project_root()
        .join("Characters")
        .join("Elaina")
        .join("Voice")
        .join("interactive")
}

fn intimacy_category(intimacy: f64) -> &'static str {
    if intimacy <= 15.0 {
        "cold"
    } else if intimacy <= 50.0 {
        "normal"
    } else if intimacy <= 85.0 {
        "friendly"
    } else {
        "sweet"
    }
}

fn voice_group_from_part(part_name: &str) -> &'static str {
    let part = part_name.to_lowercase();
    let idle_keys = ["idle", "hover", "greeting", "待机", "悬停", "问候"];
    let head_keys = [
        "head",
        "face",
        "eyebrow",
        "eyelash",
        "irides",
        "eyewhite",
        "eyewear",
        "ears",
        "nose",
        "mouth",
        "cheek",
        "hair",
        "front hair",
        "back hair",
        "fronthair",
        "backhair",
        "眼",
        "眉",
        "嘴",
        "鼻",
        "脸",
        "耳",
        "头",
        "髪",
        "发",
    ];
    let badge_keys = [
        "chest", "badge", "brooch", "ribbon", "neck", "objects", "topwear", "torso", "body",
        "胸针", "徽章", "领结", "脖", "颈", "衣", "上衣", "胸",
    ];
    let lower_body_keys = [
        "lower",
        "bottomwear",
        "legwear",
        "skirt",
        "leg",
        "thigh",
        "裙",
        "腿",
        "大腿",
    ];
    let click_keys = [
        "hand", "arm", "handwear", "foot", "footwear", "shoe", "手", "脚", "鞋",
    ];

    if idle_keys.iter().any(|key| part.contains(key)) {
        "idle"
    } else if head_keys.iter().any(|key| part.contains(key)) {
        "headpat"
    } else if badge_keys.iter().any(|key| part.contains(key)) {
        "badge"
    } else if lower_body_keys.iter().any(|key| part.contains(key)) {
        "click"
    } else if click_keys.iter().any(|key| part.contains(key)) {
        "click"
    } else {
        "click"
    }
}

fn key_matches_group(key: &str, group: &str) -> bool {
    key.to_lowercase().starts_with(&format!("{group}_"))
}

fn select_voice_key(group: &str, category: &str) -> String {
    let max = match (group, category) {
        ("headpat", "normal") => 3,
        ("headpat", _) => 2,
        ("badge", "normal") => 3,
        ("badge", "cold") => 2,
        ("badge", "friendly") => 2,
        ("badge", "sweet") => 2,
        ("idle", _) => 3,
        _ => 1,
    };
    let index = if max <= 1 { 1 } else { random_index(max) };
    format!("{group}_{category}_{index}")
}

fn random_index(max: u32) -> u32 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    nanos % max + 1
}

fn provider_voice_dirs(provider: &str) -> Vec<Option<&'static str>> {
    let provider = provider.to_lowercase().replace('_', "-");
    if provider.contains("style-bert") {
        vec![Some("style-bert-vits2"), None, Some("gpt-sovits")]
    } else if provider.contains("gpt-sovits") {
        vec![Some("gpt-sovits"), None, Some("style-bert-vits2")]
    } else {
        vec![None, Some("style-bert-vits2"), Some("gpt-sovits")]
    }
}

fn is_usable_wav(path: &Path) -> bool {
    path.exists()
        && path.extension().and_then(|ext| ext.to_str()) == Some("wav")
        && path.metadata().map(|m| m.len() > 1024).unwrap_or(false)
}
