# Agent Capability Governance Audit And Fix Plan

Date: 2026-06-02

## Purpose

This document audits the current Agent Capability Governance implementation against the design philosophy already documented in:

- [CORE_INTERNAL_BOUNDARY_STANDARD.md](./CORE_INTERNAL_BOUNDARY_STANDARD.md)
- [BACKEND_PROTOCOL.md](./BACKEND_PROTOCOL.md)
- [AGENT_CAPABILITY_GOVERNANCE_PLAN.md](./AGENT_CAPABILITY_GOVERNANCE_PLAN.md)
- [CAPABILITY_INVENTORY.md](./CAPABILITY_INVENTORY.md)

The code now has the shape of the governance system: profiles, descriptors, registered capabilities, tool adapter, UI console, and compatibility shims. The remaining work is to make the runtime philosophy true in execution, not only in structure.

## Design Baseline

The governing rule from the core boundary standard is:

```text
engine  = what to think or decide
runtime = whether, when, and under whose lifecycle it may run
service = how to perform a concrete application ability
infra   = external provider, file, network, process, and database adapters
```

For agent capabilities, this means:

```text
engine/dialogue chooses an ability
AgentProfile limits what may be shown to the model
runtime decides whether the call may execute
service performs the ability
infra handles external systems
```

The key distinction:

```text
ObjectRegistry is discovery.
AppRuntime is admission, policy, audit, and execution context.
```

Therefore, a tool call must not execute a capability only because the capability exists in `ObjectRegistry`. Registry presence answers "what exists"; runtime dispatch answers "may this actor run this now?"

## Audit Summary

Current implementation status:

| Area | Status | Assessment |
|---|---|---|
| Capability inventory | Implemented | Good foundation. |
| Backend `AgentProfileStore` | Implemented | Active-profile semantics now exist; UI still needs to expose active selection clearly. |
| Capability descriptor metadata | Implemented | Metadata is now partly enforced by runtime policy; `requires_grant` should still be tightened to deny by default. |
| Agent tools promoted to `capability.*` | Implemented | Good structural progress. |
| Tool adapter | Implemented | Canonical path now dispatches through `AppRuntime`; direct dispatch remains as compatibility fallback. |
| UI capability console | Implemented | Useful; profile edits still use direct Tauri compatibility commands instead of the runtime settings protocol. |
| Compatibility cleanup | Partial | Old shims remain; production paths should continue moving toward fail-closed behavior. |

The project is close, but not philosophically complete. The main remaining gap is making the UI, model-route selection, grant enforcement, and compatibility cleanup fully match the runtime-first design.

## Current Update Status

As of 2026-06-02, the local `main` branch contains the following governance update commits after the original Phase 0-6 work:

```text
ea7199e Fix 7: Add Config/agent_profiles.json to .gitignore
484c23e Fix 5: Safe localStorage-to-backend migration with merge verification
7c408a0 Fix 1: Runtime-mediated tool execution via AppRuntime::dispatch
3cf2814 Fix 2: Runtime capability metadata policy enforcement
f505fb6 Fix 3: Fail-closed governance — no fallback to hard-coded tools
72cf69e Fix 4: Active profile semantics
536cfba Fix 6: Move agent profile CRUD to runtime settings protocol surface
```

Validation on this state:

```text
cargo test -p elaina-core -- --test-threads=1  # 195 passed, 6 ignored
cargo check --workspace                         # passed
npm run check:release-gate                      # passed
npm run build                                   # passed, with existing Vite chunk warnings
```

GitHub push status:

```text
git push over HTTPS failed: GitHub credentials unavailable.
git push over SSH failed: local SSH key is not authorized for the repository.
gh auth status reports an invalid token for account Ortenssia.
```

Before pushing these commits, refresh one of the GitHub authentication paths:

```text
gh auth login -h github.com
```

or restore a valid Git Credential Manager HTTPS login / SSH key with access to `Ortenssia/Elaina`.

