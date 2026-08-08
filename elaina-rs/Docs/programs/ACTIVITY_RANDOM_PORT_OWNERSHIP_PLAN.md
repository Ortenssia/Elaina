# Activity Random Port Ownership Plan

Status: complete.

Date: 2026-08-08.

## Scope

Move the provider-neutral `RandomProvider` trait from the Activity engine
implementation module into the pure Activity domain. Keep CSPRNG, replay,
and seeded implementations in the engine, update cartridges and runtime wiring
to consume the canonical port, and remove the two resolved service-to-engine
boundary entries without a compatibility re-export.

## Affected Surfaces

- `crates/core/src/domain/activity/randomness.rs`: own the named Activity random
  input port beside `RandomResult`.
- `crates/core/src/domain/activity/mod.rs`: expose the port.
- `crates/core/src/engine/activity/randomness.rs`: implement the interface port
  while retaining concrete random sources.
- Activity engine/runtime/service cartridge imports: consume the interface
  trait and engine-owned implementations from their canonical owners.
- `Web/scripts/check-core-boundaries.mjs`: remove the two resolved cartridge
  debts and update the remaining ActivityService facade identity.

## Path And OS Compatibility Check

- No random algorithm, seed, replay lookup, request name, result type, wire
  payload, persistence shape, or platform API changes.
- The port depends only on domain `RandomResult`, so it is portable and does
  not expose concrete RNG implementations.

## Implementation Steps

1. Move the exact `RandomProvider` signatures into a dedicated domain
   module.
2. Update engine implementations and all trait consumers to the interface path
   with no engine compatibility export.
3. Remove the two resolved service cartridge baseline entries while retaining
   the separate ActivityService facade debt for its own move.

## Verification

```text
cargo fmt --all -- --check
cargo test -p elaina-core randomness -- --test-threads=1
cargo test -p elaina-core service::activity -- --test-threads=1
npm --prefix Web run check:core-boundaries
cargo check --workspace
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

## Real-Run Plan

- Run `start_elaina.bat --check` against the rebuilt Debug executable.
- Deterministic seeded/replay and live CSPRNG unit tests are the functional
  evidence because implementations and random algorithms remain unchanged.

## Startup Sync Plan

- Synchronize only `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` after successful Debug verification and
  compare SHA-256 hashes.
- Do not build or modify Release artifacts.

## Rollback And Follow-Up Risks

- Missing the engine re-export removal at one caller must fail compilation;
  exact symbol search and workspace checking close that risk.
- The remaining ActivityService facade still imports/returns ActivityEngine and
  remains one explicit service ownership debt for a separate relocation.

## Results

Changed:

- Added the pure `domain::activity::RandomProvider` port beside
  `RandomResult`.
- Kept CSPRNG, replay, and seeded implementations in the Activity engine and
  removed the engine compatibility export for the trait.
- Updated the engine, runtime wiring, Activity facade, builtin cartridge, and
  Werewolf cartridge to consume the canonical domain port.
- Removed the two resolved service cartridge debt entries. Total known
  production boundary debt fell from 17 to 15 occurrences.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core randomness -- --test-threads=1`: 7 passed.
- `cargo test -p elaina-core service::activity -- --test-threads=1`: 40
  passed, including random Werewolf cartridge creation and deterministic
  event-chain recording.
- `npm --prefix Web run check:core-boundaries`: passed with 15 known service
  debt occurrences and no new or stale entries.
- `cargo check --workspace`: passed with zero warnings.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- Exact search found no remaining `engine::activity::RandomProvider` import or
  re-export.
- `git diff --check` and `node scripts/check-planning-record.mjs`: passed.

Real-run result: `start_elaina.bat --check` passed with valid project, Debug
executable, social connector environment, and launcher paths. The focused
tests executed the unchanged CSPRNG/seeded/replay implementations and
cartridge consumers; no foreground Activity UI was needed.

Startup sync result: synchronized the Debug executable only. Source and
`Startup/elaina-tauri-debug.exe` are both 43,734,528 bytes with SHA-256
`ADCE085683E458DA7E06A0AB5EC99B08447D3B7AD9AAEE984EBB10B2B3FC5D89`.
No Release build or artifact was created or modified.

Problems encountered: the first ownership attempt placed the port in
`interface`, which required an invalid interface-to-domain dependency on
`RandomResult`. The fail-closed boundary gate rejected it immediately. The
port was moved to the Activity domain before compilation, with no exception or
baseline allowance added.

Remaining risks/follow-up: the `ActivityService` facade still constructs and
returns `ActivityEngine`, leaving one explicit service-to-engine debt. It needs
a separate relocation into the engine rather than a compatibility alias.

Commit: `refactor(activity): move random port into interface`.
