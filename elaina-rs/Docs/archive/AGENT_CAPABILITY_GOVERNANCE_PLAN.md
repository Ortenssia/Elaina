# Agent Capability Governance Plan

## Purpose

Unify the current agent ability surfaces so the project has one answer to these questions:

- What can an agent do?
- Which module owns that ability?
- Which agent profile may use it?
- Which user or plugin grant authorizes it?
- Where can the frontend display and configure it?

Historically those answers were split across LLM tool schemas, runtime capability descriptors, plugin manifests, security grants, localStorage agent profiles, and roleplay character cards. The implemented plan turns them into a governed capability system without rewriting the whole dialogue stack at once.

## Current Foundation Assessment

Before designing the migration, we audit what already works:

| Layer | Implementation | Maturity |
|---|---|---|
| Capability trait + descriptor | `interface/capability.rs` — `Capability` trait, `CapabilityDescriptor` with `id`/`kind`/`name`/`input_schema`/`output_schema`/`extra` | ✅ Complete |
| Object registry | `interface/registry.rs` — `ObjectRegistry` with `register_capability`/`get_capability`/`list_capabilities` | ✅ Complete |
| Runtime capability implementations | `VisionService`, `CameraCaptureCapability`, `DesktopCaptureCapability`, `InteractiveVoiceCapability`, `RendererResourceCapability`, `TtsService`, `AsrService` | ✅ 7 capabilities registered |
| Plugin capability injection | `plugin/manifest.rs` — `register_descriptors_with_runtime` auto-injects capabilities + metadata | ✅ Complete |
| Security guard (ACL) | `interface/security.rs` — `SecurityGuard` with source-id whitelist per `CommandKind` | ✅ Complete |
| Security audit + grants | SQLite-backed `SecurityAuditEntry` / `SecurityGrant`, persisted and queryable | ✅ Complete |
| Security UI | `SettingsTabSecurity.tsx` — audit log viewer, grant/revoke controls | ✅ Complete |
| Extensions UI panel | `SettingsTabExtensions.tsx` — capability list, backend agent profiles, plugin controls | ✅ Governed profile UI |
| LLM tool schemas | `service/agent/tool_adapter.rs` — generated from registered capability descriptors | ✅ Governed by active profile |
| LLM tool execution | `service/agent/tool_adapter.rs` — `dispatch_capability_via_runtime()` | ✅ Runtime-dispatched and audited |
| Tool intent detection | `service/dialogue/service.rs` — keyword-based `has_tool_intent` gate | ⚠️ Coarse heuristic |
| Agent profiles | `runtime/agent_profile.rs` + `runtime/settings/agent_profiles.rs` | ✅ Backend runtime source of truth |
| MCP endpoints | `SettingsTabExtensions.tsx` — `localStorage` key `elaina_mcp_endpoints` | ❌ UI-only draft, no runtime adapter |

**Key insight**: Runtime is the execution authority. `ObjectRegistry` provides discovery and descriptors; agent tool calls are converted into `AppCommand`s and dispatched through `AppRuntime`, where profile identity, grants, policy, and audit all apply.

## Current State

| Surface | Current owner | Current status |
|---|---|---|
| LLM tool schemas | `crates/core/src/service/agent/tool_adapter.rs` | Descriptor-derived OpenAI-style tool definitions filtered by active profile. |
| Runtime capabilities | `ObjectRegistry` via `infra/loader/bootstrap.rs` | Discoverable through `list_capabilities`; execution goes through runtime dispatch. |
| Plugin capabilities | `crates/core/src/plugin` manifests and sidecar runtime | Registered as capability descriptors and guarded by security grants. |
| Security grants | `runtime/settings` + `SecurityGuard` | Real persistent authorization path for protected plugin/capability access. |
| Agent profiles | `runtime/agent_profile.rs` and `runtime/settings/agent_profiles.rs` | Backend source of truth; UI uses runtime settings protocol. |
| MCP endpoints | `Web/src/UI/Settings/SettingsTabExtensions.tsx` | UI-local localStorage draft, not runtime-bound yet. |
| Roleplay/game agents | `Web/src/dialogues/agents.ts` | Frontend character-card presets, not core runtime agent capabilities. |

## Target Model

