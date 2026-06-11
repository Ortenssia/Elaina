# TTS Complete Utterance Fix Plan

## Purpose

Fix the dialogue-to-TTS handoff so speech synthesis receives the complete final
utterance instead of a partial streaming fragment. This update also records the
current limitation that text streaming is display-oriented and not yet paced by
speech playback.

## Scope

- Make the backend final voice text authoritative after the full dialogue buffer
  is available.
- Prevent the frontend from starting TTS from a partial stream result before the
  final voice-text semantic event has a reasonable chance to arrive.
- Add regression coverage for multi-sentence voice text.
- Record verification, real-run result, and remaining risks after implementation.

Out of scope for this update:

- Rebuilding the whole dialogue streaming UX around audio-paced text reveal.
- Changing external TTS provider APIs or adding provider-level chunk synthesis
  for GPT-SoVITS/CosyVoice.
- Changing cache path policy or OS-specific process management.

## Affected Surfaces

- `crates/core/src/service/dialogue/service.rs`
- `Web/src/Service/useCompanionEventBridge.ts`
- Relevant Rust tests for dialogue parsing/final voice text.
- Build/run verification for the Tauri app.

## Path/OS Compatibility Check

- No production path constants will be added.
- No Windows-only path separators, drive letters, usernames, or absolute
  workspace paths will be introduced.
- The change is event/text orchestration only; platform-specific TTS process
  startup remains behind existing service lifecycle code.

## Implementation Steps

1. Backend finalization:
   - After stream completion, parse the complete raw buffer.
   - Prefer parsed full `ja_text` for `display_ja`, `ja_text`, and `voice_text`
     when it is speakable and at least as complete as the streaming accumulator.
   - Keep existing fallback behavior for empty or punctuation-only JA.
2. Frontend event bridge:
   - Replace the fixed short `streamFinished` TTS trigger with a small pending
     state that waits for `voice_text_ready`.
   - Fall back to `finishDialogueTurn(true)` only after a longer timeout if no
     voice text arrives.
   - Accept a late `voice_text_ready` while the dialogue turn is still pending.
3. Tests:
   - Add coverage for a stream where the first JA sentence is emitted early and
     the final parsed buffer contains additional JA text.
   - Keep the test focused on final voice-text completeness rather than provider
     synthesis.
4. Verification:
   - Run targeted Rust tests for dialogue parsing/finalization.
   - Run the applicable frontend build/check.
   - Run `cargo check --workspace`.
   - Build the Tauri app.
   - Start the app locally and record whether the functional voice path can be
     exercised with available TTS services.

## Verification

Planned commands:

```text
cargo test -p elaina-core bilingual_parser -- --test-threads=1
npm --prefix Web run build
cargo check --workspace
cargo tauri build
```

Real-run plan:

```text
Start the built or development Tauri app locally, send a multi-sentence reply
scenario, and verify whether the speech request uses the complete final
voice_text. If external TTS services are unavailable, record the service
availability blocker and verify the event/text handoff as far as local runtime
state allows.
```

## Rollback/Follow-up Risks

- If the model output has malformed bilingual markers, full-buffer reparsing may
  choose text that differs from the progressive display. Tests should pin the
  expected precedence.
- If `voice_text_ready` is never emitted, the frontend must still finish the turn
  through timeout fallback.
- True audio-paced streaming remains a separate product design. The current UI
  may still render text faster than speech, even after the final TTS text is
  complete.

## Result Record

Changed:

- Backend streaming finalization now reparses the complete dialogue buffer and
  selects the complete final JA text for `display_ja`, `ja_text`, and
  `voice_text` when it is speakable and at least as complete as the streaming
  accumulator.
- Frontend event handling now waits for `voice_text_ready` after
  `streamFinished`, accepts a voice-text event that arrives before stream finish,
  and falls back to stream text only after a timeout.
- Added regression tests for final voice-text selection when the stream has only
  the first sentence and the final parse contains a longer utterance.

Verified:

- `cargo test -p elaina-core final_stream_voice_text -- --test-threads=1`
  passed: 2 passed.
- `cargo test -p elaina-core bilingual_parser -- --test-threads=1` passed:
  10 passed.
- `npm --prefix Web run build` passed after the final frontend event-bridge
  adjustment, including protocol, window-shell, release-gate,
  linux-compatibility, and core-boundary checks.
- `cargo check --workspace` passed.
- `cargo tauri build` passed after the final frontend adjustment and produced:
  - `target/release/elaina-tauri.exe`
  - `target/release/bundle/msi/elaina-rs_0.1.0_x64_en-US.msi`
  - `target/release/bundle/nsis/elaina-rs_0.1.0_x64-setup.exe`

Real-run result:

- Started the rebuilt Tauri app from `target/release/elaina-tauri.exe`; process
  `elaina-tauri` pid `41948` stayed running and responding.
- After app startup, Style-Bert on `127.0.0.1:5000` was online.
- Direct local Style-Bert multi-sentence request returned HTTP 200,
  `audio/wav`, 406572 bytes.
- GPT-SoVITS ports `9880` and `9881` were not online during verification.

Problems encountered:

- Existing ignored soak test
  `cargo test -p elaina-core soak_tts_style_bert_synthesis -- --ignored --nocapture --test-threads=1`
  failed before synthesis because the test dispatches to target object
  `capability.speech_synthesis`, which is not registered in the current runtime
  bootstrap path.
- Build/check output still reports existing incremental-cache hard-link fallback
  warnings and existing Vite chunk/dynamic-import warnings.

Remaining risks/follow-up:

- This update fixes complete final text handoff, but text display is still not
  paced by actual speech playback. Audio-paced dialogue reveal should be planned
  separately around sentence/chunk playback state.
- The full UI dialogue-to-TTS path was app-start verified, but not fully
  interacted through a live chat turn in this automation pass.
- Provider-level chunking for GPT-SoVITS/CosyVoice remains unchanged.

Commit:

- Planned commit subject: `fix: complete dialogue tts voice text`.
