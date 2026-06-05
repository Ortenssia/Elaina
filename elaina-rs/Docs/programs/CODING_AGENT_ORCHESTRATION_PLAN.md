# Coding Agent Orchestration Plan

## Purpose

This document defines the technical route for letting users ask Elaina to
coordinate local coding agents such as Codex and Claude Code.

The goal is not to make Elaina become a coding agent. The goal is to make
Elaina the runtime control plane that understands the user, routes intent,
requests permission, starts the right local tool on the PC, tracks the work,
and reports progress back to every interaction surface, including a future
mobile app.

Target statement:

```text
Elaina does not replace Codex or Claude Code.
Elaina coordinates installed PC tools as detachable, governed capabilities.
```

## Verified Implementation Status (2026-06-02)

| Phase | Status | Key deliverable |
|---|---|---|
| Phase 0 | ✅ Complete | This document + CAPABILITY_INVENTORY.md coding-agent section |
| Phase 1 | ✅ Complete | Session DTOs, file-backed store (5 tests), read-only capability descriptors, settings read scopes |
| Phase 2 | ✅ Complete | `CodingToolAdapter` trait, fake adapter (4 tests), MCP contract types, `AdapterRegistry` (3 tests) |
| Phase 3 | ✅ Complete | Write capabilities registered as dual-role `CommandHandler`s. Worktree-first start. Codex/Claude adapters use `SessionProcess::spawn()` with PID/worktree persistence. Control daemon for durable same-runtime follow-up delivery. Restart recovery module with PID-based detection and `lost_process` terminal cause. |
| Phase 4 | ✅ Complete | `collect_diff` covers staged + unstaged + untracked files. `approve_step` executes typed commit/merge/delete/push/reset/dependency_install/dangerous_command actions, with dep/danger commands dispatched through `spawn_logged_command` when context provides a command string. Full integration tests for worktree→diff→approve/discard flow (12 tests). |
| Phase 5 | ✅ Complete | Dialogue `coding_intent.rs` creates planned sessions with `pending_approval.action_kind = "start_session"`. OS Console Approve/Reject through `coding_agent_approve_step`. `send_message` returns structured `last_control_result` with three-tier delivery: control daemon (same-runtime) → local CLI follow-up (one-shot) → recorded-only (unsupported). Codex/Claude `cancel_session` kills daemon before PID-based process termination. MCP bridge adapter with retry (configurable via `ELAINA_CODING_AGENT_MCP_RETRIES`). Mobile `dispatch_mobile_command` Tauri entrypoint with shared-token auth. `settings_read { scope: "coding_agent_recovery_status" }` exposes restart recovery scan results. |
| Phase 6 | Future | mobile app pairing/event streaming, real QQ/social external smoke and productization, MCP JSON-RPC server extraction, and WSL/Sandbox/Remote isolation |

**Current validation:**
```text
cargo test -p elaina-core:  303 passed, 0 failed, 6 ignored
npm run check:release-gate from Web/:  Release gate check passed
```

**Current executable surface (all 9 capabilities registered):**
```text
service.coding_agent                              → registered in ObjectRegistry
service.coding_agent.adapter.codex                → installed? depends on local CLI
service.coding_agent.adapter.claude_code          → installed? depends on local CLI
service.coding_agent.adapter.mcp                  → installed? depends on ELAINA_CODING_AGENT_MCP_COMMAND
service.coding_agent.adapter.fake                 → always installed (test-only)
capability.coding_agent_read_status               → read-only, sync
capability.coding_agent_read_log_tail             → read-only, sync
capability.coding_agent_start_session             → dual-role CommandHandler, async_session
capability.coding_agent_send_message              → dual-role CommandHandler, async_session
capability.coding_agent_cancel_session            → dual-role CommandHandler, async_session
capability.coding_agent_collect_diff              → read-only, sync
capability.coding_agent_collect_artifacts         → read-only, sync
capability.coding_agent_approve_step              → dual-role CommandHandler, async_session
capability.coding_agent_discard_session           → dual-role CommandHandler, async_session
settings_read { scope: "coding_agent_sessions" }
settings_read { scope: "coding_agent_session", id }
```

**Deferred to future:**
```text
MCP JSON-RPC server extraction                     → Detachable MCP JSON-RPC server as standalone process
WSL/Sandbox/Remote isolation                       → Phase 6 containment modes
```

## Completion Route From Current Foundation

The current codebase has moved past the read-only foundation. The remaining
work is no longer "add a coding agent capability"; it is to close the runtime
loops that make the capability controllable, reviewable, and detachable.

MCP is still the preferred long-term boundary. The reason not to extract MCP
immediately is that the stable contract must first prove how Elaina starts,
messages, cancels, reviews, approves, persists, and resumes a local coding
session. Once those loops are stable, MCP becomes a detachable transport around
known behavior instead of a premature abstraction.

### Closure Loop 1: Session Control

Goal: a user request can start a session, send follow-up text, observe logs,
cancel it, and recover status after restart without reaching around Elaina's
runtime.

Current evidence:

```text
done  - session_id is generated before worktree creation and adapter start
done  - worktree_path, worktree_branch, and pid are persisted
done  - Codex and Claude Code adapters both use SessionProcess::spawn()
done  - cancel_session kills the process by persisted PID before marking cancelled
done  - goal is passed as primary CLI argument to Codex/Claude spawn
done  - send_message appends message text to session.log and writes structured messages.jsonl
done  - send_message returns `last_control_result`: fake delivers through a test control channel; Codex/Claude Code attempt `local_cli_followup` delivery and report recorded-only `unsupported_control` only when the local CLI is unavailable
```

Implementation route:

1. Keep `CodingToolAdapter` as the only service-facing boundary.
2. Add an adapter-owned remote-control/PTY or MCP daemon for same-runtime
   cancellation and restart-resilient Codex/Claude Code message delivery.
3. Define restart behavior explicitly: either reattach through a durable
   control channel, or downgrade active sessions to observable-only with a
   clear diagnostic.
4. Verify Codex and Claude Code CLI invocation contracts locally. The adapter
   may use subprocesses internally, but Elaina must treat those details as
   adapter mechanics, not core architecture.
5. Emit exactly one terminal event per session and make terminal causes
   deterministic (`completed`, `failed`, `cancelled`, `lost_process`,
   `unsupported_control_channel`, `local_cli_followup_failed`).

Primary files:

```text
crates/core/src/interface/coding_adapter.rs
crates/core/src/service/coding_agent/runner.rs
crates/core/src/service/coding_agent/session.rs
crates/core/src/infra/coding_agent/process.rs
crates/core/src/infra/coding_agent/codex.rs
crates/core/src/infra/coding_agent/claude_code.rs
```

Acceptance evidence:

```text
start_session(fake or local adapter) -> accepted -> session.json persists pid/worktree
send_message(running session)        -> text reaches adapter control path or reports unsupported
cancel_session(running session)      -> process exits or records lost/unsupported control
restart runtime                      -> session status is readable and honest
```

### Closure Loop 2: Review And Approval

Goal: a coding session can produce a diff/artifact review, then apply only the
user-approved action.

Current evidence:

```text
done  - collect_diff and collect_artifacts are registered
done  - discard_session removes the session worktree
done  - collect_diff persists a session-scoped commit pending approval when
        changed files are present
done  - approve_step executes typed commit, merge_to_base, delete, push, and reset actions
done  - approve_step clears persisted pending approval and updates session
        lifecycle status without dropping adapter-owned JSON fields
done  - fake start -> diff -> discard integration test passes (3 tests in `tests.rs`)
done  - store test proves pending approval updates preserve adapter extra fields
open  - dependency_install and dangerous_command are recorded-only (require tool-specific CLI knowledge)
open  - merge_to_base must be integration-tested against a real worktree branch with changes
```

Implementation route:

1. Treat `approve_step` as a typed action executor, not a free-form shell
   bridge.
2. Convert every approval action into a structured request with `session_id`,
   target path/branch/ref, user source, and correlation metadata.
3. Harden `push` and `reset` behind explicit UI approval and integration
   tests; implement dependency-install through adapter-specific policy gates
   only after the UI approval flow exists.
4. Keep destructive actions impossible without explicit visible approval and an
   audit record.
5. Add a full fake-adapter integration route that creates a change, collects a
   diff, approves or discards, and proves the main checkout remains unchanged
   unless merge/apply was approved.

Primary files:

```text
crates/core/src/service/coding_agent/capabilities.rs
crates/core/src/service/coding_agent/session.rs
crates/core/src/infra/coding_agent/git_worktree.rs
crates/core/src/infra/coding_agent/diff.rs
crates/core/src/security/*
```

Acceptance evidence:

```text
collect_diff(session)       -> reviewable patch rooted at session worktree
collect_diff(changed)       -> session status becomes waiting_approval
approve_step(commit)        -> creates a commit in the session worktree
approve_step(merge_to_base) -> applies the reviewed branch into the base checkout
approve_step(decision)      -> pending_approval is removed from session.json
discard_session(session)    -> removes worktree without touching base checkout
```

### Closure Loop 3: Dialogue Approval

Goal: Elaina can understand a coding request, propose a session plan, ask for
approval, dispatch only after approval, and continue reporting the session.

Current evidence:

```text
done  - DialogueService calls coding_intent.rs
done  - high-confidence coding requests create a planned session with
        `pending_approval.action_kind = "start_session"` instead of spawning
        Codex/Claude immediately
done  - `CodingSessionPlan` DTO bridges intent detection → planned session
        approval state
done  - approving a start_session pending approval starts the adapter through
        the runtime-guarded approve_step handler and reuses the planned session ID
done  - dialogue `CodingSessionPlan` now includes a `PlanCard` with structured
        may_do/will_not_do/risk/adapter/network info for rich OS Console rendering
```

Implementation route:

1. Done: split intent detection from execution; intent creates a
   `CodingSessionPlan` and planned session.
2. Done: present the plan as a session-scoped approval request before any real
   adapter starts.
3. Start the adapter only after the approval grant is recorded.
4. Return session status and next user action in dialogue replies.
5. Keep dialogue generic: it may choose `codex`, `claude_code`, `fake`, or
   later `mcp`, but never hard-code tool mechanics.

Primary files:

```text
crates/core/src/service/dialogue/coding_intent.rs
crates/core/src/service/dialogue/service.rs
crates/core/src/service/coding_agent/capabilities.rs
crates/core/src/security/*
```

Acceptance evidence:

```text
low confidence message  -> asks a clarifying question
high confidence message -> creates plan and waits for visible approval
approved plan           -> starts adapter via runtime-guarded approve_step
running session         -> dialogue can summarize status/log/diff next steps
```

### Closure Loop 4: PC Operator Surface

Goal: the PC Elaina UI gives users an operator surface for sessions instead of
requiring direct filesystem, terminal, or debug-tool access.

Current evidence:

```text
done  - CommandBus typed methods exist for session list/read, status/log,
        start, send-message, cancel, collect-diff, collect-artifacts,
        approve-step, and discard
done  - Settings controller owns coding-agent session list/detail/diff/artifact
        state and routes start/inspect/send/cancel/approve/discard through
        CommandBus
done  - OS Console Coding Agents panel renders empty/active session states,
        session metadata, log tail, diff, artifacts, diagnostics, and
        start/inspect/message/cancel/discard controls
done  - OS Console exposes Approve/Reject buttons for pending approvals and
        routes decisions through `coding_agent_approve_step`
done  - backend diff review now creates the pending approval consumed by those
        OS Console buttons
done  - non-fake adapter start has a visible PC confirmation and requests
        `ask_before_mutation`
done  - dialogue-created planned sessions appear as pending approvals and can
        be approved/rejected through the OS Console controls
done  - Codex/Claude `send_message` uses three-tier delivery: control daemon →
        local CLI follow-up → recorded-only
done  - Rich card-style plan presentation: `CodingSessionPlan.card` with
        `PlanCard` (may_do/will_not_do/risk_badge/adapter_icon); OS Console
        `PlanCardPreview` renders structured cards for pending approvals
done  - Control daemon (`control_daemon.rs`) for same-runtime durable follow-up
        delivery; honest `reattachable: false` reporting after restart
```

Implementation route:

1. Add typed `CommandBus` methods for all coding-agent reads and writes. Done.
2. Add an OS Console or Coding panel with empty, starting, running,
   waiting-approval, finished, failed, cancelled, and archived states.
3. Show log tail, session metadata, worktree path, adapter, terminal cause,
   diff/artifacts, and pending approvals.
4. Route approve/cancel/discard through `CommandBus`; no frontend code should
   call filesystem or shell directly.
5. Make the UI protocol match the future mobile protocol exactly.

Primary files:

```text
Web/src/Service/commandBus.ts
Web/src/Service/runtimeSnapshot.ts
Web/src/UI/Settings/SettingsTabOSConsole.tsx
Web/src/UI/*
Docs/reference/BACKEND_PROTOCOL.md
```

Acceptance evidence:

```text
CommandBus.readCodingAgentSessions()
CommandBus.readCodingAgentSession(id)
CommandBus.readCodingAgentStatus(sessionId?)
CommandBus.readCodingAgentLogTail(sessionId)
CommandBus.startCodingAgentSession(plan)
CommandBus.sendCodingAgentMessage(sessionId, text)
CommandBus.cancelCodingAgentSession(sessionId)
CommandBus.collectCodingAgentDiff(sessionId)
CommandBus.collectCodingAgentArtifacts(sessionId)
CommandBus.approveCodingAgentStep(sessionId, approval)
CommandBus.discardCodingAgentSession(sessionId)
```

### Closure Loop 5: Mobile Control Plane

Goal: a future mobile app can ask PC Elaina to operate local PC tools without
becoming a remote shell.

Implementation route:

1. Mobile sends governed `MobileCommandEnvelope` requests that normalize into
   the same `AppCommand` envelopes as the PC UI. Done for the backend DTO,
   validation path, shared-token auth gate, and Tauri `dispatch_mobile_command`
   transport entrypoint.
2. PC Elaina remains the authority holder for filesystem, git, adapters, and
   approval policy.
3. Mobile receives `ObjectEvent`/status envelopes, not raw process handles,
   shell access, or direct worktree authority.
4. Every mobile action carries source, device identity, correlation ID, and
   approval context. Done for `source = mobile.<device_id>`,
   `mobile_device_id`, `requested_from = "mobile"`, `approved_by`,
   correlation, causation metadata, and non-secret `mobile_auth` context.
5. Mobile may request a session, approve a prepared plan, monitor progress,
   approve final actions, or cancel/discard; it must not directly run Codex,
   Claude Code, git, or MCP. Backend envelope validation now rejects remote
   shell-shaped targets and only allows dialogue entry, settings reads, and
   coding-agent capability targets.

Acceptance evidence:

```text
done: mobile request -> shared-token-gated dispatch_mobile_command -> MobileCommandEnvelope -> PC runtime AppCommand -> security guard -> coding capability
done: mobile HTTP command relay (axum-based localhost server, ELAINA_MOBILE_HTTP_PORT + ELAINA_MOBILE_AUTH_TOKEN, POST /mobile/command + /mobile/health)
done: PC event -> mobile status/log/diff/approval view
done: mobile approve -> same approve_step path as PC UI
```

### Closure Loop 6: MCP Extraction

Goal: after the local adapter behavior is stable, expose it as a detachable MCP
capability so Codex, Claude Code, or other coding tools can be swapped without
rewiring Elaina core.

Implementation route:

1. Keep `CodingToolAdapter` as the stable in-process contract.
2. Map the current `mcp_contract.rs` payloads onto an MCP server/client. First
   bridge is now wired as `service.coding_agent.adapter.mcp`, using
   `ELAINA_CODING_AGENT_MCP_COMMAND` plus optional
   `ELAINA_CODING_AGENT_MCP_ARGS_JSON` for JSON-over-stdio calls.
3. Put transport mechanics in `infra/coding_agent` or a plugin process.
4. Keep subprocess usage hidden inside adapters. Subprocess is acceptable as a
   local implementation detail because it automatically benefits from installed
   CLI updates and keeps Elaina from reimplementing Codex or Claude Code.
5. Make MCP detachable: disabling the MCP adapter must leave fake/local
   adapters and the session store behavior intact.

Acceptance evidence:

```text
adapter = fake/local/mcp all satisfy CodingToolAdapter
Elaina core sees no MCP transport details
MCP bridge receives typed start/message/cancel/status requests
MCP removal does not break PC-local adapter operation
```

### Closure Loop 7: Release Evidence

Goal: every closed loop has tests or manual acceptance evidence before the
document claims it is complete.

Minimum validation after the next implementation pass:

```powershell
cargo test -p elaina-core coding_agent -- --test-threads=1
cargo test -p elaina-core -- --test-threads=1
cargo check --workspace
npm run check:protocol
npm run check:release-gate
npm run build
```

Documentation must stay synchronized across:

```text
Docs/programs/CODING_AGENT_ORCHESTRATION_PLAN.md
Docs/reference/CAPABILITY_INVENTORY.md
Docs/reference/BACKEND_PROTOCOL.md
Docs/OBJECT_ARCHITECTURE_STATUS.md
```

