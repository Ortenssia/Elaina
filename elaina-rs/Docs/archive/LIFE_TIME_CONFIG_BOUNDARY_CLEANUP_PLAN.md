# Life Time Configuration Boundary Cleanup Plan

Status: complete.

Date: 2026-08-08.

## Scope

Remove the last `domain/life` dependency on the infrastructure-owned
`LumosConfig`. Introduce a small pure time-override value in the Life domain,
map loader configuration explicitly at the dialogue and diary boundaries, and
remove the resolved architecture-debt baseline entry without preserving a
legacy constructor.

## Affected Surfaces

- `crates/core/src/domain/life/time_awareness.rs`: replace the concrete-config
  constructor with a pure `TimeContextOverrides` input and add deterministic
  domain tests.
- `crates/core/src/service/dialogue/prompt_builder.rs`: map dialogue runtime
  configuration to the neutral domain input.
- `crates/core/src/runtime/diary.rs`: map diary runtime configuration to the
  same neutral domain input.
- `Web/scripts/check-core-boundaries.mjs`: remove the final known
  `domain-life-concrete-layer` debt entry.

## Path And OS Compatibility Check

- No paths, persistence shape, settings schema, protocol payload, or platform
  feature changes.
- Local timezone fallback remains owned by the time domain and continues to
  use `chrono::Local`; explicit configured offsets and custom time clamps retain
  their existing semantics.
- The change is platform-neutral Rust ownership cleanup plus a boundary
  baseline update.

## Implementation Steps

1. Define a borrowed, pure `TimeContextOverrides` value in the Life domain.
2. Replace `TimeContext::from_config` with `from_overrides` while preserving
   offset, hour, weekday, and season behavior.
3. Map `LumosConfig` fields explicitly in dialogue and diary owners.
4. Remove the resolved debt entry and prove `domain/life` has no concrete-layer
   references.

## Verification

```text
cargo fmt --all -- --check
cargo test -p elaina-core time_awareness -- --test-threads=1
cargo test -p elaina-core prompt_builder -- --test-threads=1
cargo test -p elaina-core diary -- --test-threads=1
npm --prefix Web run check:core-boundaries
cargo check --workspace
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

## Real-Run Plan

- Run `start_elaina.bat --check` against the rebuilt Debug executable.
- No provider-backed diary generation or dialogue call is needed because the
  same settings fields feed an equivalent pure constructor and deterministic
  tests cover the mapping semantics.

## Startup Sync Plan

- Synchronize only `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` after successful Debug verification and
  compare SHA-256 hashes.
- Do not build or modify Release artifacts.

## Rollback And Follow-Up Risks

- Field-mapping drift is the main risk; the call sites must map all five
  time-related `LumosConfig` fields and tests must cover enabled, disabled, and
  clamped override behavior.
- This update clears domain/life ownership debt but does not address the five
  engine/activity persistence references or service-layer ownership debt.

## Results

Changed:

- Added the pure borrowed `TimeContextOverrides` domain value and replaced the
  concrete loader-config constructor with `TimeContext::from_overrides`.
- Mapped all five time-related `LumosConfig` fields explicitly in dialogue
  prompt construction and diary generation.
- Added deterministic tests for enabled/clamped overrides and disabled custom
  time behavior.
- Removed the resolved boundary baseline entry. `domain/life` now has zero
  concrete-layer violations and total known production debt fell from 23 to 22
  occurrences.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core time_awareness -- --test-threads=1`: 11 passed.
- `cargo test -p elaina-core prompt_builder -- --test-threads=1`: 15 passed.
- `cargo test -p elaina-core diary -- --test-threads=1`: 6 passed.
- `npm --prefix Web run check:core-boundaries`: passed with zero
  `domain/life` violations, 22 known production debt occurrences, and no new or
  stale entries.
- `cargo check --workspace`: passed with zero warnings.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- Exact search found no remaining `TimeContext::from_config` or
  `domain/life` reference to runtime, service, or infrastructure.
- `git diff --check` and `node scripts/check-planning-record.mjs`: passed.

Real-run result: `start_elaina.bat --check` passed with valid project, Debug
executable, social connector environment, and launcher paths. Provider-backed
dialogue and diary generation were intentionally not invoked because the
settings values feed an equivalent pure constructor and focused tests cover
the mapping behavior.

Startup sync result: synchronized the Debug executable only. Source and
`Startup/elaina-tauri-debug.exe` are both 43,734,528 bytes with SHA-256
`31C9482E25A1CB6B639E077E8F0BCFB19555C5DBD51AFE0BF293F7A7F0AF4348`.
No Release build or artifact was created or modified.

Problems encountered: none.

Remaining risks/follow-up: the remaining production boundary debt consists of
five engine/activity persistence references and seventeen service ownership
references. The next structural slice should introduce an activity persistence
port rather than moving database types into the engine.

Commit: `refactor(life): decouple time context from loader config`.
