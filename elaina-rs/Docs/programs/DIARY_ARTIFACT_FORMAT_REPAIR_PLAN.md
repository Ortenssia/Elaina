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