```text
CapabilityDescriptor = canonical ability contract
AgentProfile         = actor policy: model route, principal, allowed capabilities
SecurityGrant        = user-approved permission for sensitive targets
ToolAdapter          = LLM-facing schema generated from capability descriptors
Service              = concrete application ability implementation
Runtime              = lifecycle, dispatch, policy, grants, and audit
UI                   = registry/profile/grant viewer and editor
```

The dependency rule follows the core boundary standard:

```text
engine  = chooses what ability is needed
runtime = decides whether/when/under whose lifecycle it may run
service = performs the named ability
infra   = calls providers, files, network, processes, or databases
```

The frontend must not be the source of truth for agent ability policy. It may edit and display policy, but the backend runtime must persist and enforce it.

## Canonical Ability Classes

| Class | Examples | Owner |
|---|---|---|
| Knowledge and memory | world-book search, memory recall, artifact search | `service/memory`, `service/agent`, `domain/memory` |
| Web observation | web search, page read, link extraction, browser open/cache | `service/agent`, `infra/network`, runtime security |
| World artifacts | write/list/read/search artifacts, TODO management | `service/agent` or future `service/world` facade |
| Voice and hearing | speech synthesis, speech recognition, interactive voice | `service/speech`, provider clients in `infra` |
| Vision and media | vision analysis, desktop capture, camera capture | `service/vision`, `service/media` |
| Renderer effects | skin change, renderer resource access, expression/motion surfaces | `renderer`, `service/character` facade if needed |
| Local system effects | volume, file reads, shell/process-backed helpers | `service` facade with `infra` adapter and runtime security |
| Plugin abilities | sidecar-backed declared capabilities/providers | `plugin`, `runtime`, `infra/process` |

## Risk Register

These risks are acknowledged upfront so each phase accounts for them:

### R1: Keyword-based tool intent gate

**Current**: `has_tool_intent` in [`service.rs`](../../crates/core/src/service/dialogue/service.rs) uses a hard-coded Chinese/English keyword list to decide whether to send tools to the LLM. If keywords don't match, tools are never offered even when the model could handle them.

**Mitigation**: Phase 4 must address this. Options:
- (a) Always offer tools and let the model decide (`tool_choice: "auto"`) — increases token usage
- (b) Keep the keyword gate as a fast-path but add a fallback: if the model's first response suggests it wants a tool, retry with tools
- (c) Deploy a lightweight intent classifier

**Recommendation**: Option (b) is the pragmatic first step. The keyword gate stays as a cost-saving pre-filter; a retry path catches false negatives.

### R2: EventBus tools have no synchronous result

`open_elaina_browser`, `close_elaina_browser`, and `change_avatar_skin` dispatch UI events via `EventBus` and return immediately. The `Capability::execute()` contract expects a `Result<CapabilityOutput>` — but for these tools, the "result" is just an acknowledgment that the event was sent. The actual outcome (browser opened, skin changed) is asynchronous.

**Mitigation**: Mark these capabilities with `extra.execution_model: "fire_and_forget"` so the Tool Adapter can format results appropriately (e.g., "Request submitted, check the UI for confirmation").

### R3: Game agent turn interface doesn't support tool calls

TypeScript `AgentTurnRuntime.fetchAgentResponse` returns `Promise<string>` with no tool-calling path. Werewolf/TRPG AI agents can't use capabilities.

**Mitigation**: Explicitly out of scope for this plan (listed as non-goal). If later needed, add an optional `tools?: ToolSchema[]` parameter to `fetchAgentResponse`.

### R4: CapabilityDescriptor.input_schema ≠ OpenAI tool schema

`CapabilityDescriptor.input_schema` uses JSON Schema, but the LLM expects OpenAI's function-calling format: `{ "type": "function", "function": { "name": "...", "parameters": {...} } }`. A conversion layer is required.

**Mitigation**: Phase 4 includes a `descriptor_to_openai_tool()` converter. The mapping is mechanical: `{name, description, parameters: input_schema}`.

### R5: Migration surface for localStorage agent profiles

Existing users may have agent profile data in `localStorage`. Silently losing it on upgrade is a regression.

**Implemented mitigation**: On first load, read `elaina_agent_profiles` from localStorage, merge legacy profiles into backend runtime state, verify backend readback contains every legacy ID, then mark migration complete and clear the legacy key.

## Phase 0: Inventory Freeze

**Complexity**: Low | **Behavior change**: None | **Depends on**: Nothing

Goal: make the current state explicit before changing behavior.

Tasks:

