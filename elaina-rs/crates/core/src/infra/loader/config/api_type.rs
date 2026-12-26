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
    VertexAi,
    Ollama,
    AzureOpenai,
    #[serde(rename = "comfyui")]
    ComfyUi,
}

impl ProviderApiType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenaiChat => "openai_chat",
            Self::OpenaiResponses => "openai_responses",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::VertexAi => "vertex_ai",
            Self::Ollama => "ollama",
            Self::AzureOpenai => "azure_openai",
            Self::ComfyUi => "comfyui",
        }
    }

    pub fn supports_streaming_tools(self) -> bool {
        matches!(self, Self::OpenaiChat | Self::AzureOpenai)
    }
}
