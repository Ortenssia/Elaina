// Capability wrappers for agent tools.
//
// Each struct wraps an existing agent helper (from world_artifacts.rs, web_search.rs,
// or tools.rs) and implements the Capability trait so it can be registered in the
// ObjectRegistry and governed through the standard runtime dispatch → audit path.
//
// Phase 3A: World artifacts + TODO management (low-risk, filesystem-bounded).
// Phase 3B: Web observation tools (network-bound, async).
// Phase 3C: Local system + renderer effects (sensitive, platform-specific).

use std::sync::Weak;

use futures::future::BoxFuture;
use serde_json::{json, Value};

use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::Result;

fn result_output_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "result": { "type": "string" } }
    })
}

fn world_artifact_extra() -> Value {
    json!({
        "source": "system.agent",
        "sensitivity": "safe",
        "owner_layer": "service",
        "owner_path": "service/agent/world_artifacts",
        "ui_category": "world",
        "agent_usable": true,
        "requires_grant": false,
        "execution_model": "sync",
    })
}

fn web_observation_extra() -> Value {
    json!({
        "source": "system.agent",
        "sensitivity": "sensitive",
        "owner_layer": "service",
        "owner_path": "service/agent/web_search",
        "ui_category": "web",
        "agent_usable": true,
        "requires_grant": false,
        "execution_model": "sync",
    })
}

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
                output_schema: result_output_schema(),
                description: "Writes an Elaina-created action artifact under Characters/Elaina/World/Artifacts. Use this for web clips, self-written notes, drawing records, observations, and drafts; do not use it for Memora memory.".into(),
                extra: world_artifact_extra(),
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
            let source_url = input.payload.get("source_url").and_then(Value::as_str);

            let result =
                super::world_artifacts::write_world_artifact(kind, title, content, source_url);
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
                output_schema: result_output_schema(),
                description: "Lists Elaina-created action artifacts under Characters/Elaina/World/Artifacts without reading Memora memory.".into(),
                extra: world_artifact_extra(),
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
                output_schema: result_output_schema(),
                description: "Reads one Elaina-created artifact from Characters/Elaina/World/Artifacts by relative artifact path.".into(),
                extra: world_artifact_extra(),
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
                output_schema: result_output_schema(),
                description: "Searches Elaina-created World artifacts by keyword under Characters/Elaina/World/Artifacts without reading Memora memory.".into(),
                extra: world_artifact_extra(),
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
                output_schema: result_output_schema(),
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

            let result = super::tools::manage_todos(action, task_text, task_index);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Phase 3B: Web Observation Capabilities
// ═══════════════════════════════════════════════════════════════════════════

// ── Web Search ───────────────────────────────────────────────────────────

pub struct WebSearchCapability {
    config: std::sync::Arc<std::sync::RwLock<crate::infra::loader::config::RuntimeConfig>>,
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl WebSearchCapability {
    pub fn new(
        config: std::sync::Arc<std::sync::RwLock<crate::infra::loader::config::RuntimeConfig>>,
    ) -> Self {
        Self {
            config,
            metadata: ObjectMetadata::new(
                "capability.web_search",
                ObjectType::Capability,
                "Web Search Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.web_search".into(),
                kind: CapabilityKind::Custom("web".into()),
                name: "Web Search".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["query"],
                    "properties": {
                        "query": { "type": "string", "description": "The search query string." }
                    },
                    "additionalProperties": false
                }),
                output_schema: result_output_schema(),
                description: "Searches the web using the configured search backend to get current information.".into(),
                extra: web_observation_extra(),
            },
        }
    }
}

impl AppObject for WebSearchCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for WebSearchCapability {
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
            let config = self.config.read()
                .map_err(|_| crate::AppError::Config("Settings lock unavailable".into()))?.clone();
            let result = super::web_search::configured_web_search(query, &config).await?;
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── Read Web Page ────────────────────────────────────────────────────────

pub struct WebPageReadCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl WebPageReadCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.read_web_page",
                ObjectType::Capability,
                "Read Web Page Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.read_web_page".into(),
                kind: CapabilityKind::Custom("web".into()),
                name: "Read Web Page".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["url"],
                    "properties": {
                        "url": { "type": "string", "description": "The http or https URL to read." }
                    },
                    "additionalProperties": false
                }),
                output_schema: result_output_schema(),
                description: "Reads a public http/https web page through Elaina's lightweight page reader. It does not execute JavaScript; use open_elaina_browser when a page needs visual inspection.".into(),
                extra: web_observation_extra(),
            },
        }
    }
}

