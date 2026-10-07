//! The Coding Hub's settings scopes and actions. Plugin choices and
//! installs, run starts, permission answers, merges and discards are
//! recorded in the security audit log, as chat tool decisions are.
use super::super::helpers::payload_str;
use crate::domain::stardust::hub::{
    HubCustomWorker, HubInboxAnswer, HubTaskDraft, HubWorkerChoice,
};
use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::security::SecurityDecision;
use crate::service::stardust::hub::HubMergeReport;
use crate::{AppError, Result};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum Write {
    #[serde(rename = "stardust_hub_task_create")]
    TaskCreate { task: HubTaskDraft },
    #[serde(rename = "stardust_hub_task_discard")]
    TaskDiscard {
        task_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_hub_task_delete")]
    TaskDelete {
        task_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_hub_task_merge")]
    TaskMerge {
        task_id: String,
        expected_revision: u64,
        run_id: String,
    },
    #[serde(rename = "stardust_hub_run_start")]
    RunStart {
        task_id: String,
        plugin_id: String,
        #[serde(default)]
        resume_of: Option<String>,
    },
    #[serde(rename = "stardust_hub_run_cancel")]
    RunCancel {
        run_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_hub_run_prompt")]
    RunPrompt {
        run_id: String,
        expected_revision: u64,
        text: String,
    },
    #[serde(rename = "stardust_hub_run_check")]
    RunCheck { run_id: String },
    #[serde(rename = "stardust_hub_inbox_answer")]
    InboxAnswer {
        item_id: String,
        expected_revision: u64,
        answer: HubInboxAnswer,
    },
    #[serde(rename = "stardust_hub_worker_save")]
    WorkerSave {
        plugin_id: String,
        expected_revision: Option<u64>,
        choice: HubWorkerChoice,
    },
    #[serde(rename = "stardust_hub_worker_custom_save")]
    WorkerCustomSave {
        plugin_id: String,
        expected_revision: Option<u64>,
        custom: HubCustomWorker,
        choice: HubWorkerChoice,
    },
    #[serde(rename = "stardust_hub_worker_delete")]
    WorkerDelete {
        plugin_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "stardust_hub_worker_install")]
    WorkerInstall { plugin_id: String },
    #[serde(rename = "stardust_hub_worker_uninstall")]
    WorkerUninstall { plugin_id: String },
    #[serde(rename = "stardust_hub_worker_probe")]
    WorkerProbe { plugin_id: String },
}

fn value<T: serde::Serialize>(result: Result<T>) -> Result<Value> {
    result.and_then(|value| serde_json::to_value(value).map_err(AppError::from))
}

impl super::super::AppRuntime {
    pub(super) fn dispatch_hub_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !scope.starts_with("stardust_hub_") {
            return None;
        }
        Some((|| {
            let hub = self.stardust.hub()?;
            match scope {
                "stardust_hub_tasks" => value(hub.tasks()),
                "stardust_hub_task" => value(hub.task(payload_str(command, "task_id")?)),
                "stardust_hub_run_events" => {
                    let number = |key: &str, default: u64| {
                        command.payload.get(key).map_or(Ok(default), |value| {
                            value
                                .as_u64()
                                .ok_or_else(|| AppError::Parse(format!("{key} 须为非负整数")))
                        })
                    };
                    value(hub.run_events(
                        payload_str(command, "run_id")?,
                        number("after_seq", 0)?,
                        number("limit", 200)? as usize,
                    ))
                }
                "stardust_hub_inbox" => value(hub.pending_inbox()),
                "stardust_hub_workers" => value(hub.workers()),
                _ => Err(AppError::Parse(format!("未知的编码中枢范围 {scope}"))),
            }
        })())
    }

    fn audit_hub(
        &self,
        command: &AppCommand,
        kind: &str,
        target: String,
        allowed: bool,
        reason: String,
    ) {
        let decision = SecurityDecision {
            command_id: command.id.clone(),
            source: command.source.clone(),
            target,
            kind: CommandKind::Custom(kind.into()),
            protected: true,
            allowed,
            reason,
            allowed_sources: vec!["user:settings".into()],
        };
        if let Err(error) = self
            .repo
            .append_security_audit(&decision, None, Some(&command.id))
        {
            tracing::warn!("Failed to audit a Coding Hub action: {error}");
        }
    }

    pub(super) async fn dispatch_hub_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<Value>> {
        if !action.starts_with("stardust_hub_") {
            return None;
        }
        Some(
            async {
                let request: Write = serde_json::from_value(command.payload.clone())
                    .map_err(|error| AppError::Parse(format!("无效的编码中枢参数：{error}")))?;
                let hub = self.stardust.hub()?;
                match request {
                    Write::TaskCreate { task } => value(hub.create_task(&task)),
                    Write::TaskDiscard {
                        task_id,
                        expected_revision,
                    } => {
                        let discarded = hub.discard_task(&task_id, expected_revision).await;
                        if discarded.is_ok() {
                            self.audit_hub(
                                command,
                                "hub_discard",
                                format!("hub.task.{task_id}"),
                                true,
                                "The user discarded the task and its worktrees".into(),
                            );
                        }
                        value(discarded)
                    }
                    Write::TaskDelete {
                        task_id,
                        expected_revision,
                    } => hub
                        .delete_task(&task_id, expected_revision)
                        .map(|()| json!({"success": true})),
                    Write::TaskMerge {
                        task_id,
                        expected_revision,
                        run_id,
                    } => {
                        let report = hub.merge(&task_id, expected_revision, &run_id).await;
                        if let Ok(report) = &report {
                            let (allowed, reason) = match report {
                                HubMergeReport::Merged { commit, .. } => {
                                    (true, format!("Merged run {run_id} as {commit}"))
                                }
                                HubMergeReport::Conflicts { files } => (
                                    false,
                                    format!("Run {run_id} conflicts in {}", files.join(", ")),
                                ),
                                HubMergeReport::NothingToMerge => {
                                    (false, format!("Run {run_id} had nothing to merge"))
                                }
                            };
                            self.audit_hub(
                                command,
                                "hub_merge",
                                format!("hub.task.{task_id}"),
                                allowed,
                                reason,
                            );
                        }
                        value(report)
                    }
                    Write::RunStart {
                        task_id,
                        plugin_id,
                        resume_of,
                    } => {
                        let run = hub.start_run(&task_id, &plugin_id, resume_of.as_deref());
                        if let Ok(run) = &run {
                            self.audit_hub(
                                command,
                                "hub_run_start",
                                format!("hub.worker.{plugin_id}"),
                                true,
                                format!(
                                    "The user started run {} of task {task_id}{}",
                                    run.id,
                                    resume_of
                                        .as_deref()
                                        .map(|previous| format!(", resuming {previous}"))
                                        .unwrap_or_default()
                                ),
                            );
                        }
                        value(run)
                    }
                    Write::RunCancel {
                        run_id,
                        expected_revision,
                    } => value(hub.cancel_run(&run_id, expected_revision).await),
                    Write::RunPrompt {
                        run_id,
                        expected_revision,
                        text,
                    } => value(hub.prompt_run(&run_id, expected_revision, &text).await),
                    Write::RunCheck { run_id } => value(hub.check_run(&run_id)),
                    Write::InboxAnswer {
                        item_id,
                        expected_revision,
                        answer,
                    } => {
                        let answered = hub.answer(&item_id, expected_revision, &answer).await;
                        if let Ok(item) = &answered {
                            let kind = item
                                .request
                                .options
                                .iter()
                                .find(|option| Some(&option.id) == answer.option_id.as_ref())
                                .map(|option| option.kind.clone())
                                .unwrap_or_default();
                            self.audit_hub(
                                command,
                                "hub_permission_answer",
                                format!("hub.run.{}", item.run_id),
                                kind.starts_with("allow"),
                                format!(
                                    "The user chose '{}' ({kind}) for '{}'",
                                    answer.option_id.as_deref().unwrap_or_default(),
                                    item.request.title
                                ),
                            );
                        }
                        value(answered)
                    }
                    Write::WorkerSave {
                        plugin_id,
                        expected_revision,
                        choice,
                    } => {
                        let saved = hub.save_worker(&plugin_id, expected_revision, &choice);
                        if saved.is_ok() {
                            self.audit_hub(
                                command,
                                "hub_worker_choice",
                                format!("hub.worker.{plugin_id}"),
                                choice.enabled,
                                format!(
                                    "The user {} the plugin with {:?} login",
                                    if choice.enabled {
                                        "enabled"
                                    } else {
                                        "disabled"
                                    },
                                    choice.login
                                ),
                            );
                        }
                        value(saved)
                    }
                    Write::WorkerCustomSave {
                        plugin_id,
                        expected_revision,
                        custom,
                        choice,
                    } => {
                        let saved =
                            hub.save_custom_worker(&plugin_id, expected_revision, &custom, &choice);
                        if saved.is_ok() {
                            self.audit_hub(
                                command,
                                "hub_worker_choice",
                                format!("hub.worker.{plugin_id}"),
                                choice.enabled,
                                format!(
                                    "The user saved the custom plugin running {}",
                                    custom.manifest.executable.as_deref().unwrap_or_default()
                                ),
                            );
                        }
                        value(saved)
                    }
                    Write::WorkerDelete {
                        plugin_id,
                        expected_revision,
                    } => hub
                        .delete_worker(&plugin_id, expected_revision)
                        .map(|()| json!({"success": true})),
                    Write::WorkerInstall { plugin_id } => {
                        let started = hub.install_worker(&plugin_id);
                        if started.is_ok() {
                            self.audit_hub(
                                command,
                                "hub_worker_install",
                                format!("hub.worker.{plugin_id}"),
                                true,
                                "The user installed the pinned package".into(),
                            );
                        }
                        value(started)
                    }
                    Write::WorkerUninstall { plugin_id } => {
                        value(hub.remove_installation(&plugin_id).await)
                    }
                    Write::WorkerProbe { plugin_id } => value(hub.probe_worker(&plugin_id).await),
                }
            }
            .await,
        )
    }
}
