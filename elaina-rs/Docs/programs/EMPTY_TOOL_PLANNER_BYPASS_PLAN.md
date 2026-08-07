# Empty-Tool Planner Bypass Plan

Status: complete

## Scope

Avoid a redundant non-streaming LLM planning request when dialogue governance
has produced no callable tool schemas and the turn does not require a specific
first tool. The caller must continue through the existing final streaming
request and memory-consolidation path unchanged.

This optimization is deliberately structural rather than intent-based. It must
not classify greetings or ordinary language, alter tool governance, skip a
required-first-tool degradation outcome, fuse provider requests, change the
streaming protocol, or modify background memory behavior.

## Affected Surfaces

- `crates/core/src/service/dialogue/chat_runner.rs`
- Focused tests colocated with the dialogue chat runner

No provider configuration, public protocol, persisted data, frontend, prompt,
capability, or Startup artifact is in scope.

## Path And OS Compatibility Check

- The change performs no filesystem or platform-specific operation.
- Tests use in-memory configuration and an empty provider map, so they are
  deterministic on Windows, Linux, and macOS and make no external request.

## Boundary Check

The decision belongs at the dialogue planning boundary because both the default
`AgentRuntime` adapter and the legacy bounded planner receive the already
governed tool schemas there. Keeping the predicate in `chat_runner.rs` avoids
duplicating policy in the provider client or weakening capability governance.

## Implementation Steps

1. Add a pure predicate that permits bypass only when tools are missing or
   empty and `required_first_tool` is absent.
2. Return an empty `ToolPlanningResult` before provider lookup in both the
   default agent-loop adapter and the legacy bounded planner.
3. Leave non-empty tools, required-first-tool turns, zero-budget handling,
   message construction, final streaming, required-tool outcome resolution,
   and consolidation unchanged.
4. Add table-driven predicate coverage plus an async regression that succeeds
   with no configured provider only on the safe empty-tool path, proving that
   no planning provider lookup/request occurs.

## Verification

- Run targeted `rustfmt --check` for `chat_runner.rs`.
- Run focused empty-tool planner tests.
- Run the existing dialogue chat-runner and agent-runtime focused tests.
- Run `cargo build -p elaina-core` in the debug profile only.
- Run `git diff --check` and inspect the scoped diff.

## Real-Run Plan

The deterministic no-provider regression is the executable acceptance route:
successful completion proves the planner returned before provider lookup. No
live provider request is needed or authorized for this optimization.

## Startup Sync Plan

No sync. Only a core debug build is allowed; this change must not run a release
build or replace either repository-root Startup executable.

## Rollback And Follow-Up Risks

- Roll back if the bypass can trigger with any callable schema or required
  first tool.
- The default direct profile normally exposes tools, so this safe first step
  benefits governance-disabled, empty-profile, and fully narrowed turns but
  does not remove the ordinary direct-profile planning request.
- Reducing the common tool-enabled path requires a separately planned,
  provider-gated tool-capable streaming loop and a correct stateful SSE decoder.

## Result Record

Changed: Added one strict empty-tool predicate and used it before provider
lookup in both the default `AgentRuntime` adapter and the legacy bounded
planner. Empty-tool/no-required turns now return the existing empty
`ToolPlanningResult`; all other turns retain the previous path. Added predicate,
provider-bypass, message-preservation, and fail-closed negative regressions.

Verified:

- Targeted `rustfmt --edition 2021 --check` passed for `chat_runner.rs`.
- Default `cargo test -p elaina-core chat_runner::tests --lib -- --nocapture`
  passed 15 tests.
- The same suite with `--features legacy_chat_runner` passed 15 tests.
- `cargo test -p elaina-core service::agent::runtime --lib -- --nocapture`
  passed 16 tests.
- `cargo build -p elaina-core` passed in the debug profile. Existing unrelated
  activity/god warnings remain unchanged.
- `git diff --check` passed with only the existing LF-to-CRLF working-copy
  notice.

Real-run result: Both default and legacy executable regressions returned a
precise empty result with an empty provider map and unchanged messages. This
proves the safe path stops before provider lookup and tool dispatch without an
external request.

Startup sync result: no sync; no Tauri or release build was run.

Problems encountered: No implementation defect was found. The intentional
behavior difference is that a missing/failing planning provider can no longer
abort an empty-tool turn before the final streaming path gets its own chance to
use normal routing/fallback behavior.

Remaining risks/follow-up: The common default direct profile normally has
governed tools, so this strict bypass does not reduce that path's planner call.
A provider-gated fused streaming tool loop remains a separate, higher-risk
follow-up requiring a stateful SSE decoder and capability negotiation.

Commit: `perf(dialogue): skip planner when no tools are available`.
