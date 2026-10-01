# Capability Inventory

> Generated: 2026-06-02 during Phase 0.
> Updated: 2026-08-07 for the V7 Agent Runtime foundation capability and exposure policy.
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
| — | `capability.generate_image` | image | sensitive | false | sync | `service/agent/image_generation.rs` |
| 8 | `capability.read_web_page` | web | sensitive | false | sync | `service/agent/capabilities.rs` |
| 9 | `capability.extract_web_links` | web | sensitive | false | sync | `service/agent/capabilities.rs` |
| 10 | `capability.clip_web_page_to_world` | web/world | sensitive | false | sync | `service/agent/capabilities.rs` |
| 11 | `capability.open_elaina_browser` | web | sensitive | false | fire_and_forget | `service/agent/capabilities.rs` |
| 12 | `capability.close_elaina_browser` | web | safe | false | fire_and_forget | `service/agent/capabilities.rs` |
| 13 | `capability.clear_browser_page_cache` | web | safe | false | sync | `service/agent/capabilities.rs` |
| 14 | `capability.read_file` | system | dangerous | true | sync | `service/agent/capabilities.rs` |
| 15 | `capability.set_system_volume` | system | sensitive | false | sync | `service/agent/capabilities.rs` |
| 16 | `capability.change_avatar_skin` | renderer | sensitive | false | sync | `service/agent/capabilities.rs` |
| 17 | `capability.read_system_time` | system | safe | false | sync | `service/agent/capabilities.rs` |
| 18 | `capability.search_files` | system | dangerous | true | sync | `service/agent/file_ops.rs` |
| 19 | `capability.agent_memory` | memory | safe | false | sync | `service/agent/agent_memory.rs` + `infra/database/agent_memory.rs` |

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
| 8 | `capability.write_file` | system | dangerous | true | sync | `service/agent/file_ops.rs` |
| 9 | `capability.patch_file` | system | dangerous | true | sync | `service/agent/file_ops.rs` |

## V7 Agent Runtime Exposure Policy

`capability.search_files` is registered with `extra.agent_usable: true`, but it
uses `sensitivity: dangerous` and `extra.requires_grant: true` because project
text may contain credentials or other sensitive material. It is intentionally
absent from `agent.elaina.default`; adding it to a custom profile does not
bypass runtime grant admission.

`capability.agent_memory` is registered with `extra.agent_usable: true`, uses
`sensitivity: safe` and `extra.requires_grant: false`, and is seeded and
migrated into `agent.elaina.default`. Its storage is scoped by profile and
namespace, and calls still execute through `AppRuntime::dispatch`.

`capability.write_file` and `capability.patch_file` are registered for governed
runtime discovery, but use `sensitivity: dangerous`,
`extra.requires_grant: true`, and `extra.agent_usable: false`. They are absent
from the default profile and are not emitted as LLM tool schemas. Registry
presence is not authorization: successful invocation requires an admitted
runtime principal and an applicable `SecurityGrant`, and remains subject to
audit and project-root path constraints.

Current implementation boundaries:

```text
search_files  -> project-root-scoped regex/glob search; grant required; not in the default profile
agent_memory  -> profile-and-namespace-scoped SQLite key/value memory; present in the default profile
write_file    -> project-root-scoped whole-file write; refuses .git paths; not agent-usable
patch_file    -> project-root-scoped exact-match replacement; not agent-usable; fuzzy matching deferred
```

### Deferred Process-Execution Capability Designs

`capability.execute_command` and `capability.execute_code` are proposed V7
capability IDs, not current runtime capabilities. Their source-level
implementations remain inactive scaffolding: they are not registered in
`ObjectRegistry`, are not discoverable through capability schemas, are absent
from all default profiles, and cannot be successfully dispatched through
`AppRuntime`.

| Proposed Capability ID | Planned Category | Planned Sensitivity | Planned Grant Policy | Current Status | Intended Implementation |
|---|---|---|---|---|---|
| `capability.execute_command` | system | dangerous | required | implementation scaffold present; registration intentionally deferred | `service/agent/exec.rs` |
| `capability.execute_code` | system | dangerous | required | implementation scaffold present; registration intentionally deferred | `service/agent/exec.rs` |

Registration remains blocked until the repository has executable evidence for:

