//! Read-only coding-agent capability descriptors (Phase 1).
//!
//! These are thin capability wrappers that expose session state through the
//! object protocol. They do not start processes, mutate git, or approve steps.
//!
//!   capability.coding_agent_read_status
//!   capability.coding_agent_read_log_tail

use futures::future::BoxFuture;
use serde_json::{json, Value};

use crate::interface::capability::{
    Capability, CapabilityDescriptor, CapabilityInput, CapabilityOutput, CapabilityKind,
};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::Result;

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
