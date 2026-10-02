//! Owned workbench commands; no Lumos/character history projection.
use super::super::helpers::payload_str;
use crate::domain::stardust::workbench::{
    ChatModelRoute, ChatPurpose, ChatSendRequest, ChatThreadSettings, CollectionRef, ResourceRef,
    TranslationLanguages,
};
use crate::interface::command::AppCommand;
use crate::{AppError, Result};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreatePayload {
    #[serde(rename = "action")]
    _action: String,
    purpose: ChatPurpose,
    title: String,
    settings: Option<ChatThreadSettings>,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    workspace_revision: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendPayload {
    #[serde(rename = "action")]
    _action: String,
    thread_id: String,
    input: String,
    models: Vec<ChatModelRoute>,
    #[serde(default)]
    parent_response_id: Option<String>,
    #[serde(default)]
    attachment_refs: Vec<ResourceRef>,
    #[serde(default)]
    note_refs: Vec<ResourceRef>,
    #[serde(default)]
    knowledge_base_refs: Vec<CollectionRef>,
    #[serde(default)]
    languages: Option<TranslationLanguages>,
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
            "stardust_chat_threads" => Some((|| {
                let purpose = command
                    .payload
                    .get("purpose")
                    .map(|value| serde_json::from_value::<ChatPurpose>(value.clone()))
                    .transpose()
                    .map_err(|error| AppError::Parse(format!("无效的聊天类型：{error}")))?;
                let mut threads = self.stardust.workbench_chat()?.list_threads()?;
                if let Some(purpose) = purpose {
                    threads.retain(|thread| thread.purpose == purpose);
                }
                serde_json::to_value(threads).map_err(AppError::from)
            })()),
            "stardust_chat_thread" => Some((|| {
                let thread = self
                    .stardust
                    .workbench_chat()?
                    .read_thread(payload_str(command, "thread_id")?)?;
                serde_json::to_value(thread).map_err(AppError::from)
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
                        let catalog = config.stardust.workbench.chat_workspace_catalog();
                        catalog.validate()?;
                        let fallback_id = if payload.purpose == ChatPurpose::Translation {
                            crate::infra::loader::config::DEFAULT_WORKSPACE_ID
                        } else {
                            catalog.selected_id.as_str()
                        };
                        let workspace_id = payload.workspace_id.as_deref().unwrap_or(fallback_id);
                        let workspace = catalog.find(workspace_id)?;
                        if payload
                            .workspace_revision
                            .is_some_and(|revision| revision != workspace.revision)
                        {
                            return Err(AppError::Config(
                                "聊天工作区设置已更新，请重新加载后再创建。".into(),
                            ));
                        }
                        let settings = payload.settings.unwrap_or_else(|| {
                            if payload.purpose == ChatPurpose::Chat
                                && payload.workspace_id.is_some()
                            {
                                workspace.settings.clone()
                            } else {
                                config.stardust.workbench.thread_settings(payload.purpose)
                            }
                        });
                        serde_json::to_value(service.create_thread_in_workspace(
                            payload.purpose,
                            &payload.title,
                            settings,
                            workspace_id,
                        )?)
                        .map_err(AppError::from)
                    }
                    "stardust_chat_rename" => serde_json::to_value(service.rename_thread(
                        payload_str(command, "thread_id")?,
                        payload_str(command, "title")?,
                    )?)
                    .map_err(AppError::from),
                    "stardust_chat_delete" => {
                        let deleted = service.delete_thread(payload_str(command, "thread_id")?)?;
                        Ok(serde_json::json!({"success":true,"deleted":deleted}))
                    }
                    "stardust_chat_send" => {
                        let payload: SendPayload = parse_payload(command)?;
                        let request = ChatSendRequest {
                            input: payload.input,
                            models: payload.models,
                            parent_response_id: payload.parent_response_id,
                            attachment_refs: payload.attachment_refs,
                            note_refs: payload.note_refs,
                            knowledge_base_refs: payload.knowledge_base_refs,
                            languages: payload.languages,
                        };
                        serde_json::to_value(
                            service
                                .send(&payload.thread_id, &request, &command.id)
                                .await?,
                        )
                        .map_err(AppError::from)
                    }
                    "stardust_chat_select_response" => {
                        serde_json::to_value(service.select_response(
                            payload_str(command, "thread_id")?,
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
                            payload_str(command, "thread_id")?,
                            payload_str(command, "exchange_id")?,
                            response_id,
                        )?)
                        .map_err(AppError::from)
                    }
                    _ => unreachable!(),
                }
            }
            .await,
        )
    }
}
