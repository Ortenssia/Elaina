# Capability Inventory

> Generated: 2026-06-02 | Phase 0 of AGENT_CAPABILITY_GOVERNANCE_PLAN.md
>
> This document freezes the current state. No behavior has been changed.
> It answers "which capabilities exist today?" without reading multiple unrelated files.

## Section 1: LLM Agent Tools (tools.rs)

**Source**: [`crates/core/src/service/agent/tools.rs`](../crates/core/src/service/agent/tools.rs)
**Execution**: `execute_tool(name, args_json, event_bus) -> String` — direct dispatch, no registry, no audit
**Activation**: Keyword-based `has_tool_intent` in [`service/dialogue/service.rs`](../crates/core/src/service/dialogue/service.rs)

| # | Tool Name | Category | Sensitivity | Implementation Path | Has Runtime Capability? |
|---|---|---|---|---|---|
| 1 | `web_search` | Web | Medium (network) | `service/agent/web_search.rs` | ❌ |
| 2 | `read_web_page` | Web | Medium (network) | `service/agent/web_search.rs` | ❌ |
| 3 | `open_elaina_browser` | Web | Medium (network + UI) | `tools.rs` → EventBus → UI | ❌ |
| 4 | `extract_web_links` | Web | Low (network) | `service/agent/web_search.rs` | ❌ |
| 5 | `clip_web_page_to_world` | Web + World | Medium (network + FS) | `service/agent/web_search.rs` → `world_artifacts` | ❌ |
| 6 | `close_elaina_browser` | Web | Low (UI event) | `tools.rs` → EventBus → UI | ❌ |
| 7 | `clear_browser_page_cache` | Web | Low (filesystem) | `service/agent/web_search.rs` | ❌ |
| 8 | `read_file` | System | **HIGH** (path traversal) | `tools.rs` — inline, whitelist-based | ❌ |
| 9 | `set_system_volume` | System | Medium (platform exec) | `tools.rs` — inline, Windows PowerShell | ❌ |
| 10 | `change_avatar_skin` | Renderer | Medium (FS + UI) | `tools.rs` — inline, filesystem scan | ❌ |
| 11 | `manage_todos` | World | Low (filesystem) | `tools.rs` — inline, markdown file | ❌ |
| 12 | `write_world_artifact` | World | Low (filesystem) | `service/agent/world_artifacts.rs` | ❌ |
| 13 | `list_world_artifacts` | World | Low (filesystem) | `service/agent/world_artifacts.rs` | ❌ |
| 14 | `read_world_artifact` | World | Low (filesystem) | `service/agent/world_artifacts.rs` | ❌ |
| 15 | `search_world_artifacts` | World | Low (filesystem) | `service/agent/world_artifacts.rs` | ❌ |

## Section 2: Runtime Capabilities (ObjectRegistry)

**Source**: [`crates/core/src/infra/loader/bootstrap.rs`](../crates/core/src/infra/loader/bootstrap.rs) `register_capability()` calls
**Interface**: `Capability` trait — `descriptor()` + `execute(CapabilityInput) -> Result<CapabilityOutput>`

| # | Capability ID | Kind | Name | Source File | Has LLM Tool? | Sensitivity | Exec Model |
|---|---|---|---|---|---|---|---|
| 1 | `capability.world_book_search` | KnowledgeSearch | World Book Search | `service/memory/mod.rs` | ❌ (internal, prompt context) | Low | Sync |
| 2 | `capability.speech_synthesis` | SpeechSynthesis | Speech Synthesis | `service/speech/tts.rs` | ❌ (internal, reply pipeline) | Low | Sync |
| 3 | `capability.speech_recognition` | SpeechRecognition | Speech Recognition | `service/speech/asr.rs` | ❌ (internal, mic pipeline) | Medium | Sync |
| 4 | `capability.interactive_voice` | InteractiveVoiceLookup | Interactive Voice Lookup | `service/speech/interactive_voice.rs` | ❌ (internal, mascot) | Low | Sync |
| 5 | `capability.renderer_resource` | Rendering | Renderer Resource | `renderer/resource.rs` | ❌ (internal, layout) | Low | Sync |
| 6 | `capability.vision_analysis` | VisionAnalysis | Vision Analysis | `service/vision/service.rs` | ❌ (internal, vision context) | Medium | Sync |
| 7 | `capability.desktop_capture` | DesktopCapture | Desktop Capture | `service/media.rs` | ❌ (internal, vision) | **HIGH** | Sync |
| 8 | `capability.camera_capture` | CameraCapture | Camera Capture | `service/media.rs` | ❌ (internal, vision) | **HIGH** | Sync |

## Section 3: Cross-Reference (The Gap)

### LLM Tools WITHOUT Runtime Capability Counterpart (15 of 15)

**Every LLM tool bypasses the `Capability` trait / `ObjectRegistry` / `SecurityGuard` stack.** They are dispatched from `execute_tool()` via a match statement — no audit, no grant check, no profile gating.

### Runtime Capabilities WITHOUT LLM Tool Counterpart (8 of 8)

All current runtime capabilities serve internal system functions (speech, vision, rendering, memory) — none are exposed as LLM-callable agent tools. The two systems have zero overlap.

### The Dual-Registry Problem

| Concern | LLM Tools (tools.rs) | Runtime Capabilities (ObjectRegistry) |
|---|---|---|
| Schema definition | Hard-coded `json!({...})` in `get_agent_tools()` | `CapabilityDescriptor` struct |
| Execution dispatch | `execute_tool()` match statement | `registry.get_capability(id)?.execute(input)` |
| Access control | None — any keyword match triggers tool | `SecurityGuard` ACL per `CommandKind` |
| Audit trail | None | `SecurityAuditEntry` via AppRuntime |
| Plugin extensibility | None | `PluginManifest::register_descriptors_with_runtime` |
| UI visibility | None (only implicit in Extensions panel localStorage) | `list_capabilities()` → `registeredCapabilities` in Settings |

## Section 4: Capability Descriptor Metadata Audit

Current `extra` field contents (what exists vs what the governance plan needs):

| Capability ID | extra.source | extra.sensitive | extra.owner_layer | extra.ui_category | extra.agent_usable | extra.requires_grant | extra.execution_model |
|---|---|---|---|---|---|---|---|
| `capability.world_book_search` | — | — | — | — | — | — | — |
| `capability.speech_synthesis` | — | — | — | — | — | — | — |
| `capability.speech_recognition` | `system.speech` | ✅ true | — | — | — | — | — |
| `capability.interactive_voice` | `system.speech` | — | — | — | — | — | — |
| `capability.renderer_resource` | `system.renderer` | — | — | — | — | — | — |
| `capability.vision_analysis` | `system.vision` | ✅ true | — | — | — | — | — |
| `capability.desktop_capture` | `system.vision` | ✅ true | — | — | — | — | — |
| `capability.camera_capture` | `system.vision` | ✅ true | — | — | — | — | — |

**Key**: ✅ = present, — = absent

Only 4 of 8 capabilities have `extra.sensitive` set. None have the other governance fields. This is the work of Phase 2.
