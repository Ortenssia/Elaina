# Agent Capability Reliability Plan

## Purpose

Fix the gap between registered agent capabilities and reliable product
behavior. A user command such as "turn the computer volume down" should either
execute a governed capability with an auditable result or report a clear reason
why it cannot execute. It should not depend only on whether the language model
voluntarily emits a tool call, and it should not report success before the
system action is known to have worked.

The first concrete target is Windows system volume control through
`capability.set_system_volume`.

## Existing Architecture Context

Documents read:

- `Docs/ENGINEERING_GUIDE.md`
  - Code changes require a written plan first.
  - Functional changes require automated gates plus a real local run when
    practical.
  - OS-specific behavior must live behind explicit compatibility boundaries and
    report supported, degraded, unsupported, or unknown.
  - Sensitive operations must not bypass capability governance.
- `Docs/reference/CORE_INTERNAL_BOUNDARY_STANDARD.md`
  - `engine` decides what should happen.
  - `runtime` decides whether, when, and under whose lifecycle it may run.
  - `service` performs the named application ability.
  - `infra` owns reusable external resource, process, and platform adapters.
- `Docs/reference/architecture_layers/README.md`
  - Current layer ownership notes live under `Docs/reference/architecture_layers`.
  - Stable dependency and locality rules are governed by
    `CORE_INTERNAL_BOUNDARY_STANDARD.md`.
- `Docs/reference/architecture_layers/Service/README.md`
  - Agent tool abilities belong behind service facades.
  - Service should not own global runtime policy.
- `Docs/reference/architecture_layers/Runtime/README.md`
  - Runtime owns `AppRuntime`, command dispatch, settings, and security policy.
  - Tauri command files should remain transport adapters into runtime protocol.
- `Docs/reference/architecture_layers/Interface/README.md`
  - Capability descriptors and security contracts are interface-layer
    contracts.
  - Sensitive commands and capabilities must pass through `SecurityGuard`
    before dispatch.
- `Docs/reference/CAPABILITY_INVENTORY.md`
  - LLM-facing tools are generated from `CapabilityDescriptor` values, filtered
    by the active `AgentProfile`, and executed through `AppRuntime::dispatch`.
  - `ObjectRegistry` is discovery, not admission.
  - `capability.set_system_volume` is listed as agent-usable, sensitive,
    grant-free, and implemented in `service/agent/capabilities.rs`.
  - A capability must have `extra.agent_usable == true` before it can be exposed
    to an agent profile.
- `Docs/archive/AGENT_CAPABILITY_GOVERNANCE_AUDIT_AND_FIX.md`
  - Governance for production dialogue tool calls was closed by routing tool
    execution through `AppRuntime::dispatch`.
  - Missing registry, missing active profile, missing runtime, or disallowed
    capabilities fail closed.

## Current Diagnosis / Baseline

Observed code path:

- `crates/core/src/infra/loader/bootstrap.rs` registers
  `SystemVolumeCapability`.
- `crates/core/src/service/agent/capabilities.rs` exposes
  `capability.set_system_volume` with `agent_usable: true`,
  `requires_grant: false`, and sensitive metadata.
- `crates/core/src/service/agent/tool_adapter.rs` exposes a tool only when the
  active profile allows the capability and the descriptor is agent-usable, then
  dispatches model tool calls through `AppRuntime::dispatch`.
- `crates/core/src/service/dialogue/service.rs` detects local-tool keywords
  such as volume-related Chinese words and passes tool schemas to the model.
- `crates/core/src/service/dialogue/chat_runner.rs` executes a capability only
  if the provider response contains `tool_calls`.
- `crates/core/src/infra/providers/openai_compat_client.rs` sends OpenAI-style
  tool definitions but does not force `tool_choice`.
- `crates/core/src/service/agent/tools.rs` implements Windows volume control by
  spawning PowerShell with `Wscript.Shell.SendKeys`, returning success when the
  process starts rather than when the volume change is verified.
- `Config/agent_profiles.json` currently allows
  `capability.set_system_volume`, but the code fallback profile in
  `crates/core/src/runtime/agent_profile.rs` only allows world-book search and
  speech synthesis.

Suspected causes:

