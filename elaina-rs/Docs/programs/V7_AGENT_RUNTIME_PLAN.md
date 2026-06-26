# V7 Agent Runtime — Unified Agent Execution Platform

Status: proposed.

Baseline: `object-architecture-v5.8.0`

Planning update: 2026-06-26.

Active product route: [V6 Stardust](./V6_ROADMAP.md). V7 Agent Runtime is a parallel
platform track that does not replace or block Stardust. The two routes share the
object protocol, capability governance, and AppRuntime surface but target
different product concerns: Stardust owns durable social and activity gameplay;
Agent Runtime owns autonomous LLM-driven tool execution and task orchestration.

---

## Purpose

Elaina currently has **two disjoint agent surfaces**:

1. **Dialogue Agent** — ~20 registered capabilities (web_search, read_file,
   speech_synthesis, etc.) executed inside a shallow 3-iteration tool loop in
   `chat_runner.rs` (`MAX_ITERATIONS = 3`). Tools are individually registered
   Rust structs compiled into the binary. There is no file write, no command
   execution, no code execution, and no cross-session memory.

2. **Coding Agent** — ~7,500 lines of Rust (`service/coding_agent/` +
   `infra/coding_agent/`) managing external CLI processes (Codex, Claude Code)
   with git worktree isolation, MCP bridge, approval flows, and restart
   recovery. It is a separate runtime with its own dispatch, session store, and
   event surface. Dialogue connects to it only through keyword-based intent
   detection (`coding_intent.rs`).

These two surfaces share no execution loop, no common tool context, and no
unified planning mechanism. Adding a new tool requires a full Rust struct,
`Capability` + `AppObject` trait implementation, registration in `bootstrap.rs`,
and recompilation.

**V7 Agent Runtime** unifies them into a single extensible platform where:

- The dialogue tool loop becomes a general-purpose agent loop with configurable
  depth, planning, and sub-task delegation.
- Coding-agent sessions become one kind of tool (or sub-agent) inside that loop,
  not a separate system.
- New tools can be added without recompilation (scripted tools via Python/shell).
- The agent has its own persistent memory (key-value, cross-session).
- The agent can plan multi-step tasks, execute them, reflect on results, and
  adjust.

---

## Architecture Diagnosis

### Problem 1: `MAX_ITERATIONS = 3` is a hard wall

File: `crates/core/src/service/dialogue/chat_runner.rs:11`

```rust
const MAX_ITERATIONS: usize = 3;
```

The tool loop runs at most 3 iterations before forcing the LLM to produce a
final reply. This prevents multi-step reasoning chains (search → read → extract
→ write) and makes it impossible to cycle back based on tool results.

### Problem 2: No execution sandbox

There is no safe way to run a shell command, execute a Python snippet, or write
a file from the agent. `read_file` is read-only and restricted to a whitelist
of project directories. The agent cannot install packages, run builds, edit
configuration, or perform any side-effecting system operation except through the
Coding Agent's external CLI process (which is designed for code-gen only).

### Problem 3: Capability registration is compile-time only

File: `crates/core/src/interface/capability.rs`

```rust
pub trait Capability: AppObject {
    fn descriptor(&self) -> &CapabilityDescriptor;
    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>>;
}
```

Every capability must be a full Rust struct implementing `Capability` + `AppObject`,
registered manually in `bootstrap.rs`. There is no dynamic/scripted capability
registration. Adding a tool = recompiling the entire Rust workspace.

### Problem 4: No cross-session agent memory

The agent has no persistent store for facts it discovers, tasks it completes,
or preferences it infers. World artifacts (lore) are user-facing knowledge
management, not agent-internal memory. There is no equivalent of Hermes's
`memory()` or `session_search()`.

### Problem 5: No task planning or sub-agent delegation

Every tool call is an isolated step. There is no "plan → execute → reflect"
cycle, no way to fork parallel sub-tasks, and no way to aggregate results
from multiple tool calls into a coherent follow-up.

