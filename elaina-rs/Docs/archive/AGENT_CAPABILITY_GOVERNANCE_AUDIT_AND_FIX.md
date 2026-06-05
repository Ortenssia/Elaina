# Agent Capability Governance Final Audit

Date: 2026-06-02

## Purpose

This document records the final local close-out of the Agent Capability Governance work. It supersedes the earlier audit/fix checklist that still described several already-implemented items as pending.

The governing documents are:

- [CORE_INTERNAL_BOUNDARY_STANDARD.md](../reference/CORE_INTERNAL_BOUNDARY_STANDARD.md)
- [BACKEND_PROTOCOL.md](../reference/BACKEND_PROTOCOL.md)
- [AGENT_CAPABILITY_GOVERNANCE_PLAN.md](./AGENT_CAPABILITY_GOVERNANCE_PLAN.md)
- [CAPABILITY_INVENTORY.md](../reference/CAPABILITY_INVENTORY.md)

## Final Status

The governance loop is now closed for production dialogue tool calls.

| Area | Status | Final state |
|---|---|---|
| Capability inventory | Complete | Agent-facing abilities are registered as `capability.*` descriptors. |
| Backend `AgentProfileStore` | Complete | Profiles persist in backend runtime state; exactly one active profile can be selected. |
| Frontend profile UI | Complete | Settings reads/writes profiles through the runtime settings protocol and shows active/profile capability state. |
| localStorage migration | Complete | Legacy profile data is merged and verified before localStorage is cleared. |
| Capability metadata policy | Complete | `requires_grant: true` is deny-by-default unless static runtime policy or a matching `SecurityGrant` allows it. |
| Tool schema generation | Complete | LLM-facing tools are derived from `CapabilityDescriptor` values filtered by the active profile. |
| Tool execution | Complete | Dialogue tool calls dispatch through `AppRuntime::dispatch`; no direct registry or hard-coded execution fallback remains. |
| Model route | Complete | The active profile's `model_route` selects `reason_primary` or `reason_backup` for tool and normal dialogue paths. |
| Compatibility cleanup | Closed for dialogue | Old hard-coded `get_agent_tools()`, direct `execute_tool()`, and direct `dispatch_capability()` entry points have been removed. |

Git push state is intentionally not covered here; authentication/push is operational repository management, not governance correctness.

## Design Baseline

The core boundary rule is:

```text
engine  = what to think or decide
runtime = whether, when, and under whose lifecycle it may run
service = how to perform a concrete application ability
infra   = external provider, file, network, process, and database adapters
```

For agent tool calls:

```text
engine/dialogue chooses an ability
AgentProfile limits what may be shown to the model
runtime decides whether the call may execute
service performs the ability
infra handles external systems
```

The key distinction is now enforced in code:

```text
ObjectRegistry is discovery.
AppRuntime is admission, policy, audit, and execution context.
```

Registry presence answers "what exists." Runtime dispatch answers "may this actor run this now?"

## Final Execution Flow

```text
UI or dialogue input
  -> runtime/engine starts dialogue turn
  -> DialogueService loads active AgentProfile
  -> build_agent_tools(registry, profile)
  -> LLM receives descriptor-derived tools
  -> LLM emits tool_call(name, args)
  -> ToolAdapter resolves name -> capability ID
  -> ToolAdapter validates:
       capability exists
       descriptor.extra.agent_usable == true
       active_profile.allowed_capabilities contains the ID
  -> ToolAdapter builds AppCommand
       source = profile.principal
       target = capability ID
       kind   = Custom("agent_tool_call")
       payload = args
  -> AppRuntime::dispatch(command)
  -> Runtime applies:
       SecurityGuard static ACL
       capability metadata policy
       SecurityGrant lookup
       security audit
  -> Capability::execute(CapabilityInput with command/security context)
  -> CommandResult payload becomes the LLM tool result
  -> LLM continues final answer
```

If any required governance component is missing, the turn fails closed:

```text
missing registry       -> no tools exposed / tool call rejected
missing active profile -> tool call rejected
missing AppRuntime     -> tool call rejected
expired Weak runtime   -> tool call rejected
disallowed capability  -> tool call rejected
non-agent-usable desc  -> tool call rejected
requires_grant denied  -> runtime denial and audit
```

## Closed Findings

### P1: Tool calls bypass runtime authorization and audit