- Document every current LLM tool from `service/agent/tools.rs` (15 tools as of 2026-06).
- Document every registered `capability.*` from bootstrap (7 capabilities as of 2026-06).
- Mark each ability with owner, sensitivity, implementation path, and UI visibility.
- Cross-reference: which LLM tools have no runtime capability counterpart, and vice versa.
- Output: a single `Docs/reference/CAPABILITY_INVENTORY.md` with a machine-parsable table.

Exit criteria:

- The inventory can answer "which capabilities exist today?" without reading multiple unrelated files.
- Cross-reference table clearly shows the gap between LLM tools and runtime capabilities.
- No behavior change.

## Phase 1: Backend Agent Profile Contract

**Complexity**: Medium | **Behavior change**: Yes — profile source of truth moves | **Depends on**: Phase 0

Goal: move agent profile policy out of frontend localStorage and into runtime-owned settings.

### Design

Add a dedicated `AgentProfileStore` trait backed by a JSON file (`Config/agent_profiles.json`) — separate from `setting.yaml` to avoid bloating the runtime config:

```rust
// crates/core/src/runtime/agent_profile.rs

struct AgentProfile {
    id: String,               // e.g. "agent.elaina.default"
    label: String,            // e.g. "默认 Elaina Agent"
    principal: String,        // e.g. "agent.elaina.default" — maps to SecurityGuard source id
    model_route: String,      // e.g. "reason_primary"
    allowed_capabilities: Vec<String>,  // e.g. ["capability.world_book_search"]
    default_enabled: bool,
    created_at: String,       // ISO 8601
    updated_at: String,       // ISO 8601
}

trait AgentProfileStore {
    fn list(&self) -> Result<Vec<AgentProfile>>;
    fn upsert(&self, profile: AgentProfile) -> Result<()>;
    fn delete(&self, id: &str) -> Result<()>;
    fn get(&self, id: &str) -> Result<Option<AgentProfile>>;
}
```

Tauri commands to expose:

```text
get_agent_profiles()        -> Vec<AgentProfile>
upsert_agent_profile(profile) -> ()
delete_agent_profile(id)    -> ()
```

### Rules

- `principal` is the audit/security source; matches `SecurityGuard` ACL source-id convention.
- `allowed_capabilities` is an allow-list, not an authorization bypass.
- Sensitive capabilities still require `SecurityGrant` or static ACL allow.
- The default Elaina profile may include safe internal abilities, but not unrestricted local file, browser, camera, desktop, or plugin access.
- A `migrate_from_localstorage(json)` Tauri command reads `elaina_agent_profiles` from localStorage on first launch and populates the backend store.

### Exit criteria

- Settings UI reads profiles from backend (Tauri command), not localStorage.
- localStorage is a migration fallback only; removed as source of truth after one release.
- Profile changes survive restart.
- Default profile is created on first bootstrap if the store is empty.

## Phase 2: Capability Descriptor Normalization

**Complexity**: Low-Medium | **Behavior change**: None | **Depends on**: Phase 0 (can overlap)

Goal: make runtime capability descriptors rich enough for agent/tool/UI use.

Descriptor metadata should consistently include:

```text
id                           # already exists
kind                         # already exists (CapabilityKind enum)
name                         # already exists
description                  # already exists
input_schema                 # already exists
output_schema                # already exists
extra.sensitivity            # "safe" | "sensitive" | "dangerous"
extra.owner_layer            # "engine" | "runtime" | "service" | "infra"
extra.owner_path             # e.g. "service/agent/world_artifacts"
extra.ui_category            # "knowledge" | "web" | "world" | "voice" | "vision" | "renderer" | "system" | "plugin"
extra.agent_usable           # bool — can an LLM agent invoke this?
extra.requires_grant         # bool — does it need a user SecurityGrant?
extra.execution_model        # "sync" | "fire_and_forget" — see Risk R2
```

### Rules

- `input_schema` is the canonical argument contract.
- LLM tool schemas will be generated from capability descriptors (Phase 4).
- UI grouping must come from descriptor metadata (`extra.ui_category`), not hard-coded string lists.
- Capability IDs are public contract. Renames need a migration note.

### Exit criteria

- All 7 existing core capabilities expose the normalized `extra` metadata.
- Plugin capabilities automatically inherit `extra.plugin` and `extra.permission` from manifest injection.
- Backend protocol docs (`Docs/`) mention the extra metadata contract.

## Phase 3: Promote Agent Helpers To Runtime Capabilities

