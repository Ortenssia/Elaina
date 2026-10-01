//! Stardust-owned assistant CAS and durable Agent task commands.
use crate::interface::command::AppCommand;
use crate::interface::stardust_agent::{AgentAssistantDraft, AgentModelRoute, AgentStartRequest};
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "scope", deny_unknown_fields)]
enum Read {
    #[serde(rename = "stardust_agent_assistants")]
    Assistants,
    #[serde(rename = "stardust_agent_assistant")]
    Assistant { assistant_id: String },
    #[serde(rename = "stardust_agent_tools")]
    Tools,
    #[serde(rename = "stardust_agent_tasks")]
    Tasks,
    #[serde(rename = "stardust_agent_task")]
    Task { task_id: String },
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_agent_assistant_create")]
    Create { assistant: AgentAssistantDraft },
    #[serde(rename = "stardust_agent_assistant_save")]
    Save {
        assistant_id: String,
        expected_revision: u64,
        assistant: AgentAssistantDraft,
    },
    #[serde(rename = "stardust_agent_assistant_delete")]
    DeleteAssistant {
        assistant_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_agent_start")]
    Start {
        assistant_id: String,
        expected_revision: u64,
        prompt: String,
        route: AgentModelRoute,
        tools: Vec<String>,
        #[serde(default)]
        parent_id: Option<String>,
    },
    #[serde(rename = "stardust_agent_cancel")]
    Cancel { task_id: String },
    #[serde(rename = "stardust_agent_delete")]
    DeleteTask { task_id: String },
}
fn parse<T: serde::de::DeserializeOwned>(command: &AppCommand) -> Result<T> {
    serde_json::from_value(command.payload.clone())
        .map_err(|error| AppError::Parse(format!("无效的 Stardust Agent 参数：{error}")))
}
fn value(result: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(result).map_err(AppError::from)
}
impl super::super::AppRuntime {
    pub(super) fn dispatch_agent_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            scope,
            "stardust_agent_assistants"
                | "stardust_agent_assistant"
                | "stardust_agent_tools"
                | "stardust_agent_tasks"
                | "stardust_agent_task"
        ) {
            return None;
        }
        Some((|| {
            let payload: Read = parse(command)?;
            let service = self.stardust.agent()?;
            match payload {
                Read::Assistants => value(service.list_assistants()?),
                Read::Assistant { assistant_id } => value(service.read_assistant(&assistant_id)?),
                Read::Tools => value(service.tool_catalog()),
                Read::Tasks => value(service.list_tasks()?),
                Read::Task { task_id } => value(service.read_task(&task_id)?),
            }
        })())
    }
    pub(super) async fn dispatch_agent_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            action,
            "stardust_agent_assistant_create"
                | "stardust_agent_assistant_save"
                | "stardust_agent_assistant_delete"
                | "stardust_agent_start"
                | "stardust_agent_cancel"
                | "stardust_agent_delete"
        ) {
            return None;
        }
        Some(async {
            let payload: Write = parse(command)?;
            let service = self.stardust.agent()?;
            match payload {
                Write::Create { assistant } => value(service.create_assistant(&assistant)?),
                Write::Save { assistant_id, expected_revision, assistant } => value(service.save_assistant(&assistant_id, expected_revision, &assistant)?),
                Write::DeleteAssistant { assistant_id, expected_revision } => Ok(serde_json::json!({"success":true,"deleted":service.delete_assistant(&assistant_id, expected_revision)?})),
                Write::Start { assistant_id, expected_revision, prompt, route, tools, parent_id } => value(service.start(&AgentStartRequest { assistant_id, expected_revision, prompt, route, tools, parent_id }).await?),
                Write::Cancel { task_id } => value(service.cancel(&task_id)?),
                Write::DeleteTask { task_id } => Ok(serde_json::json!({"success":true,"deleted":service.delete_task(&task_id)?})),
            }
        }.await)
    }
}