- explicit-grant acceptance and non-granted refusal;
- Windows and Unix shell/interpreter discovery;
- project-root working-directory confinement;
- timeout, child termination, and process reaping;
- independent stdout/stderr caps without pipe deadlock;
- truthful unsupported-platform reporting;
- exact debug/release artifact smoke and Startup synchronization where
  applicable.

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
- Source code or a `CapabilityDescriptor` alone does not make a capability
  available. A current runtime capability must be registered in
  `ObjectRegistry`; an unregistered design belongs in a deferred section and
  must not appear in either registered-capability table.

## Update Record: V7 Foundation Capability Inventory

Status: implemented; pending commit.

Scope:

- Synchronize the stable capability inventory with the V7 foundation exposure
  and registration policy.
- Record `search_files` as agent-usable but dangerous and grant-gated, while
  keeping it out of the default profile.
- Record `agent_memory` as the safe V7 capability present in the default
  profile, file mutation as registered internal runtime capability, and process
  execution as inactive, unregistered scaffolding.

Affected surfaces:

- `Docs/reference/CAPABILITY_INVENTORY.md`

Path/OS compatibility check:

- Documentation-only update; no production path or platform behavior changes.
- The inventory will preserve the runtime's platform-neutral registration
  language and will not claim process-execution support on any host.

Implementation steps:

1. Refresh the inventory update date.
2. Add the registered V7 capabilities to the existing agent-usable and internal
   runtime tables according to their descriptor and default-profile policy.
3. Add a V7 exposure-policy section and a separate deferred-design table for
   the unregistered process-execution scaffolds.
4. Add the rule that source code or a descriptor does not establish runtime
   availability without `ObjectRegistry` registration.

Verification:

- Confirm the inventory entries match the capability descriptors, bootstrap
  registration assertions, and default-profile seed/migration policy.
- Run the release documentation gate.
- Run `git diff --check` for this file.

Real-run plan:

- Not applicable; this update changes documentation only.

Startup sync plan:

- Not applicable; no application artifact is produced.

Rollback/follow-up risks:

- The inventory will become stale if registration, descriptor metadata, or
  default-profile policy changes without a matching reference update.
- Deferred process capabilities must not be moved into a registered table until
  executable acceptance closes their platform and lifecycle risks.

Changed:

- Updated the inventory date for the V7 foundation capability policy.
- Added `search_files` and `agent_memory` to the agent-usable table with their
  distinct grant and default-profile policies.
- Added registered `write_file` and `patch_file` capabilities to the internal
  runtime table.
- Added the V7 exposure policy and recorded `execute_command` and
  `execute_code` only as inactive, unregistered scaffolding in a deferred-design
  table.
- Added the rule that descriptor source alone does not establish runtime
  capability availability without `ObjectRegistry` registration.

Verified:

- `npm --prefix elaina-rs/Web run check:release-gate`: passed.
- Descriptor/registration/default-profile cross-check: passed for all six V7
  IDs, including explicit absence of process-execution registration.
- Scoped Markdown link check: passed; this document contains no Markdown link
  targets.
- `git diff --check -- elaina-rs/Docs/reference/CAPABILITY_INVENTORY.md`:
  passed with a line-ending conversion notice only.

Real-run result:

- Not applicable; this was a documentation-only contract synchronization.

Startup sync result:

- Not applicable; no application artifact was produced.

Problems encountered:

- The first combined patch did not match the exact existing Important Rules
  sentence and was rejected without changing content. The update was reapplied
  as smaller verified patches.

Remaining risks/follow-up:

- This reference describes matching uncommitted runtime changes and must be
  committed with them; committing the inventory alone would make it disagree
  with the current repository `HEAD`.
- Process-execution registration remains blocked on the acceptance evidence
  listed in the deferred section.

Commit:

- `feat(agent): harden V7 runtime foundation`

### Search and image model routes

`web_search` reuses the saved official DeepSeek reasoning provider through the
Anthropic-compatible server search tool. Explicit `ELAINA_SEARCH_BACKEND=brave`
retains the legacy backend; `off`/`disabled` disables search. Results must include
structured search sources; free-form model prose alone is an error.

`generate_image` uses the optional `image_primary` model route in Magic Circuit.
It is omitted from dialogue tools when disabled, and capability execution also
checks the current route. OpenAI-compatible image generation accepts one PNG,
JPEG or WebP via base64 or an unauthenticated URL download, saves the image and
Markdown drawing record under World/Artifacts/drawing, then emits a standard
ObjectEvent (`image_generated`) for the shared interactive drawing reminder.
No automatic image retry is performed. Image downloads never carry API keys.

