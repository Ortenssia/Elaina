# Obsolete Generation Retirement Plan

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.

Date: 2026-08-09

Status: **Complete**.

## Purpose

Remove complete, superseded implementation generations instead of preserving
inactive compatibility paths. The product keeps Web Canvas rendering, the
authoritative Rust Stardust activity system, the live Web incremental speech
pipeline, and the character-production workshop. Native WGPU rendering, legacy
Web game engines, an unwired incremental-speech runtime prototype, and the old
Python application runtime are retired.

## Scope

- Remove the four native-renderer workspace crates and all Tauri/core/Web
  feature gates, supervisor code, configuration choices, tests, and scripts
  that exist only to reactivate them.
- Make Web Canvas the only companion renderer and remove the obsolete
  `renderer_backend` setting from runtime and the active local configuration.
- Remove the legacy Web `free_chat`/TRPG/werewolf cartridge stack and its
  local-storage/import migration, while retaining the Rust-backed Stardust
  werewolf and Thorn Ruins experiences.
- Remove the unwired incremental speech runtime/lifecycle prototype and prune
  types used exclusively by it, while retaining the production
  `StableSentenceCommitter`, segment events, Web playback, and current TTS
  providers.
- Remove the old Python dialogue/memory/speech/ASR/vision runtime under
  `Tool/character`, retaining only the character-production GUI and the loader
  and OpenAI-compatible provider modules it imports.
- Remove stale launchers/manual references that target the deleted Python
  application generation.
- Update maintained status and configuration documentation so deleted routes
  are not advertised as recoverable runtime options.

## Affected Surfaces

- root and crate `Cargo.toml` files and `Cargo.lock`
- `crates/render-protocol`, `crates/render-bundle`, `crates/renderer`, and
  `crates/renderer-app` (deleted)
- `crates/core/src/infra/loader/config.rs` and native-renderer feature/config
  references
- `crates/tauri/src/renderer_supervisor.rs`, Tauri feature wiring, protocol
  command adapters, and application bootstrap code
- `Web/src/App.tsx`, runtime settings types, renderer gating, dialogue platform,
  legacy game cartridges/services/dialogue helpers, and maintained Web checks
- `crates/core/src/service/speech` dead runtime/lifecycle modules and
  exclusively-owned supporting contracts
- `Tool/character` old runtime modules and tests; workshop-required modules are
  retained
- `Tool/launch` and maintained manuals that reference the removed Python app
- `Config/setting.yaml`, maintained status documents, and this plan
- Agent-profile localStorage/direct-command migration shims and their merge API
- Web dead exports, duplicate exports, and the unused sound-effects module

## Path And OS Compatibility

- No replacement path is introduced; Web Canvas already operates on Windows,
  Linux, and macOS through the active Tauri/Web path.
- Removing the native process eliminates platform-specific WGPU/window-host
  binaries and path probing rather than adding a platform assumption.
- Workshop imports continue to resolve relative to `Tool/character`; retained
  loaders must remain project-root based and portable.
- User databases, character assets, voice models, TTS caches, Startup release
  binaries, and memory data are outside this deletion scope.

## Implementation Steps

1. Record exact inbound references for each retired generation and identify the
   retained owner for every still-supported behavior.
2. Remove native renderer workspace members, dependencies, feature gates,
   supervisor/bootstrap integration, Web conditional paths, and configuration.
3. Collapse Dialogue Platform to Stardust-backed game/RP routes and remove
   legacy persistence/import code and cartridges.
4. Remove the unwired incremental speech runtime/lifecycle and then delete only
   supporting types proven to have no production consumer.
5. Reduce `Tool/character` to the workshop import closure and remove stale
   Python application launch/documentation routes.
6. Regenerate dependency metadata without adding packages, run dead-reference
   and boundary checks, then perform the single final Debug build requested by
   the user.
7. Synchronize the verified Debug Tauri executable to repository `Startup`,
   update this record with evidence and remaining risks, and commit the change.

## Verification

- source-reference scans for every deleted crate/module/feature/config key
- `npm --prefix Web run build`
- focused Rust tests for retained speech segmentation and Stardust activities
- workshop import/help smoke without opening a foreground GUI
- `cargo test -p elaina-core` focused suites selected after impact analysis
- `cargo build -p elaina-tauri` (Debug only; one final cross-layer build)
- background-silent application/startup smoke using the exact Debug artifact
- Debug build and `Startup/elaina-tauri-debug.exe` SHA-256 equality
- `git diff --check` and clean-worktree verification after commit

## Real-Run Plan

Use maintained background-silent Web/Rust harnesses plus an exact Debug Tauri
startup smoke. Do not invoke foreground desktop control. Visual quality of the
remaining Canvas renderer and live-provider RP quality remain user acceptance
items unless a deterministic harness covers them.

