# Companion Bubble Paragraph Repair Plan

## Status

Completed and verified — 2026-10-02.

## Scope and diagnosis

Restore Lumos display paragraphs rather than presenting successive response
segments as spaces or a single flattened line. The backend Chinese normalizer
collapses all whitespace, including line/paragraph breaks. CompanionBeat events
are appended without a separator, and voice-sync segment trimming loses line
breaks before the visible pieces are joined. Restrained display filtering also
removes newline control characters. SpeechBubble already uses pre-wrap.

## Affected surfaces and implementation

1. Preserve LF/CRLF/CR display paragraph boundaries and blank lines in Chinese
   normalization while retaining the existing horizontal-space cleanup.
2. Append typed Companion beats as display paragraphs, separating existing
   beats with one newline and keeping model-provided internal paragraph breaks.
   Keep canonical beat speech separate and join it as spoken text, without
   introducing display-only paragraph separators into the speech request.
3. Preserve per-beat Japanese/English display paragraphs in the final Companion
   snapshot, while leaving its canonical voice text unchanged. Keep Lumos and
   Stardust decoding separate; no wire/settings/schema/dependency changes.
4. Retain whitespace when splitting voice-sync display pieces so incremental
   prefixes and full completion have the original paragraph structure. Retain
   newlines in restrained display filtering.
5. Add production pipeline and actual browser/private-Tauri regressions for
   multiple beats, internal blank lines, final snapshots, primary/subtitle
   languages, voice-sync reveal/completion and plain speech.

## Compatibility and ownership

Portable string handling only; preserve existing runtime path discovery and
platform adapters. Legacy token streams continue concatenating chunks without
inventing paragraph breaks. Keep voice playback ownership and timing unchanged.
Preserve unrelated ongoing Stardust/package/Tauri changes. Reuse the previous
isolated tracked-source snapshot after confirming it represents Git `47a011e`,
then overlay only this task; never build or stage unfinished unrelated work.

## Verification and real-run plan

- Relevant native Rust tests for Chinese normalization, full multi-beat final
  pipeline and unchanged speech; workspace check.
- Actual production event handling/dialogue hook/SpeechBubble fixture in a
  headless browser; progressive voice-sync prefixes must preserve paragraphs.
  Check existing speech lifecycle/ownership regressions and complete Web build.
- Rebuild Debug with versioned `scripts/deploy-debug.ps1 -NoRestart`, verify
  embedded UI and sync to repository Startup. Execute the same fixture against
  that exact artifact on a private Windows desktop, recording its hash/result.
- Task-only diff check, commit and push; update this record with results.

## Rollback and follow-up risk

Revert this task and rebuild/sync Debug to roll back. Each typed Companion beat
becomes a separate display segment with a newline; internal blank lines retain
model-selected paragraph boundaries. This does not fabricate paragraphs in old
already-flattened text or force the model to generate extra paragraphs. Preserve
Emoji/kaomoji behavior from the preceding repair. Synthetic executable evidence
cannot prove live-provider writing quality or perceived audio/font quality.

## Results

Implemented in the owning display/Companion assembly paths. Display line endings
and internal blank lines survive normalization, streamed beat joining, final
snapshot replacement, restrained filtering, and progressive voice-sync reveal.
Empty speech does not invent foreign-language paragraphs. Canonical beat speech
retains its original space joining; legacy transport chunks remain contiguous.

Verification ran on Windows with native Node/Cargo against the isolated tracked
`47a011e` source plus this task. Task source hashes matched the shared checkout.
Unfinished unrelated Stardust/package/Tauri changes were excluded from builds
and the commit. Evidence is retained under the ignored repository directory
`Data/Runtime/bubble-paragraphs-20261002/`.

- `cargo test -p elaina-core service::dialogue::reply_pipeline::normalize_chinese
  --lib`: 3 passed. The resulting test executable was immediately copied to
  `core-tests.exe` to keep later focused runs independent of shared-target
  recompilation. Its final-reply paragraph test passed; the same executable's
  decoration, Companion parser, live-event and TTS preflight filters passed
  9, 6, 1 and 3 tests respectively (23 focused Rust tests total).
- `node Web/scripts/check-companion-paragraphs.mjs`: 9 scenarios and 4 lossless
  splitter cases passed in headless Edge. The fixture executes the production
  event bridge, dialogue hook and SpeechBubble with synthetic transport. It
  checks pre-snapshot streamed paragraphs, final snapshots, Chinese/Japanese/
  English primary text, subtitles, voice-sync prefixes/completion, empty speech,
  unchanged canonical speech, legacy chunks, and actual primary/subtitle line
  geometry using production CSS.
- `node Web/scripts/check-companion-speech-ownership.mjs` passed. Full
  `npm --prefix Web run build` passed, including existing speech playback,
  ownership, release, Linux compatibility, core/settings and routing gates.
- `cargo check --workspace` passed. Versioned
  `scripts/deploy-debug.ps1 -NoRestart -SkipWeb` passed after the complete Web
  build, rebuilt the Debug client, verified output, and synchronized repository
  Startup without stopping a running user copy.
- `check-native-companion-layout.py` ran the same fixture against the exact
  deployed executable on a verified private Windows desktop. Native result:
  `passed:true`, 9 scenarios, 4 splitter cases, exit `0x0`. No foreground desktop
  interaction, external provider request or audible playback was performed.

Startup sync: `Startup/elaina-tauri-debug.exe` SHA-256
`BCB0EC245D7B56CE569AD21386CC6B0921CB29C0BEEC2ECFCEC98C08C416D730`
matches the rebuilt and native-tested artifact. Final source, Web assets and
test/executable hashes are recorded in `tested-source-manifest.json`.

Verification issues resolved: the initial browser CSS helper awaited an aborted
font import; injecting the same production CSS inline removed that fixture-only
failure. One initial unit expectation incorrectly assumed the existing double
horizontal-space policy removes all CJK spaces; the expectation was corrected
while preserving that policy. Existing Rust dead-code/test-import and Vite
chunk warnings remain. WebView printed a class-unregister warning during teardown
after the native fixture passed and exited successfully.

Remaining limits are the stated rollback/follow-up risks: old flattened content
cannot regain lost paragraph information; local synthetic evidence does not
measure live-model paragraph choices or perceived audio/font quality. No required
functional verification remains pending.

## Commit

Commit name: `fix(lumos): preserve speech bubble paragraph breaks`.
