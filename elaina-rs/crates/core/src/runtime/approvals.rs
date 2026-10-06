//! Single-use approvals: the user's "allow once" for one exact command.
//! Admission consumes an approval, so it never admits a second call.
use super::AppRuntime;
use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::security::SecurityDecision;
use crate::{AppError, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

/// The most approvals that may wait for their command at once.
const MAX_WAITING_APPROVALS: usize = 32;

struct Approved {
    source: String,
    target: String,
    kind: CommandKind,
    payload: Value,
}

#[derive(Default)]
pub(crate) struct SingleUseApprovals(Mutex<HashMap<String, Approved>>);

impl SingleUseApprovals {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, HashMap<String, Approved>>> {
        self.0
            .lock()
            .map_err(|_| AppError::Other("Approval lock poisoned".into()))
    }
    /// Takes the approval for exactly this command, if there is one.
    fn take(&self, command: &AppCommand) -> bool {
        let Ok(mut approvals) = self.lock() else {
            return false;
        };
        let matches = approvals.get(&command.id).is_some_and(|approved| {
            approved.source == command.source
                && approved.target == command.target
                && approved.kind == command.kind
                && approved.payload == command.payload
        });
        if matches {
            approvals.remove(&command.id);
        }
        matches
    }
}

impl AppRuntime {
    /// Lets exactly `command` through admission once, as the user allowed.
    /// Only trusted hosts call this, after the user's decision.
    pub(crate) fn approve_once(&self, command: &AppCommand) -> Result<()> {
        let mut approvals = self.approvals.lock()?;
        if approvals.len() >= MAX_WAITING_APPROVALS {
            return Err(AppError::PermissionDenied(
                "Too many approvals are waiting for their calls".into(),
            ));
        }
        approvals.insert(
            command.id.clone(),
            Approved {
                source: command.source.clone(),
                target: command.target.clone(),
                kind: command.kind.clone(),
                payload: command.payload.clone(),
            },
        );
        Ok(())
    }
    /// Drops an approval whose command never reached admission.
    pub(crate) fn withdraw_approval(&self, command_id: &str) {
        if let Ok(mut approvals) = self.approvals.lock() {
            approvals.remove(command_id);
        }
    }
    /// Whether admission would refuse `command` for want of a grant. Nothing
    /// is audited or consumed.
    pub(crate) fn approval_required(&self, command: &AppCommand) -> bool {
        let decision = self.admission_decision(command);
        decision.protected && !decision.allowed
    }
    /// Admits a refused command that the user allowed once.
    pub(super) fn apply_single_use_approval(
        &self,
        decision: &mut SecurityDecision,
        command: &AppCommand,
    ) {
        if decision.protected && !decision.allowed && self.approvals.take(command) {
            decision.allowed = true;
            decision.reason = format!(
                "Caller '{}' is authorized by a single-use user approval for target '{}'",
                decision.source, decision.target
            );
            decision.allowed_sources.push("approval:single-use".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::postgres_activity::PostgresActivityRepository;
    use crate::infra::database::postgres_memory::PostgresMemoryRepository;
    use crate::infra::loader::config::RuntimeConfig;
    use crate::infra::vfs::VfsMount;
    use crate::interface::capability::{
        Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    };
    use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
    use futures::future::BoxFuture;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// A grant-gated capability that counts its runs.
    struct Gated {
        metadata: ObjectMetadata,
        descriptor: CapabilityDescriptor,
        runs: Arc<AtomicUsize>,
    }
    impl AppObject for Gated {
        fn metadata(&self) -> &ObjectMetadata {
            &self.metadata
        }
    }
    impl Capability for Gated {
        fn descriptor(&self) -> &CapabilityDescriptor {
            &self.descriptor
        }
        fn execute<'a>(&'a self, _: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            Box::pin(async {
                Ok(CapabilityOutput {
                    payload: json!({"status":"succeeded"}),
                    artifacts: vec![],
                })
            })
        }
    }

    const TARGET: &str = "capability.fixture_gated";
    const SOURCE: &str = "agent.workbench.fixture";

    fn call(id: &str, value: i64) -> AppCommand {
        AppCommand::new(id, SOURCE, TARGET, CommandKind::Custom("agent_tool_call".into()))
            .with_payload(json!({"value":value}))
    }

    #[tokio::test]
    async fn a_single_use_approval_admits_one_exact_command_and_is_audited() {
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("approvals"));
        std::fs::create_dir_all(&root).unwrap();
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let activity = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
        let runtime = AppRuntime::new_with_root(
            RuntimeConfig::default(),
            repo,
            crate::interface::bus::EventBus::new(16).0,
            Arc::new(VfsMount::new()),
            &root,
            activity,
        );
        let runs = Arc::new(AtomicUsize::new(0));
        runtime
            .registry
            .register_capability(Arc::new(Gated {
                metadata: ObjectMetadata::new(TARGET, ObjectType::Capability, "Gated"),
                descriptor: CapabilityDescriptor {
                    id: TARGET.into(),
                    kind: CapabilityKind::Custom("fixture".into()),
                    name: "Gated".into(),
                    description: "fixture".into(),
                    input_schema: json!({"type":"object"}),
                    output_schema: json!({"type":"object"}),
                    extra: json!({"agent_usable":true,"requires_grant":true,"sensitivity":"dangerous"}),
                },
                runs: runs.clone(),
            }))
            .unwrap();
        let audited = || runtime.repo.get_security_audit_log(200).unwrap().len();

        let before = audited();
        assert!(runtime.approval_required(&call("c1", 1)));
        assert_eq!(audited(), before, "checking for approval was audited");
        assert!(!runtime.dispatch(call("c0", 1)).await.unwrap().ok);

        runtime.approve_once(&call("c1", 1)).unwrap();
        assert!(runtime.approval_required(&call("c1", 1)), "the check consumed the approval");
        for other in [call("c1", 2), call("c2", 1)] {
            assert!(!runtime.dispatch(other).await.unwrap().ok, "an approval admitted another command");
        }
        assert!(runtime.dispatch(call("c1", 1)).await.unwrap().ok);
        assert!(!runtime.dispatch(call("c1", 1)).await.unwrap().ok, "an approval was used twice");
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert!(runtime
            .repo
            .get_security_audit_log(200)
            .unwrap()
            .iter()
            .any(|entry| entry.to_string().contains("single-use user approval")));

        runtime.approve_once(&call("c3", 1)).unwrap();
        runtime.withdraw_approval("c3");
        assert!(!runtime.dispatch(call("c3", 1)).await.unwrap().ok, "a withdrawn approval admitted");

        runtime
            .repo
            .upsert_security_grant(
                SOURCE,
                TARGET,
                Some(&CommandKind::Custom("agent_tool_call".into())),
                "test",
                &json!({}),
                None,
                "ui.frontend",
            )
            .unwrap();
        assert!(!runtime.approval_required(&call("c4", 1)));
        assert!(runtime.dispatch(call("c4", 1)).await.unwrap().ok);
        let _ = std::fs::remove_dir_all(&root);
    }
}
