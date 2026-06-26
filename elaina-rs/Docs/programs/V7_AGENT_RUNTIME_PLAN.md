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
→ write → repeat) and makes it impossible to cycle back based on tool results.

The loop also has no mechanism to let the LLM signal "I'm done, produce final
answer" before exhausting iterations. Every turn must either use all 3 slots
or stop only when the LLM happens to send a non-tool-call message.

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

**Unified Agent Runtime:**
- New `AgentRuntime` struct in `service/agent/runtime.rs`.
- Shared loop used by both dialogue turns and coding-agent sessions.
- Configurable `max_iterations` (default 10, ceiling 100).
- Early-termination signal when the LLM produces a `final: true` marker.

**New capabilities (compile-time, following existing `Capability` trait):**
- `capability.execute_command`
- `capability.execute_code`
- `capability.write_file`
- `capability.patch_file`
- `capability.search_files`
- `capability.agent_memory`

**Dialogue integration:**
- Replace `chat_runner::run_bounded_planning` call in `dialogue/service.rs`
  with `AgentRuntime::run`.
- Legacy path preserved behind a compile-time feature flag `legacy_chat_runner`.

**Coding-agent bridge:**
- Coding-agent adapters registered into AgentRuntime's dispatch table.
- A dialogue tool call can start/message/cancel a coding-agent session through
  the same loop, not through separate intent detection.

### In Scope (V7.1 — Planning & Delegation)

- **Agent planning step** — optional pre-execution planning phase where the LLM
  produces a task plan (steps, dependencies, tool requirements) before execution.
  The plan is recorded as structured session metadata.
- **Sub-agent delegation** — ability to fork a sub-task to a child agent with
  its own tool budget, collect results, and incorporate them into the parent
  context. Implemented as a `capability.delegate_task` tool that spawns a
  lightweight child `AgentRuntime` instance.
- **Reflection loop** — after completing a set of tool calls, the agent can
  reflect on results and decide whether to continue or finalize, using a
  `reflection_prompt` appended to the message history.

### In Scope (V7.2 — Cross-Session Agent Memory)

- **Persistent agent memory** — durable key-value store backed by SQLite at
  `Config/agent_memory.db`, indexed by agent profile ID.
- **Session search** — `capability.session_search` exposing full-text search
  over the agent's own past session logs (tool call traces, results, timestamps).
- **Automatic memory compaction** — LRU eviction when the store exceeds a
  configurable cap (default 1000 entries). Archived entries are moved to a
  separate table, not deleted.

### Out of Scope (V7)

- Replacing or deprecating the existing Coding Agent infrastructure (Codex,
  Claude Code adapters, MCP bridge, worktree isolation). These remain as
  adapter implementations behind the unified interface.
- Replacing Lumos life simulation or Stardust activity runtime.
- Changing the user-facing dialogue system's fundamental interaction model.
- Building a plugin system for third-party capabilities (future concern).
- Remote agent execution (agent running on another machine).

---

## Affected Surfaces

| Surface | Impact | Change Type |
|---|---|---|
| `service/agent/runtime.rs` | **New file** — AgentRuntime struct, execution loop, dispatch table | Create |
| `service/agent/capabilities.rs` | Add 6 new capability structs and execute implementations | Modify |
| `service/agent/exec_command.rs` | **New file** — execute_command implementation (can split from capabilities.rs if too large) | Create |
| `service/agent/exec_code.rs` | **New file** — execute_code implementation | Create |
| `service/agent/file_ops.rs` | **New file** — write_file, patch_file, search_files implementations | Create |
| `service/agent/agent_memory.rs` | **New file** — agent_memory key-value store + SQLite persistence | Create |
| `service/agent/scripted_capability.rs` | **New file** — YAML-driven capability loader + generic ScriptedCapability | Create |
| `service/dialogue/chat_runner.rs` | Add `run_agent_loop()` alongside existing `run_bounded_planning()`; keep legacy | Modify |
| `service/dialogue/service.rs` | Route dialogue turns through AgentRuntime when feature flag is off | Modify |
| `service/coding_agent/` | Add `AgentToolAdapter` that wraps coding-agent operations as dispatchable tools | Modify |
| `interface/capability.rs` | Add `ScriptedCapabilityDescriptor` (YAML-derived) alongside compiled descriptors | Modify |
| `interface/command.rs` | Add `CommandKind::AgentLoop` variant for lifecycle commands | Modify |
| `infra/loader/bootstrap.rs` | Register new capabilities; optionally add ScriptedCapabilityLoader | Modify |
| `runtime/` | New settings scopes: `agent_runtime.max_iterations`, `agent_runtime.sandbox_dirs`, `agent_runtime.memory_cap` | Modify |
| `runtime/agent_profile.rs` | Add default profile entries for new capabilities | Modify |
| `Config/setting.yaml` | New `agent_runtime:` section | Modify |
| `Config/agent_profiles.json` | New default allow-list entries for search_files and agent_memory | Modify |
| `Config/capabilities/` | **New directory** — optional YAML capability definitions | Create |
| `Docs/reference/CAPABILITY_INVENTORY.md` | Add 6 new capabilities to inventory | Modify |
| `Docs/programs/V7_AGENT_RUNTIME_PLAN.md` | This plan | Maintain |

---

## Path/OS Compatibility Check

### Shell discovery (`execute_command`)

```
Platform     | Shell path                | Test command
─────────────┼───────────────────────────┼──────────────────────
Linux        | /bin/sh, /bin/bash        | echo "hello"
macOS        | /bin/sh, /bin/zsh         | echo "hello"
Windows MSYS | /usr/bin/sh (git-bash)    | echo "hello"
Windows CMD  | cmd.exe /c                | echo hello
Windows PS   | powershell.exe -Command   | Write-Output "hello"
```

Runtime detection strategy (pseudocode):

```rust
fn resolve_shell() -> (&'static str, Vec<&'static str>) {
    cfg_if::cfg_if! {
        if #[cfg(target_os = "windows")] {
            // Try MSYS first (project works in git-bash), fall back to cmd.exe
            if Path::new("/usr/bin/sh").exists() {
                ("/usr/bin/sh", vec!["-c"])
            } else {
                ("cmd.exe", vec!["/c"])
            }
        } else {
            ("/bin/sh", vec!["-c"])
        }
    }
}
```

