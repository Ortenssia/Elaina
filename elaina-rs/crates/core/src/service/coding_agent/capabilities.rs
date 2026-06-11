//! Coding-agent capability descriptors (Phase 1 read + Slice A write).
//!
//! Read-only:
//!   capability.coding_agent_read_status
//!   capability.coding_agent_read_log_tail
//!
//! Write (Slice A — dual-role Capability + CommandHandler):
//!   capability.coding_agent_start_session
//!   capability.coding_agent_send_message
//!   capability.coding_agent_cancel_session

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{json, Value};

use crate::interface::bus::EventBus;
use crate::interface::capability::{
    Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
};
use crate::interface::command::{AppCommand, CommandHandler, CommandResult};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::Result;

use super::adapter_registry::AdapterRegistry;
use super::approval;
use super::events;
use super::runner;
use super::store;

// ── helpers ────────────────────────────────────────────────────────

fn descriptor_for(
    id: &str,
    kind: &str,
    name: &str,
    description: &str,
    input_schema: Value,
    output_schema: Value,
) -> CapabilityDescriptor {
    CapabilityDescriptor {
        id: id.into(),
        kind: CapabilityKind::Custom(kind.into()),
        name: name.into(),
        input_schema,
        output_schema,
        description: description.into(),
        extra: json!({
            "source": "system.coding_agent",
            "sensitivity": "safe",
            "owner_layer": "service",
            "owner_path": "service/coding_agent",
            "ui_category": "coding",
            "agent_usable": false,
            "dialogue_routable": true,
            "mobile_requestable": true,
            "requires_grant": false,
            "execution_model": "sync"
        }),
    }
}

// ── capability.coding_agent_read_status ─────────────────────────────

pub struct ReadStatusCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl ReadStatusCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_read_status",
                ObjectType::Capability,
                "Read Coding Agent Session Status",
            ),
            descriptor: descriptor_for(
                "capability.coding_agent_read_status",
                "coding_agent",
                "Read Session Status",
                "Returns the status and metadata of one or all coding-agent sessions.",
                json!({
                    "type": "object",
                    "properties": {
                        "session_id": {
                            "type": "string",
                            "description": "Optional session ID; omit to list all sessions."
                        },
                        "include_archived": {
                            "type": "boolean",
                            "description": "Include archived sessions (default false)."
                        }
                    },
                    "additionalProperties": false
                }),
                json!({
                    "type": "object",
                    "properties": {
                        "version": { "type": "string" },
                        "enabled": { "type": "boolean" },
                        "sessions": {},
                        "total": { "type": "integer" },
                        "diagnostics": {}
                    }
                }),
            ),
        }
    }
}

impl Default for ReadStatusCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for ReadStatusCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for ReadStatusCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let include_archived = input
                .payload
                .get("include_archived")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            // If a specific session_id is requested, return that session.
            if let Some(id) = input
                .payload
                .get("session_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                let detail = store::get_session(id);
                return Ok(CapabilityOutput {
                    payload: serde_json::to_value(&detail).unwrap_or_default(),
                    artifacts: vec![],
                });
            }

            // Otherwise list all sessions.
            let list = store::list_sessions(include_archived);
            Ok(CapabilityOutput {
                payload: serde_json::to_value(&list).unwrap_or_default(),
                artifacts: vec![],
            })
        })
    }
}

// ── capability.coding_agent_read_log_tail ───────────────────────────

pub struct ReadLogTailCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl ReadLogTailCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_read_log_tail",
                ObjectType::Capability,
                "Read Coding Agent Log Tail",
            ),
            descriptor: descriptor_for(
                "capability.coding_agent_read_log_tail",
                "coding_agent",
                "Read Log Tail",
                "Returns the tail of a coding-agent session log by session ID.",
                json!({
                    "type": "object",
                    "required": ["session_id"],
                    "properties": {
                        "session_id": {
                            "type": "string",
                            "description": "The coding-agent session ID."
                        },
                        "max_bytes": {
                            "type": "integer",
                            "description": "Max bytes to return; defaults to 12288."
                        }
                    },
                    "additionalProperties": false
                }),
                json!({
                    "type": "object",
                    "properties": {
                        "version": { "type": "string" },
                        "session": {},
                        "log_tail": { "type": "string" },
                        "diagnostics": {}
                    }
                }),
            ),
        }
    }
}

