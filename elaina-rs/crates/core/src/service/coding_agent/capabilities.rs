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
    Capability, CapabilityDescriptor, CapabilityInput, CapabilityOutput, CapabilityKind,
};
use crate::interface::command::{AppCommand, CommandHandler, CommandResult};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::Result;

use super::adapter_registry::AdapterRegistry;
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
                "Start a coding-agent session through a registered adapter (fake, codex, or claude_code).",
                json!({
                    "type": "object",
                    "required": ["adapter", "goal"],
                    "properties": {
                        "adapter": { "type": "string", "description": "Adapter label: fake, codex, claude_code." },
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
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let adapter_id = payload_str_from_app(&command, "adapter").unwrap_or("fake");
            let goal = payload_str_from_app(&command, "goal").unwrap_or("");
            let workspace_root = payload_str_from_app(&command, "workspace_root")
                .unwrap_or(".");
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
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let adapter_id = payload_str_from_app(&command, "adapter").unwrap_or("fake");
            let session_id = payload_str_from_app(&command, "session_id").unwrap_or("");
            let text = payload_str_from_app(&command, "text").unwrap_or("");

            let snap = runner::send_message(
                &self.adapter_registry,
                adapter_id,
                session_id,
                text,
            )
            .await?;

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
                    "event": "coding_agent_message_sent",
                    "session_id": session_id,
                    "adapter": adapter_id,
                    "text": text,
                })),
            );

            Ok(CommandResult::finished(
                &command,
                serde_json::json!({
                    "session_id": snap.session_id,
                    "adapter": snap.adapter,
                    "status": snap.status,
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
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let adapter_id = payload_str_from_app(&command, "adapter").unwrap_or("fake");
            let session_id = payload_str_from_app(&command, "session_id").unwrap_or("");

            runner::cancel_session(
                &self.adapter_registry,
                adapter_id,
                session_id,
            )
            .await?;

            let correlation_id = command.correlation_id.as_deref().unwrap_or("");
            let event = events::session_cancelled_event(session_id, adapter_id, correlation_id, &command.id);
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
