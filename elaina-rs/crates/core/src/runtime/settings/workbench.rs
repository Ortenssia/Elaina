//! Owned workbench commands; no Lumos/character history projection.
use super::super::helpers::payload_str;
use crate::domain::stardust::workbench::{
    ChatModelRoute, ChatPurpose, ChatSendRequest, ChatSettings, CollectionRef, ResourceRef,
    TranslationLanguages,
};
use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::security::SecurityDecision;
use crate::service::stardust::tools::ChatToolDecision;
use crate::{AppError, Result};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreatePayload {
    #[serde(rename = "action")]
    _action: String,
    purpose: ChatPurpose,
    title: String,
    settings: Option<ChatSettings>,
    #[serde(default)]
    assistant_id: Option<String>,
    #[serde(default)]
    assistant_revision: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PinPayload {
    #[serde(rename = "action")]
    _action: String,
    topic_id: String,
    pinned: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReorderPayload {
    #[serde(rename = "action")]
    _action: String,
    assistant_id: String,
    purpose: ChatPurpose,
    topic_ids: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftPayload {
    #[serde(rename = "action")]
    _action: String,
    topic_id: String,
    draft: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendPayload {
    #[serde(rename = "action")]
    _action: String,
    topic_id: String,
    input: String,
    models: Vec<ChatModelRoute>,
    #[serde(default)]
    parent_response_id: Option<String>,
    #[serde(default)]
    edit_exchange_id: Option<String>,
    #[serde(default)]
    attachment_refs: Vec<ResourceRef>,
    #[serde(default)]
    note_refs: Vec<ResourceRef>,
    #[serde(default)]
    knowledge_base_refs: Vec<CollectionRef>,
    #[serde(default)]
    languages: Option<TranslationLanguages>,
    #[serde(default)]
    tools: Option<Vec<String>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegeneratePayload {
    #[serde(rename = "action")]
    _action: String,
    topic_id: String,
    exchange_id: String,
    route: ChatModelRoute,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BranchPayload {
    #[serde(rename = "action")]
    _action: String,
    topic_id: String,
    exchange_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteMessagePayload {
    #[serde(rename = "action")]
    _action: String,
    topic_id: String,
    message_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolDecisionPayload {
    #[serde(rename = "action")]
    _action: String,
    topic_id: String,
    response_id: String,
    tool_id: String,
    decision: ChatToolDecision,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolRevokePayload {
    #[serde(rename = "action")]
    _action: String,
    assistant_id: String,
    tool: String,
}

fn parse_payload<T: serde::de::DeserializeOwned>(command: &AppCommand) -> Result<T> {
    serde_json::from_value(command.payload.clone())
        .map_err(|error| AppError::Parse(format!("无效的 Stardust 聊天参数：{error}")))
}

impl super::super::AppRuntime {
    pub(super) fn dispatch_workbench_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "stardust_chat_topics" => Some((|| {
                let purpose = command
                    .payload
                    .get("purpose")
                    .map(|value| serde_json::from_value::<ChatPurpose>(value.clone()))
                    .transpose()
                    .map_err(|error| AppError::Parse(format!("无效的聊天类型：{error}")))?;
                let mut topics = self.stardust.workbench_chat()?.list_topics()?;
                if let Some(purpose) = purpose {
                    topics.retain(|topic| topic.purpose == purpose);
                }
                serde_json::to_value(topics).map_err(AppError::from)
            })()),
            "stardust_chat_search" => Some((|| {
                let hits = self
                    .stardust
                    .workbench_chat()?
                    .search(payload_str(command, "query")?)?;
                serde_json::to_value(hits).map_err(AppError::from)
            })()),
            "stardust_chat_topic" => Some((|| {
                let topic = self
                    .stardust
                    .workbench_chat()?
                    .read_topic(payload_str(command, "topic_id")?)?;
                serde_json::to_value(topic).map_err(AppError::from)
            })()),
            "stardust_chat_tool_catalog" => Some(
                self.stardust_chat_tool_catalog()
                    .and_then(|catalog| serde_json::to_value(catalog).map_err(AppError::from)),
            ),
            "stardust_assistant_tool_grants" => Some((|| {
                serde_json::to_value(
                    self.stardust_assistant_tool_grants(payload_str(command, "assistant_id")?)?,
                )
                .map_err(AppError::from)
            })()),
            _ => None,
        }
    }

    pub(super) async fn dispatch_workbench_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        if !matches!(
            action,
            "stardust_chat_create"
                | "stardust_chat_rename"
                | "stardust_chat_delete"
                | "stardust_chat_send"
                | "stardust_chat_select_response"
                | "stardust_chat_cancel"
                | "stardust_chat_pin"
                | "stardust_chat_reorder"
                | "stardust_chat_open"
                | "stardust_chat_draft"
                | "stardust_chat_regenerate"
                | "stardust_chat_select_branch"
                | "stardust_chat_delete_message"
                | "stardust_chat_tool_decision"
                | "stardust_assistant_tool_revoke"
        ) {
            return None;
        }
        Some(
            async {
                let service = self.stardust.workbench_chat()?;
                match action {
                    "stardust_chat_create" => {
                        let payload: CreatePayload = parse_payload(command)?;
                        let config = self.current_runtime_config();
                        let catalog = self.stardust_assistant_catalog()?;
                        let fallback_id = if payload.purpose == ChatPurpose::Translation {
                            crate::domain::stardust::workspaces::DEFAULT_CATALOG_ID
                        } else {
                            catalog.selected_id.as_str()
                        };
                        let assistant_id = payload.assistant_id.as_deref().unwrap_or(fallback_id);
                        let assistant = catalog.find(assistant_id)?;
                        if payload
                            .assistant_revision
                            .is_some_and(|revision| revision != assistant.revision)
                        {
                            return Err(AppError::Config(
                                "助手设置已更新，请重新加载后再创建。".into(),
                            ));
                        }
                        let settings = payload.settings.unwrap_or_else(|| {
                            if payload.purpose == ChatPurpose::Chat
                                && payload.assistant_id.is_some()
                            {
                                assistant.settings.clone()
                            } else {
                                config.stardust.workbench.topic_settings(payload.purpose)
                            }
                        });
                        serde_json::to_value(service.create_topic_for_assistant(
                            payload.purpose,
                            &payload.title,
                            settings,
                            assistant_id,
                        )?)
                        .map_err(AppError::from)
                    }
                    "stardust_chat_rename" => serde_json::to_value(service.rename_topic(
                        payload_str(command, "topic_id")?,
                        payload_str(command, "title")?,
                    )?)
                    .map_err(AppError::from),
                    "stardust_chat_delete" => {
                        let deleted = service.delete_topic(payload_str(command, "topic_id")?)?;
                        Ok(serde_json::json!({"success":true,"deleted":deleted}))
                    }
                    "stardust_chat_send" => {
                        let payload: SendPayload = parse_payload(command)?;
                        let request = ChatSendRequest {
                            input: payload.input,
                            models: payload.models,
                            parent_response_id: payload.parent_response_id,
                            edit_exchange_id: payload.edit_exchange_id,
                            attachment_refs: payload.attachment_refs,
                            note_refs: payload.note_refs,
                            knowledge_base_refs: payload.knowledge_base_refs,
                            languages: payload.languages,
                            tools: payload.tools,
                        };
                        serde_json::to_value(
                            service
                                .send(&payload.topic_id, &request, &command.id)
                                .await?,
                        )
                        .map_err(AppError::from)
                    }
                    "stardust_chat_select_response" => {
                        serde_json::to_value(service.select_response(
                            payload_str(command, "topic_id")?,
                            payload_str(command, "exchange_id")?,
                            payload_str(command, "response_id")?,
                        )?)
                        .map_err(AppError::from)
                    }
                    "stardust_chat_cancel" => {
                        let response_id = command
                            .payload
                            .get("response_id")
                            .map(|value| {
                                value
                                    .as_str()
                                    .ok_or_else(|| AppError::Parse("response_id 须为字符串".into()))
                            })
                            .transpose()?;
                        serde_json::to_value(service.cancel(
                            payload_str(command, "topic_id")?,
                            payload_str(command, "exchange_id")?,
                            response_id,
                        )?)
                        .map_err(AppError::from)
                    }
                    "stardust_chat_pin" => {
                        let payload: PinPayload = parse_payload(command)?;
                        serde_json::to_value(service.set_topic_pinned(&payload.topic_id, payload.pinned)?)
                            .map_err(AppError::from)
                    }
                    "stardust_chat_reorder" => {
                        let payload: ReorderPayload = parse_payload(command)?;
                        serde_json::to_value(service.reorder_pinned_topics(
                            &payload.assistant_id,
                            payload.purpose,
                            &payload.topic_ids,
                        )?)
                        .map_err(AppError::from)
                    }
                    "stardust_chat_open" => {
                        service.open_topic(payload_str(command, "topic_id")?)?;
                        Ok(serde_json::json!({"success":true}))
                    }
                    "stardust_chat_draft" => {
                        let payload: DraftPayload = parse_payload(command)?;
                        service.save_draft(&payload.topic_id, &payload.draft)?;
                        Ok(serde_json::json!({"success":true}))
                    }
                    "stardust_chat_regenerate" => {
                        let payload: RegeneratePayload = parse_payload(command)?;
                        serde_json::to_value(
                            service
                                .regenerate(
                                    &payload.topic_id,
                                    &payload.exchange_id,
                                    &payload.route,
                                    &command.id,
                                )
                                .await?,
                        )
                        .map_err(AppError::from)
                    }
                    "stardust_chat_select_branch" => {
                        let payload: BranchPayload = parse_payload(command)?;
                        serde_json::to_value(
                            service.select_branch(&payload.topic_id, &payload.exchange_id)?,
                        )
                        .map_err(AppError::from)
                    }
                    "stardust_chat_delete_message" => {
                        let payload: DeleteMessagePayload = parse_payload(command)?;
                        serde_json::to_value(
                            service.delete_message(&payload.topic_id, &payload.message_id)?,
                        )
                        .map_err(AppError::from)
                    }
                    "stardust_chat_tool_decision" => {
                        let payload: ToolDecisionPayload = parse_payload(command)?;
                        let decided = service.decide_tool_call(
                            &payload.topic_id,
                            &payload.response_id,
                            &payload.tool_id,
                            payload.decision,
                        )?;
                        let choice = serde_json::to_value(payload.decision)?;
                        let audit = SecurityDecision {
                            command_id: command.id.clone(),
                            source: command.source.clone(),
                            target: decided.tool,
                            kind: CommandKind::Custom("agent_tool_call".into()),
                            protected: true,
                            allowed: payload.decision != ChatToolDecision::Deny,
                            reason: format!(
                                "The user chose '{}' for tool call {} of agent.workbench.{}",
                                choice.as_str().unwrap_or_default(),
                                payload.tool_id,
                                decided.assistant_id
                            ),
                            allowed_sources: vec![format!(
                                "user:{}",
                                choice.as_str().unwrap_or_default()
                            )],
                        };
                        if let Err(error) = self.repo.append_security_audit(
                            &audit,
                            Some(&payload.response_id),
                            Some(&command.id),
                        ) {
                            tracing::warn!("Failed to audit a tool decision: {error}");
                        }
                        Ok(serde_json::json!({"success":true}))
                    }
                    "stardust_assistant_tool_revoke" => {
                        let payload: ToolRevokePayload = parse_payload(command)?;
                        self.revoke_stardust_assistant_tool(&payload.assistant_id, &payload.tool)?;
                        serde_json::to_value(
                            self.stardust_assistant_tool_grants(&payload.assistant_id)?,
                        )
                        .map_err(AppError::from)
                    }
                    _ => unreachable!(),
                }
            }
            .await,
        )
    }
}
