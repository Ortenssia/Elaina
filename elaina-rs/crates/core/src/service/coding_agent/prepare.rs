//! Model-visible proposal creation; never launches a process or creates a worktree.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::{adapter_registry::AdapterRegistry, plan::CodingSessionPlan, runner, store};
use crate::interface::bus::EventBus;
use crate::interface::capability::{
    Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
};
use crate::interface::command::{AppCommand, CommandHandler, CommandResult};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::{AppError, Result};

const ID: &str = "capability.coding_agent_prepare_session";
const ADAPTERS: &[&str] = &["codex", "claude_code", "mcp"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PrepareArgs {
    goal: String,
    adapter: Option<String>,
}

pub struct PrepareSessionCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    registry: Arc<AdapterRegistry>,
    event_bus: EventBus,
    workspace: PathBuf,
    sessions: PathBuf,
}

impl PrepareSessionCapability {
    pub fn new(registry: Arc<AdapterRegistry>, event_bus: EventBus) -> Self {
        let workspace = crate::infra::loader::paths::get_project_root();
        let sessions = store::sessions_dir();
        Self::with_roots(registry, event_bus, workspace, sessions)
    }

    pub(crate) fn with_roots(
        registry: Arc<AdapterRegistry>,
        event_bus: EventBus,
        workspace: PathBuf,
        sessions: PathBuf,
    ) -> Self {
        Self {
            metadata: ObjectMetadata::new(ID, ObjectType::Capability, "Prepare Coding Session"),
            descriptor: CapabilityDescriptor {
                id: ID.into(), kind: CapabilityKind::Custom("coding_agent".into()),
                name: "Prepare Coding Session".into(),
                description: "Prepare a Codex or Claude Code coding task for visible user approval. The runtime already binds this/current project: a concrete fix or refactor goal is sufficient; do not demand a workspace path or file location before preparing. The approved coding session can investigate implementation details. Use only for an explicit request to modify or fix this project's code, never for discussion, quotations, negated requests or general troubleshooting. Does not start a process. Ask for clarification if the goal is unclear. Omit adapter unless the user chose one.".into(),
                input_schema: json!({"type":"object","properties":{
                    "goal":{"type":"string","minLength":1,"maxLength":8000},
                    "adapter":{"type":"string","enum":ADAPTERS}},"required":["goal"],"additionalProperties":false}),
                output_schema: json!({"type":"object","properties":{"status":{"const":"pending_approval"},"session_id":{"type":"string"}}}),
                extra: json!({"source":"system.coding_agent","sensitivity":"safe","owner_layer":"service",
                    "owner_path":"service/coding_agent","ui_category":"coding","agent_usable":true,
                    "dialogue_routable":true,"mobile_requestable":false,"requires_grant":false,"execution_model":"sync"}),
            }, registry, event_bus, workspace, sessions,
        }
    }

    #[cfg(test)]
    fn prepare(&self, payload: Value, correlation: Option<&str>) -> Result<Value> {
        self.prepare_for_principal(payload, correlation, "agent.test")
    }

    fn prepare_for_principal(
        &self,
        payload: Value,
        correlation: Option<&str>,
        principal: &str,
    ) -> Result<Value> {
        let args: PrepareArgs = serde_json::from_value(payload)?;
        let goal = args.goal.trim();
        if goal.is_empty() || goal.chars().count() > 8000 {
            return Err(invalid("Invalid coding goal"));
        }
        let correlation = correlation
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("Missing request correlation"))?;
        let installed = self.registry.installed_ids();
        let adapter = match args.adapter.as_deref() {
            Some(id) if ADAPTERS.contains(&id) && installed.iter().any(|a| a == id) => id,
            Some(_) => return Err(invalid("Requested coding adapter is unavailable")),
            None => ADAPTERS
                .iter()
                .copied()
                .find(|id| installed.iter().any(|a| a == id))
                .ok_or_else(|| invalid("No supported coding adapter is installed"))?,
        };
        // One proposal per turn, including retries after process restart. Different goals
        // under the same correlation cannot silently replace the approved proposal.
        let session_id = format!(
            "cp_{:x}",
            Sha256::digest(serde_json::to_vec(&(principal, correlation))?)
        );
        let session_dir = self.sessions.join(&session_id);
        let workspace = self.workspace.to_string_lossy();
        let plan = CodingSessionPlan::new(adapter, goal, &workspace);
        let mut card = plan
            .card
            .as_ref()
            .map(serde_json::to_value)
            .transpose()?
            .unwrap_or_else(|| json!({}));
        card["requesting_principal"] = json!(principal);
        std::fs::create_dir_all(&self.sessions)?;
        let approval = match std::fs::create_dir(&session_dir) {
            Ok(()) => store::create_planned_start_session_from(
                &self.sessions,
                &session_id,
                adapter,
                goal,
                &workspace,
                Some(correlation),
                "",
                Some(card),
            )?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing = read_session(&self.sessions, &session_id)?;
                let pending = &existing["pending_approval"];
                if existing["status"] != "planned"
                    || pending["adapter"] != adapter
                    || pending["goal"] != goal
                    || pending["workspace_root"] != workspace.as_ref()
                    || session_dir.join("start-approval.consumed").exists()
                {
                    return Err(invalid(
                        "This request already has a different or consumed coding proposal",
                    ));
                }
                pending.clone()
            }
            Err(e) => return Err(e.into()),
        };
        let output = json!({"schema_id":"elaina.coding_agent.pre_start_plan","schema_version":"0.1",
            "event":"coding_agent_plan_pending","status":"pending_approval","session_id":session_id,
            "plan":plan,"pending_approval":approval});
        self.event_bus.emit_object(
            crate::interface::ObjectEvent::new(
                crate::interface::new_protocol_id("evt_ca_plan"),
                ID,
                crate::interface::EventKind::StateChanged,
            )
            .with_target("ui.frontend")
            .with_correlation(correlation)
            .with_status(crate::interface::OperationStatus::Accepted)
            .with_payload(output.clone()),
        );
        Ok(output)
    }
}