The feature is not complete until the acceptance evidence for loops 1-5 is
green. MCP extraction is a follow-on boundary extraction, not the first usable
PC-control milestone.

### Slice A: Runtime Write Capabilities

Goal: prove that the public runtime path can start and control a coding-agent
session without invoking real local tools yet.

Files to update:

```text
crates/core/src/service/coding_agent/capabilities.rs
crates/core/src/service/coding_agent/runner.rs
crates/core/src/service/coding_agent/events.rs
crates/core/src/infra/loader/bootstrap.rs
Docs/reference/CAPABILITY_INVENTORY.md
Docs/reference/BACKEND_PROTOCOL.md
```

Register these descriptors:

```text
capability.coding_agent_start_session
capability.coding_agent_send_message
capability.coding_agent_cancel_session
```

Implementation rules:

- Write capabilities are dual-role capability objects: `Capability` for
  descriptor discovery and `CommandHandler` for async command execution.
- `start_session` returns `CommandResult::accepted()`, not `finished`.
- The first runnable backend is `fake`, so tests prove runtime wiring without
  depending on local Codex or Claude Code installations.
- All write operations enter through `AppRuntime::dispatch`.
- Start/cancel/send-message preserve command source, correlation ID, and audit
  context.

Exit criteria:

```text
AppRuntime::dispatch(target = capability.coding_agent_start_session, adapter = fake)
  -> accepted
  -> emits coding_agent_session_started
  -> writes .elaina/coding_sessions/<id>/session.json
  -> settings_read { scope: "coding_agent_session", id } returns the session
```

### Slice B: Worktree-First Session Start

Goal: make repository mutation safe before real tools can edit anything.

Files to update:

```text
crates/core/src/service/coding_agent/runner.rs
crates/core/src/service/coding_agent/session.rs
crates/core/src/infra/coding_agent/git_worktree.rs
crates/core/src/infra/coding_agent/fake.rs
```

Implementation rules:

- Start creates a worktree before invoking any real adapter.
- `workspace_root` must be an existing git repository.
- Session JSON records `worktree_path`, `worktree_branch`, and `base_ref`.
- Fake adapter starts inside the worktree path, proving cwd handoff without
  external CLI risk.
- Failure to create a worktree creates a failed session record with
  `terminal_cause.kind = "worktree_error"`.

Exit criteria:

```text
start_session(fake, workspace_root = repo)
  -> creates .elaina/coding_sessions/<id>/worktree
  -> creates branch elaina-fake/<id>
  -> never mutates the main checkout
```

### Slice C: Real Local Tool Execution

Goal: make installed Codex and Claude Code usable behind the same adapter
contract.

Files to update:

```text
crates/core/src/infra/coding_agent/process.rs
crates/core/src/infra/coding_agent/codex.rs
crates/core/src/infra/coding_agent/claude_code.rs
crates/core/src/service/coding_agent/runner.rs
crates/core/src/service/coding_agent/store.rs
```

Implementation rules:

- `CodexAdapter` and `ClaudeCodeAdapter` call `SessionProcess::spawn()` with
  explicit command/args and cwd set to the session worktree.
- Adapter-specific CLI flags live only in `infra/coding_agent/*`.
- Before locking the invocation shape, manually verify local CLI behavior with
  `codex --help` and `claude --help`; do not encode assumptions in service or
  dialogue code.
- Process monitor updates `session.json` and emits exactly one terminal event.
- Missing CLI remains a recoverable diagnostic, not a runtime crash.

Exit criteria:

```text
start_session(codex or claude_code)
  -> accepted
  -> process pid recorded
  -> log file receives output
  -> terminal status becomes finished, failed, or cancelled
```

### Slice D: Review And Approval Loop

Goal: let the user safely decide what happens to completed work.

Files to update:

```text
crates/core/src/service/coding_agent/capabilities.rs
crates/core/src/service/coding_agent/approval.rs
crates/core/src/infra/coding_agent/diff.rs
crates/core/src/infra/coding_agent/git_worktree.rs
crates/core/src/runtime/settings/coding_agent.rs
```

Register these descriptors:

```text
capability.coding_agent_collect_diff
capability.coding_agent_collect_artifacts
capability.coding_agent_approve_step
capability.coding_agent_discard_session
```

Implementation rules:

- `collect_diff` and `collect_artifacts` are read-only but still runtime
  capabilities so they share protocol and audit context.
- `approve_step` handles approval decisions; it does not silently execute
  arbitrary actions.
- `discard_session` marks or archives state and verifies all filesystem paths
  stay inside `.elaina/coding_sessions`.
- Commit, merge, push, dependency install, reset, delete, and dangerous command
  approvals remain separate approval kinds.

Exit criteria:

```text
finished session
  -> collect_diff returns changed files + bounded diff
  -> approval request is visible
  -> approved action is audited
  -> rejected action leaves main workspace unchanged
```

### Slice E: Dialogue And Mobile-Ready Surface

Goal: let a user ask Elaina for coding work in natural language while PC UI and
future mobile clients use the same protocol.

Files to update:

```text
crates/core/src/service/dialogue/coding_intent.rs
crates/core/src/service/dialogue/service.rs
crates/core/src/service/dialogue/chat_runner.rs
Web/src/Service/commandBus.ts
Web/src/UI/Settings/SettingsTabOSConsole.tsx
```

Implementation rules:

- `detect_coding_intent()` becomes a gate that creates a session proposal, not
  a raw shell command.
- Medium-confidence requests ask a clarifying question before dispatch.
- High-confidence requests still ask for user approval before start unless a
  future profile explicitly grants a safe auto-start policy.
- Dialogue never branches on Codex/Claude behavior; it only selects an adapter
  ID and sends a generic coding-agent command.
- Mobile clients send the same `AppCommand` envelopes and receive the same
  `ObjectEvent` envelopes as the PC UI.

Exit criteria:

```text
User: "让 Codex 帮我修一下这个测试"
  -> Elaina proposes adapter + workspace + goal
  -> user approves
  -> runtime dispatches capability.coding_agent_start_session
  -> UI/mobile can read status and log tail
```

### Slice F: MCP Extraction

Goal: turn the local adapter mechanics into a detachable capability server
without changing Elaina's public protocol.

Implementation rules:

- The first true MCP server should implement the existing
  `McpCodingRequest`/`McpCodingResponse` shape before adding new fields.
- Direct subprocess adapters remain valid local fallbacks.
- MCP transport details stay in `infra/coding_agent` or a plugin process; they
  must not leak into dialogue, runtime settings, or frontend command naming.
- The mobile app still talks to PC Elaina, not directly to MCP, Codex, Claude
  Code, git, or shell.

Exit criteria:

```text
service.coding_agent.adapter.mcp
  -> satisfies the same CodingToolAdapter contract
  -> starts sessions through the same runtime capabilities
  -> preserves audit, correlation, settings-read, and event semantics
```

## Design Thesis

The correct product shape is:

```text
Mobile Elaina
  -> PC Elaina Runtime
  -> Coding Agent Capability
  -> MCP adapter
  -> locally installed Codex / Claude Code
  -> git worktree, logs, diffs, tests, and terminal events
```

MCP is the preferred capability boundary because it makes the coding-agent
surface detachable and replaceable. A concrete MCP server may still use local
subprocesses internally to launch `codex` or `claude`; that subprocess detail
must not leak into Elaina core.

In other words:

```text
Elaina sees MCP capability contracts.
The MCP adapter owns local tool mechanics.
```

### MCP Maturity Note

The MCP endpoint surface no longer exists only as a frontend draft:
`infra/coding_agent/mcp.rs` registers `service.coding_agent.adapter.mcp` as a
configurable JSON-over-stdio bridge. It is installed only when
`ELAINA_CODING_AGENT_MCP_COMMAND` is configured, and unconfigured use writes a
visible failed session instead of pretending the bridge exists.

MCP is the preferred external boundary. The first executable bridge is a
runtime adapter, not just a document: Elaina core still depends only on
`CodingToolAdapter`, while the MCP bridge owns the external process mechanics.
True MCP JSON-RPC servers (`coding-agent-mcp-codex` as a standalone process)
still need hardening after the local session, review, approval, and UI control
paths are stable.

Elaina core must never depend on MCP transport details. The adapter hides
whether it talks to a local CLI via stdio or to a remote MCP transport.

## Architecture Fit

This feature must follow the current core boundary standard:

```text
engine  = decides what to delegate and how to explain it
runtime = decides whether, when, and under whose lifecycle it may run
service = exposes the coding-agent application ability
infra   = connects to MCP, local processes, git, filesystem, and logs
UI      = displays status and asks for approval
```

Layer responsibilities:

