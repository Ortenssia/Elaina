//! The chat workspace catalog: one `workbench_assistants` row per workspace and
//! a one-row catalog state. Removing a workspace archives its row, so topics
//! keep a valid owner; re-adding the id restores it with a higher revision.

use std::collections::HashMap;

use super::{from_json, to_i32, to_i64, to_json, to_u64, PostgresWorkbenchRepository};
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::domain::stardust::workspaces::{next_catalog_revision, Assistant, AssistantCatalog};
use crate::{AppError, Result};

/// Serializes concurrent imports within one schema.
const IMPORT_LOCK: i32 = 1701;

impl PostgresWorkbenchRepository {
    /// The stored catalog of active workspaces, or `None` before the import.
    pub fn assistant_catalog(&self) -> Result<Option<AssistantCatalog>> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.batch_execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
        let catalog = load_catalog(&mut tx, false)?;
        tx.commit()?;
        Ok(catalog)
    }

    /// Imports `catalog` when none is stored yet; returns whether it did.
    pub fn import_assistant_catalog(&self, catalog: &AssistantCatalog) -> Result<bool> {
        catalog.validate()?;
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.query(
            "SELECT pg_advisory_xact_lock(hashtext(current_schema()), $1)",
            &[&IMPORT_LOCK],
        )?;
        if tx
            .query_opt("SELECT 1 FROM workbench_assistant_catalog", &[])?
            .is_some()
        {
            return Ok(false);
        }
        let now = chrono::Utc::now().to_rfc3339();
        for (position, workspace) in catalog.assistants.iter().enumerate() {
            upsert_assistant(&mut tx, workspace, to_i32(position)?, &now)?;
        }
        tx.execute(
            "INSERT INTO workbench_assistant_catalog(singleton,revision,selected_id)
             VALUES(true,$1,$2)",
            &[&to_i64(catalog.revision)?, &catalog.selected_id],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Saves a client catalog with catalog CAS and per-workspace revisions
    /// (see `AssistantCatalog::apply_save`). Removed workspaces are
    /// archived; a re-added archived id gets a revision above its archived one.
    pub fn save_assistant_catalog(
        &self,
        incoming: AssistantCatalog,
        expected_revision: u64,
    ) -> Result<AssistantCatalog> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let current = load_catalog(&mut tx, true)?
            .ok_or_else(|| AppError::Config("聊天工作区尚未导入".into()))?;
        let mut next = current.apply_save(incoming, expected_revision)?;
        let archived: HashMap<String, u64> = tx
            .query(
                "SELECT id,revision FROM workbench_assistants WHERE archived_at IS NOT NULL",
                &[],
            )?
            .iter()
            .map(|row| Ok((row.get(0), to_u64(row.get(1))?)))
            .collect::<Result<_>>()?;
        let now = chrono::Utc::now().to_rfc3339();
        for (position, workspace) in next.assistants.iter_mut().enumerate() {
            if let Some(revision) = archived.get(&workspace.id) {
                workspace.revision = next_catalog_revision(*revision)?;
            }
            upsert_assistant(&mut tx, workspace, to_i32(position)?, &now)?;
        }
        let kept: Vec<String> = next.assistants.iter().map(|w| w.id.clone()).collect();
        tx.execute(
            "UPDATE workbench_assistants SET archived_at=$2,updated_at=$2
             WHERE archived_at IS NULL AND NOT (id=ANY($1))",
            &[&kept, &now],
        )?;
        tx.execute(
            "UPDATE workbench_assistant_catalog SET revision=$1,selected_id=$2",
            &[&to_i64(next.revision)?, &next.selected_id],
        )?;
        tx.commit()?;
        Ok(next)
    }
}