impl Default for ReadLogTailCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for ReadLogTailCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for ReadLogTailCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let session_id = input
                .payload
                .get("session_id")
                .and_then(Value::as_str)
                .unwrap_or("");

            if session_id.is_empty() {
                return Ok(CapabilityOutput {
                    payload: json!({
                        "version": "coding-agent-session-v1",
                        "session": null,
                        "log_tail": null,
                        "diagnostics": ["session_id is required"]
                    }),
                    artifacts: vec![],
                });
            }

            let detail = store::get_session(session_id);
            Ok(CapabilityOutput {
                payload: serde_json::to_value(&detail).unwrap_or_default(),
                artifacts: vec![],
            })
        })
    }
}

// ── helpers for write capabilities ───────────────────────────────────

fn write_descriptor(
    id: &str,
    name: &str,
    description: &str,
    input_schema: Value,
) -> CapabilityDescriptor {
    CapabilityDescriptor {
        id: id.into(),
        kind: CapabilityKind::Custom("coding_agent".into()),
        name: name.into(),
        input_schema,
        output_schema: json!({
            "type": "object",
            "properties": {
                "session_id": { "type": "string" },
                "adapter": { "type": "string" },
                "status": { "type": "string" },
                "log_path": { "type": "string" }
            }
        }),
        description: description.into(),
        extra: json!({
            "source": "system.coding_agent",
            "sensitivity": "dangerous",
            "owner_layer": "service",
            "owner_path": "service/coding_agent",
            "ui_category": "coding",
            "agent_usable": false,
            "dialogue_routable": true,
            "mobile_requestable": true,
            "requires_grant": true,
            "execution_model": "async_session"
        }),
    }
}

fn payload_str_from_app<'a>(cmd: &'a AppCommand, key: &str) -> Option<&'a str> {
    cmd.payload.get(key).and_then(Value::as_str)
}

// ── capability.coding_agent_start_session ────────────────────────────

pub struct StartSessionCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    adapter_registry: Arc<AdapterRegistry>,
    event_bus: EventBus,
}

impl StartSessionCapability {
    pub fn new(adapter_registry: Arc<AdapterRegistry>, event_bus: EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_start_session",
                ObjectType::Capability,
                "Start Coding Agent Session",
            ),
            descriptor: write_descriptor(
                "capability.coding_agent_start_session",
                "Start Session",
                "Start a coding-agent session through a registered adapter (fake, codex, claude_code, or mcp).",
                json!({
                    "type": "object",
                    "required": ["adapter", "goal"],
                    "properties": {
                        "adapter": { "type": "string", "description": "Adapter label: fake, codex, claude_code, mcp." },
                        "goal": { "type": "string", "description": "Human-readable goal for this session." },
                        "workspace_root": { "type": "string", "description": "Absolute path to the repository root." },
                        "approval_policy": { "type": "string", "description": "ask_before_mutation (default) or auto_approve_safe." },
                        "network_required": { "type": "boolean", "description": "Whether the session may need network access." },
                        "network_purpose": { "type": "string", "description": "What network access is for." }
                    },
                    "additionalProperties": false
                }),
            ),
            adapter_registry,
            event_bus,
        }
    }
}

impl AppObject for StartSessionCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl Capability for StartSessionCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            // Plain Capability::execute is not the primary path for async sessions.
            // The runtime dispatches through CommandHandler instead.
            Ok(CapabilityOutput {
                payload: json!({"error": "Use AppRuntime::dispatch with CommandHandler for async sessions"}),
                artifacts: vec![],
            })
        })
    }
}

impl CommandHandler for StartSessionCapability {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let adapter_id = payload_str_from_app(&command, "adapter").unwrap_or("fake");
            let goal = payload_str_from_app(&command, "goal").unwrap_or("");
            let workspace_root = payload_str_from_app(&command, "workspace_root").unwrap_or(".");
            let correlation_id = command.correlation_id.as_deref().unwrap_or("");

            let snap = runner::start_session(
                &self.adapter_registry,
                adapter_id,
                goal,
                workspace_root,
                Some(correlation_id),
                true, // enable_worktree
            )
            .await?;

            // Emit started event
            let event = events::session_started_event(&snap, &command.id, correlation_id);
            self.event_bus.emit_object(event);

