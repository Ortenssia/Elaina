# Low-Memory Lumos Lifecycle Plan

Status: Complete — implementation and verification pass 1, 2026-08-15.

## Scope

Reduce the memory retained by an idle Elaina session without removing Lumos
time progression or autonomous LifeIntent generation. This pass establishes an
explicit low-memory sleep path inside the existing Tauri process, makes local
TTS genuinely on-demand, unloads idle managed voice workers, and trims the
always-open PostgreSQL client pool.

This pass does not install an OS-login autostart entry, register a Windows Task
Scheduler job, or introduce a second background executable. A future standalone
Lumos seed process remains optional only after the in-process sleep contract is
measured and proven insufficient.

## Affected Surfaces

- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/service/speech/tts_service_manager.rs`
- `crates/core/src/infra/loader/bootstrap.rs`
- `crates/core/src/infra/loader/config.rs`
- `crates/core/src/infra/database/postgres.rs`
- `crates/core/src/runtime/scheduler_bridge.rs`
- `crates/tauri/src/lib.rs`
- `crates/tauri/src/window_manager.rs`
- `Config/setting.yaml`
- `Startup/启动Rust版本.bat`
- this planning record

## Path And OS Compatibility Check

- No production path may contain a drive letter, user name, or workspace-only
  separator. Existing project-root and Tauri application URL helpers remain the
  only path sources.
- TTS process start/stop continues through `ExternalProcessSupervisor`, whose
  process termination already has explicit Windows and non-Windows branches.
- Low-memory sleep uses portable Tauri window/tray APIs. Systems without a tray
  continue to report degraded tray support and retain normal window behavior.
- No Windows shell Startup folder or OS task is created or modified.

## Implementation Steps

1. Change voice prewarming from the default route to an explicit opt-in and
   update the checked-in runtime setting accordingly.
2. Ensure the selected managed TTS provider is started and reaches port-ready
   state before the first synthesis request.
3. Track active TTS synthesis leases and stop managed voice workers after a
   bounded idle interval, never while synthesis is active.
4. Reduce the production PostgreSQL pool from eight always-open clients to two;
   retain the existing bounded wait and test pool behavior.
5. Add an explicit tray low-memory sleep action that destroys the main WebView,
   stops managed TTS workers, and keeps the Rust runtime, scheduler, persisted
   LifeState, and LifeIntent generation alive.
6. Recreate the main WebView on wake, surface queued autonomous intent through
   the tray while sleeping, and resume at most one highest-priority queued
   LifeIntent after the UI has reattached.
7. Expose the same low-memory state as an explicit Debug launcher option; do
   not change the existing normal-launch default or install OS autostart.
8. Add focused regression coverage for lazy voice lifecycle decisions and
   queued-intent wake selection.

## Verification

- `cargo fmt --all -- --check`
- focused TTS lifecycle and LifeIntent wake tests
- `cargo test -p elaina-core -- --test-threads=4`
- `cargo check --workspace`
- `cargo build -p elaina-tauri`
- `git diff --check`
- compare background process working set/private bytes before sleep, during
  low-memory sleep, and after wake where a stable exact-artifact harness permits
  it

## Real-Run Plan

Build the Debug Tauri artifact, launch it hidden from the repository root, and
verify that bootstrap remains healthy with TTS prewarming disabled. Exercise the
sleep/wake lifecycle through an app-native or process/window-state harness if a
background-silent route is available. At minimum, verify that the exact Startup
artifact stays alive, does not launch either managed Python TTS service during
idle bootstrap, and shuts down cleanly.

Foreground visual quality, audible voice quality, tray ergonomics, and the
perceived timing of a resumed proactive line remain user-acceptance items unless
the user separately requests interactive acceptance.

## Startup Sync Plan

After all Rust gates and the Debug Tauri build pass, copy
`target/debug/elaina-tauri.exe` to the repository-root
`Startup/elaina-tauri-debug.exe`, verify hash equality, and run the exact synced
artifact through the background-silent lifecycle smoke. Do not build or replace
Release artifacts without an explicit release request.

## Rollback And Follow-Up Risks

- Lazy TTS trades idle memory for first-utterance cold-start latency. The UI must
  remain responsive while the provider becomes ready.
- Two PostgreSQL clients may expose previously hidden long-held connection
  behavior under concurrent agent and memory workloads; bounded pool timeout
  diagnostics and the full core suite must remain green.
- Destroying and recreating the main WebView can expose frontend subscription or
  initialization races. Wake resumes only one queued intent and waits for UI
  attachment rather than replaying every missed impulse.
- A fully closed Tauri process still cannot emit notifications. If measured
  resident memory remains unacceptable, a later plan may extract a small
  no-WebView Lumos seed or an OS one-shot wake adapter with explicit user
  installation consent.

## Result Record

Implemented the in-process low-memory lifecycle without removing Lumos time or
autonomy:

- Low-memory boot removes configured windows before Tauri creates a WebView,
  then initializes the tray, PostgreSQL-backed runtime, scheduler, LifeState,
  and LifeIntent engine normally.
- The tray can destroy all managed WebViews and stop managed external voice
  services while retaining the Rust runtime. A later click recreates the main
  WebView from runtime configuration.
- While sleeping, Lumos continues its 60-second clock and the tray tooltip
  advertises pending or queued LifeIntent state. Wake resumes at most one
  non-expired, highest-priority queued autonomous plan after a short frontend
  attachment window.
- Local TTS prewarming is now opt-in. The selected managed provider starts on
  the first synthesis request, holds an active-usage lease during synthesis,
  and unloads after ten quiet minutes without racing an in-flight utterance.
- The production PostgreSQL client pool now retains two clients instead of
  eight.
- The repository launcher exposes an explicit low-memory option. Normal Debug
  and Release launcher defaults were not changed, and no OS-login autostart or
  scheduled task was installed.

Verification completed:

- `cargo fmt --all -- --check` passed.
- Focused TTS idle-unload and queued-LifeIntent wake tests passed.
- Full `elaina-core` suite passed with the repository-local PostgreSQL
  environment: 966 passed, 8 ignored, 0 failed; the single doc test remained
  ignored.
- `cargo test -p elaina-tauri -- --test-threads=1` passed: 6 passed, 0 failed.
- `cargo check --workspace`, `cargo build -p elaina-tauri`, and
  `git diff --check` passed.

Exact-artifact low-memory smoke result:

- `Startup/elaina-tauri-debug.exe --dev-mode --low-memory-sleep` reached Tauri
  setup, PostgreSQL authority, bootstrap completion, and the explicit
  low-memory state.
- After the first minute, `life_state.json` advanced to tick 1404 and the
  scheduler completed a memory-consolidation action. Lumos also produced a
  current-state-derived rest intent, proving that sleeping retained active
  evaluation rather than merely keeping an idle process handle open.
- The process measured 31.9 MiB working set and 7.2 MiB private bytes. A
  five-second settled sample accumulated no measurable CPU time between ticks.
- No Python voice worker was running, neither managed TTS port (5000 or 9880)
  was listening, and the machine-wide WebView2 process count was unchanged at
  18 before process teardown and immediately after it.
- The smoke process was stopped after measurement.

Startup sync is complete. The Debug build and
`Startup/elaina-tauri-debug.exe` are both 43,225,600 bytes and share SHA-256
`03E413B72DB4FA3D4E31EB373A1020E03526650AE46586AE100DB3E42C3F8498`.
No Release artifact was built or replaced.

Problems encountered and resolved:

- The first focused database test invocation lacked the repository-local
  `ELAINA_DATABASE_URL` in the Cargo process. Re-running with the local
  environment loaded passed without exposing credentials.
- The first hidden smoke attempted to hide a configured WebView only after
  startup. In a background-silent session, Tauri therefore waited before
  `setup`, producing a small but inactive process. Low-memory boot now clears
  configured windows from the Tauri context before `build`, and the repeated
  smoke proved bootstrap and tick progression.

Remaining acceptance and follow-up risks:

- First speech after a quiet period now includes provider cold-start latency.
- The exact tray-click visual wake, frontend subscription timing, audible
  output, and perceived proactive-line timing remain interactive user
  acceptance items; deterministic selection and window reconstruction are
  covered by tests and compilation.
- A fully exited Tauri process still cannot notify or act. An optional
  no-WebView Lumos seed remains a future design only if the measured resident
  footprint is still too high.
- Resident-memory measurements are machine- and build-profile-specific. This
  pass measured the synced Debug artifact, not an optimized Release build.

No commit was created because the workspace already contains extensive,
overlapping user-owned migration work. Those changes were preserved without
staging or rewriting them.

## 2026-08-16 Self Memory Release Extension

### Goal And Product Boundary

Add an explicit, user-triggered memory-release action to the System Core
settings surface. The action is intentionally scoped to Elaina itself: it may
discard rebuildable in-process caches, unload idle managed voice services, and
ask Windows to trim the current Tauri process working set. It must never scan,
terminate, suspend, or trim unrelated applications, and it must not delete
durable memories, dialogue history, relationship state, user facts, or world
knowledge.

The result must report what was actually attempted and measured rather than
claiming that allocator reservations or system-wide RAM were permanently
freed. The UI will show the current-process working-set measurement before and
after, cache/service actions, and limitations. Voice synthesis stays lazy and
will restart the provider on the next request.

### Governed Files

- `crates/core/src/service/memory/semantic_retriever.rs`: expose bounded
  embedding-cache release and focused tests.
- `crates/core/src/service/memory/mod.rs`: provide a typed transient-cache
  release result without touching persistent stores.
- `crates/core/src/service/speech/tts.rs`: stop managed voice services only
  when the active-synthesis usage gate can be acquired immediately.
- `crates/tauri/src/memory_release.rs`: isolate current-process measurement and
  platform-specific working-set trim behind explicit `cfg` boundaries.
- `crates/tauri/src/lib.rs` and `crates/tauri/Cargo.toml`: orchestrate and
  register the command plus the minimal Windows API dependency.
- `Web/src/System/commandBus.ts` and
  `Web/src/UI/Settings/SettingsTabSystemCore.tsx`: expose the typed command,
  action state, measured result, and safety explanation.
- This planning record: capture verification, Startup synchronization, and
  remaining risks after implementation.

### Platform Contract

- Windows: clear transient resources and use the Win32 process-status API on
  `GetCurrentProcess()` only. Report working-set bytes before and after the
  request.
- Linux and macOS: clear the same portable caches/services, but do not invent
  a cross-process cleaner or unsafe allocator hook. Report the unavailable
  working-set trim as a degraded platform capability.
- All platforms: if speech is active, skip voice-provider shutdown rather than
  interrupting the utterance. A later manual action may retry.

### Implementation And Verification Plan

1. Add independently testable cache-clear and idle-service-release methods,
   preserving durable-memory and active-speech invariants.
2. Add a Tauri command that captures the process snapshot, releases portable
   resources, requests the self-only platform trim, captures the second
   snapshot, and returns a structured report even when an optional action is
   unsupported.
3. Add a compact System Core panel with a busy guard, before/after values,
   action details, and an explicit statement that long-term memory is
   untouched.
4. Run formatter checks, focused unit tests, the full core/Tauri test suites,
   frontend build, workspace check, and Debug Tauri build. Run the exact synced
   Debug artifact hidden to verify bootstrap/lifecycle behavior and exercise
   the process adapter through tests.
5. Copy the verified Debug executable to
   `Startup/elaina-tauri-debug.exe`, compare SHA-256 hashes, and record results
   here. Do not build or replace Release unless required by a failure.

### Known Limits Before Implementation

- A working-set trim can evict resident pages, but it does not prove that heap
  allocations or committed virtual memory were returned. Pages may fault back
  on subsequent use.
- The Win32 request covers the current Rust/Tauri process, not unrelated
  WebView2 child processes. Fully destroying WebViews remains the stronger
  low-memory-sleep operation.
- Releasing caches trades memory for later recomputation, and unloading the
  idle voice provider trades memory for next-speech cold-start latency.

### 2026-08-16 Self Memory Release Result

Implemented the self-scoped memory-release action and exposed it in System
Core settings:

- `MemoryService` can now replace the bounded embedding map/queue and cached
  world-book snapshot with fresh empty allocations. The persistent repository
  is never mutated by this operation.
- `TtsService` attempts an immediate exclusive usage lease before stopping
  process-supervised voice providers. Active synthesis therefore causes a
  protected skip, while an idle provider remains enabled for lazy restart.
- The Tauri command measures current-process working set/private bytes, runs
  the portable releases, and on Windows calls `EmptyWorkingSet` with
  `GetCurrentProcess()` only. It returns a structured before/after report,
  action details, degraded state on partial failure, and explicit limitations.
- The frontend action has a busy guard and reports before/after resident
  memory, reconstructible cache counts, voice-service disposition, and safety
  limits. It states that durable memory, dialogue, relationship state, user
  facts, world knowledge, and unrelated applications are untouched.

Verification completed:

- `cargo fmt --all -- --check` and the governed-file `git diff --check`
  passed.
- The full `elaina-core` suite passed with the repository-local PostgreSQL
  environment: 982 passed, 11 ignored, 0 failed; the single doc test remained
  ignored. The subsequently added focused persistence guard also passed and
  proved that snapshot release preserves its durable lore row.
- `cargo test -p elaina-tauri -- --test-threads=1` passed: 8 passed, 0 failed.
  This includes a Windows test that measures and trims only the current test
  process through the production adapter.
- `npm run build` passed TypeScript compilation, all frontend boundary gates,
  and the production Vite build. Existing chunk-size and mixed static/dynamic
  import notices remain warnings only.
- `cargo check --workspace` and `cargo build -p elaina-tauri` passed.

Exact-artifact and Startup result:

- The verified Debug executable was copied to
  `Startup/elaina-tauri-debug.exe`; source and target are both 43,783,168 bytes
  and share SHA-256
  `C9FABB9347AD28ECFB1E3C9C1BAE9579C39F58A6E13D70D4183E4DFAE3AE3BF9`.
- The synced executable ran hidden for 20 seconds with
  `--dev-mode --low-memory-sleep` without exiting. The sample measured 41.3
  MiB working set, 8.1 MiB private bytes, and 24 threads. The created smoke
  process was then stopped.
- No Release artifact was built or replaced.

Problem encountered and resolved:

- The first durable-lore safety test used insertion metadata that intentionally
  did not place the row in the normal in-context keyword result, so its
  activation assertion failed. The fixture was corrected to the canonical
  in-context keyword form used by production retrieval; the repeated test
  passed while still verifying the database row after cache release.

Remaining limits:

- Windows working-set trimming affects resident pages rather than proving
  permanent allocator or commit release. Subsequent activity may page data
  back in.
- WebView2 child processes are not trimmed. Low-memory sleep, which destroys
  managed WebViews, remains the stronger background footprint control.
- The exact button click and visual presentation remain an interactive user
  acceptance item; its TypeScript wiring, backend command registration,
  adapter behavior, and safety invariants are covered by build/tests.

No commit was created because the workspace still contains extensive,
overlapping user-owned migration work. It was preserved without staging or
rewriting unrelated changes.