## TypeScript Tool Extensions

Installed plugin manifests can bind capabilities to compiled `.js`, `.mjs`, or
`.cjs` entrypoints. The existing plugin scanner registers them after core
objects. They enter the same profile-filtered Agent tool list and audited
`AppRuntime` dispatch path as other capabilities; no separate Agent loop or
companion-state authority is introduced.

The host forces Node-backed descriptors to `sensitivity: dangerous` and
`requires_grant: true`, regardless of manifest claims. Installation does not
add a capability to any default profile or create a security grant. Tool IDs
are installation-defined; the text-statistics example is not a built-in or
automatically registered capability.

Entrypoints must be files contained in the plugin installation directory.
Node is resolved from PATH or `ELAINA_PLUGIN_NODE`. Each call uses the existing
`elaina.plugin.sidecar.invoke` v0.1 envelope in a fresh process, with a
five-second I/O/execution deadline, a 64 KiB request limit, and independent
50 KiB stdout/stderr limits. Windows jobs and Unix process groups own normal
descendant lifetime; this is not an OS permission sandbox. Installation and
grants must therefore be limited to reviewed code.

See the [TypeScript SDK and installation instructions](../../agent-tool-sdk/README.md).

## Update Record: TypeScript Tool Extensions (2026-10-01)

Status: implemented and verified on Windows.

Scope:

- Extend the existing plugin sidecar contract to execute compiled JavaScript
  tools with Node.js; keep the Agent loop and authoritative companion state in Rust.
- Reuse plugin scanning, registered capabilities, profile allow-lists, grants,
  and audit instead of adding a second Agent backend or registration mechanism.
- Provide a small TypeScript SDK and a portable, opt-in text-statistics example.

Affected surfaces:

- `crates/core/src/plugin/manifest.rs`, `plugin/runtime.rs`, and a plugin-local
  sidecar transport/ownership module.
- `elaina-rs/agent-tool-sdk/` and executable plugin integration evidence.
- This capability reference and SDK usage documentation.

Path/OS compatibility check:

- Resolve plugin entrypoints relative to their installation directory and
  reject escapes, including symlinks; a declared missing entrypoint cannot
  silently fall back to another executable.
- Use Node from PATH or the explicit `ELAINA_PLUGIN_NODE` executable override;
  never introduce absolute host paths in production code or launch via a shell.
- Support compiled `.js`, `.mjs`, and `.cjs` entrypoints on Windows and Unix.
  Report missing Node and unsupported hosts explicitly. Compile `.ts` first.
- Keep legacy native/script plugin launches compatible. Bound request/output
  sizes and the entire I/O lifetime, including writes, and own process cleanup.

Implementation steps:

1. Add Node entrypoint discovery and plugin-directory containment to existing scanning.
   Correct JSON manifest parsing if integration exposes a format mismatch;
   preserve YAML manifests and the canonical capability descriptor shape.
2. Add bounded sidecar I/O with timeout/cancellation cleanup, independently
   drained stdout/stderr, Windows job ownership and Unix process-group ownership.
3. Add a dependency-free runtime SDK, a compiled TypeScript example, and
   installation instructions using the existing manifest format.
4. Keep examples outside `Plugins/` and do not change default profiles or
   security grants. Extension invocation must pass existing runtime admission.
5. Verify the compiled example through registered Agent tools, denial before
   grants, granted execution and audit, plus transport failure/lifecycle cases.

Verification:

- `npm --prefix elaina-rs/agent-tool-sdk ci`, SDK build and executable tests.
- Windows `cargo build -p elaina-core`, `cargo check --workspace`, focused plugin
  tests and a PostgreSQL-isolated Agent-to-TypeScript integration scenario.
- Existing release and core-boundary gates; `git diff --check`.

Real-run plan:

- Execute the compiled TS example through `dispatch_capability` and the real
  `AppRuntime` using an isolated database schema and temporary plugin root.
- Exercise invalid/missing entrypoints, malformed or oversized output, timeout,
  cancellation and subprocess cleanup without foreground desktop interaction.

Startup sync plan:

- Rebuild the debug Tauri application with `scripts/deploy-debug.ps1` and sync
  the verified executable to the repository-root Startup directory.

Rollback/follow-up risks:

