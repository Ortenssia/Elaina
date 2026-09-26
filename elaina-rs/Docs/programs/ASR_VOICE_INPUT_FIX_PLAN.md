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

## 2026-09-26: Voice-input and companion regression repair

Status: Completed. Reopened and repaired the reported regressions.

Scope and evidence:

- The screenshot's ASR failure is a hard-coded non-DashScope rejection before
  any network request. Implement the configured provider protocol, preserving
  the selected model, credentials, endpoint and timeout. Support Gemini native
  audio and compatible audio input/transcription as appropriate; do not silently
  substitute models or claim every text model supports audio.
- Remove the duplicate recording-start system notice while retaining the
  existing recording badge and companion response.
- Restore the startup avatar in small windows. Keep the central quick-entry
  star and a non-scrolling layout; avoid clipping the opening quote mid-line.
- Prioritize the new layout-entry freeze report. Reproduce native resize/DPI
  transitions in a hidden real Tauri/WebView window, inspect coordinate and
  pending-operation behavior, and repair the identified issue. Keep character
  alpha hit testing and layout-only zoom. Add bounded transition failure recovery.

Affected surfaces: companion desktop geometry and entry state, loading UI,
voice input hook, ASR provider dispatch/parser, focused browser/provider tests,
and a Debug-only hidden native layout harness where required.

Compatibility and security: use existing Tauri abstractions for geometry and
configured provider protocols for audio. Derive fixture/evidence paths from
runtime inputs. Never print keys or send private user recordings in tests.
Use synthetic fixture audio for authorized live route checks if credentials
and provider support are available. Keep unsupported protocol errors explicit.

Verification: targeted loopback HTTP ASR request/response tests, production UI
browser fixtures, hidden real Tauri geometry/event-loop acceptance, full Web
build, workspace check and Debug app build. Keep native-vs-mocked evidence
separate. Preserve unrelated local edits using a new baseline before staging.

Startup sync: deploy only the final verified Debug executable into repository
Startup with SHA-256 comparison and recoverable rename; do not kill the user's
running app or change Release. Update this record with results and commit names.

Risks: a UI timeout does not cancel an outstanding native mutation; avoid
claiming rollback until native state is known. Provider audio capabilities and
wire protocols differ even for models with similar names. Provider errors must
retain actionable status without exposing request credentials or raw audio.

Additional scope before implementation: recover previously persisted off-screen
widgets and scene positions against the settled visible viewport at startup,
after display changes and when locking layout. Preserve valid positions, persist
repairs, and verify a remount. Do not constrain individual layout dragging to
the old normal-window rectangle. The native fixture must verify its actual
private Windows desktop identity, not rely on an environment assertion alone.

Native diagnosis extends the coordinate contract: the actual WebView CSS pixel
ratio can remain 1.5 while the window monitor scale is 2.0. Send an optional
validated CSS pixel ratio with renderer hit-region updates and use the client
origin for pointer conversion; retain native-scale fallback for older clients.
Verify conversion and visible monitor rectangles, including nonrectangular
virtual-desktop gaps.

### Repair results

Changed:

- Restored the loading avatar at compact sizes, removed quote height clipping,
  and removed the duplicate recording-start system notice. Central-star entry
  and the non-scrolling startup presentation remain covered by browser checks.
- Corrected physical outer/client origins across DPI boundaries, reconciled
  settled resize events, and used the WebView's actual CSS pixel ratio when
  rebasing the scene and converting pointer coordinates. Native monitor scale
  was 2.0 while WebView DPR remained 1.5; the old hit-test conversion could
  therefore make visible controls unclickable.
- Recovered ordinary persisted off-screen offsets, including an off-screen
  whole-scene position, at startup, resize and layout lock. Repairs preserve
  placements fully covered by real monitor rectangles and avoid desktop gaps.
  Native transitions are serialized, native geometry convergence is bounded,
  and a delayed request produces a visible status without pretending to cancel
  an outstanding native operation.
- Added Gemini native inline audio, compatible input_audio chat requests and
  dedicated multipart transcription requests. Preserve configured model and
  timeout, redact provider errors, and exclude Gemini thought parts from text.

Verified:

- Full Web build and existing build gates passed. Headless production-component
  loading fixtures passed at three window sizes, checking visible loaded avatar,
  no scrolling, central-star entry, readiness and cleanup. Companion browser
  fixture passed character alpha input, layout-only zoom, desktop expansion,
  gesture cancellation, Escape, persistence and native-rejection scenarios.
- Workspace cargo check passed. Six ASR loopback/parser tests passed, covering
  native Gemini auth/model/payload, compatible audio, binary multipart framing,
  actionable redacted errors, disabled routes and metadata-safe extraction.
- The hidden real-Tauri fixture ran on a verified private Windows desktop,
  without switching the user's desktop. Two real monitors (2560x1600 at 200%,
  2560x1440 at 150%, left monitor origin -2560) reproduced the client-origin
  mismatch. The fixed fixture expanded to 5120x1600 physical pixels, entered
  and saved layout, retained event-loop responsiveness, recovered corrupted
  offsets/scene position inside actual monitors and preserved repairs on remount.
- A synthetic local SAPI WAV (no user recording) was sent through the actual
  configured Ortensia endpoint. Selected gpt-6-luna-xhigh reached upstream but
  returned HTTP 500 wrapping upstream 400: Audio input is not available.
- A separate in-memory probe of catalog-listed gemini-3-flash-preview through
  the same endpoint succeeded in 7.46 seconds: Hello Elena. This is a speech
  recognition test. The synthetic source said Elaina; this spelling variation
  is retained as a quality observation. Saved ASR settings were not changed.

Evidence: Data/Runtime/input-layout-repair-20260926/ (ignored local artifacts).
Final verification and deployment:

- Final Web production build and companion regression replay passed. Three
  native pointer-capture tests passed, including mixed-DPI CSS conversion;
  six ASR tests passed and the manual live-provider test is ignored by default.
- Final Debug app build passed. Replayed the complete private-desktop layout
  and corrupt-layout recovery fixture against both target/debug/elaina-tauri.exe
  and the exact deployed Startup/elaina-tauri-debug.exe; both returned passed.
- Startup SHA-256 matches the built executable:
  1250590e7f354fbc2110b9da9b9cc0ab5be9a3755a24b7772c404d891bc86337.
  Previous Debug executable retained as
  Startup/elaina-tauri-debug.pre-input-repair-20260926-193616.exe.
  Release and saved model configuration were not changed; no user process was
  terminated. Deployment metadata and test logs are in the evidence directory.
- Build includes the existing workspace state. The commit stages only this
  repair's changes using a pre-edit baseline and preserves unrelated edits.

Problems encountered: adding reqwest multipart pulled an uncached dependency
and encountered a Windows TLS registry-fetch failure. The repair instead uses
an explicit binary multipart body covered by a loopback framing test, with no
Cargo dependency/lock changes. The native harness scaffold handled Escape as
window-close; native acceptance uses Save, while Escape remains covered in the
companion browser fixture. Existing unrelated compiler warnings and a WebView
cleanup warning remain; builds and owned native processes exited successfully.

Remaining limits: synthetic provider audio does not certify microphone capture
or general transcription quality. Gemini native transport has loopback coverage;
the live successful route is compatible chat audio. Private-desktop native tests
exercise production UI components/native geometry with fixture character data,
not a foreground full conversation. Unsupported provider protocols remain
explicitly rejected; native mutation cancellation is not claimed.

Commit: `fix: recover companion layout and restore voice input`.