Once authentication is restored, push with:

```text
git push origin main
```

## Findings

### P1: Tool calls bypass runtime authorization and audit

Current path:

```text
LLM tool_call
  -> service/agent/tool_adapter::dispatch_capability
  -> ObjectRegistry::get_capability
  -> Capability::execute
```

This skips:

- `AppRuntime::dispatch`
- `SecurityGuard`
- persistent `SecurityGrant` lookup
- security audit persistence
- runtime command context

This violates the design baseline: runtime must own admission and audit. It also contradicts `CAPABILITY_INVENTORY.md`, which identified direct tool execution as the main problem to remove.

The fix is not "call a different registry method." The fix is to make every agent tool call become a normal runtime command.

### P1: `requires_grant` metadata is visible but not enforced

Capabilities now expose metadata such as:

```json
{
  "sensitivity": "dangerous",
  "agent_usable": true,
  "requires_grant": true
}
```

But runtime authorization currently protects by `CommandKind` ACL first. It does not automatically deny a capability target whose descriptor says `requires_grant: true`.

This means descriptor metadata is currently informative UI data, not policy.

The fix is to add runtime capability-metadata policy before execution:

```text
if target is capability and descriptor.extra.requires_grant == true:
    mark command protected
    deny unless static ACL or matching SecurityGrant allows it
```

### P1: Profile allow-list is only used during tool exposure, not execution

`build_agent_tools()` filters the tool list by `AgentProfile.allowed_capabilities`, but a model can still hallucinate or replay a tool name that was not exposed.

The adapter must validate the requested capability ID against the active profile immediately before dispatch. Exposure-time filtering is not enough.

Required rule:

```text
Tool is executable only if:
- capability exists
- descriptor.extra.agent_usable == true
- active_profile.allowed_capabilities contains the capability ID
- runtime authorization allows the resulting AppCommand
```

### P1: Governance failure falls back to legacy full tool access

If `build_agent_tools()` fails, dialogue currently falls back to the old hard-coded tool list.

That is the wrong failure mode for a security boundary. A governance failure must fail closed:

```text
build_agent_tools failed -> expose no tools for this turn
```

The deprecated `get_agent_tools()` and `execute_tool()` can remain temporarily for external compatibility, but production dialogue should not fall back to them.

### P1: localStorage migration can delete legacy profiles

Bootstrap creates a default backend profile before the frontend migration runs. The frontend migration checks whether backend profiles exist; because the default profile exists, it deletes `elaina_agent_profiles` from localStorage without importing legacy custom profiles.

This violates the governance plan's migration risk note: silently losing localStorage profiles is a regression.

Correct behavior:

```text
if localStorage has legacy profiles:
    merge them into backend
    verify backend contains every legacy ID
    only then clear localStorage or mark migrated
```

The backend being non-empty must not suppress migration.

### P2: UI profile selection does not drive dialogue execution

The settings UI can select and edit profiles, but dialogue currently loads `agent.elaina.default` directly. Custom profiles, `default_enabled`, and `model_route` are therefore not meaningful for normal conversation.

This creates a false control surface. The UI suggests "this profile controls the agent," while the backend only uses the hard-coded default profile.

Required behavior:

```text
Dialogue turn selects active AgentProfile
active profile controls exposed tools
active profile principal becomes runtime command source
active profile model_route selects provider/model route
```

### P2: Agent profile CRUD is not on the backend protocol surface

The implementation uses direct Tauri commands:

```text
get_agent_profiles
upsert_agent_profile
delete_agent_profile
migrate_agent_profiles_from_localstorage
```

This is usable, but it does not match the backend protocol direction where `runtime.elaina` owns OS-level settings reads/writes through `settings_read` and `settings_write`.

Fix direction:

```text
settings_read  { scope: "agent_profiles" }
settings_write { action: "upsert_agent_profile", profile }
settings_write { action: "delete_agent_profile", id }
settings_write { action: "migrate_agent_profiles", profiles }
```

