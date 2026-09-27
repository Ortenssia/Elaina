# Core TTS Provider Contract Ownership Plan

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.

Status: complete.

Date: 2026-08-08.

## Scope

Move the provider-neutral TTS contract from the concrete infrastructure layer
into the stable Core interface layer. Remove the old infrastructure module
instead of keeping a compatibility re-export, then update all direct users and
the boundary-debt baseline.

## Affected Surfaces

- `crates/core/src/interface/provider.rs`: own `TtsProvider`,
  `TtsSynthesisContext`, and `StyleBertVoiceTuning` beside the existing generic
  provider contracts.
- `crates/core/src/interface/object.rs`: expose the typed TTS view through an
  interface-owned trait only.
- `crates/core/src/infra/providers/`: implement the interface contract and
  remove the obsolete contract module.
- `crates/core/src/infra/loader/voice_descriptor.rs`: remove the obsolete
  compatibility re-export after speech consumers use the canonical interface
  type directly.
- `crates/core/src/service/speech/`: consume the canonical interface types.
- `Web/scripts/check-core-boundaries.mjs`: remove the final known
  `interface-concrete-layer` debt entry.

## Path And OS Compatibility Check

- No filesystem path, platform API, provider endpoint, serialized payload,
  object ID, or capability ID changes.
- `TtsSynthesisContext` keeps the same fields and lifetimes; this is an owner
  path correction rather than a runtime behavior change.
- The change is platform-neutral Rust source and a JavaScript boundary
  baseline update.

## Implementation Steps

1. Define the complete provider-neutral TTS contract under `interface`.
2. Point `AppObject::as_tts_provider` and all implementations/consumers at the
   canonical interface contract.
3. Delete the infrastructure-owned contract module and the loader-owned voice
   descriptor compatibility alias with no legacy re-exports.
4. Remove the resolved boundary-debt entry and prove that interface has no
   concrete-layer references.

## Verification

```text
cargo fmt --all -- --check
cargo test -p elaina-core interface:: -- --test-threads=1
cargo test -p elaina-core speech:: -- --test-threads=1
npm --prefix Web run check:core-boundaries
cargo check --workspace
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

## Real-Run Plan

- Run `start_elaina.bat --check` against the rebuilt Debug executable.
- Provider-backed audible synthesis is not required because no provider
  request construction, transport, or speech lifecycle behavior changes.

## Startup Sync Plan

- Synchronize only `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` after successful Debug verification and
  compare SHA-256 hashes.
- Do not build or modify Release artifacts.

## Rollback And Follow-Up Risks

- Missing one direct old-module import would fail compilation; repository-wide
  exact-symbol search and workspace checking close that risk.
- Removing the baseline entry must happen only with the concrete interface
  reference itself; any stale or new violation must remain fail-closed.
- This update removes the last interface-layer exception but does not address
  the separate engine/activity persistence inversion or domain/life config
  debt.

## Results

Changed:

- Moved `TtsProvider`, `TtsSynthesisContext`, and
  `StyleBertVoiceTuning` into the canonical interface provider contract.
- Updated `AppObject`, both concrete TTS providers, and all speech consumers to
  use the interface-owned types without compatibility exports.
- Deleted the obsolete infrastructure TTS contract module and loader voice
  descriptor re-export.
- Removed the resolved interface baseline entry. The interface concrete-layer
  rule is now clean, and total known production boundary debt fell from 24 to
  23 occurrences.
- Corrected line identities for unchanged known/test-only debt entries that had
  moved during the preceding warning-cleanup commit; no baseline content or
  allowance was broadened.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core interface:: -- --test-threads=1`: 41 passed.
- `cargo test -p elaina-core speech:: -- --test-threads=1`: 103 passed.
- `npm --prefix Web run check:core-boundaries`: passed with 23 known
  production debt occurrences, zero interface violations, and no new or stale
  entries.
- `cargo check --workspace`: passed.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- Exact search found no remaining `tts_provider_trait`, loader
  `voice_descriptor`, or concrete-layer reference under `interface`.
- `git diff --check` and `node scripts/check-planning-record.mjs`: passed.

Real-run result: `start_elaina.bat --check` passed with valid project, Debug
executable, social connector environment, and launcher paths. Audible provider
traffic was intentionally not generated because the provider request and
speech lifecycle behavior did not change.

Startup sync result: synchronized the Debug executable only. Source and
`Startup/elaina-tauri-debug.exe` are both 43,734,016 bytes with SHA-256
`F3CEC69F233BC2BF3DEE79860D073875E687395C16CEC38F645721089D963FE3`.
No Release build or artifact was created or modified.

Problems encountered: the boundary gate initially failed because the preceding
warning cleanup had moved four unchanged production/test-only source lines
without updating their line-sensitive debt identities. The exact source text
was unchanged; updating only those line numbers restored the fail-closed gate.

Remaining risks/follow-up:

- `cargo check --workspace` exposed one unused `Shader` import in the shelved
  renderer test module. It is unrelated to TTS contract ownership and remains a
  separate warning-debt cleanup.
- The remaining boundary debt is one domain/life config dependency, five
  engine/activity persistence dependencies, and seventeen service ownership
  dependencies.

Commit: `refactor(core): move TTS contract into interface`.
