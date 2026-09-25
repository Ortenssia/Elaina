use serde::{Deserialize, Serialize};

/// Wire format, independent of the vendor name and selected model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderApiType {
    #[default]
    OpenaiChat,
    OpenaiResponses,
    Anthropic,
    Gemini,
    Ollama,
    AzureOpenai,
}

impl ProviderApiType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenaiChat => "openai_chat",
            Self::OpenaiResponses => "openai_responses",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::Ollama => "ollama",
            Self::AzureOpenai => "azure_openai",
        }
    }

    pub fn supports_streaming_tools(self) -> bool {
        matches!(self, Self::OpenaiChat | Self::AzureOpenai)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::config::ProviderConfig;

    #[test]
    fn legacy_provider_defaults_and_all_protocols_round_trip() {
        let legacy: ProviderConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.api_type, ProviderApiType::OpenaiChat);
        for kind in [
            ProviderApiType::OpenaiChat,
            ProviderApiType::OpenaiResponses,
            ProviderApiType::Anthropic,
            ProviderApiType::Gemini,
            ProviderApiType::Ollama,
            ProviderApiType::AzureOpenai,
        ] {
            let config = ProviderConfig {
                api_type: kind,
                ..legacy.clone()
            };
            let yaml = serde_yaml::to_string(&config).unwrap();
            assert_eq!(
                serde_yaml::from_str::<ProviderConfig>(&yaml)
                    .unwrap()
                    .api_type,
                kind
            );
        }
        assert!(serde_json::from_str::<ProviderConfig>(r#"{"api_type":"unknown"}"#).is_err());
    }
}
