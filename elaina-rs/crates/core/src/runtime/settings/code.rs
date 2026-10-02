//! Typed entry for Stardust's owned coding plugins, workspaces and sessions.
use crate::interface::{command::AppCommand, stardust_code::*};
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "scope", deny_unknown_fields)]
enum Read {
    #[serde(rename = "stardust_code_catalog")]
    Catalog,
    #[serde(rename = "stardust_code_plugins")]
    Plugins,
    #[serde(rename = "stardust_code_workspaces")]
    Workspaces,
    #[serde(rename = "stardust_code_sessions")]
    Sessions,
    #[serde(rename = "stardust_code_session")]
    Session { session_id: String },
    #[serde(rename = "stardust_code_history")]
    History {
        session_id: String,
        #[serde(default)]
        after_seq: u64,
        #[serde(default = "history_limit")]
        limit: usize,
    },
}
fn history_limit() -> usize {
    64
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_code_runtime_discover")]
    Discover { runtime: CodeRuntimeSelection },
    #[serde(rename = "stardust_code_install")]
    Install { request: CodeInstallRequest },
    #[serde(rename = "stardust_code_custom_register")]
    Register { request: CodeCustomRegisterRequest },
    #[serde(rename = "stardust_code_plugin_save")]
    Save { request: CodePluginSaveRequest },
    #[serde(rename = "stardust_code_plugin_probe")]
    Probe {
        plugin_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_code_plugin_remove")]
    Remove {
        plugin_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_code_workspace_prepare")]
    Prepare {
        request: CodeWorkspacePrepareRequest,
    },
    #[serde(rename = "stardust_code_start")]
    Start { request: CodeStartRequest },
    #[serde(rename = "stardust_code_send")]
    Send { request: CodeSendRequest },
    #[serde(rename = "stardust_code_permission_answer")]
    Answer { request: CodePermissionAnswer },
    #[serde(rename = "stardust_code_cancel")]
    Cancel {
        session_id: String,
        turn_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_code_close")]
    Close {
        session_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_code_resume")]
    Resume {
        session_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_code_session_delete")]
    Delete {
        session_id: String,
        expected_revision: u64,
    },
}
fn parse<T: serde::de::DeserializeOwned>(command: &AppCommand) -> Result<T> {
    serde_json::from_value(command.payload.clone())
        .map_err(|error| AppError::Parse(format!("无效的 Stardust 编程参数：{error}")))
}
fn value(result: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(result).map_err(AppError::from)
}

impl super::super::AppRuntime {
    pub(super) fn dispatch_code_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            scope,
            "stardust_code_catalog"
                | "stardust_code_plugins"
                | "stardust_code_workspaces"
                | "stardust_code_sessions"
                | "stardust_code_session"
                | "stardust_code_history"
        ) {
            return None;
        }
        Some((|| {
            let request: Read = parse(command)?;
            let service = self.stardust.code()?;
            match request {
                Read::Catalog => value(service.plugin_catalog()),
                Read::Plugins => value(service.list_plugins()?),
                Read::Workspaces => value(service.list_workspaces()?),
                Read::Sessions => value(service.list_sessions()?),
                Read::Session { session_id } => value(service.read_session(&session_id)?),
                Read::History {
                    session_id,
                    after_seq,
                    limit,
                } => value(service.read_history(&session_id, after_seq, limit)?),
            }
        })())
    }
    pub(super) async fn dispatch_code_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            action,
            "stardust_code_runtime_discover"
                | "stardust_code_install"
                | "stardust_code_custom_register"
                | "stardust_code_plugin_save"
                | "stardust_code_plugin_probe"
                | "stardust_code_plugin_remove"
                | "stardust_code_workspace_prepare"
                | "stardust_code_start"
                | "stardust_code_send"
                | "stardust_code_permission_answer"
                | "stardust_code_cancel"
                | "stardust_code_close"
                | "stardust_code_resume"
                | "stardust_code_session_delete"
        ) {
            return None;
        }
        Some(async {
            let request: Write = parse(command)?;
            let service = self.stardust.code()?;
            match request {
                Write::Discover { runtime } => value(service.discover_runtime(&runtime).await?),
                Write::Install { request } => value(service.install_plugin(&request).await?),
                Write::Register { request } => value(service.register_custom_plugin(&request).await?),
                Write::Save { request } => value(service.save_plugin(&request).await?),
                Write::Probe { plugin_id, expected_revision } => value(service.probe_plugin(&plugin_id, expected_revision).await?),
                Write::Remove { plugin_id, expected_revision } => Ok(json!({"success":true,"removed":service.remove_plugin(&plugin_id, expected_revision).await?})),
                Write::Prepare { request } => value(service.prepare_workspace(&request).await?),
                Write::Start { request } => value(service.start_session(&request).await?),
                Write::Send { request } => value(service.send_message(&request).await?),
                Write::Answer { request } => value(service.answer_permission(&request).await?),
                Write::Cancel { session_id, turn_id, expected_revision } => value(service.cancel_turn(&session_id, &turn_id, expected_revision).await?),
                Write::Close { session_id, expected_revision } => value(service.close_session(&session_id, expected_revision).await?),
                Write::Resume { session_id, expected_revision } => value(service.resume_session(&session_id, expected_revision).await?),
                Write::Delete { session_id, expected_revision } => Ok(json!({"success":true,"removed":service.delete_session(&session_id, expected_revision)?})),
            }
        }.await)
    }
}