## Startup Sync Plan

After the final Debug Tauri build passes, replace only
`Startup/elaina-tauri-debug.exe` through the repository deployment path and
verify hashes. Do not build or replace a Release artifact.

## Rollback And Follow-Up Risks

- This is an intentional no-legacy migration. Reactivating native WGPU or the
  old Web/Python runtimes requires reverting the commit or restoring them from
  Git history, not flipping a runtime setting.
- Existing local legacy game snapshots are not imported after this change.
- External scripts outside the tracked repository may still import deleted
  Python modules; the maintained workshop and tracked launchers define the
  supported boundary.
- Removing source generations reduces maintenance surface but does not by
  itself split the remaining large dialogue, protocol, or UI files.

## Results

### Changed

- Removed all four native-renderer crates, their Cargo features/dependencies,
  WGPU/window host, bundle/protocol contracts, Tauri supervisor, Web native
  gates, presentation-layout persistence, scripts, and selectable backend.
- Collapsed Dialogue Platform onto the Rust Stardust werewolf/TRPG runtime and
  removed the parallel Web rule engines, cartridges, role cards, world-book
  summon path, local game persistence, and Rust legacy-import service.
- Reduced incremental speech code to the production sentence committer and
  removed the disconnected planner/runtime/lifecycle generation.
- Reduced `Tool/character` to the production workshop import closure; removed
  the old Python app runtime, its launchers, tests, manual scripts, and debug
  artifacts. Voice and image production assets were not touched.
- Removed the agent-profile localStorage/direct-Tauri migration generation;
  the audited settings protocol and backend JSON store are now the only path.
- Cleared the Web Knip inventory: one unused file, four duplicate exports, 33
  unused exports, and 37 unused exported types were removed or made private.
- Regenerated `Cargo.lock` for the two-crate workspace and removed the native
  dependency graph.
- Updated the ignored active `Config/setting.yaml`: neither
  `renderer_backend` nor `presentation_layout` remains.
- Code-only accounting (`.rs/.ts/.tsx/.js/.mjs/.py/.sh/.ps1`) changed from
  145,591 to 117,892 lines across the tracked working tree: 27,960 deleted,
  261 added, net **-27,699 lines (-19.0%)**.

### Verified

- `cargo test -p elaina-core --lib`: 911 passed, 8 ignored, 0 failed.
- `cargo build -p elaina-tauri`: Debug passed. No Release command ran.
- `npm run build`: TypeScript, protocol, window-shell, render-sync, speech
  lifecycle, mouth-signal, release-gate, Linux compatibility, core-boundary,
  and Vite build gates passed. The core boundary gate reports 0 debt.
- `npm run check:knip`: passed with no unused-file/export/type or duplicate
  export findings.
- Workshop `py_compile` plus retained loader/provider import smoke: passed.
- Retired-source scan across Cargo lock/manifests, Web, and Rust: 0 matches.
- `git diff --check`: passed; only expected Windows line-ending notices were
  emitted by read-only Git commands.

### Real-Run Result

- `start_elaina.bat --check` passed using the maintained
  `E:\Elaina\elaina-rs\start_elaina.bat` path and the synchronized Debug
  executable. A foreground desktop window was not opened during this deletion
  pass; visual Canvas/RP acceptance remains a user-facing smoke.

### Startup Sync Result

- Synchronized `target/debug/elaina-tauri.exe` to
  `Startup/elaina-tauri-debug.exe` after the final Web build and Tauri relink.
- Source and Startup SHA-256 both equal
  `9E3A90A795B5372185761B8A9ABA0BA2A42399F493357279693DCF63B331FB11`.
- Release artifacts were not built or replaced.

### Problems Encountered

- The first launcher check used the repository root path, but the maintained
  script lives under `elaina-rs`; rerunning the correct path passed.
- One Knip invocation was initially issued from the Rust workspace root where
  no `package.json` exists; rerunning from `Web` exposed and then closed the
  real dead-export inventory.
- The first PowerShell LOC accumulator used an enumerable property incorrectly;
  it was replaced with a per-file line measure before recording figures.

### Remaining Risks And Follow-Up

- Historical plans intentionally retain references to the deleted experiments
  as evidence. Maintained runtime/status documentation no longer advertises
  them as selectable features.
- Existing untracked/local legacy game or agent-profile snapshots are no
  longer imported. Restoration requires Git history, as explicitly requested.
- The retained Web bundle is still a single approximately 691 kB JS chunk;
  route-level lazy loading is the next structural performance improvement, not
  a reason to preserve the deleted generations.
- The remaining 117,892 source lines include the current core product and
  workshop; future reduction should split or simplify current owners rather
  than reintroduce parallel implementations.

### Commit

`refactor: retire obsolete runtime generations`
