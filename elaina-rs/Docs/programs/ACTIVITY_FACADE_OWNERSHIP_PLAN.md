# Activity Facade Ownership Plan

Status: complete.

Date: 2026-08-08.

## Scope

Move the `ActivityService` lifecycle facade from `service/activity` into the
Activity engine, where its create/load operations and returned `ActivityEngine`
belong. Keep cartridge implementations and action parsing in service, update
all callers and integration tests to the canonical engine path, and remove the
final production service/activity-to-engine debt entry without a compatibility
alias.

## Affected Surfaces

- `crates/core/src/engine/activity/service.rs`: own the Activity lifecycle
  facade that constructs, loads, and inspects `ActivityEngine` instances.
- `crates/core/src/engine/activity/mod.rs`: expose the facade canonically.
- `crates/core/src/service/activity/mod.rs`: retain only cartridge/application
  abilities and cross-layer integration tests.
- Runtime Activity settings, TRPG tests, and engine consistency tests: use the
  canonical engine-owned facade.
- `Web/scripts/check-core-boundaries.mjs`: remove the resolved production debt
  and synchronize exact test-only identities.

## Path And OS Compatibility Check

- No database path, persistence contract, lifecycle transition, cartridge ID,
  command/event payload, settings schema, or platform behavior changes.
- Public Rust owner paths change intentionally with no legacy re-export; all
  in-repository callers are migrated in the same update.

## Implementation Steps

1. Move the unchanged facade implementation into `engine/activity/service.rs`.
2. Update runtime and test callers to `engine::activity::ActivityService`.
3. Leave service-owned cartridges/parser in place and keep existing SQLite
   integration tests there as explicit test-only cross-layer coverage.
4. Remove the final production service/activity debt entry with no compatibility
   alias.

## Verification

```text
cargo fmt --all -- --check
cargo test -p elaina-core service::activity -- --test-threads=1
cargo test -p elaina-core engine::activity -- --test-threads=1
npm --prefix Web run check:core-boundaries
cargo check --workspace
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

## Real-Run Plan

- Run `start_elaina.bat --check` against the rebuilt Debug executable.
- Existing SQLite-backed create/load/lifecycle/replay tests are the functional
  evidence because the facade method bodies remain unchanged.

## Startup Sync Plan

- Synchronize only `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` after successful Debug verification and
  compare SHA-256 hashes.
- Do not build or modify Release artifacts.

## Rollback And Follow-Up Risks

- Any missed old facade path must fail compilation; exact symbol search and the
  workspace check close that risk.
- Integration tests remain physically under service/activity to test cartridges
  with the engine facade; those are test-only dependencies, not production
  ownership exceptions.
- Remaining service debt after this move belongs to agent, dialogue, and TTS
  runtime coupling and must be split by subsystem.

## Results

Changed:

- Added the engine-owned `activity::service::ActivityService` lifecycle facade
  and exported it through the canonical engine module.
- Removed the facade implementation and all production engine imports from
  `service/activity`; that module now owns only cartridges and action parsing.
- Updated runtime settings, engine consistency tests, service Activity tests,
  and TRPG tests to the canonical engine facade with no legacy re-export.
- Removed the final production service/activity-to-engine debt entry. Total
  known production boundary debt fell from 15 to 14 occurrences.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core service::activity -- --test-threads=1`: 40
  passed.
- `cargo test -p elaina-core engine::activity -- --test-threads=1`: 40
  passed, including lifecycle, replay, effects, projections, randomness, and
  window behavior.
- `npm --prefix Web run check:core-boundaries`: passed with 14 known service
  debt occurrences and no new or stale entries.
- `cargo check --workspace`: passed with zero warnings.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- Exact search found no remaining `service::activity::ActivityService` path.
- `git diff --check` and `node scripts/check-planning-record.mjs`: passed.

Real-run result: `start_elaina.bat --check` passed with valid project, Debug
executable, social connector environment, and launcher paths. The 80 focused
tests executed the unchanged facade behavior against SQLite-backed fixtures;
no foreground Activity UI was needed.

Startup sync result: synchronized the Debug executable only. Source and
`Startup/elaina-tauri-debug.exe` are both 43,734,528 bytes with SHA-256
`D868BFCD091E34675E9CD48877BC49D2D1DD4272721B309FC551222533BDF7CB`.
No Release build or artifact was created or modified.

Problems encountered: none. The exact test-only boundary identities were
updated for the moved imports; no production debt allowance was added.

Remaining risks/follow-up: the remaining 14 production service debts are split
across agent/runtime coupling (8), dialogue/runtime-or-engine coupling (3), and
TTS wardrobe runtime-state coupling (3). Each subsystem needs its own neutral
port or value type rather than another broad move.

Commit: `refactor(activity): move lifecycle facade into engine`.
