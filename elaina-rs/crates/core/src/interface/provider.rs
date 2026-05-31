use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::interface::object::AppObject;

pub type ProviderId = String;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Llm,
    Multimodal,
    Tts,
    Asr,
    Vision,
    Storage,
    Renderer,
    Device,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDescriptor {
    pub id: ProviderId,
    pub kind: ProviderKind,
    pub name: String,
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub kinds: Vec<ProviderKind>,
    #[serde(default)]
    pub supported_capabilities: Vec<String>,
    #[serde(default)]
    pub config_schema: Value,
    #[serde(default)]
    pub description: String,
}

impl ProviderDescriptor {
    pub fn all_kinds(&self) -> Vec<&ProviderKind> {
        let mut kinds: Vec<&ProviderKind> = Vec::new();
        kinds.push(&self.kind);
        for k in &self.kinds {
            if k != &self.kind {
                kinds.push(k);
            }
        }
        kinds
    }

    pub fn has_kind(&self, kind: &ProviderKind) -> bool {
        self.kind == *kind || self.kinds.contains(kind)
    }
}

pub trait Provider: AppObject {
    fn descriptor(&self) -> &ProviderDescriptor;

    fn supports(&self, capability_id: &str) -> bool {
        self.descriptor()
            .supported_capabilities
            .iter()
            .any(|item| item == capability_id)
    }

    fn healthcheck(&self) -> futures::future::BoxFuture<'_, crate::Result<bool>> {
        Box::pin(async { Ok(true) })
    }

    fn configure(&mut self, _config: Value) -> crate::Result<()> {
        Ok(())
    }
}
