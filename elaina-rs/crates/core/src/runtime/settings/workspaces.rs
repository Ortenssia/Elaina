//! Scoped, revision-checked workspace preferences. Both catalogs are stored
//! in PostgreSQL: chat workspaces as assistants, drawing workspaces as drawing
//! presets. Neither write edits owned journals.
use crate::domain::stardust::workspaces::{AssistantCatalog, DrawingWorkspaceCatalog};
use crate::interface::command::AppCommand;
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_assistants_save")]
    Chat {
        catalog: AssistantCatalog,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_drawing_workspaces_save")]
    Drawing {
        catalog: DrawingWorkspaceCatalog,
        expected_revision: u64,
    },
}
impl super::super::AppRuntime {
    /// The stored chat workspace catalog. Attaching the workbench store imports
    /// it, so it exists whenever the store is available.
    pub(crate) fn stardust_assistant_catalog(&self) -> Result<AssistantCatalog> {
        self.stardust
            .workbench_store()?
            .assistant_catalog()?
            .ok_or_else(|| AppError::Other("聊天工作区尚未导入".into()))
    }
    /// The stored drawing workspace catalog, imported like the chat catalog.
    pub(crate) fn stardust_drawing_catalog(&self) -> Result<DrawingWorkspaceCatalog> {
        self.stardust
            .workbench_store()?
            .drawing_catalog()?
            .ok_or_else(|| AppError::Other("绘图工作区尚未导入".into()))
    }
    pub(super) fn dispatch_workspace_read(&self, scope: &str) -> Option<Result<Value>> {
        match scope {
            "stardust_assistants" => Some(
                self.stardust_assistant_catalog()
                    .and_then(|catalog| serde_json::to_value(catalog).map_err(AppError::from)),
            ),
            "stardust_drawing_workspaces" => Some(
                self.stardust_drawing_catalog()
                    .and_then(|catalog| serde_json::to_value(catalog).map_err(AppError::from)),
            ),
            "stardust_assistant_presets" => Some(
                self.stardust_assistant_presets()
                    .and_then(|presets| serde_json::to_value(presets).map_err(AppError::from)),
            ),
            _ => None,
        }
    }
    pub(super) async fn dispatch_workspace_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            action,
            "stardust_assistants_save" | "stardust_drawing_workspaces_save"
        ) {
            return None;
        }
        Some((|| {
            let request: Write = serde_json::from_value(command.payload.clone())
                .map_err(|e| AppError::Parse(format!("无效的工作区设置：{e}")))?;
            let store = self.stardust.workbench_store()?;
            match request {
                Write::Chat {
                    catalog,
                    expected_revision,
                } => {
                    let config = self.current_runtime_config();
                    // A newly chosen tool must be installed; one chosen earlier
                    // may stay after its plugin is removed, so other edits save.
                    let stored = self.stardust_assistant_catalog()?;
                    let available: std::collections::HashSet<String> = self
                        .stardust_chat_tool_catalog()?
                        .into_iter()
                        .map(|tool| tool.id)
                        .collect();
                    for assistant in &catalog.assistants {
                        let before = stored
                            .assistants
                            .iter()
                            .find(|old| old.id == assistant.id)
                            .map(|old| old.settings.tools.as_slice())
                            .unwrap_or_default();
                        if let Some(tool) = assistant
                            .settings
                            .tools
                            .iter()
                            .find(|tool| !before.contains(tool) && !available.contains(*tool))
                        {
                            return Err(AppError::Config(format!(
                                "助手「{}」：工具 {tool} 不可用",
                                assistant.name
                            )));
                        }
                        crate::service::stardust::tools::validate_chat_tools(
                            &assistant.settings,
                            &config,
                            false,
                        )
                        .map_err(|error| {
                            AppError::Config(format!("助手「{}」：{error}", assistant.name))
                        })?;
                    }
                    Ok(serde_json::to_value(
                        store.save_assistant_catalog(catalog, expected_revision)?,
                    )?)
                }
                Write::Drawing {
                    catalog,
                    expected_revision,
                } => Ok(serde_json::to_value(
                    store.save_drawing_catalog(catalog, expected_revision)?,
                )?),
            }
        })())
    }
}

#[cfg(test)]
mod tests;