### Python discovery (`execute_code`)

```
Platform     | Priority order
─────────────┼────────────────────────────
Linux        | python3, python
macOS        | python3, python
Windows      | py -3, python, python3
```

The executor tries each candidate in order, caches the first that
`--version` succeeds.

### Platform capability reporting

`execute_command` and `execute_code` must implement `PlatformStatus`:

```rust
pub enum PlatformStatus {
    Supported,   // Shell/python found and usable
    Degraded,    // Found but with limitations (e.g., MSYS on Windows, no python3)
    Unsupported, // No usable shell/python on this platform
    Unknown,     // Not yet probed
}
```

Reported through the standard `CapabilityDescriptor.extra.platform_status` field,
inspected at startup and on capability-discovery refresh.

### Security: command injection prevention

Both `execute_command` and `execute_code` receive their input as **a single
string argument** to `{shell} -c "{input}"`. The input is NOT subject to shell
metacharacter expansion because:

1. The input string is passed as a single positional argument to `-c`, not
   concatenated into a command template with user-controlled variables.
2. No user input is interpolated into the command template itself — the
   template is `{shell} -c {user_input}` where `user_input` is a single arg.
3. The subprocess `Command` API (`std::process::Command` / `tokio::process::Command`)
   passes arguments as separate `&str` values, not through shell parsing.
4. Example of safe vs unsafe:

```rust
// SAFE: user_input is a single argument, not parsed by shell
Command::new(shell)
    .arg("-c")
    .arg(user_input)  // single arg, no shell interpolation

// UNSAFE (will NOT be used):
// Command::new(shell)
//     .arg(format!("-c {}", user_input))  // shell interpolates!
```

### Resource limits

- **CPU time**: enforced via process-level timeout (configurable, default
  `execute_command: 30s`, `execute_code: 60s`).
- **Memory**: no hard limit in V7.0; documented risk. Future: job objects
  (Windows) / `rlimit` (Linux).
- **Disk**: output capture capped at 50 KB stdout + 50 KB stderr.
  Excess output is truncated with `-- TRUNCATED ({n} bytes omitted) --`.
- **Concurrency**: at most 1 subprocess execution per agent turn (serial).
  V7.1 may add parallel execution for sub-agent delegation.
- **Cleanup**: processes that survive the timeout are killed via
  `process::Child::kill()` (Unix: SIGKILL, Windows: TerminateProcess).
  Zombie protection: the runtime awaits the child after kill to prevent
  accumulation.

---

## Design: AgentRuntime Struct

### Location

`crates/core/src/service/agent/runtime.rs`

### Struct Definition

```rust
/// The unified agent execution runtime.
///
/// Owns the tool dispatch loop shared by dialogue turns and coding-agent
/// sessions. Built per-turn from the active AgentProfile and dialogue
/// context, then discarded after the turn completes (no long-lived state
/// except through agent_memory).
pub struct AgentRuntime {
    /// Reference to the global AppRuntime for capability dispatch.
    runtime: Arc<AppRuntime>,
    /// Reference to the capability registry for schema lookup.
    registry: Arc<ObjectRegistry>,
    /// The active agent profile (controls tool allow-list).
    profile: AgentProfile,
    /// Per-turn tool-call budget from dialogue policy.
    turn_budget: Option<u32>,
    /// Per-turn capability narrowing from dialogue policy.
    allowed_capabilities: Option<Vec<String>>,
    /// Maximum total iterations for this loop instance.
    max_iterations: u32,
    /// Whether the required-first-tool contract is active.
    required_first_tool: Option<String>,
    /// Tools marked single-use (only execute once per turn).
    single_use_tools: Vec<String>,

    // ── Runtime state (reset per run()) ──
    executed_tool_calls: usize,
    executed_tool_names: Vec<String>,
    successful_tool_names: Vec<String>,
    start_time: std::time::Instant,
}
```

### Constructor

```rust
impl AgentRuntime {
    /// Build a new AgentRuntime for a single turn.
    ///
    /// `turn_context` provides per-turn narrowing from the dialogue policy
    /// (origin, tool budget, required-first-tool, single-use tools).
    /// When `turn_context` is None, the runtime uses the profile's full
    /// tool set without narrowing.
    pub fn new(
        runtime: Arc<AppRuntime>,
        registry: Arc<ObjectRegistry>,
        profile: AgentProfile,
        max_iterations: u32,
        turn_context: Option<&DialogueTurnContext>,
    ) -> Self { ... }
```

### Core Method — The Agent Loop

```rust
    /// Run the agent loop: present tools to the LLM, execute tool calls,
    /// feed results back, repeat until done or budget exhausted.
    ///
    /// After the loop, the caller calls the LLM one more time with the
    /// accumulated context to produce the final text response.
    pub async fn run(
        &mut self,
        config: &RuntimeConfig,
        clients: &HashMap<String, OpenAiCompatClient>,
        system_prompt: &str,
        messages: &mut Vec<Value>,
        tools: &[Value],
        model_route: Option<&str>,
    ) -> Result<ToolPlanningResult> { ... }
}
```

### Loop Pseudocode

```text
fn run(config, clients, system_prompt, messages, tools, model_route) -> ToolPlanningResult:
    route = resolve_model_route(model_route, config)
    client = clients[route.provider]

    while self.executed_tool_calls < self.max_iterations:
        if self.budget_exhausted():
            break

        // Determine forced tool choice for first call
        tool_choice = if executed_tool_calls == 0 && required_first_tool.is_some():
            { type: "function", function: { name: required_first_tool } }
        else:
            None

        // Call LLM with current messages + tools
        response = client.chat_with_tools(route.model, system_prompt, messages, tools, tool_choice)

        message = response.choices[0].message
        if message.tool_calls is empty:
            break  // LLM chose to respond with text — turn done

        // Check for early-termination signal
        if message.content contains "##FINAL##":
            messages.push(message without the marker)
            break

        // Process each tool call
        messages.push(message)
        for tool_call in message.tool_calls:
            if self.budget_exhausted():
                break

            name = tool_call.function.name
            args = parse(tool_call.function.arguments)

            // Validate against allowed_capabilities narrowing
            if !self.is_tool_allowed(&name):
                result = "Tool '{name}' is not available for this turn."
                self.record_failure(&name)
            // Validate single-use constraint
            else if self.is_single_use(&name) && self.already_executed(&name):
                result = "Tool '{name}' was already used this turn."
                self.record_failure(&name)
            else:
                // Dispatch through AppRuntime
                result = dispatch_capability_via_runtime(
                    self.runtime, self.registry,
                    &AgentToolExecutionContext { profile: self.profile },
                    &name, args,
                ).await

                if result is Ok:
                    self.record_success(&name)
                else:
                    self.record_failure(&name)

            messages.push({
                role: "tool",
                tool_call_id: tool_call.id,
                content: result,
            })

    // Check required-first-tool outcome
    if required_first_tool.is_some() and not executed_required_tool:
        outcome = RequiredDegraded
    else:
        outcome = NotRequired or RequiredUsed

    return ToolPlanningResult {
        executed_tool_calls: self.executed_tool_calls,
        executed_tool_names: self.executed_tool_names,
        successful_tool_names: self.successful_tool_names,
        required_outcome: outcome,
    }
```

