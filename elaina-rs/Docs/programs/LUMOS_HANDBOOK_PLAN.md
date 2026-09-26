# Lumos Handbook

Status: first iteration implemented and verified, authorized on 2026-09-26.

## Scope

Deliver the first usable companion handbook: a compact Lumos entry, a side
panel and an expanded reading layout. Show current runtime state, persistent
inventory, curated memories with references to existing memory records, fixed
settings, bidirectional links, and a dated change history. Manual illustration
requests use Elaina's configured image route through its governed capability.
No automatic image generation or autonomous rewriting of fixed settings is in
this iteration. Existing memory storage remains authoritative for its records.

## Affected surfaces

- Add a versioned, character-scoped handbook document and backend validation.
- Add runtime `settings_read` scope `lumos_handbook` and desktop-only
  `settings_write` actions for edits and illustration requests.
- Reuse `capability.generate_image`, including authorization, without adding
  another provider client. Persist target associations and durable job status.
- Add a companion UI with silver, muted violet and restrained gold styling.
- Add executable persistence, protocol and headless interaction coverage.

## Path/OS compatibility check

Resolve storage from the runtime project root; scope documents by safe encoded
character identifiers. Use portable file APIs and existing atomic-write helpers.
Do not use browser localStorage for durable product state. Native image URLs
use Tauri's existing asset protocol. Corrupt or newer documents must fail closed
without being overwritten. Keep the existing shared World drawing artifact
location for capability compatibility, but associate drawings by scoped target.

## Implementation steps

1. Implement validated records, revisions, timestamps, links, locked settings,
   append-only history and restart-safe illustration state.
2. Add settings dispatch and source checks. Requests return promptly; a runtime
   task calls the existing capability and persists completion independently of
   UI lifetime. Repeated request IDs never repeat provider calls. On restart,
   interrupted jobs require a new explicit request rather than automatic retry.
3. Build the status entry and two reading sizes, accessible tab/form navigation,
   empty/error/loading states, source labels and manual image actions.
4. Expose actual runtime state and source memories without duplicating Memora's
   ownership. Include bounded handbook context in the existing dialogue route
   if its current ownership permits a clean integration.
5. Run automated and executable checks, build debug, sync the verified Startup
   artifact, update results and commit only this change's paths/hunks.

## Verification

- Rust tests: persistence across reopen, stale revisions, invalid/dangling links,
  locked settings, scope separation, corrupted documents, illustration dedupe
  and interrupted-job recovery. Provider tests use a fixture, never paid calls.
- Headless UI harness: add/edit/link records, navigate both link directions,
  switch reading sizes, close/reopen, rendering failures and image job state.
- Frontend production build and relevant protocol/release/boundary gates.
- `cargo check --workspace`, targeted `cargo test -p elaina-core`, and debug
  Tauri build. Investigate preexisting failures without reverting others' work.

## Real-run plan

Use background-silent executable protocol tests plus the actual UI in headless
Edge. Record persistence and job outcomes. Inspect captured UI screenshots for
layout only; live paid-provider quality and subjective desktop ergonomics stay
explicitly unverified without user interaction.

## Startup sync plan

After a successful Windows debug build, copy `target/debug/elaina-tauri.exe`
to repository `Startup/elaina-tauri-debug.exe` and compare hashes. Do not touch
the release binary or Windows login Startup directory.

## Rollback/follow-up risks

- This checkout contains extensive unrelated in-progress edits. Preserve them
  and stage only this feature's files/hunks.
- Provider timeout may occur after billing; never retry automatically. Keep the
  prompt, error and request identity available to explain uncertain outcomes.
- Reference-image conditioning is not supported by the current provider
  contract; style text is guidance, not a promise of consistent identity.
- Autonomous inventory updates, branch-specific roleplay notebooks and
  automatic memory selection are later work. The initial notebook is scoped
  to the companion character, not imported into arbitrary roleplay branches.

## Delivered contract

- `settings_read / lumos_handbook` returns a character-scoped document, the last
  100 changes, existing Memora reference records, current Elaina Lumos state,
  and the configured image route label. Source-memory failure is reported
  separately so manually curated records remain available.
- `save_handbook_entry` accepts `character_id`, `revision`, and a typed entry.
  `flag_handbook_entry` accepts the same scope/revision plus `entry_id`,
  `flag` (`locked` or `archived`), and `value`. Only `ui.frontend` can write.
  Stale revisions and character switches fail without replacing user drafts.
