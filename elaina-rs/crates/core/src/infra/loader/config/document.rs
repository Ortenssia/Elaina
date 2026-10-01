//! Settings-file shape and transformations, independent of native/VFS I/O.

use super::*;

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    #[serde(default)]
    runtime: RuntimeSection,
    #[serde(default)]
    companion: CompanionConfig,
    #[serde(default)]
    stardust: StardustConfig,
    #[serde(default)]
    reason_primary: Option<ModelRoute>,
    #[serde(default)]
    reason_backup: Option<ModelRoute>,
    #[serde(default)]
    vision_primary: Option<ModelRoute>,
    #[serde(default)]
    asr_primary: Option<ModelRoute>,
    #[serde(default)]
    image_primary: Option<ModelRoute>,
    #[serde(default)]
    tts_primary: Option<ModelRoute>,
    #[serde(default)]
    tts_backup: Option<ModelRoute>,
    #[serde(default)]
    agent_primary: Option<ModelRoute>,
    #[serde(default)]
    memory_primary: Option<ModelRoute>,
    #[serde(default)]
    narrative_primary: Option<ModelRoute>,
    #[serde(default)]
    providers: HashMap<String, ProviderConfig>,
    #[serde(default)]
    traveler: TravelerConfig,
    #[serde(default)]
    memory: Option<MemoryConfig>,
    #[serde(default)]
    lumos: LumosConfig,
    #[serde(default)]
    agent_runtime: Option<AgentRuntimeConfig>,
}

#[derive(Debug, Deserialize, Default)]
struct RuntimeSection {
    #[serde(default)]
    models: RuntimeModels,
    #[serde(default)]
    providers: HashMap<String, ProviderConfig>,
    #[serde(default)]
    memory: Option<MemoryConfig>,
    #[serde(default)]
    agent_runtime: Option<AgentRuntimeConfig>,
}

#[derive(Debug, Deserialize, Default)]
struct RuntimeModels {
    #[serde(default)]
    reason_primary: Option<ModelRoute>,
    #[serde(default)]
    reason_backup: Option<ModelRoute>,
    #[serde(default)]
    vision_primary: Option<ModelRoute>,
    #[serde(default)]
    asr_primary: Option<ModelRoute>,
    #[serde(default)]
    image_primary: Option<ModelRoute>,
    #[serde(default)]
    tts_primary: Option<ModelRoute>,
    #[serde(default)]
    tts_backup: Option<ModelRoute>,
    #[serde(default)]
    agent_primary: Option<ModelRoute>,
    #[serde(default)]
    memory_primary: Option<ModelRoute>,
    #[serde(default)]
    narrative_primary: Option<ModelRoute>,
}

impl ConfigFile {
    fn into_runtime_config(self) -> Result<RuntimeConfig> {
        let models = self.runtime.models;
        let providers = if self.runtime.providers.is_empty() {
            self.providers
        } else {
            self.runtime.providers
        };
        let memory = self.runtime.memory.or(self.memory).unwrap_or_default();

        Ok(RuntimeConfig {
            reason_primary: route_or_err(
                models.reason_primary.or(self.reason_primary),
                "reason_primary",
            )?,
            reason_backup: route_or_err(
                models.reason_backup.or(self.reason_backup),
                "reason_backup",
            )?,
            vision_primary: route_or_err(
                models.vision_primary.or(self.vision_primary),
                "vision_primary",
            )?,
            asr_primary: route_or_err(models.asr_primary.or(self.asr_primary), "asr_primary")?,
            tts_primary: route_or_err(models.tts_primary.or(self.tts_primary), "tts_primary")?,
            image_primary: models
                .image_primary
                .or(self.image_primary)
                .unwrap_or_default(),
            tts_backup: models.tts_backup.or(self.tts_backup),
            // Optional Lumos roles: absent means "follow the chat model".
            agent_primary: models
                .agent_primary
                .or(self.agent_primary)
                .unwrap_or_default(),
            memory_primary: models
                .memory_primary
                .or(self.memory_primary)
                .unwrap_or_default(),
            narrative_primary: models
                .narrative_primary
                .or(self.narrative_primary)
                .unwrap_or_default(),
            providers,
            companion: self.companion,
            stardust: self.stardust,
            traveler: self.traveler,
            memory,
            lumos: self.lumos,
            agent_runtime: self
                .runtime
                .agent_runtime
                .or(self.agent_runtime)
                .unwrap_or_default(),
        })
    }
}