Direct Tauri commands may remain as compatibility shims for one release, but the UI should move to `dispatch_app_command`.

### P2: Current plan text contains an ambiguity

`AGENT_CAPABILITY_GOVERNANCE_PLAN.md` says tool calls should go through the registry in the Phase 4 diagram, while other sections say runtime dispatch and audit are required.

The corrected principle:

```text
Descriptor lookup may use ObjectRegistry.
Execution must use AppRuntime dispatch.
```

The plan should be amended after the code path is corrected.

### P3: `Config/agent_profiles.json` is not ignored

`Config/agent_profiles.json` is runtime/user state. It should be ignored like `Config/setting.yaml` and local memory databases.

## Target Execution Flow

Correct flow:

```text
UI or dialogue input
  -> runtime/engine starts dialogue turn
  -> DialogueService loads active AgentProfile
  -> build_agent_tools(registry, profile)
  -> LLM receives descriptor-derived tools
  -> LLM emits tool_call(name, args)
  -> ToolAdapter resolves name -> capability ID
  -> ToolAdapter validates capability is still allowed by active profile
  -> ToolAdapter builds AppCommand
       source = profile.principal
       target = capability ID
       kind   = CapabilityInvoke or Custom("agent_tool_call")
       payload = args
       correlation_id = dialogue turn correlation
  -> AppRuntime::dispatch(command)
  -> Runtime applies:
       SecurityGuard static ACL
       capability metadata policy
       SecurityGrant lookup
       security audit
  -> Capability::execute(CapabilityInput with command/security context)
  -> CommandResult payload becomes tool result
  -> LLM continues final answer
```

This keeps the layer split honest:

- `engine/dialogue` chooses that a tool may be useful.
- `AgentProfile` limits what the model sees and may request.
- `runtime` decides whether a requested capability may run.
- `service` implements the capability.

## Concrete Fix Plan

### Fix 1: Runtime-mediated tool execution

Add a runtime dispatch bridge for tool calls.

Preferred shape:

```rust
pub struct AgentToolExecutionContext {
    pub profile: AgentProfile,
    pub correlation_id: Option<String>,
    pub causation_id: Option<String>,
}

pub async fn dispatch_capability_via_runtime(
    runtime: &AppRuntime,
    registry: &ObjectRegistry,
    context: &AgentToolExecutionContext,
    tool_name: &str,
    args: serde_json::Value,
) -> Result<String>
```

Implementation rules:

- Resolve `tool_name` to a full `capability.*` ID.
- Reject the call if the profile does not allow the capability.
- Reject the call if descriptor `agent_usable` is not true.
- Build an `AppCommand`.
- Use `source = profile.principal`, not `engine.dialogue`.
- Dispatch through `AppRuntime::dispatch`.
- Return `CommandResult.payload.result` when present, otherwise serialize the payload.

Avoid strong reference cycles:

- Do not store `Arc<AppRuntime>` inside `DialogueService` if `AppRuntime.registry` stores `DialogueService`.
- Use `Weak<AppRuntime>`, or introduce a small dispatch trait/handle that does not create an ownership cycle.

### Fix 2: Runtime capability metadata policy

Add policy in `AppRuntime::authorize_command_with_audit` or a helper it calls:

```text
if target is registered capability:
    read descriptor.extra.requires_grant
    read descriptor.extra.sensitivity
    read descriptor.extra.agent_usable

    if requires_grant:
        mark protected
        deny unless source is statically allowed or a SecurityGrant matches

    if source starts with "agent.":
        preserve audit context for sensitive/dangerous calls
```

This must happen before persistent grant lookup, so a matching grant can turn the denial into an allow decision.

Security context passed to `CapabilityInput` must include:

```json
{
  "source": "agent.elaina.default",
  "target": "capability.read_file",
  "kind": "agent_tool_call",
  "security": { "...": "..." }
}
```

