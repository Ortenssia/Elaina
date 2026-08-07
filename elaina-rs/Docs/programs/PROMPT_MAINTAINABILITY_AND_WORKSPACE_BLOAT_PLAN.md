# Prompt Maintainability And Workspace Bloat Plan

Date: 2026-08-07

Status: **Completed**.

## Purpose

Address two distinct problems without conflating source architecture with local
runtime assets:

1. frequently tuned main-dialogue wording is compiled into Rust and cannot be
   changed safely without rebuilding; and
2. the local workspace consumes roughly 119.86 GiB even though tracked files
   total only about 31.61 MiB.

## Confirmed Baseline

- Main dialogue combines character files with hard-coded dynamic-state,
  relationship, interruption, language, and emotion-style text in
  `prompt_builder.rs`.
- Machine response order and tool truthfulness rules are parser/security
  contracts, not ordinary copy, and must not become unrestricted user
  overrides.
- Web game prompts, memory/diary/vision prompts, and an unused Activity prompt
  assembler form separate prompt systems. Migrating all of them in one update
  would be a high-risk rewrite.
- Workspace usage is dominated by generated/runtime data:
  - `elaina-rs/target`: about 62.94 GiB;
  - `Voice`: about 45.73 GiB;
  - `.conda`: about 7.76 GiB;
  - `.git`: about 2.19 GiB.
- Cargo's incremental cache accounts for most of `target`, and current builds
  repeatedly report that hard-linking failed and artifacts were copied instead.
- Tracked source is about 5.45 MiB / 134,905 lines. It has large maintenance
  hotspots, but deleting source files would not materially solve disk usage.

## Scope

- Externalize the actively used, product-tunable main-dialogue wording into a
  versioned `Config/prompts/dialogue.yaml` catalog.
- Preserve a compiled fallback from the same tracked catalog so a missing or
  malformed runtime file cannot block dialogue.
- Validate catalog version, required fields, and placeholder allow-lists before
  accepting an override.
- Keep response tags/order, parser requirements, and tool truthfulness rules in
  one typed Rust contract that ordinary prompt configuration cannot replace.
- Disable repository-local Cargo incremental compilation on this filesystem and
  remove the current generated `target` cache after the final debug build is
  verified and synchronized.

## Out Of Scope

- Do not delete or move `Voice`, `.conda`, user databases, character assets, or
  generated TTS audio.
- Do not run Git garbage collection on the unreferenced 2.27 GB loose object
  until reflog/backup reachability is audited separately.
- Do not migrate Web game, diary, memory, vision, or Activity prompts in this
  first slice.
- Do not perform a release build or release-binary synchronization. Per the
  user's instruction, routine verification is debug-only.

## Affected Surfaces

- `Config/prompts/dialogue.yaml` (new)
- `Characters/Elaina/character.yaml`
- `elaina-rs/.cargo/config.toml` (new)
- `elaina-rs/Docs/ENGINEERING_GUIDE.md`
- `elaina-rs/crates/core/src/infra/loader/dialogue_prompts.rs` (new)
- `elaina-rs/crates/core/src/infra/loader/mod.rs`
- `elaina-rs/crates/core/src/infra/loader/persona.rs`
- `elaina-rs/crates/core/src/service/dialogue/prompt_builder.rs`
- `elaina-rs/crates/core/src/service/dialogue/prompt_contract.rs` (new)
- `elaina-rs/crates/core/src/service/dialogue/mod.rs`
- local generated `elaina-rs/target` directory (cleanup only, not tracked)
- this planning and result record

## Path And OS Compatibility

- Resolve runtime prompt configuration from the existing project-root resolver,
  so `ELAINA_ROOT` overrides and ancestor detection retain their current
  precedence.
- The compiled default must not depend on the runtime file being present.
- YAML uses UTF-8 and relative project paths only; no drive letters or
  Windows-only separators are introduced.
- Cargo incremental disabling is repository-local and cross-platform. It trades
  some repeated compile speed for bounded disk use and avoids the observed
  Windows hard-link copy amplification.

## Implementation Steps

1. Define a version-1 dialogue prompt catalog for dynamic state, relationship
   tiers, interruption, interaction-language, and emotion-style wording.
2. Implement a loader that reads the runtime file on each dialogue prompt
   build, validates it fully, and falls back to the embedded tracked default
   with a warning on any error.
3. Use a small deterministic renderer with per-template placeholder allow-lists;
   reject unknown or missing placeholders instead of silently producing a
   partially rendered prompt.
4. Move the invariant response and tool-use contract out of the general prompt
   builder into a typed, centralized module.
5. Remove the obsolete response-format block from the Elaina identity file so
   persona and runtime contract no longer give contradictory tag orders.
6. Preserve the current prompt structure and add fixed-context regression
   coverage plus valid-override and invalid-fallback tests.