- Node is an optional runtime dependency, not automatically installed or bundled.
- Process ownership is lifecycle management, not an OS permission sandbox;
  installed plugin code must be reviewed and explicitly admitted.
- Do not migrate existing tools or Agent orchestration in this update. Future
  orchestration extraction needs a separate versioned bidirectional contract.

Changed:

- Extended the existing plugin scanner and transport to Node-backed `.js`,
  `.mjs`, and `.cjs` tools without changing the Rust Agent loop or companion state.
- Added the TypeScript SDK, text-statistics example, locked build dependencies,
  opt-in installation instructions, and protocol/integration evidence.
- Forced Node capability descriptors to dangerous, grant-required metadata;
  manifests cannot downgrade this policy. Default profiles/grants are unchanged.
- Confined discovered entrypoints to installation directories and removed
  fallback execution when a declared entrypoint is missing.
- Bounded stdin/request, stdout, stderr, execution time, and invocation-owned
  subprocess lifetime. Preserved the existing v0.1 envelope and legacy responses.
- Corrected JSON manifest parsing to preserve data-bearing capability enums;
  YAML manifests retain their existing parser.

Verified:

- Windows Node.js 24.11.0: `npm --prefix elaina-rs/agent-tool-sdk ci` and
  `npm --prefix elaina-rs/agent-tool-sdk test`: passed, three executable tests.
- Windows `cargo test -p elaina-core --lib plugin:: -- --include-ignored`:
  eight tests passed after the final parser change. This includes legacy script
  invocation/audit and Node timeout, cancellation, output limits, and descendant
  heartbeat termination. Compiler stderr is in `target/plugin-unit-build.log`.
- Windows `cargo test -p elaina-core --test typescript_tools -- --include-ignored`:
  two tests passed with an isolated PostgreSQL schema. The compiled SDK example
  passed actual profile filtering, invalid-argument rejection, denial without
  a grant, granted execution, and admission audit. Installation names contain
  spaces and Chinese characters. Weaker manifest metadata did not bypass grants.
- Windows `cargo build -p elaina-core`, final `cargo check --workspace`, and
  final debug `cargo build -p elaina-tauri`: passed.
- Release gate, core-boundary gate, and touched Markdown link checks: passed.
- No new concrete-layer dependency violation was introduced.
- Staged `git diff --cached --check`: passed.

Real-run result:

- Background executable evidence passed on Windows using real Node processes,
  compiled TypeScript, `dispatch_capability`, the real `AppRuntime`, and an
  automatically cleaned isolated PostgreSQL schema. No live model or foreground
  desktop interaction was needed; the test validates the tool execution contract.
- Unicode sample returned eight code points, five non-whitespace characters,
  and two lines. Unauthorized calls were refused and both refusal and admitted
  invocation were present in the audit ledger.
- Timeout and cancellation stopped spawned descendant heartbeat activity;
  separate stdout/stderr overflow and a non-reading worker returned bounded errors.

Startup sync result:

- `scripts/deploy-debug.ps1 -SkipWeb`: passed. The script verified the embedded
  frontend was current and deployed the debug executable to repository-root
  `Startup/elaina-tauri-debug.exe`; no running Startup copy needed stopping.
- Built/deployed SHA-256:
  `37FCEC58B84795D497B21FF07F65507B74AD82F703ED01BAACC21A4AD706603F`.

Problems encountered:

- WSL npm could not create dependency symlinks on the mounted Windows filesystem;
  locked installation/build/testing succeeded using Windows npm instead.
- The initial test build needed a Debug implementation for its transport result;
  this was fixed before acceptance. A legacy test also needed the existing
  database URL loaded into the test process; no credentials were printed or saved.
- End-to-end discovery exposed JSON manifests being parsed as YAML, which could
  not preserve the custom capability enum. Format-aware parsing fixed discovery.

Remaining risks/follow-up:

- Unix process-group code is present, but Linux/macOS executable acceptance and
  symlink fixtures were not run on this Windows toolchain. No cross-platform
  runtime verification is claimed.
- Node remains an optional installed dependency; the SDK/example is provided
  but not automatically installed in the user's Plugins directory or activated.
- Process ownership is not a hostile-code sandbox. Review installed code and
  retain explicit grants. Node workers have no SDK callback for authoritative state.
- Full MCP, persistent Node services, TS orchestration, and longer-running tool
  protocols remain separate follow-up work.

Commit:

- `feat(agent): support TypeScript tool plugins`
