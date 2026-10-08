//! Stardust workbench defaults. New topics capture these independently of
//! chapter generation and Lumos policy; provider credentials remain shared.
use crate::domain::stardust::workbench::{ChatModelRoute, ChatPurpose, ChatSettings};
use crate::domain::stardust::workspaces::{
    validate_models, AssistantCatalog, DrawingWorkspaceCatalog,
};
use crate::interface::stardust_drawing::DrawingRoute;
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StardustWorkbenchConfig {
    pub chat: StardustChatDefaults,
    pub translation: StardustTranslationDefaults,
    pub drawing: StardustDrawingDefaults,
    pub hub: StardustHubDefaults,
    pub backup: StardustBackupSettings,
    pub quick_ask: StardustQuickAskSettings,
    /// Import inputs for the PostgreSQL workspace catalogs. Read from older
    /// settings files, never written back.
    #[serde(skip_serializing)]
    pub legacy_chat_workspaces: AssistantCatalog,
    #[serde(skip_serializing)]
    pub legacy_drawing_workspaces: DrawingWorkspaceCatalog,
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
            /// The retired Agent and Code workspaces' defaults: accepted,
            /// never kept.
            #[serde(rename = "agent")]
            _retired_agent: serde::de::IgnoredAny,
            #[serde(rename = "code")]
            _retired_code: serde::de::IgnoredAny,
            hub: StardustHubDefaults,
            backup: StardustBackupSettings,
            quick_ask: StardustQuickAskSettings,
            #[serde(default, deserialize_with = "present_catalog")]
            chat_workspaces: Option<AssistantCatalog>,
            #[serde(default, deserialize_with = "present_catalog")]
            drawing_workspaces: Option<DrawingWorkspaceCatalog>,
        }
        fn present_catalog<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
            deserializer: D,
        ) -> std::result::Result<Option<T>, D::Error> {
            T::deserialize(deserializer).map(Some)
        }
        let wire = Wire::deserialize(deserializer)?;
        let legacy_chat_workspaces = wire.chat_workspaces.unwrap_or_else(|| {
            let mut catalog = AssistantCatalog::default();
            catalog.assistants[0].settings = ChatSettings {
                models: wire.chat.default_models.clone(),
                system_prompt: wire.chat.system_prompt.clone(),
                max_context_messages: wire.chat.max_context_messages,
                ..Default::default()
            };
            catalog
        });
        let legacy_drawing_workspaces = wire.drawing_workspaces.unwrap_or_else(|| {
            let mut catalog = DrawingWorkspaceCatalog::default();
            catalog.workspaces[0].default_model = wire.drawing.default_model.clone();
            catalog
        });
        Ok(Self {
            chat: wire.chat,
            translation: wire.translation,
            drawing: wire.drawing,
            hub: wire.hub,
            backup: wire.backup,
            quick_ask: wire.quick_ask,
            legacy_chat_workspaces,
            legacy_drawing_workspaces,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustQuickAskSettings {
    pub shortcut: String,
    pub assistant_id: String,
}

impl Default for StardustQuickAskSettings {
    fn default() -> Self {
        Self {
            shortcut: "Ctrl+Shift+Space".into(),
            assistant_id: String::new(),
        }
    }
}

impl StardustQuickAskSettings {
    /// Platform syntax and native conflicts are checked by the desktop shell;
    /// config loading must also work on platforms without shortcut support.
    pub fn validate(&self) -> Result<()> {
        if self.shortcut.is_empty()
            || self.shortcut != self.shortcut.trim()
            || self.shortcut.len() > 128
            || self.shortcut.chars().any(char::is_control)
        {
            return Err(AppError::Config(
                "快速提问快捷键须为 1～128 字节，且不能包含控制字符或首尾空白".into(),
            ));
        }
        // No catalog lookup here: settings may outlive a deleted assistant.
        // Topic creation validates the chosen assistant and its revision.
        if self.assistant_id.len() > 128
            || !self
                .assistant_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            return Err(AppError::Config(
                "快速提问助手标识只能包含字母、数字、下划线或连字符，最多 128 字节".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupSchedule {
    #[default]
    Off,
    Daily,
    Weekly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustBackupSettings {
    pub schedule: BackupSchedule,
    pub directory: String,
    pub keep: u16,
}

impl Default for StardustBackupSettings {
    fn default() -> Self {
        Self {
            schedule: BackupSchedule::Off,
            directory: String::new(),
            keep: 7,
        }
    }
}

impl StardustBackupSettings {
    pub fn validate(&self) -> Result<()> {
        if !(1..=100).contains(&self.keep) {
            return Err(AppError::Config("备份保留数量须在 1～100 之间".into()));
        }
        if self.directory.contains('\0')
            || (!self.directory.is_empty() && !std::path::Path::new(&self.directory).is_absolute())
        {
            return Err(AppError::Config("备份目录须为有效的绝对路径".into()));
        }
        if self.schedule != BackupSchedule::Off && self.directory.is_empty() {
            return Err(AppError::Config("请先选择定时备份目录".into()));
        }
        Ok(())
    }
}

/// How many Coding Hub runs work at once, and how long one turn may take.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustHubDefaults {
    pub max_parallel_runs: u8,
    pub turn_timeout_minutes: u32,
}
impl Default for StardustHubDefaults {
    fn default() -> Self {
        Self {
            max_parallel_runs: 2,
            turn_timeout_minutes: 60,
        }
    }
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
    pub fn legacy_chat_workspace_catalog(&self) -> AssistantCatalog {
        self.legacy_chat_workspaces.clone()
    }
    /// The drawing catalog to import into PostgreSQL when none is stored yet,
    /// seeded from `drawing.defaultModel` when the settings file has none.
    pub fn legacy_drawing_workspace_catalog(&self) -> DrawingWorkspaceCatalog {
        self.legacy_drawing_workspaces.clone()
    }
    pub fn topic_settings(&self, purpose: ChatPurpose) -> ChatSettings {
        match purpose {
            ChatPurpose::Chat => ChatSettings {
                models: self.chat.default_models.clone(),
                system_prompt: self.chat.system_prompt.clone(),
                max_context_messages: self.chat.max_context_messages,
                ..Default::default()
            },
            ChatPurpose::Translation => ChatSettings {
                models: self.translation.default_models.clone(),
                source_language: self.translation.source_language.clone(),
                target_language: self.translation.target_language.clone(),
                ..Default::default()
            },
        }
    }

    pub fn validate(&self) -> Result<()> {
        self.backup.validate()?;
        self.quick_ask.validate()?;
        validate_models(&self.chat.default_models)?;
        validate_models(&self.translation.default_models)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_ask_defaults_load_from_old_config_and_round_trip() {
        let mut config: StardustWorkbenchConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.quick_ask, StardustQuickAskSettings::default());
        config.quick_ask = StardustQuickAskSettings {
            shortcut: "Ctrl+Alt+Q".into(),
            assistant_id: "assistant-fixture_2".into(),
        };
        config.validate().unwrap();
        let encoded = serde_json::to_value(&config).unwrap();
        assert_eq!(encoded["quickAsk"]["shortcut"], "Ctrl+Alt+Q");
        assert_eq!(encoded["quickAsk"]["assistantId"], "assistant-fixture_2");
        let restored: StardustWorkbenchConfig = serde_json::from_value(encoded).unwrap();
        assert_eq!(restored.quick_ask, config.quick_ask);
        let partial: StardustWorkbenchConfig = serde_json::from_value(
            serde_json::json!({"quickAsk":{"assistantId":"missing-but-valid"}}),
        )
        .unwrap();
        partial.validate().unwrap();
        assert_eq!(partial.quick_ask.shortcut, "Ctrl+Shift+Space");
    }

    #[test]
    fn quick_ask_rejects_invalid_fields_without_normalizing_them() {
        for shortcut in [
            "".into(),
            " ".into(),
            " Ctrl+Q".into(),
            "Ctrl+Q ".into(),
            "Ctrl+\nQ".into(),
            "x".repeat(129),
        ] {
            let settings = StardustQuickAskSettings {
                shortcut: shortcut.clone(),
                ..Default::default()
            };
            assert!(
                settings.validate().is_err(),
                "accepted shortcut {shortcut:?}"
            );
            assert_eq!(settings.shortcut, shortcut);
        }
        for assistant_id in [
            " padded".into(),
            "padded ".into(),
            "bad\nid".into(),
            "../escape".into(),
            "助手".into(),
            "x".repeat(129),
        ] {
            let settings = StardustQuickAskSettings {
                assistant_id: assistant_id.clone(),
                ..Default::default()
            };
            assert!(
                settings.validate().is_err(),
                "accepted assistant {assistant_id:?}"
            );
            assert_eq!(settings.assistant_id, assistant_id);
        }
        let mut config = StardustWorkbenchConfig::default();
        config.quick_ask.shortcut.clear();
        assert!(config.validate().is_err());
        assert!(serde_json::from_value::<StardustQuickAskSettings>(
            serde_json::json!({"extra":true})
        )
        .is_err());
        assert!(serde_json::from_value::<StardustWorkbenchConfig>(
            serde_json::json!({"quickAsk":null})
        )
        .is_err());
    }

    #[test]
    fn backup_settings_load_disabled_and_round_trip() {
        let mut config: StardustWorkbenchConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.backup, StardustBackupSettings::default());
        config.backup = StardustBackupSettings {
            schedule: BackupSchedule::Weekly,
            directory: std::env::temp_dir().to_string_lossy().into_owned(),
            keep: 3,
        };
        config.validate().unwrap();
        let encoded = serde_json::to_value(&config).unwrap();
        assert_eq!(encoded["backup"]["schedule"], "weekly");
        let restored: StardustWorkbenchConfig = serde_json::from_value(encoded).unwrap();
        assert_eq!(restored.backup, config.backup);
    }

    #[test]
    fn backup_settings_reject_invalid_schedule_directory_and_retention() {
        let mut settings = StardustBackupSettings::default();
        settings.schedule = BackupSchedule::Daily;
        assert!(settings.validate().is_err());
        settings.directory = "relative-directory".into();
        assert!(settings.validate().is_err());
        settings.directory = std::env::temp_dir().to_string_lossy().into_owned();
        settings.validate().unwrap();
        for keep in [0, 101] {
            settings.keep = keep;
            assert!(settings.validate().is_err());
        }
        settings.keep = 1;
        settings.directory.push('\0');
        assert!(settings.validate().is_err());
        assert!(serde_json::from_value::<StardustBackupSettings>(
            serde_json::json!({"schedule":"hourly"})
        )
        .is_err());
        assert!(serde_json::from_value::<StardustBackupSettings>(
            serde_json::json!({"unknown":true})
        )
        .is_err());
    }

    #[test]
    fn legacy_defaults_and_new_topic_ownership_are_independent() {
        let mut config: StardustWorkbenchConfig = serde_json::from_str("{}").unwrap();
        config.validate().unwrap();
        assert!(config.topic_settings(ChatPurpose::Chat).models.is_empty());
        config.chat.system_prompt = "literal user prompt".into();
        config.chat.default_models.push(ChatModelRoute {
            provider: "owned".into(),
            model: "chat".into(),
            thinking_mode: None,
        });
        let chat = config.topic_settings(ChatPurpose::Chat);
        let translation = config.topic_settings(ChatPurpose::Translation);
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
        let restored: StardustWorkbenchConfig =
            serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
        assert_eq!(restored.drawing.default_model.unwrap().model, "image");
        assert_eq!(restored.chat.system_prompt, config.chat.system_prompt);
        // Settings files from before the Agent and Code retirements still
        // load, and neither section is written back.
        let retired: StardustWorkbenchConfig = serde_json::from_value(serde_json::json!({
            "agent": {"defaultModel": {"provider": "fixture", "model": "agent"}},
            "code": {"defaultPluginId": "pi", "defaultModel": {"provider": "fixture", "model": "code"}, "defaultReasoning": "high"}
        }))
        .unwrap();
        let written = serde_json::to_value(retired).unwrap();
        assert!(written.get("agent").is_none() && written.get("code").is_none());
        config.drawing.default_model.as_mut().unwrap().model = " invalid ".into();
        assert!(config.validate().is_err());
    }
}
