//! MCP server definitions and their live status, for the Workbench.
use crate::domain::stardust::mcp::McpServerDraft;
use crate::interface::command::AppCommand;
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_mcp_server_create")]
    Create { id: String, server: McpServerDraft },
    #[serde(rename = "stardust_mcp_server_save")]
    Save {
        id: String,
        expected_revision: u64,
        server: McpServerDraft,
    },
    #[serde(rename = "stardust_mcp_server_delete")]
    Delete { id: String, expected_revision: u64 },
    #[serde(rename = "stardust_mcp_server_refresh")]
    Refresh { id: String },
}

impl super::super::AppRuntime {
    pub(super) fn dispatch_mcp_read(&self, scope: &str) -> Option<Result<Value>> {
        (scope == "stardust_mcp_servers").then(|| {
            serde_json::to_value(self.stardust.mcp()?.servers()?).map_err(AppError::from)
        })
    }

    pub(super) async fn dispatch_mcp_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !action.starts_with("stardust_mcp_server_") {
            return None;
        }
        Some((|| {
            let request: Write = serde_json::from_value(command.payload.clone())
                .map_err(|error| AppError::Parse(format!("无效的 MCP 服务器参数：{error}")))?;
            let service = self.stardust.mcp()?;
            match request {
                Write::Create { id, server } => {
                    serde_json::to_value(service.create(&id, &server)?).map_err(AppError::from)
                }
                Write::Save {
                    id,
                    expected_revision,
                    server,
                } => serde_json::to_value(service.save(&id, expected_revision, &server)?)
                    .map_err(AppError::from),
                Write::Delete {
                    id,
                    expected_revision,
                } => {
                    service.delete(&id, expected_revision)?;
                    Ok(serde_json::json!({"success": true}))
                }
                Write::Refresh { id } => {
                    serde_json::to_value(service.refresh(&id)?).map_err(AppError::from)
                }
            }
        })())
    }
}
