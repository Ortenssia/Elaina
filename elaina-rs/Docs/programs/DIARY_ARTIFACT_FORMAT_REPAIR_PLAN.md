# Diary Artifact Format Repair Plan

## Status

The improvement proposal dated 2026-09-25 below reopens this record for
planning. Its implementation and runtime verification have not started.
Earlier completed repairs retain their historical results.

Completed on 2026-06-13. User inspection showed that recent diary artifacts
named `*.md` contained a Markdown metadata preamble followed by a complete HTML
document.

## Confirmed Diagnosis

- Commit `2fe72a4` intentionally changed new diaries from Markdown prose to full
  HTML pages with per-sentence narration annotations.
- Diary generation still calls the generic World artifact Markdown writer.
  That writer always appends `.md` and prepends Markdown metadata, producing a
  file that is neither valid Markdown nor valid HTML.
- World artifact listing only accepts `.md`, so simply changing the diary
  extension would otherwise hide rich diaries from the Lumos diary timeline.
- `diary_day_number()` counts every directory entry, including `assets`, which
  caused the sequence to skip Day12 after narration assets were introduced.
- Current affected local artifacts are Day11, Day13, and Day14. Day1-Day10 are
  valid legacy Markdown diaries.

## Scope

- Add a valid HTML World artifact write path that preserves metadata inside the
  HTML document and writes `.html`.
- Allow World artifact listing, search, title extraction, explicit reads, and
  diary retention to support both legacy Markdown and rich HTML artifacts.
- Make diary numbering derive from actual `魔女の日記DayN` files and ignore the
  `assets` directory.
- Update the Lumos diary timeline to display either `.md` or `.html` names.
- Convert the three existing hybrid local artifacts to valid `.html` files
  without changing their diary prose or narration asset paths.

## Affected Surfaces

- `crates/core/src/service/agent/world_artifacts.rs`
- `crates/core/src/runtime/diary.rs`
- `crates/core/src/ops/lumos_release.rs`
- `Web/src/UI/Settings/SettingsTabLumos.tsx`
- Local generated artifacts under
  `Characters/Elaina/World/Artifacts/diary`

## Path And OS Compatibility

- All production paths continue to derive from the existing Elaina World path
  helper.
- File extension handling uses `Path` APIs and supports Windows, Linux, and
  macOS.
- Existing Markdown artifacts remain readable and retained.

## Implementation Steps

1. Add an HTML artifact writer and dual-format artifact discovery/title
   parsing.
2. Generate new diaries through the HTML writer and repair diary numbering.
3. Extend retention and release evidence to cover Markdown and HTML diaries.
4. Update the Lumos diary timeline extension display.
5. Mechanically convert affected local hybrid artifacts after verifying their
   exact paths and content signatures.

## Verification

- Focused World artifact and diary unit tests.
- `cargo check --workspace`
- `cargo test --workspace -- --test-threads=1`
- `npm --prefix Web run build`
- `node scripts/check-planning-record.mjs`
- `git diff --check`
- Verify Day11/13/14 begin with `<!DOCTYPE html>`, use `.html`, and retain their
  narration asset references.

## Real-Run Plan

- Inspect the converted HTML artifact content and open-path contract.
- Rebuild debug and release artifacts.
- Native diary timeline interaction remains subject to the Windows interaction
  helper being available.

## Startup Sync Plan

- Do not replace Startup without native interaction acceptance.

## Rollback And Follow-Up Risks

- Rich HTML is an intentional diary presentation format; legacy Markdown files
  are not converted.
- The in-app diary reader currently displays artifact source text and needs a
  separate safe rich-rendering design if HTML should render inside Settings.
- Existing skipped Day12 is historical and will not be fabricated or renumber
  later diaries; future numbering will continue from the highest real day.

## Result Record

### Changed

- Added a dedicated HTML World artifact writer that stores metadata in
  `<head>`, preserves a valid HTML document root, and writes `.html`.
- Kept the existing Markdown writer unchanged for notes and other World
  artifacts.
- Extended artifact listing, search, explicit context, title extraction,
  diary retention, release evidence, and Lumos diary filenames to support both
  `.md` and `.html`.
- Changed diary numbering to use the highest real `魔女の日記DayN` artifact and
  ignore `assets` and unrelated files.
- Normalized the diary template's legacy CSS double braces before inserting
  generated diary prose.
