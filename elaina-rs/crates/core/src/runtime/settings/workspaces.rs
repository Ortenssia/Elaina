//! Scoped, revision-checked workspace preferences. Settings publication touches
//! only the requested Stardust owner catalog and never edits its journals.
use crate::infra::loader::config::{
    load_runtime_config, runtime_config_write_lock, save_runtime_config_vfs, ChatWorkspaceCatalog,
    DrawingWorkspaceCatalog, RuntimeConfig,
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
fn stale() -> AppError {
    AppError::Config("工作区设置已被其他操作修改，请重新加载后再保存。".into())
}
fn next_revision(revision: u64) -> Result<u64> {
    revision
        .checked_add(1)
        .ok_or_else(|| AppError::Config("工作区版本已达到上限".into()))
}
fn without_revision<T: serde::Serialize>(value: &T) -> Result<Value> {
    let mut value = serde_json::to_value(value)?;
    value
        .as_object_mut()
        .ok_or_else(|| AppError::Config("无效的工作区记录".into()))?
        .remove("revision");
    Ok(value)
}
fn merge(mut config: RuntimeConfig, request: Write) -> Result<(RuntimeConfig, Value)> {
    let response = match request {
        Write::Chat {
            mut catalog,
            expected_revision,
        } => {
            let current = config.stardust.workbench.chat_workspace_catalog();
            if current.revision != expected_revision || catalog.revision != expected_revision {
                return Err(stale());
            }
            catalog.validate()?;
            for workspace in &mut catalog.workspaces {
                if let Some(old) = current.workspaces.iter().find(|old| old.id == workspace.id) {
                    if workspace.revision != old.revision {
                        return Err(stale());
                    }
                    workspace.revision = if without_revision(workspace)? == without_revision(old)? {
                        old.revision
                    } else {
                        next_revision(old.revision)?
                    };
                } else if workspace.revision != 1 {
                    return Err(AppError::Config("新工作区版本须为 1".into()));
                }
            }
            catalog.revision = next_revision(current.revision)?;
            let value = serde_json::to_value(&catalog)?;
            config.stardust.workbench.chat_workspaces = catalog;
            value
        }
        Write::Drawing {
            mut catalog,
            expected_revision,
        } => {
            let current = config.stardust.workbench.drawing_workspace_catalog();
            if current.revision != expected_revision || catalog.revision != expected_revision {
                return Err(stale());
            }
            catalog.validate()?;
            for workspace in &mut catalog.workspaces {
                if let Some(old) = current.workspaces.iter().find(|old| old.id == workspace.id) {
                    if workspace.revision != old.revision {
                        return Err(stale());
                    }
                    workspace.revision = if without_revision(workspace)? == without_revision(old)? {
                        old.revision
                    } else {
                        next_revision(old.revision)?
                    };
                } else if workspace.revision != 1 {
                    return Err(AppError::Config("新工作区版本须为 1".into()));
                }
            }
            catalog.revision = next_revision(current.revision)?;
            let value = serde_json::to_value(&catalog)?;
            config.stardust.workbench.drawing_workspaces = catalog;
            value
        }
    };
    config.stardust.workbench.validate()?;
    Ok((config, response))
}
async fn persist(
    config_dir: &Path,
    vfs: &VfsMount,
    request: Write,
    publish: impl FnOnce(RuntimeConfig) + Send,
) -> Result<Value> {
    let _lock = runtime_config_write_lock().lock().await;
    let (config, response) = merge(load_runtime_config(config_dir)?, request)?;
    save_runtime_config_vfs(vfs, &config).await?;
    publish(config);
    Ok(response)
}
impl super::super::AppRuntime {
    pub(super) fn dispatch_workspace_read(&self, scope: &str) -> Option<Result<Value>> {
        let config = self.current_runtime_config();
        match scope {
            "stardust_chat_workspaces" => Some(
                serde_json::to_value(config.stardust.workbench.chat_workspace_catalog())
                    .map_err(AppError::from),
            ),
            "stardust_drawing_workspaces" => Some(
                serde_json::to_value(config.stardust.workbench.drawing_workspace_catalog())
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
                let request = serde_json::from_value(command.payload.clone())
                    .map_err(|e| AppError::Parse(format!("无效的工作区设置：{e}")))?;
                persist(&get_config_dir(), &self.vfs_mount, request, |config| {
                    self.publish_runtime_config(config)
                })
                .await
            }
            .await,
        )
    }
}

#[cfg(test)]
mod tests;
