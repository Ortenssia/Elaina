//! One-shot import of the v1 `workbench.json` chat catalog. Topics keep their
//! ids, revisions and history; the file is renamed once every topic is stored.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{to_json, PostgresWorkbenchRepository};
use crate::domain::stardust::workbench::{
    ChatResponseStatus, ChatTopic, ChatSettings, RESTART_INTERRUPTED_MESSAGE,
};
use crate::infra::database::postgres::PgExecutor;
use crate::domain::stardust::workspaces::{validate_catalog_id, ChatDisplayPreferences};
use crate::{AppError, Result};

const LEGACY_SCHEMA: &str = "elaina.stardust.workbench.v1";
const MAX_LEGACY_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct LegacyCatalog {
    schema_id: String,
    version: u32,
    threads: BTreeMap<String, ChatTopic>,
}

/// What one legacy import did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LegacyChatImport {
    pub imported: usize,
    pub skipped: usize,
    pub archived_owners: usize,
    pub renamed_to: Option<PathBuf>,
}

impl PostgresWorkbenchRepository {
    /// Imports a v1 `workbench.json` when it exists. Topics already stored are
    /// skipped, so a re-run after a partial failure completes the import. The
    /// file is renamed to `*.imported` only after every topic is stored; an
    /// unreadable file is left untouched.
    pub fn import_legacy_chat_file(&self, path: &Path) -> Result<LegacyChatImport> {
        let mut report = LegacyChatImport::default();
        if !path.exists() {
            return Ok(report);
        }
        if std::fs::metadata(path)?.len() > MAX_LEGACY_BYTES {
            return Err(AppError::Config(format!(
                "{} exceeds 64 MiB and was not imported",
                path.display()
            )));
        }
        let catalog: LegacyCatalog =
            serde_json::from_slice(&std::fs::read(path)?).map_err(|error| {
                AppError::Parse(format!("Cannot import {}: {error}", path.display()))
            })?;
        if catalog.schema_id != LEGACY_SCHEMA || catalog.version != 1 {
            return Err(AppError::Config(format!(
                "{} has an unsupported schema and was not imported",
                path.display()
            )));
        }
        let mut threads = Vec::with_capacity(catalog.threads.len());
        for (id, topic) in catalog.threads {
            if id != topic.id {
                return Err(AppError::Config(format!(
                    "{} has a topic stored under the wrong id '{id}'",
                    path.display()
                )));
            }
            validate_catalog_id(&topic.assistant_id)?;
            threads.push(topic);
        }
        threads.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        for mut topic in threads {
            if self.topic_exists(&topic.id)? {
                report.skipped += 1;
                continue;
            }
            if self.ensure_import_owner(&topic.assistant_id)? {
                report.archived_owners += 1;
            }
            interrupt_active(&mut topic);
            self.insert_topic(&topic)?;
            report.imported += 1;
        }
        let target = imported_path(path);
        std::fs::rename(path, &target)?;
        report.renamed_to = Some(target);
        Ok(report)
    }

    pub(super) fn topic_exists(&self, id: &str) -> Result<bool> {
        Ok(self
            .database
            .connection()?
            .query_opt("SELECT 1 FROM workbench_topics WHERE id=$1", &[&id])?
            .is_some())
    }

    /// A topic's workspace may have been removed before the import. Its owner
    /// becomes an archived assistant so the topic keeps its owner id and shows
    /// under the default workspace. Returns whether an owner was created.
    pub(super) fn ensure_import_owner(&self, id: &str) -> Result<bool> {
        let now = chrono::Utc::now().to_rfc3339();
        let created = self.database.connection()?.execute(
            "INSERT INTO workbench_assistants
             (id,name,position,revision,settings,display,output_directory,archived_at,created_at,updated_at)
             VALUES($1,$1,(SELECT coalesce(max(position)+1,0) FROM workbench_assistants),
                    1,$2,$3,NULL,$4,$4,$4)
             ON CONFLICT (id) DO NOTHING",
            &[
                &id,
                &to_json(&ChatSettings::default())?,
                &to_json(&ChatDisplayPreferences::default())?,
                &now,
            ],
        )?;
        Ok(created > 0)
    }
}

/// No worker survives the restart that precedes an import.
fn interrupt_active(topic: &mut ChatTopic) {
    let mut changed = false;
    for response in topic
        .exchanges
        .iter_mut()
        .flat_map(|exchange| &mut exchange.responses)
    {
        if response.status.is_active() {
            response.status = ChatResponseStatus::Interrupted;
            response.error = Some(RESTART_INTERRUPTED_MESSAGE.into());
            response.seq += 1;
            changed = true;
        }
    }
    if changed {
        topic.revision += 1;
        topic.updated_at = chrono::Utc::now().to_rfc3339();
    }
}

