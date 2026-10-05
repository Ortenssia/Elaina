//! Scoped, revision-checked workspace preferences. Both catalogs are stored
//! in PostgreSQL: chat workspaces as assistants, drawing workspaces as drawing
//! presets. Neither write edits owned journals.
use crate::domain::stardust::workspaces::{ChatWorkspaceCatalog, DrawingWorkspaceCatalog};
use crate::interface::command::AppCommand;
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_chat_workspaces_save")]
    Chat {
        catalog: ChatWorkspaceCatalog,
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
    pub(crate) fn stardust_chat_catalog(&self) -> Result<ChatWorkspaceCatalog> {
        self.stardust
            .workbench_store()?
            .chat_catalog()?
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
            "stardust_chat_workspaces" => Some(
                self.stardust_chat_catalog()
                    .and_then(|catalog| serde_json::to_value(catalog).map_err(AppError::from)),
            ),
            "stardust_drawing_workspaces" => Some(
                self.stardust_drawing_catalog()
                    .and_then(|catalog| serde_json::to_value(catalog).map_err(AppError::from)),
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
            "stardust_chat_workspaces_save" | "stardust_drawing_workspaces_save"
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
                } => Ok(serde_json::to_value(
                    store.save_chat_catalog(catalog, expected_revision)?,
                )?),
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