### Loop Budget Enforcement

```rust
fn budget_exhausted(&self) -> bool {
    match self.turn_budget {
        Some(budget) => self.executed_tool_calls as u32 >= budget,
        None => false,  // only bounded by max_iterations
    }
}
```

Note: `max_iterations` and `turn_budget` are **layered limits**:
- `turn_budget` (from `DialogueTurnToolPolicy`) caps tool calls per
  dialogue turn — this is the tighter bound for proactive turns.
- `max_iterations` (from runtime config, default 10) is the hard ceiling
  for the agent loop — this prevents runaway loops in any context.
- The loop stops when EITHER limit is reached.

### Early-Termination Contract

The LLM can signal "I have enough context, produce final answer" by including
the literal marker `##FINAL##` in its response content. The marker is stripped
before appending to `messages` and the loop exits immediately.

This is documented in the system prompt:

```text
When you have enough information to produce your final answer, include
##FINAL## in your response. This tells the runtime to stop making more
tool calls and let you compose the final reply.
```

---

## Capability Specifications

### Format for Each Capability

Each new capability follows this exact schema:

```rust
// File: service/agent/{module}.rs
pub struct XxxCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl XxxCapability {
    pub fn new() -> Self { ... }
}

impl Capability for XxxCapability {
    fn descriptor(&self) -> &CapabilityDescriptor { &self.descriptor }
    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move { self.do_execute(input).await })
    }
}

// Registration in bootstrap.rs:
// registry.register_capability(Arc::new(XxxCapability::new()))?;
```

---

### 2a: `capability.execute_command`

**ID:** `capability.execute_command`
**Category:** system
**Sensitivity:** dangerous
**Requires Grant:** true
**Execution Model:** sync
**agent_usable:** false by default (opt-in only)

**Input Schema:**

```json
{
  "type": "object",
  "properties": {
    "command": {
      "type": "string",
      "description": "Shell command to execute. Run through the resolved system shell.",
      "maxLength": 4096
    },
    "workdir": {
      "type": "string",
      "description": "Optional working directory. Defaults to sandbox root. Must be within allowed sandbox directories.",
      "default": null
    },
    "timeout_secs": {
      "type": "integer",
      "description": "Optional timeout in seconds. Overrides the default (30s). Max 120s.",
      "default": 30,
      "minimum": 1,
      "maximum": 120
    }
  },
  "required": ["command"],
  "additionalProperties": false
}
```

**Output Schema:**

```json
{
  "type": "object",
  "properties": {
    "exit_code": {
      "type": "integer",
      "description": "Process exit code. 0 = success, non-zero = error."
    },
    "stdout": {
      "type": "string",
      "description": "Standard output text (capped at 50 KB)."
    },
    "stderr": {
      "type": "string",
      "description": "Standard error text (capped at 50 KB)."
    },
    "truncated": {
      "type": "boolean",
      "description": "True if output was truncated due to size limit."
    },
    "timed_out": {
      "type": "boolean",
      "description": "True if the command was killed due to timeout."
    }
  },
  "required": ["exit_code", "stdout", "stderr", "truncated", "timed_out"]
}
```

**Implementation:** `service/agent/exec_command.rs`

```rust
pub async fn execute_command(
    command: &str,
    workdir: Option<&str>,
    timeout_secs: u64,
    sandbox_dirs: &[PathBuf],
) -> Result<ExecResult> {
    // 1. Resolve shell
    let (shell, shell_arg) = resolve_shell();  // OS-specific

    // 2. Resolve working directory (must be within sandbox_dirs)
    let cwd = resolve_workdir(workdir, sandbox_dirs)?;

    // 3. Spawn subprocess with timeout
    let mut child = tokio::process::Command::new(shell)
        .arg(shell_arg)
        .arg(command)
        .current_dir(&cwd)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| AppError::Other(format!("Failed to spawn process: {e}")))?;

    // 4. Read output with timeout
    let result = tokio::time::timeout(
        Duration::from_secs(timeout_secs),
        collect_output(&mut child),
    ).await;

    match result {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(e)) => Err(AppError::Other(format!("Process error: {e}"))),
        Err(_elapsed) => {
            child.kill().await.ok();
            wait_for_exit(&mut child).await;
            Ok(ExecResult::timed_out())
        }
    }
}
```

**Test Cases:**

| # | Scenario | Input | Expected |
|---|---|---|---|
| 1 | Simple command succeeds | `echo hello` | exit_code=0, stdout="hello\n" |
| 2 | Command with non-zero exit | `exit 42` | exit_code=42 |
| 3 | Timeout enforced | `sleep 100` with timeout=1 | timed_out=true, process killed |
| 4 | Output truncation | command producing 100KB output | truncated=true, <=50KB returned |
| 5 | Workdir restriction | workdir outside sandbox | Error: path not allowed |
| 6 | Empty command | `""` | Error: empty command |
| 7 | Command too long | 5000 chars | Error: command exceeds maxLength |
| 8 | Windows: cmd.exe | `echo hello` | exit_code=0 |
| 9 | Windows: MSYS | `/usr/bin/echo hello` | exit_code=0 |

---

### 2b: `capability.execute_code`