fn route_or_err(route: Option<ModelRoute>, name: &str) -> Result<ModelRoute> {
    route.ok_or_else(|| crate::AppError::Config(format!("Missing model route: {name}")))
}

pub(super) fn encode(config: &RuntimeConfig) -> Result<String> {
    config.stardust.prompt_presets.validate()?;
    config.stardust.workbench.validate()?;
    let doc = serde_json::json!({
        "runtime": {
            "providers": config.providers,
            "models": {
                "reason_primary": config.reason_primary,
                "reason_backup": config.reason_backup,
                "vision_primary": config.vision_primary,
                "asr_primary": config.asr_primary,
                "image_primary": config.image_primary,
                "tts_primary": config.tts_primary,
                "tts_backup": config.tts_backup,
                "agent_primary": config.agent_primary,
                "memory_primary": config.memory_primary,
                "narrative_primary": config.narrative_primary,
            },
            "memory": config.memory,
            "agent_runtime": config.agent_runtime,
        },
        "companion": config.companion,
        "stardust": config.stardust,
        "traveler": config.traveler,
        "lumos": config.lumos,
    });
    let yaml = serde_yaml::to_string(&doc).map_err(|e| crate::AppError::Config(e.to_string()))?;
    Ok(yaml)
}

fn validate_companion_namespace(document: &serde_yaml::Value) -> Result<()> {
    let Some(companion) = document
        .as_mapping()
        .and_then(|root| root.get(serde_yaml::Value::String("companion".into())))
        .and_then(serde_yaml::Value::as_mapping)
    else {
        return Ok(());
    };
    // Companion's historical presentation fields may remain harmlessly ignored.
    // Retired business namespaces require an explicit unsupported response.
    if ["rp", "roleplay"]
        .iter()
        .any(|key| companion.contains_key(serde_yaml::Value::String((*key).into())))
    {
        return Err(crate::AppError::Config("Retired companion business configuration is unsupported; migrate into Stardust offline".into()));
    }
    Ok(())
}

pub(super) fn decode(content: &str) -> Result<RuntimeConfig> {
    let document: serde_yaml::Value = serde_yaml::from_str(content)?;
    validate_companion_namespace(&document)?;
    let mut config = serde_yaml::from_value::<ConfigFile>(document)?.into_runtime_config()?;
    config.resolve();
    Ok(config)
}

pub(super) fn with_skin(content: &str, skin: &str) -> Result<String> {
    use serde_yaml::Value;
    let mut document: Value = serde_yaml::from_str(content)?;
    let root = document
        .as_mapping_mut()
        .ok_or_else(|| crate::AppError::Config("Settings document must be a mapping".into()))?;
    let companion = root
        .entry(Value::String("companion".into()))
        .or_insert_with(|| Value::Mapping(Default::default()));
    let companion = companion
        .as_mapping_mut()
        .ok_or_else(|| crate::AppError::Config("companion settings must be a mapping".into()))?;
    companion.insert(Value::String("skin".into()), Value::String(skin.into()));
    Ok(serde_yaml::to_string(&document)?)
}

#[cfg(test)]
mod image_route_tests {
    use super::*;
    #[test]
    fn retired_settings_namespaces_are_rejected_instead_of_defaulting() {
        let original = encode(&RuntimeConfig::default()).unwrap();
        let mut document: serde_yaml::Value = serde_yaml::from_str(&original).unwrap();
        document["roleplay"] = serde_yaml::Value::Mapping(Default::default());
        assert!(decode(&serde_yaml::to_string(&document).unwrap()).is_err());
        let mut document: serde_yaml::Value = serde_yaml::from_str(&original).unwrap();
        document["companion"]["rp"] = serde_yaml::Value::Mapping(Default::default());
        assert!(decode(&serde_yaml::to_string(&document).unwrap()).is_err());
    }

