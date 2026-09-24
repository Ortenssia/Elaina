# Diary Artifact Format Repair Plan

## Status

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