7. Add repository Cargo configuration with incremental compilation disabled.
8. Persist the user-directed debug-only routine deployment policy in the
   engineering guide; release builds require an explicit release request.
9. Run tests, frontend gates, and a debug desktop build only; synchronize the
   verified debug executable and record its hash.
10. After all Cargo/rustc processes exit, run `cargo clean`, measure reclaimed
   space, and leave runtime/model assets untouched.

## Verification

- Focused loader tests for default parsing, placeholder validation, runtime
  override precedence, and malformed-catalog fallback.
- Focused prompt-builder tests for fixed time/memory input and invariant
  response-contract presence/order.
- `cargo test -p elaina-core dialogue_prompt -- --nocapture`
- `cargo test -p elaina-core service::dialogue::prompt_builder -- --nocapture`
- `cargo check -p elaina-core`
- `npm --prefix Web run build`
- `cargo build -p elaina-tauri` (debug only)
- debug built/Startup SHA-256 equality
- `git diff --check`
- before/after `target` byte measurement and a process check before cleanup

## Rollback And Remaining-Risk Plan

- Reverting the catalog integration restores the existing compiled prompt
  behavior; the external file is additive.
- Loader failure is fail-safe to the embedded default, not a dialogue outage.
- `cargo clean` removes only reproducible build artifacts; the synchronized
  debug executable remains available in repository `Startup/`.
- Web game and internal-task prompt duplication will remain measurable follow-up
  work after this main-dialogue slice.
- Large source files and the single 814 KB Web bundle need separate ownership
  and code-splitting work; neither is misrepresented as solved by cache cleanup.

## Results

### Changed

- Added the version-1 `Config/prompts/dialogue.yaml` catalog for the actively
  tuned main-dialogue state, relationship, interruption, interaction-language,
  and emotion-style wording.
- Added a hot-reloading loader with an embedded copy of that same tracked YAML,
  strict schema/version checks, placeholder allow-lists, and fail-safe fallback.
- Centralized the invariant response order and tool-truthfulness rules in a
  typed Rust contract that the runtime YAML cannot replace.
- Removed the conflicting legacy response protocol from the Elaina character
  descriptor and fallback persona while preserving character identity text.
- Added repository-local Cargo configuration with incremental compilation
  disabled to stop the observed hard-link copy amplification.
- Recorded debug-only routine deployment in the engineering guide and corrected
  its workspace-relative build and Startup copy commands.

### Verified

- `cargo test -p elaina-core dialogue_prompt -- --nocapture`: 11 passed.
- `cargo test -p elaina-core infra::loader::persona::tests -- --nocapture`: 3
  passed.
- `cargo test -p elaina-core service::dialogue::prompt_builder::tests --
  --nocapture`: 11 passed.
- `cargo check -p elaina-core`: passed; only pre-existing unrelated warnings
  remained.
- `npm --prefix Web run build`: passed all maintained frontend gates.
- `cargo build -p elaina-tauri`: debug build passed. No release build or release
  synchronization was performed after the user's debug-only instruction.
- The verified debug executable was synchronized to
  `Startup/elaina-tauri-debug.exe`; its source and destination SHA-256 matched
  before cleanup:
  `77A961A1F0019BCCBC81272716EC56F6DE517E16318CF062B2AE8452B1BD20E7`.
- An independent read-only review found no blocking correctness or fallback
  issue in the catalog, renderer, typed contract, or prompt ordering.

### Workspace Cleanup

- Confirmed that no Cargo or rustc processes were active and resolved the exact
  cleanup target to `E:\\Elaina\\elaina-rs\\target`.
- Immediately before cleanup, the directory contained 61,521 files totaling
  68,539,545,548 bytes (about 63.83 GiB).
- `cargo clean` removed all 61,521 reproducible files and reported 63.8 GiB
  reclaimed; the target directory is now absent.
- `Startup/elaina-tauri-debug.exe` remains present after cleanup with the same
  SHA-256. `Voice`, `.conda`, character data, databases, TTS caches, and `.git`
  were not touched.

### Problems And Remaining Risks

- The Web build still produces one approximately 814 KB JavaScript chunk and
  reports the existing mixed dynamic/static import warning for `commandBus`.
- Web game prompts and memory, diary, vision, and Activity task prompts remain
  separate systems; this commit intentionally centralizes only live main
  dialogue wording.
- The runtime prompt file is trusted local configuration. Structural validation
  prevents malformed templates and contract replacement, but cannot stop an
  operator from writing semantically conflicting prose in a tunable field; the
  invariant typed contract is therefore appended last.
- The unreferenced approximately 2.27 GB Git loose object requires a separate
  reflog/backup reachability audit before any garbage collection. Runtime/model
  assets under `Voice` and `.conda` likewise require ownership review rather
  than blanket deletion.

### Startup Sync And Commit

- Startup sync status: **debug synchronized and hash verified; release left
  unchanged**.
- Commit name: `refactor(dialogue): externalize tunable prompts`.
