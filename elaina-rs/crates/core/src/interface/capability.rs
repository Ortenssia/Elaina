use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::interface::object::AppObject;
use crate::Result;

pub type CapabilityId = String;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityKind {
    Dialogue,
    TextGeneration,
    SpeechSynthesis,
    SpeechRecognition,
    InteractiveVoiceLookup,
    VisionAnalysis,
    CameraCapture,
    DesktopCapture,
    KnowledgeSearch,
    MemoryMutation,
    WindowControl,
    Rendering,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityDescriptor {
    pub id: CapabilityId,
    pub kind: CapabilityKind,
    pub name: String,
    #[serde(default)]
    pub input_schema: Value,
    #[serde(default)]
    pub output_schema: Value,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub extra: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityInput {
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub context: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityOutput {
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub artifacts: Vec<String>,
}

pub trait Capability: AppObject {
    fn descriptor(&self) -> &CapabilityDescriptor;

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>>;
}