    #[test]
    fn stardust_routes_and_persona_do_not_follow_lumos_changes() {
        let mut config = RuntimeConfig::default();
        config.stardust.model_primary = ModelRoute {
            provider: "platform".into(),
            model: "conversation".into(),
            ..Default::default()
        };
        config.stardust.persona = "Owned Stardust persona".into();
        config.stardust.prompt_presets = StardustPromptPresets {
            enabled: true,
            selected_preset_id: "creative".into(),
            prefer_character_prompts: true,
            presets: vec![StardustPromptPreset {
                id: "creative".into(),
                name: "创作".into(),
                main_prompt: "MAIN {{char}}".into(),
                post_history_instructions: "POST {{user}}".into(),
            }],
        };
        config.reason_primary = ModelRoute {
            provider: "daily".into(),
            model: "companion".into(),
            ..Default::default()
        };
        config.reason_backup = ModelRoute {
            provider: "daily-backup".into(),
            model: "companion-backup".into(),
            ..Default::default()
        };
        config.resolve();
        let loaded = decode(&encode(&config).unwrap()).unwrap();
        assert_eq!(loaded.stardust.model_primary.provider, "platform");
        assert_eq!(loaded.stardust.model_primary.model, "conversation");
        assert_eq!(loaded.stardust.persona, "Owned Stardust persona");
        assert_eq!(
            loaded.stardust.prompt_presets,
            config.stardust.prompt_presets
        );
        assert_eq!(loaded.reason_primary.provider, "daily");
    }

    #[test]
    fn stardust_prompt_presets_decode_old_settings_and_reject_invalid_saves() {
        let mut value: serde_yaml::Value =
            serde_yaml::from_str(&encode(&RuntimeConfig::default()).unwrap()).unwrap();
        value["stardust"]
            .as_mapping_mut()
            .unwrap()
            .remove(serde_yaml::Value::String("promptPresets".into()));
        let loaded = decode(&serde_yaml::to_string(&value).unwrap()).unwrap();
        assert_eq!(
            loaded.stardust.prompt_presets,
            StardustPromptPresets::default()
        );
        let mut invalid = RuntimeConfig::default();
        invalid.stardust.prompt_presets.enabled = true;
        assert!(encode(&invalid).is_err());
        value["stardust"]["promptPresets"] =
            serde_yaml::from_str("enabled: true\nselectedPresetId: unknown\npresets: []\n")
                .unwrap();
        assert!(decode(&serde_yaml::to_string(&value).unwrap()).is_err());
    }

    #[test]
    fn old_settings_disable_images_and_new_route_round_trips() {
        let old = encode(&RuntimeConfig::default()).unwrap();
        let mut value: serde_yaml::Value = serde_yaml::from_str(&old).unwrap();
        value["runtime"]["models"]
            .as_mapping_mut()
            .unwrap()
            .remove(serde_yaml::Value::String("image_primary".into()));
        let mut config = decode(&serde_yaml::to_string(&value).unwrap()).unwrap();
        assert!(!config.image_primary.is_enabled());
        config.image_primary = ModelRoute {
            provider: "art".into(),
            model: "gpt-image-1".into(),
            ..Default::default()
        };
        let loaded = decode(&encode(&config).unwrap()).unwrap();
        assert_eq!(loaded.image_primary.provider, "art");
        assert_eq!(loaded.image_primary.model, "gpt-image-1");
    }

    #[test]
    fn lumos_role_routes_round_trip_and_default_to_unassigned() {
        // A settings file from before the roles existed has none of the keys.
        let mut value: serde_yaml::Value =
            serde_yaml::from_str(&encode(&RuntimeConfig::default()).unwrap()).unwrap();
        for key in ["agent_primary", "memory_primary", "narrative_primary"] {
            value["runtime"]["models"]
                .as_mapping_mut()
                .unwrap()
                .remove(serde_yaml::Value::String(key.into()));
        }
        let mut config = decode(&serde_yaml::to_string(&value).unwrap()).unwrap();
        assert!(!config.agent_primary.is_enabled());
        assert!(!config.memory_primary.is_enabled());
        assert!(!config.narrative_primary.is_enabled());
        config.memory_primary = ModelRoute {
            provider: "cheap".into(),
            model: "memory-model".into(),
            ..Default::default()
        };
        config.agent_primary = ModelRoute {
            provider: "tools".into(),
            model: "planner".into(),
            ..Default::default()
        };
        let yaml = encode(&config).unwrap();
        assert!(yaml.contains("memory_primary"));
        let loaded = decode(&yaml).unwrap();
        assert_eq!(loaded.memory_primary.model, "memory-model");
        assert_eq!(loaded.agent_primary.provider, "tools");
        assert!(!loaded.narrative_primary.is_enabled());
    }
}