### Fix 3: Fail closed when governance fails

Change production dialogue behavior:

```text
build_agent_tools error -> log warning -> no tools this turn
missing registry/profile store -> no tools this turn
unknown tool name -> denied tool result
profile disallows tool -> denied tool result
```

Do not fall back to `get_agent_tools()` in normal dialogue.

Compatibility shims may remain for tests or external callers, but their comments must not claim they preserve audit metadata.

### Fix 4: Active profile and model route semantics

Extend `AgentProfileStore`:

```rust
fn active(&self) -> Result<AgentProfile>;
fn set_active(&self, id: &str) -> Result<()>;
```

Rules:

- Exactly one profile is active.
- `default_enabled` should be renamed or treated as `active` in a future schema migration.
- Dialogue uses `active()` instead of hard-coded `agent.elaina.default`.
- UI exposes "set active" rather than only local selection.
- Local selection in the settings panel means "editing this profile"; active means "dialogue uses this profile."

Model route resolution:

```text
profile.model_route = reason_primary -> config.reason_primary
profile.model_route = reason_backup  -> config.reason_backup
profile.model_route = vision_primary -> reject for text dialogue unless explicitly supported
unknown route -> fallback to reason_primary and warn
```

`run_agent_chat_with_tools` should accept the resolved provider/model route instead of always using `config.reason_primary`.

### Fix 5: Safe localStorage migration

Replace current migration condition.

Wrong:

```text
if backend.length > 0:
    delete localStorage
```

Correct:

```text
if legacy localStorage profiles exist and migration marker is absent:
    call migrate_agent_profiles with all legacy profiles
    backend upserts missing IDs and preserves newer existing IDs
    read backend again
    verify every legacy ID exists
    then set migration marker and remove localStorage
```

Backend merge rule:

```text
same id exists:
    keep backend if backend.updated_at >= legacy.updated_at
    otherwise update from legacy
missing id:
    insert legacy
```

Never clear localStorage on migration failure.

### Fix 6: Move profile CRUD to runtime settings protocol

Add settings scopes/actions:

```text
settings_read:
  scope = "agent_profiles"

settings_write:
  action = "upsert_agent_profile"
  action = "delete_agent_profile"
  action = "set_active_agent_profile"
  action = "migrate_agent_profiles"
```

Frontend should call these through `dispatch_app_command`.

Direct Tauri commands can remain temporarily:

```text
get_agent_profiles                       -> compatibility shim
upsert_agent_profile                     -> compatibility shim
delete_agent_profile                     -> compatibility shim
migrate_agent_profiles_from_localstorage -> compatibility shim
```

Removal condition:

- UI no longer uses direct commands.
- Protocol tests cover the settings read/write path.
- One release has shipped with the compatibility commands.

### Fix 7: Ignore runtime profile state

Add to `.gitignore`:

```text
Config/agent_profiles.json
```

If sample profiles are needed, add a separate documented example file under `Docs/` or `Config/examples/`.

## Required Tests

Backend tests:

- `build_agent_tools` exposes only profile-allowed, `agent_usable` capabilities.
- Tool execution rejects a capability not in `profile.allowed_capabilities`.
- Tool execution rejects `requires_grant` capability without grant.
- Tool execution allows `requires_grant` capability with a matching `SecurityGrant`.
- Denied and granted agent tool calls append security audit entries.
- Missing registry/profile store exposes no tools in production dialogue.
- `AgentProfileStore::active()` returns exactly one active profile.
- `set_active()` switches active profile and persists.
- `model_route` resolves to expected provider/model.
- localStorage migration merge preserves legacy custom profiles when backend already contains the default profile.

Frontend tests or smoke checks:

- Extensions panel reads profiles from backend settings surface.
- Selecting a profile for editing does not imply active execution profile unless "set active" is used.
- Active profile badge reflects backend state after refresh.
- Capability toggles persist through backend readback.
- Migration does not remove localStorage until backend verification succeeds.