- Mechanically converted local Day11, Day13, and Day14 hybrid files to valid
  `.html` documents. Day1-Day10 remain Markdown; the historical Day12 gap was
  left unchanged.

### Verified

- `cargo fmt --all -- --check`
- Focused HTML artifact writer test: 1 passed
- Focused diary runtime tests: 4 passed
- `cargo check --workspace`
- `cargo test --workspace -- --test-threads=1`: 656 passed
- `npm --prefix Web run build`
- `cargo build`
- `cargo build --release`
- `node scripts/check-planning-record.mjs`
- `git diff --check`
- Local Day11, Day13, and Day14 all start with `<!DOCTYPE html>`, contain HTML
  artifact metadata and narration paths, and contain no template double braces.

### Real Run

- Verified the local migrated artifact set and the dual-format read/list
  contract through focused tests.
- Native Settings interaction was not repeated because this repair changes
  diary artifact formatting rather than the previously repaired window
  lifecycle.

### Startup Sync

- Not synced. Native interaction acceptance was not performed for this repair.

### Problems And Remaining Risks

- Existing repository warnings about unused Rust code, incremental-cache hard
  links, Vite chunk size, and mixed dynamic/static imports remain unchanged.
- The Settings diary reader still presents artifact source text. Rendering rich
  HTML safely inside Settings requires a separate product and security design.

### Commit

- `fix(diary): write rich diaries as valid html`

## 2026-06-24 Startup Diary Deferral

### Status

Completed.

### Scope

- Prevent the first Lumos scheduler tick during desktop startup from launching
  diary generation immediately.
- Preserve the normal diary due check on later interval ticks, forced life
  ticks, and existing retryable task behavior.
- Rebuild and sync the release executable to the repository `Startup`
  directory after verification.

### Affected Surfaces

- `crates/core/src/runtime/mod.rs`
- `crates/core/src/runtime/tests.rs`
- `crates/tauri/src/lib.rs`
- this planning and result record

### Path And OS Compatibility

- No filesystem path behavior changes.
- The runtime change is platform-neutral; Startup sync remains repository-local
  Windows artifact deployment.

### Implementation Steps

1. Add a runtime startup tick path that updates Lumos state and enqueues normal
   LifeIntent work without spawning diary generation.
2. Use that startup tick in the Tauri scheduler loop before the startup
   scheduler tick.
3. Add a regression test proving startup tick can defer diary generation while
   the following normal tick still reports diary due.
4. Run focused runtime tests, workspace check, frontend build, and release
   build.
5. Sync the release executable to `Startup` and run a bounded background smoke
   check.

### Verification

- `cargo fmt --all -- --check`
- `cargo test -p elaina-core runtime::tests::startup_lumos_tick_defers_diary_generation_until_interval -- --test-threads=1`
- `cargo test -p elaina-core runtime::tests::diary_schedule_uses_retryable_queue_without_marking_completion_early -- --test-threads=1`
- `cargo check --workspace`
- `npm --prefix elaina-rs/Web run build`
- `cargo build --release`
- `git diff --check`

### Real Run

- `cargo fmt --all -- --check` passed.
- Both focused runtime regression tests passed.
- `cargo check --workspace` passed with existing Rust warnings.
- `npm --prefix elaina-rs/Web run build` passed with existing Vite chunk
  warnings.
- `cargo build --release` passed with existing Rust warnings.
- `git diff --check` passed with CRLF normalization notices only.
- The synchronized Startup release executable remained alive for 20 seconds and
  was then stopped cleanly.

### Startup Sync

- Release build synchronized to `Startup/elaina-tauri.exe`.
- Built and Startup SHA-256 hashes matched:
  `09591D603F54F8880D6048BCB5A47C2BB5CD3C9FE52B926BEE589584E74D4643`.

### Problems And Remaining Risks

- The normal interval tick can still generate a due diary after the first
  60-second scheduler interval. A future product policy can add idle-time or
  session-duration gates if immediate post-start generation still feels too
  eager.
- Existing Rust warnings and Vite chunk warnings remain unchanged.

### Commit

- `fix(diary): defer startup generation`

## 2026-09-24 Diary Narration Dispatch And Audio Repair

### Status

Completed. The reported narration segments failed before synthesis because
the diary constructed a reserved built-in wire name as a custom command.

### Scope

