# Rust Warning Debt Cleanup Plan

Status: complete.

Date: 2026-08-08.

## Scope

Eliminate the compiler-reported warning debt in the default Core and Tauri
Debug targets without adding `allow` attributes or changing product behavior.
Remove dead imports/helpers, unused timestamp work, unnecessary mutability, and
one test-only counting method whose assertions can use the existing public
state predicate.

## Affected Surfaces

- `crates/core/src/service/activity/parser.rs`: dead import and intentionally
  unused compatibility parameter naming.
- `crates/core/src/engine/activity/`: unused timestamp work, imports, helpers,
  and test mutability.
- `crates/core/src/service/god/`: unnecessary parser/test imports and mutability.
- `crates/tauri/src/commands/protocol.rs`: feature-sensitive state mutability.

## Path And OS Compatibility Check

- No paths, serialized contracts, persistence layouts, command/event payloads,
  or provider behavior change.
- The Tauri state guard remains mutable only when `native-renderer` is enabled;
  default builds no longer carry artificial mutability.
- All edits are platform-neutral Rust source cleanup.

## Implementation Steps

1. Remove production dead imports, timestamp calculations, and dead method.
2. Replace the dead method's tests with the existing `is_idle` contract.
3. Remove unused test imports/helpers and unnecessary mutable bindings.
4. Compile Core tests and Tauri with warnings denied to prove no warning is
   hidden or left behind.

## Verification

```text
cargo fmt --all -- --check
$env:RUSTFLAGS='-Dwarnings'; cargo test -p elaina-core --lib -- --test-threads=1
$env:RUSTFLAGS='-Dwarnings'; cargo check -p elaina-tauri
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

## Real-Run Plan

- Run `start_elaina.bat --check` against the rebuilt Debug executable.
- No provider-backed or foreground scenario is needed because behavior and
  public contracts are unchanged.

## Startup Sync Plan

- Synchronize only `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` and verify SHA-256 equality.
- Do not build or modify release artifacts.

## Rollback And Follow-Up Risks

- Removing helpers that appear unused is safe only after repository-wide
  symbol search and full Core test compilation.
- Warnings under non-default features can differ; the native-renderer-specific
  mutable path is preserved explicitly, but the shelved GPU target remains
  outside this Debug-only update.
- Architecture debt and warning debt are separate. This update must not modify
  the boundary baseline.

## Results

Changed:

- Removed unused production imports, redundant timestamp calculations, and
  unnecessary mutable bindings without adding lint suppressions.
- Removed the unused activity-window count helper and kept its test intent on
  the existing `is_idle` contract.
- Removed dead test imports, fixtures, and helper functions so the default
  Core test target is warning-free as well as the production target.
- Kept Tauri state mutability scoped to the optional `native-renderer` build;
  the default build now compiles without an artificial `unused_mut` warning.

Verified:

- `cargo fmt --all -- --check`: passed.
- `$env:RUSTFLAGS='-Dwarnings'; cargo test -p elaina-core --lib --
  --test-threads=1`: passed, 977 tests passed and 8 explicitly ignored.
- `$env:RUSTFLAGS='-Dwarnings'; cargo check -p elaina-tauri`: passed with zero
  warnings.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- `git diff --check`: passed.
- `node scripts/check-planning-record.mjs`: passed.

Real-run result: `start_elaina.bat --check` passed with valid project, Debug
executable, social connector environment, and launcher paths.

Startup sync result: synchronized the Debug executable only. Source and
`Startup/elaina-tauri-debug.exe` are both 43,734,528 bytes with SHA-256
`26429AE2342EBD7C7FAE2D9446EC5EAC600BB2BFDFD93615AD0EAF711518884F`.
No Release build or artifact was created or modified.

Problems encountered: an initial parameter rename touched the wrong adjacent
function during editing; it was corrected before compilation. Setting
`RUSTFLAGS=-Dwarnings` necessarily caused a clean compilation of the affected
dependency graph, increasing verification time but revealing no further
warnings.

Remaining risks/follow-up:

- Non-default and platform-specific feature combinations may contain their own
  lint debt. The shelved native-renderer/GPU feature was intentionally not
  built in this Debug-only update.
- This cleanup does not alter the separately tracked 24 known Core boundary
  debt matches; those require ownership-oriented refactors rather than lint
  suppression.

Commit: `chore(rust): eliminate default build warnings`.
