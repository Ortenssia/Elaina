use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type ObjectId = String;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectType {
    Runtime,
    Capability,
    Engine,
    Service,
    Provider,
    Renderer,
    Input,
    Output,
    Knowledge,
    State,
    Window,
    Plugin,
    Repository,
    Component,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectMetadata {
    pub id: ObjectId,
    pub object_type: ObjectType,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub extra: Value,
}

impl ObjectMetadata {
    pub fn new(id: impl Into<ObjectId>, object_type: ObjectType, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            object_type,
            name: name.into(),
            version: "0.1.0".into(),
            description: String::new(),
            tags: Vec::new(),
            extra: Value::Null,
        }
    }
}

pub trait AppObject: Send + Sync {
    fn metadata(&self) -> &ObjectMetadata;

    fn id(&self) -> &str {
        &self.metadata().id
    }

    fn object_type(&self) -> &ObjectType {
        &self.metadata().object_type
    }

    fn as_command_handler(&self) -> Option<&dyn crate::interface::command::CommandHandler> {
        None
    }

    fn as_lifecycle(&self) -> Option<&dyn crate::interface::lifecycle::Lifecycle> {
        None
    }

    fn as_renderable(&self) -> Option<&dyn crate::interface::renderer::RenderableObject> {
        None
    }

    fn as_hit_test(&self) -> Option<&dyn crate::interface::renderer::HitTestSource> {
        None
    }

    fn as_character(&self) -> Option<&dyn crate::interface::character::CharacterObject> {
        None
    }

    fn as_tts_provider(
        &self,
    ) -> Option<&dyn crate::service::providers::tts_provider_trait::TtsProvider> {
        None
    }
}

#[derive(Debug, Clone)]
pub struct DescriptorObject {
    metadata: ObjectMetadata,
}

impl DescriptorObject {
    pub fn new(metadata: ObjectMetadata) -> Self {
        Self { metadata }
    }
}

impl AppObject for DescriptorObject {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}
