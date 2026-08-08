# Activity Persistence Port Ownership Plan

Status: complete.

Date: 2026-08-08.

## Scope

Move the provider-neutral Activity persistence port and its record DTOs from
the concrete database module into the stable Core interface layer. Update the
engine, services, runtime, migration code, and SQLite adapter to consume the
canonical interface contract, remove the old infrastructure definitions, and
clear all five production `engine-direct-infra` debt entries without a legacy
re-export.

## Affected Surfaces

- `crates/core/src/interface/activity_store.rs`: own `ActivityStore` and its
  instance, branch, event, checkpoint, play-session, effect, audit, and
  transactional-update records.
- `crates/core/src/interface/mod.rs`: expose the new cross-layer port.
- `crates/core/src/infra/database/mod.rs`: remove the misplaced contract and
  retain concrete database adapters only.
- `crates/core/src/infra/database/sqlite_activity.rs`: implement the canonical
  interface port with the existing SQL and transactions.
- `crates/core/src/engine/activity/`: depend only on the interface port in
  production; integration-shaped tests may still instantiate SQLite.
- Activity/GOD/migration/runtime owners: import shared persistence DTOs from
  the canonical interface path.
- `Web/scripts/check-core-boundaries.mjs`: remove the five resolved production
  engine debt entries and update exact test-only SQLite identities.

## Path And OS Compatibility Check

- Database paths, migrations, table/column names, WAL behavior, record fields,
  SQL statements, and transaction boundaries remain unchanged.
- No command/event payload, object ID, capability ID, settings schema, or
  platform API changes.
- The port uses only owned strings and `crate::Result`, so it remains portable
  and independent of SQLite and OS-specific resources.

## Implementation Steps

1. Move the complete Activity persistence contract into a dedicated interface
   module without changing signatures or record fields.
2. Update every implementation and consumer to the interface path and delete
   the old infra definitions with no compatibility export.
3. Keep concrete SQLite construction confined to infra, runtime composition,
   and integration-shaped tests.
4. Remove the resolved production debt entries and retain exact test-only
   exceptions only where SQLite is deliberately used for integration tests.

## Verification

```text
cargo fmt --all -- --check
cargo test -p elaina-core activity:: -- --test-threads=1
cargo test -p elaina-core service::god -- --test-threads=1
cargo test -p elaina-core migration -- --test-threads=1
npm --prefix Web run check:core-boundaries
cargo check --workspace
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

## Real-Run Plan

- Run `start_elaina.bat --check` against the rebuilt Debug executable.
- SQLite-backed Activity tests are the functional persistence evidence: they
  cover lifecycle, replay, event chains, checkpoints, effects, audits, and
  transactional commits against the unchanged adapter.

## Startup Sync Plan

- Synchronize only `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` after successful Debug verification and
  compare SHA-256 hashes.
- Do not build or modify Release artifacts.

## Rollback And Follow-Up Risks

- A missed old import must fail compilation; exact repository search and the
  workspace check close that risk.
- Moving a field or method incorrectly could silently alter persistence
  behavior; the source contract must be copied exactly and SQLite integration
  tests must pass before acceptance.
- This removes all production engine-to-infra debt. The remaining boundary
  work is service ownership debt and should be split by capability rather than
  handled as a broad reshuffle.

## Results

Changed:

- Added the canonical `interface::activity_store` port containing the complete
  unchanged Activity record and transaction contract.
- Removed the misplaced records and trait from `infra::database` without a
  compatibility re-export.
- Updated the Activity engine, effects processor, Activity/GOD/migration
  services, runtime settings, runtime composition, tests, and SQLite adapter to
  use the interface-owned contract.
- Kept concrete `SqliteActivityRepository` construction confined to infra,
  runtime composition, and integration-shaped tests.
- Removed all five production `engine-direct-infra` debt entries. Production
  engine rules are now clean and total known production boundary debt fell
  from 22 to 17 occurrences.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core activity:: -- --test-threads=1`: 174 passed,
  including SQLite lifecycle, replay, event-chain, checkpoint, effect, audit,
  and transactional persistence coverage.
- `cargo test -p elaina-core service::god -- --test-threads=1`: 23 passed.
- `cargo test -p elaina-core migration -- --test-threads=1`: 10 passed.
- `npm --prefix Web run check:core-boundaries`: passed with zero production
  engine-to-infra violations, 17 known service debt occurrences, and no new or
  stale entries.
- `cargo check --workspace`: passed with zero warnings.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- Exact search found no old infra-owned Activity contract imports; the only
  engine/activity infra references left are two explicit SQLite test fixtures.
- `git diff --check` and `node scripts/check-planning-record.mjs`: passed.

Real-run result: `start_elaina.bat --check` passed with valid project, Debug
executable, social connector environment, and launcher paths. The 207 focused
tests provide executable persistence evidence against the unchanged SQLite
adapter; no foreground Activity UI was needed for this ownership-only move.

Startup sync result: synchronized the Debug executable only. Source and
`Startup/elaina-tauri-debug.exe` are both 43,734,528 bytes with SHA-256
`A644DCFC7496425560D0ECBFC70BBDD13088494A094EA3859CB7E007833E5EAA`.
No Release build or artifact was created or modified.

Problems encountered: splitting the SQLite and interface imports moved three
existing TRPG test-only engine references down by one line. The fail-closed
boundary gate correctly rejected the stale identities; only those exact line
numbers were synchronized, with no rule or debt allowance broadened.

Remaining risks/follow-up:

- Three integration-shaped engine tests still construct SQLite directly and
  remain exact test-only exceptions; production engine code is clean.
- The remaining 17 production boundary occurrences are all service ownership
  debt. Activity service-to-engine references should be addressed as a
  coherent service/engine API ownership slice, while agent/dialogue/TTS runtime
  dependencies should be handled separately.

Commit: `refactor(activity): introduce persistence port`.
