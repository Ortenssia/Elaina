//! Settings-file shape and transformations, independent of native/VFS I/O.

use super::*;

#[derive(Debug, Deserialize, Default)]
struct ConfigFile {
    #[serde(default)]
    runtime: RuntimeSection,
    #[serde(default)]
    companion: CompanionConfig,
    #[serde(default)]
    roleplay: RpConfig,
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
            image_primary: models.image_primary.or(self.image_primary).unwrap_or_default(),
            tts_backup: models.tts_backup.or(self.tts_backup),
            providers,
            companion: self.companion,
            roleplay: self.roleplay,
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

pub(super) fn reject_stale_companion_rp(document: &serde_yaml::Value) -> Result<()> {
    let Some(companion) = document
        .as_mapping()
        .and_then(|root| root.get(serde_yaml::Value::String("companion".into())))
        .and_then(serde_yaml::Value::as_mapping)
    else {
        return Ok(());
    };
    if companion.contains_key(serde_yaml::Value::String("rp".into())) {
        return Err(crate::AppError::Config(
            "setting.yaml no longer accepts companion.rp; move that section to top-level roleplay"
                .into(),
        ));
    }
    Ok(())
}

pub(super) fn encode(config: &RuntimeConfig) -> Result<String> {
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
            },
            "memory": config.memory,
            "agent_runtime": config.agent_runtime,
        },
        "companion": config.companion,
        "roleplay": config.roleplay,
        "traveler": config.traveler,
        "lumos": config.lumos,
    });
    let yaml = serde_yaml::to_string(&doc).map_err(|e| crate::AppError::Config(e.to_string()))?;
    Ok(yaml)
}

pub(super) fn decode(content: &str) -> Result<RuntimeConfig> {
    let document: serde_yaml::Value = serde_yaml::from_str(content)?;
    reject_stale_companion_rp(&document)?;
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
    fn old_settings_disable_images_and_new_route_round_trips() {
        let old = encode(&RuntimeConfig::default()).unwrap();
        let mut value: serde_yaml::Value = serde_yaml::from_str(&old).unwrap();
        value["runtime"]["models"].as_mapping_mut().unwrap().remove(serde_yaml::Value::String("image_primary".into()));
        let mut config = decode(&serde_yaml::to_string(&value).unwrap()).unwrap();
        assert!(!config.image_primary.is_enabled());
        config.image_primary = ModelRoute { provider:"art".into(),model:"gpt-image-1".into(),..Default::default() };
        let loaded = decode(&encode(&config).unwrap()).unwrap();
        assert_eq!(loaded.image_primary.provider,"art");
        assert_eq!(loaded.image_primary.model,"gpt-image-1");
    }
}