fn load_catalog(tx: &mut PgTransaction<'_>, lock: bool) -> Result<Option<AssistantCatalog>> {
    let state = tx.query_opt(
        if lock {
            "SELECT revision,selected_id FROM workbench_assistant_catalog FOR UPDATE"
        } else {
            "SELECT revision,selected_id FROM workbench_assistant_catalog"
        },
        &[],
    )?;
    let Some(state) = state else {
        return Ok(None);
    };
    let assistants = tx
        .query(
            "SELECT id,name,revision,settings,display,output_directory
             FROM workbench_assistants WHERE archived_at IS NULL ORDER BY position,id",
            &[],
        )?
        .into_iter()
        .map(|row| {
            Ok(Assistant {
                id: row.get(0),
                name: row.get(1),
                revision: to_u64(row.get(2))?,
                settings: from_json(row.get(3))?,
                display: from_json(row.get(4))?,
                output_directory: row.get(5),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(AssistantCatalog {
        revision: to_u64(state.get(0))?,
        selected_id: state.get(1),
        assistants,
    }))
}

fn upsert_assistant(
    tx: &mut PgTransaction<'_>,
    workspace: &Assistant,
    position: i32,
    now: &str,
) -> Result<()> {
    tx.execute(
        "INSERT INTO workbench_assistants
         (id,name,position,revision,settings,display,output_directory,archived_at,created_at,updated_at)
         VALUES($1,$2,$3,$4,$5,$6,$7,NULL,$8,$8)
         ON CONFLICT (id) DO UPDATE SET
           name=EXCLUDED.name,position=EXCLUDED.position,revision=EXCLUDED.revision,
           settings=EXCLUDED.settings,display=EXCLUDED.display,
           output_directory=EXCLUDED.output_directory,archived_at=NULL,
           updated_at=EXCLUDED.updated_at",
        &[
            &workspace.id,
            &workspace.name,
            &position,
            &to_i64(workspace.revision)?,
            &to_json(&workspace.settings)?,
            &to_json(&workspace.display)?,
            &workspace.output_directory,
            &now,
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stardust::workbench::{ChatModelRoute, ChatTopic};

    fn edited(base: &AssistantCatalog, name: &str) -> AssistantCatalog {
        let mut catalog = base.clone();
        let mut workspace = catalog.assistants[0].clone();
        workspace.id = "named-project".into();
        workspace.name = name.into();
        workspace.revision = 1;
        workspace.settings.system_prompt = "  literal instruction\n".into();
        workspace.settings.models = vec![ChatModelRoute {
            provider: "connection".into(),
            model: "owned-chat".into(),
            thinking_mode: None,
        }];
        workspace.display.font_family = "mono".into();
        workspace.display.font_size = 20;
        workspace.display.code_wrap = true;
        catalog.assistants.push(workspace);
        catalog.selected_id = "named-project".into();
        catalog
    }

    fn json(catalog: &AssistantCatalog) -> serde_json::Value {
        serde_json::to_value(catalog).unwrap()
    }

    #[test]
    fn import_runs_once_and_round_trips_the_catalog() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        assert!(repo.assistant_catalog().unwrap().is_none());
        let mut legacy = edited(&AssistantCatalog::default(), "legacy");
        legacy.revision = 4;
        assert!(repo.import_assistant_catalog(&legacy).unwrap());
        assert_eq!(json(&repo.assistant_catalog().unwrap().unwrap()), json(&legacy));
        assert!(!repo
            .import_assistant_catalog(&AssistantCatalog::default())
            .unwrap());
        assert_eq!(json(&repo.assistant_catalog().unwrap().unwrap()), json(&legacy));
        let mut invalid = AssistantCatalog::default();
        invalid.selected_id = "missing".into();
        let fresh = PostgresWorkbenchRepository::new_for_tests().unwrap();
        assert!(fresh.import_assistant_catalog(&invalid).is_err());
        assert!(fresh.assistant_catalog().unwrap().is_none());
    }

    #[test]
    fn saves_use_catalog_cas_and_bump_only_changed_workspaces() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        repo.import_assistant_catalog(&AssistantCatalog::default())
            .unwrap();
        let catalog = edited(&AssistantCatalog::default(), "项目讨论");
        let saved = repo.save_assistant_catalog(catalog.clone(), 1).unwrap();
        assert_eq!(
            (saved.revision, saved.selected_id.as_str()),
            (2, "named-project")
        );
        let stored = repo.assistant_catalog().unwrap().unwrap();
        assert_eq!(json(&stored), json(&saved));
        assert_eq!(
            stored.assistants[1].settings.system_prompt,
            "  literal instruction\n"
        );
        assert_eq!(stored.assistants[1].display.font_size, 20);
        assert!(matches!(
            repo.save_assistant_catalog(catalog, 1),
            Err(AppError::Config(ref text)) if text.contains("已被其他操作修改")
        ));
        assert_eq!(json(&repo.assistant_catalog().unwrap().unwrap()), json(&saved));
        let mut renamed = saved.clone();
        renamed.assistants[1].name = "重命名".into();
        let saved = repo.save_assistant_catalog(renamed, 2).unwrap();
        assert_eq!(saved.assistants[0].revision, 1);
        assert_eq!(saved.assistants[1].revision, 2);
        let mut invalid = saved.clone();
        invalid.assistants[0].display.font_size = 1000;
        assert!(repo.save_assistant_catalog(invalid, 3).is_err());
        assert_eq!(json(&repo.assistant_catalog().unwrap().unwrap()), json(&saved));
    }

    #[test]
    fn removed_workspaces_are_archived_keep_topics_and_restore_higher() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        repo.import_assistant_catalog(&AssistantCatalog::default())
            .unwrap();
        let mut saved = repo
            .save_assistant_catalog(edited(&AssistantCatalog::default(), "kept"), 1)
            .unwrap();
        saved.assistants[1].name = "edited".into();
        let saved = repo.save_assistant_catalog(saved, 2).unwrap();
        assert_eq!(saved.assistants[1].revision, 2);
        let now = chrono::Utc::now().to_rfc3339();
        repo.insert_topic(&ChatTopic {
            id: "owned".into(),
            assistant_id: "named-project".into(),
            purpose: crate::domain::stardust::workbench::ChatPurpose::Chat,
            title: "history".into(),
            settings: Default::default(),
            revision: 1,
            created_at: now.clone(),
            updated_at: now,
            pinned_position: None,
            opened_at: None,
            draft: String::new(),
            selected_root_id: None,
            exchanges: vec![],
        })
        .unwrap();
        let mut removed = saved.clone();
        removed.assistants.truncate(1);
        removed.selected_id = "default".into();
        let removed = repo.save_assistant_catalog(removed, 3).unwrap();
        assert_eq!(removed.assistants.len(), 1);
        assert_eq!(
            repo.get_topic("owned").unwrap().assistant_id,
            "named-project"
        );
        let mut restored = removed.clone();
        let mut again = saved.assistants[1].clone();
        again.revision = 1;
        restored.assistants.push(again);
        let restored = repo.save_assistant_catalog(restored, 4).unwrap();
        assert_eq!(restored.assistants[1].revision, 3);
        assert_eq!(restored.assistants[1].name, "edited");
    }

    #[test]
    fn topics_need_a_stored_assistant() {
        let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
        repo.import_assistant_catalog(&AssistantCatalog::default())
            .unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        let orphan = ChatTopic {
            id: "orphan".into(),
            assistant_id: "never-stored".into(),
            purpose: crate::domain::stardust::workbench::ChatPurpose::Chat,
            title: "orphan".into(),
            settings: Default::default(),
            revision: 1,
            created_at: now.clone(),
            updated_at: now,
            pinned_position: None,
            opened_at: None,
            draft: String::new(),
            selected_root_id: None,
            exchanges: vec![],
        };
        assert!(matches!(
            repo.insert_topic(&orphan),
            Err(AppError::Database(_))
        ));
    }

    #[test]
    fn concurrent_saves_against_one_revision_have_one_winner() {
        let repo = std::sync::Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap());
        repo.import_assistant_catalog(&AssistantCatalog::default())
            .unwrap();
        let handles: Vec<_> = ["winner-one", "winner-two"]
            .into_iter()
            .map(|name| {
                let repo = repo.clone();
                std::thread::spawn(move || {
                    repo.save_assistant_catalog(edited(&AssistantCatalog::default(), name), 1)
                        .is_ok()
                })
            })
            .collect();
        let wins = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .filter(|ok| *ok)
            .count();
        assert_eq!(wins, 1);
        assert_eq!(repo.assistant_catalog().unwrap().unwrap().revision, 2);
    }
}