---

## Scope

### In Scope (V7.0 — Foundation)

- **Unified Agent Runtime** — a new runtime component that owns the agent loop,
  tool dispatch, and execution context, shared by dialogue and coding-agent
  paths.
- **Configurable iteration budget** — replace `MAX_ITERATIONS = 3` with a
  per-session or per-task configurable limit, with optional early termination
  when the agent signals completion.
- **New foundational capabilities:**
  - `capability.execute_command` — run a shell command in a sandboxed working
    directory with timeout and output capture.
  - `capability.execute_code` — run a Python snippet in a subprocess with
    timeout and output capture.
  - `capability.write_file` — write or overwrite a file within a controlled
    project directory.
  - `capability.patch_file` — targeted find-and-replace edits in text files.
  - `capability.search_files` — grep and glob file search.
  - `capability.agent_memory` — persistent key-value store scoped to the agent.
- **New capability registration path** — allow scripted capabilities (Python
  scripts configured in YAML) to register without recompilation.
- **Unified session model** — both dialogue tool calls and coding-agent sessions
  produce structured session records with tool traces, outcomes, and audit logs.

### In Scope (V7.1 — Planning & Delegation)

- **Agent planning step** — optional pre-execution planning phase where the LLM
  produces a task plan (steps, dependencies, tool requirements) before execution.
- **Sub-agent delegation** — ability to fork a sub-task to a child agent with
  its own tool budget, collect results, and incorporate them into the parent
  context.
- **Reflection loop** — after completing a set of tool calls, the agent can
  reflect on results and decide whether to continue or finalize.

### In Scope (V7.2 — Cross-Session Agent Memory)

- **Persistent agent memory** — durable key-value store indexed by agent profile,
  surviving restarts.
- **Session search** — ability for the agent to search its own past sessions.
- **Automatic memory compaction** — prioritize recent and frequently accessed
  entries; archive stale ones.

### Out of Scope (V7)

- Replacing or deprecating the existing Coding Agent infrastructure (Codex,
  Claude Code adapters, MCP bridge, worktree isolation). These remain as adapter
  implementations behind the unified interface.
- Replacing Lumos life simulation or Stardust activity runtime.
- Changing the user-facing dialogue system's fundamental interaction model.
- Building a plugin system for third-party capabilities (that is a future
  concern after V7 stabilises).

---

## Affected Surfaces

| Surface | Impact |
|---|---|
| `service/dialogue/chat_runner.rs` | Replace hardcoded MAX_ITERATIONS with runtime-configurable budget; wire new dispatch path |
| `service/dialogue/service.rs` | Route tool calls through unified AgentRuntime instead of direct tool_adapter dispatch |
| `service/agent/` | New module `service/agent/runtime.rs` for unified agent loop; new capability files for execute_command / execute_code / write_file / etc. |
| `service/coding_agent/` | Adapter registration moves behind unified runtime interface; existing adapters continue working |
| `interface/capability.rs` | Optional: relax Capability trait to allow scripted descriptors without full AppObject |
| `infra/loader/bootstrap.rs` | Register new capabilities; optionally add scripted-capability loader |
| `interface/command.rs` | Possible new CommandKind variants for agent lifecycle commands |
| `runtime/` | New agent session state; new settings scopes for agent configuration |
| `Config/setting.yaml` | New runtime config keys for agent iteration budget, sandbox paths |
| `Config/agent_profiles.json` | New default capabilities for execute_command / execute_code / etc. |
| `Docs/reference/CAPABILITY_INVENTORY.md` | Add new capabilities to inventory |
| `Docs/programs/V7_AGENT_RUNTIME_PLAN.md` | This plan |

---

## Path/OS Compatibility Check

All new capabilities must follow ENGINEERING_GUIDE.md rules:

- **No hard-coded paths**: Sandbox working directories, script paths, and
  capability configurations must derive from runtime config or project root
  discovery, not embedded absolute paths.
- **No single-OS lock-in**: `execute_command` and `execute_code` must use
  runtime-determined shell paths (`/bin/sh`, `cmd.exe`, `powershell.exe`
  depending on platform). Python discovery must support both `python3` and
  `python` on Linux, `py` and `python` on Windows.
- **Platform capability reporting**: `execute_command` and `execute_code` must
  report `supported`, `degraded`, `unsupported`, or `unknown` status when the
  platform does not have a usable shell or Python runtime.
- **Security**: All execution capabilities must have `requires_grant: true` in
  their descriptor; the default agent profile must NOT include them; only
  explicit user approval should grant them.

---

## Implementation Steps

### Step 1: Create service/agent/runtime.rs — Unified AgentRuntime

- New struct `AgentRuntime` that owns the execution loop, tool dispatch table,
  and session context.
- Replaces the inline tool loop in `chat_runner.rs::run_bounded_planning`.
- Accepts a configurable `max_iterations` (default 10, configurable up to 50).
- Supports early-termination signal: if the LLM returns a message with a
  special `final: true` marker before exhausting iterations, the loop exits.
- Wires both capability tools and coding-agent adapters into the same dispatch
  table.
- Session context carries: active profile, tool call history, accumulated
  output, error count, start time.

Verification:
- `cargo check --workspace`
- Unit tests for loop budget, early termination, error accumulation.
- Integration test that dispatches both a capability tool and a (fake) coding
  agent call in the same loop.

### Step 2: Implement new capabilities

Each capability follows the existing `Capability` trait pattern (compile-time
registration) during V7.0. Scripted capability loading is Step 5.

#### 2a: `capability.execute_command`

- Implementation: spawn subprocess with timeout, capture stdout/stderr, return
  output text + exit code.
- Sandbox: working directory restricted to `project_root/elaina-rs/` +
  `project_root/Tool/` by default; configurable in settings.yaml.
- Security: `requires_grant: true`, `sensitivity: dangerous`.
- Max execution time: configurable (default 30s).

#### 2b: `capability.execute_code`

- Implementation: write Python code to a temp file, run via detected Python
  interpreter, capture stdout/stderr + exit code.
- Sandbox: same directory restrictions as execute_command.
- Security: `requires_grant: true`, `sensitivity: dangerous`.
- Max execution time: configurable (default 30s).

#### 2c: `capability.write_file`

- Implementation: write or overwrite a file at a path within allowed project
  directories. Returns success/failure + byte count.
- Security: `requires_grant: true`, `sensitivity: dangerous`.
- Allowed directories: same as `read_file` plus `Tool/` subdirectories.

#### 2d: `capability.patch_file`

- Implementation: find-and-replace in a file (fuzzy match, reports diff).
- Security: `requires_grant: true`, `sensitivity: dangerous`.

#### 2e: `capability.search_files`

- Implementation: grep files by content pattern and glob file names.
- Security: `sensitivity: safe`, `requires_grant: false`.
- Allowed search root: project root (no arbitrary system paths).

#### 2f: `capability.agent_memory`

- Implementation: key-value store backed by a JSON file or SQLite table in
  `Config/agent_memory.db`.
- Operations: `get(key)`, `set(key, value)`, `delete(key)`, `search(query)`.
- Security: `sensitivity: safe`, `requires_grant: false`.

Verification per capability:
- Unit tests for edge cases (empty input, timeout, permission denied).
- Integration test that executes each capability through `AppRuntime::dispatch`.

### Step 3: Update agent profiles

- Add new capabilities to `Config/agent_profiles.json` for the default profile.
- `execute_command`, `execute_code`, and `write_file` default to **not included**
  in the default profile — user must explicitly add them.
- `search_files` and `agent_memory` are safe and included by default.

### Step 4: Update dialogue service to use AgentRuntime