impl Default for WebPageReadCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for WebPageReadCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for WebPageReadCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let url = input
                .payload
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("");
            let result = super::web_search::read_web_page(url).await;
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── Extract Web Links ────────────────────────────────────────────────────

pub struct WebLinkExtractCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl WebLinkExtractCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.extract_web_links",
                ObjectType::Capability,
                "Extract Web Links Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.extract_web_links".into(),
                kind: CapabilityKind::Custom("web".into()),
                name: "Extract Web Links".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["url"],
                    "properties": {
                        "url": { "type": "string", "description": "The http or https URL to inspect." }
                    },
                    "additionalProperties": false
                }),
                output_schema: result_output_schema(),
                description:
                    "Extracts public http/https links from a page without executing JavaScript."
                        .into(),
                extra: web_observation_extra(),
            },
        }
    }
}

impl Default for WebLinkExtractCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for WebLinkExtractCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for WebLinkExtractCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let url = input
                .payload
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("");
            let result = super::web_search::extract_web_links(url).await;
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── Clip Web Page to World ───────────────────────────────────────────────

pub struct WebClipToWorldCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl WebClipToWorldCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.clip_web_page_to_world",
                ObjectType::Capability,
                "Clip Web Page to World Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.clip_web_page_to_world".into(),
                kind: CapabilityKind::Custom("web".into()),
                name: "Clip Web Page to World".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["url"],
                    "properties": {
                        "url": { "type": "string", "description": "The http or https URL to capture." },
                        "note": { "type": "string", "description": "Optional note explaining why Elaina captured this page." }
                    },
                    "additionalProperties": false
                }),
                output_schema: result_output_schema(),
                description: "Reads a public http/https page and saves the extracted text as a web_clip under Characters/Elaina/World/Artifacts. This creates a World artifact, not Memora memory.".into(),
                extra: web_observation_extra(),
            },
        }
    }
}

impl Default for WebClipToWorldCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for WebClipToWorldCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for WebClipToWorldCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let url = input
                .payload
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("");
            let note = input.payload.get("note").and_then(Value::as_str);
            let result = super::web_search::clip_web_page_to_world(url, note).await;
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── Browser Open (EventBus fire-and-forget) ──────────────────────────────

pub struct BrowserOpenCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    event_bus: crate::interface::bus::EventBus,
}

impl BrowserOpenCapability {
    pub fn new(event_bus: crate::interface::bus::EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.open_elaina_browser",
                ObjectType::Capability,
                "Open Elaina Browser Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.open_elaina_browser".into(),
                kind: CapabilityKind::Custom("web".into()),
                name: "Open Elaina Browser".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["url"],
                    "properties": {
                        "url": { "type": "string", "description": "The http or https URL to open." },
                        "title": { "type": "string", "description": "Optional browser window title." }
                    },
                    "additionalProperties": false
                }),
                output_schema: result_output_schema(),
                description: "Opens a public http/https URL in Elaina's dedicated browser window using an isolated browser profile.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "sensitive",
                    "owner_layer": "service",
                    "owner_path": "service/agent/tools",
                    "ui_category": "web",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "fire_and_forget",
                }),
            },
            event_bus,
        }
    }
}

impl AppObject for BrowserOpenCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for BrowserOpenCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        let url = input
            .payload
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let title = input
            .payload
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Elaina 观测镜")
            .to_string();
        let bus = self.event_bus.clone();
        Box::pin(async move {
            let result = super::tools::open_elaina_browser(&url, &title, &bus);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── Browser Close (EventBus fire-and-forget) ─────────────────────────────

pub struct BrowserCloseCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    event_bus: crate::interface::bus::EventBus,
}

impl BrowserCloseCapability {
    pub fn new(event_bus: crate::interface::bus::EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.close_elaina_browser",
                ObjectType::Capability,
                "Close Elaina Browser Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.close_elaina_browser".into(),
                kind: CapabilityKind::Custom("web".into()),
                name: "Close Elaina Browser".into(),
                input_schema: json!({ "type": "object", "additionalProperties": false }),
                output_schema: result_output_schema(),
                description: "Closes Elaina's dedicated browser window if it is open.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/tools",
                    "ui_category": "web",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "fire_and_forget",
                }),
            },
            event_bus,
        }
    }
}