**Complexity**: Medium-High | **Behavior change**: Yes — tool execution path changes | **Depends on**: Phase 1, Phase 2

Goal: stop treating `service/agent/tools.rs` as the only ability registry.

### Migration pattern

Each LLM tool needs:

1. A struct wrapping any required dependencies (e.g., `EventBus` for browser/skin tools)
2. `impl AppObject for XxxCapability` — provides metadata
3. `impl Capability for XxxCapability` — provides `descriptor()` and `execute()`
4. Registration in `bootstrap.rs` via `registry.register_capability(Arc::new(xxx_capability))`
5. The existing helper function becomes the implementation body of `execute()`

Reference implementation: `VisionService` in [`service/vision/service.rs`](../../crates/core/src/service/vision/service.rs) already follows this exact pattern — use it as a template.

### Batches

**Batch A**: Low-risk world abilities (no network, no system effects)

| Tool | New Capability ID | Struct | Dependencies |
|---|---|---|---|
| `write_world_artifact` | `capability.write_world_artifact` | `WorldArtifactWriteCapability` | None (filesystem) |
| `list_world_artifacts` | `capability.list_world_artifacts` | `WorldArtifactListCapability` | None (filesystem) |
| `read_world_artifact` | `capability.read_world_artifact` | `WorldArtifactReadCapability` | None (filesystem) |
| `search_world_artifacts` | `capability.search_world_artifacts` | `WorldArtifactSearchCapability` | None (filesystem) |
| `manage_todos` | `capability.manage_todos` | `TodoManageCapability` | None (filesystem) |

**Batch B**: Web observation (network-bound, needs URL validation)

| Tool | New Capability ID | Dependencies |
|---|---|---|
| `web_search` | `capability.web_search` | HTTP client |
| `read_web_page` | `capability.read_web_page` | HTTP client |
| `extract_web_links` | `capability.extract_web_links` | HTTP client |
| `clip_web_page_to_world` | `capability.clip_web_page_to_world` | HTTP client + filesystem |
| `open_elaina_browser` | `capability.open_elaina_browser` | EventBus (fire-and-forget) |
| `close_elaina_browser` | `capability.close_elaina_browser` | EventBus (fire-and-forget) |
| `clear_browser_page_cache` | `capability.clear_browser_page_cache` | Filesystem |

**Batch C**: Local system and renderer effects (sensitive, platform-specific)

| Tool | New Capability ID | Sensitivity | Dependencies |
|---|---|---|---|
| `read_file` | `capability.read_file` | HIGH — path traversal risk | Filesystem + path validator |
| `set_system_volume` | `capability.set_system_volume` | MEDIUM | Windows PowerShell |
| `change_avatar_skin` | `capability.change_avatar_skin` | MEDIUM | Filesystem + EventBus |

### Rules

- Keep concrete behavior in `service` or existing owner modules.
- Register thin capability wrappers during bootstrap.
- Keep side effects behind runtime dispatch and security audit.
- Do not move provider clients into engine.
- For `read_file`: move the path whitelist from hard-coded `Vec` to a configurable allowlist in the capability descriptor's `extra`.

### Exit criteria

- The LLM agent can call promoted abilities through runtime capability invocation.
- Direct helper calls remain temporarily only as compatibility shims.
- Sensitive calls produce security audit records.
- Batch A is the validation gate; all 5 world-artifact tools must work end-to-end before starting Batch B.

## Phase 4: Tool Adapter Layer

**Complexity**: Medium | **Behavior change**: Yes — tool schema generation and dispatch change | **Depends on**: Phase 3 (at least Batch A)

Goal: generate LLM-facing tools from allowed runtime capabilities.

### Architecture

```text
┌─────────────────────────────────────────────────────┐
│                 DialogueService                      │
│  reply_bilingual_stream()                            │
│    │                                                 │
│    ├─ 1. Load AgentProfile from AgentProfileStore   │
│    ├─ 2. Filter capabilities by allowed_capabilities│
│    ├─ 3. Convert descriptors → OpenAI tool schemas  │
│    ├─ 4. Send to LLM with tools                     │
│    ├─ 5. On tool_call: dispatch via ObjectRegistry  │
│    └─ 6. Format CapabilityOutput → tool result text │
└─────────────────────────────────────────────────────┘
```

### Discovery vs. Execution

**Critical architectural distinction** (amended 2026-06-02 after Fix 1-7 audit):

