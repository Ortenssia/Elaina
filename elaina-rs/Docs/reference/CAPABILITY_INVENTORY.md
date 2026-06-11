# Capability Inventory

> Generated: 2026-06-02 during Phase 0.
> Updated: 2026-06-02 after Agent Capability Governance close-out.
>
> The original Phase 0 inventory recorded the old split between hard-coded LLM tools and runtime capabilities. That gap is now closed for production dialogue: LLM-facing tools are generated from registered `CapabilityDescriptor` values, filtered by the active `AgentProfile`, and executed through `AppRuntime::dispatch`.

## Current Governance Summary

| Surface | Current owner | Status |
|---|---|---|
| Capability descriptors | `interface/capability.rs` + implementing modules | Canonical ability contracts. |
| Capability discovery | `ObjectRegistry` | Discovery and schema source only. |
| Agent tool schemas | `service/agent/tool_adapter.rs` | Generated from descriptors; filtered by active profile. |
| Agent tool execution | `service/agent/tool_adapter.rs` -> `AppRuntime::dispatch` | Runtime-admitted and audited. |
| Agent profile policy | `runtime/agent_profile.rs` | Backend source of truth. |
| Profile settings protocol | `runtime/settings/agent_profiles.rs` | UI read/write path. |
| Legacy hard-coded tool execution | Removed from production dialogue | No direct `execute_tool()` fallback remains. |

## Agent-Usable Capabilities

These capabilities may be exposed to the LLM only when the active profile allows them.

| # | Capability ID | Category | Sensitivity | Requires Grant | Execution Model | Implementation |
|---|---|---|---|---|---|---|
| 1 | `capability.world_book_search` | knowledge | safe | false | sync | `service/memory/mod.rs` |
| 2 | `capability.write_world_artifact` | world | safe | false | sync | `service/agent/capabilities.rs` |
| 3 | `capability.list_world_artifacts` | world | safe | false | sync | `service/agent/capabilities.rs` |
| 4 | `capability.read_world_artifact` | world | safe | false | sync | `service/agent/capabilities.rs` |
| 5 | `capability.search_world_artifacts` | world | safe | false | sync | `service/agent/capabilities.rs` |
| 6 | `capability.manage_todos` | world | safe | false | sync | `service/agent/capabilities.rs` |
| 7 | `capability.web_search` | web | sensitive | false | sync | `service/agent/capabilities.rs` |
| 8 | `capability.read_web_page` | web | sensitive | false | sync | `service/agent/capabilities.rs` |
| 9 | `capability.extract_web_links` | web | sensitive | false | sync | `service/agent/capabilities.rs` |
| 10 | `capability.clip_web_page_to_world` | web/world | sensitive | false | sync | `service/agent/capabilities.rs` |
| 11 | `capability.open_elaina_browser` | web | sensitive | false | fire_and_forget | `service/agent/capabilities.rs` |
| 12 | `capability.close_elaina_browser` | web | safe | false | fire_and_forget | `service/agent/capabilities.rs` |
| 13 | `capability.clear_browser_page_cache` | web | safe | false | sync | `service/agent/capabilities.rs` |
| 14 | `capability.read_file` | system | dangerous | true | sync | `service/agent/capabilities.rs` |
| 15 | `capability.set_system_volume` | system | sensitive | false | sync | `service/agent/capabilities.rs` |
| 16 | `capability.change_avatar_skin` | renderer | sensitive | false | fire_and_forget | `service/agent/capabilities.rs` |
| 17 | `capability.read_system_time` | system | safe | false | sync | `service/agent/capabilities.rs` |

## Internal Runtime Capabilities

These capabilities are registered in the runtime, but are not exposed to the LLM by default because `extra.agent_usable` is false.

| # | Capability ID | Category | Sensitivity | Requires Grant | Execution Model | Implementation |
|---|---|---|---|---|---|---|
| 1 | `capability.speech_synthesis` | voice | safe | false | sync | `service/speech/tts.rs` |
| 2 | `capability.speech_recognition` | voice | sensitive | false | sync | `service/speech/asr.rs` |
| 3 | `capability.interactive_voice` | voice | safe | false | sync | `service/speech/interactive_voice.rs` |
| 4 | `capability.renderer_resource` | renderer | safe | false | sync | `renderer/resource.rs` |
| 5 | `capability.vision_analysis` | vision | sensitive | false | sync | `service/vision/service.rs` |
| 6 | `capability.desktop_capture` | vision | dangerous | true | sync | `service/media.rs` |
| 7 | `capability.camera_capture` | vision | dangerous | true | sync | `service/media.rs` |

## Coding-Agent Capabilities (Slices A-E: Registered Backend Surface)

These capabilities are registered in the runtime, but are not exposed to the
LLM (`agent_usable: false`). They are routed through dialogue intent or
runtime commands instead.