impl AppObject for BrowserCloseCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for BrowserCloseCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        let bus = self.event_bus.clone();
        Box::pin(async move {
            let _ = input; // no args needed
            let result = super::tools::close_elaina_browser(&bus);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── Clear Browser Page Cache ─────────────────────────────────────────────

pub struct BrowserClearCacheCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl BrowserClearCacheCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.clear_browser_page_cache",
                ObjectType::Capability,
                "Clear Browser Page Cache Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.clear_browser_page_cache".into(),
                kind: CapabilityKind::Custom("web".into()),
                name: "Clear Browser Page Cache".into(),
                input_schema: json!({ "type": "object", "additionalProperties": false }),
                output_schema: result_output_schema(),
                description: "Clears Elaina's lightweight web page text cache under Characters/Elaina/World/Browser/page_cache.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/web_search",
                    "ui_category": "web",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for BrowserClearCacheCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for BrowserClearCacheCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for BrowserClearCacheCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let result = match super::web_search::clear_browser_page_cache() {
                Ok((path, removed)) => format!(
                    "Cleared Elaina browser page cache: removed {} files from {}",
                    removed,
                    path.display()
                ),
                Err(error) => format!("Error clearing browser page cache: {}", error),
            };
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Phase 3C: Local System + Renderer Effect Capabilities
// ═══════════════════════════════════════════════════════════════════════════

// ── Read File (HIGH sensitivity — path traversal risk) ───────────────────

pub struct FileReadCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl FileReadCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.read_file",
                ObjectType::Capability,
                "Read File Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.read_file".into(),
                kind: CapabilityKind::Custom("system".into()),
                name: "Read File".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["filepath"],
                    "properties": {
                        "filepath": {
                            "type": "string",
                            "description": "Path under an approved project source/config/docs/test area."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: result_output_schema(),
                description: "Reads an approved project text file.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "dangerous",
                    "owner_layer": "service",
                    "owner_path": "service/agent/tools",
                    "ui_category": "system",
                    "agent_usable": true,
                    "requires_grant": true,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for FileReadCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for FileReadCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for FileReadCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let filepath = input
                .payload
                .get("filepath")
                .and_then(Value::as_str)
                .unwrap_or("");
            let result = super::tools::read_file(filepath);
            Ok(CapabilityOutput {
                payload: json!({ "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── Set System Volume (platform-specific, Windows PowerShell) ────────────

pub struct SystemVolumeCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl SystemVolumeCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.set_system_volume",
                ObjectType::Capability,
                "Set System Volume Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.set_system_volume".into(),
                kind: CapabilityKind::Custom("system".into()),
                name: "Set System Volume".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["volume_percent"],
                    "properties": {
                        "volume_percent": {
                            "type": "integer",
                            "minimum": 0, "maximum": 100,
                            "description": "Volume percentage from 0 (mute) to 100 (maximum)."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: result_output_schema(),
                description: "Sets the Windows system speaker volume percentage (0 to 100).".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "sensitive",
                    "owner_layer": "service",
                    "owner_path": "service/agent/tools",
                    "ui_category": "system",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for SystemVolumeCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for SystemVolumeCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for SystemVolumeCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let volume_percent = input
                .payload
                .get("volume_percent")
                .and_then(Value::as_i64)
                .filter(|value| (0..=100).contains(value))
                .ok_or_else(|| crate::AppError::Parse("volume_percent must be an integer between 0 and 100".into()))? as i32;
            let result = super::tools::set_system_volume(volume_percent);
            let status = if result.starts_with("Success:") { "succeeded" } else { "unknown_outcome" };
            Ok(CapabilityOutput {
                payload: json!({ "status": status, "result": result }),
                artifacts: vec![],
            })
        })
    }
}

// ── Change Avatar Skin (EventBus fire-and-forget) ────────────────────────

pub struct AvatarSkinCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    runtime: Weak<dyn crate::interface::AgentRuntimePort>,
}

impl AvatarSkinCapability {
    pub fn new(runtime: Weak<dyn crate::interface::AgentRuntimePort>) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.change_avatar_skin",
                ObjectType::Capability,
                "Change Avatar Skin Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.change_avatar_skin".into(),
                kind: CapabilityKind::Custom("renderer".into()),
                name: "Change Avatar Skin".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "skin_name": {
                            "type": "string",
                            "description": "Name or keyword of the target clothing/skin (e.g. '学院', '私服'). If omitted or empty, a different valid skin will be selected."
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "result": { "type": "string" },
                        "skin_path": { "type": "string" },
                        "character_id": { "type": "string" },
                    }
                }),
                description: "Changes the active character's desktop avatar clothing or visual skin dynamically. Resolves the active character from runtime state rather than a hard-coded directory.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "sensitive",
                    "owner_layer": "service",
                    "owner_path": "service/agent/tools",
                    "ui_category": "renderer",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
            runtime,
        }
    }
}

impl AppObject for AvatarSkinCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for AvatarSkinCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        let skin_name = input
            .payload
            .get("skin_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let runtime = self.runtime.clone();
        Box::pin(async move {
            let runtime = runtime
                .upgrade()
                .ok_or_else(|| crate::AppError::Other("Elaina runtime is unavailable".into()))?;
            let result = super::tools::change_avatar_skin(&skin_name, runtime.as_ref()).await;
            // Parse structured result for the capability output
            let payload: Value =
                serde_json::from_str(&result).unwrap_or(json!({ "result": result }));
            Ok(CapabilityOutput {
                payload,
                artifacts: vec![],
            })
        })
    }
}

