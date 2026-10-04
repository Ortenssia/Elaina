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

## Iteration 2 — journey archive, memory hygiene, resizable journal (2026-09-27)

### Planning record

Scope:
Fix three user-reported problems.
1. The "旅途捎来一页手记" reminder is transient: the offline story lives only in
   the single `offline_travel_bridge` slot of Lumos state (overwritten on the
   next resume) and the frontend shows it only within five minutes of startup.
   Archive every organized story as a durable handbook journey page with
   read/unread state; drive the reminder from unread pages so it persists
   across restarts until opened; add a 旅途 chapter that keeps all pages.
2. The 记忆 chapter lists operational audit rows ("Action loop completed…",
   "Scheduler queued startup self-check") as memories, because
   `episodic_milestones` doubles as the memory-audit log. Exclude audit event
   types when reading memory sources, deduplicate identical descriptions and
   hide sources already curated into the handbook. Audit rows stay stored.
3. The handbook panel has a fixed size and a flat look. Make it movable and
   resizable (edges and corner, keyboard-accessible grip), remember geometry
   per viewer, and redesign the reading surfaces.

Affected surfaces:
- `domain/handbook.rs`: `journeys: Vec<JourneyPage>` (serde default; document
  version stays 1, older files load unchanged), archive and mark-read rules,
  limit 200 pages (oldest read pages dropped first).
- `domain/memory`: one list of audit milestone event types.
- `MemoryRepo::get_recent_memory_milestones` (SQL filter on event type).
- `runtime/settings/handbook.rs`: snapshot includes journeys and filtered,
  deduplicated sources; new read scope `lumos_journey_inbox`; new desktop-only
  write action `mark_journey_read` (`character_id`, `journey_id`).
- `AppRuntime::archive_offline_journey`; called by the Tauri startup story
  organizer after persistence, and as idempotent backfill on handbook reads.
- Web: `lumosHandbook.ts`, `LumosHandbook.tsx/.css`, `OfflineJourneyCard.tsx`,
  a `useJourneyInbox` hook, `App.tsx` wiring, and the handbook UI harness.

Path/OS compatibility check:
No new paths; journeys live in the existing handbook document. Window geometry
is a per-viewer convenience stored in `localStorage` behind try/catch (durable
product state stays in the handbook document). Pointer-capture drag with a
temporary full-viewport interactive region so the native click-through layer
cannot drop the gesture on either WebView2 or WebKitGTK.

Implementation steps:
1. Domain + persistence + tests (archive idempotence, cap, mark-read, serde
   compatibility with iteration-1 documents).
2. Memory source filter + dedupe + curated exclusion, with repository test.
3. Runtime scope/action + Tauri hook; integration test extension.
4. Frontend: inbox hook and persistent reminder; 旅途 chapter; resizable,
   movable panel; visual redesign; harness extension.

Verification:
- `cargo test -p elaina-core --lib handbook memory` and
  `--test lumos_handbook` with an isolated PostgreSQL schema.
- `npm run build` gates reachable on Linux, `vite build`,
  `check-lumos-handbook-ui.mjs` (extended: journey chapter, mark read,
  audit rows absent, drag-resize/move bounds, geometry clamp on narrow
  viewport), `check-loading-readiness.mjs`.
- Headless screenshots of the redesigned chapters for review.

Real-run plan:
User rebuilds on Windows, launches from Startup after a long gap (or with an
existing stored story), confirms the reminder survives a restart until opened,
the 旅途 chapter lists it, 记忆 shows no audit rows, and the panel moves and
resizes.

Startup sync plan:
Windows debug build copied to `Startup/elaina-tauri-debug.exe` by the user.

Rollback/follow-up risks:
Reverting restores iteration 1. `Handbook` does not deny unknown fields, so
iteration-1 code still loads documents with journeys, but its next write would
drop the `journeys` array. Dialogue context does not yet include journey pages.

### Delivered contract additions