| Layer | Responsibility |
|---|---|
| `engine.dialogue` | Detect coding-agent intent through the dialogue intent path (initially a conservative keyword or classifier gate), ask clarifying questions, decide when summarization is needed. |
| `runtime.elaina` | Own permission, security grants, audit, task records, action plans, cancellation, and event lifecycle. |
| `service/coding_agent` | Define coding-agent sessions, capability descriptors, adapter selection, result normalization, and LLM-backed progress summarization through existing configured LLM providers. |
| `infra/coding_agent` | Implement MCP client/adapters, local CLI process integration inside adapters (`SessionProcess` with its own lifecycle — not `ExternalProcessSupervisor`), git worktrees, log capture, and diff collection. |
| `Web` / future mobile UI | Send protocol commands, show sessions, stream logs, approve sensitive steps, and review final artifacts. |

### Relationship With `service/agent`

`service/agent` and `service/coding_agent` serve different execution models on
purpose:

| | `service/agent` | `service/coding_agent` |
|---|---|---|
| Invoked by | `engine.dialogue` → LLM tool-call | `engine.dialogue` → user coding intent |
| Calls | `capability.*` (Elaina's own abilities) | External CLI tools (Codex, Claude Code) |
| Lifetime | Single LLM turn → `CapabilityOutput` | Long session (minutes → days) → `ObjectEvent` stream |
| Security | `AppRuntime::dispatch` | `AppRuntime::dispatch` (same path) |
| Exposed as LLM tool? | Yes — `build_agent_tools()` | No — routed to a separate execution path |

Both use `AppRuntime::dispatch` so `SecurityGuard`, `requires_grant` policy,
`SecurityGrant` lookup, and audit apply identically.

Coding-agent capabilities live in `ObjectRegistry` alongside existing
capabilities, tagged with `extra.execution_model: "async_session"` so the tool
adapter and UI know they are long-running, not immediate-return.

Elaina must not add Codex or Claude Code branches directly inside
`DialogueService`, Tauri command handlers, or frontend local state.

## Object And Capability Model

### Provider Strategy: Adapters, Not Providers

Codex and Claude Code are **externally-installed tools**, not model-inference
providers. They do not belong in `ProviderKind`.

```text
ProviderKind::Llm / Tts / Asr / ...  <- Elaina's own inference providers
                                        (API keys, model routing, health checks)

codex                                  <- adapter label for an installed CLI
claude_code                            <- adapter label for an installed CLI
mcp                                    <- adapter label for an MCP-based tool bridge
```

The adapters implement a new, lightweight trait — not `Provider`:

```rust
// interface/coding_adapter.rs
trait CodingToolAdapter: AppObject {
    fn tool_name(&self) -> &str;            // "codex", "claude_code"
    fn is_installed(&self) -> bool;         // CLI availability check
    async fn start_session(&self, ...) -> Result<SessionHandle>;
    async fn send_message(&self, ...) -> Result<...>;
    async fn cancel_session(&self, ...) -> Result<()>;
    // ...
}
```

The trait belongs in `interface` if it is implemented by `infra/coding_agent`;
otherwise `infra` would have to import `service`, violating the core dependency
rules. `service/coding_agent` owns the application behavior that consumes the
trait, while `infra/coding_agent` owns concrete local process, MCP, git, and log
mechanics.

A future built-in coding agent would **consume** the existing `ProviderKind::Llm`
(reusing configured API keys), not add a new provider kind.

### Object IDs

Suggested object IDs:

```text
service.coding_agent
service.coding_agent.adapter.codex
service.coding_agent.adapter.claude_code
service.coding_agent.adapter.mcp
```

Use the `service.*` namespace because `BACKEND_PROTOCOL.md` does not currently
reserve an `adapter.*` public object namespace. Introducing `adapter.*` would
require a protocol migration note first.

Suggested capability IDs:

```text
capability.coding_agent_start_session
capability.coding_agent_send_message
capability.coding_agent_read_status
capability.coding_agent_cancel_session
capability.coding_agent_read_log_tail
capability.coding_agent_collect_diff
capability.coding_agent_collect_artifacts
capability.coding_agent_approve_step
capability.coding_agent_discard_session
```

These capabilities are registered in `ObjectRegistry` alongside existing
capabilities. `ObjectRegistry` remains the single discovery source — there is no
separate coding-agent registry. The distinguishing marker is
`extra.execution_model: "async_session"`, which tells the dialogue router,
runtime settings surfaces, and UI that these capabilities return a session
handle and stream progress through `ObjectEvent`, rather than returning an
immediate `CapabilityOutput`.

Do not expose coding-agent capabilities as LLM tools through `build_agent_tools()`.
They are routed by `engine.dialogue` to a separate execution path (Phase 5).

### Object Registry Notes

```text
ObjectRegistry is discovery.   → "what capabilities exist?"
AppRuntime is admission.       → "may this actor run this now?"
```

The same rule applies to coding-agent capabilities. Registry presence does not
grant execution permission. `AppRuntime::dispatch` still applies `SecurityGuard`,
`requires_grant` policy, `SecurityGrant` lookup, and audit.

Descriptor metadata should follow the agent capability governance contract:

```json
{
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
}
```

`agent_usable` stays `false` because this flag currently means "safe to expose
through `build_agent_tools()` as an OpenAI-style LLM tool." Coding-agent
sessions are routed by dialogue intent and runtime commands instead. The
separate `dialogue_routable` and `mobile_requestable` flags document that
Elaina and the mobile client may request the capability through governed
runtime paths.

## MCP Boundary

The first stable external contract should be an MCP-style coding-agent adapter
surface with operations such as:

```text
start_session
send_message
read_status
read_log_tail
cancel_session
collect_diff
collect_artifacts
```

The adapter may support multiple backends:

| Backend | Role |
|---|---|
| `coding-agent-mcp-codex` | Uses the installed local Codex tool. |
| `coding-agent-mcp-claude` | Uses the installed local Claude Code tool. |
| `coding-agent-mcp-remote` | Future remote development host. |
| `coding-agent-mcp-sandboxed` | Future Windows Sandbox, WSL, container, or VM isolation. |

Elaina core should depend on the MCP capability contract, not on Codex or
Claude Code implementation details. This lets installed tools update
independently and keeps Elaina from becoming a competing coding agent.

## Local Execution Boundary

Even when MCP is the external boundary, the local adapter may use subprocesses
internally because installed tools are commonly exposed as CLIs.

### Relationship With `ExternalProcessSupervisor`

Elaina already has `ExternalProcessSupervisor` for managed Python services
(TTS, ASR). Coding-agent sessions are a different lifetime model and do **not**
reuse the supervisor's registration/restart/health-check machinery:

| | Supervisor (TTS) | Coding Session |
|---|---|---|
| Lifetime | Indefinite daemon | Finite task (minutes → days) |
| Restart policy | `OnFailure` | None — notify user |
| Port health-check | Yes | No port |
| Recovery on restart | Elaina restarts service | Elaina restores session state; active control resumes only when the control channel supports it |
| PID persistence | Memory only | Written to `session.json` |

The `infra/coding_agent/process.rs` `SessionProcess` wrapper reuses the
supervisor's **patterns** (log-capture via `append`, `CREATE_NO_WINDOW` +
`taskkill /F /T /PID` for Windows process-tree termination, environment-variable
allowlist, `try_wait` monitoring loop), but does not register with or depend on
`ExternalProcessSupervisor`.

### Subprocess Requirements

Subprocess use is acceptable only inside the adapter/infra boundary and should
provide:

- Controlled working directory.
- Environment variable allowlist.
- Stdout/stderr log capture (append mode, survives Elaina restart).
- Timeout and process-tree cancellation.
- Exit code normalization.
- Structured terminal status (`Starting | Running | Finished | Failed | Cancelled`).
- Cross-restart recovery: PID + control-channel metadata in `session.json`.
- No secret leakage in logs or events.

The user-facing architecture remains MCP-first. Subprocesses are an
implementation detail, not the Elaina capability API.

## Git Worktree Strategy

Every coding-agent task should run in an isolated git worktree or equivalent
workspace copy.

Recommended shape:

```text
F:/Elaina/.elaina/coding_sessions/<session_id>/
  worktree/
  logs/
    session.log
  artifacts/
  session.json
```

Recommended branch names:

```text
elaina-codex/cs_YYYYMMDD_HHmmss
elaina-claude/cs_YYYYMMDD_HHmmss
```

The `elaina-` prefix marks these as Elaina-managed branches (users can safely
filter or clean them with `git branch | grep "elaina-"`). Timestamps are
preferred over UUIDs because they are human-readable and naturally
non-colliding.

### Session State Schema (`session.json`)