- Dispatch the typed speech command to `service.tts` through runtime
  authorization, bridge its handler to the existing synchronous capability,
  and require a finished result with
  a real, nonempty audio path.
- Preserve mood, language, and segment speed when invoking synthesis.
- Replace the first-segment placeholder with the existing validated WAV
  concatenation utility, including pauses between segments, and reference a
  WAV file with the correct MIME type in newly generated diary HTML.
- Cover dispatch, output validation, segment ordering, partial/all failure,
  and audio artifact integrity through background executable regression tests.
- Preserve unrelated working-tree changes, including ongoing LocalE5 work.

### Affected Surfaces

- `crates/core/src/runtime/diary.rs` and its narration regression tests.
- `crates/core/src/service/speech/tts.rs` and its existing offline service tests.
- This planning and result record.

### Path And OS Compatibility

- Keep assets under runtime-derived diary paths and use platform-neutral Rust
  filesystem and WAV helpers. Do not add external encoders or shell commands.
- Existing diary HTML and historical audio artifacts are not rewritten.
- Retain reserved-name validation, runtime authorization, and capability
  admission; no security rules are relaxed.

### Implementation Steps

1. Correct the command kind and service target; let its command handler await
   the existing capability execution. Reject missing,
   empty, unfinished, or invalid audio results.
2. Forward the speech service's language field and honor explicit segment
   speed without changing ordinary speech defaults.
3. Merge all successful WAV segments with the shared format validator and
   update the new-diary template to `narration.wav` / `audio/wav`.
4. Execute focused runtime/audio/service tests, workspace checks, applicable
   release gates, and a debug desktop build.
5. Sync the verified debug executable to repository `Startup`, verify hashes,
   record results and limitations, and commit only this repair.

### Verification

- `cargo test -p elaina-core --lib runtime::diary -- --test-threads=1`
- `cargo test -p elaina-core --lib infra::audio::wav -- --test-threads=1`
- Focused speech-service and reserved-command security tests.
- `cargo check --workspace`
- `npm --prefix elaina-rs/Web run check:release-gate`
- `cargo build -p elaina-tauri`
- Scoped Rust formatting, planning-record check, and `git diff --check`.

### Real-Run Plan

- Exercise the actual runtime dispatch and diary file-generation path with a
  deterministic registered speech handler and temporary WAV fixtures. Also
  exercise the real TTS service handler using offline cache entries.
- Assert decoded output samples, pause lengths, result status/error handling,
  and admitted security context without desktop interaction or audible output.
- Report live model quality as unverified unless a configured provider smoke
  can be run independently and safely; fixture output is not voice-quality
  evidence.

### Startup Sync Plan

- After the debug desktop build and regression checks pass, copy the built
  executable to repository `Startup/elaina-tauri-debug.exe` and compare SHA-256.
- Preserve the release artifact. If the destination is locked by a running
  user process, record the blocker rather than terminating that process.

### Rollback And Follow-Up Risks

- Revert this repair's commit to restore the prior code. Historical failed
  diary tasks/audio are not automatically regenerated.
- Different WAV formats cannot be merged without resampling; report a clear
  error instead of publishing a partial or falsely named audio file.
- Unrelated LocalE5 edits previously blocked compilation and may still affect
  verification; do not revert or stage that work.

### Results

Changed:

- Diary requests now use `CommandKind::SpeechSynthesize` and `service.tts`
  through `AppRuntime::dispatch`. The service awaits its existing capability
  execution and returns `Finished` with `wav_path`; it does not start
  interactive playback.
- Missing, blank, unfinished, unreadable, and malformed audio results fail the
  segment instead of being accepted as empty paths. Existing partial-failure
  behavior remains: successful segments are preserved; all failures return an
  error and do not publish audio.
- Diary requests use the service's `language` field. Explicit numeric speeds
  from 0.5 through 2.0 override outfit defaults, participate in cache identity,
  and reach primary/fallback adapters, which retain their existing speed limits.
- Valid compatible WAVs are joined using the shared assembler with a 400 ms
  pause between segments and no trailing pause. New HTML references
  `narration.wav` with `audio/wav`; the old first-segment/false-MP3 placeholder
  has been removed.

Verified on Windows:

- `cargo build -p elaina-tauri --offline`: passed.
- `cargo test -p elaina-core --lib runtime::diary --offline -- --test-threads=1`:
  9 passed, including 5 new executable diary regression scenarios.
