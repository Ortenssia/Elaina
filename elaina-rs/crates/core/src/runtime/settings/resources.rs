//! Platform-owned source commands. Uploaded source bytes never become instructions.
use crate::domain::stardust::resources::{ResourceRef, MAX_DOCUMENT_BYTES};
use crate::interface::command::AppCommand;
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "scope", deny_unknown_fields)]
enum Read {
    #[serde(rename = "stardust_resources")]
    Resources,
    #[serde(rename = "stardust_resource")]
    Resource { resource_id: String },
    #[serde(rename = "stardust_resource_content")]
    Content {
        resource_id: String,
        revision: Option<u64>,
        #[serde(default)]
        include_original: bool,
    },
    #[serde(rename = "stardust_knowledgebases")]
    KnowledgeBases,
    #[serde(rename = "stardust_knowledgebase")]
    KnowledgeBase { knowledge_base_id: String },
    #[serde(rename = "stardust_knowledge_index")]
    IndexStatus,
}
/// Reads that wait on other work: a search embeds its query first.
#[derive(Deserialize)]
#[serde(tag = "scope", deny_unknown_fields)]
enum AsyncRead {
    #[serde(rename = "stardust_knowledge_search")]
    Search {
        knowledge_base_id: String,
        expected_revision: Option<u64>,
        query: String,
        #[serde(default = "search_limit")]
        limit: usize,
    },
}
fn search_limit() -> usize {
    6
}
#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_resource_import")]
    Import {
        display_name: String,
        mime_type: Option<String>,
        file_base64: String,
    },
    #[serde(rename = "stardust_resource_note_create")]
    CreateNote { title: String, text: String },
    #[serde(rename = "stardust_resource_note_save")]
    SaveNote {
        resource_id: String,
        expected_revision: u64,
        title: Option<String>,
        text: String,
    },
    #[serde(rename = "stardust_resource_delete")]
    DeleteResource {
        resource_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_knowledge_create")]
    CreateKnowledge {
        name: String,
        members: Vec<ResourceRef>,
    },
    #[serde(rename = "stardust_knowledge_update")]
    UpdateKnowledge {
        knowledge_base_id: String,
        expected_revision: u64,
        name: String,
        members: Vec<ResourceRef>,
    },
    #[serde(rename = "stardust_knowledge_delete")]
    DeleteKnowledge {
        knowledge_base_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_knowledge_index_retry")]
    RetryIndex,
}
fn parse<T: serde::de::DeserializeOwned>(command: &AppCommand) -> Result<T> {
    serde_json::from_value(command.payload.clone())
        .map_err(|error| AppError::Parse(format!("无效的 Stardust 资源参数：{error}")))
}
fn value(result: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(result).map_err(AppError::from)
}
impl super::super::AppRuntime {
    pub(super) fn dispatch_resources_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            scope,
            "stardust_resources"
                | "stardust_resource"
                | "stardust_resource_content"
                | "stardust_knowledgebases"
                | "stardust_knowledgebase"
                | "stardust_knowledge_index"
        ) {
            return None;
        }
        Some((|| {
            let payload: Read = parse(command)?;
            let service = self.stardust.resources()?;
            match payload {
                Read::Resources => value(service.list_resources()?),
                Read::Resource { resource_id } => value(service.read_resource(&resource_id)?),
                Read::Content {
                    resource_id,
                    revision,
                    include_original,
                } => value(service.read_content(&resource_id, revision, include_original)?),
                Read::KnowledgeBases => value(service.list_knowledge()?),
                Read::KnowledgeBase { knowledge_base_id } => {
                    value(service.read_knowledge(&knowledge_base_id)?)
                }
                Read::IndexStatus => value(service.knowledge_index_status()?),
            }
        })())
    }
    pub(super) async fn dispatch_resources_read_async(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if scope != "stardust_knowledge_search" {
            return None;
        }
        Some(
            async {
                let AsyncRead::Search {
                    knowledge_base_id,
                    expected_revision,
                    query,
                    limit,
                } = parse(command)?;
                value(
                    self.stardust
                        .resources()?
                        .search(&knowledge_base_id, expected_revision, &query, limit)
                        .await?,
                )
            }
            .await,
        )
    }
    pub(super) async fn dispatch_resources_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !matches!(
            action,
            "stardust_resource_import"
                | "stardust_resource_note_create"
                | "stardust_resource_note_save"
                | "stardust_resource_delete"
                | "stardust_knowledge_create"
                | "stardust_knowledge_update"
                | "stardust_knowledge_delete"
                | "stardust_knowledge_index_retry"
        ) {
            return None;
        }
        Some(
            async {
                let payload: Write = parse(command)?;
                let service = self.stardust.resources()?;
                match payload {
                    Write::Import {
                        display_name,
                        mime_type,
                        file_base64,
                    } => {
                        if file_base64.len() > MAX_DOCUMENT_BYTES.div_ceil(3) * 4 {
                            return Err(AppError::Parse("附件最大为 16 MiB；文件未截断".into()));
                        }
                        let bytes = STANDARD
                            .decode(file_base64)
                            .map_err(|error| AppError::Parse(format!("附件编码无效：{error}")))?;
                        if bytes.is_empty() || bytes.len() > MAX_DOCUMENT_BYTES {
                            return Err(AppError::Parse("附件须为 1 字节到 16 MiB".into()));
                        }
                        value(
                            service
                                .import_file(&display_name, mime_type.as_deref(), bytes)
                                .await?,
                        )
                    }
                    Write::CreateNote { title, text } => value(service.create_note(&title, &text)?),
                    Write::SaveNote {
                        resource_id,
                        expected_revision,
                        title,
                        text,
                    } => value(service.save_note(
                        &resource_id,
                        expected_revision,
                        title.as_deref(),
                        &text,
                    )?),
                    Write::DeleteResource {
                        resource_id,
                        expected_revision,
                    } => value(service.delete_resource(&resource_id, expected_revision)?),
                    Write::CreateKnowledge { name, members } => {
                        value(service.create_knowledge(&name, members)?)
                    }
                    Write::UpdateKnowledge {
                        knowledge_base_id,
                        expected_revision,
                        name,
                        members,
                    } => value(service.update_knowledge(
                        &knowledge_base_id,
                        expected_revision,
                        &name,
                        members,
                    )?),
                    Write::DeleteKnowledge {
                        knowledge_base_id,
                        expected_revision,
                    } => value(service.delete_knowledge(&knowledge_base_id, expected_revision)?),
                    Write::RetryIndex => value(service.retry_knowledge_index()?),
                }
            }
            .await,
        )
    }
}
