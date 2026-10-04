# Style-Bert Prosody Planning Plan

Status: complete.

Date: 2026-08-09.

## Scope

Replace the current Style-Bert fixed-size text chunking and fixed 180 ms WAV
concatenation with deterministic, punctuation-aware prosody segments. Keep the
existing provider, ordered playback, realtime beat pipeline, and public speech
event contracts unchanged.

## Affected Surfaces

- `crates/core/src/service/speech/tts_providers.rs`: derive bounded synthesis
  segments and pause durations from Japanese/Chinese/English punctuation, then
  issue the existing Style-Bert requests in source order.
- `crates/core/src/service/speech/tts_wav.rs`: combine compatible WAV payloads
  with an explicit per-segment silence schedule instead of one fixed silence.
- Focused unit tests for punctuation classes, long-clause fallback, request
  bounds, punctuation preservation, and variable WAV silence placement.

## Path And OS Compatibility Check

- No new filesystem paths, environment variables, subprocesses, platform APIs,
  provider endpoints, settings fields, serialized payloads, or capability IDs.
- The implementation is provider-local Rust and uses the existing portable WAV
  parser/combiner.
- Style-Bert remains the only affected provider; GPT-SoVITS keeps its existing
  chunking and fixed-silence behavior.

## Implementation Steps

1. Introduce a private `StyleBertProsodySegment` with text and deterministic
   `pause_after_ms`.
2. Split at terminal punctuation and ellipses, and at sufficiently substantial
   comma/semicolon/colon clauses; retain the existing hard character bound as a
   fallback without splitting every short phrase into a provider request. Cap
   one beat at eight provider segments by merging the weakest boundaries first.
3. Preserve punctuation in every request and assign stronger pauses to sentence
   endings than to clause boundaries. The final segment receives no internal
   trailing pause because beat-level `pauseAfterMs` remains authoritative after
   the complete WAV.
4. Center the existing outfit `pause_variation` control at its default `0.8`
   and use it as a bounded multiplier for deterministic silence as well as the
   existing Style-Bert SDP noise input. This makes the current user-facing
   pause control audibly meaningful without adding a settings schema.
5. Add a variable-silence WAV combiner and use it only for Style-Bert.
6. Add focused regression tests and verify the existing speech test surface.

## Verification

```text
cargo fmt --all -- --check
cargo test -p elaina-core style_bert_prosody -- --test-threads=1
cargo test -p elaina-core combine_wav_chunks_with_pauses -- --test-threads=1
cargo test -p elaina-core speech:: -- --test-threads=1
cargo check --workspace
cargo build -p elaina-tauri
git diff --check
node scripts/check-planning-record.mjs
```

## Real-Run Plan

- Run the provider smoke binary against the locally managed Style-Bert endpoint
  with a Japanese sample containing a comma, sentence ending, question, and
  ellipsis.
- Verify a valid WAV artifact and request ordering from structured logs. Audible
  naturalness remains a user acceptance item because background verification
  cannot judge perceived cadence.
- Run `start_elaina.bat --check` against the rebuilt Debug executable.

## Startup Sync Plan

- After the Debug Tauri build and checks pass, synchronize only
  `target/debug/elaina-tauri.exe` to the repository-root
  `Startup/elaina-tauri-debug.exe` and compare SHA-256 hashes.
- Do not build or modify any Release artifact.

## Rollback And Follow-Up Risks

- More synthesis segments can increase provider request count. Clause splitting
  is therefore gated by minimum spoken length and the existing hard length
  bound, and tests will lock the maximum behavior for representative text.
- Style-Bert may already render silence around punctuation. Explicit gaps are
  intentionally conservative and may require later perceptual tuning.
- Outfit `pause_variation` keeps its provider SDP-noise mapping and also scales
  deterministic gaps around its default `0.8`. Extreme configured values are
  bounded so they cannot produce zero-length or multi-second internal gaps.
- Beat-level `pauseAfterMs` remains model-selected and is applied after the
  combined WAV; this update only owns cadence inside one spoken beat.