Closed.

Production dialogue no longer calls a direct `ObjectRegistry` execution shim and no longer falls back to hard-coded helper dispatch. The only execution bridge left for dialogue is `dispatch_capability_via_runtime()`, which builds an `AppCommand` and calls `AppRuntime::dispatch()`.

### P1: `requires_grant` metadata is visible but not enforced

Closed.

Runtime authorization now reads registered capability metadata before execution. Capabilities with `extra.requires_grant == true` are protected by default and require either a static runtime allow rule or a matching persistent `SecurityGrant`.

### P1: Profile allow-list is only used during tool exposure

Closed.

The active profile filters tool exposure and is checked again immediately before dispatch. A hallucinated, replayed, or manually inserted tool name is denied unless the active profile allows the resolved `capability.*` ID.

### P1: Governance failure falls back to legacy full tool access

Closed.

Dialogue now exposes an empty tool list when governance is not attached or descriptor conversion fails. If a tool call somehow appears without runtime governance, it returns an explicit error string instead of executing.

The old public hard-coded tool schema/execute entry points were removed from `service/agent/tools.rs`. That module now only contains helper functions used by registered capability wrappers.

### P1: localStorage migration can delete legacy profiles

Closed.

Frontend migration now calls the runtime settings protocol, backend merge preserves the newest profile per ID, and localStorage is cleared only after readback verification confirms every legacy profile exists in backend state.

### P2: UI profile selection does not drive dialogue execution

Closed.

Dialogue uses `AgentProfileStore::active()`. The settings panel distinguishes editing selection from active execution state, and the active badge reflects backend state after refresh.

### P2: Agent profile CRUD is not on the backend protocol surface

Closed for UI.

The settings UI uses:

```text
settings_read  { scope: "agent_profiles" }
settings_write { action: "upsert_agent_profile", profile }
settings_write { action: "delete_agent_profile", id }
settings_write { action: "set_active_agent_profile", id }
settings_write { action: "migrate_agent_profiles", profiles }
```

Direct Tauri profile commands remain registered as external compatibility commands, but the UI no longer depends on them for normal profile management.

### P2: Plan text confused registry discovery with execution

Closed.

The plan now states the same rule as code: descriptor lookup and schema generation may use `ObjectRegistry`; executable agent tool calls must go through `AppRuntime::dispatch`.

### P3: `Config/agent_profiles.json` is tracked risk

Closed.

`Config/agent_profiles.json` is ignored as runtime/user state.

## Remaining Compatibility Surface

The remaining compatibility surface is intentionally outside the production dialogue execution path:

- Direct Tauri profile commands still exist for external callers and migration safety.
- UI MCP endpoint settings are still a local draft surface unless/until a backend MCP adapter is built.
- `service/agent/tools.rs` still owns helper functions reused by capability wrappers, but it no longer exposes LLM-facing hard-coded schemas or a direct execute function.

These are not runtime admission bypasses for dialogue.

## Tests Added In Final Close-Out

The final close-out added regression tests for the exact behavior that previously allowed fallback execution:

- Missing capability registry rejects runtime-governed tool execution.
- Missing active agent profile rejects unaudited tool execution.
- Missing or expired `AppRuntime` rejects unaudited tool execution.

## Final Validation

Latest local validation for this final governance state:

```text
cargo test -p elaina-core -- --test-threads=1  # 201 passed, 6 ignored
cargo check --workspace                         # passed
npm run build                                   # passed
```

`npm run build` includes TypeScript, protocol boundary, window shell, release gate, core boundary checks, and Vite production build. The only frontend output was the existing Vite chunk-size/dynamic-import warnings.

## Definition Of Done

All governance requirements for production dialogue are satisfied when:

- Every LLM tool execution is a runtime-dispatched command.
- `ObjectRegistry` is used for discovery, not direct admission.
- `requires_grant` changes observable authorization behavior.
- Agent tool calls preserve profile principal as command source.
- Denied sensitive agent calls create audit entries.
- The UI can answer "what can the active agent do?" from backend state.
- Changing the active profile changes the tool list used by dialogue.
- Changing `model_route` changes the dialogue model route or falls back with an explicit warning.
- Legacy localStorage profiles migrate without loss.
- Runtime-generated `Config/agent_profiles.json` is not tracked by git.

In the current local code state, this definition is met for the Agent Capability Governance scope.