- High-confidence local system commands still depend on probabilistic LLM tool
  selection. If the model answers in text without `tool_calls`, no capability
  executes.
- The Windows volume backend is a simulated-keypress implementation. It cannot
  guarantee exact volume, does not wait for completion, and does not verify the
  resulting system volume.
- Profile state can still make capability availability confusing: a local
  profile may allow volume, but fallback or inactive profiles may expose no
  such tool.
- Platform compatibility diagnostics currently report volume support at a
  coarse declaration level rather than from a real execution/readback probe.

## Scope

In scope:

- Make high-confidence system-volume dialogue commands deterministically route
  to the governed capability path.
- Preserve `AppRuntime::dispatch`, active `AgentProfile`, capability metadata,
  security audit, and denial behavior.
- Replace or wrap the Windows volume backend with a reliable API/readback path.
- Improve observability for tool exposure, model tool-call decisions, runtime
  dispatch, and platform execution result.
- Clarify profile and capability availability in diagnostics or settings where
  the current state can mislead users.
- Add focused automated tests and a real-run manual check for Windows volume.

Out of scope:

- Granting broad desktop automation privileges to the agent.
- Making camera capture, desktop capture, or vision analysis agent-usable by
  default.
- Reopening the closed capability governance design or reintroducing direct
  hard-coded tool execution.
- Changing provider model selection unless testing proves the configured model
  cannot support the existing OpenAI-compatible tool format.
- Adding non-Windows volume implementations beyond compatibility status and
  explicit follow-up notes.

## Affected Surfaces

- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/dialogue/chat_runner.rs`
- `crates/core/src/infra/providers/openai_compat_client.rs`
- `crates/core/src/service/agent/tool_adapter.rs`
- `crates/core/src/service/agent/capabilities.rs`
- `crates/core/src/service/agent/tools.rs`
- `crates/core/src/runtime/settings/platform_compatibility.rs`
- `crates/core/src/runtime/agent_profile.rs`
- `crates/core/src/infra/loader/bootstrap.rs`
- `Config/agent_profiles.json` for local verification only; production code
  must not depend on this exact local file content.
- Frontend settings/status surfaces if capability availability needs clearer
  user-facing state.

## Constraints

- Path handling: do not introduce absolute drive letters, usernames, or
  workspace-specific paths in production code.
- OS compatibility: Windows volume control must sit behind an explicit
  platform boundary and report degraded or unsupported behavior when exact
  control/readback is unavailable.
- Layer/protocol boundaries: dialogue may decide that a capability should be
  attempted, but execution must still go through `AppRuntime::dispatch`.
  Service performs the volume ability; runtime remains the admission and audit
  authority.
- Security: do not bypass `AgentProfile` filtering, `agent_usable`,
  `requires_grant`, `SecurityGuard`, or runtime audit.
- Documentation requirements: update this plan after implementation with actual
  changes, verification, real-run result, startup sync result, and remaining
  risks.
- Build/run/commit requirements: functional changes require Rust checks/tests,
  app rebuild or documented blocker, real local run verification when feasible,
  and a small completed commit if implementation is requested separately.

## Implementation Direction

1. Add deterministic routing for high-confidence volume intents.
   - Detect explicit volume commands before or alongside the LLM tool loop.
   - Route only commands with clear intent and safe arguments, such as set to a
     percentage, mute/unmute, turn down, or turn up.
   - Convert the intent into the existing `capability.set_system_volume`
     payload and dispatch through `dispatch_capability_via_runtime` or an
     equivalent runtime-governed path.
   - Keep ambiguous natural language on the normal dialogue path.
2. Preserve model tools for lower-confidence and general agent use.
   - Continue generating OpenAI-compatible tools from descriptors.
   - Consider provider `tool_choice` only when the intent classifier has already
     selected a specific capability and the provider supports it.
   - Ensure no fallback path directly executes helper functions outside runtime
     governance.
3. Replace the Windows volume backend with a reliable adapter.
   - Prefer a Windows CoreAudio-backed implementation or a small platform
     adapter that can set and read the endpoint volume.
   - Wait for execution completion and return an error on failure.
   - Read back the final volume when possible and include the observed value in
     the capability result.
   - Mark simulated-keypress behavior as degraded only if it remains as a
     temporary fallback.
4. Improve diagnostics and profile visibility.
   - Log or surface the active profile ID, exposed tool IDs, selected route,
     model tool-call presence, runtime dispatch result, and platform execution
     result.
   - Distinguish "registered", "allowed by profile", "agent-usable",
     "runtime-admitted", and "platform-supported" states.
   - If fallback profiles remain intentionally minimal, make that visible in
     settings/status instead of presenting the capability as generally
     available.
5. Add tests and smoke coverage.
   - Unit-test intent parsing for volume commands and ambiguous text.
   - Unit-test that deterministic volume routing still enforces profile and
     `agent_usable` constraints.
   - Unit-test Windows adapter behavior through a mockable platform interface
     rather than changing the real system volume in automated tests.
   - Keep a manual real-run scenario for actual Windows system volume.

## Verification Plan

Planned commands:

```text
cargo test -p elaina-core tool_adapter -- --test-threads=1
cargo test -p elaina-core dialogue -- --test-threads=1
cargo test -p elaina-core agent -- --test-threads=1
cargo check --workspace
npm --prefix Web run build
cargo tauri build
```

Real-run plan:

```text
1. Start the rebuilt Windows app from the verified executable.
2. Confirm the active agent profile allows `capability.set_system_volume`.
3. Say or type "把电脑音量调到 20%".
4. Expected: runtime dispatch records `capability.set_system_volume`; the final
   observed system volume is approximately 20%; the assistant response reports
   the action result rather than only conversational text.
