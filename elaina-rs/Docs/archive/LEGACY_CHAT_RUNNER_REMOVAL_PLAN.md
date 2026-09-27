# Legacy Chat Runner Removal Plan

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.

Status: complete

## Objective

Remove the dormant `legacy_chat_runner` feature and its duplicated three-pass
tool loop now that the unified V7 `AgentRuntime` is the only supported dialogue
execution path. Reduce maintenance surface without changing the active runtime,
tool governance, budgets, required-first-tool behavior, or final streaming.

## Evidence and diagnosis

- Production builds already compile the V7 path because `legacy_chat_runner` is
  opt-in and is absent from every launcher, build guide, and active config.
- The feature is referenced only by `crates/core/Cargo.toml`, one conditional in
  `DialogueService`, the duplicate implementation in `chat_runner.rs`, and
  historical planning records.
- `run_bounded_planning` duplicates route lookup, provider calls, tool policy,
  dispatch accounting, and message mutation that `AgentRuntime::run` owns.
- Repository-wide symbol search found no production caller for the legacy public
  wrapper functions outside the feature-gated branch.
- Keeping two implementations makes correctness and latency changes require two
  test matrices even though users run only one path.

## Scope

1. Remove the `legacy_chat_runner` Cargo feature.
2. Remove the feature-gated branch and call `run_agent_loop` unconditionally.
3. Delete the legacy public wrappers, `run_bounded_planning`, its fixed
   `MAX_ITERATIONS`, and legacy-only tests.
4. Keep shared tool-policy helpers and all V7 tests.
5. Update comments and the V7 planning record so the supported path is explicit.

## Affected surfaces

- `crates/core/Cargo.toml`
- `crates/core/src/service/dialogue/chat_runner.rs`
- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/agent/runtime.rs`
- `Docs/programs/V7_AGENT_RUNTIME_PLAN.md`
- this planning record

## Compatibility and safety

- The default product behavior is unchanged: it already uses V7 AgentRuntime.
- Tool schemas, profile admission, runtime authorization, per-turn budgets,
  required-first-tool degradation, single-use tools, and final reply streaming
  remain on the existing V7 path.
- Builds that explicitly request `--features legacy_chat_runner` will now fail.
  This is intentional and authorized; no launcher or active repository command
  uses it.
- Historical completed plans remain historical evidence and are not rewritten.
- No release build is authorized.

## Verification plan

- Repository search proving no compiled reference or feature remains.
- Focused `chat_runner` and AgentRuntime tests.
- Full core library tests.
- Debug-only Tauri build and Startup debug executable synchronization.
- Windows launcher `--check`, targeted rustfmt, and `git diff --check`.
- Clean the regenerated `target` cache after Startup sync.

## Real-run plan

No paid model call is required because the compiled default path is unchanged.
The existing AgentRuntime mock-provider tests and full core suite verify the
active behavior deterministically.

## Startup sync plan

Sync only `Startup/elaina-tauri-debug.exe` after the debug build. Do not build or
modify a release executable.

## Results

- Repository source/Cargo search returns no compiled `legacy_chat_runner`,
  `run_bounded_planning`, or legacy wrapper reference.
- `cargo test -p elaina-core service::dialogue::chat_runner::tests --lib --
  --test-threads=1`: passed, 15 passed / 0 failed.
- `cargo test -p elaina-core --lib -- --test-threads=1`: passed, 959 passed /
  7 ignored / 0 failed. The one removed test was legacy-only; active V7 coverage
  remains green.
- `cargo build -p elaina-tauri`: passed in the debug profile. No release command
  was run.
- Synchronized `Startup/elaina-tauri-debug.exe`: SHA-256
  `0C4867FD4613A65DF6F6D62862F6ADC3AAFE28268E652FF73EB5941E8BF9B398`,
  42,231,296 bytes.
- `cmd /d /c call E:\Elaina\elaina-rs\start_elaina.bat --check`: passed.
- `Startup/elaina-tauri-release.exe` was absent before and after verification.
- `cargo clean` removed 4,045 debug-build files / 3.6 GiB; `target` is absent
  and the synchronized Startup debug hash remains intact.

## Changed

- Removed the Cargo feature, three legacy public wrappers, the duplicated
  `run_bounded_planning` implementation, fixed three-iteration constant, and
  legacy-only bypass test.
- Made `DialogueService` call `run_agent_loop` unconditionally.
- Updated budget/runtime comments to name the configurable AgentRuntime ceiling
  rather than the removed fallback.
- Added a dated retirement note to the V7 plan while preserving its historical
  migration record.
- Net governed code/document diff removes substantially more implementation than
  it adds; the duplicate runtime branch is no longer a maintenance surface.

## Problems encountered

- The first combined patch included a runtime module comment whose exact second
  line differed from the inspected context, so `apply_patch` rejected the whole
  patch without modifying files. Split the patch into exact, reviewable units
  and reapply before formatting or testing.

## Remaining risks

- An external, untracked build command that explicitly names the removed feature
  must be updated to use the now-unconditional V7 path.
- This structural cleanup does not itself remove the extra planner request; it
  removes the duplicate implementation that would otherwise double the work of
  the provider-gated streaming-tool optimization.

## Commit

`refactor(agent): remove legacy chat runner`