```json
{
  "schema_version": 1,
  "session_id": "cs_20260602_090000",
  "adapter": "codex",
  "status": "running",
  "pid": 48201,
  "worktree_branch": "elaina-codex/cs_20260602_090000",
  "started_at": "2026-06-02T09:00:00Z",
  "last_heartbeat": "2026-06-02T09:14:58Z",
  "control_channel": "stdio",
  "last_known_task": "Fix the dialogue stream bug",
  "task_id": "task_xxx",
  "plan_id": "plan_xxx",
  "user_request_id": null,
  "terminal_cause": null,
  "pending_approval": null
}
```

| Field | Purpose |
|---|---|
| `schema_version` | Future format migration anchor. |
| `session_id` | Unique ID; also the directory name (`cs_YYYYMMDD_HHmmss`). |
| `adapter` | `"codex"`, `"claude_code"`, or `"mcp"`. |
| `status` | `"running"`, `"finished"`, `"failed"`, `"cancelled"`. |
| `pid` | Process ID for cross-restart recovery. |
| `worktree_branch` | Git branch created for this session. |
| `started_at` / `last_heartbeat` | Cross-restart timeline. |
| `control_channel` | `"stdio"` (first cut); future `"mcp"`, `"http"`. |
| `last_known_task` | Human-readable current task — shown to the user during recovery. |
| `task_id` / `plan_id` | Bidirectional links to the Task/Action system. |
| `user_request_id` | Traces back to the original dialogue request (`correlation_id`). |
| `terminal_cause` | Set when `status` becomes `failed` or `cancelled` (see Error Taxonomy). |
| `pending_approval` | An approval step that was pending when Elaina restarted. |

The worktree protects the main workspace from uncontrolled edits and gives
Elaina a clean review surface:

- Changed files.
- Diff summary.
- Test commands and results.
- Generated artifacts.
- Commit proposal.
- Merge or discard decision.

Elaina should not automatically merge, commit, push, or delete session work
without explicit approval.

## Mobile Control Plane

The future mobile app should not talk directly to Codex, Claude Code, git, or
the filesystem. It should talk to the PC Elaina runtime through the stable
backend protocol.

The dedicated mobile app route is now tracked in
[MOBILE_APP_CONTROL_PLANE_PLAN.md](./MOBILE_APP_CONTROL_PLANE_PLAN.md). That
document owns the framework decision, pairing model, event transport,
device-token lifecycle, and QQ/message-channel productization. The local
TypeScript QQ sidecar foundation is tracked in
[SOCIAL_ACCOUNT_AGENT_PLAN.md](./SOCIAL_ACCOUNT_AGENT_PLAN.md); this
section keeps the coding-agent-specific invariant: mobile can request and
approve governed actions, but the PC runtime remains the execution authority.

Mobile responsibilities:

- Send user intent.
- Receive progress and status.
- Approve or deny sensitive steps.
- Read summarized logs.
- Review diffs and artifacts.
- Request continue, pause, cancel, merge, commit, or discard.

PC runtime responsibilities:

- Authenticate the mobile client. The current backend entrypoint requires
  `ELAINA_MOBILE_AUTH_TOKEN` and rejects missing, invalid, or unconfigured
  mobile tokens before dispatch.
- Convert requests into `AppCommand` envelopes.
- Enforce local security policy.
- Own task/action lifecycle.
- Emit `ObjectEvent` progress and terminal events.
- Keep local tools and repository state on the PC.
- Serve the optional localhost HTTP relay
  (`ELAINA_MOBILE_HTTP_PORT`, `POST /mobile/command`, `POST /mobile/health`)
  for local tests and connector prototypes. LAN pairing, WebSocket/SSE event
  streaming, and remote relay exposure are productization work, not prerequisites
  for the current coding-agent backend.

The mobile app is an interaction surface. The PC runtime is the execution
authority.

## Session Lifecycle

Coding work is long-running and must enter the task/action system.

Recommended flow:

```text
user asks Elaina for coding work
  -> dialogue identifies coding-agent intent (initial keyword/classifier gate)
  -> Elaina explains scope and asks permission if required
  -> runtime creates TaskRecord
  -> runtime creates ActionPlan
  -> coding_agent_start_session opens adapter session (stdio or MCP)
  -> object-event stream reports started/delta/finished/failed/cancelled
  -> collect_diff and collect_artifacts summarize results
  -> dialogue reports outcome to user
  -> memory/audit writeback records the work
```

### Cross-Restart Recovery

Coding sessions may outlive an Elaina process. On startup:

```text
AppRuntime boot
  -> coding_agent_service.recover_orphaned_sessions()
    -> scan .elaina/coding_sessions/*/session.json
    -> for each session with status=running:
        1. PID exists?  -> recover status and continue log observation
        2. PID dead?    -> read exit code + log tail -> set finished/failed
        3. Emit ObjectEvent, restore TaskRecord state
```

Elaina is the active controller when a durable control channel exists, such as
an MCP session daemon or adapter-managed control socket. A first-cut stdio
subprocess may only be recoverable as an observed session after an Elaina
process restart: Elaina can tail logs, update status, and ask the user whether
to continue with a new session, but it should not promise to send more
instructions to an orphaned stdio child unless the adapter explicitly supports
that.

### Error Taxonomy

```text
terminal_cause.kind:
  "process_exit"   — Codex/Claude exited with non-zero code
  "timeout"        — session exceeded configured max duration
  "git_conflict"   — generated changes conflict with current branch
  "disk_full"      — worktree or log write failed
  "network_lost"   — tool needed network but lost connectivity
  "cancelled"      — user explicitly cancelled
  "adapter_error"  — internal Elaina adapter failure
```

```json
{
  "terminal_cause": {
    "kind": "process_exit",
    "exit_code": 1,
    "last_stderr": "error: could not apply patch...",
    "recoverable": true,
    "recovery_hint": "Check git status before retrying"
  }
}
```

Recovery paths for `recoverable: true` sessions:

| User action | Effect |
|---|---|
| Retry | New session, same task — fresh worktree from current branch |
| Revise task | Append additional context → restart session |
| Discard | Archive worktree, mark task failed |

For `recoverable: false` or `cancelled`, only discard is available.

Task record source should preserve the caller:

```text
source = "agent.elaina.default"
```

For mobile-originated requests, preserve both mobile and agent context in
payload or causation metadata:

```json
{
  "requested_from": "mobile",
  "agent_profile": "agent.elaina.default",
  "user_visible_goal": "Fix the dialogue stream bug"
}
```

## Security And Governance

Coding-agent capabilities are high-risk by default. They may read files, modify
source, run commands, install dependencies, commit changes, or push branches.

Required rules:

- Start session requires a security grant.
- File mutation requires visible session scope.
- Running tests or package commands requires command logging.
- Installing dependencies requires explicit approval.
- Commit, merge, push, reset, delete, or discard require explicit approval.
- Network use must be declared at three layers (see below).
- Every denied or allowed sensitive action must be auditable.
- Codex/Claude security warnings must be passed through to the user verbatim — Elaina is a transparent security conduit, not a filter.

### Network Use Declaration (Three-Layer)

```text
Layer 1 — CapabilityDescriptor.extra:
    network_required: true, network_purpose: "..."

Layer 2 — Adapter manifest:
    network_required: true, network_endpoints: ["api.anthropic.com", ...]

Layer 3 — Session start plan:
    network_required: true, network_purpose: "May install test deps"
```

The user must see and approve network use before the session starts. If all
three layers declare `network_required: false` but the adapter detects network
activity, it emits an audit warning and notifies the user.

### Settings Scope Design

All **write** operations go through `AppRuntime::dispatch` — not a separate
`settings_write` shortcut:

```text
capability.coding_agent_approve_step   -> AppRuntime::dispatch
  -> SecurityGuard (is this caller allowed?)
  -> coding_agent_service (does this approval belong to this session?)
  -> audit record

capability.coding_agent_cancel_session -> same path
capability.coding_agent_discard_session -> same path
```

`settings_read` scopes remain available for pure read queries:

```text
settings_read { scope: "coding_agent_sessions" }
settings_read { scope: "coding_agent_session", id }
```

This keeps security-sensitive writes inside the `SecurityGuard → requires_grant
→ SecurityGrant → audit` chain and prevents a parallel unchecked settings path.

Profile gating:

```text
AgentProfile.allowed_capabilities limits which coding tools Elaina can expose.
SecurityGrant decides whether a specific sensitive action may execute.
AppRuntime records the audit trail.
```

Do not expose mobile clients as remote shells. Mobile requests must become
governed runtime commands.

## Life OS Interaction

