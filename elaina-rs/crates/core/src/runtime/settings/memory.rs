use crate::interface::command::AppCommand;
use crate::service::memory::profile_builder::build_memory_profile;
use crate::{AppError, Result};

impl super::super::AppRuntime {
    pub(super) fn dispatch_memory_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "memory_jobs" => Some(self.repo.memory_consolidation_status(50)),
            "memory_info" => Some(
                self.repo
                    .get_memory_counts()
                    .map(|counts| serde_json::json!({ "success": true, "counts": counts })),
            ),
            "memory_profile" => Some(
                build_memory_profile(self.repo.as_ref())
                    .and_then(|profile| serde_json::to_value(profile).map_err(AppError::from)),
            ),
            "dialogue_history" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(100) as usize;
                Some(self.repo.get_memory_snapshot(limit).map(|snapshot| {
                    snapshot
                        .get("dialogue_history")
                        .cloned()
                        .unwrap_or_else(|| serde_json::json!([]))
                }))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_memory_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "retry_memory_job" | "skip_memory_job" => Some(
                async {
                    let id = command
                        .payload
                        .get("job_id")
                        .and_then(serde_json::Value::as_i64)
                        .filter(|id| *id > 0)
                        .ok_or_else(|| AppError::Parse("Missing valid job_id".into()))?;
                    let reason = super::super::helpers::payload_str(command, "reason")?.to_string();
                    let actor = command.source.clone();
                    let skip = action == "skip_memory_job";
                    let repo = self.repo.clone();
                    tokio::task::spawn_blocking(move || {
                        repo.resolve_memory_consolidation(id, skip, &reason, &actor)
                    })
                    .await
                    .map_err(|error| AppError::Other(error.to_string()))??;
                    Ok(serde_json::json!({"success":true,"job_id":id}))
                }
                .await,
            ),
            "record_memory_audit" => {
                let summary = match super::super::helpers::payload_str(command, "summary") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let event_type = command
                    .payload
                    .get("event_type")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("memory_audit");
                if let Err(error) = self.repo.add_episodic_milestone(event_type, summary) {
                    return Some(Err(error));
                }
                self.emit_memory_audit_event(command, event_type, summary);
                Some(Ok(
                    serde_json::json!({ "success": true, "event_type": event_type, "summary": summary }),
                ))
            }
            _ => None,
        }
    }
}

#[cfg(all(test, feature = "postgres"))]
mod tests {
    use super::*;
    use crate::infra::database::{
        postgres::PgExecutor, postgres_memory::PostgresMemoryRepository, MemoryRepo,
    };
    use crate::interface::command::CommandKind;
    use std::sync::Arc;

    #[tokio::test]
    async fn memory_recovery_commands_are_live_and_mobile_cannot_mutate_jobs() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        repo.record_memory_exchange("first", "", "reply", "recovery", true)
            .unwrap();
        let job = repo.claim_memory_consolidation().unwrap().unwrap();
        repo.database()
            .connection()
            .unwrap()
            .execute(
                "UPDATE memory_consolidation_jobs SET failed=TRUE WHERE id=$1",
                &[&job.id],
            )
            .unwrap();
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("memory-recovery"));
        let (bus, _rx) = crate::interface::bus::EventBus::new(64);
        let runtime = Arc::new(crate::runtime::AppRuntime::new_with_root(
            crate::infra::loader::config::RuntimeConfig::default(),
            repo.clone(),
            bus,
            Arc::new(crate::infra::vfs::VfsMount::new()),
            &root,
        ));
        let make = |source: &str, action: &str| {
            AppCommand::new(
                &crate::interface::new_protocol_id("recovery-command"),
                source,
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(
                serde_json::json!({"action":action,"job_id":job.id,"reason":"operator fixture"}),
            )
        };
        let retried = runtime
            .dispatch(make("ui.frontend", "retry_memory_job"))
            .await
            .unwrap();
        assert!(retried.ok, "{:?}", retried.error);
        assert_eq!(
            repo.memory_consolidation_status(10).unwrap()["counts"]["pending"],
            1
        );
        assert!(repo
            .apply_memory_delta(Some(&job), &Default::default())
            .unwrap()
            .is_none());
        repo.database()
            .connection()
            .unwrap()
            .execute(
                "UPDATE memory_consolidation_jobs SET failed=TRUE WHERE id=$1",
                &[&job.id],
            )
            .unwrap();
        let skipped = runtime
            .dispatch(make("ui.frontend", "skip_memory_job"))
            .await
            .unwrap();
        assert!(skipped.ok, "{:?}", skipped.error);
        let read = AppCommand::new(
            "read-recovery",
            "ui.frontend",
            "runtime.elaina",
            CommandKind::SettingsRead,
        )
        .with_payload(serde_json::json!({"scope":"memory_jobs"}));
        let status = runtime.dispatch(read).await.unwrap();
        assert!(status.ok);
        assert_eq!(status.payload["counts"]["skipped"], 1);
        assert_eq!(
            repo.get_recent_dialogue_turns(10, "recovery")
                .unwrap()
                .len(),
            2
        );
        drop(runtime);
        let _ = std::fs::remove_dir_all(root);
    }
}
