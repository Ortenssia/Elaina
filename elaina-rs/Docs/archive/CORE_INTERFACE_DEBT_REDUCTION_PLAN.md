# Core Interface Debt Reduction Plan

Status: complete.

Date: 2026-08-08.

## Scope

Remove four concrete-layer dependencies from `crates/core/src/interface` by
moving the vision follow-up wire DTOs and companion presentation-layout wire
types to their actual interface owner. Update Core and Tauri consumers to use
the canonical interface paths and remove the obsolete service-owned vision DTO
module. Do not add compatibility re-exports or alter serialized payloads.

The remaining `AppObject::as_tts_provider` dependency is deliberately excluded
because its current context type also owns loader-specific voice-descriptor
data and needs a separate provider-contract migration.

## Affected Surfaces

- `crates/core/src/interface/`: canonical vision and presentation contracts,
  UI/multimodal events, and event mirroring.
- `crates/core/src/service/vision/`: removal of the misplaced follow-up DTO
  owner while preserving vision service behavior.
- `crates/core/src/engine/multimodal_engine.rs`: canonical interface DTO paths.
- `crates/core/src/infra/loader/config.rs`: runtime configuration embeds the
  interface-owned presentation layout without owning its schema.
- `crates/core/src/runtime/settings/config.rs`: canonical layout imports.
- `crates/tauri/`: canonical layout imports used by the native renderer bridge.
- `Web/scripts/check-core-boundaries.mjs`: delete the four retired debt entries;
  no new baseline entries are allowed.

## Path And OS Compatibility Check

- This is a Rust ownership/path migration only; no filesystem path, drive,
  separator, platform API, or persistence location changes.
- Serde field names, schema ID/version, defaults, validation bounds, command
  payloads, event payloads, and frontend TypeScript shapes remain byte-compatible.
- Windows Tauri and platform-neutral Core both compile against the same
  interface types. Native-renderer behavior remains feature-gated and unchanged.

## Implementation Steps

1. Add interface-owned vision follow-up and presentation-layout modules with
   the existing wire contracts and focused tests.
2. Replace service/infra-owned type paths in Core and Tauri with canonical
   interface imports.
3. Remove the obsolete service vision DTO module and the four exact boundary
   debt entries.
4. Run focused tests, the architecture gate, and the final Debug build only.

## Verification

```text
cargo fmt --all -- --check
cargo test -p elaina-core vision_follow_up -- --test-threads=1
cargo test -p elaina-core presentation_layout -- --test-threads=1
npm --prefix Web run check:core-boundaries
cargo check -p elaina-tauri
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

Acceptance requires the interface boundary gate to fall from five known
concrete-layer occurrences to one, with no new or stale debt; vision routing and
layout validation/serialization must remain unchanged.

## Real-Run Plan

- Run `start_elaina.bat --check` against the final Debug executable.
- No foreground UI or external model/TTS request is required because this
  update changes ownership paths without changing runtime behavior.

## Startup Sync Plan

- After the Debug Tauri build passes, copy `target/debug/elaina-tauri.exe` to
  `../Startup/elaina-tauri-debug.exe` and verify matching SHA-256 values.
- Do not build or replace any release artifact.

## Rollback And Follow-Up Risks

- Missed Rust paths fail at compile time; serialized-shape regressions are
  covered by existing and moved round-trip tests plus frontend protocol gates.
- Moving layout validation with the type is intentional; leaving validation in
  loader code would preserve the ownership leak.
- The final TTS provider interface debt remains explicit for a later isolated
  migration rather than being hidden by a baseline rewrite.

## Results

Changed:

- Moved `VisionFollowUpKind` and `VisionRequestContext` from
  `service/vision/follow_up.rs` to the canonical `interface/vision.rs` module,
  preserved their snake-case wire representation and fail-safe unknown-value
  behavior, and deleted the obsolete service-owned module.
- Moved the presentation layout schema constants, DTOs, defaults, and
  validation to `interface/presentation.rs`. Loader configuration now embeds
  the interface type without owning the cross-layer wire contract.
- Updated multimodal, runtime-settings, event, bus-mirror, and Tauri native
  renderer references to canonical interface paths without compatibility
  re-exports.
- Deleted the four retired concrete-layer occurrences from the architecture
  baseline. No replacement debt entry was added.

Verified:

- `cargo fmt --all -- --check` and `git diff --check` passed.
- `cargo test -p elaina-core interface:: -- --test-threads=1` passed 41/41,
  including the new presentation and moved vision round-trip tests.
- `npm --prefix Web run check:core-boundaries` passed with 24 exact known debt
  occurrences and no new/stale entry. `interface` concrete-layer debt fell from
  five occurrences to one.
- `cargo check -p elaina-tauri` and `cargo build -p elaina-tauri` passed in the
  Debug profile. No native-renderer feature or release build was run.

Real-run result:

- `start_elaina.bat --check` passed against the final synchronized Debug
  executable. No foreground UI or external provider request was needed for
  this ownership-only migration.

Startup sync result:

- Synchronized `target/debug/elaina-tauri.exe` to
  `../Startup/elaina-tauri-debug.exe`.
- Source and destination are 43,735,040 bytes with matching SHA-256
  `6B9C076ED5CAD588F1B4DAE3000CFDDB1DB633F930E107F9A27E019824A00A05`.
- The release executable was not built or replaced.

Problems encountered:

- The repository CodeGraph index exists, but CodeGraph tools were unavailable
  in this session. Exact symbol/path searches were used as the documented
  fallback; compilation and the fail-closed boundary gate caught missed paths.
- Existing production warning debt remained visible during verification and
  is intentionally reserved for the next small cleanup commit.

Remaining risks/follow-up:

- `AppObject::as_tts_provider` is the sole remaining interface-to-concrete
  dependency. Moving it safely requires separating the loader-owned
  `VoiceDescriptor` from the provider-neutral synthesis contract.
- Twenty-three additional known debt occurrences remain in domain/life,
  engine/activity, and service/runtime ownership boundaries.
- Native-renderer source paths were updated but the shelved GPU feature was not
  compiled, per the project's active Debug-only product route.

Commit: `refactor(core): restore interface contract ownership`.