Phases 1–5: coding sessions are **user-initiated only.** Only the dialogue path
can trigger them. `engine.dialogue` detects coding intent → confirms with the
user → starts a session. The existing `LifeIntentKind` enum (`Greet`,
`AskQuestion`, `ShareThought`, `SuggestActivity`, `CheckOnUser`, `ExploreInterest`,
`Rest`) remains unchanged.

Phase 6 and beyond: if autonomous coding suggestions are desired, extend
`LifeIntentKind` with:

```rust
LifeIntentKind::SuggestCodingWork
```

This would only create a **pending task** for user approval — it never
auto-executes a coding session. The corresponding `SuggestedLifeAction`
sets `auto_execute_hint: false` and `requires_user_attention: true`.

## UI And Operator Surface

The PC UI and future mobile app should expose the same conceptual session
model:

- Active sessions.
- Provider: Codex, Claude Code, or other.
- Workspace and branch.
- Current task status.
- Log tail.
- Pending approvals.
- Changed files.
- Diff summary.
- Test results.
- Final recommendation.
- Continue/cancel/approve controls.

The OS Console should eventually include a Coding Agent panel, but the first
slice may expose the data through runtime settings reads.

Suggested settings scopes (read-only):

```text
settings_read  { scope: "coding_agent_sessions" }
settings_read  { scope: "coding_agent_session", id }
```

Write operations go through capability dispatch, not settings:

```text
capability.coding_agent_approve_step { session_id, approval_id }
    → AppRuntime::dispatch → SecurityGuard → audit
capability.coding_agent_cancel_session { session_id }
    → AppRuntime::dispatch → SecurityGuard → audit
capability.coding_agent_discard_session { session_id }
    → AppRuntime::dispatch → SecurityGuard → audit
```

Direct Tauri commands should be compatibility shims only, if they exist at all.

## Implementation Phases

Every phase must preserve the same execution rule:

```text
Discovery:
  ObjectRegistry capability descriptors

Execution:
  AppRuntime::dispatch
    -> SecurityGuard
    -> capability metadata policy
    -> SecurityGrant lookup
    -> audit
    -> service/coding_agent or capability CommandHandler
```

Do not add raw Tauri commands or frontend-only state as the source of truth.
Direct invokes may exist only as compatibility shims after the protocol path is
implemented.

### Async Capability Pattern

The current runtime has two relevant dispatch behaviors:

```text
target object has CommandHandler -> handler returns CommandResult
target is plain Capability       -> runtime wraps CapabilityOutput as finished
```

Coding sessions are long-running, so the start/cancel/approval capabilities
should be implemented as **dual-role capability objects**:

```rust
struct CodingAgentStartSessionCapability { ... }

impl AppObject for CodingAgentStartSessionCapability {
    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl Capability for CodingAgentStartSessionCapability {
    fn descriptor(&self) -> &CapabilityDescriptor { ... }

    // Not the normal path for async sessions. Keep this as a compatibility
    // fallback or return an Unsupported error if called directly.
    fn execute(&self, input: CapabilityInput) -> BoxFuture<'_, Result<CapabilityOutput>> { ... }
}

impl CommandHandler for CodingAgentStartSessionCapability {
    fn handle_command(&self, command: AppCommand) -> BoxFuture<'_, Result<CommandResult>> {
        // create session, spawn monitor, emit started event, return accepted
    }
}
```

This allows the public command target to stay:

```text
target = "capability.coding_agent_start_session"
kind   = Custom("coding_agent_start_session")
```

while still returning `CommandResult::accepted()` and emitting canonical
`ObjectEvent` lifecycle updates. Plain read-only capabilities may continue to
return `finished`.

### Phase 0: Contract, Inventory, And Protocol Alignment

Goal: make the future feature legible before code changes.

Primary files:

```text
Docs/programs/CODING_AGENT_ORCHESTRATION_PLAN.md
Docs/reference/CAPABILITY_INVENTORY.md
Docs/archive/AGENT_CAPABILITY_GOVERNANCE_PLAN.md
Docs/archive/AGENT_CAPABILITY_GOVERNANCE_AUDIT_AND_FIX.md
Docs/reference/BACKEND_PROTOCOL.md
Docs/README.md
```

Tasks:

- Keep this plan as the source of truth for coding-agent orchestration.
- Add a future "Coding" capability class to `CAPABILITY_INVENTORY.md` once
  descriptors are introduced.
- Document that `agent_usable: false` means "not exposed through LLM tools" and
  that `dialogue_routable` / `mobile_requestable` are the new request surfaces.
- Add `coding_agent_sessions` and `coding_agent_session` to
  `BACKEND_PROTOCOL.md` only when Phase 1 implements them.
- Keep MCP described as the external boundary but not a Phase 1 runtime
  dependency.

Exit criteria:

- Docs answer "MCP or subprocess?" with "MCP boundary, subprocess hidden inside
  the adapter."
- Docs answer "Elaina or Codex writes code?" with "Codex/Claude Code execute;
  Elaina coordinates, audits, and explains."
- No implementation phase requires a new public namespace not already covered by
  `BACKEND_PROTOCOL.md`.

Validation:

```powershell
$doc = "Docs/programs/CODING_AGENT_ORCHESTRATION_PLAN.md"
Select-String -Path $doc -Pattern '"agent_usable"\s*:\s*true'
Select-String -Path $doc -Pattern '\badapter\.coding\.'
```

Both checks should return no matches.

### Phase 1: Read-Only Session Model

Goal: add a stable session data model and protocol read surface with no process
execution.

Primary files to add:

```text
crates/core/src/service/coding_agent/mod.rs
crates/core/src/service/coding_agent/session.rs
crates/core/src/service/coding_agent/store.rs
crates/core/src/service/coding_agent/capabilities.rs
crates/core/src/runtime/settings/coding_agent.rs
```

Primary files to update:

```text
crates/core/src/service/mod.rs
crates/core/src/runtime/settings/mod.rs
crates/core/src/runtime/settings/read.rs
crates/core/src/infra/loader/bootstrap.rs
Docs/reference/BACKEND_PROTOCOL.md
Docs/reference/CAPABILITY_INVENTORY.md
```

Session DTOs:

```rust
pub enum CodingAgentSessionStatus {
    Planned,
    Starting,
    Running,
    WaitingApproval,
    Finished,
    Failed,
    Cancelled,
    Archived,
}

pub struct CodingAgentSession {
    pub schema_version: u32,
    pub session_id: String,
    pub adapter: String,
    pub status: CodingAgentSessionStatus,
    pub workspace_root: String,
    pub worktree_path: Option<String>,
    pub worktree_branch: Option<String>,
    pub task_id: Option<String>,
    pub plan_id: Option<String>,
    pub user_request_id: Option<String>,
    pub current_step: Option<String>,
    pub pending_approval: Option<serde_json::Value>,
    pub terminal_cause: Option<serde_json::Value>,
    pub started_at: Option<String>,
    pub updated_at: String,
    pub last_heartbeat: Option<String>,
}

pub struct CodingAgentSessionList {
    pub version: String, // "coding-agent-sessions-v1"
    pub enabled: bool,
    pub sessions: Vec<CodingAgentSession>,
    pub total: usize,
    pub diagnostics: Vec<String>,
}
```

Settings read contracts:

```json
{
  "scope": "coding_agent_sessions",
  "limit": 50,
  "include_archived": false
}
```

returns:

```json
{
  "version": "coding-agent-sessions-v1",
  "enabled": false,
  "sessions": [],
  "total": 0,
  "diagnostics": []
}
```

```json
{
  "scope": "coding_agent_session",
  "id": "cs_20260602_090000",
  "log_tail_bytes": 12000
}
```

returns one session plus optional read-only log/diff placeholders:

```json
{
  "version": "coding-agent-session-v1",
  "session": null,
  "log_tail": null,
  "diff_summary": null,
  "diagnostics": ["session not found"]
}
```

Implementation notes:

- Phase 1 reads session files from `.elaina/coding_sessions/*/session.json`.
- Missing `.elaina/coding_sessions` is not an error; return an empty list with
  `enabled: false`.
- Malformed session files must be reported in `diagnostics`, not panic.
- Register `service.coding_agent` as an object descriptor or lightweight service
  object in `bootstrap.rs`.
- Register read-only descriptors such as
  `capability.coding_agent_read_status` and
  `capability.coding_agent_read_log_tail`.
- These descriptors use `agent_usable: false`,
  `dialogue_routable: true`, and `mobile_requestable: true`.

Tests:

```text
service::coding_agent::store
  - empty_missing_session_dir_returns_empty_list
  - malformed_session_file_reports_diagnostic
  - valid_session_file_round_trips

runtime::settings
  - settings_read_coding_agent_sessions_returns_v1_payload
  - settings_read_unknown_coding_agent_session_returns_diagnostic

bootstrap
  - registers_service_coding_agent
  - registers_read_only_coding_agent_capabilities
```