- `cargo test -p elaina-core --lib service::speech::tts:: --offline -- --test-threads=1`:
  31 passed; 1 disposable-child entry remains ignored in the normal listing
  and is invoked by the existing lifecycle tests.
- `cargo test -p elaina-core --lib infra::audio::wav --offline -- --test-threads=1`:
  14 passed.
- `cargo test -p elaina-core --lib reserved --offline -- --test-threads=1`:
  9 passed, including reserved custom-name rejection at the command and
  authorization boundaries.
- `cargo check --workspace --offline`: passed.
- `npm --prefix elaina-rs/Web run check:release-gate`: passed.
- Scoped `rustfmt --edition 2021 --check` and `git diff --check`: passed.
- `node elaina-rs/scripts/check-planning-record.mjs` with only this repair
  staged: passed.

Real-run result:

- Ran the rebuilt core test executable through real runtime admission,
  service dispatch, temporary-file validation, and diary audio publication.
  Used isolated PostgreSQL schemas with automatic cleanup, without changing
  production diary rows or artifacts.
- Decoded merged sample values verified both segments, their order, the exact
  400 ms inter-segment silence, and absence of trailing silence. Single-segment
  recovery after a failed provider request retained the original audio bytes.
- The real TTS service command handler returned completed cached audio for
  both registered engines at distinct speeds, with an explicit language
  override. Invalid speed and disabled-service rejection passed. No model
  process was launched by these new tests and no audio was played.

Startup sync result:

- Synced the built debug executable to repository
  `Startup/elaina-tauri-debug.exe`; build and deployment SHA-256 matched:
  `B3F35566CB09A73AC4DA78A42192186D5829DD6536DD93EDB56931AA02394D66`.
- The release executable was not replaced. No user process was stopped.

Problems encountered:

- CodeGraph tools were not available in this session; focused local source
  inspection was used instead.
- The earlier LocalE5 compile blocker was already resolved in the concurrent
  working tree when verification ran. No LocalE5 or other unrelated files were
  edited or included in this repair.
- Git reported line-ending normalization notices only.

Remaining risks/follow-up:

- Fresh live-model inference, perceived voice quality, and diary-player UI
  presentation were not tested. Offline executable evidence covers the repaired
  command/output contract and audio assembly, not those behaviors.
- Historical failed narration tasks and old HTML/audio are unchanged; they
  are not automatically regenerated by this repair.
- Mixed WAV formats are explicitly rejected; automatic resampling is outside
  this repair.

Commit: `fix(diary): repair governed narration synthesis and WAV output`.


## 2026-09-25: Diary Reliability, Reading, and Runtime Improvement Proposal

### Status and architecture context

Planning only, based on source inspection at HEAD `02bb01a`. Existing unrelated
working-tree changes are preserved. This update changes only this planning
record. The intended outcome is a readable diary grounded in the selected day's
available records, with independently recoverable narration and reflection.

Read `../README.md`, `../ENGINEERING_GUIDE.md`, and this existing repair record.
Source paths below are relative to `elaina-rs/`. Follow existing World artifact
ownership, typed command dispatch, portable paths, and background-silent
verification. Current engineering rules supersede historical release-build or
foreground-interaction instructions earlier in this record.

### Diagnosis and uncertainty

Confirmed from current source:

- `crates/core/src/runtime/diary.rs` collects the active session's last 50
  dialogue turns, the last 50 monologues, and current tasks without a daily
  time window. The prompt presents this material as today's events.
- The LLM returns annotated HTML. A strict regular expression extracts speech
  segments; the prompts and HTML template are embedded in Rust.
- The body is published before narration. Failed speech segments are skipped,
  and any successful subset can become the final WAV without completeness
  metadata. The daily completion marker can advance after narration fails.
- Reflection failures return a generic reflection string that is persisted as
  a result. Reflection uses a UTC date while scheduling uses a local-day concept.
- `Web/src/UI/Settings/SettingsTabLumos.tsx` renders the artifact as escaped text,
  displaying HTML source instead of a formatted diary.
- Defaults include 21:00 generation and 12-month retention;
  `crates/core/src/runtime/mod.rs` initializes Life configuration from defaults.

Inference and limitations:

- Retrying after body publication can allocate another Day number because it
  is recalculated from existing files. Reproduce with a failure harness before
  claiming this occurred in a user's historical diaries.