            // Emit terminal event if immediate failure
            if snap.status == "failed" {
                let fail_event = events::session_failed_event(&snap, correlation_id, &command.id);
                self.event_bus.emit_object(fail_event);
            }

            Ok(CommandResult::accepted(&command))
        })
    }
}

// ── capability.coding_agent_send_message ─────────────────────────────

pub struct SendMessageCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    adapter_registry: Arc<AdapterRegistry>,
    event_bus: EventBus,
}

impl SendMessageCapability {
    pub fn new(adapter_registry: Arc<AdapterRegistry>, event_bus: EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_send_message",
                ObjectType::Capability,
                "Send Message to Coding Agent Session",
            ),
            descriptor: write_descriptor(
                "capability.coding_agent_send_message",
                "Send Message",
                "Send a message or instruction to a running coding-agent session.",
                json!({
                    "type": "object",
                    "required": ["session_id", "adapter", "text"],
                    "properties": {
                        "session_id": { "type": "string" },
                        "adapter": { "type": "string" },
                        "text": { "type": "string", "description": "Message text to send." }
                    },
                    "additionalProperties": false
                }),
            ),
            adapter_registry,
            event_bus,
        }
    }
}

impl AppObject for SendMessageCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl Capability for SendMessageCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            Ok(CapabilityOutput {
                payload: json!({"error": "Use AppRuntime::dispatch with CommandHandler for async sessions"}),
                artifacts: vec![],
            })
        })
    }
}

impl CommandHandler for SendMessageCapability {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let adapter_id = payload_str_from_app(&command, "adapter").unwrap_or("fake");
            let session_id = payload_str_from_app(&command, "session_id").unwrap_or("");
            let text = payload_str_from_app(&command, "text").unwrap_or("");

            let snap =
                runner::send_message(&self.adapter_registry, adapter_id, session_id, text).await?;
            let control_result = snap.last_control_result.clone();
            let event_name = control_result
                .as_ref()
                .and_then(|value| value.get("kind"))
                .and_then(serde_json::Value::as_str)
                .map(|kind| {
                    if kind == "unsupported_control" {
                        "coding_agent_message_unsupported"
                    } else {
                        "coding_agent_message_sent"
                    }
                })
                .unwrap_or("coding_agent_message_sent");

            // Emit a simple message-delta event
            self.event_bus.emit_object(
                crate::interface::ObjectEvent::new(
                    crate::interface::new_protocol_id("evt"),
                    "service.coding_agent",
                    crate::interface::EventKind::OutputDelta,
                )
                .with_target("ui.frontend")
                .with_correlation(command.correlation_id.as_deref().unwrap_or(""))
                .with_causation(&command.id)
                .with_status(crate::interface::OperationStatus::Delta)
                .with_payload(serde_json::json!({
                    "event": event_name,
                    "session_id": session_id,
                    "adapter": adapter_id,
                    "text": text,
                    "control_result": control_result,
                })),
            );

            Ok(CommandResult::finished(
                &command,
                serde_json::json!({
                    "session_id": snap.session_id,
                    "adapter": snap.adapter,
                    "status": snap.status,
                    "control_result": snap.last_control_result,
                }),
            ))
        })
    }
}

// ── capability.coding_agent_cancel_session ───────────────────────────

pub struct CancelSessionCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    adapter_registry: Arc<AdapterRegistry>,
    event_bus: EventBus,
}

impl CancelSessionCapability {
    pub fn new(adapter_registry: Arc<AdapterRegistry>, event_bus: EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_cancel_session",
                ObjectType::Capability,
                "Cancel Coding Agent Session",
            ),
            descriptor: write_descriptor(
                "capability.coding_agent_cancel_session",
                "Cancel Session",
                "Cancel a running coding-agent session and terminate its process tree.",
                json!({
                    "type": "object",
                    "required": ["session_id", "adapter"],
                    "properties": {
                        "session_id": { "type": "string" },
                        "adapter": { "type": "string" }
                    },
                    "additionalProperties": false
                }),
            ),
            adapter_registry,
            event_bus,
        }
    }
}

impl AppObject for CancelSessionCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl Capability for CancelSessionCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            Ok(CapabilityOutput {
                payload: json!({"error": "Use AppRuntime::dispatch with CommandHandler for async sessions"}),
                artifacts: vec![],
            })
        })
    }
}