Validation:

```powershell
cargo test -p elaina-core coding_agent -- --test-threads=1
cargo check --workspace
npm run check:release-gate
```

Exit criteria:

- Runtime protocol can list zero or more sessions.
- No command can start, cancel, approve, or mutate a session yet.
- UI or OS Console can render the read-only payload without raw filesystem
  access.

### Phase 2: Adapter Contract And MCP-Shaped Mock

Goal: introduce a detachable adapter contract and test it without real Codex or
Claude Code execution.

Primary files to add:

```text
crates/core/src/interface/coding_adapter.rs
crates/core/src/infra/coding_agent/mod.rs
crates/core/src/infra/coding_agent/fake.rs
crates/core/src/infra/coding_agent/mcp_contract.rs
crates/core/src/service/coding_agent/adapter_registry.rs
```

Primary files to update:

```text
crates/core/src/interface/mod.rs
crates/core/src/infra/mod.rs
crates/core/src/infra/loader/bootstrap.rs
```

Adapter trait:

```rust
pub trait CodingToolAdapter: AppObject {
    fn adapter_id(&self) -> &str;
    fn is_installed(&self) -> bool;
    fn capabilities(&self) -> Vec<String>;
    fn start_session<'a>(
        &'a self,
        request: CodingAgentStartRequest,
    ) -> BoxFuture<'a, Result<CodingAgentSession>>;
    fn send_message<'a>(
        &'a self,
        session_id: &'a str,
        message: CodingAgentMessage,
    ) -> BoxFuture<'a, Result<CodingAgentSession>>;
    fn read_status<'a>(
        &'a self,
        session_id: &'a str,
    ) -> BoxFuture<'a, Result<CodingAgentSession>>;
    fn cancel_session<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, Result<()>>;
}
```

MCP-shaped request payload:

```json
{
  "schema_id": "elaina.coding_agent.start_session",
  "schema_version": "0.1",
  "adapter": "fake",
  "workspace_root": "F:/Elaina",
  "goal": "Fix the dialogue stream bug",
  "network_required": false,
  "approval_policy": "ask_before_mutation",
  "correlation_id": "turn_xxx"
}
```

Implementation notes:

- The fake adapter creates deterministic session JSON and log files.
- The fake adapter must not spawn processes or run git.
- The `mcp_contract.rs` module defines the payload shape that a later MCP
  server must satisfy; it does not require an MCP runtime yet.
- `service/coding_agent/adapter_registry.rs` stores `Arc<dyn CodingToolAdapter>`
  instances injected by bootstrap.
- Cancel and approval descriptors may exist, but their handlers return
  `Unsupported("not executable before Phase 3")`.

Tests:

```text
interface::coding_adapter
  - fake_adapter_reports_installed
  - fake_adapter_start_session_writes_session_json
  - fake_adapter_status_round_trips

service::coding_agent::adapter_registry
  - unknown_adapter_returns_not_found
  - registered_fake_adapter_can_be_selected
```

Validation:

```powershell
cargo test -p elaina-core coding_agent -- --test-threads=1
cargo check --workspace
```

Exit criteria:

- Runtime can call an MCP-shaped fake adapter through the service layer.
- Adapter selection is injectable and not hard-coded into dialogue.
- Still no real Codex/Claude Code subprocess execution.

### Phase 3: Local Codex And Claude Code Backends

Goal: make real local tools executable through the adapter boundary, while
keeping subprocess details out of Elaina core.

Primary files to add:

```text
crates/core/src/infra/coding_agent/process.rs
crates/core/src/infra/coding_agent/codex.rs
crates/core/src/infra/coding_agent/claude_code.rs
crates/core/src/infra/coding_agent/log_tail.rs
crates/core/src/service/coding_agent/runner.rs
crates/core/src/service/coding_agent/events.rs
```

Primary files to update:

```text
crates/core/src/service/coding_agent/capabilities.rs
crates/core/src/infra/loader/bootstrap.rs
crates/core/src/interface/event.rs or event_types.rs if new typed payloads are needed
```

Execution command shape:

```json
{
  "target": "capability.coding_agent_start_session",
  "kind": "custom",
  "payload": {
    "adapter": "codex",
    "goal": "Fix the dialogue stream bug",
    "workspace_root": "F:/Elaina",
    "approval_policy": "ask_before_mutation",
    "network_required": true,
    "network_purpose": "Codex may contact its model service"
  }
}
```

Expected synchronous result:

```json
{
  "status": "accepted",
  "payload": {
    "session_id": "cs_20260602_090000",
    "adapter": "codex",
    "log_path": ".elaina/coding_sessions/cs_20260602_090000/logs/session.log"
  }
}
```

Object events:

```text
source = "service.coding_agent"
target = "ui.frontend"
kind   = "capability_started" | "output_delta" | "capability_finished" | "capability_failed"
correlation_id = original command correlation_id
causation_id   = start-session command id
payload.event  = "coding_agent_session_started" | "coding_agent_log_delta" | ...
```

Implementation notes:

- `SessionProcess` uses `tokio::process::Command`.
- Windows process termination uses the same pattern as
  `ExternalProcessSupervisor`: `taskkill /F /T /PID`.
- Logs are append-only and survive restart.
- The adapter receives an allowlisted environment only; never forward the whole
  parent process environment by default.
- The original Phase 3 plan allowed a non-mutating session directory before
  worktrees. The current implementation route is stricter: worktree-first start
  should be hardened before any real Codex or Claude Code process can edit a
  repository.
- If `codex` or `claude` is not installed, the adapter reports
  `provider_unavailable` / `not_configured`, not a crash.

Tests:

```text
infra::coding_agent::process
  - missing_command_returns_provider_unavailable
  - process_log_tail_is_bounded
  - cancel_kills_process_tree_or_marks_cancelled

service::coding_agent::capabilities
  - start_session_requires_security_grant
  - start_session_returns_accepted_and_emits_started
  - process_exit_emits_exactly_one_terminal_event
```

Validation:

```powershell
cargo test -p elaina-core coding_agent -- --test-threads=1
cargo check --workspace
npm run check:release-gate
```

Manual smoke, only when local tools are installed:

```powershell
codex --version
claude --version
```

Exit criteria:

- A controlled local session can start, stream logs, finish, fail, and cancel.
- Missing installed tools are visible in diagnostics.
- No session can mutate the main repository without the Phase 4 worktree path.

### Phase 4: Git Worktree, Diff Review, And Approval Gates

Goal: make coding-agent work reviewable and isolated from the main workspace.

Primary files to add:

```text
crates/core/src/infra/coding_agent/git_worktree.rs
crates/core/src/infra/coding_agent/diff.rs
crates/core/src/service/coding_agent/approval.rs
```

Primary files to update:

```text
.gitignore
crates/core/src/service/coding_agent/session.rs
crates/core/src/service/coding_agent/capabilities.rs
crates/core/src/runtime/settings/coding_agent.rs
```

Required `.gitignore` entry:

```text
.elaina/
```

Session start behavior:

```text
1. Resolve workspace root.
2. Verify it is a git repository.
3. Create branch: elaina-<adapter>/cs_YYYYMMDD_HHmmss.
4. Create worktree under .elaina/coding_sessions/<session_id>/worktree.
5. Start the adapter with cwd = worktree.
6. Record branch/worktree paths in session.json.
```

Review capabilities:

```text
capability.coding_agent_collect_diff
capability.coding_agent_collect_artifacts
capability.coding_agent_approve_step
capability.coding_agent_discard_session
```

Approval types:

```json
{
  "approval_id": "approval_merge_001",
  "kind": "merge_to_base",
  "risk": "dangerous",
  "summary": "Merge session branch into current branch",
  "requires_user_confirmation": true
}
```

Rules:

- `collect_diff` is read-only.
- `discard_session` archives the session directory or marks it archived; it must
  not recursively delete worktrees without explicit path verification.
- Commit, merge, push, reset, delete, and dependency install approvals are
  separate approval kinds.
- Approval execution always targets a capability and goes through
  `AppRuntime::dispatch`.

Tests:

```text
infra::coding_agent::git_worktree
  - creates_worktree_under_session_root
  - rejects_worktree_path_outside_session_root
  - collects_changed_files_and_diff_summary

service::coding_agent::approval
  - approval_id_must_belong_to_session
  - merge_without_approval_is_denied
  - discard_requires_verified_session_path
```

Validation:

```powershell
cargo test -p elaina-core coding_agent -- --test-threads=1
cargo check --workspace
git status --short -- .gitignore elaina-rs/crates/core/src
```

