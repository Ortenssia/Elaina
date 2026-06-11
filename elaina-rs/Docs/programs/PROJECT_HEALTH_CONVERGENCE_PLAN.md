# Project Health Convergence Plan

## Purpose

Restore a trustworthy development and release baseline after the June 2026
feature batch by repairing stale structural indexing, test isolation, formatting
drift, and remaining workspace-path migration issues.

## Scope

- Refresh the `elaina-rs` CodeGraph index and verify that it covers the current
  Rust and frontend source tree.
- Make the scheduler soak test deterministic and isolated from persistent
  project data.
- Remove obsolete `F:/Elaina` production defaults and the hard-coded
  `E:/Elaina/**/*` Tauri asset scope.
- Remove obsolete root Python package paths that reference the deleted
  `elaina-py/Core` tree.
- Bring Rust sources back under `cargo fmt --check`.
- Resolve directly related compiler warnings where the fix is local and does
  not change behavior.
- Run the complete frontend, Rust, release-gate, and real desktop verification
  paths.
- Rebuild debug and release executables and synchronize the verified artifacts
  to `Startup`.

## Out Of Scope

- Implementing the untracked browsing/search/weather plan.
- Implementing the untracked intimacy/mood settings relocation plan.
- Changing the existing uncommitted settings navigation work.
- Broad feature redesign or unrelated refactoring.

## Affected Surfaces

- `.codegraph/`
- `pyproject.toml`
- `elaina-rs/crates/core/src/ops/soak_tests.rs`
- Coding-agent workspace-default configuration and UI placeholders
- `elaina-rs/crates/tauri/tauri.conf.json`
- Rust files changed mechanically by `cargo fmt`
- Build and Startup deployment artifacts

## Path And OS Compatibility Check

- Production defaults must derive from project-root discovery, persisted user
  configuration, or a platform-aware current-directory fallback.
- Test fixtures may use synthetic paths, but should not imply that an obsolete
  drive is the product default.
- Tauri filesystem access must avoid a machine-specific absolute workspace
  scope.
- Windows is the real-run and Startup deployment platform for this update.
- Existing Linux compatibility gates must continue to pass.

## Implementation Steps

1. Refresh CodeGraph from `E:\Elaina\elaina-rs` and compare indexed source
   counts with the filesystem.
2. Trace scheduler bootstrap and task persistence, then isolate the scheduler
   soak test from shared project state.
3. Replace obsolete workspace defaults and deleted Python package paths with
   portable configuration.
4. Run `cargo fmt` and review the resulting mechanical change set.
5. Resolve local compiler warnings exposed by the verification run.
6. Run frontend build/gates, Rust checks, formatting, tests, and diff checks.
7. Build debug and release Tauri executables, run the release artifact through
   a real desktop smoke, and synchronize both verified executables to Startup.

## Verification

```text
codegraph status E:\Elaina\elaina-rs
npm run build
cargo fmt --check
cargo check --workspace
cargo test -p elaina-core
cargo test --workspace
git diff --check
```

## Real-Run Plan

Launch the freshly built Windows release executable, verify that the process
remains alive through startup, and interact with the desktop UI through
Computer Use. Confirm that the settings surface opens and the current
navigation editor renders without an immediate runtime failure.

## Startup Sync Plan

After both builds and real-run verification succeed, copy the release and debug
executables to the platform-resolved `Startup` directory and compare their
sizes and timestamps with the source build artifacts.

## Rollback And Follow-Up Risks

- `cargo fmt` may touch a large number of historical Rust files. Keep those
  changes mechanical and inspect for non-formatting modifications.
- Scheduler tests may still expose production behavior rather than fixture
  leakage; if so, stop and document the behavior before weakening assertions.
- Narrowing Tauri filesystem scope can break legitimate asset access if the
  portable scope is incomplete. Verify character, voice, and project-root
  assets during startup.
- Existing uncommitted settings changes and unrelated untracked plans must be
  preserved exactly.

## Result Record

Changed:

- Rebuilt the CodeGraph database from the current source tree. The CLI now
  reports 361 indexed files, 5,667 nodes, and 13,736 edges.
- Added an explicit-root `AppRuntime::new_with_root` constructor and used it
  from bootstrap and the scheduler soak fixture.
- Isolated `soak_scheduler_tick_cycle` from the live project database,
  scheduler state, tasks, and action plans.
- Removed the deleted `elaina-py/Core` package paths from root Python tooling.
- Replaced Windows coding-agent `F:/Elaina` defaults with the runtime-reported
  project root or `"."`, while retaining the explicit Linux `~/Elaina`
  fallback.
- Replaced machine-specific Tauri asset scopes with a runtime project-root
  registration and portable home/document/picture scopes.
- Updated the Linux compatibility gate to enforce the portable fallback.
- Removed unused coding-tool discovery helpers.
- Applied `cargo fmt` across the Rust workspace.

Verified:

- `npm run build`: passed, including protocol, window shell, speech lifecycle,
  release, Linux compatibility, and core-boundary gates.
- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core`: 389 passed, 7 ignored, 0 failed.
- `cargo test --workspace`: core results remained green and 2 Tauri tests
  passed.
- `git diff --check`: passed.
- `cargo build` and `cargo build --release`: passed.
- CodeGraph CLI status: 361 files, 5,667 nodes, 13,736 edges.

Real-run result:

- Launched `target/release/elaina-tauri.exe` outside the command sandbox on
  Windows.
- The process remained alive and responsive beyond 60 seconds.
- Runtime logs confirmed `Bootstrap complete`, the dialogue and multimodal
  actors started, desktop-overlay properties were applied, and Style-Bert
  synthesis requests were issued.
- Mouse/keyboard settings-panel verification was not completed because the
  Computer Use plugin failed to initialize due to an `@oai/sky` package export
  mismatch. The process/log smoke is therefore recorded as degraded
  verification rather than full desktop UI acceptance.

Startup sync result:

- Copied the verified release artifact to `Startup/elaina-tauri.exe`.
- Copied the verified debug artifact to
  `Startup/elaina-tauri-debug.exe`.
- SHA-256 matched between each source build artifact and its Startup copy:
  release `8EE92029C73025ACF40CD93D6C6EF9C9B70D26FE7759333FA3892D6C889C129B`;
  debug `8F1C9FBD15F00877ABA5B210C73CF3FC4130D3486C6ADACBC837F3F67D6BDA62`.

Problems encountered:

- The existing CodeGraph MCP process retained its pre-refresh snapshot even
  after the database was rebuilt. The CLI reads the refreshed database; a new
  MCP process/session is required to load it.
- CodeGraph still uses the slower WASM SQLite backend because
  `better-sqlite3` is unavailable.
- Windows incremental compilation cannot create hard links on the current
  target filesystem and falls back to copying.
- The frontend build still reports an approximately 722 KB main JavaScript
  chunk and mixed static/dynamic imports.

Remaining risks/follow-up:

- Full settings UI interaction remains unverified until Computer Use is
  repaired.
- Existing unrelated user work remains outside this change: the settings
  navigation edits, browsing/search/weather plan, intimacy/mood relocation
  plan, and root `transcribe_refs.py`.

Commit: `chore: restore project health baseline`.
