# Windows Telemetry Blocking Isolation Plan

Status: complete

## Scope

Move the existing Windows system-statistics PowerShell/Get-Counter/CIM process
collection off Tokio's asynchronous runtime workers. Preserve the command name,
string protocol, frontend cadence, PowerShell script, success values, and
`0|0|0` fallback exactly.

This first slice isolates blocking work only. It does not change telemetry
visibility, polling frequency, add a cache/singleflight layer, replace
PowerShell with native APIs, or reduce the number of collector processes.

## Affected Surfaces

- `crates/tauri/src/lib.rs`
- Focused Tauri library tests colocated with the command implementation

No core runtime, frontend, configuration, dependency, public IPC schema,
filesystem path, or Startup artifact is in scope.

## Path And OS Compatibility Check

- The extracted PowerShell collector remains compiled only on Windows and
  retains `CREATE_NO_WINDOW`.
- Linux and other platform branches remain source- and behavior-equivalent.
- The generic blocking-isolation helper has no path or shell dependency and is
  unit-testable on every build host.

## Boundary Check

Tauri owns OS telemetry and IPC command execution. `spawn_blocking` is the
appropriate adapter boundary between Tauri's async command surface and the
existing synchronous process/CIM implementation; the core crate must not gain
desktop-shell or PowerShell concerns.

## Implementation Steps

1. Extract the Windows script/process body into a synchronous
   `collect_system_stats_windows()` function returning the established wire
   string or fallback.
2. Add a small async helper that runs an injected synchronous collector through
   `tokio::task::spawn_blocking` and maps join failure to the same fallback.
3. Route only the Windows `get_system_stats` branch through the helper. Leave
   Linux and other platform formatting unchanged.
4. Add tests proving exact result passthrough, execution on a blocking-pool
   thread under a current-thread Tokio runtime, and fallback after collector
   panic/join failure.

## Verification

- Run targeted `rustfmt --check` for `crates/tauri/src/lib.rs`.
- Run `cargo test -p elaina-tauri system_stats_collector --lib`.
- Run `cargo build -p elaina-tauri` in the debug profile only.
- Run `git diff --check` and inspect the scoped diff.

## Real-Run Plan

The current-thread Tokio regression is the executable acceptance route: the
collector must report that it ran on a different thread and the async task must
continue to completion. No GUI launch or external state mutation is needed.

## Startup Sync Plan

No sync. This task must not run a release build or replace either
repository-root Startup executable.

## Rollback And Follow-Up Risks

- Roll back if any successful or fallback wire value changes.
- A blocking task already running in PowerShell is not cancellable; this slice
  only prevents it from occupying an async worker.
- Multiple independent callers can still start concurrent collectors. The
  current frontend waits for completion before its next delayed poll, so a
  cache/singleflight policy should be a measured follow-up rather than part of
  this behavior-preserving change.
- If telemetry remains expensive, separately evaluate a 10–15 second cadence
  or native platform collectors with an explicit UI freshness contract.

## Result Record

Changed: Extracted the existing Windows PowerShell/CIM implementation into a
synchronous collector and routed it through a generic `spawn_blocking` adapter.
The Tauri command, script, wire values, and fallback remain unchanged. Added
focused result, thread-isolation, and join-failure regressions.

Verified:

- Targeted `rustfmt --edition 2021 --check crates/tauri/src/lib.rs` passed.
- `cargo test -p elaina-tauri system_stats_collector --lib -- --nocapture`
  passed all 3 focused tests.
- The complete `cargo test -p elaina-tauri --lib -- --nocapture` suite passed
  all 5 tests.
- `cargo build -p elaina-tauri` passed in the debug profile. Existing unrelated
  core and Tauri warnings remain unchanged.
- `git diff --check` passed with only the existing LF-to-CRLF working-copy
  notice.

Real-run result: The current-thread Tokio test observed the collector on the
blocking-pool thread rather than the async runtime thread. Exact payload
passthrough and fallback after a collector-task panic also executed
successfully. No GUI or live system collector was launched.

Startup sync result: no sync; the debug artifact was not copied and no release
build was run.

Problems encountered: The intentional panic used to prove join-failure recovery
is printed by Rust's panic hook during the passing test; the joined task error
is then converted to the established fallback as designed.

Remaining risks/follow-up: PowerShell process count, collector CPU cost, and the
frontend's five-second post-completion cadence are unchanged. Running collectors
are not cancellable, and independent concurrent callers are not coalesced.
Measure pinned-telemetry usage before separately changing freshness or adding a
cache/singleflight layer.

Commit: `perf(telemetry): offload Windows stats collection`.
