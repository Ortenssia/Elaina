// Capability wrappers for agent tools.
//
// Each struct wraps an existing agent helper (from world_artifacts.rs or tools.rs)
// and implements the Capability trait so it can be registered in the ObjectRegistry
// and governed through the standard runtime dispatch → audit path.
//
// Phase 3A: World artifacts + TODO management (low-risk, filesystem-bounded).

use futures::future::BoxFuture;
use serde_json::{json, Value};

use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::Result;

// ── World Artifact Write ─────────────────────────────────────────────────

pub struct WorldArtifactWriteCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl WorldArtifactWriteCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.write_world_artifact",
                ObjectType::Capability,
                "Write World Artifact Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.write_world_artifact".into(),
                kind: CapabilityKind::Custom("world_artifact".into()),
                name: "Write World Artifact".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["kind", "title", "content"],
                    "properties": {
                        "kind": {
                            "type": "string",
                            "description": "Artifact kind: note, web_clip, drawing, observation, or draft."
                        },
                        "title": {
                            "type": "string",
                            "description": "Human-readable artifact title."
                        },
                        "content": {
                            "type": "string",
                            "description": "Markdown-safe artifact body."
                        },
                        "source_url": {
                            "type": "string",
                            "description": "Optional http/https source URL for web-derived artifacts."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "result": { "type": "string" }
                    }
                }),
                description: "Writes an Elaina-created action artifact under Characters/Elaina/World/Artifacts. Use this for web clips, self-written notes, drawing records, observations, and drafts; do not use it for Memora memory.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/world_artifacts",
                    "ui_category": "world",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for WorldArtifactWriteCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for WorldArtifactWriteCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for WorldArtifactWriteCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let kind = input
                .payload
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("");
            let title = input
                .payload
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("");
            let content = input
                .payload
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("");
            let source_url = input
                .payload
                .get("source_url")
                .and_then(Value::as_str);

            let result = super::world_artifacts::write_world_artifact(kind, title, content, source_url);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── World Artifact List ──────────────────────────────────────────────────

pub struct WorldArtifactListCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl WorldArtifactListCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.list_world_artifacts",
                ObjectType::Capability,
                "List World Artifacts Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.list_world_artifacts".into(),
                kind: CapabilityKind::Custom("world_artifact".into()),
                name: "List World Artifacts".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "kind": {
                            "type": "string",
                            "description": "Optional kind filter: note, web_clip, drawing, observation, or draft."
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Maximum number of artifacts to return, clamped from 1 to 100."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "result": { "type": "string" }
                    }
                }),
                description: "Lists Elaina-created action artifacts under Characters/Elaina/World/Artifacts without reading Memora memory.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/world_artifacts",
                    "ui_category": "world",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for WorldArtifactListCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for WorldArtifactListCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for WorldArtifactListCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let kind = input.payload.get("kind").and_then(Value::as_str);
            let limit = input
                .payload
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20) as usize;

            let result = super::world_artifacts::list_world_artifacts(kind, limit);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── World Artifact Read ──────────────────────────────────────────────────

pub struct WorldArtifactReadCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl WorldArtifactReadCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.read_world_artifact",
                ObjectType::Capability,
                "Read World Artifact Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.read_world_artifact".into(),
                kind: CapabilityKind::Custom("world_artifact".into()),
                name: "Read World Artifact".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["path"],
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "Path returned by write_world_artifact or list_world_artifacts, such as Artifacts/note/example.md."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "result": { "type": "string" }
                    }
                }),
                description: "Reads one Elaina-created artifact from Characters/Elaina/World/Artifacts by relative artifact path.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/world_artifacts",
                    "ui_category": "world",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for WorldArtifactReadCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for WorldArtifactReadCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for WorldArtifactReadCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let path = input
                .payload
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("");

            let result = super::world_artifacts::read_world_artifact(path);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── World Artifact Search ────────────────────────────────────────────────

pub struct WorldArtifactSearchCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl WorldArtifactSearchCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.search_world_artifacts",
                ObjectType::Capability,
                "Search World Artifacts Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.search_world_artifacts".into(),
                kind: CapabilityKind::Custom("world_artifact".into()),
                name: "Search World Artifacts".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["query"],
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "One or more search terms. All terms must be present in the artifact."
                        },
                        "kind": {
                            "type": "string",
                            "description": "Optional kind filter: note, web_clip, drawing, observation, or draft."
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Maximum number of matches to return, clamped from 1 to 100."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "result": { "type": "string" }
                    }
                }),
                description: "Searches Elaina-created World artifacts by keyword under Characters/Elaina/World/Artifacts without reading Memora memory.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/world_artifacts",
                    "ui_category": "world",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for WorldArtifactSearchCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for WorldArtifactSearchCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for WorldArtifactSearchCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let query = input
                .payload
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            let kind = input.payload.get("kind").and_then(Value::as_str);
            let limit = input
                .payload
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(20) as usize;

            let result = super::world_artifacts::search_world_artifacts(query, kind, limit);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── TODO Management ──────────────────────────────────────────────────────

pub struct TodoManageCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl TodoManageCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.manage_todos",
                ObjectType::Capability,
                "Manage Todos Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.manage_todos".into(),
                kind: CapabilityKind::Custom("world_artifact".into()),
                name: "Manage TODOs".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["action"],
                    "properties": {
                        "action": {
                            "type": "string",
                            "description": "The TODO action: 'list', 'add', 'update' (toggles task checkbox), 'remove', 'clear'."
                        },
                        "task_text": {
                            "type": "string",
                            "description": "Optional task text description, required for the 'add' action."
                        },
                        "task_index": {
                            "type": "integer",
                            "description": "Optional 0-indexed task index, required for the 'update' and 'remove' actions."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "result": { "type": "string" }
                    }
                }),
                description: "Manages Elaina's local markdown TODO checklist file under Characters/Elaina/World/TODO.md.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/tools",
                    "ui_category": "world",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for TodoManageCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for TodoManageCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for TodoManageCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let action = input
                .payload
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or("");
            let task_text = input
                .payload
                .get("task_text")
                .and_then(Value::as_str)
                .unwrap_or("");
            let task_index = input
                .payload
                .get("task_index")
                .and_then(Value::as_i64)
                .unwrap_or(-1) as i32;

            let result = super::tools::manage_todos_for_capability(action, task_text, task_index);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}