/// `<name>.imported`, or a timestamped variant when that already exists.
pub(super) fn imported_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workbench.json".into());
    let target = path.with_file_name(format!("{name}.imported"));
    if target.exists() {
        path.with_file_name(format!(
            "{name}.imported-{}",
            chrono::Utc::now().format("%Y%m%dT%H%M%SZ")
        ))
    } else {
        target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stardust::workbench::{ChatExchange, ChatPurpose, ChatResponse};
    use crate::domain::stardust::workspaces::AssistantCatalog;
    use serde_json::json;

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(crate::interface::new_protocol_id("legacy-chat"));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn file(&self) -> PathBuf {
            self.0.join("workbench.json")
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn seeded() -> PostgresWorkbenchRepository {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        repo.import_assistant_catalog(&AssistantCatalog::default())
            .unwrap();
        repo
    }

    fn topic(id: &str, workspace: &str, status: ChatResponseStatus) -> ChatTopic {
        ChatTopic {
            id: id.into(),
            assistant_id: workspace.into(),
            purpose: ChatPurpose::Chat,
            title: id.into(),
            settings: Default::default(),
            revision: 3,
            created_at: format!("2026-10-0{}T00:00:00+00:00", id.len()),
            updated_at: "2026-10-05T00:00:00+00:00".into(),
            pinned_position: None,
            opened_at: None,
            draft: String::new(),
            selected_root_id: None,
            exchanges: vec![ChatExchange {
                id: format!("{id}-exchange"),
                input: "question".into(),
                parent_response_id: None,
                context_snapshot: Default::default(),
                languages: None,
                tools: None,
                responses: vec![ChatResponse {
                    id: format!("{id}-response"),
                    route: crate::domain::stardust::workbench::ChatModelRoute {
                        provider: "fixture".into(),
                        model: "model".into(),
                        thinking_mode: None,
                    },
                    status,
                    text: "partial".into(),
                    error: None,
                    seq: 2,
                    selected_exchange_id: None,
                    usage: None,
                    tool_calls: vec![],
                }],
                selected_response_id: None,
                created_at: "2026-10-01T00:00:00+00:00".into(),
            }],
        }
    }

    fn write_catalog(path: &Path, threads: &[ChatTopic]) {
        let threads: serde_json::Map<String, serde_json::Value> = threads
            .iter()
            .map(|t| (t.id.clone(), serde_json::to_value(t).unwrap()))
            .collect();
        std::fs::write(
            path,
            serde_json::to_vec(
                &json!({"schemaId": LEGACY_SCHEMA, "version": 1, "threads": threads}),
            )
            .unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn imports_recovers_active_responses_and_keeps_removed_owners() {
        let repo = seeded();
        let dir = Dir::new();
        let done = topic("done", "default", ChatResponseStatus::Completed);
        let active = topic("running", "removed-workspace", ChatResponseStatus::Running);
        write_catalog(&dir.file(), &[done.clone(), active]);
        let report = repo.import_legacy_chat_file(&dir.file()).unwrap();
        assert_eq!(
            (report.imported, report.skipped, report.archived_owners),
            (2, 0, 1)
        );
        assert_eq!(
            report.renamed_to.as_deref(),
            Some(dir.0.join("workbench.json.imported").as_path())
        );
        assert!(!dir.file().exists());
        // An imported topic gets its active path: the newest root exchange.
        let mut expected = done.clone();
        expected.selected_root_id = Some("done-exchange".into());
        assert_eq!(
            serde_json::to_value(repo.get_topic("done").unwrap()).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        let recovered = repo.get_topic("running").unwrap();
        let response = &recovered.exchanges[0].responses[0];
        assert_eq!(response.status, ChatResponseStatus::Interrupted);
        assert_eq!((response.seq, recovered.revision), (3, 4));
        assert_eq!(response.text, "partial");
        assert_eq!(recovered.assistant_id, "removed-workspace");
        // The archived owner is not an active workspace.
        let catalog = repo.assistant_catalog().unwrap().unwrap();
        assert!(catalog.find("removed-workspace").is_err());
    }

    #[test]
    fn rerun_skips_stored_topics_and_missing_file_is_a_no_op() {
        let repo = seeded();
        let dir = Dir::new();
        assert_eq!(
            repo.import_legacy_chat_file(&dir.file()).unwrap(),
            LegacyChatImport::default()
        );
        let first = topic("a", "default", ChatResponseStatus::Completed);
        let second = topic("bb", "default", ChatResponseStatus::Completed);
        repo.insert_topic(&first).unwrap();
        write_catalog(&dir.file(), &[first, second]);
        std::fs::write(dir.0.join("workbench.json.imported"), b"older").unwrap();
        let report = repo.import_legacy_chat_file(&dir.file()).unwrap();
        assert_eq!((report.imported, report.skipped), (1, 1));
        let renamed = report.renamed_to.unwrap();
        assert!(renamed
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("workbench.json.imported-"));
        assert_eq!(
            std::fs::read(dir.0.join("workbench.json.imported")).unwrap(),
            b"older"
        );
        assert_eq!(repo.list_topics().unwrap().len(), 2);
    }

    #[test]
    fn unreadable_files_are_left_untouched() {
        let repo = seeded();
        let dir = Dir::new();
        for bytes in [
            b"{not json".to_vec(),
            serde_json::to_vec(&json!({"schemaId":"other","version":1,"threads":{}})).unwrap(),
        ] {
            std::fs::write(dir.file(), &bytes).unwrap();
            assert!(repo.import_legacy_chat_file(&dir.file()).is_err());
            assert_eq!(std::fs::read(dir.file()).unwrap(), bytes);
        }
        assert!(repo.list_topics().unwrap().is_empty());
    }
}
