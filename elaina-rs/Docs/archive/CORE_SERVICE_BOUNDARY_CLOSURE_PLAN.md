# Core Service Boundary Closure Plan

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.

Status: complete.

Date: 2026-08-08.

## Scope

Remove all 14 remaining production `service-concrete-layer` boundary-debt
occurrences in one coordinated migration. Normalize Agent profile ownership,
replace direct service-to-`AppRuntime` dependencies with a narrow interface
port, move pure expression resolution into domain, and inject the effective
wardrobe skin into TTS without exposing runtime state. Do not retain legacy
owner aliases or compatibility re-exports.

## Affected Surfaces

- `crates/core/src/interface`: own the Agent profile contract, identity
  validation, profile-store port, and the narrow runtime port consumed by Agent
  and dialogue services.
- `crates/core/src/infra`: own the JSON-backed Agent profile store adapter.
- `crates/core/src/runtime`: implement the runtime port and consume the neutral
  Agent profile contract/store adapter.
- `crates/core/src/service/agent`: dispatch through the neutral runtime port,
  use the canonical profile contract, and use the existing loader-owned skin
  path normalizer.
- `crates/core/src/service/dialogue`: depend only on the Agent profile store and
  runtime ports, and use domain-owned expression resolution.
- `crates/core/src/domain`: own deterministic expression resolution.
- `crates/core/src/service/speech`: accept an effective-skin reader rather than
  runtime wardrobe state.
- Bootstrap and Tauri Agent commands: wire the new canonical contracts and
  concrete adapter explicitly.
- `Web/scripts/check-core-boundaries.mjs`: remove all resolved production
  service debt identities while retaining explicit test-only integration
  identities.

## Path And OS Compatibility Check

- Agent profile JSON remains at `Config/agent_profiles.json`; serialized fields,
  validation rules, active-profile semantics, and frontend payloads do not
  change.
- Wardrobe paths continue through the existing portable loader normalizer and
  runtime commit operation; no absolute path or platform separator is added.
- Runtime dispatch, security grants, audit, persona skin selection, TTS outfit
  resolution, and avatar commit behavior remain unchanged behind the new port.
- No Release artifact will be built or modified. Only the verified Windows
  Debug executable may be synchronized to the repository `Startup` directory.

## Implementation Steps

1. Extract Agent profile value/validation/store contracts into `interface` and
   the JSON store into `infra`; update runtime, settings, Tauri, service, and
   tests to the canonical paths.
2. Add `AgentRuntimePort` with only audited command dispatch, active character,
   wardrobe snapshot, and direct skin commit operations; implement it for
   `AppRuntime` and inject a trait object from bootstrap.
3. Update Agent tool dispatch, avatar capability, and dialogue governance to use
   the port. Remove all direct service references to `AppRuntime`.
4. Move deterministic `ExpressionResolver` from engine to domain with no
   compatibility export.
5. Change TTS construction to inject an effective-skin reader and update tests.
6. Remove every production `service-concrete-layer` baseline entry and require
   the boundary gate to report zero production service debt.

## Verification