impl CommandHandler for CancelSessionCapability {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let adapter_id = payload_str_from_app(&command, "adapter").unwrap_or("fake");
            let session_id = payload_str_from_app(&command, "session_id").unwrap_or("");

            runner::cancel_session(&self.adapter_registry, adapter_id, session_id).await?;

            let correlation_id = command.correlation_id.as_deref().unwrap_or("");
            let event = events::session_cancelled_event(
                session_id,
                adapter_id,
                correlation_id,
                &command.id,
            );
            self.event_bus.emit_object(event);

            Ok(CommandResult::finished(
                &command,
                serde_json::json!({
                    "session_id": session_id,
                    "adapter": adapter_id,
                    "status": "cancelled",
                }),
            ))
        })
    }
}

// ── Slice D: collect_diff ───────────────────────────────────────────

pub struct CollectDiffCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl CollectDiffCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_collect_diff",
                ObjectType::Capability,
                "Collect Coding Session Diff",
            ),
            descriptor: descriptor_for(
                "capability.coding_agent_collect_diff",
                "coding_agent",
                "Collect Diff",
                "Collect the git diff and changed-file list from a session worktree.",
                json!({
                    "type": "object",
                    "required": ["session_id"],
                    "properties": {
                        "session_id": { "type": "string" }
                    },
                    "additionalProperties": false
                }),
                json!({
                    "type": "object",
                    "properties": {
                        "changed_files": {},
                        "diff_text": { "type": "string" },
                        "diff_truncated": { "type": "boolean" },
                        "file_count": { "type": "integer" }
                    }
                }),
            ),
        }
    }
}

impl Default for CollectDiffCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for CollectDiffCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for CollectDiffCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let session_id = input
                .payload
                .get("session_id")
                .and_then(Value::as_str)
                .unwrap_or("");

            if session_id.is_empty() {
                return Ok(CapabilityOutput {
                    payload: json!({"error": "session_id is required"}),
                    artifacts: vec![],
                });
            }

            let sessions_dir = store::sessions_dir();
            let worktree = sessions_dir.join(session_id).join("worktree");
            let summary =
                crate::infra::coding_agent::diff::collect_diff(&worktree).unwrap_or_else(|_| {
                    crate::infra::coding_agent::diff::DiffSummary {
                        changed_files: vec![],
                        diff_text: String::new(),
                        diff_truncated: false,
                        file_count: 0,
                        shortstat: None,
                    }
                });

            if summary.file_count > 0 {
                let approval_kind = approval::ApprovalKind::Commit;
                let approval = json!({
                    "schema_id": "elaina.coding_agent.approval_request",
                    "schema_version": "0.1",
                    "approval_id": format!(
                        "{}:commit:{}",
                        session_id,
                        chrono::Utc::now().format("%Y%m%d_%H%M%S")
                    ),
                    "session_id": session_id,
                    "kind": "commit",
                    "action_kind": "commit",
                    "risk": approval::risk_level(&approval_kind),
                    "summary": format!(
                        "Review and commit {} changed coding-agent file(s)",
                        summary.file_count
                    ),
                    "requires_user_confirmation": approval::requires_user_confirmation(&approval_kind),
                    "context": {
                        "changed_files": summary.changed_files.clone(),
                        "file_count": summary.file_count,
                        "shortstat": summary.shortstat.clone(),
                        "diff_truncated": summary.diff_truncated
                    },
                });
                if let Err(e) = store::set_pending_approval(session_id, approval) {
                    tracing::warn!(
                        "Failed to persist pending approval for coding session {}: {}",
                        session_id,
                        e
                    );
                }
            }

            Ok(CapabilityOutput {
                payload: serde_json::to_value(&summary).unwrap_or_default(),
                artifacts: vec![],
            })
        })
    }
}

// ── Slice D: collect_artifacts ──────────────────────────────────────

pub struct CollectArtifactsCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl CollectArtifactsCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_collect_artifacts",
                ObjectType::Capability,
                "Collect Coding Session Artifacts",
            ),
            descriptor: descriptor_for(
                "capability.coding_agent_collect_artifacts",
                "coding_agent",
                "Collect Artifacts",
                "List generated artifact filenames from a session.",
                json!({
                    "type": "object",
                    "required": ["session_id"],
                    "properties": {
                        "session_id": { "type": "string" }
                    },
                    "additionalProperties": false
                }),
                json!({
                    "type": "object",
                    "properties": {
                        "artifacts": {}
                    }
                }),
            ),
        }
    }
}

