use super::ProviderConfig;
use serde::{Deserialize, Serialize};

/// Overrides for one exact model ID under a provider. Missing fields retain the
/// legacy provider defaults; keeping the map with the provider makes rename safe.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelRequestParameters {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
}

impl ProviderConfig {
    pub fn model_max_tokens(&self, model: &str) -> u32 {
        self.model_parameters
            .get(model)
            .and_then(|p| p.max_tokens)
            .unwrap_or(self.max_tokens)
    }
    pub fn model_timeout_seconds(&self, model: &str) -> u32 {
        self.model_parameters
            .get(model)
            .and_then(|p| p.timeout_seconds)
            .unwrap_or(self.timeout_seconds)
    }
}