```text
ObjectRegistry is discovery.  → "what capabilities exist?"
AppRuntime is admission.     → "may this actor run this now?"
```

The adapter uses `ObjectRegistry` only to **look up** capability descriptors. Execution **must** go through `AppRuntime::dispatch()`, which applies:

```text
SecurityGuard static ACL
  → capability metadata policy (requires_grant, sensitivity)
    → SecurityGrant persistent lookup
      → security audit persistence
        → Capability::execute()
```

A capability that exists in `ObjectRegistry` is not automatically executable. Registry presence answers "what exists"; runtime dispatch answers "may this actor run this now?"

### Key components

**Schema converter** (`descriptor_to_openai_tool`):

```rust
fn descriptor_to_openai_tool(desc: &CapabilityDescriptor) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": desc.id.replace("capability.", ""),  // stable short name
            "description": desc.description,
            "parameters": desc.input_schema
        }
    })
}
```

**Dispatch adapter**:

```rust
async fn dispatch_capability(
    registry: &ObjectRegistry,
    capability_id: &str,
    args: Value,
    principal: &str,
) -> Result<CapabilityOutput> {
    let cap = registry.get_capability(capability_id)?
        .ok_or_else(|| AppError::NotFound(capability_id.into()))?;

    let input = CapabilityInput {
        payload: args,
        context: json!({
            "security": {
                "source": principal,
                "correlation_id": /* from EventBus */ "",
            }
        }),
    };

    cap.execute(input).await
}
```

### Rules

- The dialogue engine chooses an `AgentProfile`.
- The adapter exposes only `profile.allowed_capabilities`.
- Runtime still enforces grants and policy during execution.
- Tool names sent to the LLM are derived from capability IDs (`capability.` prefix stripped) for readability.
- Capability IDs remain the backend authority — never present the LLM with raw capability IDs.
- The keyword `has_tool_intent` path may stay as a coarse activation gate. Add a retry path: if the model's first response (without tools) asks a clarifying question that suggests tool intent, retry with tools enabled (see Risk R1).

### Exit criteria

- Adding a new agent ability no longer requires manually editing an LLM tool list and a separate UI list.
- Tool-call execution path preserves source principal, correlation ID, and audit metadata.
- One end-to-end test: user says "帮我写个笔记", LLM calls `write_world_artifact`, capability executes with audit.

## Phase 5: UI Capability Console

**Complexity**: Medium | **Behavior change**: UI reads backend, not localStorage | **Depends on**: Phase 1, Phase 2, Phase 3

Goal: make current agent abilities visible and configurable.

Settings UI should show:

- registered capability list grouped by `extra.ui_category`
- current agent profiles (read from backend `AgentProfileStore`)
- profile allowed capability toggles (checkbox per capability)
- sensitivity and grant requirement badges (`extra.sensitivity`, `extra.requires_grant`)
- plugin capability grant/revoke controls tied to runtime security grants
- provider/model route selection per profile
- MCP endpoints section marked disabled/hidden until backend adapter exists

### Rules

- `Agent 编排` panel reads/writes backend `agent_profiles` through the runtime settings protocol.
- `MCP 能力入口` must be marked disabled or hidden until backend execution exists.
- Plugin grant controls stay tied to `security_grants`.
- LLM tools should be visible as "agent-usable capabilities", not a separate hidden system.
- localStorage read is a one-time migration; after migration, the key is cleared (or kept read-only for one release).

### Exit criteria

- A user can answer "what can this agent currently do?" from UI.
- A user can disable a capability for an agent profile without changing code.
- UI refresh reflects backend registry state after restart.

## Phase 6: Cleanup Compatibility Interfaces

**Complexity**: Medium | **Behavior change**: Final removal of old paths | **Depends on**: Phase 4 verified stable

Goal: remove duplicated ability registries after the new path is verified.

Status: implemented for production dialogue tool execution. Hard-coded LLM tool schema and direct execute entry points have been removed. `service/agent/tools.rs` now only contains helper functions reused by registered capability wrappers.

Tasks:

- Replace hard-coded `get_agent_tools()` contents with descriptor-derived tools. Done: `build_agent_tools()` derives schemas from `CapabilityDescriptor`.
- Remove direct helper execution from dialogue. Done: tool calls go through `dispatch_capability_via_runtime()`.
- Remove frontend localStorage agent-profile source of truth. Done: localStorage is migration input only.
- Remove stale MCP endpoint UI if no backend adapter is planned for the milestone.
- Update release-gate expected capability counts or schema checks.