**ID:** `capability.execute_code`
**Category:** system
**Sensitivity:** dangerous
**Requires Grant:** true
**Execution Model:** sync
**agent_usable:** false by default (opt-in only)

**Input Schema:**

```json
{
  "type": "object",
  "properties": {
    "code": {
      "type": "string",
      "description": "Python code to execute.",
      "maxLength": 32768
    },
    "timeout_secs": {
      "type": "integer",
      "description": "Optional timeout in seconds. Default 60s. Max 300s.",
      "default": 60,
      "minimum": 1,
      "maximum": 300
    }
  },
  "required": ["code"],
  "additionalProperties": false
}
```

**Output Schema:** Same as `execute_command`.

**Implementation:** `service/agent/exec_code.rs`

```rust
pub async fn execute_code(
    code: &str,
    timeout_secs: u64,
    sandbox_dirs: &[PathBuf],
) -> Result<ExecResult> {
    // 1. Write code to a temp file in the sandbox directory
    let temp_dir = sandbox_dirs[0].join(".code_exec_scratch");
    tokio::fs::create_dir_all(&temp_dir).await?;
    let script_path = temp_dir.join(format!("exec_{}.py", uuid::Uuid::new_v4()));
    tokio::fs::write(&script_path, code).await?;

    // 2. Detect Python interpreter
    let python = resolve_python();  // OS-specific priority list

    // 3. Run with timeout (same pattern as execute_command)
    let result = run_with_timeout(
        &python,
        &[script_path.to_str().unwrap()],
        &temp_dir,
        timeout_secs,
    ).await;

    // 4. Clean up temp file
    tokio::fs::remove_file(&script_path).await.ok();

    result
}
```

**Test Cases:**

| # | Scenario | Input | Expected |
|---|---|---|---|
| 1 | Simple code | `print("hello")` | stdout="hello\n" |
| 2 | Code with error | `1/0` | exit_code=1, stderr contains "ZeroDivisionError" |
| 3 | Timeout | `import time; time.sleep(100)` with timeout=1 | timed_out=true |
| 4 | Empty code | `""` | Error: empty code |
| 5 | Code too long | 40KB string | Error: code exceeds maxLength |
| 6 | Python not found | platform without python | Unsupported platform status |

---

### 2c: `capability.write_file`

**ID:** `capability.write_file`
**Category:** system
**Sensitivity:** dangerous
**Requires Grant:** true
**Execution Model:** sync
**agent_usable:** false by default (opt-in only)

**Input Schema:**

```json
{
  "type": "object",
  "properties": {
    "path": {
      "type": "string",
      "description": "File path, relative to project root, or absolute within allowed directories."
    },
    "content": {
      "type": "string",
      "description": "File content to write. Overwrites existing file entirely.",
      "maxLength": 1048576
    },
    "create_dirs": {
      "type": "boolean",
      "description": "Create parent directories if they don't exist (default: true).",
      "default": true
    }
  },
  "required": ["path", "content"],
  "additionalProperties": false
}
```

**Output Schema:**

```json
{
  "type": "object",
  "properties": {
    "bytes_written": {
      "type": "integer",
      "description": "Number of bytes written."
    },
    "path": {
      "type": "string",
      "description": "Resolved absolute path of the written file."
    }
  },
  "required": ["bytes_written", "path"]
}
```

**Path Resolution & Security:**

```rust
fn resolve_writable_path(requested: &str) -> Result<PathBuf> {
    let root = crate::infra::loader::paths::get_project_root();
    let raw = PathBuf::from(requested);
    let absolute = if raw.is_absolute() {
        raw
    } else {
        root.join(&raw)
    };
    let canonical = absolute.canonicalize()
        .map_err(|_| AppError::Other("Path does not exist or is invalid".into()))?;

    // Whitelist: project root + elaina-rs + Tool + Config + docs + Startup
    let allowed = vec![
        root.canonicalize()?,                    // project root files
        root.join("elaina-rs").canonicalize()?,  // Rust source
        root.join("Tool").canonicalize()?,       // Python tools
        root.join("Config").canonicalize()?,     // config files
        root.join("docs").canonicalize()?,       // documentation
        root.join("Startup").canonicalize()?,    // deployment
    ];

    let is_allowed = allowed.iter().any(|dir| canonical.starts_with(dir));
    if !is_allowed {
        return Err(AppError::Other(format!(
            "Path is outside allowed write directories: {}",
            canonical.display()
        )));
    }

    // Block .git directory explicitly
    if canonical.components().any(|c| c.as_os_str() == ".git") {
        return Err(AppError::Other("Cannot write to .git directory".into()));
    }

    Ok(canonical)
}
```

---

### 2d: `capability.patch_file`

**ID:** `capability.patch_file`
**Category:** system
**Sensitivity:** dangerous
**Requires Grant:** true
**Execution Model:** sync
**agent_usable:** false by default (opt-in only)

**Input Schema:**

```json
{
  "type": "object",
  "properties": {
    "path": {
      "type": "string",
      "description": "File path (same resolution rules as write_file)."
    },
    "old_string": {
      "type": "string",
      "description": "Text to find. Must be unique in the file unless replace_all is true.",
      "maxLength": 5000
    },
    "new_string": {
      "type": "string",
      "description": "Replacement text. Empty string to delete the matched text.",
      "maxLength": 5000
    },
    "replace_all": {
      "type": "boolean",
      "description": "Replace all occurrences instead of requiring a unique match.",
      "default": false
    }
  },
  "required": ["path", "old_string", "new_string"],
  "additionalProperties": false
}
```

**Output Schema:**

```json
{
  "type": "object",
  "properties": {
    "success": { "type": "boolean" },
    "diff": {
      "type": "string",
      "description": "Unified diff of the change (or error message)."
    },
    "replacements": {
      "type": "integer",
      "description": "Number of replacements made."
    }
  },
  "required": ["success", "diff", "replacements"]
}
```

**Fuzzy Matching Strategy (9 strategies, same as Hermes):**