- Task timestamps identify state snapshots; the task list does not establish
  a complete event history. Missing historical audio does not identify its cause.
- Source inspection proves no speedup or live voice quality. Cross-session
  ownership and actual provider bottlenecks require focused verification.

### Scope and boundaries

Include daily source selection, structured output/reading, durable stage
recovery, typed settings, and measured runtime improvements. Exclude model
training, semantic personality learning, a new database service, automatic
historical rewrites, and an always-running OS service.

Keep the selected session as the initial source boundary and expose coverage;
do not silently merge unrelated sessions. Diaries remain World artifacts.
Preserve legacy Markdown/HTML and Day filenames. Derive every storage path from
the existing World root; keep platform-specific publication behind helpers.

Runtime owns admission/scheduling; diary domain/service code owns validated
records and orchestration; repositories own queries; the existing TTS service
owns provider execution; React renders typed data and requests actions. Split
files by these responsibilities, without introducing a general workflow system.

### Steps and commit cadence

For every small implementation update: run scoped verification, update this
record with results/problems/risks and applicable Startup evidence, then commit
before starting the next update. Repeat the cycle if a step needs several
commits. Stage only that update and this record, preserving unrelated edits.

1. **Collect the actual daily evidence.** Add a bounded repository query using
   explicit session scope and a UTC half-open interval derived from the local
   date and time-zone policy. Apply the interval to monologues; include tasks
   created/updated in it as timestamped state snapshots. Capture source IDs,
   coverage cutoff, and truncation information before generation. Bound input
   after time filtering rather than loading unlimited history. A 21:00 diary
   explicitly covers records available up to its capture time. Distinguish an
   empty day from failed source retrieval; neither permits invented events.
   Surfaces: `crates/core/src/infra/database/mod.rs`,
   `crates/core/src/infra/database/postgres_memory/mod.rs`, and diary runtime.
   Verification: midnight/non-UTC boundaries, more than 50 turns, session
   isolation, truncation, empty day, source failure, and timestamp query behavior.
   Checkpoint: verify, update this record, commit.

2. **Introduce structured content and a readable diary view.** Define a
   versioned record containing date/scope/coverage, paragraphs and sentence IDs,
   text, validated mood/speed, and available source references. Request JSON,
   validate before publication, and render both React content and HTML export
   from the canonical record. Escape export text. Convert supported legacy
   prose without executing scripts or fetching embedded remote resources;
   preserve the originals. Display paragraphs, date, coverage, narration state,
   and a player only when usable audio exists. Invalid output gets a bounded
   repair attempt and an explicit failure, not a partially valid publication.
   Source IDs support traceability but do not prove factual interpretation.
   Surfaces: diary domain/service modules,
   `crates/core/src/service/agent/world_artifacts.rs`,
   `crates/core/src/runtime/settings/life.rs`, settings reader, and existing
   typed frontend command contracts.
   Verification: invalid schemas, Unicode/paragraphs, legacy compatibility,
   markup as data, missing/valid audio, and executable reader actions.
   Checkpoint: verify, update this record, commit.

3. **Recover each stage independently.** Use a stable owner/local-date identity,
   capture source scope, and allocate DayN once. The durable diary record owns
   revision, source hash, and body/narration/reflection results; the existing
   Lumos queue schedules attempts and reconciles from that record on restart.
   Add bounded retry/backoff, duplicate-work protection, and atomic publication
   through platform-aware helpers. Narration retry reuses the successful body
   and segment audio. Cache identity includes revision/text, voice/model/
   reference, language, mood, and speed. Expose partial narration explicitly;
   publish a complete track only when all required segments exist. Preserve
   the last valid revision during regeneration. Reflection failure stays
   failed/pending; retain the separately dated last successful reflection.
   Growth-marker application is idempotent per reflection revision.
   Surfaces: diary persistence/orchestration,
   `crates/core/src/runtime/mod.rs`,
   `crates/core/src/domain/life/narrative.rs`, and World/TTS service boundaries.
   Verification: restart at publication boundaries, duplicate ticks, exhausted
   retries, partial audio, write failure, and failed-stage retry without another
   successful body-generation call.
   Checkpoint: verify, update this record, commit.