impl Default for CollectArtifactsCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for CollectArtifactsCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for CollectArtifactsCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let session_id = input
                .payload
                .get("session_id")
                .and_then(Value::as_str)
                .unwrap_or("");

            let sessions_dir = store::sessions_dir();
            let artifacts =
                crate::infra::coding_agent::diff::collect_artifacts(&sessions_dir, session_id);

            Ok(CapabilityOutput {
                payload: json!({ "artifacts": artifacts }),
                artifacts: vec![],
            })
        })
    }
}

// ── Slice D: approve_step ───────────────────────────────────────────

pub struct ApproveStepCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    _adapter_registry: Arc<AdapterRegistry>,
    event_bus: EventBus,
}

impl ApproveStepCapability {
    pub fn new(adapter_registry: Arc<AdapterRegistry>, event_bus: EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_approve_step",
                ObjectType::Capability,
                "Approve Coding Agent Step",
            ),
            descriptor: write_descriptor(
                "capability.coding_agent_approve_step",
                "Approve Step",
                "Approve or deny a pending coding-agent approval step.",
                json!({
                    "type": "object",
                    "required": ["session_id", "adapter", "approval_id", "granted"],
                    "properties": {
                        "session_id": { "type": "string" },
                        "adapter": { "type": "string" },
                        "approval_id": { "type": "string" },
                        "granted": { "type": "boolean" },
                        "note": { "type": "string" }
                    },
                    "additionalProperties": false
                }),
            ),
            _adapter_registry: adapter_registry,
            event_bus,
        }
    }
}

impl AppObject for ApproveStepCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl Capability for ApproveStepCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            Ok(CapabilityOutput {
                payload: json!({"error": "Use AppRuntime::dispatch with CommandHandler"}),
                artifacts: vec![],
            })
        })
    }
}