impl AppObject for PrepareSessionCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}
impl Capability for PrepareSessionCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }
    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async {
            Err(invalid(
                "Prepare must pass through governed command dispatch",
            ))
        })
    }
}
impl CommandHandler for PrepareSessionCapability {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let output = self.prepare_for_principal(
                command.payload.clone(),
                command.correlation_id.as_deref(),
                &command.source,
            )?;
            Ok(CommandResult::finished(&command, output))
        })
    }
}

fn invalid(message: &str) -> AppError {
    AppError::Other(message.into())
}

fn read_session(dir: &Path, id: &str) -> Result<Value> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(invalid("Invalid session ID"));
    }
    Ok(serde_json::from_str(&std::fs::read_to_string(
        dir.join(id).join("session.json"),
    )?)?)
}

/// Validate before consuming approval, then persist consumption before any side effect.
/// The create_new marker survives restart and arbitrates concurrent approve/deny calls.
pub(super) async fn approve_start(
    registry: &AdapterRegistry,
    sessions: &Path,
    payload: &Value,
    enable_worktree: bool,
) -> Result<Value> {
    let id = payload["session_id"]
        .as_str()
        .ok_or_else(|| invalid("Missing session ID"))?;
    let mut session = read_session(sessions, id)?;
    let pending = session["pending_approval"].clone();
    if session["status"] != "planned"
        || pending["action_kind"] != "start_session"
        || pending["session_id"] != id
        || pending["approval_id"] != payload["approval_id"]
    {
        return Err(invalid(
            "Approval is missing, stale or does not match the stored plan",
        ));
    }
    for key in ["adapter", "goal", "workspace_root", "action_kind"] {
        for proposed in [
            payload.get(key),
            payload.get("context").and_then(|v| v.get(key)),
        ]
        .into_iter()
        .flatten()
        {
            if proposed != &pending[key] {
                return Err(invalid("Approval payload conflicts with stored plan"));
            }
        }
    }
    let granted = payload["granted"]
        .as_bool()
        .ok_or_else(|| invalid("Approval decision must be boolean"))?;
    let adapter = pending["adapter"]
        .as_str()
        .ok_or_else(|| invalid("Missing stored adapter"))?;
    let goal = pending["goal"]
        .as_str()
        .ok_or_else(|| invalid("Missing stored goal"))?;
    let workspace = pending["workspace_root"]
        .as_str()
        .ok_or_else(|| invalid("Missing stored workspace"))?;
    let _claim = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(sessions.join(id).join("start-approval.consumed"))?;
    if !granted {
        store::record_approval_decision_from(sessions, id, false, "start_session", "rejected")?;
        return Ok(
            json!({"session_id":id,"approval_id":pending["approval_id"],"granted":false,"action_kind":"start_session","action_status":"rejected"}),
        );
    }
    session["pending_approval"] = Value::Null;
    session["status"] = json!("starting");
    std::fs::write(
        sessions.join(id).join("session.json"),
        serde_json::to_vec_pretty(&session)?,
    )?;
    let result = runner::start_session_with_id_from(
        registry,
        adapter,
        goal,
        workspace,
        session["user_request_id"].as_str(),
        enable_worktree,
        Some(id),
        sessions,
    )
    .await;
    match result {
        Ok(snapshot) => Ok(
            json!({"session_id":id,"approval_id":pending["approval_id"],"granted":true,
            "action_kind":"start_session","action_status":if snapshot.status == "failed" { "action_failed" } else { "started" },"snapshot":snapshot}),
        ),
        Err(e) => {
            store::record_approval_decision_from(
                sessions,
                id,
                true,
                "start_session",
                "action_failed",
            )?;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::coding_agent::fake::FakeAdapter;
    use crate::interface::coding_adapter::{
        CodingAgentMessage, CodingAgentStartRequest, CodingSessionSnapshot, CodingToolAdapter,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct RecordingAdapter {
        inner: FakeAdapter,
        starts: AtomicUsize,
    }
    impl AppObject for RecordingAdapter {
        fn metadata(&self) -> &ObjectMetadata {
            self.inner.metadata()
        }
    }
    impl CodingToolAdapter for RecordingAdapter {
        fn adapter_id(&self) -> &str {
            "codex"
        }
        fn is_installed(&self) -> bool {
            true
        }
        fn capabilities(&self) -> Vec<String> {
            self.inner.capabilities()
        }
        fn start_session<'a>(
            &'a self,
            request: CodingAgentStartRequest,
        ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
            self.starts.fetch_add(1, Ordering::SeqCst);
            self.inner.start_session(request)
        }
        fn send_message<'a>(
            &'a self,
            id: &'a str,
            message: CodingAgentMessage,
        ) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
            self.inner.send_message(id, message)
        }
        fn read_status<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<CodingSessionSnapshot>> {
            self.inner.read_status(id)
        }
        fn cancel_session<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<()>> {
            self.inner.cancel_session(id)
        }
    }
    fn fixture() -> (PrepareSessionCapability, Arc<RecordingAdapter>, PathBuf) {
        let root = std::env::temp_dir().join(crate::interface::new_protocol_id("prepare_test"));
        let sessions = root.join("sessions");
        let adapter = Arc::new(RecordingAdapter {
            inner: FakeAdapter::new(sessions.clone()),
            starts: AtomicUsize::new(0),
        });
        let registry = Arc::new(AdapterRegistry::new());
        registry.register(adapter.clone()).unwrap();
        let (bus, _) = EventBus::new(64);
        (
            PrepareSessionCapability::with_roots(registry, bus, root.clone(), sessions),
            adapter,
            root,
        )
    }
    fn decision(plan: &Value, granted: bool) -> Value {
        json!({"session_id":plan["session_id"],"approval_id":plan["pending_approval"]["approval_id"],"action_kind":"start_session","granted":granted})
    }
    #[tokio::test]
    async fn prepare_reload_approve_and_duplicate_do_not_repeat_execution() {
        let (cap, adapter, root) = fixture();
        let plan = cap
            .prepare(json!({"goal":"Fix the parser"}), Some("turn-a"))
            .unwrap();
        assert_eq!(
            plan["session_id"],
            cap.prepare(json!({"goal":"Fix the parser"}), Some("turn-a"))
                .unwrap()["session_id"]
        );
        assert_eq!(adapter.starts.load(Ordering::SeqCst), 0);
        assert!(!cap
            .sessions
            .join(plan["session_id"].as_str().unwrap())
            .join("worktree")
            .exists());
        assert!(cap
            .prepare(json!({"goal":"Different task"}), Some("turn-a"))
            .is_err());
        let input = decision(&plan, true);
        let (a, b) = tokio::join!(
            approve_start(&cap.registry, &cap.sessions, &input, false),
            approve_start(&cap.registry, &cap.sessions, &input, false)
        );
        assert_ne!(a.is_ok(), b.is_ok());
        assert_eq!(adapter.starts.load(Ordering::SeqCst), 1);
        assert!(approve_start(&cap.registry, &cap.sessions, &input, false)
            .await
            .is_err());
        assert!(cap
            .prepare(json!({"goal":"Fix the parser"}), Some("turn-a"))
            .is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[tokio::test]
    async fn tampering_rejection_and_stale_approval_never_start() {
        let (cap, adapter, root) = fixture();
        let plan = cap
            .prepare(
                json!({"goal":"Fix parser","adapter":"codex"}),
                Some("turn-b"),
            )
            .unwrap();
        let input = decision(&plan, true);
        for (key, value) in [
            ("workspace_root", "C:/other"),
            ("goal", "Other task"),
            ("adapter", "fake"),
            ("approval_id", "forged"),
            ("action_kind", "commit"),
        ] {
            let mut bad = input.clone();
            bad[key] = json!(value);
            assert!(
                approve_start(&cap.registry, &cap.sessions, &bad, false)
                    .await
                    .is_err(),
                "{key}"
            );
        }
        let mut nested = input.clone();
        nested["context"] = json!({"workspace_root":"elsewhere"});
        assert!(approve_start(&cap.registry, &cap.sessions, &nested, false)
            .await
            .is_err());
        approve_start(&cap.registry, &cap.sessions, &decision(&plan, false), false)
            .await
            .unwrap();
        assert!(approve_start(&cap.registry, &cap.sessions, &input, false)
            .await
            .is_err());
        assert_eq!(adapter.starts.load(Ordering::SeqCst), 0);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn prepare_rejects_bad_parameters_and_missing_identity() {
        let (cap, adapter, root) = fixture();
        for payload in [
            json!({"goal":""}),
            json!({"goal":"a","workspace_root":"elsewhere"}),
            json!({"goal":"a","adapter":"fake"}),
            json!({"goal":"a","adapter":"claude_code"}),
            json!({"goal":42}),
        ] {
            assert!(cap.prepare(payload, Some("turn-c")).is_err());
        }
        assert!(cap.prepare(json!({"goal":"Fix parser"}), None).is_err());
        assert_eq!(adapter.starts.load(Ordering::SeqCst), 0);
        assert!(!root.exists());
    }
}