## Results

Changed:

- Replaced Style-Bert's fixed-size/fixed-silence synthesis path with a private
  punctuation-aware prosody planner. Long clauses receive a short gap, sentence
  endings a medium gap, and questions, exclamations, and ellipses a stronger
  gap; short clauses remain in one request.
- Preserved the existing 90-character request bound and limited one spoken beat
  to eight provider requests by merging the weakest eligible boundaries first.
- Kept punctuation and closing quotes attached to the correct spoken segment,
  retained valid one-character sentences inside an otherwise speakable turn,
  and left the final internal pause at zero so Web beat-level `pauseAfterMs`
  remains the only post-utterance pause.
- Made the existing outfit `pause_variation` setting scale deterministic gaps
  around its `0.8` default, while preserving its current Style-Bert `noisew`
  request mapping.
- Added a checked WAV combiner with one pause duration per synthesized segment;
  the GPT-SoVITS path and public speech/event contracts are unchanged.

Verified:

- `cargo fmt --all -- --check`: passed.
- `cargo test -p elaina-core style_bert_prosody -- --test-threads=1`: 6 passed.
- `cargo test -p elaina-core combine_wav_chunks_with_pauses -- --test-threads=1`:
  2 passed.
- `cargo test -p elaina-core speech:: -- --test-threads=1`: 76 passed.
- `cargo check --workspace`: passed in the Debug profile.
- `cargo build -p elaina-tauri`: passed in the Debug profile.
- `git diff --check`: passed; Git reported only the repository's existing
  LF-to-CRLF checkout warning.

Real-run result:

- The provider smoke ran against `style-bert-vits2-jpextra` with the configured
  Elaina model and a Japanese sample containing a long comma clause, question,
  ellipsis, and sentence ending.
- Style-Bert logs show the intended source order as three semantic synthesis
  requests: the long clause, the question plus ellipsis, then the closing
  sentence. The smoke utility's appended numeric cache-buster formed a fourth
  request after those three.
- The provider produced a valid 1,165,626-byte WAV with SHA-256
  `39CB848B332D58437FC7A3B5E466EF770C37AC039ABF212C06A45B3F3CAE898C` and
  wrote `tts-provider-smoke-v1` evidence.
- `start_elaina.bat --check` passed with valid project root, Debug executable,
  social connector environment, and launcher paths.
- Perceived cadence was not judged by background automation and remains a user
  listening acceptance item.

Startup sync result: synchronized only the Debug executable. Source and
`Startup/elaina-tauri-debug.exe` are both 43,470,336 bytes with SHA-256
`9DDD98FEF4FE1A8AB1D4362958BAFA32550A4AF18924FB4B5615E221DB6A30EA`.
No Release build or artifact was created or modified.

Problems encountered:

- The first focused compile required one explicit vector type annotation.
- Initial assertions exposed and corrected three test assumptions: valid short
  sentences must not be dropped after splitting, a closing quote belongs to the
  immediately preceding sentence rather than an earlier sentence, and the high
  pause multiplier follows the bounded scale.
- The smoke produced its WAV and evidence but did not exit because its managed
  Python children retained the command output handle. The test was bounded and
  the two exact processes started at the smoke timestamp were stopped and
  verified absent; no unrelated process was targeted.

Remaining risks/follow-up:

- Cold CPU inference was substantially slower than the earlier warm service
  logs, and semantic splitting necessarily performs more inference calls for a
  multi-sentence beat. Normal companion output is already constrained to short
  beats, and the eight-segment cap bounds violations, but end-to-end perceived
  latency should be watched during listening acceptance.
- The current Elaina Style-Bert model exposes only `Neutral`, so mood requests
  such as `Happy` still degrade to `Neutral`; deterministic pauses improve
  cadence but cannot restore missing model style vectors.
- The fixed pause classes are deliberately conservative. Future tuning should
  use captured listening examples rather than increasing SDP noise blindly.

Commit: `fix(tts): add deterministic Style-Bert prosody`.