```rust
fn find_exact(lines: &[String], target: &str) -> Option<usize>;
fn find_ignore_indent(lines: &[String], target: &str) -> Option<usize>;
fn find_ignore_all_whitespace(lines: &[String], target: &str) -> Option<usize>;
fn find_trimmed(lines: &[String], target: &str) -> Option<usize>;
fn find_ignore_leading_trailing_whitespace(lines: &[String], target: &str) -> Option<usize>;
fn find_case_insensitive(lines: &[String], target: &str) -> Option<usize>;
fn find_condense_whitespace(lines: &[String], target: &str) -> Option<usize>;
fn find_condense_and_trim(lines: &[String], target: &str) -> Option<usize>;
fn find_remove_all_whitespace(lines: &[String], target: &str) -> Option<usize>;
```

---

### 2e: `capability.search_files`

**ID:** `capability.search_files`
**Category:** system
**Sensitivity:** safe
**Requires Grant:** false
**Execution Model:** sync
**agent_usable:** true by default

**Input Schema:**

```json
{
  "type": "object",
  "properties": {
    "pattern": {
      "type": "string",
      "description": "Regex pattern for content search, or glob pattern for file search."
    },
    "target": {
      "type": "string",
      "enum": ["content", "files"],
      "description": "'content' searches inside file contents, 'files' searches for file names.",
      "default": "content"
    },
    "path": {
      "type": "string",
      "description": "Directory to search in (relative to project root or absolute). Default: project root.",
      "default": "."
    },
    "file_glob": {
      "type": "string",
      "description": "Filter files by extension/glob pattern in content mode (e.g., '*.py').",
      "default": null
    },
    "limit": {
      "type": "integer",
      "description": "Maximum results to return (default 50, max 200).",
      "default": 50,
      "minimum": 1,
      "maximum": 200
    },
    "context": {
      "type": "integer",
      "description": "Context lines before and after each match (content mode only, default 0, max 5).",
      "default": 0,
      "minimum": 0,
      "maximum": 5
    }
  },
  "required": ["pattern"],
  "additionalProperties": false
}
```

**Output Schema:**

```json
{
  "type": "object",
  "properties": {
    "total_count": { "type": "integer" },
    "matches": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "path": { "type": "string" },
          "line": { "type": "integer" },
          "content": { "type": "string" },
          "context_before": { "type": "array", "items": { "type": "string" } },
          "context_after": { "type": "array", "items": { "type": "string" } }
        }
      }
    },
    "truncated": { "type": "boolean" }
  },
  "required": ["total_count", "matches", "truncated"]
}
```

**Implementation note:** Use the `grep` / `rg` (ripgrep) CLI if available, or
a pure Rust search for portability. Prefer pure Rust to avoid external
dependency: implement recursive directory walk + regex matching using the
`regex` crate (already in Cargo.lock dependencies).

---

### 2f: `capability.agent_memory`

**ID:** `capability.agent_memory`
**Category:** memory
**Sensitivity:** safe
**Requires Grant:** false
**Execution Model:** sync
**agent_usable:** true by default

**Input Schema:**

```json
{
  "type": "object",
  "properties": {
    "operation": {
      "type": "string",
      "enum": ["get", "set", "delete", "search", "list_keys"],
      "description": "Memory operation to perform."
    },
    "key": {
      "type": "string",
      "description": "Key for get/set/delete operations. Max 255 chars.",
      "maxLength": 255
    },
    "value": {
      "type": "string",
      "description": "Value for set operation. Max 10,000 chars.",
      "maxLength": 10000
    },
    "query": {
      "type": "string",
      "description": "Search query (for search operation).",
      "maxLength": 500
    },
    "namespace": {
      "type": "string",
      "description": "Optional namespace for grouping related keys (default: 'default').",
      "default": "default",
      "maxLength": 64
    }
  },
  "required": ["operation"],
  "additionalProperties": false
}
```

**Output Schema:**

```json
{
  "type": "object",
  "properties": {
    "success": { "type": "boolean" },
    "value": {
      "type": "string",
      "description": "Returned value for get/search operations."
    },
    "entries": {
      "type": "array",
      "items": {
        "type": "object",
        "properties": {
          "key": { "type": "string" },
          "value": { "type": "string" },
          "updated_at": { "type": "string" }
        }
      },
      "description": "Multiple results for search/list_keys operations."
    },
    "total": { "type": "integer" }
  },
  "required": ["success"]
}
```

**Storage Schema (SQLite):**

```sql
CREATE TABLE IF NOT EXISTS agent_memory (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_id TEXT    NOT NULL,       -- agent profile this memory belongs to
    namespace  TEXT    NOT NULL DEFAULT 'default',
    key        TEXT    NOT NULL,
    value      TEXT    NOT NULL,
    created_at TEXT    NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT    NOT NULL DEFAULT (datetime('now')),
    access_count INTEGER DEFAULT 0,
    UNIQUE(profile_id, namespace, key)
);

CREATE INDEX idx_memory_profile ON agent_memory(profile_id);
CREATE INDEX idx_memory_search ON agent_memory(profile_id, namespace);
CREATE INDEX idx_memory_updated ON agent_memory(updated_at DESC);
```

**File location:** `Config/agent_memory.db` (next to `elaina_memory.db`)

---

## Step 1 Detail: AgentRuntime Implementation

### Files to create/modify

**Create:** `crates/core/src/service/agent/runtime.rs`

```rust
//! Unified agent execution runtime.
//!
//! Replaces the inline tool loop in chat_runner.rs with a reusable
//! AgentRuntime that can be shared across dialogue and coding-agent paths.
//!
//! Usage:
//!   let mut rt = AgentRuntime::new(runtime, registry, profile, max_iterations, turn_context);
//!   let result = rt.run(config, clients, system_prompt, &mut messages, &tools, model_route).await;
//!   // Then call the LLM one more time for the final text response.

mod tests;
```

**Modify:** `crates/core/src/service/agent/mod.rs`

```rust
pub mod runtime;        // NEW
pub mod capabilities;   // existing, will add 6 new capabilities here (or split)
pub mod exec_command;   // NEW (optional, can live in capabilities.rs)
pub mod exec_code;      // NEW (optional, can live in capabilities.rs)
pub mod file_ops;       // NEW (optional, can live in capabilities.rs)
pub mod agent_memory;   // NEW (optional, can live in capabilities.rs)
```

### Integration with chat_runner.rs

A new public function `run_agent_loop` is added alongside the existing
`run_bounded_planning`. The original is unchanged, gated by `#[cfg(feature = "legacy_chat_runner")]`:

```rust
// NEW: run_agent_loop — uses AgentRuntime internally
pub async fn run_agent_loop(
    config: &RuntimeConfig,
    clients: &HashMap<String, OpenAiCompatClient>,
    system_prompt: &str,
    messages: &mut Vec<Value>,
    tools: Option<&[Value]>,
    dispatch_tool: &(dyn Fn(&str, &str) -> BoxFuture<'static, String> + Send + Sync),
    model_route: Option<&str>,
    max_tool_calls: Option<u32>,
    required_first_tool: Option<&str>,
    single_use_tools: &[String],
) -> Result<ToolPlanningResult> {
    // Construct AgentRuntime and delegate
    ...
}

// EXISTING (unchanged): run_bounded_planning
// Kept for backward compatibility during migration.
// Remove when `legacy_chat_runner` feature is dropped.
pub async fn run_bounded_planning(...) -> Result<ToolPlanningResult> { ... }
```

### Integration with dialogue/service.rs

The existing call site (around line 733):

```rust
// OLD:
let planning_result =
    crate::service::dialogue::chat_runner::prepare_agent_messages_with_tools_bounded(
        &config, &self.clients, &prompt.system_prompt, &mut messages,
        tool_schemas, &move |name, args| { ... },
        active_model_route.as_deref(), turn_budget,
        required_first_tool, &single_use_tools,
    ).await?;

// NEW:
#[cfg(not(feature = "legacy_chat_runner"))]
let planning_result = {
    let mut agent_rt = crate::service::agent::runtime::AgentRuntime::new(
        self.runtime.clone(),
        self.registry.clone().unwrap(),
        tool_profile.unwrap_or_default(),
        config.agent_runtime.max_iterations,
        Some(&turn_context),
    );
    agent_rt.run(
        &config, &self.clients, &prompt.system_prompt, &mut messages,
        tool_schemas.as_deref(), active_model_route.as_deref(),
    ).await?
};

#[cfg(feature = "legacy_chat_runner")]
let planning_result =
    crate::service::dialogue::chat_runner::prepare_agent_messages_with_tools_bounded(
        &config, &self.clients, &prompt.system_prompt, &mut messages,
        tool_schemas, &move |name, args| { ... },
        active_model_route.as_deref(), turn_budget,
        required_first_tool, &single_use_tools,
    ).await?;
```

### Feature flag in Cargo.toml

In `crates/core/Cargo.toml`:

```toml
[features]
default = []
legacy_chat_runner = []  # preserve old tool loop during migration
```

---

## Step 2 Detail: New Capability Registration

### bootstrap.rs additions

After the Phase 3C registrations (around line 281), add:

```rust
// Phase 7: V7 Agent Runtime capabilities
if cfg!(not(feature = "legacy_chat_runner")) {
    let exec_command = Arc::new(
        crate::service::agent::exec_command::ExecCommandCapability::new()
    );
    let exec_code = Arc::new(
        crate::service::agent::exec_code::ExecCodeCapability::new()
    );
    let write_file = Arc::new(
        crate::service::agent::file_ops::FileWriteCapability::new()
    );
    let patch_file = Arc::new(
        crate::service::agent::file_ops::FilePatchCapability::new()
    );
    let search_files = Arc::new(
        crate::service::agent::file_ops::FileSearchCapability::new()
    );
    let agent_memory = Arc::new(
        crate::service::agent::agent_memory::AgentMemoryCapability::new()
    );
    registry.register_capability(exec_command)?;
    registry.register_capability(exec_code)?;
    registry.register_capability(write_file)?;
    registry.register_capability(patch_file)?;
    registry.register_capability(search_files)?;
    registry.register_capability(agent_memory)?;
}
```

Note: `search_files` and `agent_memory` are registered even without the
feature flag since they're safe capabilities with no security concerns.

### Agent profile updates

`Config/agent_profiles.json` additions to the default profile:

```json
{
  "id": "agent.elaina.default",
  "allowed_capabilities": [
    ...existing entries...,
    "capability.search_files",
    "capability.agent_memory"
  ]
}
```

`execute_command`, `execute_code`, `write_file`, `patch_file` are NOT added
to the default profile. They require explicit user action.

---

## Verification

### Unit Tests

**AgentRuntime loop tests** (`service/agent/runtime/tests.rs`):

| # | Test | Coverage |
|---|---|---|
| 1 | `loop_terminates_when_no_tools_match` | Empty tool list → immediate exit with 0 executed calls |
| 2 | `loop_respects_max_iterations` | Set max_iterations=5, give 10 tool-providing LLM responses → stops at 5 |
| 3 | `loop_respects_turn_budget` | Set turn_budget=2, max_iterations=10 → stops at 2 |
| 4 | `early_termination_marker_exits_loop` | LLM returns `##FINAL##` → loop exits immediately |
| 5 | `required_first_tool_enforced` | Wrong first tool → RequiredDegraded outcome |
| 6 | `single_use_tool_deduplicated` | Same tool called twice → second call rejected |
| 7 | `executed_and_successful_tool_names_recorded` | 3 calls, 1 fails → executed=[3], successful=[2] |
| 8 | `error_accumulation_does_not_crash_loop` | Tool dispatch panics → caught, recorded, loop continues |

**execute_command tests** (`service/agent/exec_command/tests.rs`):

| # | Test | Method |
|---|---|---|
| 1 | `echo_returns_stdout` | Run `echo test123`, assert stdout contains "test123" |
| 2 | `non_zero_exit_code` | Run `exit 42`, assert exit_code=42 |
| 3 | `timeout_kills_process` | Run `sleep 100` with timeout=1s, assert timed_out=true, process dead |
| 4 | `empty_command_rejected` | Empty string, assert error |
| 5 | `output_truncation` | Generate 100KB output with timeout=5s, assert truncated=true |
| 6 | `workdir_outside_sandbox` | Request `/etc` as workdir, assert path error |
| 7 | `env_isolation` | Run `echo $PATH`, assert PATH is set (not empty) |

Tests 1-2 use a short real command. Test 3 uses a timeout shorter than
the command's sleep. Tests 5-6 verify security boundaries. All tests
capture output through the capability's standard `execute()` path.

**execute_code tests** (`service/agent/exec_code/tests.rs`):