- `illustrate_handbook` accepts `character_id`, `entry_id`, a user-reviewed
  `prompt`, and `request_id`. The settings command finishes with a durable job
  record. The separate job emits `handbook_drawing` started/terminal events;
  repeated request IDs return the original record and never repeat billing.
  Registered capability authorization/audit precedes background execution.
- Documents live in `Data/Runtime/lumos_handbook/<SHA256(character-id)>.json`.
  Version 1 includes entries, full change history and drawing jobs; writes use
  same-directory temporary files, flush, and atomic rename. Limits are 500
  entries, 500 drawing requests, 30 links per edited entry and 8 MiB per file.
- Companion dialogue receives at most 16 non-archived entries with bounded
  descriptions, wrapped as escaped reference data before fixed constraints.
  Dedicated RP turns do not receive the companion handbook.

## Result record

Changed:

- Added a Lumos button beside the existing companion badges, a panel positioned
  beside the character, and an expanded two-column handbook. Pages cover current
  state, inventory, curated memories, places/settings and revision history.
- Added quantity editing, source-memory references, bidirectional navigation,
  explicit locking/unlocking, reversible archiving, conflict retention, image
  prompt review, durable illustration records and visible recovery/error states.
- Reused the configured image provider and existing World artifact persistence.
  The saved drawing reports the actual model used; images remain attachments.

Verified:

- Windows `npm run build`: TypeScript, all included protocol/render/settings/
  release/core-boundary/media gates, and Vite production output passed.
- Windows `cargo check --workspace`: passed, with existing unused-import warnings.
- `cargo test -p elaina-core --lib handbook`: four tests passed before the
  protocol scenario was moved into a separately runnable integration target.
  Coverage included restart persistence, scope isolation, reciprocal links,
  lock/revision validation, corruption preservation, interrupted-image recovery
  and escaped prompt boundaries.
- Windows `cargo test -p elaina-core --test lumos_handbook`: passed using an
  isolated PostgreSQL schema and a loopback HTTP image provider. It executes the
  real registered ImageGenerationCapability, verifies configured model/prompt,
  rejects remote writes and request-ID collisions, prevents concurrent duplicate
  work, reads back the generated PNG/Markdown and restores the target association.
- `node Web/scripts/check-lumos-handbook-ui.mjs` using headless Edge: passed
  side/expanded/narrow layouts, anchoring, native hit regions, links in both
  directions, locks, quantity edits, memory provenance, place creation,
  archive/restore, read-error recovery, and close/reopen during image generation.
  Screenshots use clearly synthetic fixture content, not the user's records.

Real-run result:

- Built Windows debug `elaina-tauri.exe` after regenerating the frontend.
- Exact debug artifact `--reliability-smoke`: passed with no window/tray and an
  isolated runtime root/schema. Embedded frontend references were valid and the
  governed settings-read/loopback dialogue scenario succeeded. This is native
  lifecycle evidence; handbook interaction evidence comes from the targeted
  protocol and headless UI harnesses above.
- Logs and screenshots are retained locally under `temp/lumos-handbook/`.

Startup sync result: verified debug executable copied to repository
`Startup/elaina-tauri-debug.exe`; source and destination SHA-256 matched.
The release executable and Windows login Startup folder were not modified.

Problems encountered:

- CodeGraph tools are unavailable in this session; repository reads were used.
- The WSL frontend build reached Vite but lacked the Linux Rollup optional
  package. The installed Windows dependency tree built successfully with Windows
  Node/npm; no dependency manifest or lockfile was changed for this issue.
- Initial headless tests found an insecure-origin UUID assumption and lost
  Escape handling after a submit button unmounted. Both were fixed and retested.
- Additional image-generation/prompt unit regression runs were blocked by
  concurrent, unrelated `semantic_retriever.rs` test compilation errors
  (`SharedEmbedding` missing Debug/PartialEq). Those edits were preserved. The
  independent production-library integration target passed on the current tree.

Remaining risks/follow-up:

- Live paid-provider image quality, likeness consistency, and subjective native
  desktop ergonomics have not been tested. No paid image calls were made.
- Initial record management and image generation are manual. Automatic state
  extraction, reference-image conditioning, semantic selection beyond the
  bounded context, and branch-specific notebooks remain future work.
- The Vite main-bundle size warning and unrelated test compilation issue remain
  outside this feature's changes. Build evidence includes other preexisting local
  changes; this commit stages only the handbook and its narrow integration hunks.

Commit: `feat(lumos): add persistent companion handbook`.