impl CommandHandler for ApproveStepCapability {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let session_id = payload_str_from_app(&command, "session_id").unwrap_or("");
            let approval_id = payload_str_from_app(&command, "approval_id").unwrap_or("");
            let granted = command
                .payload
                .get("granted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let action_kind_str =
                payload_str_from_app(&command, "action_kind").unwrap_or("dangerous_command");

            // Parse action kind.
            let action_kind = parse_approval_kind(action_kind_str);

            // Validate: approval must be for this session.
            let req = approval::ApprovalRequest {
                approval_id: approval_id.into(),
                kind: action_kind.clone(),
                risk: approval::risk_level(&action_kind).into(),
                summary: format!("User-approved action: {:?}", action_kind),
                requires_user_confirmation: approval::requires_user_confirmation(&action_kind),
                session_id: session_id.into(),
                context: command.payload.get("context").cloned(),
            };

            if !approval::validate_approval_belongs_to_session(&req, session_id) {
                return Ok(CommandResult::failed(
                    &command,
                    crate::interface::ProtocolError::new(
                        crate::interface::ProtocolErrorKind::PermissionDenied,
                        "APPROVAL_MISMATCH",
                        "Approval does not belong to this session",
                    ),
                ));
            }

            // Emit audit event for the approval decision.
            let correlation_id = command.correlation_id.as_deref().unwrap_or("");
            self.event_bus.emit_object(
                crate::interface::ObjectEvent::new(
                    crate::interface::new_protocol_id("sec"),
                    "service.coding_agent",
                    crate::interface::EventKind::SecurityAudit,
                )
                .with_target("ui.frontend")
                .with_correlation(correlation_id)
                .with_causation(&command.id)
                .with_status(if granted {
                    crate::interface::OperationStatus::Finished
                } else {
                    crate::interface::OperationStatus::Failed
                })
                .with_payload(serde_json::json!({
                    "event": "coding_agent_approval",
                    "session_id": session_id,
                    "approval_id": approval_id,
                    "granted": granted,
                })),
            );

            // Execute the typed action if granted.
            let mut action_status = "confirmed";
            let sessions_dir = store::sessions_dir();
            let workspace_root_val =
                payload_str_from_app(&command, "workspace_root").unwrap_or(".");

            if action_kind == approval::ApprovalKind::StartSession {
                if granted {
                    let context = command.payload.get("context").cloned().unwrap_or_default();
                    let adapter = payload_str_from_app(&command, "adapter")
                        .or_else(|| context.get("adapter").and_then(Value::as_str))
                        .unwrap_or("fake");
                    let goal = context
                        .get("goal")
                        .and_then(Value::as_str)
                        .or_else(|| payload_str_from_app(&command, "goal"))
                        .unwrap_or("Coding task");
                    let workspace_root = context
                        .get("workspace_root")
                        .and_then(Value::as_str)
                        .unwrap_or(workspace_root_val);

                    let snap = runner::start_session_with_id(
                        &self._adapter_registry,
                        adapter,
                        goal,
                        workspace_root,
                        Some(correlation_id),
                        true,
                        Some(session_id),
                    )
                    .await?;

                    let started_event =
                        events::session_started_event(&snap, &command.id, correlation_id);
                    self.event_bus.emit_object(started_event);
                    if snap.status == "failed" {
                        let failed_event =
                            events::session_failed_event(&snap, correlation_id, &command.id);
                        self.event_bus.emit_object(failed_event);
                        action_status = "action_failed";
                    } else {
                        action_status = "started";
                    }
                } else {
                    action_status = "rejected";
                    store::record_approval_decision(
                        session_id,
                        false,
                        action_kind_str,
                        action_status,
                    )?;
                }

                return Ok(CommandResult::finished(
                    &command,
                    serde_json::json!({
                        "session_id": session_id,
                        "approval_id": approval_id,
                        "granted": granted,
                        "action_kind": action_kind_str,
                        "action_status": action_status,
                    }),
                ));
            }

            if granted {
                let dep_context = command.payload.get("context").cloned();
                let action_result = execute_approval_action(
                    &action_kind,
                    &session_id,
                    workspace_root_val,
                    &sessions_dir,
                    dep_context,
                )
                .await;
                if let Err(ref e) = action_result {
                    action_status = "action_failed";
                    tracing::warn!(
                        "Approval action {:?} for session {} failed: {}",
                        action_kind,
                        session_id,
                        e
                    );
                }
            }
            store::record_approval_decision(session_id, granted, action_kind_str, action_status)?;

            Ok(CommandResult::finished(
                &command,
                serde_json::json!({
                    "session_id": session_id,
                    "approval_id": approval_id,
                    "granted": granted,
                    "action_kind": action_kind_str,
                    "action_status": action_status,
                }),
            ))
        })
    }
}

/// Parse an action kind string into an ApprovalKind.
fn parse_approval_kind(raw: &str) -> approval::ApprovalKind {
    match raw {
        "start_session" => approval::ApprovalKind::StartSession,
        "merge_to_base" => approval::ApprovalKind::MergeToBase,
        "commit" => approval::ApprovalKind::Commit,
        "push" => approval::ApprovalKind::Push,
        "reset" => approval::ApprovalKind::Reset,
        "delete" => approval::ApprovalKind::Delete,
        "dependency_install" => approval::ApprovalKind::DependencyInstall,
        _ => approval::ApprovalKind::DangerousCommand,
    }
}

