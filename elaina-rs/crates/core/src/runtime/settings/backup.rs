//! Workbench backup commands (Workbench roadmap 0.8). An archive goes to a
//! directory the user chose; writing it runs off the async path.
use crate::interface::command::AppCommand;
use crate::service::stardust::backup::create_backup;
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_backup_create")]
    Create { directory: String },
}

impl super::super::AppRuntime {
    pub(super) async fn dispatch_backup_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !action.starts_with("stardust_backup_") {
            return None;
        }
        Some(
            async {
                let request: Write = serde_json::from_value(command.payload.clone())
                    .map_err(|error| AppError::Parse(format!("无效的备份参数：{error}")))?;
                let repository = self.stardust.workbench_store()?;
                match request {
                    Write::Create { directory } => {
                        let report = tokio::task::spawn_blocking(move || {
                            create_backup(&repository, &directory)
                        })
                        .await
                        .map_err(|error| AppError::Other(format!("备份任务中断：{error}")))??;
                        Ok(serde_json::to_value(report)?)
                    }
                }
            }
            .await,
        )
    }
}
