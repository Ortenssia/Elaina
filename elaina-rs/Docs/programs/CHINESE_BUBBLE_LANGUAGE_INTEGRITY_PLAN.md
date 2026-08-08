# Chinese Bubble Language Integrity Repair Plan

Status: complete

## Objective

Keep the configured Chinese primary speech bubble independent from Japanese
speech synthesis. A malformed or incomplete model response must not be relabeled
and persisted as Chinese merely because Japanese text is available.

## Evidence and diagnosis

- `Config/setting.yaml` selects `display_primary_language: zh`, disables the
  subtitle, and independently selects `tts_speech_language: ja`.
- The latest persisted assistant turn stores the same Japanese-dominant text in
  both `zh_text` and `ja_text`, proving the wrong language reaches the backend
  compatibility field before the Web display chooses it.
- `parse_bilingual` copies untagged Japanese into both language fields and also
  copies a JA-only region into `zh_text`.
- `renderInteractionText` then performs a second `zh || ja` fallback for a
  Chinese primary bubble.
- The tracked character manifest omits `persona_sources`, so deprecated Persona
  discovery injects about 9 KB of ignored local prompt material into every
  planner and final request. One discovered YAML file contains the legacy
  `JA -> ZH` response protocol, conflicting with the typed runtime contract.

## Scope

1. Make Persona sidecars opt-in only: a missing or empty `persona_sources`
   declaration loads no sidecars, and remove deprecated directory discovery.
   Keep the tracked Elaina manifest explicit with `persona_sources: []`.
2. Keep missing language regions missing in the bilingual parser; never copy
   Japanese into the Chinese field.
3. Reject Japanese-dominant content found inside the Chinese display field.
4. Make the Web primary-language selector strict instead of silently falling
   back across languages.
5. Treat the fully parsed reply as the final authority, delay ZH streaming
   until its complete region passes the same language check, and let an empty
   authoritative snapshot clear earlier provisional text.
6. Filter already-persisted Japanese-contaminated assistant ZH fields when
   rebuilding short-term prompt history so old bad rows cannot keep teaching
   the model the wrong contract.
7. Add Rust and Web regression coverage for JA-only, untagged Japanese, normal
   bilingual replies, stale-turn snapshots, and Chinese-primary/Japanese-voice
   separation.

## Affected surfaces

- `Characters/Elaina/character.yaml`
- `elaina-rs/crates/core/src/infra/loader/character.rs`
- `elaina-rs/crates/core/src/service/dialogue/bilingual_parser.rs`
- `elaina-rs/crates/core/src/service/dialogue/prompt_builder.rs`
- `elaina-rs/crates/core/src/service/dialogue/service.rs`
- `elaina-rs/Web/src/Service/dialogue.ts`
- `elaina-rs/Web/src/Service/dialogueDisplayLanguage.ts`
- `elaina-rs/Web/src/Service/useCompanionDialogueStream.ts`
- `elaina-rs/Web/src/Service/useCompanionEventBridge.ts`
- `elaina-rs/Web/scripts/check-speech-playback-lifecycle.mjs`
- this planning record

## Compatibility and safety

- Japanese TTS remains enabled and continues to consume `ja_text`/`VOICE`.
- Correct bilingual responses render exactly as before.
- A malformed response with no Chinese region will no longer show Japanese in a
  bubble configured as Chinese. It may produce no primary bubble content rather
  than misrepresenting the language.
- Persona sidecars are now explicit-only. Manifests that omitted
  `persona_sources` no longer inherit arbitrary files from `Persona/`; this
  deliberately drops the deprecated compatibility path at the user's request.
  The canonical tracked `character.yaml` identity remains active.
- No wire format or persisted database schema changes are required.

## Verification plan

- Focused Rust parser tests, including Japanese-only and Japanese-dominant ZH.
- Web speech lifecycle check with strict primary-language assertions.
- Full Web build.
- Focused debug Rust build/test only; no release build.
- Debug Tauri build and `Startup/elaina-tauri-debug.exe` synchronization after
  all functional slices are complete.