| # | Test | Method |
|---|---|---|
| 1 | `print_returns_stdout` | `print("hello")`, stdout contains "hello" |
| 2 | `runtime_error` | `1/0`, stderr contains "ZeroDivisionError" |
| 3 | `timeout` | `import time; time.sleep(100)` with timeout=1s |
| 4 | `empty_code_rejected` | Empty string, assert error |
| 5 | `python_not_found_graceful` | Test with PATH emptied (platform-dependent) |

**write_file tests** (`service/agent/file_ops/tests.rs`):

| # | Test | Method |
|---|---|---|
| 1 | `writes_new_file` | Write to a temp path in test dir, verify content |
| 2 | `creates_parent_dirs` | Write to `test/nested/dir/file.txt`, verify all dirs created |
| 3 | `overwrites_existing` | Write twice, verify last content wins |
| 4 | `rejects_path_outside_sandbox` | `/etc/passwd`, assert error |
| 5 | `rejects_git_dir` | `elaina-rs/.git/HEAD`, assert error |
| 6 | `content_too_large` | >1MB content, assert error |

**patch_file tests** (`service/agent/file_ops/tests.rs`):

| # | Test | Method |
|---|---|---|
| 1 | `simple_replacement` | Replace unique string, verify diff |
| 2 | `fuzzy_match_indent` | String with wrong indent → fuzzy match succeeds |
| 3 | `replace_all` | Replace multiple occurrences when flag is true |
| 4 | `non_unique_without_replace_all` | Non-unique string without flag → error |
| 5 | `delete_text` | Empty new_string, verify text removed |

**search_files tests** (`service/agent/file_ops/tests.rs`):

| # | Test | Method |
|---|---|---|
| 1 | `content_search_returns_matches` | Search for a known pattern in test data, verify matches |
| 2 | `file_search_by_glob` | `*.rs`, verify file list |
| 3 | `search_with_context` | Set context=2, verify surrounding lines returned |
| 4 | `no_matches` | Non-existent pattern, total_count=0 |
| 5 | `limit_enforced` | Set limit=5, verify ≤5 results |
| 6 | `rejects_path_outside_project` | `C:/Windows`, assert error |

**agent_memory tests** (`service/agent/agent_memory/tests.rs`):

| # | Test | Method |
|---|---|---|
| 1 | `set_and_get` | Set key=hello value=world, get returns world |
| 2 | `overwrite_existing_key` | Set twice, get returns latest value |
| 3 | `delete_key` | Set then delete, get returns empty |
| 4 | `search_by_substring` | Set multiple, search "hello" returns matches |
| 5 | `list_keys_in_namespace` | Set keys in default and custom namespaces, list filters correctly |
| 6 | `persistence_across_reopens` | Write to store, close, reopen, read back same data |
| 7 | `key_too_long` | 300-char key → error |
| 8 | `value_too_long` | 15,000-char value → error |

### Integration Tests

| # | Test | Method |
|---|---|---|
| 1 | `dialogue_turn_with_10_iterations` | Dialogue turn through AgentRuntime with max_iterations=10, tool_schemas with 4 tools, mock LLM returns tool calls |
| 2 | `agent_memory_persistence` | Set a value, simulate restart (drop and recreate store), read it back |
| 3 | `execute_command_in_dialogue` | Full dialogue turn that calls execute_command through tool dispatch, verifies output appears in messages |
| 4 | `capability_security_denied_without_grant` | Execute command without SecurityGrant → denied |
| 5 | `scripted_capability_load_and_execute` | (If Step 5 implemented) Load YAML capability, execute through dispatch |

### Build & Check Commands

```bash
# After each step
cargo check --workspace

# After implementing capabilities
cargo test -p elaina-core --test-threads=4 2>&1 | tail -20

# Full test suite after all V7.0 steps
cargo test --workspace 2>&1 | tail -30
```

---

## Real-Run Plan

### Per-Step Verification

After each implementation step:

1. **Step 1 (AgentRuntime struct + loop):** No real-run needed — unit tests
   cover the loop logic. Verify with `cargo test -p elaina-core runtime::agent`.

2. **Step 2a (execute_command):** Build debug binary, launch app, open OS
   Console, trigger `execute_command` with `echo "hello from Elaina agent"`,
   verify output appears in console logs.

3. **Step 2b (execute_code):** Same pattern, trigger with `print("hello")`,
   verify stdout capture.

4. **Step 2c-2f:** Create a test file via write_file, verify it exists on
   disk. Patch it, verify diff. Search for it, verify match. Store a memory,
   restart, verify persistence.

5. **Step 4 (dialogue integration):** Send a dialogue message that triggers
   a multi-tool chain (e.g., "search the web for X, then save it to a file").
   Verify the chain completes within the agent loop.

### Windows-Specific Checks

```bash
# Shell detection
# Run from MSYS bash:
cargo run -p elaina-core -- --test execute_command_shell_detection

# Python detection
cargo run -p elaina-core -- --test execute_code_python_detection

# Path sandbox enforcement (NTFS)
cargo run -p elaina-core -- --test write_file_sandbox_enforcement
```

---

## Config Changes

### New section in `Config/setting.yaml`

```yaml
agent_runtime:
  max_iterations: 10
  sandbox_dirs:
    - "."           # project root (relative paths resolved at runtime)
  execution:
    command_timeout_secs: 30
    code_timeout_secs: 60
    max_output_bytes: 51200   # 50 KB
    max_command_length: 4096
    max_code_length: 32768
  memory:
    max_entries: 1000
    db_path: "Config/agent_memory.db"  # relative to project root
```

### New RuntimeConfig struct fields

In `infra/loader/config.rs`:

```rust
#[derive(Debug, Clone, Deserialize)]
pub struct AgentRuntimeConfig {
    pub max_iterations: u32,
    pub sandbox_dirs: Vec<String>,
    pub execution: ExecutionConfig,
    pub memory: MemoryConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExecutionConfig {
    pub command_timeout_secs: u64,
    pub code_timeout_secs: u64,
    pub max_output_bytes: usize,
    pub max_command_length: usize,
    pub max_code_length: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MemoryConfig {
    pub max_entries: usize,
    pub db_path: String,
}
```

---

## Startup Sync Plan

