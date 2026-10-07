//! Named Stardust workspace preferences: the chat catalog (stored as
//! assistants) and the drawing catalog (stored as drawing presets), with their
//! validation and save rules. Journals retain immutable ownership; deleting a
//! preference never deletes its historical topics or images.
use crate::domain::stardust::workbench::{ChatModelRoute, ChatSettings};
use crate::interface::stardust_drawing::{DrawingOptions, DrawingRoute};
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// A starting point for a new assistant that the assistant settings offer:
/// its name, system prompt and tools. Models and display come from the
/// assistant it is created beside.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub system_prompt: &'static str,
    pub tools: Vec<String>,
    pub max_tool_calls: u32,
}

pub const DEFAULT_CATALOG_ID: &str = "default";
pub fn default_catalog_id() -> String {
    DEFAULT_CATALOG_ID.into()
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
pub struct Assistant {
    pub id: String,
    pub name: String,
    pub revision: u64,
    pub settings: ChatSettings,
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
pub struct AssistantCatalog {
    pub revision: u64,
    pub selected_id: String,
    /// `workspaces` is the name in the legacy configuration import input.
    #[serde(alias = "workspaces")]
    pub assistants: Vec<Assistant>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingWorkspaceCatalog {
    pub revision: u64,
    pub selected_id: String,
    pub workspaces: Vec<DrawingWorkspace>,
}
impl Default for AssistantCatalog {
    fn default() -> Self {
        Self {
            revision: 1,
            selected_id: default_catalog_id(),
            assistants: vec![Assistant {
                id: default_catalog_id(),
                name: "默认助手".into(),
                revision: 1,
                settings: ChatSettings::default(),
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
            selected_id: default_catalog_id(),
            workspaces: vec![DrawingWorkspace {
                id: default_catalog_id(),
                name: "默认绘图工作区".into(),
                revision: 1,
                default_model: None,
                options: DrawingOptions::default(),
                output_directory: None,
            }],
        }
    }
}
pub fn validate_catalog_id(id: &str) -> Result<()> {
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
        validate_catalog_id(id)?;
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
        || !ids.contains(DEFAULT_CATALOG_ID)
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
impl AssistantCatalog {
    pub fn validate(&self) -> Result<()> {
        validate_catalog(
            self.revision,
            &self.selected_id,
            self.assistants
                .iter()
                .map(|w| (w.id.as_str(), w.name.as_str(), w.revision)),
        )?;
        for workspace in &self.assistants {
            validate_directory(workspace.output_directory.as_deref())?;
            validate_models(&workspace.settings.models)?;
            workspace.settings.validate_tools()?;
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
    pub fn find(&self, id: &str) -> Result<&Assistant> {
        self.assistants
            .iter()
            .find(|w| w.id == id)
            .ok_or_else(|| AppError::NotFound(format!("聊天工作区 '{id}' 不存在")))
    }
}
/// Workbench model routes: at most four, well-formed and distinct.
pub fn validate_models(models: &[ChatModelRoute]) -> Result<()> {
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
/// Rejection for a catalog save made against an older revision.
pub fn catalog_stale() -> AppError {
    AppError::Config("工作区设置已被其他操作修改，请重新加载后再保存。".into())
}
pub fn next_catalog_revision(revision: u64) -> Result<u64> {
    revision
        .checked_add(1)
        .ok_or_else(|| AppError::Config("工作区版本已达到上限".into()))
}
/// A workspace record without its revision, for change detection.
pub fn without_revision<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    let mut value = serde_json::to_value(value)?;
    value
        .as_object_mut()
        .ok_or_else(|| AppError::Config("无效的工作区记录".into()))?
        .remove("revision");
    Ok(value)
}
/// Per-workspace revisions of a save: an unchanged workspace keeps its
/// revision, an edited one gets the next, a new one must arrive as 1, and a
/// workspace saved against an older revision is stale.
fn rebase_revisions<W: Serialize>(
    current: &[W],
    incoming: &mut [W],
    identity: impl Fn(&W) -> (&str, u64),
    set_revision: impl Fn(&mut W, u64),
) -> Result<()> {
    for workspace in incoming.iter_mut() {
        let (id, revision) = identity(workspace);
        let id = id.to_owned();
        if let Some(old) = current.iter().find(|old| identity(old).0 == id) {
            let old_revision = identity(old).1;
            if revision != old_revision {
                return Err(catalog_stale());
            }
            let next = if without_revision(workspace)? == without_revision(old)? {
                old_revision
            } else {
                next_catalog_revision(old_revision)?
            };
            set_revision(workspace, next);
        } else if revision != 1 {
            return Err(AppError::Config("新工作区版本须为 1".into()));
        }
    }
    Ok(())
}
impl AssistantCatalog {
    /// Applies a client save to this (current) catalog: catalog CAS plus
    /// per-workspace revisions (`rebase_revisions`).
    pub fn apply_save(
        &self,
        mut incoming: AssistantCatalog,
        expected_revision: u64,
    ) -> Result<AssistantCatalog> {
        if self.revision != expected_revision || incoming.revision != expected_revision {
            return Err(catalog_stale());
        }
        incoming.validate()?;
        rebase_revisions(
            &self.assistants,
            &mut incoming.assistants,
            |w| (w.id.as_str(), w.revision),
            |w, revision| w.revision = revision,
        )?;
        incoming.revision = next_catalog_revision(self.revision)?;
        Ok(incoming)
    }
}
impl DrawingWorkspaceCatalog {
    /// Applies a client save to this (current) catalog, as for chat.
    pub fn apply_save(
        &self,
        mut incoming: DrawingWorkspaceCatalog,
        expected_revision: u64,
    ) -> Result<DrawingWorkspaceCatalog> {
        if self.revision != expected_revision || incoming.revision != expected_revision {
            return Err(catalog_stale());
        }
        incoming.validate()?;
        rebase_revisions(
            &self.workspaces,
            &mut incoming.workspaces,
            |w| (w.id.as_str(), w.revision),
            |w, revision| w.revision = revision,
        )?;
        incoming.revision = next_catalog_revision(self.revision)?;
        Ok(incoming)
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
                validate_models(&[
                    ChatModelRoute {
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
