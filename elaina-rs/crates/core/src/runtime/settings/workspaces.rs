//! Scoped, revision-checked workspace preferences. The chat catalog is stored
//! in PostgreSQL (Workbench assistants); the drawing catalog stays in runtime
//! configuration until it moves too. Neither write edits owned journals.
use crate::infra::loader::config::{
    catalog_stale, load_runtime_config, next_catalog_revision, runtime_config_write_lock,
    save_runtime_config_vfs, without_revision, ChatWorkspaceCatalog, DrawingWorkspaceCatalog,
    RuntimeConfig,
};
use crate::infra::loader::paths::get_config_dir;
use crate::infra::vfs::VfsMount;
use crate::interface::command::AppCommand;
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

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
fn merge_drawing(
    mut config: RuntimeConfig,
    mut catalog: DrawingWorkspaceCatalog,
    expected_revision: u64,
) -> Result<(RuntimeConfig, Value)> {
    let current = config.stardust.workbench.drawing_workspace_catalog();
    if current.revision != expected_revision || catalog.revision != expected_revision {
        return Err(catalog_stale());
    }
    catalog.validate()?;
    for workspace in &mut catalog.workspaces {
        if let Some(old) = current.workspaces.iter().find(|old| old.id == workspace.id) {
            if workspace.revision != old.revision {
                return Err(catalog_stale());
            }
            workspace.revision = if without_revision(workspace)? == without_revision(old)? {
                old.revision
            } else {
                next_catalog_revision(old.revision)?
            };
        } else if workspace.revision != 1 {
            return Err(AppError::Config("新工作区版本须为 1".into()));
        }
    }
    catalog.revision = next_catalog_revision(current.revision)?;
    let value = serde_json::to_value(&catalog)?;
    config.stardust.workbench.drawing_workspaces = catalog;
    config.stardust.workbench.validate()?;
    Ok((config, value))
}
async fn persist_drawing(
    config_dir: &Path,
    vfs: &VfsMount,
    catalog: DrawingWorkspaceCatalog,
    expected_revision: u64,
    publish: impl FnOnce(RuntimeConfig) + Send,
) -> Result<Value> {
    let _lock = runtime_config_write_lock().lock().await;
    let (config, response) =
        merge_drawing(load_runtime_config(config_dir)?, catalog, expected_revision)?;
    save_runtime_config_vfs(vfs, &config).await?;
    publish(config);
    Ok(response)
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
    pub(super) fn dispatch_workspace_read(&self, scope: &str) -> Option<Result<Value>> {
        match scope {
            "stardust_chat_workspaces" => Some(
                self.stardust_chat_catalog()
                    .and_then(|catalog| serde_json::to_value(catalog).map_err(AppError::from)),
            ),
            "stardust_drawing_workspaces" => Some(
                serde_json::to_value(
                    self.current_runtime_config()
                        .stardust
                        .workbench
                        .drawing_workspace_catalog(),
                )
                .map_err(AppError::from),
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
        Some(
            async {
                let request: Write = serde_json::from_value(command.payload.clone())
                    .map_err(|e| AppError::Parse(format!("无效的工作区设置：{e}")))?;
                match request {
                    Write::Chat {
                        catalog,
                        expected_revision,
                    } => {
                        let saved = self
                            .stardust
                            .workbench_store()?
                            .save_chat_catalog(catalog, expected_revision)?;
                        Ok(serde_json::to_value(saved)?)
                    }
                    Write::Drawing {
                        catalog,
                        expected_revision,
                    } => {
                        persist_drawing(
                            &get_config_dir(),
                            &self.vfs_mount,
                            catalog,
                            expected_revision,
                            |config| self.publish_runtime_config(config),
                        )
                        .await
                    }
                }
            }
            .await,
        )
    }
}

#[cfg(test)]
mod tests;