4. **Expose diary settings and externalize templates.** Extend the existing
   diary/Lumos settings with enablement, local generation time, narration
   toggle/language, and retention. Preserve current effective defaults on
   migration. Keep source budgets, retry limits, and an optional model-route
   override in validated advanced configuration; default to the existing
   reasoning route. Use one documented time-zone policy. Move prompts/export
   styling into the existing versioned resource/config ownership structure.
   Specify disabled, no-activity, and missed-day behavior; initially keep
   automatic historical backfill disabled. An empty day can skip generation
   with a visible reason. New settings apply to subsequent jobs; resumable
   jobs retain captured parameters unless explicitly regenerated.
   Surfaces: existing configuration schema/load-save path, Life initialization,
   settings command contracts, and diary settings UI.
   Verification: migration defaults, save/reload, invalid ranges, time-zone
   changes, disabled TTS, and no accidental historical deletion.
   Checkpoint: verify, update this record, commit.

5. **Measure and improve runtime speed.** Measure source collection, body and
   reflection calls, TTS queue wait/inference, assembly, and peak memory.
   Schedule narration and reflection independently once the body is available.
   Prioritize foreground conversation ahead of pending diary speech chunks;
   an in-flight GPU kernel is not assumed preemptible. Reuse existing provider
   caches and runtime modes, with bounded chunks of compatible language/mood/
   speed. Produce explicit spoken text when display and speech languages differ;
   changing the language tag alone is insufficient. Benchmark extra concurrency
   or a combined body/reflection request before adopting either approach.
   Surfaces: diary scheduling/chunks and existing speech queue/cache contracts;
   keep provider optimizations local to the relevant adapter.
   Verification: matched representative inputs, active engines and both
   supported runtime modes measured independently, completion time, time to
   readable body, foreground speech delay, peak RAM/VRAM, and segment completeness.
   Require improvement beyond observed timing variation without completeness
   loss. Record any voice-quality limitation rather than inferring it from logs.
   Checkpoint: verify, update this record, commit.

### Verification and runtime acceptance

Use Windows-native tools for Windows executable evidence when working in WSL.
Resolve tools/paths from the environment; a Linux build alone does not verify
Windows behavior. From `elaina-rs/`, use the applicable focused checks:

```text
cargo test -p elaina-core --lib runtime::diary --offline -- --test-threads=1
cargo test -p elaina-core --lib service::speech::tts:: --offline -- --test-threads=1
cargo test -p elaina-core --lib infra::audio::wav --offline -- --test-threads=1
cargo check --workspace --offline
cargo build -p elaina-tauri --offline
```

Adjust filters after module extraction and verify test counts; zero matched
tests do not establish success. Explicitly rebuild changed frontend assets with
`npm --prefix elaina-rs/Web run build` from the repository root, then rebuild the
consuming executable. Run applicable release/planning gates for each commit.

Use deterministic clocks, isolated storage/database schemas, and failing fake
providers through real typed commands. Assert persisted revisions, stage states,
model-call counts, queue order, and complete decoded audio. Exercise the reader
and settings save/reload through executable frontend/protocol tests. Run bounded
live-provider timing checks separately; fixtures cannot establish live speed or
perceived audio quality. Do not play audio or operate the foreground desktop
as part of routine verification.

After successful Windows functional builds, sync the verified debug executable
to repository-root `Startup` and record matching SHA-256 values. Stop only
verification-owned processes. Planning work requires no build or Startup update.

### Rollback and risks

Add versioned metadata without rewriting old diaries; preserve the last valid
export and a recoverable revision on regeneration. Never renumber historical
files. Treat new sidecars/audio revisions as one diary for retention and keep
the current policy until migration is verified. Older code can read compatible
exports but may not understand stage metadata: disable new jobs before rollback
and preserve the metadata.

Source history can be incomplete, particularly tasks or truncated monologues;
expose coverage rather than claiming a full-day reconstruction. JSON compliance
varies by provider; larger speech chunks can change prosody or latency. Keep
bounded fallback paths and measure these tradeoffs.

### Result record

- Changed: Pending implementation; this turn updates the planning record only.
- Verified: Pending implementation; no functional acceptance claimed.
- Problems encountered: CodeGraph tools were unavailable; known source paths
  were inspected directly. Existing unrelated edits are preserved.
- Remaining risks: Source completeness, provider/schema compatibility,
  crash-safe recovery, and actual runtime/voice behavior require verification.
- Real-run result: Pending implementation.
- Startup sync result: Not applicable to this planning-only update.
- Commit: Pending implementation; this proposal is not staged or committed.
