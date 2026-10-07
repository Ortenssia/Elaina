//! The Code workspace on the worker adapters: a `WorkerSession` and its
//! normalized events mapped onto the workspace's connection contract. A tool
//! start becomes a proposal and an attempt, so the workspace authorizes the
//! call before any permission answer; only one-shot permissions pass, as the
//! workspace's tickets require. Deleted with the workspace in Workbench 0.6
//! step 5.
use super::{
    configuration::{self, Captured},
    installer::InstalledPackage,
};
use crate::infra::hub_worker::HubWorkers;
use crate::interface::{hub_worker::*, stardust_code::*};
use crate::{AppError, Result};
use futures::{future::BoxFuture, FutureExt};
use std::{path::Path, sync::Arc};

pub(super) struct CodeConnection {
    kind: CodeHarnessKind,
    session: Arc<dyn WorkerSession>,
}

fn request_id(id: &WorkerRequestId) -> CodeNativeRequestId {
    match id {
        WorkerRequestId::String(s) => CodeNativeRequestId::String(s.clone()),
        WorkerRequestId::Integer(i) => CodeNativeRequestId::Integer(*i),
    }
}

fn config_options(options: Vec<WorkerConfigOption>) -> Vec<CodeConfigOption> {
    options
        .into_iter()
        .map(|option| CodeConfigOption {
            id: option.id,
            name: option.name,
            category: option.category,
            current_value: option.current_value,
            options: option
                .options
                .into_iter()
                .map(|choice| CodeConfigChoice {
                    value: choice.value,
                    name: choice.name,
                    group: choice.group,
                })
                .collect(),
        })
        .collect()
}

/// The workspace events for one worker event, in order.
fn events(event: WorkerEvent) -> Result<Vec<CodeHarnessEventKind>> {
    Ok(match event {
        WorkerEvent::Text { delta } => vec![CodeHarnessEventKind::Text { delta }],
        WorkerEvent::ToolStart {
            call_id,
            tool,
            input,
        } => vec![
            CodeHarnessEventKind::ToolProposal {
                call_id: call_id.clone(),
                tool,
                arguments: input,
            },
            CodeHarnessEventKind::ToolAttempt { call_id },
        ],
        WorkerEvent::ToolEnd {
            call_id,
            outcome,
            output,
        } => vec![CodeHarnessEventKind::ToolReceipt {
            call_id,
            status: match outcome {
                WorkerToolOutcome::Succeeded => CodeToolStatus::Succeeded,
                WorkerToolOutcome::Failed => CodeToolStatus::Failed,
                WorkerToolOutcome::NotExecuted => CodeToolStatus::NotExecuted,
            },
            output,
        }],
        WorkerEvent::PermissionRequest {
            request_id: id,
            call_id,
            description,
            options,
        } => {
            if options
                .iter()
                .any(|option| !matches!(option.kind.as_str(), "allow_once" | "reject_once"))
            {
                return Err(AppError::Unsupported(
                    "Only one-shot native permissions are supported".into(),
                ));
            }
            vec![CodeHarnessEventKind::Permission {
                request_id: request_id(&id),
                call_id,
                description,
                options: options
                    .into_iter()
                    .map(|option| CodePermissionOption {
                        id: option.id,
                        name: option.name,
                        kind: option.kind,
                    })
                    .collect(),
            }]
        }
        WorkerEvent::Config { options } => vec![CodeHarnessEventKind::Config {
            options: config_options(options),
        }],
        WorkerEvent::Exit { code, message } => vec![CodeHarnessEventKind::ProcessExit {
            exit_code: code,
            message,
        }],
    })
}

