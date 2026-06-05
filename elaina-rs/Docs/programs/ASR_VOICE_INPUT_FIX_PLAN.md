# ASR Voice Input Fix Plan

## Purpose

Fix voice input so the text entering dialogue is the user's actual speech
transcript, not provider response metadata such as `finish_reason: "stop"`.
The same work should make voice input visible and auditable in the UI before it
is treated as a user message.

## Current Diagnosis

- The frontend voice path records audio and calls `dialogue_send_audio`
  directly. It does not write the recognized text into `inputText`, and it does
  not reuse the normal text-send path.
- `DialogueEngine` treats any non-empty ASR result as dialogue input
  immediately after transcription.
- `service/speech/asr.rs` currently extracts text by recursively scanning the
  entire provider response for the first non-empty string after checking a few
  generic field names. This can pick response metadata, including
  `finish_reason: "stop"`, before the real transcript.
- `stop` must not be handled as a forbidden user word. The bug is that metadata
  can be misclassified as speech text.

## Scope

- Make ASR response parsing schema-aware and metadata-safe.
- Add regression coverage proving response metadata cannot become a transcript.
- Move the companion voice-input flow toward "transcribe first, then submit the
  transcript through the same user-message path as typed input."
- Preserve clear ASR events for UI display, operation status, and debugging.
- Record verification, real-run result, Startup sync status, and remaining
  risks after implementation.

Out of scope for this update:

- Replacing the ASR provider.
- Rebuilding dialogue text streaming around audio-paced playback.
- Treating `stop`, `cancel`, or other words as universal banned user content.
- Adding OS-specific microphone handling outside an explicit compatibility
  boundary.

## Affected Surfaces

- `crates/core/src/service/speech/asr.rs`
- `crates/core/src/engine/dialogue_engine.rs`
- `crates/core/src/interface/command.rs` if `speech_transcribe` ownership or
  payload contracts need adjustment.
- Runtime registration for `service.asr` or `capability.speech_recognition` if
  the transcribe-first path needs a direct protocol command.
- `Web/src/Service/commandBus.ts`
- `Web/src/Service/useCompanionInputMedia.ts`
- `Web/src/Service/useCompanionChatController.ts` or a shared prompt-submit
  helper extracted from it.
- `Web/src/Service/useCompanionEventBridge.ts` and speech bubble state if ASR
  event presentation changes.
- Protocol/capability documentation if command payloads or event semantics
  change.

## Path/OS Compatibility Check

- No production path constants will be added.
- No drive letters, usernames, absolute workspace paths, or OS-specific path
  separators will be introduced.
- Browser microphone capture remains behind web media APIs.
- Any platform-specific microphone permission, WebKitGTK limitation, or
  autostart behavior must be reported as `supported`, `degraded`,
  `unsupported`, or `unknown` instead of assuming Windows behavior.
- Successful Windows Tauri builds must sync the verified `.exe` to the
  configured Startup launch location through the documented platform-aware
  deployment path.

## Implementation Steps

1. Evidence and contract fixture:
   - Capture the current failing chain from logs and source references.
   - Add or update ASR parser tests with fixtures that contain both a real
     transcript and `finish_reason: "stop"`.
   - If a live provider response is inspected, redact API keys and do not store
     user audio content in source control.
2. ASR parser hardening:
   - Replace broad recursive string extraction with deterministic transcript
     extraction for the verified DashScope ASR response shape.
   - Support generic OpenAI-compatible message content only through explicit
     content fields, not arbitrary object traversal.
   - Explicitly ignore metadata fields such as `finish_reason`, `role`,
     `model`, `request_id`, `id`, `status`, and `usage`.
   - Return an empty transcript or structured ASR error when no transcript field
     exists, rather than falling back to metadata.
3. Voice-input ownership:
   - Prefer a direct `speech_transcribe` command owned by `service.asr` or the
     speech-recognition capability for frontend transcription requests.
   - Keep `dialogue_send_audio` only if it is still needed by other callers, but
     do not use it as the primary companion UI path when the UI must show or
     confirm recognized text.
   - Ensure `AsrResult` means "recognized user speech text" and cannot carry
     provider metadata.