/// Execute a typed approval action against the session worktree.
///
/// For MergeToBase/Commit/Push/Reset, operations target the isolated session
/// worktree at `sessions_dir/<session_id>/worktree`, NOT the main repository.
/// For DependencyInstall and DangerousCommand, when `context` carries a
/// concrete `command` string, the command is executed asynchronously through
/// `spawn_logged_command` in the worktree directory.
async fn execute_approval_action(
    kind: &approval::ApprovalKind,
    session_id: &str,
    workspace_root: &str,
    sessions_dir: &std::path::Path,
    context: Option<Value>,
) -> crate::Result<()> {
    // Resolve the git working directory: prefer the isolated worktree.
    let worktree_path = sessions_dir.join(session_id).join("worktree");
    let git_cwd: &std::path::Path = if worktree_path.exists() {
        &worktree_path
    } else {
        std::path::Path::new(workspace_root)
    };
    let git_cwd_str = git_cwd.to_string_lossy();

    match kind {
        // StartSession is handled by the caller (handle_command returns early
        // before reaching execute_approval_action). This arm is unreachable.
        approval::ApprovalKind::StartSession => Ok(()),
        approval::ApprovalKind::MergeToBase => {
            // Merge the worktree branch back into the base branch.
            // The base repo is workspace_root, the worktree is git_cwd.
            // First, get the worktree's branch name so we can merge it.
            let branch_output = std::process::Command::new("git")
                .args(["-C", &git_cwd_str, "rev-parse", "--abbrev-ref", "HEAD"])
                .output()
                .map_err(|e| crate::AppError::Io(e))?;
            let branch = String::from_utf8_lossy(&branch_output.stdout)
                .trim()
                .to_string();
            if branch.is_empty() || branch == "HEAD" {
                return Err(crate::AppError::Other(
                    "Cannot determine worktree branch for merge".into(),
                ));
            }
            let output = std::process::Command::new("git")
                .args(["-C", workspace_root, "merge", "--no-ff", &branch])
                .output()
                .map_err(|e| crate::AppError::Io(e))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(crate::AppError::Other(format!(
                    "git merge {branch} failed: {stderr}"
                )));
            }
            Ok(())
        }
        approval::ApprovalKind::Commit => {
            let output = std::process::Command::new("git")
                .args(["-C", &git_cwd_str, "add", "-A"])
                .output()
                .map_err(|e| crate::AppError::Io(e))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(crate::AppError::Other(format!("git add failed: {stderr}")));
            }
            let output2 = std::process::Command::new("git")
                .args([
                    "-C",
                    &git_cwd_str,
                    "commit",
                    "-m",
                    "Elaina coding session: approved changes",
                ])
                .output()
                .map_err(|e| crate::AppError::Io(e))?;
            if !output2.status.success() {
                let stderr = String::from_utf8_lossy(&output2.stderr);
                return Err(crate::AppError::Other(format!(
                    "git commit failed: {stderr}"
                )));
            }
            Ok(())
        }
        approval::ApprovalKind::Delete => {
            tracing::info!("Delete approved for session at {}", git_cwd.display());
            Ok(())
        }
        approval::ApprovalKind::Push => {
            let output = std::process::Command::new("git")
                .args(["-C", &git_cwd_str, "push", "origin", "HEAD"])
                .output()
                .map_err(|e| crate::AppError::Io(e))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(crate::AppError::Other(format!("git push failed: {stderr}")));
            }
            Ok(())
        }
        approval::ApprovalKind::Reset => {
            let output = std::process::Command::new("git")
                .args(["-C", &git_cwd_str, "reset", "--hard", "HEAD"])
                .output()
                .map_err(|e| crate::AppError::Io(e))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(crate::AppError::Other(format!(
                    "git reset failed: {stderr}"
                )));
            }
            Ok(())
        }
        approval::ApprovalKind::DependencyInstall | approval::ApprovalKind::DangerousCommand => {
            execute_dep_or_danger_command(
                session_id,
                workspace_root,
                git_cwd,
                sessions_dir,
                &context,
            )
            .await
        }
    }
}

/// Execute a dependency_install or dangerous_command in the session worktree.
async fn execute_dep_or_danger_command(
    session_id: &str,
    _workspace_root: &str,
    worktree_cwd: &std::path::Path,
    sessions_dir: &std::path::Path,
    context: &Option<Value>,
) -> crate::Result<()> {
    let command_str = context
        .as_ref()
        .and_then(|ctx| ctx.get("command"))
        .and_then(Value::as_str);

    match command_str {
        Some(cmd) if !cmd.is_empty() => {
            let session_dir = sessions_dir.join(session_id);
            let log_path = session_dir.join("logs").join("session.log");

            let parts: Vec<&str> = cmd.split_whitespace().collect();
            if parts.is_empty() {
                return Err(crate::AppError::Other(
                    "Empty command in approval context".into(),
                ));
            }
            let program = parts[0];
            let args: Vec<String> = parts[1..].iter().map(|&s| s.to_string()).collect();

            let logged = crate::infra::coding_agent::process::spawn_logged_command(
                program,
                &args,
                worktree_cwd,
                log_path,
                &[],
            )
            .await?;
            let (_exit_code, _stderr) = logged.wait().await?;
            tracing::info!(
                "Executed approved command: {cmd} in {}",
                worktree_cwd.display()
            );
            Ok(())
        }
        _ => {
            tracing::info!(
                "Approval action recorded — no concrete command in context, physical execution deferred",
            );
            Ok(())
        }
    }
}