- Document field `journeys` (serde default): pages with `id` (resume instant,
  RFC 3339), `scene`, `scene_label`, `last_observed_at`, `resumed_at`,
  `premise`, `beats`, `lingering_thought`, `archived_at`, `read_at`. At most
  200 pages; past the cap the oldest read page is dropped, never an unread one.
- `settings_read / lumos_journey_inbox` (desktop only) returns
  `{character_id, unread (newest first), total}` and backfills the live story.
- `settings_write / mark_journey_read` (desktop only) accepts `character_id`
  and `journey_id`; idempotent, no revision check, emits `handbook_changed`,
  returns the inbox.
- `settings_read / lumos_handbook` now includes `document.journeys`, and each
  source carries `curated`. Milestone sources exclude
  `AUDIT_MILESTONE_EVENT_TYPES` (`action_loop`, `scheduler`, `life_intent`,
  `memory_audit`) and repeat descriptions. Audit rows remain stored and
  visible to the memory profile/audit views.
- Journey pages are archived only for the Elaina companion (same scope rule
  as Lumos state), by the startup story organizer and on handbook reads.

### Result record (iteration 2, 2026-09-27)

Changed:
- Backend: `JourneyPage` archive/mark-read/unread rules on `Handbook`;
  `OfflineTravelScene::label`; `MemoryRepo::get_recent_memory_milestones`;
  audit event-type list in `domain::memory::rules`; runtime journey inbox,
  mark-read action, `AppRuntime::archive_offline_journey`, filtered and
  deduplicated memory sources with `curated` flags; Tauri startup organizer
  archives the story after persisting it.
- Frontend: `useJourneyInbox` drives `OfflineJourneyCard` from archived
  unread pages (read = opened then closed, or "在手记中查看全部"); unread count
  and archive link on the card; `requestHandbook` opens the handbook on the
  旅途 chapter. Handbook: new 旅途 timeline chapter with reader and unread
  seals; 此刻 page with a time-of-day sky header, localized mood/energy/need
  labels (the runtime reports English labels), energy meter and latest-journey
  teaser; 记忆 sources section hides curated sources behind a toggle and
  explains that run logs are excluded; move by header, resize from edges,
  corner grip or arrow keys (Shift for larger steps), double-click header to
  reset; geometry remembered per viewer; layout adapts to panel width through
  container queries (chapter rail and two-column pages at 700 px and wider);
  full visual pass of the panel.

Verified (Linux, rustc 1.95, PostgreSQL 16 isolated schema, Node 22,
Playwright 1.56 with Chromium 140):
- `cargo test -p elaina-core --lib -- handbook memory --test-threads=1`:
  64 passed, 1 failed. The failure,
  `natural_travel_question_reaches_canonical_lore_and_dialogue_prompt`,
  asserts prompt text and failed identically before these changes.
  New tests: journey archive order/idempotence/mark-read, cap keeps unread
  pages, iteration-1 documents load, audit milestones excluded while the
  trail is preserved.
- `cargo test -p elaina-core --test lumos_handbook`: 2 passed, including the
  new end-to-end scenario (archive, idempotence, page survives the live
  bridge being cleared, inbox, snapshot journeys, audit rows and duplicates
  absent from sources, remote mark-read denied, mark-read, persisted after
  drop). The two scenarios now serialize on `ELAINA_ROOT`.
- `cargo check -p elaina-tauri` (Linux, placeholder icons/resources in the
  scratch copy only) passed.
- `tsc`; `check:protocol`, `check:window-shell`, `check:render-sync`,
  `check:release-gate`, `check:linux-compat`, `check:core-boundaries`,
  `check:settings-boundary`; `vite build`: passed.
- `check-lumos-handbook-ui.mjs` (extended): passed, covering corner/edge/
  keyboard resize, header move, viewport clamping, remembered geometry and
  double-click reset, drag-region cleanup, journey chapter and mark-read,
  curated sources hidden, plus every iteration-1 scenario.
- New `check-journey-reminder.mjs`: passed (survives remount until read,
  opening alone keeps it, closing marks read, next unread page follows,
  archive link targets the 旅途 chapter, read pages stay dismissed).
