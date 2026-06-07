use serde_json::json;

use crate::interface::{
    AppObject, ObjectMetadata, ObjectType, Provider, ProviderDescriptor, ProviderKind,
};
use crate::infra::loader::config::RuntimeConfig;

#[derive(Clone)]
pub struct ConfiguredProvider {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
}

impl ConfiguredProvider {
    pub fn new(id: String, descriptor: ProviderDescriptor) -> Self {
        Self {
            metadata: ObjectMetadata::new(id, ObjectType::Provider, descriptor.name.clone()),
            descriptor,
        }
    }
}

impl AppObject for ConfiguredProvider {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

use std::sync::Arc;

impl Provider for ConfiguredProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }
}

pub fn build_provider_catalog(config: &RuntimeConfig) -> Vec<Arc<dyn Provider>> {
    let mut providers: Vec<Arc<dyn Provider>> = Vec::new();

    providers.push(Arc::new(super::tts_style_bert::TtsStyleBert::new()));
    providers.push(Arc::new(super::tts_gpt_sovits::TtsGptSovits::new("gpt-sovits-v2proplus")));
    providers.push(Arc::new(super::tts_gpt_sovits::TtsGptSovits::new("gpt-sovits-v4")));

    for name in config.providers.keys() {
        let provider_config = config.providers.get(name);
        let supported_capabilities = supported_capabilities_for(config, name);
        let kinds = provider_kinds_for(config, name);
        let kind = kinds
            .first()
            .cloned()
            .unwrap_or(ProviderKind::Custom("configured".into()));
        let vendor = provider_config
            .and_then(|pc| vendor_from_base_url(&pc.base_url))
            .or_else(|| infer_vendor_from_name(name));
        let id = format!("provider.{name}");
        providers.push(Arc::new(ConfiguredProvider::new(
            id.clone(),
            ProviderDescriptor {
                id,
                kind,
                name: name.clone(),
                vendor,
                kinds,
                supported_capabilities,
                config_schema: json!({
                    "type": "object",
                    "properties": {
                        "base_url": { "type": "string" },
                        "timeout_seconds": { "type": "integer" },
                        "max_tokens": { "type": "integer" },
                        "temperature": { "type": "number" }
                    }
                }),
                description: "Runtime-configured backend provider.".into(),
            },
        )));
    }

    providers
}

fn supported_capabilities_for(config: &RuntimeConfig, name: &str) -> Vec<String> {
    let mut caps = Vec::new();
    if config.reason_primary.provider == name || config.reason_backup.provider == name {
        caps.push("capability.dialogue".into());
        caps.push("capability.text_generation".into());
        caps.push("capability.world_book_search".into());
    }
    if config.vision_primary.provider == name {
        caps.push("capability.vision_analysis".into());
    }
    if config.asr_primary.provider == name {
        caps.push("capability.speech_recognition".into());
    }
    if config.tts_primary.provider == name {
        caps.push("capability.speech_synthesis".into());
    }
    caps.sort();
    caps.dedup();
    caps
}

fn provider_kinds_for(config: &RuntimeConfig, name: &str) -> Vec<ProviderKind> {
    let mut kinds = Vec::new();
    if config.reason_primary.provider == name || config.reason_backup.provider == name {
        kinds.push(ProviderKind::Llm);
    }
    if config.vision_primary.provider == name {
        kinds.push(ProviderKind::Vision);
    }
    if config.tts_primary.provider == name {
        kinds.push(ProviderKind::Tts);
    }
    if config.asr_primary.provider == name {
        kinds.push(ProviderKind::Asr);
    }
    if kinds.is_empty() {
        kinds.push(ProviderKind::Custom("configured".into()));
    }
    kinds
}

fn vendor_from_base_url(base_url: &str) -> Option<String> {
    let url_lower = base_url.to_lowercase();
    if url_lower.contains("api.deepseek.com") {
        Some("DeepSeek".into())
    } else if url_lower.contains("dashscope.aliyuncs.com") || url_lower.contains("bailian") {
        Some("Alibaba Cloud (Bailian)".into())
    } else if url_lower.contains("api.openai.com") {
        Some("OpenAI".into())
    } else if url_lower.contains("anthropic.com") {
        Some("Anthropic".into())
    } else if url_lower.contains("open.bigmodel.cn") || url_lower.contains("zhipuai") {
        Some("Zhipu AI".into())
    } else if url_lower.contains("api.moonshot.cn") || url_lower.contains("moonshot") {
        Some("Moonshot".into())
    } else if url_lower.contains("localhost") || url_lower.contains("127.0.0.1") {
        Some("Local".into())
    } else {
        None
    }
}

fn infer_vendor_from_name(name: &str) -> Option<String> {
    let name_lower = name.to_lowercase();
    if name_lower.contains("deepseek") {
        Some("DeepSeek".into())
    } else if name_lower.contains("bailian")
        || name_lower.contains("alibaba")
        || name_lower.contains("aliyun")
    {
        Some("Alibaba Cloud (Bailian)".into())
    } else if name_lower.contains("openai") {
        Some("OpenAI".into())
    } else if name_lower.contains("anthropic") || name_lower.contains("claude") {
        Some("Anthropic".into())
    } else if name_lower.contains("zhipu") || name_lower.contains("智谱") {
        Some("Zhipu AI".into())
    } else if name_lower.contains("moonshot") || name_lower.contains("月之暗面") {
        Some("Moonshot".into())
    } else if name_lower.contains("lmstudio")
        || name_lower.contains("ollama")
        || name_lower.contains("local")
    {
        Some("Local".into())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_provider_catalog() {
        let config = RuntimeConfig::default();
        let catalog = build_provider_catalog(&config);
        assert!(!catalog.is_empty());

        let style_bert = catalog
            .iter()
            .find(|p| p.descriptor().id == "provider.style-bert-vits2-jpextra")
            .unwrap();
        assert!(style_bert.as_tts_provider().is_some());

        let gpt_sovits = catalog
            .iter()
            .find(|p| p.descriptor().id == "provider.gpt-sovits-v2proplus")
            .unwrap();
        assert!(gpt_sovits.as_tts_provider().is_some());

        let gpt_sovits_v4 = catalog
            .iter()
            .find(|p| p.descriptor().id == "provider.gpt-sovits-v4")
            .unwrap();
        assert!(gpt_sovits_v4.as_tts_provider().is_some());
    }
}