impl CodeConnection {
    pub async fn open(
        root: &Path,
        launch: CodeHarnessLaunch,
        captured: &Captured,
        installed: Option<&InstalledPackage>,
        observer: CodeHarnessObserver,
    ) -> Result<Arc<Self>> {
        #[cfg(windows)]
        let native_shell = if launch.plugin.kind == CodeHarnessKind::PiRpc {
            let installed =
                installed.ok_or_else(|| AppError::Other("Pi is not installed".into()))?;
            Some(configuration::discover_native_git_bash(root, &installed.toolchain.node).await?)
        } else {
            None
        };
        #[cfg(not(windows))]
        let native_shell: Option<std::path::PathBuf> = None;
        let worker =
            configuration::command(root, &launch, captured, installed, native_shell.as_deref())?;
        let mapped: WorkerObserver = Arc::new(move |update: WorkerUpdate| {
            let observer = observer.clone();
            async move {
                for event in events(update.event)? {
                    observer(CodeHarnessEvent {
                        turn_id: update.turn_id.clone(),
                        event,
                    })
                    .await?;
                }
                Ok(())
            }
            .boxed()
        });
        let session = HubWorkers.open(worker, mapped).await?;
        Ok(Arc::new(Self {
            kind: launch.plugin.kind,
            session,
        }))
    }
}

impl CodeHarnessConnection for CodeConnection {
    fn identity(&self) -> CodeHarnessIdentity {
        let identity = self.session.identity();
        CodeHarnessIdentity {
            native_session_id: identity.native_session_id,
            process_generation: identity.process_generation,
            config_options: config_options(identity.config_options),
            permission_mode: if self.kind == CodeHarnessKind::PiRpc {
                "managed_mutation_confirmation"
            } else {
                "native_required_operations"
            }
            .into(),
        }
    }
    fn prompt<'a>(
        &'a self,
        turn_id: &'a str,
        prompt: &'a str,
    ) -> BoxFuture<'a, Result<CodeHarnessTurnResult>> {
        async move {
            let result = self.session.prompt(turn_id, prompt).await?;
            Ok(CodeHarnessTurnResult {
                status: match result.outcome {
                    WorkerTurnOutcome::Completed => CodeTurnStatus::Completed,
                    WorkerTurnOutcome::Failed => CodeTurnStatus::Failed,
                    WorkerTurnOutcome::Cancelled => CodeTurnStatus::Cancelled,
                },
                stop_reason: result.stop_reason,
                error: result.error,
            })
        }
        .boxed()
    }
    fn cancel_turn<'a>(&'a self, turn_id: &'a str) -> BoxFuture<'a, Result<()>> {
        // The session fences the turn when called, before the future runs.
        self.session.cancel_turn(turn_id)
    }
    fn answer_permission<'a>(
        &'a self,
        request: &'a CodeNativeRequestId,
        option_id: &'a str,
    ) -> BoxFuture<'a, Result<()>> {
        async move {
            let id = match request {
                CodeNativeRequestId::String(s) => WorkerRequestId::String(s.clone()),
                CodeNativeRequestId::Integer(i) => WorkerRequestId::Integer(*i),
            };
            self.session.answer_permission(&id, option_id).await
        }
        .boxed()
    }
    fn close<'a>(&'a self) -> BoxFuture<'a, Result<()>> {
        self.session.close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_starts_become_a_proposal_then_an_attempt() {
        let mapped = events(WorkerEvent::ToolStart {
            call_id: "c1".into(),
            tool: "edit".into(),
            input: "{}".into(),
        })
        .unwrap();
        assert!(matches!(
            mapped.as_slice(),
            [
                CodeHarnessEventKind::ToolProposal { call_id, .. },
                CodeHarnessEventKind::ToolAttempt { call_id: attempted },
            ] if call_id == "c1" && attempted == "c1"
        ));
    }

    #[test]
    fn only_one_shot_permissions_reach_the_workspace() {
        let request = |kinds: &[&str]| WorkerEvent::PermissionRequest {
            request_id: WorkerRequestId::Integer(4),
            call_id: "c1".into(),
            description: "edit".into(),
            options: kinds
                .iter()
                .map(|kind| WorkerOption {
                    id: (*kind).into(),
                    name: (*kind).into(),
                    kind: (*kind).into(),
                })
                .collect(),
        };
        assert!(events(request(&["allow_once", "reject_once"])).is_ok());
        assert!(events(request(&["allow_once", "allow_always"])).is_err());
    }
}