- `check-loading-readiness.mjs`: passed.
- Screenshots of side, wide 此刻/旅途/记忆 and narrow layouts and of the open
  reminder were reviewed; one wide 此刻 layout gap was fixed.

Problems encountered:
- Harness found that `"move".includes("e")` made header moves also resize;
  replaced by explicit edge sets. The panel root lacked `border-box`, so the
  border pushed a clamped panel 2 px past the viewport; fixed.
- A narrow-viewport assertion ran before the script re-layout; the phone
  layout is again guaranteed by CSS as in iteration 1.

Real-run result: not run; needs the Windows build. Startup sync result: not
performed from Linux.

Remaining risks/follow-up:
- Drag behaviour over the real WebView2 click-through layer, subjective look
  over real desktops, and English labels elsewhere in the runtime remain for
  user acceptance. Journey pages are not yet offered to dialogue context.

Commit: `feat(lumos): archive journeys, keep audit logs out of memories, resizable journal`.

## Iteration 3 — acceptance follow-up: stale bundle and build warnings (2026-09-27)

### Planning record

Scope:
User acceptance on Windows showed the pre-iteration-2 UI: the old status
pills, "night / Happy / 00" and no 旅途 chapter, and the panel could not be
moved or resized. Cause: `cargo build -p elaina-tauri` embeds `Web/dist`, which
was last built 2026-09-26 16:29; Cargo never runs Tauri's `beforeBuildCommand`.
The build also warned about an unused `HashMap` import.
- Make the Tauri build script refresh `Web/dist` when any frontend input is
  newer (opt-out `ELAINA_SKIP_WEB_BUILD=1` with a stale warning).
- Remove the unused import, and the two Unix-only unused `CommandExt`
  imports so the library builds without warnings on either platform.
- The refreshed build runs every npm gate, so fix the `check-model-catalog`
  gate's fixed-tick wait, which flaked because `crypto.subtle.digest`
  completes on the thread pool.

Affected surfaces: `crates/tauri/build.rs`, `service/dialogue/service.rs`,
`infra/coding_agent/process.rs`, `Web/scripts/check-model-catalog.mjs`,
`Docs/ENGINEERING_GUIDE.md` (Build Constraints).

Path/OS compatibility check: paths derive from `CARGO_MANIFEST_DIR`; the npm
launcher is `npm.cmd` on Windows hosts and `npm` elsewhere, chosen by the
build host.

Verification: Linux `cargo check -p elaina-tauri` from a stale bundle
(rebuilds `Web/dist`, runs every gate), a repeat run (no frontend work),
`cargo check -p elaina-core --lib --tests` warning count, 15 repeated
`check:model-catalog` runs, failure-path message when a gate fails.

Real-run plan: user runs `cargo build -p elaina-tauri` once on Windows; the
build refreshes the bundle, then the handbook is moved and resized.

Rollback/follow-up risks: the first `cargo build`/`cargo check` after any
frontend edit now takes the npm build time (~30 s plus gates).

### Result record

Changed: as planned.

Verified (Linux, rustc 1.95, Node 22):
- Stale bundle: `cargo check -p elaina-tauri` ran the full npm build (all
  gates passed) and rewrote `Web/dist` (index.html 14:31 → 15:36); the new
  settings headings are present in the emitted bundle.
- Repeat `cargo check -p elaina-tauri` after touching a Rust file: 3.1 s,
  `Web/dist` untouched.
- Failure path: with gate inputs missing from the scratch copy, the build
  failed with the npm output and the `build.rs` message naming the command.
- `cargo check -p elaina-core --lib`: 0 warnings (was 1 on Windows, 3 on
  Linux). Test-only warnings are unchanged and outside `cargo build`.
- `check:model-catalog`: 0/15 failures after the change; 1/3 before on the
  unmodified tree.

Real-run result: pending the user's Windows build. Startup sync: pending.

Commit: `build(tauri): refresh the embedded frontend when stale; clear warnings`.