Exit criteria:

- There is one canonical backend registry for executable abilities.
- UI, runtime, plugins, and LLM tool-calling all read from that registry.
- Compatibility shims are gone from production dialogue execution; any remaining direct Tauri profile commands are external compatibility only.

## Execution Order (Recommended)

The phase numbering is logical; the recommended execution order accounts for dependencies and risk:

```
Phase 0 ──→ Phase 2 ──→ Phase 1 ──→ Phase 3A ──→ Phase 4 (pilot)
                 │                                              │
                 └── (can overlap with Phase 1)                 │
                                                                  │
    Phase 3B → Phase 3C → Phase 5 ──→ Phase 6 ──────────────────┘
                                                  (after Phase 4 verified)
```

- **Phase 0 + Phase 2** can overlap: inventory work doesn't conflict with metadata normalization
- **Phase 1** is the first real code change: it creates the persistence layer everything else depends on
- **Phase 3A** (world artifacts) is the pilot batch — low risk, validates the pattern
- **Phase 4** runs a single-tool pilot as soon as Phase 3A delivers one capability
- **Phase 3B+C and Phase 5** fan out after the pilot validates end-to-end
- **Phase 6** is the last step, after everything is stable

## Validation Plan

Required checks per implementation phase:

```text
cargo test -p elaina-core -- --test-threads=1
cargo check --workspace
npm run check:core-boundaries
npm run check:release-gate
npm run build
```

Additional targeted checks:

- Capability registry snapshot includes promoted abilities (Phase 3).
- Agent profile settings survive restart (Phase 1).
- Denied sensitive capability execution creates a security audit entry (Phase 3).
- Granted plugin/capability execution preserves source principal (Phase 4).
- Dialogue tool call uses only the selected profile's allowed capabilities (Phase 4).
- Settings UI shows the same capability IDs as backend discovery (Phase 5).
- localStorage → backend migration succeeds with existing data (Phase 1).

### Phase-specific test scenarios

**Phase 1**:
- Bootstrap with empty `agent_profiles.json` → default profile created
- Upsert profile → persists to disk, survives restart
- Delete profile → removed from disk
- localStorage migration → data imported, old key cleared

**Phase 3 (Batch A)**:
- `write_world_artifact` via `registry.get_capability().execute()` → file written
- `list_world_artifacts` → returns correct list
- Invalid input → returns `AppError`, not panic
- Security audit entry recorded for sensitive operations

**Phase 4**:
- User message triggers tool intent → LLM receives capability-derived tool schemas
- LLM calls `write_world_artifact` → dispatched through `AppRuntime::dispatch` → capability executes → result returned to LLM
- LLM calls a capability NOT in profile's `allowed_capabilities` → blocked by adapter

## Non-Goals

- Do not merge engine and runtime.
- Do not move LLM/TTS provider clients into engine.
- Do not treat frontend character cards as runtime capability policy.
- Do not make MCP endpoints executable until the backend has an adapter, policy, and audit path.
- Do not rename existing public capability IDs without a protocol migration note.
- Do not add tool-calling support to game agents (Werewolf/TRPG) in this plan. Their `AgentTurnRuntime.fetchAgentResponse` interface stays `Promise<string>`.

## First Implementation Slice

The first code slice should be deliberately small to validate the whole chain:

1. **Add backend `AgentProfile` store** — `AgentProfile` struct + `AgentProfileStore` trait + JSON file persistence + default profile creation in bootstrap.
2. **Expose Tauri commands** — `get_agent_profiles`, `upsert_agent_profile`, `delete_agent_profile`.
3. **Move `Agent 编排` panel** from localStorage to Tauri command calls. Keep localStorage read as one-time migration.
4. **Add normalized metadata** to one existing capability (`VisionService` or `WorldArtifactWriteCapability` if created) — verify `extra.ui_category`, `extra.sensitivity`, etc. flow to UI.
5. **Display backend capability metadata** in the Extensions panel under the existing capability list.
6. **Leave LLM tool execution behavior unchanged** — this slice is about backend ownership, not tool dispatch.

This slice proves backend-owned profile policy and UI visibility before touching dialogue tool execution. After that, promote world-artifact tools first because they are already bounded to project data and have lower side-effect risk than browser, file, desktop, camera, or local system controls.