Release gates:

- Capability inventory expected counts match registered capabilities.
- Security audit includes at least one denied sensitive capability call.
- Agent profile settings scope is included in protocol boundary checks.

## Implementation Order

1. Add `.gitignore` entry for `Config/agent_profiles.json`. Status: done.
2. Fix localStorage migration to merge and verify before deleting. Status: done.
3. Add active-profile semantics in `AgentProfileStore`. Status: done.
4. Add runtime settings scope/actions for agent profiles. Status: backend done; frontend still uses compatibility methods.
5. Change frontend to use runtime settings protocol. Status: pending.
6. Add runtime capability metadata policy. Status: partial; tighten `requires_grant` to deny by default.
7. Change tool adapter execution to use runtime dispatch. Status: done for canonical path; compatibility fallback remains.
8. Remove production fallback to hard-coded tools. Status: partial; fail-closed path exists, but fallback code remains.
9. Wire active profile and model route into dialogue. Status: active profile partly done; `model_route` still pending.
10. Update `AGENT_CAPABILITY_GOVERNANCE_PLAN.md` to clarify discovery vs execution. Status: pending.

The order intentionally fixes data-loss risk before deeper execution refactors, then fixes runtime admission before broadening profile/model behavior.

## Next Update Steps

Use this order for the next implementation pass:

1. Restore GitHub authentication and push the current 15 local commits.
2. Switch `SettingsTabExtensions.tsx` from direct Tauri profile methods to `getAgentProfilesViaProtocol`, `upsertAgentProfileViaProtocol`, `deleteAgentProfileViaProtocol`, `setActiveAgentProfileViaProtocol`, and `migrateAgentProfilesViaProtocol`.
3. Add a visible "set active agent" control in the Agent profile UI. Selecting a row means "edit"; active status means "dialogue uses this profile."
4. Ensure new profiles are not created with `default_enabled: true` unless the user explicitly sets them active.
5. Tighten runtime metadata policy so any `requires_grant: true` capability is denied by default unless a static allow or matching `SecurityGrant` is present.
6. Remove or fail-close the remaining compatibility fallback from dialogue when runtime weak references are unavailable.
7. Wire `AgentProfile.model_route` into dialogue model selection:
   - `reason_primary` uses `config.reason_primary`
   - `reason_backup` uses `config.reason_backup`
   - unsupported routes are rejected or explicitly mapped
8. Add tests for:
   - protocol profile read/write
   - active profile switching from UI-facing settings actions
   - `requires_grant` denial without grant
   - `requires_grant` allow with matching grant
   - model-route selection
9. Update `AGENT_CAPABILITY_GOVERNANCE_PLAN.md` so it states: descriptor lookup may use `ObjectRegistry`; execution must use `AppRuntime::dispatch`.
10. Re-run the full validation set and update release-gate/doc test-count references if the count changes.

## Definition Of Done

The governance work is complete only when all of the following are true:

- Every LLM tool execution is a runtime-dispatched command.
- `ObjectRegistry` is used for discovery, not direct admission.
- `requires_grant` changes observable authorization behavior.
- Agent tool calls preserve profile principal as command source.
- Denied sensitive agent calls create audit entries.
- The UI can answer "what can the active agent do?" from backend state.
- Changing the active profile changes the tool list used by dialogue.
- Changing `model_route` changes the dialogue model route or is explicitly rejected.
- Legacy localStorage profiles migrate without loss.
- Runtime-generated `Config/agent_profiles.json` is not tracked by git.

## Recommended Next Patch

The next code patch should be UI/protocol focused:

1. Change `SettingsTabExtensions.tsx` to use the runtime settings protocol profile methods.
2. Add an explicit active-profile control and active badge.
3. Keep direct Tauri profile commands as compatibility shims only.

After that, tighten `requires_grant` enforcement and wire `model_route` into dialogue.
