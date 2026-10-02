//! Named Stardust workspace preferences. Journals retain immutable ownership;
//! deleting a preference never deletes its historical threads or images.
use crate::domain::stardust::workbench::ChatThreadSettings;
use crate::interface::stardust_drawing::{DrawingOptions, DrawingRoute};
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const DEFAULT_WORKSPACE_ID: &str = "default";
pub fn default_workspace_id() -> String {
    DEFAULT_WORKSPACE_ID.into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatDisplayPreferences {
    pub render_mode: String,
    pub font_size: u32,
    pub font_family: String,
    pub line_height: f64,
    pub content_width: String,
    pub math_enabled: bool,
    pub code_highlight: bool,
    pub code_wrap: bool,
    pub code_line_numbers: bool,
}
impl Default for ChatDisplayPreferences {
    fn default() -> Self {
        Self {
            render_mode: "markdown".into(),
            font_size: 16,
            font_family: "system".into(),
            line_height: 1.7,
            content_width: "comfortable".into(),
            math_enabled: true,
            code_highlight: true,
            code_wrap: false,
            code_line_numbers: false,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatWorkspace {
    pub id: String,
    pub name: String,
    pub revision: u64,
    pub settings: ChatThreadSettings,
    #[serde(default)]
    pub display: ChatDisplayPreferences,
    #[serde(default)]
    pub output_directory: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingWorkspace {
    pub id: String,
    pub name: String,
    pub revision: u64,
    #[serde(default)]
    pub default_model: Option<DrawingRoute>,
    #[serde(default)]
    pub options: DrawingOptions,
    #[serde(default)]
    pub output_directory: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChatWorkspaceCatalog {
    pub revision: u64,
    pub selected_id: String,
    pub workspaces: Vec<ChatWorkspace>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingWorkspaceCatalog {
    pub revision: u64,
    pub selected_id: String,
    pub workspaces: Vec<DrawingWorkspace>,
}
impl Default for ChatWorkspaceCatalog {
    fn default() -> Self {
        Self {
            revision: 1,
            selected_id: default_workspace_id(),
            workspaces: vec![ChatWorkspace {
                id: default_workspace_id(),
                name: "默认聊天工作区".into(),
                revision: 1,
                settings: ChatThreadSettings::default(),
                display: ChatDisplayPreferences::default(),
                output_directory: None,
            }],
        }
    }
}
impl Default for DrawingWorkspaceCatalog {
    fn default() -> Self {
        Self {
            revision: 1,
            selected_id: default_workspace_id(),
            workspaces: vec![DrawingWorkspace {
                id: default_workspace_id(),
                name: "默认绘图工作区".into(),
                revision: 1,
                default_model: None,
                options: DrawingOptions::default(),
                output_directory: None,
            }],
        }
    }
}
pub fn validate_workspace_id(id: &str) -> Result<()> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(AppError::Config(
            "工作区标识须为 1～64 个字母、数字、下划线或连字符".into(),
        ));
    }
    Ok(())
}
fn validate_catalog<'a>(
    revision: u64,
    selected: &str,
    entries: impl Iterator<Item = (&'a str, &'a str, u64)>,
) -> Result<()> {
    if revision == 0 {
        return Err(AppError::Config("工作区版本无效".into()));
    }
    let mut ids = HashSet::new();
    for (id, name, revision) in entries {
        validate_workspace_id(id)?;
        if revision == 0
            || name.trim().is_empty()
            || name.chars().count() > 80
            || name.chars().any(char::is_control)
            || !ids.insert(id)
        {
            return Err(AppError::Config("工作区名称、版本或重复标识无效".into()));
        }
    }
    if ids.is_empty()
        || ids.len() > 32
        || !ids.contains(DEFAULT_WORKSPACE_ID)
        || !ids.contains(selected)
    {
        return Err(AppError::Config(
            "须保留默认工作区，并选择存在的工作区；最多 32 个工作区".into(),
        ));
    }
    Ok(())
}
fn validate_directory(directory: Option<&str>) -> Result<()> {
    if directory.is_some_and(|v| {
        v.trim().is_empty()
            || v.len() > 4096
            || v.chars().any(char::is_control)
            || !std::path::Path::new(v).is_absolute()
    }) {
        return Err(AppError::Config("输出目录须为有效的绝对路径".into()));
    }
    Ok(())
}
impl ChatWorkspaceCatalog {
    pub fn validate(&self) -> Result<()> {
        validate_catalog(
            self.revision,
            &self.selected_id,
            self.workspaces
                .iter()
                .map(|w| (w.id.as_str(), w.name.as_str(), w.revision)),
        )?;
        for workspace in &self.workspaces {
            validate_directory(workspace.output_directory.as_deref())?;
            super::workbench::validate_models(&workspace.settings.models)?;
            let settings = &workspace.settings;
            const LANGUAGES: &[&str] = &[
                "zh", "en", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar",
            ];
            if !(2..=200).contains(&settings.max_context_messages)
                || settings.system_prompt.len() > 24 * 1024
                || settings.system_prompt.contains('\0')
                || settings.source_language != "auto"
                    && !LANGUAGES.contains(&settings.source_language.as_str())
                || !LANGUAGES.contains(&settings.target_language.as_str())
            {
                return Err(AppError::Config("无效的聊天工作区模型或提示词设置".into()));
            }
            let display = &workspace.display;
            if !matches!(display.render_mode.as_str(), "markdown" | "plain")
                || !(12..=24).contains(&display.font_size)
                || !matches!(display.font_family.as_str(), "system" | "serif" | "mono")
                || !display.line_height.is_finite()
                || !(1.3..=2.2).contains(&display.line_height)
                || !matches!(
                    display.content_width.as_str(),
                    "comfortable" | "wide" | "full"
                )
            {
                return Err(AppError::Config("无效的聊天显示设置".into()));
            }
        }
        Ok(())
    }
    pub fn find(&self, id: &str) -> Result<&ChatWorkspace> {
        self.workspaces
            .iter()
            .find(|w| w.id == id)
            .ok_or_else(|| AppError::NotFound(format!("聊天工作区 '{id}' 不存在")))
    }
}
impl DrawingWorkspaceCatalog {
    pub fn validate(&self) -> Result<()> {
        validate_catalog(
            self.revision,
            &self.selected_id,
            self.workspaces
                .iter()
                .map(|w| (w.id.as_str(), w.name.as_str(), w.revision)),
        )?;
        for workspace in &self.workspaces {
            if let Some(route) = &workspace.default_model {
                super::workbench::validate_models(&[
                    crate::domain::stardust::workbench::ChatModelRoute {
                        provider: route.provider.clone(),
                        model: route.model.clone(),
                        thinking_mode: None,
                    },
                ])?;
            }
            if workspace.options.size.as_deref().is_some_and(|v| {
                !matches!(
                    v,
                    "auto" | "1024x1024" | "1024x1536" | "1536x1024" | "1024x1792" | "1792x1024"
                )
            }) || workspace.options.quality.as_deref().is_some_and(|v| {
                !matches!(v, "auto" | "low" | "medium" | "high" | "standard" | "hd")
            }) {
                return Err(AppError::Config("不支持的绘图尺寸或质量选项".into()));
            }
            validate_directory(workspace.output_directory.as_deref())?;
        }
        Ok(())
    }
    pub fn find(&self, id: &str) -> Result<&DrawingWorkspace> {
        self.workspaces
            .iter()
            .find(|w| w.id == id)
            .ok_or_else(|| AppError::NotFound(format!("绘图工作区 '{id}' 不存在")))
    }
}