// ── Slice D: discard_session ────────────────────────────────────────

pub struct DiscardSessionCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    _adapter_registry: Arc<AdapterRegistry>,
    event_bus: EventBus,
}

impl DiscardSessionCapability {
    pub fn new(adapter_registry: Arc<AdapterRegistry>, event_bus: EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.coding_agent_discard_session",
                ObjectType::Capability,
                "Discard Coding Agent Session",
            ),
            descriptor: write_descriptor(
                "capability.coding_agent_discard_session",
                "Discard Session",
                "Discard a coding-agent session: archive its directory and remove its worktree branch.",
                json!({
                    "type": "object",
                    "required": ["session_id", "adapter", "workspace_root"],
                    "properties": {
                        "session_id": { "type": "string" },
                        "adapter": { "type": "string" },
                        "workspace_root": { "type": "string" }
                    },
                    "additionalProperties": false
                }),
            ),
            _adapter_registry: adapter_registry,
            event_bus,
        }
    }
}

impl AppObject for DiscardSessionCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl Capability for DiscardSessionCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            Ok(CapabilityOutput {
                payload: json!({"error": "Use AppRuntime::dispatch with CommandHandler"}),
                artifacts: vec![],
            })
        })
    }
}

impl CommandHandler for DiscardSessionCapability {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let session_id = payload_str_from_app(&command, "session_id").unwrap_or("");
            let adapter_id = payload_str_from_app(&command, "adapter").unwrap_or("fake");
            let workspace_root = payload_str_from_app(&command, "workspace_root").unwrap_or(".");

            let sessions_dir = store::sessions_dir();

            // Verify the session directory is inside sessions_dir.
            let session_dir = sessions_dir.join(session_id);
            let canonical_sessions = sessions_dir
                .canonicalize()
                .unwrap_or_else(|_| sessions_dir.clone());
            let canonical_session = session_dir
                .canonicalize()
                .unwrap_or_else(|_| session_dir.clone());
            if !canonical_session.starts_with(&canonical_sessions) {
                return Ok(CommandResult::failed(
                    &command,
                    crate::interface::ProtocolError::new(
                        crate::interface::ProtocolErrorKind::PermissionDenied,
                        "PATH_REJECTED",
                        "Session path is outside the sessions root",
                    ),
                ));
            }

            // Remove the worktree and branch.
            let _ = crate::infra::coding_agent::git_worktree::remove_worktree(
                std::path::Path::new(workspace_root),
                &sessions_dir,
                session_id,
                adapter_id,
            );

            // Archive the session by writing a terminal snapshot.
            let now = chrono::Utc::now().to_rfc3339();
            if let Err(e) = std::fs::create_dir_all(&session_dir) {
                tracing::warn!("Cannot create session dir for discard: {e}");
            }
            let snap = crate::interface::coding_adapter::CodingSessionSnapshot {
                schema_version: 1,
                session_id: session_id.into(),
                adapter: adapter_id.into(),
                status: "archived".into(),
                workspace_root: workspace_root.into(),
                worktree_path: None,
                worktree_branch: None,
                task_id: None,
                plan_id: None,
                user_request_id: None,
                current_step: None,
                pending_approval: None,
                terminal_cause: Some(serde_json::json!({
                    "kind": "cancelled",
                    "recoverable": false,
                })),
                pid: None,
                exit_code: None,
                last_stderr_tail: None,
                last_control_result: None,
                started_at: None,
                updated_at: now.clone(),
                last_heartbeat: Some(now),
            };
            let _ = std::fs::write(
                session_dir.join("session.json"),
                serde_json::to_string_pretty(&snap).unwrap_or_default(),
            );

            let correlation_id = command.correlation_id.as_deref().unwrap_or("");
            let event = events::session_cancelled_event(
                session_id,
                adapter_id,
                correlation_id,
                &command.id,
            );
            self.event_bus.emit_object(event);

            Ok(CommandResult::finished(
                &command,
                serde_json::json!({
                    "session_id": session_id,
                    "adapter": adapter_id,
                    "status": "archived",
                }),
            ))
        })
    }
}