- `git diff --check` and final clean-worktree check.

## Real-run plan

If a background-silent debug application smoke is practical after the final
debug build, submit one short Chinese turn and confirm the Chinese bubble and
Japanese TTS remain separate. If external model availability prevents a stable
smoke, rely on the deterministic parser/display tests and record the limitation.

## Startup sync plan

Sync only the debug executable after the final combined debug verification.
The release executable must not be built or replaced.

## Changed

- Declared `persona_sources: []` in the tracked Elaina manifest so deprecated
  Persona sidecars cannot inject a conflicting response protocol.
- Removed missing-field automatic Persona-directory discovery; only explicitly
  declared, validated sidecar paths can now enter a character prompt.
- Kept Japanese-only and untagged Japanese parser output out of the Chinese
  display field, and rejected conservatively detected Japanese-dominant ZH
  regions while preserving Chinese text with incidental kana.
- Made Web primary-language rendering strict while retaining independent
  Japanese speech selection, with regression assertions for both boundaries.
- Made validated full-response fields authoritative over provisional streaming
  text, and made semantic snapshots capable of clearing invalid text without
  allowing a stale or identity-less turn to overwrite the active one.
- Added Japanese grammar-marker detection for low-kana/high-kanji sentences and
  reuse it to omit polluted assistant ZH history while preserving the JA field.

## Results

- `cargo test -p elaina-core --lib -- --test-threads=1`: passed, 955
  passed / 7 ignored. The earlier parallel run's unrelated coding-agent
  worktree test passed when rerun alone; the deterministic single-thread full
  rerun is green.
- `cargo test -p elaina-core service::dialogue --lib --
  --test-threads=1`: passed, 106 tests.
- `npm --prefix Web run build`: passed, including TypeScript, protocol,
  speech-lifecycle, render-sync, release-gate, Linux, boundary, and Vite gates.
- `cargo build -p elaina-tauri`: passed in the debug profile. No release build
  was run.
- Synchronized `target/debug/elaina-tauri.exe` to
  `Startup/elaina-tauri-debug.exe`; both SHA-256 values were
  `7FDA707F088E25CC4F5248961D906C14FC3CB2D4844F46FDF97E8FC8412253AD`
  and the artifact size is 42,217,984 bytes.
- `start_elaina.bat --check`: passed against the synchronized debug artifact.
- `git diff --check`: passed. The batch launcher remains CRLF.
- A live GUI/provider turn was not run: it would open user-visible windows,
  call external paid services, and mutate the live memory database. Parser,
  history, semantic-snapshot, display, and lifecycle boundaries are covered by
  deterministic tests instead.

## Problems encountered

- The full core suite exposed an integration assertion coupled to implicit
  Persona-directory discovery. The user explicitly declined legacy
  preservation, so replace that compatibility assertion with missing-field
  opt-in safety coverage instead of restoring discovery.
- The first full Web build found that subtitle text is optional while the new
  visibility helper initially accepted only `string`; align the helper type
  with the existing optional subtitle contract and rerun the full gate.
- Final language review found that a kanji-heavy Japanese sentence can evade a
  simple kana/han ratio, and that the already-persisted bad row remains in
  short-term prompt history. Add grammar-marker coverage and filter the polluted
  ZH history field at prompt assembly rather than mutating user data in place.
- The same review found three terminal reveal branches still gated only on the
  primary string. Use the shared primary-or-subtitle visibility predicate so a
  supported subtitle-only result is revealed and receives a hide timer.

## Remaining risks

- A provider can still violate the response contract; this repair prevents
  cross-language relabeling but does not translate missing Chinese text.
- Japanese detection is intentionally conservative and heuristic. Existing
  polluted database rows were not deleted; they are filtered from both
  short-term and relevant-history prompt assembly so the repair is reversible.

## Commit

`fix(dialogue): restore fast language-safe replies`
