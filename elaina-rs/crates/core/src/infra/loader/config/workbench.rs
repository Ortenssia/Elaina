//! Stardust workbench defaults. New threads capture these independently of
//! chapter generation and Lumos policy; provider credentials remain shared.
use crate::domain::stardust::workbench::{ChatModelRoute, ChatPurpose, ChatThreadSettings};
use crate::interface::stardust_agent::AgentModelRoute;
use crate::interface::stardust_code::CodeModelRoute;
use crate::interface::stardust_drawing::DrawingRoute;
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StardustWorkbenchConfig {
    pub chat: StardustChatDefaults,
    pub translation: StardustTranslationDefaults,
    pub drawing: StardustDrawingDefaults,
    pub agent: StardustAgentDefaults,
    pub code: StardustCodeDefaults,
    /// Import inputs for the PostgreSQL workspace catalogs. Read from older
    /// settings files, never written back.
    #[serde(skip_serializing)]
    pub legacy_chat_workspaces: super::ChatWorkspaceCatalog,
    #[serde(skip_serializing)]
    pub legacy_drawing_workspaces: super::DrawingWorkspaceCatalog,
}

impl<'de> Deserialize<'de> for StardustWorkbenchConfig {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Default, Deserialize)]
        #[serde(default, deny_unknown_fields, rename_all = "camelCase")]
        struct Wire {
            chat: StardustChatDefaults,
            translation: StardustTranslationDefaults,
            drawing: StardustDrawingDefaults,
            agent: StardustAgentDefaults,
            code: StardustCodeDefaults,
            #[serde(default, deserialize_with = "present_catalog")]
            chat_workspaces: Option<super::ChatWorkspaceCatalog>,
            #[serde(default, deserialize_with = "present_catalog")]
            drawing_workspaces: Option<super::DrawingWorkspaceCatalog>,
        }
        fn present_catalog<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
            deserializer: D,
        ) -> std::result::Result<Option<T>, D::Error> {
            T::deserialize(deserializer).map(Some)
        }
        let wire = Wire::deserialize(deserializer)?;
        let legacy_chat_workspaces = wire.chat_workspaces.unwrap_or_else(|| {
            let mut catalog = super::ChatWorkspaceCatalog::default();
            catalog.workspaces[0].settings = ChatThreadSettings {
                models: wire.chat.default_models.clone(),
                system_prompt: wire.chat.system_prompt.clone(),
                max_context_messages: wire.chat.max_context_messages,
                ..Default::default()
            };
            catalog
        });
        let legacy_drawing_workspaces = wire.drawing_workspaces.unwrap_or_else(|| {
            let mut catalog = super::DrawingWorkspaceCatalog::default();
            catalog.workspaces[0].default_model = wire.drawing.default_model.clone();
            catalog
        });
        Ok(Self {
            chat: wire.chat,
            translation: wire.translation,
            drawing: wire.drawing,
            agent: wire.agent,
            code: wire.code,
            legacy_chat_workspaces,
            legacy_drawing_workspaces,
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustCodeDefaults {
    pub default_plugin_id: String,
    pub default_model: Option<CodeModelRoute>,
    pub default_reasoning: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustAgentDefaults {
    pub default_model: Option<AgentModelRoute>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustDrawingDefaults {
    pub default_model: Option<DrawingRoute>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustChatDefaults {
    pub default_models: Vec<ChatModelRoute>,
    pub system_prompt: String,
    pub max_context_messages: usize,
}
impl Default for StardustChatDefaults {
    fn default() -> Self {
        Self {
            default_models: Vec::new(),
            system_prompt: String::new(),
            max_context_messages: 40,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustTranslationDefaults {
    pub default_models: Vec<ChatModelRoute>,
    pub source_language: String,
    pub target_language: String,
}
impl Default for StardustTranslationDefaults {
    fn default() -> Self {
        Self {
            default_models: Vec::new(),
            source_language: "auto".into(),
            target_language: "zh".into(),
        }
    }
}

impl StardustWorkbenchConfig {
    /// The chat catalog to import into PostgreSQL when none is stored yet.
    /// An absent legacy catalog is seeded from the legacy chat defaults during
    /// deserialization; an intentional empty model selection remains empty.
    pub fn legacy_chat_workspace_catalog(&self) -> super::ChatWorkspaceCatalog {
        self.legacy_chat_workspaces.clone()
    }
    /// The drawing catalog to import into PostgreSQL when none is stored yet,
    /// seeded from `drawing.defaultModel` when the settings file has none.
    pub fn legacy_drawing_workspace_catalog(&self) -> super::DrawingWorkspaceCatalog {
        self.legacy_drawing_workspaces.clone()
    }
    pub fn thread_settings(&self, purpose: ChatPurpose) -> ChatThreadSettings {
        match purpose {
            ChatPurpose::Chat => ChatThreadSettings {
                models: self.chat.default_models.clone(),
                system_prompt: self.chat.system_prompt.clone(),
                max_context_messages: self.chat.max_context_messages,
                ..Default::default()
            },
            ChatPurpose::Translation => ChatThreadSettings {
                models: self.translation.default_models.clone(),
                source_language: self.translation.source_language.clone(),
                target_language: self.translation.target_language.clone(),
                ..Default::default()
            },
        }
    }

    pub fn validate(&self) -> Result<()> {
        validate_models(&self.chat.default_models)?;
        validate_models(&self.translation.default_models)?;
        if let Some(route) = &self.agent.default_model {
            validate_models(&[ChatModelRoute {
                provider: route.provider.clone(),
                model: route.model.clone(),
                thinking_mode: route.thinking_mode.clone(),
            }])?;
        }
        if !self.code.default_plugin_id.is_empty()
            && (self.code.default_plugin_id.len() > 128
                || !self
                    .code
                    .default_plugin_id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.')))
        {
            return Err(AppError::Config("无效的编程插件默认标识".into()));
        }
        if let Some(route) = &self.code.default_model {
            validate_models(&[ChatModelRoute {
                provider: route.provider.clone(),
                model: route.model.clone(),
                thinking_mode: None,
            }])?;
        }
        if self.code.default_reasoning.as_deref().is_some_and(|value| {
            value.is_empty()
                || value.len() > 64
                || value != value.trim()
                || value.chars().any(char::is_control)
        }) {
            return Err(AppError::Config("无效的编程默认推理选项".into()));
        }
        if let Some(route) = &self.drawing.default_model {
            if route.provider.is_empty()
                || route.provider != route.provider.trim()
                || route.model.is_empty()
                || route.model != route.model.trim()
                || route.provider.len() > 128
                || route.model.len() > 512
                || route.provider.chars().any(char::is_control)
                || route.model.chars().any(char::is_control)
            {
                return Err(AppError::Config(
                    "绘图默认模型须指定有效的连接和模型名称".into(),
                ));
            }
        }
        if !(2..=200).contains(&self.chat.max_context_messages) {
            return Err(AppError::Config(
                "聊天上下文消息上限须在 2～200 之间".into(),
            ));
        }
        if self.chat.system_prompt.len() > 24 * 1024 || self.chat.system_prompt.contains('\0') {
            return Err(AppError::Config("聊天系统提示词过长或含有无效字符".into()));
        }
        let supported = [
            "zh", "en", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar",
        ];
        if self.translation.source_language != "auto"
            && !supported.contains(&self.translation.source_language.as_str())
        {
            return Err(AppError::Config("不支持的翻译源语言".into()));
        }
        if !supported.contains(&self.translation.target_language.as_str()) {
            return Err(AppError::Config("不支持的翻译目标语言".into()));
        }
        Ok(())
    }
}

pub(super) fn validate_models(models: &[ChatModelRoute]) -> Result<()> {
    if models.len() > 4 {
        return Err(AppError::Config("最多配置四个并发模型".into()));
    }
    let mut identities = HashSet::new();
    for route in models {
        if route.provider.trim().is_empty()
            || route.provider.len() > 128
            || route.model.trim().is_empty()
            || route.model.len() > 512
            || route.provider.chars().any(char::is_control)
            || route.model.chars().any(char::is_control)
            || route.provider != route.provider.trim()
            || route.model != route.model.trim()
        {
            return Err(AppError::Config(
                "工作台模型须指定有效的连接和模型名称".into(),
            ));
        }
        if route
            .thinking_mode
            .as_deref()
            .is_some_and(|value| !matches!(value, "enabled" | "disabled"))
        {
            return Err(AppError::Config("无效的工作台模型思考模式".into()));
        }
        if !identities.insert((&route.provider, &route.model)) {
            return Err(AppError::Config("工作台默认模型不能重复".into()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_defaults_and_new_thread_ownership_are_independent() {
        let mut config: StardustWorkbenchConfig = serde_json::from_str("{}").unwrap();
        config.validate().unwrap();
        assert!(config.thread_settings(ChatPurpose::Chat).models.is_empty());
        config.chat.system_prompt = "literal user prompt".into();
        config.chat.default_models.push(ChatModelRoute {
            provider: "owned".into(),
            model: "chat".into(),
            thinking_mode: None,
        });
        let chat = config.thread_settings(ChatPurpose::Chat);
        let translation = config.thread_settings(ChatPurpose::Translation);
        assert_eq!(chat.system_prompt, "literal user prompt");
        assert!(translation.system_prompt.is_empty());
        assert!(translation.models.is_empty());
        assert_eq!(translation.target_language, "zh");
        config.chat.system_prompt = "later default".into();
        assert_eq!(chat.system_prompt, "literal user prompt");
        let restored: StardustWorkbenchConfig =
            serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
        assert_eq!(restored.chat.default_models[0].model, "chat");
        assert!(restored.drawing.default_model.is_none());
        assert!(restored.agent.default_model.is_none());
        assert!(restored.code.default_model.is_none());
        assert!(restored.code.default_plugin_id.is_empty());
        assert!(restored.code.default_reasoning.is_none());
    }

    #[test]
    fn invalid_defaults_are_rejected_without_normalizing_user_text() {
        let mut config = StardustWorkbenchConfig::default();
        config.chat.max_context_messages = 201;
        assert!(config.validate().is_err());
        config.chat.max_context_messages = 40;
        config.translation.target_language = "auto".into();
        assert!(config.validate().is_err());
        config.translation.target_language = "en".into();
        let route = ChatModelRoute {
            provider: "fixture".into(),
            model: "model".into(),
            thinking_mode: None,
        };
        config.chat.default_models = vec![route.clone(), route];
        assert!(config.validate().is_err());
        config.chat.default_models.pop();
        config.chat.system_prompt = "  exact prompt\n".into();
        config.validate().unwrap();
        assert_eq!(config.chat.system_prompt, "  exact prompt\n");
        config.drawing.default_model = Some(DrawingRoute {
            provider: "fixture".into(),
            model: "image".into(),
        });
        config.validate().unwrap();
        config.agent.default_model = Some(AgentModelRoute {
            provider: "fixture".into(),
            model: "agent".into(),
            thinking_mode: Some("enabled".into()),
        });
        config.validate().unwrap();
        let restored: StardustWorkbenchConfig =
            serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
        assert_eq!(restored.drawing.default_model.unwrap().model, "image");
        assert_eq!(restored.agent.default_model.unwrap().model, "agent");
        assert_eq!(restored.chat.system_prompt, config.chat.system_prompt);
        config.agent.default_model.as_mut().unwrap().thinking_mode = Some("unknown".into());
        assert!(config.validate().is_err());
        config.agent.default_model.as_mut().unwrap().thinking_mode = None;
        config.code.default_model = Some(CodeModelRoute {
            provider: "fixture".into(),
            model: "code".into(),
        });
        config.code.default_plugin_id = "pi".into();
        config.code.default_reasoning = Some("high".into());
        config.validate().unwrap();
        let code_snapshot: StardustWorkbenchConfig =
            serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
        assert_eq!(code_snapshot.code.default_model.unwrap().model, "code");
        assert_eq!(
            code_snapshot.code.default_reasoning.as_deref(),
            Some("high")
        );
        assert_eq!(code_snapshot.chat.system_prompt, "  exact prompt\n");
        config.code.default_plugin_id = "../plugin".into();
        assert!(config.validate().is_err());
        config.code.default_plugin_id = "pi".into();
        config.drawing.default_model.as_mut().unwrap().model = " invalid ".into();
        assert!(config.validate().is_err());
    }
}