| # | Capability ID | Category | Sensitivity | Requires Grant | Execution Model | Implementation |
|---|---|---|---|---|---|---|
| 1 | `capability.coding_agent_read_status` | coding | safe | false | sync | `service/coding_agent/capabilities.rs` |
| 2 | `capability.coding_agent_read_log_tail` | coding | safe | false | sync | `service/coding_agent/capabilities.rs` |
| 3 | `capability.coding_agent_start_session` | coding | dangerous | true | async_session | `service/coding_agent/capabilities.rs` (dual-role Capability + CommandHandler) |
| 4 | `capability.coding_agent_send_message` | coding | dangerous | true | async_session | `service/coding_agent/capabilities.rs` (dual-role Capability + CommandHandler) |
| 5 | `capability.coding_agent_cancel_session` | coding | dangerous | true | async_session | `service/coding_agent/capabilities.rs` (dual-role Capability + CommandHandler) |
| 6 | `capability.coding_agent_collect_diff` | coding | safe | false | sync | `service/coding_agent/capabilities.rs` |
| 7 | `capability.coding_agent_collect_artifacts` | coding | safe | false | sync | `service/coding_agent/capabilities.rs` |
| 8 | `capability.coding_agent_approve_step` | coding | dangerous | true | async_session | `service/coding_agent/capabilities.rs` (dual-role Capability + CommandHandler; all typed actions execute including dep_install/dangerous_command through `spawn_logged_command`) |
| 9 | `capability.coding_agent_discard_session` | coding | dangerous | true | async_session | `service/coding_agent/capabilities.rs` (dual-role Capability + CommandHandler) |

Write capabilities use the dual-role pattern: they implement both `Capability`
(descriptor discovery) and `CommandHandler` (async dispatch). `start_session`
returns `CommandResult::accepted()` and emits `ObjectEvent` lifecycle events.
All write operations go through `AppRuntime::dispatch`.

Current maturity notes:

```text
collect_diff / collect_artifacts  → registered review surfaces; collect_diff persists commit pending approval when changed files exist
approve_step                      → registered; confirms planned start_session approvals, clears pending approval; commit/merge/delete/push/reset execute, dependency_install/dangerous_command execute through spawn_logged_command when approval context carries a concrete command string, otherwise record the decision without blocking the session
discard_session                   → registered, removes session worktree/branch through verified paths
Codex adapter                     → uses SessionProcess::spawn() with goal as CLI arg; send_message attempts adapter-owned `codex exec resume --last` local CLI follow-up before recorded-only fallback
Claude Code adapter               → uses SessionProcess::spawn() with goal as CLI arg; send_message attempts adapter-owned `claude --print --continue` local CLI follow-up before recorded-only fallback
send_message control result       → fake reports delivered; Codex/Claude Code report `local_cli_followup` delivery when the local CLI can be spawned, otherwise recorded-only unsupported_control
cancel_session                    → kills process by persisted PID before marking cancelled
Dialogue routing                  → high-confidence coding intent creates planned sessions with start_session pending approval; approved plans start through runtime-guarded approve_step
Frontend CommandBus controls      → typed session/status/log/start/message/cancel/diff/artifact/approval/discard methods wired
OS Console controls               → session list/detail/log/diff/artifact plus start/inspect/message/cancel/pending-approval approve-or-reject/discard wired, including PlanCardPreview for structured approval context
Mobile controls                   → backend MobileCommandEnvelope, Tauri dispatch_mobile_command, and optional localhost HTTP relay normalize mobile requests into governed AppCommand envelopes; dispatch is gated by ELAINA_MOBILE_AUTH_TOKEN shared-token auth; dedicated mobile app, LAN/remote pairing, device registry, event streaming, and real QQ/social external smoke are tracked in MOBILE_APP_CONTROL_PLANE_PLAN.md and SOCIAL_ACCOUNT_AGENT_PLAN.md
MCP extraction                    → service.coding_agent.adapter.mcp is registered as a configurable JSON-over-stdio bridge with retry support (ELAINA_CODING_AGENT_MCP_RETRIES env) and standard error codes (mcp_contract::error_codes); full MCP JSON-RPC server extraction is future product-maturity work
```

Settings read scopes:

```text
settings_read { scope: "coding_agent_sessions" }
settings_read { scope: "coding_agent_session", id }
settings_read { scope: "coding_agent_recovery_status" }
```

## Historical Gap Closed

The old Phase 0 gap was:

```text
LLM tool schema: hard-coded json in get_agent_tools()
LLM execution:   execute_tool() direct match statement
Runtime policy:  separate ObjectRegistry/AppRuntime path
```

The current path is:

```text
CapabilityDescriptor
  -> AgentProfile.allowed_capabilities
  -> build_agent_tools(registry, profile)
  -> descriptor_to_openai_tool()
  -> LLM tool_call
  -> dispatch_capability_via_runtime()
  -> AppRuntime::dispatch()
  -> SecurityGuard + requires_grant policy + SecurityGrant + audit
  -> Capability::execute()
```

## Important Rules

- `ObjectRegistry` is discovery, not admission.
- `AppRuntime` is the execution authority.
- A capability must have `extra.agent_usable == true` before it can be exposed to an agent profile.
- `extra.requires_grant == true` is deny-by-default unless runtime static policy or a persistent grant allows the call.
- Missing registry, missing active profile, or missing runtime results in no tool exposure or an explicit tool-call error; it never falls back to hard-coded execution.