// ── Read System Time ──────────────────────────────────────────────────────

pub struct SystemTimeCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl SystemTimeCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.read_system_time",
                ObjectType::Capability,
                "Read System Time Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.read_system_time".into(),
                kind: CapabilityKind::Custom("system".into()),
                name: "Read System Time".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "properties": {
                        "local_rfc3339": {
                            "type": "string",
                            "description": "Local date and time in RFC 3339 format with numeric UTC offset (e.g. 2026-06-12T14:30:45+08:00)."
                        },
                        "local_date": {
                            "type": "string",
                            "description": "Local date in ISO format (e.g. 2026-06-12)."
                        },
                        "local_time": {
                            "type": "string",
                            "description": "Local time including seconds (e.g. 14:30:45)."
                        },
                        "utc_offset": {
                            "type": "string",
                            "description": "Numeric UTC offset as ±HH:MM (e.g. +08:00)."
                        },
                        "utc_rfc3339": {
                            "type": "string",
                            "description": "UTC date and time in RFC 3339 format (e.g. 2026-06-12T06:30:45Z)."
                        },
                        "unix_timestamp": {
                            "type": "number",
                            "description": "Unix timestamp in seconds since epoch."
                        }
                    }
                }),
                description: "Reads the host system clock. Returns the current local date, time including seconds, UTC offset, and Unix timestamp. Use this whenever the user asks for the exact current time, date, or needs a precise timestamp. Safe, synchronous, cross-platform.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "service/agent/capabilities",
                    "ui_category": "system",
                    "agent_usable": true,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for SystemTimeCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for SystemTimeCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for SystemTimeCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let local = chrono::Local::now();
            let utc = chrono::Utc::now();

            // Format local time with numeric UTC offset (RFC 3339)
            let local_rfc3339 = local.format("%Y-%m-%dT%H:%M:%S%:z").to_string();
            let local_date = local.format("%Y-%m-%d").to_string();
            let local_time = local.format("%H:%M:%S").to_string();

            // Numeric UTC offset as ±HH:MM
            let offset_seconds = local.offset().local_minus_utc();
            let offset_sign = if offset_seconds >= 0 { "+" } else { "-" };
            let offset_abs = offset_seconds.abs();
            let offset_hours = offset_abs / 3600;
            let offset_minutes = (offset_abs % 3600) / 60;
            let utc_offset = format!("{}{:02}:{:02}", offset_sign, offset_hours, offset_minutes);

            let utc_rfc3339 = utc.format("%Y-%m-%dT%H:%M:%SZ").to_string();
            let unix_timestamp = utc.timestamp();

            Ok(CapabilityOutput {
                payload: json!({
                    "local_rfc3339": local_rfc3339,
                    "local_date": local_date,
                    "local_time": local_time,
                    "utc_offset": utc_offset,
                    "utc_rfc3339": utc_rfc3339,
                    "unix_timestamp": unix_timestamp,
                }),
                artifacts: vec![],
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::config::RuntimeConfig;
    use crate::interface::bus::EventBus;
    use std::sync::{Arc, RwLock};

    #[test]
    fn descriptors_preserve_output_and_governance_contracts() {
        let config = Arc::new(RwLock::new(RuntimeConfig::default()));
        let (bus, _) = EventBus::new(16);
        let capabilities: [Box<dyn Capability>; 14] = [
            Box::new(WorldArtifactWriteCapability::new()),
            Box::new(WorldArtifactListCapability::new()),
            Box::new(WorldArtifactReadCapability::new()),
            Box::new(WorldArtifactSearchCapability::new()),
            Box::new(TodoManageCapability::new()),
            Box::new(WebSearchCapability::new(config)),
            Box::new(WebPageReadCapability::new()),
            Box::new(WebLinkExtractCapability::new()),
            Box::new(WebClipToWorldCapability::new()),
            Box::new(BrowserOpenCapability::new(bus.clone())),
            Box::new(BrowserCloseCapability::new(bus)),
            Box::new(BrowserClearCacheCapability::new()),
            Box::new(FileReadCapability::new()),
            Box::new(SystemVolumeCapability::new()),
        ];
        // Expected protocol values are independent of the production builders.
        let expected: [(&str, &str, &str, &str, bool, &str); 14] = [
            (
                "capability.write_world_artifact",
                "safe",
                "service/agent/world_artifacts",
                "world",
                false,
                "sync",
            ),
            (
                "capability.list_world_artifacts",
                "safe",
                "service/agent/world_artifacts",
                "world",
                false,
                "sync",
            ),
            (
                "capability.read_world_artifact",
                "safe",
                "service/agent/world_artifacts",
                "world",
                false,
                "sync",
            ),
            (
                "capability.search_world_artifacts",
                "safe",
                "service/agent/world_artifacts",
                "world",
                false,
                "sync",
            ),
            (
                "capability.manage_todos",
                "safe",
                "service/agent/tools",
                "world",
                false,
                "sync",
            ),
            (
                "capability.web_search",
                "sensitive",
                "service/agent/web_search",
                "web",
                false,
                "sync",
            ),
            (
                "capability.read_web_page",
                "sensitive",
                "service/agent/web_search",
                "web",
                false,
                "sync",
            ),
            (
                "capability.extract_web_links",
                "sensitive",
                "service/agent/web_search",
                "web",
                false,
                "sync",
            ),
            (
                "capability.clip_web_page_to_world",
                "sensitive",
                "service/agent/web_search",
                "web",
                false,
                "sync",
            ),
            (
                "capability.open_elaina_browser",
                "sensitive",
                "service/agent/tools",
                "web",
                false,
                "fire_and_forget",
            ),
            (
                "capability.close_elaina_browser",
                "safe",
                "service/agent/tools",
                "web",
                false,
                "fire_and_forget",
            ),
            (
                "capability.clear_browser_page_cache",
                "safe",
                "service/agent/web_search",
                "web",
                false,
                "sync",
            ),
            (
                "capability.read_file",
                "dangerous",
                "service/agent/tools",
                "system",
                true,
                "sync",
            ),
            (
                "capability.set_system_volume",
                "sensitive",
                "service/agent/tools",
                "system",
                false,
                "sync",
            ),
        ];
        let output_schema = json!({
            "type": "object",
            "properties": { "result": { "type": "string" } }
        });
        for (
            capability,
            (id, sensitivity, owner_path, category, requires_grant, execution_model),
        ) in capabilities.into_iter().zip(expected)
        {
            assert_eq!(capability.id(), id, "{id} metadata ID");
            assert_eq!(capability.object_type(), &ObjectType::Capability, "{id}");
            let descriptor = capability.descriptor();
            assert_eq!(descriptor.id, id, "{id} descriptor ID");
            assert_eq!(
                descriptor.output_schema, output_schema,
                "{id} output schema"
            );
            assert_eq!(
                descriptor.extra,
                json!({
                    "source": "system.agent",
                    "sensitivity": sensitivity,
                    "owner_layer": "service",
                    "owner_path": owner_path,
                    "ui_category": category,
                    "agent_usable": true,
                    "requires_grant": requires_grant,
                    "execution_model": execution_model,
                }),
                "{id} governance metadata"
            );
        }
    }
}