After each real-run verification that changes functional behavior:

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

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| AgentRuntime abstraction adds latency to simple tool calls | Medium | Low | Fast-path: if `max_iterations == 1` and no turn policy, dispatch directly without constructing runtime. Check at call site. |
| `execute_command` enables arbitrary system access | High | Critical | Requires explicit SecurityGrant + profile opt-in. Never in default profile. Sandbox directory enforcement validated at compile+test time. |
| `execute_code` Python process not found | Medium | Medium | Graceful degradation: report `unsupported` platform status, don't crash. Document known platforms in CAPABILITY_INVENTORY. |
| Scripted YAML capabilities bypass Rust type safety | Low (V7.0 stretch) | Medium | Schema validation at load time. Command injection blocked by single-arg passing. Metacharacters in YAML field names rejected. |
| Coding Agent integration introduces regressions | Medium | High | Existing dispatch path untouched until V7.1. Migration opt-in behind feature flag. |
| Agent loop with 50 iterations consumes excessive API tokens | Low | Medium | Default budget is 10. `max_iterations` is runtime-configurable. `##FINAL##` early exit prevents unnecessary rounds. |
| SQLite dependency for agent_memory | Low | Low | `rusqlite` already in Cargo.lock (used by Lumos/memory). |
| Dialogue system migration regresses existing turns | Medium | High | Legacy `run_bounded_planning` preserved behind `#[cfg(feature = "legacy_chat_runner")]`. Switchover is gradual: V7.0 ships with legacy as default, V7.1 promotes AgentRuntime to default. |
| execute_command sandbox bypass via symlink on Windows | Low | Medium | Resolve canonical path before validation (dereference symlinks). Documented known limitation on Windows junction points. |

---

## Result Record

```
Changed:
  - Created Docs/programs/V7_AGENT_RUNTIME_PLAN.md — full planning document
  - Docs/ENGINEERING_GUIDE.md — added V7 row to "When To Read More" table
  - Docs/OBJECT_ARCHITECTURE_STATUS.md — mentioned V7 as proposed track
  - Initial commit: cd1bfa5 docs: add V7 Agent Runtime plan

Verified:
  - Markdown structure review: document follows the ENGINEERING_GUIDE template
    (Scope, Affected surfaces, Path/OS check, Implementation steps, Verification,
    Real-run plan, Startup sync plan, Rollback risks)
  - ENGINEERING_GUIDE.md table is correctly formatted (verified via read_file)
  - git add + commit succeeded (commit cd1bfa5)

Real-run result:
  Not applicable — document-only update.

Startup sync result:
  Not applicable — no binary changed.

Problems encountered:
  Initial patch to ENGINEERING_GUIDE.md had a formatting issue with literal
  \n; fixed with a second patch.

Remaining risks/follow-up:
  The plan is proposed but not yet implemented. No code changes made.
  Next step: begin Step 1 implementation (AgentRuntime struct + loop) when
  user approves.

Commit:
  cd1bfa5 docs: add V7 Agent Runtime plan — unified agent loop, new capabilities,
  planning and delegation
```

## 2026-06-26 Step 1 Runtime Scaffold

Status: completed as a migration scaffold.

Scope:

- Add the first reusable `AgentRuntime` implementation for the V7 loop without
  changing the production dialogue call path yet.
- Add optional runtime configuration defaults for future agent-loop limits,
  execution resource limits, and agent-memory settings.
- Keep the legacy `chat_runner::run_bounded_planning` path available while the
  runtime is introduced and tested behind a narrow boundary.

Affected surfaces:

- `crates/core/Cargo.toml`
- `crates/core/src/infra/loader/config.rs`
- `crates/core/src/service/agent/mod.rs`
- `crates/core/src/service/agent/runtime.rs`
- `crates/core/src/service/dialogue/chat_runner.rs`
- this planning and result record

Path/OS compatibility check:

- No production filesystem, shell, process, or platform execution behavior is
  introduced in this step.
- New config defaults use relative paths only, including
  `Config/agent_memory.db`; the database and execution capabilities are not
  created or invoked by this scaffold.

Implementation steps:

1. Add `AgentRuntime` with layered `max_iterations` and per-turn tool budget
   enforcement.
2. Preserve required-first-tool and single-use-tool policy behavior from the
   existing dialogue runner.
3. Add a `legacy_chat_runner` feature flag as the compatibility escape hatch
   for the gradual migration.
4. Add runtime-config structs and defaults while leaving active dialogue
   integration for a later V7 step.
5. Add focused unit tests for budget, iteration, state recording, and elapsed
   diagnostics.

Verification:

- `cargo check -p elaina-core`
- `cargo test -p elaina-core service::agent::runtime`
- `git diff --check`

Real-run plan:

- No executable app run is required for this scaffold-only step because the
  production dialogue path is not switched to `AgentRuntime` yet. The later
  dialogue integration step must run the full executable dialogue acceptance
  route before changing user-visible behavior.

Startup sync plan:

- Not required for this scaffold-only Rust library update. Startup sync becomes
  required when the runtime is wired into the Tauri dialogue behavior or when a
  Windows Tauri build is produced as part of the acceptance pass.

Changed:

- Added `AgentRuntime` as a reusable per-turn tool loop scaffold.
- Added optional `agent_runtime` configuration defaults to `RuntimeConfig`.
- Exported `service::agent::runtime`.
- Kept legacy dialogue planning behavior active; no production call path was
  switched in this step.

Verified:

- `cargo check -p elaina-core`: passed with existing warnings plus scaffold
  warnings for helper methods not yet used by production code.
- `cargo test -p elaina-core service::agent::runtime`: passed, 15 tests.
- `git diff --check`: passed with line-ending conversion notices only.

Real-run result:

- Not applicable for this scaffold-only step; no user-facing runtime behavior
  was switched.

Startup sync result:

- Not applicable for this scaffold-only step.

Problems encountered:

- The initial feature comment described the feature direction ambiguously; it
  was corrected to state that `legacy_chat_runner` preserves the legacy path.

Remaining risks/follow-up:

- `AgentRuntime::run` is not yet covered by mock-client integration tests and
  is not wired into dialogue production behavior.
- Future V7 steps must prove required-first-tool, single-use, early-final, and
  multi-turn tool-loop behavior through executable tests before replacing the
  legacy runner.

Commit:

- Pending.
