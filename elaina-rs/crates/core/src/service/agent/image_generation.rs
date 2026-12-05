//! Governed image generation with persisted World drawing artifacts.
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::loader::settei::{ElainaSetteiCompiler, SetteiRenderMode};
use crate::infra::providers::image_generation::{generate_primary_with_references, GeneratedImage};
use crate::interface::bus::EventBus;
use crate::interface::{
    new_protocol_id, AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind,
    CapabilityOutput, EventKind, ObjectEvent, ObjectMetadata, ObjectType, OperationStatus,
};
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{Arc, RwLock},
};

pub struct ImageGenerationCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    config: Arc<RwLock<RuntimeConfig>>,
    event_bus: EventBus,
    gate: tokio::sync::Mutex<()>,
}
impl ImageGenerationCapability {
    pub fn new(config: Arc<RwLock<RuntimeConfig>>, event_bus: EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new("capability.generate_image", ObjectType::Capability, "Generate Image"),
            descriptor: CapabilityDescriptor {
                id: "capability.generate_image".into(), kind: CapabilityKind::Custom("image".into()),
                name: "Generate Image".into(),
                input_schema: json!({"type":"object","required":["prompt"],"properties":{
                    "prompt":{"type":"string","description":"A self-contained description of the requested image, without unrelated private conversation."},
                    "wardrobe":{"type":"string","description":"Optional Elaina wardrobe key or outfit hint (e.g. 'travel_robed', 'indoor_hatless_sleeveless', or a desktop skin key like 'school_uniform')."},
                    "title":{"type":"string","description":"Short title for the drawing."}},"additionalProperties":false}),
                output_schema: json!({"type":"object"}),
                description: "Generate one image only when the user asks for a drawing or image. Uses the image model selected in 魔力回路. Returns a locally saved image and drawing record. Do not substitute a written drawing description or claim completion without success; do not retry automatically.".into(),
                extra: json!({"source":"system.agent","sensitivity":"sensitive","owner_layer":"service",
                    "owner_path":"service/agent/image_generation","ui_category":"world","agent_usable":true,
                    "requires_grant":false,"execution_model":"sync"}),
            }, config, event_bus, gate: tokio::sync::Mutex::new(()),
        }
    }
}
impl AppObject for ImageGenerationCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}
impl Capability for ImageGenerationCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }
    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let _guard = self
                .gate
                .try_lock()
                .map_err(|_| AppError::Other("已经有一张画正在生成，请稍等。".into()))?;
            let config = self
                .config
                .read()
                .map_err(|_| AppError::Config("Settings lock unavailable".into()))?
                .clone();
            let prompt = input.payload["prompt"].as_str().unwrap_or("");
            let title = input.payload["title"]
                .as_str()
                .unwrap_or("伊蕾娜的画")
                .chars()
                .filter(|c| !c.is_control())
                .take(80)
                .collect::<String>();
            let title = if title.trim().is_empty() {
                "伊蕾娜的画"
            } else {
                title.trim()
            };
            let wardrobe = input.payload["wardrobe"].as_str();
            let compiled = ElainaSetteiCompiler::try_load_default()?.map(|compiler| {
                compiler.compile_elaina_scene(
                    wardrobe,
                    SetteiRenderMode::CharacterIllustration,
                    prompt,
                )
            });
            let (effective_prompt, references) = match compiled.as_ref() {
                Some(spec) => (spec.compiled_prompt.as_str(), spec.references.as_slice()),
                None => (prompt, &[][..]),
            };
            let image = generate_primary_with_references(&config, effective_prompt, references).await?;
            let mut payload = persist(
                &crate::infra::loader::paths::get_elaina_world_dir(),
                title,
                prompt,
                &image,
            )
            .await?;
            payload["model"] = json!(format!("{} / {}", config.image_primary.provider, config.image_primary.model));
            let event = ObjectEvent::new(
                new_protocol_id("evt_image"),
                "capability.generate_image",
                EventKind::OutputFinished,
            )
            .with_status(OperationStatus::Finished)
            .with_payload(payload.clone())
            .with_correlation(input.context["correlation_id"].as_str().unwrap_or_default())
            .with_causation(input.context["command_id"].as_str().unwrap_or_default());
            self.event_bus.emit_object(event);
            Ok(CapabilityOutput {
                artifacts: vec![
                    payload["image_path"].as_str().unwrap().into(),
                    payload["record_path"].as_str().unwrap().into(),
                ],
                payload,
            })
        })
    }
}

async fn persist(world: &Path, title: &str, prompt: &str, image: &GeneratedImage) -> Result<Value> {
    let directory = world.join("Artifacts").join("drawing");
    tokio::fs::create_dir_all(&directory).await?;
    let id = new_protocol_id("drawing");
    let filename = format!("{id}.{}", image.extension);
    let image_path = directory.join(&filename);
    let record_path = directory.join(format!("{id}.md"));
    tokio::fs::write(&image_path, &image.bytes).await?;
    let record = format!("# {title}\n\nKind: drawing\nCreated: {}\n\n![生成的图片]({filename})\n\n绘图描述：\n\n{}\n", chrono::Utc::now().to_rfc3339(), prompt.replace('\n', "\n> "));
    if let Err(error) = tokio::fs::write(&record_path, record).await {
        let _ = tokio::fs::remove_file(&image_path).await;
        return Err(error.into());
    }
    Ok(
        json!({"ok":true,"event":"image_generated","id":id,"title":title,
        "image_path":image_path.to_string_lossy(),"record_path":record_path.to_string_lossy()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn disabled_has_no_output_event_and_persistence_is_searchable() {
        let (bus, mut receiver) = EventBus::new(4);
        let cap =
            ImageGenerationCapability::new(Arc::new(RwLock::new(RuntimeConfig::default())), bus);
        assert!(cap
            .execute(CapabilityInput {
                payload: json!({"prompt":"hello"}),
                context: Value::Null
            })
            .await
            .is_err());
        assert!(receiver.try_recv().is_err());
        let world = std::env::temp_dir().join(new_protocol_id("image_test"));
        let result = persist(
            &world,
            "test drawing",
            "a flower",
            &GeneratedImage {
                bytes: vec![1, 2, 3],
                extension: "png",
            },
        )
        .await
        .unwrap();
        let record = tokio::fs::read_to_string(result["record_path"].as_str().unwrap())
            .await
            .unwrap();
        assert!(record.contains("a flower"));
        assert_eq!(
            tokio::fs::read(result["image_path"].as_str().unwrap())
                .await
                .unwrap(),
            vec![1, 2, 3]
        );
        tokio::fs::remove_dir_all(world).await.unwrap();
    }
}
