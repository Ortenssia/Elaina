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
| `engine.dialogue` | Detect coding-agent intent, ask clarifying questions, summarize progress and results. |
| `runtime.elaina` | Own permission, security grants, audit, task records, action plans, cancellation, and event lifecycle. |
| `service/coding_agent` | Define coding-agent sessions, capability descriptors, provider selection, and result normalization. |
| `infra/coding_agent` | Implement MCP client/adapters, local CLI process integration inside adapters, git worktrees, log capture, and diff collection. |
| `Web` / future mobile UI | Send protocol commands, show sessions, stream logs, approve sensitive steps, and review final artifacts. |

Elaina must not add Codex or Claude Code branches directly inside
`DialogueService`, Tauri command handlers, or frontend local state.

## Object And Capability Model

Suggested object IDs:

```text
service.coding_agent
provider.coding.mcp
provider.coding.codex
provider.coding.claude_code
```

Suggested capability IDs:

```text
capability.coding_agent_plan
capability.coding_agent_start_session
capability.coding_agent_send_message
capability.coding_agent_read_status
capability.coding_agent_cancel_session
capability.coding_agent_collect_artifacts
capability.coding_agent_collect_diff
```

Initial provider kind:

```rust
ProviderKind::Custom("coding_agent".into())
```

Avoid expanding `ProviderKind` until there are at least two stable coding-agent
provider implementations and the protocol surface has settled.

Descriptor metadata should follow the agent capability governance contract:

```json
{
  "source": "system.coding_agent",
  "sensitivity": "dangerous",
  "owner_layer": "service",
  "owner_path": "service/coding_agent",
  "ui_category": "coding",
  "agent_usable": true,
  "requires_grant": true,
  "execution_model": "async_session"
}
```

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

Subprocess use is acceptable only inside the adapter/infra boundary and should
provide:

- Controlled working directory.
- Environment variable allowlist.
- Stdout/stderr log capture.
- Timeout and process-tree cancellation.
- Exit code normalization.
- Structured terminal status.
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
  artifacts/
  session.json
```

Recommended branch names:

```text
codex/session-<id>
claude/session-<id>
```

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

Mobile responsibilities:

- Send user intent.
- Receive progress and status.
- Approve or deny sensitive steps.
- Read summarized logs.
- Review diffs and artifacts.
- Request continue, pause, cancel, merge, commit, or discard.

PC runtime responsibilities:

- Authenticate the mobile client.
- Convert requests into `AppCommand` envelopes.
- Enforce local security policy.
- Own task/action lifecycle.
- Emit `ObjectEvent` progress and terminal events.
- Keep local tools and repository state on the PC.

The mobile app is an interaction surface. The PC runtime is the execution
authority.

## Session Lifecycle

Coding work is long-running and must enter the task/action system.

Recommended flow:

```text
user asks Elaina for coding work
  -> dialogue identifies coding-agent intent
  -> Elaina explains scope and asks permission if required
  -> runtime creates TaskRecord
  -> runtime creates ActionPlan
  -> coding_agent_start_session opens MCP session
  -> object-event stream reports started/delta/finished/failed/cancelled
  -> collect_diff and collect_artifacts summarize results
  -> dialogue reports outcome to user
  -> memory/audit writeback records the work
```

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
- Network use must be declared by the adapter or session plan.
- Every denied or allowed sensitive action must be auditable.

Profile gating:

```text
AgentProfile.allowed_capabilities limits which coding tools Elaina can expose.
SecurityGrant decides whether a specific sensitive action may execute.
AppRuntime records the audit trail.
```

Do not expose mobile clients as remote shells. Mobile requests must become
governed runtime commands.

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

Suggested settings scopes:

```text
settings_read  { scope: "coding_agent_sessions" }
settings_read  { scope: "coding_agent_session", id }
settings_write { action: "cancel_coding_agent_session", id }
settings_write { action: "approve_coding_agent_step", id, approval_id }
settings_write { action: "discard_coding_agent_session", id }
```

Direct Tauri commands should be compatibility shims only, if they exist at all.

## Implementation Phases

### Phase 0: Contract Document And Inventory

Deliverables:

- This document.
- Capability inventory update for the future coding-agent capability class.
- Security notes in agent capability governance docs if the capability class is
  added to the registry.

Exit criteria:

- The project has one documented answer for how Elaina should coordinate
  Codex/Claude Code.

### Phase 1: Read-Only Session Model

Deliverables:

- `service/coding_agent` DTOs for session status, logs, artifacts, and provider
  selection.
- Runtime settings read scope for `coding_agent_sessions`.
- No process execution yet.

Exit criteria:

- UI can display an empty or mocked session list through protocol reads.

### Phase 2: MCP Adapter Spike

Deliverables:

- `infra/coding_agent` MCP client boundary.
- A local mock MCP server or fake adapter for tests.
- Capability descriptors for read/status/cancel operations.

Exit criteria:

- Runtime can call an MCP-like adapter and receive structured session status.

### Phase 3: Local Tool Backend

Deliverables:

- Codex backend adapter.
- Claude Code backend adapter.
- Internal subprocess handling inside the adapter only.
- Log capture and terminal status.

Exit criteria:

- A controlled local session can start, stream logs, finish, fail, and cancel.

### Phase 4: Worktree And Diff Review

Deliverables:

- Git worktree/session directory manager.
- Diff and changed-file collection.
- Artifact collection.
- Approval gate before merge/commit/push.

Exit criteria:

- A completed session produces a reviewable diff without mutating the main
  workspace directly.

### Phase 5: Dialogue And Mobile-Ready Protocol

Deliverables:

- Dialogue intent routing for coding-agent requests.
- Approval prompts.
- Mobile-safe command/event payloads.
- OS Console coding-agent session panel.

Exit criteria:

- A mobile client can request coding work, approve the start, monitor progress,
  and approve or reject the final action without direct filesystem or shell
  access.

### Phase 6: Stronger Isolation Options

Deliverables:

- Optional Windows Sandbox, WSL, container, VM, or remote development host
  backend.
- Policy-based selection of local vs isolated execution.

Exit criteria:

- High-risk sessions can run outside the primary workspace and local user
  process context when configured.

## Non-Goals

- Do not reimplement Codex or Claude Code inside Elaina.
- Do not make mobile a remote shell.
- Do not bypass `AppRuntime::dispatch` for coding actions.
- Do not hard-code Codex/Claude behavior inside dialogue service.
- Do not auto-merge, auto-push, or destructive-reset without approval.
- Do not require Windows Sandbox for the first usable version.

## First Implementation Slice

The first code patch should be deliberately small:

1. Add `service/coding_agent` session DTOs.
2. Add a read-only settings scope for coding-agent sessions.
3. Add capability descriptors for status/read operations only.
4. Add a mock MCP adapter used by tests.
5. Add OS Console or settings UI display for session status.

Only after the read-only contract is stable should Elaina gain the ability to
start real local Codex or Claude Code sessions.

This keeps the control-plane architecture honest while leaving room for the
implementation backend to evolve from mock MCP to local subprocesses, sandboxed
workers, or remote development hosts.