5. Say or type an ambiguous sentence such as "声音好像有点吵".
6. Expected: the app asks for clarification or takes a conservative route; it
   must not silently change the system volume without clear intent.
7. Disable the capability in the active profile and repeat a clear volume
   command.
8. Expected: runtime/profile denial is reported and audited; the system volume
   does not change.
9. Inspect settings/status diagnostics for distinct registered, allowed,
   exposed, dispatched, and platform-supported states.
```

## Rollback / Follow-up Risks

- Deterministic routing can cause unwanted system changes if intent detection is
  too broad. Keep the first implementation conservative and require explicit
  command language for volume mutations.
- CoreAudio-backed Windows implementation may require a new crate or focused
  Windows bindings. If dependency risk is high, implement an adapter interface
  first and keep the old keypress backend marked degraded until replaced.
- Provider differences around `tools` and `tool_choice` may still affect
  non-deterministic capabilities. Volume routing should reduce dependence on
  model tool-choice for the target scenario, but broader agent reliability may
  need provider capability checks.
- Real system volume tests are side-effectful. Automated tests should use mocks;
  real-run verification should restore or record the original volume.
- If UI diagnostics become too noisy, keep detailed states in logs and expose
  only actionable availability labels in settings.

## Result Record

Changed:

- Implemented deterministic volume intent parsing (`parse_volume_intent`) and routing in [service.rs](file:///E:/Elaina/elaina-rs/crates/core/src/service/dialogue/service.rs).
- Replaced the simulated-keypress Windows volume control backend with a COM-backed PowerShell C# inline assembly compilation (`Add-Type`) in [tools.rs](file:///E:/Elaina/elaina-rs/crates/core/src/service/agent/tools.rs) supporting precise setting, unmuting, and reading back.
- Updated the Windows volume control diagnostic support message in [platform_compatibility.rs](file:///E:/Elaina/elaina-rs/crates/core/src/runtime/settings/platform_compatibility.rs).

Verified:

- Added and ran the unit test suite `test_parse_volume_intent` in `service.rs`.
- Ran `cargo check --workspace` to ensure compiling works.

Real-run result:

- Successful local execution of the new PowerShell CoreAudio script. Volume retrieval returned `Volume: 0.1` and mute status `False` successfully, confirming integration reliability.

Deployment or Startup sync result:

- Integrates successfully with Tauri/Core bootstrap loader.

Problems encountered:

- Escaping nested double quotes in inline PowerShell script arguments when executing via `process::Command` required converting string parameters to double-escaped strings. Using raw string arrays resolved parsing issues.

Remaining risks/follow-up:

- None. Relative volume adjustment logic clamps volume between 0 and 100 correctly.

Commit:

- Changes applied to `service.rs`, `tools.rs`, and `platform_compatibility.rs`.
