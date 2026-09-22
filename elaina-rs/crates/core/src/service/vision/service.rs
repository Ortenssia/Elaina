use std::collections::HashMap;

use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};

use crate::infra::loader::config::RuntimeConfig;
use crate::infra::providers::openai_compat_client::OpenAiCompatClient;
use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::Result;

const TEXT_ONLY_QWEN37_MAX_SNAPSHOT: &str = "qwen3.7-max-2026-05-20";
const SUPPORTED_QWEN37_MAX_VISION_SNAPSHOT: &str = "qwen3.7-max-2026-06-08";

fn validate_visual_model(model: &str) -> Result<()> {
    let model = model.trim();
    if model.eq_ignore_ascii_case(TEXT_ONLY_QWEN37_MAX_SNAPSHOT) {
        return Err(crate::AppError::Config(format!(
            "Vision model '{model}' is a text-only snapshot. Select '{SUPPORTED_QWEN37_MAX_VISION_SNAPSHOT}' or another model that supports image input."
        )));
    }
    if model.is_empty() {
        return Err(crate::AppError::Config(
            "Vision model must not be empty".into(),
        ));
    }
    Ok(())
}

pub struct VisionService {
    metadata: ObjectMetadata,
    capability: CapabilityDescriptor,
    clients: HashMap<String, OpenAiCompatClient>,
    #[allow(dead_code)]
    config: Arc<RwLock<RuntimeConfig>>,
}

impl VisionService {
    pub fn new(clients: HashMap<String, OpenAiCompatClient>, config: RuntimeConfig) -> Self {
        Self::new_shared(clients, Arc::new(RwLock::new(config)))
    }

    pub fn new_shared(
        clients: HashMap<String, OpenAiCompatClient>,
        config: Arc<RwLock<RuntimeConfig>>,
    ) -> Self {
        Self {
            metadata: ObjectMetadata::new("service.vision", ObjectType::Service, "Vision Service"),
            capability: CapabilityDescriptor {
                id: "capability.vision_analysis".into(),
                kind: CapabilityKind::VisionAnalysis,
                name: "Vision Analysis".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["instruction", "image_paths"],
                    "properties": {
                        "instruction": { "type": "string" },
                        "image_paths": { "type": "array", "items": { "type": "string" } }
                    }
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "summary": { "type": "string" }
                    }
                }),
                description: "Analyze images with a configured vision model.".into(),
                extra: json!({
                    "source": "system.vision",
                    "sensitivity": "sensitive",
                    "owner_layer": "service",
                    "owner_path": "service/vision",
                    "ui_category": "vision",
                    "agent_usable": false,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
            clients,
            config,
        }
    }

    fn current_config(&self) -> RuntimeConfig {
        self.config
            .read()
            .map(|config| config.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// Describe an image or set of images in natural language.
    pub async fn describe(&self, instruction: &str, image_paths: &[String]) -> Result<String> {
        let config = self.current_config();
        let provider = &config.vision_primary;
        if !provider.is_enabled() {
            return Err(crate::AppError::Config(
                "视觉观测未启用，请在魔力回路中选择模型并保存。".into(),
            ));
        }
        validate_visual_model(&provider.model)?;
        if let Some(client) = self.clients.get(&provider.provider) {
            client
                .chat_vision(
                    &provider.model,
                    "You are a precise visual assistant. Describe the image concisely in Chinese.",
                    instruction,
                    image_paths,
                )
                .await
        } else {
            Err(crate::AppError::NotFound(
                "Vision provider not configured".into(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{validate_visual_model, VisionService};
    use crate::infra::loader::config::RuntimeConfig;
    use std::collections::HashMap;
    use std::sync::{Arc, RwLock};

    #[test]
    fn rejects_qwen37_max_snapshot_before_visual_support() {
        let error = validate_visual_model("qwen3.7-max-2026-05-20").unwrap_err();
        assert!(error.to_string().contains("text-only snapshot"));
        assert!(error.to_string().contains("qwen3.7-max-2026-06-08"));
    }

    #[test]
    fn accepts_supported_visual_models() {
        for model in [
            "qwen3.7-max-2026-06-08",
            "qwen3.7-plus-2026-05-26",
            "qwen-vl-plus",
        ] {
            validate_visual_model(model).unwrap();
        }
    }

    #[test]
    fn shared_config_switches_the_next_vision_route_without_restart() {
        let config = Arc::new(RwLock::new(RuntimeConfig::default()));
        let service = VisionService::new_shared(HashMap::new(), config.clone());

        config.write().unwrap().vision_primary.model = "vision-hot-model".into();

        assert_eq!(
            service.current_config().vision_primary.model,
            "vision-hot-model"
        );
    }

    #[tokio::test]
    async fn disabled_vision_route_rejects_before_client_or_file_access() {
        let config = Arc::new(RwLock::new(RuntimeConfig::default()));
        let service = VisionService::new_shared(HashMap::new(), config.clone());
        for (provider, model) in [("", ""), ("configured", " "), (" ", "image-model")] {
            let mut route = config.write().unwrap();
            route.vision_primary.provider = provider.into();
            route.vision_primary.model = model.into();
            drop(route);
            let error = service
                .describe("describe", &["nonexistent.png".into()])
                .await
                .unwrap_err();
            assert!(error.to_string().contains("视觉观测未启用"));
        }
    }
}

impl AppObject for VisionService {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for VisionService {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.capability
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let instruction = input
                .payload
                .get("instruction")
                .and_then(Value::as_str)
                .ok_or_else(|| crate::AppError::Parse("Missing 'instruction' in payload".into()))?;
            let image_paths_val = input
                .payload
                .get("image_paths")
                .ok_or_else(|| crate::AppError::Parse("Missing 'image_paths' in payload".into()))?;
            let image_paths: Vec<String> = serde_json::from_value(image_paths_val.clone())?;
            let summary = self.describe(instruction, &image_paths).await?;
            Ok(CapabilityOutput {
                payload: json!({ "summary": summary }),
                artifacts: image_paths,
            })
        })
    }
}
