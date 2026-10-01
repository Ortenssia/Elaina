//! Owned drawing lifecycle; requests carry an explicit image model route.
use crate::interface::command::AppCommand;
use crate::interface::stardust_drawing::{DrawingOptions, DrawingRequest, DrawingRoute};
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::Value;
#[derive(Deserialize)]
#[serde(tag = "scope", deny_unknown_fields)]
enum Read {
    #[serde(rename = "stardust_drawing_jobs")]
    Jobs,
    #[serde(rename = "stardust_drawing_job")]
    Job { job_id: String },
    #[serde(rename = "stardust_drawing_image")]
    Image { job_id: String },
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_drawing_start")]
    Start {
        prompt: String,
        route: DrawingRoute,
        #[serde(default)]
        options: DrawingOptions,
    },
    #[serde(rename = "stardust_drawing_cancel")]
    Cancel { job_id: String },
    #[serde(rename = "stardust_drawing_delete")]
    Delete { job_id: String },
}
fn parse<T: serde::de::DeserializeOwned>(command: &AppCommand) -> Result<T> {
    serde_json::from_value(command.payload.clone())
        .map_err(|error| AppError::Parse(format!("无效的 Stardust 绘图参数：{error}")))
}
fn value(result: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(result).map_err(AppError::from)
}
impl super::super::AppRuntime {
    pub(super) fn dispatch_drawing_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            scope,
            "stardust_drawing_jobs" | "stardust_drawing_job" | "stardust_drawing_image"
        ) {
            return None;
        }
        Some((|| {
            let payload: Read = parse(command)?;
            let service = self.stardust.drawing()?;
            match payload {
                Read::Jobs => value(service.list_jobs()?),
                Read::Job { job_id } => value(service.read_job(&job_id)?),
                Read::Image { job_id } => value(service.read_image(&job_id)?),
            }
        })())
    }
    pub(super) async fn dispatch_drawing_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            action,
            "stardust_drawing_start" | "stardust_drawing_cancel" | "stardust_drawing_delete"
        ) {
            return None;
        }
        Some(
            async {
                let payload: Write = parse(command)?;
                let service = self.stardust.drawing()?;
                match payload {
                    Write::Start {
                        prompt,
                        route,
                        options,
                    } => value(
                        service
                            .start(&DrawingRequest {
                                prompt,
                                route,
                                options,
                            })
                            .await?,
                    ),
                    Write::Cancel { job_id } => value(service.cancel(&job_id)?),
                    Write::Delete { job_id } => {
                        Ok(serde_json::json!({"success":true,"deleted":service.delete(&job_id)?}))
                    }
                }
            }
            .await,
        )
    }
}