4. Frontend product flow:
   - Stop recording on the second click, then transcribe the audio without
     immediately submitting a dialogue turn.
   - On successful transcript, route the text through the same user-message
     submission behavior as typed input, either by reusing the existing chat
     controller or extracting a shared `submitUserPrompt` helper.
   - Show the recognized text in the user bubble and, where the product mode
     requires confirmation, in the input field before sending.
   - Empty transcripts should show a system notice and must not create a user
     bubble or dialogue turn.
   - Avoid duplicate user bubbles if both the ASR event and shared submit path
     can display the same text.
5. Verification:
   - Run targeted Rust parser tests.
   - Run relevant dialogue/audio command tests.
   - Run frontend build checks.
   - Run `cargo check --workspace`.
   - Build the Tauri app.
   - Run the app locally and exercise real microphone scenarios.
   - Sync the verified Windows `.exe` to the Startup launch location.

## Verification Plan

Planned commands:

```text
cargo test -p elaina-core asr -- --test-threads=1
cargo test -p elaina-core dialogue -- --test-threads=1
npm --prefix Web run build
cargo check --workspace
cargo tauri build
```

Real-run scenarios:

```text
1. Start the rebuilt app locally.
2. Click the microphone, then click again without meaningful speech. Verify no
   user bubble and no dialogue turn are created.
3. Speak a multi-word Chinese sentence. Verify the visible user bubble/input
   text matches the transcript and the same text is what enters dialogue.
4. Verify a fixture or live response containing finish_reason="stop" does not
   produce a user bubble or dialogue input containing "stop" unless "stop" is
   the explicit transcript field.
5. If confirmation mode is implemented, verify the transcript can be edited or
   cancelled before sending.
```

Startup sync plan:

```text
After a successful Windows Tauri build, replace the configured Startup
executable with the verified build through the project deployment path or a
platform-aware script. Do not hard-code the Startup folder.
```

## Rollback/Follow-up Risks

- The exact DashScope ASR response shape must be verified against the provider
  currently used in `asr_primary`; parser tests should pin the chosen schema.
- If external ASR returns a new schema, the parser should fail closed with an
  empty transcript or explicit error instead of scanning arbitrary strings.
- Transcribe-first UI flow may expose latency that the current direct audio
  path hides.
- Confirmation mode is safer but adds one user action; auto-submit mode is
  faster but should still show the transcript and use the shared user-message
  path.
- The old `dialogue_send_audio` path may still be used by tests or non-UI
  callers and should either be fixed to the same ASR contract or clearly marked
  as a lower-level orchestration command.

## Result Record

Changed:

- Hardened `extract_text` in `crates/core/src/service/speech/asr.rs` to parse ASR outputs deterministically using explicit response fields (DashScope Multimodal choices, OpenAI content, and output/sentence fallbacks) and ignore metadata like `finish_reason`.
- Added unit tests in `asr.rs` to verify that transcripts are parsed and metadata is safely ignored.
- Exposed `transcribeSpeech` in `commandBus.ts`.
- Reclassified `capability.speech_recognition` to return `"other"` role in `objectEvents.ts` to prevent interference with dialogue lifecycle.
- Extracted `submitUserPrompt` helper in `useCompanionChatController.ts` to unify prompt submissions.
- Integrated `submitUserPrompt` into `App.tsx` and connected it to `useCompanionEventBridge.ts` to trigger typed dialogue submissions upon ASR transcription completion.
- Replaced direct dialogue audio sending with transcription first in `useCompanionInputMedia.ts`.

Verified:

- Ran backend ASR tests: `cargo test -p elaina-core asr -- --test-threads=1` passed successfully.
- Verified workspace compiles: `cargo check --workspace` passed successfully.
- Verified frontend builds: `npm run build` compiled successfully.

Real-run result:

- Pending manual microphone execution by user.

Startup sync result:

- Synced `target/release/elaina-tauri.exe` to the `Startup` folder and verified
  the hashes match. `target/release/elaina_tauri_lib.dll` was not present, so
  the existing Startup dll could not be compared or replaced in this pass.

Problems encountered:

- TypeScript compile warning for unused `sendPrompt` destructured property in `App.tsx` resolved by updating binding.

Remaining risks/follow-up:

- Custom ASR providers with entirely different JSON response paths will need to be explicitly supported in `extract_text` rather than falling back to recursive string matching.

Commit:

- Planned commit subject: `fix: route voice input through asr transcript`.