- `service/dialogue/service.rs`: replace `prepare_agent_messages_with_tools_bounded`
  call with `AgentRuntime::run` call.
- Pass the same tool schemas and dispatch closure.
- Keep the per-turn `DialogueTurnToolPolicy` narrowing — the AgentRuntime
  respects the budget and allowed-capabilities from the policy.
- The original chat_runner `run_bounded_planning` remains as a legacy fallback
  gated behind a feature flag for gradual migration.

### Step 5: Add scripted capability loader (optional, V7.0 stretch)

- Allow declaring capabilities in YAML under `Config/capabilities/`:
  ```yaml
  id: capability.tail_logs
  kind: command
  label: Tail Application Logs
  description: Display the last N lines of the application log file.
  command: tail -n {lines} {{project_root}}/Startup/elaina.log
  input_schema:
    type: object
    properties:
      lines: { type: integer, description: "Number of lines to show" }
  ```
- The loader reads the YAML, wraps it in a dynamic `CapabilityDescriptor`, and
  registers a generic `ScriptedCapability` that spawns the configured command
  and captures output.
- This is a stretch goal — if the compile-time capabilities prove too painful
  during V7.0 implementation, this step becomes mandatory.

### Verifications For All Steps

- `cargo check --workspace`
- `cargo test -p elaina-core` — all capability tests pass
- New unit tests for AgentRuntime loop, each capability edge case
- New integration test: dialogue turn with 10 iterations through AgentRuntime
- New integration test: agent_memory persistence across simulated restarts

---

## Real-Run Plan

After each functional implementation step:

1. Build debug binary: `cargo build -p elaina-tauri`
2. Copy to Startup: `cp target/debug/elaina-tauri.exe ../Startup/elaina-tauri-debug.exe`
3. Launch with `Startup/启动Rust版本.bat` or direct launch
4. Verify the new capability works through OS Console or settings protocol
5. For command/code execution: run a safe test command (`echo hello` / `print("hello")`)
6. Record results in this plan's result record

Windows-specific verification:
- Test `execute_command` with both `cmd.exe /c echo test` and `echo test` via MSYS
- Test `execute_code` with `python --version` detection
- Verify sandbox directory enforcement works on NTFS

---

## Startup Sync Plan

After each successful debug build that changes functional behavior:

```bash
cd elaina-rs/crates/tauri
cargo build --release
cp target/release/elaina-tauri.exe ../../Startup/elaina-tauri.exe
cp target/debug/elaina-tauri.exe ../../Startup/elaina-tauri-debug.exe
```

Startup executables must be synced to the repository-root `Startup/` directory
so the project launcher runs the verified build. Do not copy to the OS login
Startup folder.

---

## Rollback/Follow-Up Risks

| Risk | Mitigation |
|---|---|
| AgentRuntime abstraction adds latency to simple tool calls | Keep a fast-path that dispatches single-tool turns directly without the full loop overhead |
| New capabilities introduce security vulnerabilities | All dangerous capabilities require explicit grant + profile opt-in; sandbox directories are configurable; execution timeouts are enforced |
| Scripted capability loader bypasses Rust type safety | YAML schemas are validated at load time; command injection is prevented by banning shell metacharacters in user-facing input fields |
| Coding Agent integration breaks existing workflows | Existing coding-agent dispatch path remains untouched until unified runtime is proven stable; migration is opt-in |
| Agent loop with 50 iterations could be expensive in API tokens | Default budget is 10; the early-termination signal stops the loop when the LLM has enough context; per-turn budget from DialogueTurnToolPolicy is still enforced |
| Dialogue system migration introduces regressions | Legacy `run_bounded_planning` is preserved behind a feature flag during V7.0; switchover is gradual |

---

## Result Record (to be filled after implementation)

```
Changed:
Verified:
Real-run result:
Startup sync result:
Problems encountered:
Remaining risks/follow-up:
Commit:
```