```text
cargo fmt --all -- --check
cargo test -p elaina-core agent_profile -- --test-threads=1
cargo test -p elaina-core tool_adapter -- --test-threads=1
cargo test -p elaina-core agent_memory -- --test-threads=1
cargo test -p elaina-core dialogue -- --test-threads=1
cargo test -p elaina-core expression_resolver -- --test-threads=1
cargo test -p elaina-core speech::tts -- --test-threads=1
npm --prefix Web run check:core-boundaries
cargo check --workspace
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

## Real-Run Plan

- Run `start_elaina.bat --check` against the rebuilt Debug executable.
- Use focused tests for profile persistence/identity, audited Agent dispatch,
  dialogue tool routing, expression selection, avatar skin state, and TTS skin
  selection. These cover the behavior hidden behind the new ownership ports.

## Startup Sync Plan

- After all Debug gates pass, synchronize only
  `target/debug/elaina-tauri.exe` to
  `../Startup/elaina-tauri-debug.exe` and compare size and SHA-256.
- Do not run Release commands or replace the Release launcher artifact.

## Rollback And Follow-Up Risks

- Trait-object wiring must preserve a live strong `AppRuntime` owner; bootstrap
  retains the runtime `Arc` while services/capabilities keep weak port handles.
- Moving the JSON store must not weaken fail-closed profile identity validation
  or corrupt-profile recovery behavior.
- The runtime port must stay narrow; adding general runtime access would merely
  disguise the removed dependency.
- Exact old-path search, zero-debt boundary output, focused behavior tests, and
  workspace compilation are required before commit.

## Results

Changed:

- Added interface-owned `AgentProfile`, identity validation,
  `AgentProfileStore`, and the deliberately narrow `AgentRuntimePort`.
- Moved the JSON-backed Agent profile adapter from runtime to infra without
  changing its path, persistence format, default reconciliation, or fail-closed
  identity behavior.
- Implemented `AgentRuntimePort` for `AppRuntime`; Agent tool dispatch, avatar
  skin changes, and dialogue governance now use the port instead of concrete
  runtime references.
- Moved deterministic expression resolution from engine to domain with no
  compatibility re-export.
- Replaced TTS access to `WardrobeState` with an injected effective-skin reader;
  active character and effective skin remain live runtime-derived values.
- Removed all 14 production service debt identities. The boundary gate now
  reports zero known production debt and eight exact test-only integration
  references.

Verified:

- `cargo test -p elaina-core agent_profile -- --test-threads=1`: 26 passed.
- `cargo test -p elaina-core tool_adapter -- --test-threads=1`: 7 passed.
- `cargo test -p elaina-core expression_resolver -- --test-threads=1`: 4
  passed.
- `cargo test -p elaina-core speech::tts -- --test-threads=1`: 99 passed.
- `cargo test -p elaina-core agent_memory -- --test-threads=1`: 14 passed.
- `cargo test -p elaina-core dialogue -- --test-threads=1`: 124 passed, one
  existing soak test ignored.
- Full `cargo test -p elaina-core -- --test-threads=1`: 979 passed, eight
  existing tests ignored, zero failed; the doc-test remained intentionally
  ignored.
- `npm --prefix Web run check:core-boundaries`: passed with zero production
  debt, zero new violations, and no stale baseline entries.
- `cargo check --workspace`: passed with zero warnings.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- `cargo fmt --all -- --check` and `git diff --check`: passed.
- Exact production search found no old Agent profile owner, engine expression
  owner, old tool-dispatch function, or service-owned runtime/wardrobe type.

Real-run result: `start_elaina.bat --check` passed with valid project root,
Debug executable, social connector environment, and launcher paths. The full
core suite and focused security/dialogue/TTS tests exercised the behavior
behind every new port; no foreground desktop interaction was required.

Startup sync result: synchronized only the Debug executable. Source and
`Startup/elaina-tauri-debug.exe` are both 43,743,744 bytes with SHA-256
`241549DD9ABA01D430AB4C02A5EB5824FC62099D9A02FE9B9C1B790318FEE991`.
No Release command ran and no Release artifact was modified.

Problems encountered: the first core check exposed two missing `AppError`
imports and one trait-object dereference after the ownership split. The first
test compile then exposed six moved migration-helper imports and one obsolete
`Weak<AppRuntime>` fixture. These were corrected without widening the runtime
port; the unavailable-runtime test now uses a released trait-object mock and
continues to prove fail-closed behavior.

Remaining risks/follow-up: the production service boundary debt tracked by the
gate is fully closed. Eight service-to-concrete references remain only inside
explicit `#[cfg(test)]` integration tests and are line-bound by the gate. The
new runtime port should remain limited to audited dispatch plus character and
wardrobe operations; future general runtime methods must be rejected rather
than turning it into a service locator.

Commit: `refactor(core): close remaining service boundaries`.