Exit criteria:

- A completed session produces a reviewable diff.
- The main workspace is not mutated directly by the coding tool.
- Destructive operations require explicit, audited approval.

### Phase 5: Dialogue Routing, OS Console, And Mobile-Ready Protocol

Goal: let users request coding work through Elaina and observe it through PC UI
or a future mobile client.

Primary files to add or update:

```text
crates/core/src/service/dialogue/coding_intent.rs
crates/core/src/engine/dialogue_engine.rs
Web/src/Service/commandBus.ts
Web/src/Service/runtimeSnapshot.ts
Web/src/UI/Settings/SettingsTabOSConsole.tsx
Web/src/UI/Settings/SettingsTabExtensions.tsx
```

Intent routing:

```text
User message
  -> dialogue coding intent classifier
  -> if low confidence: ask clarifying question
  -> if high confidence: propose coding-agent session plan
  -> user approves
  -> dispatch capability.coding_agent_start_session
```

Do not add Codex-specific or Claude-specific branches to the dialogue service.
Dialogue chooses a generic adapter from user preference, session plan, or
settings. Adapter-specific behavior stays in `infra/coding_agent`.

Mobile protocol contract:

```text
Mobile sends MobileCommandEnvelope requests to PC runtime.
PC runtime authenticates and normalizes them into AppCommand envelopes.
Mobile receives ObjectEvent envelopes.
Mobile never receives raw filesystem authority or shell access.
```

Frontend read surfaces:

```text
CommandBus.readCodingAgentSessions()
CommandBus.readCodingAgentSession(id)
CommandBus.approveCodingAgentStep(sessionId, approvalId)
CommandBus.cancelCodingAgentSession(sessionId)
```

UI states:

```text
not_configured
idle
starting
running
waiting_approval
finished
failed
cancelled
archived
```

Tests and checks:

```text
frontend
  - commandBus has typed methods for coding-agent reads/writes
  - OS Console renders empty, running, waiting_approval, terminal states
  - no feature code bypasses CommandBus for coding-agent behavior

backend
  - dialogue coding intent creates a session plan, not a raw shell command
  - mobile-originated request preserves source/correlation metadata
```

Validation:

```powershell
cargo test -p elaina-core coding_agent -- --test-threads=1
npm run check:protocol
npm run check:release-gate
npm run build
```

Exit criteria:

- PC UI and mobile clients use the same protocol concepts.
- User can approve start, monitor progress, review diff, and approve/reject
  final action without direct filesystem or shell access.
- Coding-agent status survives frontend refresh.

### Phase 6: Stronger Isolation And Remote Execution

Goal: make high-risk coding sessions run in stronger containment when
configured.

Adapter modes:

```text
local_worktree
wsl
windows_sandbox
container
remote_development_host
mcp_remote
```

Primary files:

```text
crates/core/src/infra/coding_agent/isolation.rs
crates/core/src/infra/coding_agent/remote.rs
crates/core/src/runtime/settings/coding_agent.rs
Web/src/UI/Settings/SettingsTabSecurity.tsx
```

Policy:

```text
safe documentation tasks       -> local_worktree allowed
dependency install             -> ask; prefer isolated mode
network-heavy investigation    -> ask; declare endpoints
unknown repository mutation    -> isolated mode recommended
push/merge/destructive actions -> explicit approval regardless of mode
```

Implementation notes:

- Isolation mode is selected by session plan and policy, not by frontend alone.
- Remote execution still emits local `ObjectEvent` envelopes.
- Remote adapters must preserve source, target, correlation ID, and audit
  context.
- A remote host is a stronger execution backend, not a bypass around local
  runtime permissions.

Tests:

```text
isolation policy
  - dangerous action recommends isolated mode
  - isolated backend still requires grant
  - remote adapter preserves audit source and correlation
```

Validation:

```powershell
cargo test -p elaina-core coding_agent -- --test-threads=1
cargo check --workspace
npm run check:release-gate
```

Exit criteria:

- High-risk sessions can be routed to stronger containment.
- Local worktree remains the default lightweight path.
- Isolation does not change the user-facing protocol or audit model.

### Readiness Gate Integration

Each phase adds its corresponding readiness gate signal without bumping the
`object-architecture-*` version string. Coding-agent orchestration is a new
optional capability, not a new architecture object line.

Until the user enables coding-agent orchestration, these checks should report
`unavailable` or `not_configured` as diagnostics rather than failing the global
readiness gate.

```text
Phase 1 → readiness check: "coding_agent_service"
          (service.coding_agent registered, session settings scope readable)

Phase 3 → readiness check: "coding_agent_adapters"
          (at least one adapter installed: codex or claude_code)

Phase 4 → readiness check: "coding_agent_worktree"
          (.elaina/coding_sessions directory readable/writable)
```

### Whole-Route Completion Evidence

The feature is complete only when evidence exists for every layer:

| Layer | Evidence |
|---|---|
| Docs | `CODING_AGENT_ORCHESTRATION_PLAN.md`, `BACKEND_PROTOCOL.md`, and `CAPABILITY_INVENTORY.md` describe the same capability IDs, settings scopes, and security semantics. |
| Registry | `list_capabilities()` includes all coding-agent descriptors with `agent_usable: false`, `dialogue_routable: true`, and `requires_grant: true` where appropriate. |
| Runtime | Start, cancel, approve, discard, and collect-diff operations all enter through `AppRuntime::dispatch` and create security audit records when protected. |
| Session Store | `.elaina/coding_sessions/*/session.json` persists state across restart; malformed sessions become diagnostics. |
| Adapter Boundary | Fake, Codex, Claude Code, and later MCP/remote adapters all implement the same `CodingToolAdapter` contract. |
| Process Backend | Local subprocess sessions capture logs, normalize exit status, support cancellation, and emit exactly one terminal event. |
| Worktree | Coding sessions run inside Elaina-managed worktrees and produce reviewable diffs without direct main-workspace mutation. |
| UI/Protocol | PC UI and future mobile clients use the same command/result/event contracts and do not access filesystem or shell directly. |
| Security | Dependency install, commit, merge, push, reset, delete, discard, and network use require visible approval and audit. |
| Recovery | Restart recovery restores session status and log observation; active control resumes only for adapters with durable control channels. |

Minimum full-route validation after Phase 5:

```powershell
cargo test -p elaina-core coding_agent -- --test-threads=1
cargo test -p elaina-core -- --test-threads=1
cargo check --workspace
npm run check:protocol
npm run check:release-gate
npm run build
```

Manual acceptance scenario:

```text
1. User asks Elaina to run a small coding task.
2. Elaina proposes a session plan and requests approval.
3. Runtime starts a Codex or Claude Code session in a worktree.
4. UI receives started/delta/terminal object events.
5. User reviews logs and diff.
6. User approves or rejects the final action.
7. Security audit and session.json preserve the full trace.
8. The main workspace remains unchanged unless the user approved merge/apply.
```

## Non-Goals

- Do not reimplement Codex or Claude Code inside Elaina.
- Do not make mobile a remote shell.
- Do not bypass `AppRuntime::dispatch` for coding actions.
- Do not hard-code Codex/Claude behavior inside dialogue service.
- Do not auto-merge, auto-push, or destructive-reset without approval.
- Do not require Windows Sandbox for the first usable version.

## Next Implementation Slice

All closure loops 1–6 are _complete_. The next implementation pass should
focus on:

1. **Mobile and social control surfaces** — build the React Native/Expo thin
   client, pairing/device registry, approval-card UX, event stream, and the
   QQ/social-account connector prototype described in
   `MOBILE_APP_CONTROL_PLANE_PLAN.md` and `SOCIAL_ACCOUNT_AGENT_PLAN.md`.
2. **MCP JSON-RPC server extraction** — extract the MCP bridge adapter into
   a standalone JSON-RPC server process that implements the full MCP
   protocol with standard error codes (`mcp_contract::error_codes`).
3. **WSL/Sandbox isolation** — Phase 6 containment modes for high-risk
   coding sessions.

Stop line:

```text
All 9 coding-agent capabilities are registered, governed, tested, and
visible through both PC UI and mobile protocol surfaces. Sessions survive
restart (with honest reattachability reporting), follow-up messages can be
delivered through control daemon/CLI follow-up/MCP bridge, and every
destructive action requires audited user approval. The mobile HTTP command
relay (axum-based, ELAINA_MOBILE_HTTP_PORT + ELAINA_MOBILE_AUTH_TOKEN) and
rich card-style plan presentation (PlanCardPreview in OS Console) are
implemented and available. Remaining work is MCP extraction and sandbox
isolation.
```
