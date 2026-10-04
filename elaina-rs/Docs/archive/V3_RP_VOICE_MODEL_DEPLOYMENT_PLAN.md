# V3-RP Final Voice Deployment


## Follow-up: User-requested Debug Startup refresh

Status: Complete (2026-09-26). The user requests rebuilding the current
application and syncing the project Startup deployment after the frontend audit.
This is an explicit transition from read-only diagnosis to build/deployment.

Scope: rebuild the current workspace Web assets and Windows Debug application,
plus its manual voice launcher. Preserve the current production text policy,
weights and runtime settings. The punctuation-free external-pause experiment
remains an evaluation artifact; this refresh does not implement that policy.
Preserve all pre-existing uncommitted work and record the built working-tree
identity instead of claiming a clean-commit build.

Affected surfaces: this record, generated Web/dist and target artifacts, local
build evidence, Startup/elaina-tauri-debug.exe and tts_service_launcher.exe,
and the existing voice-launcher deployment script's two batch entry points.
Compatibility: use the available native Windows Node/Rust tools from WSL;
derive project paths from the working directory. Deploy only to repository
Startup, retaining the Release executable and unrelated running processes.

Implementation: capture existing artifact hashes and repository state; run the
full Web build before Cargo so the executable embeds fresh assets; build the
Debug app and launcher. Use the existing voice-launcher deployment helper,
copy the Debug application, and compare source/destination SHA-256 values.

Verification/real-run plan: execute the exact built and/or deployed app's
background native smoke entry points to check embedded UI/audio behavior;
verify the deployed launcher resolves the configured ONNX command. Observe
exit codes and logs, with bounded process lifetimes and ownership-aware cleanup.
Startup sync: verify both deployed hashes and the Debug batch target. Retain
previous artifacts for rollback before replacement. If a build/check fails,
repair a concrete build blocker within scope or report the failure; do not
replace a working deployment with an unverified build.

Risks: existing unrelated working-tree edits are included in the requested
current-workspace build; this verification cannot establish every product
feature or perceptual TTS quality. No new training or model export is required.
Commit name: `docs(tts): refresh verified Debug Startup deployment`.

Results (evidence: `Voice/Artifacts/sbv2-rp/2026-09-26-startup-refresh`):

- Full native Windows `npm.cmd --prefix elaina-rs/Web run build` passed,
  including TypeScript and its protocol/UI/lifecycle/release/boundary checks.
  Web/dist/index.html was regenerated at 13:16:48 Asia/Taipei. Vite finished
  successfully with its existing mixed static/dynamic import warnings.
- Windows `cargo build --locked -p elaina-tauri -p elaina-core --bin
  elaina-tauri --bin tts_service_launcher` passed in 1m24s after the Web
  build. Only generated build/deployment outputs and this record changed
  through this task; pre-existing source edits remain uncommitted.
- The built app's `--settings-window-smoke` passed: native ownership, hidden
  windows, real provider form submission and acknowledged closure. Its
  `--audio-identity-smoke` also passed: an actual hidden WebView2 zero-gain
  audio session received the expected identity without changing volume or
  four foreign sessions. Both processes exited zero. A Chromium class-
  unregister warning appeared during settings-fixture cleanup; the fixture
  still returned all success assertions and exited normally.
- Backed up the previous Debug app, voice launcher and two voice batch entry
  points under the evidence directory's rollback folder. Used the existing
  `deploy_startup.py` helper and synchronized the fresh app to repository
  Startup. The Release executable and runtime-settings.json SHA-256 values
  remain unchanged. The Debug batch still selects elaina-tauri-debug.exe.
- Source and Startup SHA-256 values match for the Debug app:
  `c3ebb4d1e4ba028a4265bb699f2941f432e79a8eb4a0fe5fc5f1e919941adcfa`;
  and the voice launcher:
  `1f7a35a2b3fee979e3a43d4270a8bd59caf25337f03ef9cc11ae30fd2294c6e3`.
- Executed `--audio-identity-smoke` on Startup/elaina-tauri-debug.exe itself;
  it passed with its icon path resolving to that deployed executable. The
  deployed voice launcher's `--print-command` exited zero and resolved the
  ONNX environment/server with port 5000 and WebUI enabled.

Problems resolved: the first PowerShell build wrapper returned without output
or a fresh dist, so it was not accepted as a build; the native Windows Python
subprocess route completed the actual build and recorded exit/time evidence.
The first deployment audit tried to parse the launcher's entire mixed log/JSON
stdout as JSON. Its rollback restored all four previous files and was hash-
verified. Retried with JSON-line parsing, retained raw logs, and completed the
sync and deployed-artifact verification. Production launcher code was unchanged.

Startup sync: complete at 13:20 Asia/Taipei. Smoke processes exited, and only
task-owned fixture children were eligible for cleanup. Existing user processes
were not stopped. No persistent app window or voice service was launched.

Remaining limits: these checks validate the build, embedded settings UI and
Windows audio identity, not a full live dialogue or new perceptual TTS quality.
The production punctuation policy is unchanged; punctuation-free whole-sentence
synthesis with external pauses remains an evaluation candidate. Rollback copies
are retained. Commit: `docs(tts): refresh verified Debug Startup deployment`.

## Follow-up: Torch versus ONNX punctuation artifact audit

Status: Complete (2026-09-26). The user asks whether ONNX causes the reported
metallic artifacts around punctuation. Prior three-text parity checks did not
cover the exact reported ellipsis/question inputs, so do not exclude that cause
from the old acceptance record alone.

Scope: compare the same final checkpoint through native Torch, the installed
unsimplified baseline ONNX graph, and the currently selected accelerated ONNX
graph. Use the four original dialogue beats, the fourth without its ellipsis,
and the punctuation-free fourth beat. Keep Neutral, length and deterministic
noise/duration settings identical. Preserve existing app settings and models.

Affected surfaces: this record and root-derived local evidence scripts, feature
arrays, WAVs and a listening page. Torch runs in the existing WSL CUDA environment;
ONNX runs in the deployed Windows environment on the same RTX 4070 Laptop GPU.
Execute GPU jobs sequentially and record software/profile identities and hashes.

Verification: compare actual phoneme/tone/language IDs, BERT features, waveform
lengths, correlation, global SNR, first-half-second error and worst active-window
error. Confirm current-ONNX WAV reproduction of the user's existing fixtures.
If disagreement appears, isolate frontend versus acoustic graph with shared
input tensors before attributing the cause. Preserve direct listening pairs.

Risks: deterministic parity applies to these inputs and settings, not all
stochastic runs or unseen text. Close waveforms do not prove pleasing audio;
they can show that both backends reproduce the same defect. Historical rejected
onnxsim artifacts must not be selected or redeployed. No production source or
Startup changes are planned for this diagnostic comparison.

Commit name: `docs(tts): verify punctuation audio across Torch and ONNX`.


Results (artifacts: `Voice/Artifacts/sbv2-rp/2026-09-26-punctuation-backends`):

- Generated all six exact inputs through native Torch 2.14.0+cu130 in WSL
  (Python 3.12.13, GPU FP32), baseline ONNX and current spatial-fp32 ONNX
  in Windows (Python 3.12.6, ORT 1.23.2, CUDA provider) on the same RTX 4070
  Laptop. Both ONNX runs selected balanced mode. Settings request performance,
  but current runtime validation rejects that mode as missing/incompatible;
  the current graph remains the accepted spatial-fp32 graph. The three paths
  share checkpoint/config/style SHA-256
  identities. The acoustic checkpoint SHA-256 is
  `b6138da80176aceb408b121587eb9a67bf9fc68295a658f09a052f9fe9f67d93`.
- All twelve Torch-to-ONNX comparisons have identical phone/tone/language
  IDs and sample counts. BERT maximum absolute error is at most 6.152e-5;
  waveform correlation is at least 0.9999999927. Global waveform SNR is
  78.42-85.54 dB and maximum int16 sample error is at most 8/32768.
- For the reported original fourth beat, baseline/current ONNX SNR is
  83.24/82.49 dB. In the first 500 ms, maximum sample error is only 1/32768
  for both, with SNR 85.85/84.77 dB. Current ONNX's worst active 500 ms
  window for that beat is 75.66 dB. This checks local differences as well
  as full-waveform averages; it does not measure perceived sound quality.
- Current ONNX reproduced all six previous WAV fixtures byte for byte.
  The original marks are preserved in the first four cases; the other two
  remove the fourth beat's leading ellipsis or all punctuation respectively.
  `comparison.json` stores every metric, software/provider configuration,
  graph/data hashes and fixture-reproduction result. `index.html` places
  the original fourth beat first with three direct listening alternatives.
- The WSL diagnostic environment initially lacked FastAPI and the current
  Japanese normalizer dependencies. Installed FastAPI 0.115.6 (Starlette
  0.41.3, AnyIO 4.15.1), the existing local e2k 0.6.2 wheel and jaconv 0.5.0;
  native synthesis then completed. No production environment was changed.
- The first baseline run completed synthesis but failed its final no-Torch
  guard because the diagnostic output directory named `torch` was visible
  as an empty Python namespace package. Confirmed via `find_spec`, renamed
  that evidence directory to `pytorch`, and reran baseline successfully.
  Both final ONNX runs completed with no Torch module imported. This was
  a diagnostic-script issue, not a production inference change.

Conclusion: the reported deterministic fixtures are near-identical through
native Torch and both ONNX graphs, including the problematic opening. Evidence
does not support ONNX conversion/acceleration as the main cause of this reported
artifact. Shared frontend conditioning and learned acoustic behavior remain
candidates; this comparison cannot separate those causes or prove pleasant
prosody. Do not generalize to untested stochastic settings, models or text.
The historical rejected simplified export remains unused.

Startup sync: not applicable. No production source, selected model, runtime
settings or Startup binaries changed. The punctuation-free whole-sentence
route with external pauses remains a listening candidate, not a new default.

## Follow-up: Punctuation-free acoustic input alternatives

Status: Complete (2026-09-26). The user reports residual metallic artifacts
around ordinary punctuation and asks for a replacement for punctuation in TTS
input. Displayed dialogue must retain its original text.

Scope: build an executable listening comparison using the existing four beats
and final model. Compare the accepted decorative-punctuation repair with (1)
punctuation-free continuous synthesis and (2) punctuation-free whole-sentence
synthesis with external PCM silence. Do not split at every comma or isolate the
short opening `で`. Sentence boundaries are interpreted before removing marks.

Affected surfaces: this planning record and local comparison scripts, WAV files,
input/phone traces and listening HTML. This is a concrete candidate evaluation,
not automatic selection of a new production default. Preserve existing audio.
Use root-derived paths and the deployed Windows ONNX environment; no engine,
weights, service settings, or production source changes are needed for this
comparison. Keep model settings identical across variants.

Verification: execute both routes through the real frontend and acoustic model;
assert that generated phones contain no punctuation tokens, retain vowel-length
marks and verify each inserted pause's frame count. Match the baseline WAVs to
the prior experiment, check finite/nonempty audio, and label pauses explicitly.
Use whole-sentence segmentation to avoid the previous comma-fragmentation bug.
Retain the original four-beat boundaries and 300 ms demonstration beat gaps.

Risks: removing question marks may flatten interrogative intonation; whole-
sentence synthesis increases request count and resets acoustic context. No
claim of audible improvement follows solely from token or waveform checks.
The sample-only transformation is not yet a general policy for numbers, dates,
abbreviations or symbols with spoken meaning. Do not introduce SSML or placeholder
symbols that this engine has not been trained to interpret.

Startup sync: not applicable to this artifact-only evaluation. The previous
verified deployment remains current. Commit name:
`docs(tts): evaluate punctuation-free speech with external pauses`.

Results (artifacts: `Voice/Artifacts/sbv2-rp/2026-09-26-tts-punctuation`):

- Executed `compare_plain.py` in the deployed ONNX environment against the
  final epoch-200 model. All four control WAVs reproduced the preceding
  ellipsis-repaired files byte for byte. Both alternatives have zero punctuation
  phones in every synthesis request; Japanese vowel-length characters remain.
- Continuous generation makes four requests. Whole-sentence generation makes
  seven: one for beat one and two each for beats two through four. It never
  isolates the short `で` opening or splits on each comma. The original old
  fragmentation route made eleven requests for these same four beats.
- Whole-sentence joins insert exactly 220, 220 and 280 ms of zero-valued PCM
  respectively. Samples adjacent to these gaps are at most 33 in absolute
  int16 units. No extra crossfade or waveform effect was introduced. Both
  alternatives produced finite nonempty 44.1 kHz WAVs without importing Torch.
- Single-run warm synthesis totals: control 3.0189 s, continuous without
  punctuation 2.7934 s, complete sentences with external pauses 2.9951 s.
  These are one-run observations, not general performance guarantees.
- `plain.html` puts the fourth beat first and shows all four beats plus full
  dialogues. The current `index.html` links and embeds the new comparison at
  the top. Input traces, phone arrays and exact pause locations are recorded
  in `plain-comparison.json`. The direct generation process exited normally.

Remaining work: choose a production behavior based on listening acceptance.
This comparison supplies an executable replacement approach but does not prove
that either alternative eliminates every perceived artifact. Question melody
and transitions between independently synthesized sentences remain tradeoffs.
No production source or Startup deployment changed in this evaluation.

## Follow-up: Comma and question-mark format audit

Status: Complete (2026-09-26). The user confirms the main ellipsis artifact
is gone, but reports remaining issues at commas and question marks.

Scope: evidence-only comparison of character forms and punctuation behavior
using the same deployed model and deterministic settings. Compare Japanese,
full-width and ASCII commas, and full-width/ASCII question marks. Record actual
normalized text, phones, tones, word-to-phone alignment and WAV equivalence.
Then provide separate comma-removal and question-to-period/removal variants of
the exact fourth beat to isolate acoustic effects without changing the model.

Affected surfaces: this record and local listening/evidence artifacts only.
Do not remove ordinary punctuation from production dialogue based solely on
vocabulary membership or waveform checks. Preserve the accepted ellipsis fix.
Use root-derived paths; Windows ONNX execution with portable artifact scripts.

Verification: execute the deployed frontend and synthesizer, compare deterministic
WAVs byte for byte, check finite nonempty output, and retain all original audio.
Startup sync: not applicable to this evidence-only follow-up; prior verified
Debug deployment remains current. Risk: punctuation removal changes semantics
and prosody; subjective comparison is needed before any further production fix.

Commit name: `docs(tts): record comma and question-mark audio comparison`.

Results: the deployed RP frontend produced identical normalized text, phones,
tones and word-to-phone alignment for Japanese, full-width and ASCII commas,
and full-width/ASCII question marks in the fourth beat. Deterministic synthesis
also produced byte-identical WAVs for all three character-form variants, matching
the accepted ellipsis-repaired fourth WAV exactly. Changing character width alone
cannot improve this reported sample.

Five distinct listening options now appear at the top of the same punctuation
page: unchanged ordinary punctuation, commas removed, question mark replaced by
a period, question mark removed, and commas removed with question-to-period.
All generated valid finite nonempty 44.1 kHz audio. Only text varies; weights and
settings are unchanged. The direct process exited normally without a persistent
server. Evidence: `2026-09-26-tts-punctuation/marks-comparison.json` and its script,
log and WAV files under `Voice/Artifacts/sbv2-rp`.

Remaining risk: these variants do not establish subjective superiority. Removing
the question mark also removes a sentence boundary in this frontend; replacing
it with a period changes question prosody. Production ordinary punctuation is
therefore unchanged pending listening evidence. No runtime/build/Startup changes
were made in this follow-up, and no new execution blocker was encountered.

## Follow-up: Decorative punctuation in spoken dialogue

Status: Complete (2026-09-26), requested after the user identified a metallic
artifact at the beginning of the fourth listening sample.

Evidence: the fourth beat starts with `……`. The deployed RP frontend expands
this into six consecutive period phones before the first spoken syllable.
Vocabulary membership does not establish acoustic quality. The final training
list has no dash phones and does not contain a six-period run.

Scope: normalize decorative ellipses and dash runs in the application-owned SBV
planner before synthesis. Remove leading decorations, use one ordinary pause
inside speech, and avoid redundant punctuation beside sentence endings/quotes.
Preserve Japanese commas, vowel-length marks, decimal points, displayed dialogue,
model weights and synthesis settings. Advance the SBV audio cache version.
The direct engine/WebUI text frontend is outside this application-layer repair.

Compatibility: portable Rust text processing, no platform-specific paths or
changes to other providers. Preserve unrelated working-tree changes.

Verification: focused planner regressions, workspace check, Windows Debug build
and native provider smoke. Regenerate the four listening beats through the actual
planner with exactly the previous synthesis settings; retain originals and show
the fourth sentence separately. Inspect its first phones to confirm removal of
the six-period prefix. Listening acceptance remains with the user.

Startup sync: deploy the rebuilt Debug app and launcher to repository Startup.
Rollback/risk: replacing expressive punctuation changes hesitation timing;
this removes a concrete problematic input pattern, not proof that every acoustic
artifact is fixed. Preserve the old/new audio and input trace for comparison.

Commit name: `fix(tts): normalize decorative punctuation before SBV synthesis`.

Results (evidence: `Voice/Artifacts/sbv2-rp/2026-09-26-tts-punctuation`):

- The actual Rust planner now sends `で、` at the start of beat four. The
  frontend phone prefix changed from `_ . . . . . . d e ,` to `_ d e ,`.
  Interior ellipses and decorative dashes become a single Japanese comma;
  ordinary commas, vowel-length marks and decimal points are preserved.
- All four original deterministic WAVs reproduced byte for byte against the
  preceding listening experiment. The unchanged third beat also remained byte
  identical. This verifies that the comparison changes input symbols only.
  Beat four now lasts 6.3042 s versus 6.6641 s; neither waveform clips.
- Four focused Rust planner tests passed; `cargo check --workspace` passed.
  The listening page presents beat four first, then all other beats. The prior
  page also links the new comparison and retains its original WAVs.
- The synthesis cache version is now `sbv-continuous-beat-v2`. Old generated
  audio cannot satisfy the new application's SBV cache lookups.

- Windows Debug build passed. The rebuilt native provider harness completed
  final-model synthesis and logged the fourth input beginning `で、`, confirming
  the application path applies the fix. Receipt:
  `Data/Runtime/release_evidence/tts_provider_smoke_20260925_191711.json`.
  The harness appends timestamp digits, so listening fixtures were generated
  separately from the exact original texts. Both task-owned server processes
  were stopped after verification; unrelated processes were not stopped.

Startup sync: verified Debug app SHA-256
`8e0611f3395a1b4d604df9536d9485064287931ef4040d4347d8d5123ea84206`;
launcher SHA-256
`1f7a35a2b3fee979e3a43d4270a8bd59caf25337f03ef9cc11ae30fd2294c6e3`.
Both are synchronized to repository Startup. Release is unchanged. Restart the
app to load the new planner and cache version. Initial deployment hash checking
used an unavailable helper in WSL Python; portable streamed hashing verified the
completed copies. Existing unrelated compiler warnings and line-ending changes
were not incorporated into this update.

Listening follow-up: the user confirmed that removing the ellipsis eliminated
the most obvious metallic artifact. The user still hears issues around commas
and question marks; audit their normalized input and audio separately before
changing ordinary punctuation. This is not acceptance of all acoustic quality.
Direct WebUI input bypasses the application planner; this change governs app
dialogue and the regenerated comparison fixtures.

## Follow-up: Continuous dialogue phrasing and playback pauses

Status: Complete (2026-09-26), repair explicitly requested by the user.

Scope: repair the confirmed phrase fragmentation and playback-pause race in
Companion/RP speech. The reported four Japanese beats currently become eleven
independent SBV synthesis requests. A controlled run of the actual frontend hook
also starts newly arrived audio 100 ms into a requested 400 ms pause.

Affected surfaces: the SBV text/prosody planner and its focused tests, the shared
frontend audio queue and executable hook checks, the SBV synthesis cache version,
and this record. Preserve unrelated working-tree changes, model weights, other
providers' splitting policies and existing interruption/ownership contracts.

Path/OS compatibility: the fixes are portable text and queue logic. Evidence and
deployment paths derive from the project root; verify the deployed Windows ONNX
runtime and rebuild both Web assets and the Windows Debug executable.

Implementation steps:

1. Reserve the segment pause before completion callbacks; prevent queue arrivals
   or reentrant callbacks from advancing until its timer expires. Cancellation
   must still clear that pause and reject stale audio.
2. Preserve coherent Japanese beats within the existing synthesis size budget.
   Only split oversized content, prefer complete sentences and late clause
   boundaries, preserve punctuation runs/closing quotes, and avoid tiny trailing
   fragments. Keep model-generated punctuation inside each synthesis request.
3. Version SBV cached synthesis so the same dialogue cannot replay stale,
   fragmented WAV files after the repair. Do not invalidate other engines.
4. Verify regression scenarios and real model synthesis, preserve before/after
   listening artifacts for the reported dialogue, then sync Debug Startup.

Verification: executable production-hook tests with controlled arrival order,
reentrant completion, cancellation and pause expiry; focused Rust planner/cache
tests and workspace check; full Web build and Windows Debug build. Run the native
provider path against the final epoch-200 ONNX model and compare request counts,
durations and synthesis latency. Audio quality remains subject to listening;
passing waveform/queue checks alone does not establish perceived naturalness.

Startup sync plan: synchronize the verified Debug app and manual service launcher
to repository Startup without replacing Release or stopping unrelated processes.

Rollback/follow-up risks: longer continuous inputs can alter prosody and GPU
latency; retain the 90-character synthesis budget and before/after evidence.
Do not change LLM beat schemas or merge independently controlled emotions in this
repair. Additional cross-beat prosody changes require evidence from this fix.

Results (evidence: `Voice/Artifacts/sbv2-rp/2026-09-26-dialogue-phrasing`):

- Actual Rust planner replay reduced the reported four beats from eleven
  independent synthesis requests to four; the longest request is 84 characters,
  within the unchanged 90-character budget. Punctuation, hesitations and the
  complete alternative question now remain in their original spoken beats.
- The production React hook passed controlled-time checks for arrivals during
  a pause, prequeued audio, reentrant completion, cancellation/replacement, and
  both Companion and RP ownership. The reproduced 400 ms pause is respected;
  cancellation clears it instead of delaying the replacement speech.
- Three focused Rust tests passed: the exact reported dialogue, oversized
  input/sentence/clause fallback, and quoted questions/punctuation/decimals.
  Workspace check and the full Web build passed. Legacy assertions requiring
  fragmented synthesis were replaced; unrelated test-reduction work was left
  to its owning update.
- Using the final 200-epoch model with the same deterministic synthesis settings,
  total warm generation time for this sample measured 6.4225 s before and
  3.3000 s after. This single paired run is an example, not a general latency
  guarantee. Each beat and both joined dialogues are preserved for listening.
  The joined demonstration uses an explicitly labeled 300 ms gap between beats;
  the app continues to honor each beat's requested pause.
- The rebuilt native provider harness synthesized the alternative question as
  one request through the selected final ONNX model and completed prewarming.
  Receipt: `Data/Runtime/release_evidence/tts_provider_smoke_20260925_185309.json`.
  Its existing timestamp suffix makes this an application-route smoke rather
  than a listening fixture; the comparison files contain the exact dialogue.
- SBV cache keys now include a cadence version, so earlier fragmented cached
  WAVs cannot mask the repair. Other providers retain their cache identity.
- Initial WSL Web bundling lacked the Linux Rollup optional binary in the shared
  Windows node_modules. The existing Windows Node environment completed the
  full build; no dependency reinstall or lockfile change was needed.

Startup sync: Windows Debug and the manual launcher were rebuilt and copied to
repository Startup. Debug SHA-256:
`36b1e3658595f35421078af37a12444fec7ad5d4f60d5a2d02aed32010a9c0a8`;
launcher SHA-256:
`62c2ba923f08c467e457b16dee78f468525766b5f30ac7f0c94e662d372e1157`.
The frontend was rebuilt before packaging the Debug executable. Release remains
unchanged. A running app must be restarted to load the updated code.

Remaining risks: listening acceptance remains the user's judgment. The model
does not receive cross-beat acoustic context; this repair preserves existing
beat emotions and requested pauses instead of introducing a new response schema.
Exceptionally long unpunctuated text still requires a bounded fallback cut.

Commit name: `fix(tts): preserve dialogue phrasing and honor playback pauses`.

## Follow-up: Inference entry points, reference audio and readiness

Status: Complete (2026-09-26), explicitly requested by the user.

Scope: finish the deployed SBV inference system. Unify the manual API and WebUI
launchers with the installed RP-aware runtime; start application prewarming only
after provider registration; support reference-audio conditioning through the
same validated acoustic ONNX model. Investigate cold-start work and retain only
changes with measured benefit and unchanged waveform behavior.

Implementation and compatibility: use project-relative launch paths and explicit
Windows/POSIX interpreter selection. Preserve old-model compatibility, configured
model identity, GPU synthesis and existing user changes. Reuse the exact training
style encoder and its frontend; validate reference embeddings against the Torch
implementation before activation. Keep inference offline and cache repeated
reference extraction with bounded lifetime/storage. Surface missing assets and
invalid references explicitly rather than silently changing the voice.

Verification: exercise the real manual launch command, HTTP reference-audio and
default-model synthesis, model switching, invalid references, and the official
WebUI. Check provider bootstrap after registration, build Windows Debug and run
the application-native provider harness. Measure cold load and warm synthesis
separately on the deployed RTX 4070 Laptop. Synchronize the verified Debug binary
to repository Startup, preserve evidence, and commit only scoped changes.

Rollback/risks: retain the accepted acoustic graph and prior runtime configuration.
Any encoder export or startup cache must match source hashes and runtime options;
reject numerical or latency regressions. Do not stop unrelated app/service
processes. Record remaining cold-start costs honestly if the accepted graph cannot
be made faster without changing its outputs.

Results (evidence: Voice/Artifacts/sbv2-rp/2026-09-26-inference-closure):

- The project and both manual Startup batch files now use the same Rust service
  manifest. The official synthesis UI is mounted at `http://127.0.0.1:5000/ui/`
  and shares the API's single acoustic model and reference cache. The temporary
  separate WSL UI was stopped. The comparison on 7861 remains available.
- Provider registration now precedes the asynchronous prewarm task. The rebuilt
  Windows provider harness logged successful warm-up and selected final-model
  synthesis with no missing-catalog warning or fallback-engine request.
- The exact WeSpeaker checkpoint (SHA-256
  `366edf44f4c80889a3eb7a9d7bdf02c4aede3127f7dd15e274dcdb826b143c56`)
  was exported with its original centered Kaldi frontend. Eleven embedding
  comparisons, including stereo and resampling, passed (maximum relative L2
  error 0.00001501). Six reference-conditioned waveform pairs had identical
  sample counts and SNR at least 69.64 dB against original pyannote vectors.
  The CPU reference encoder loads on demand; acoustic/BERT synthesis stays on
  CUDA, with no Torch import. File-content caching is bounded to 16 vectors.
- Actual batch-launched HTTP reference synthesis measured 0.968 s first use,
  0.233 s repeated reference and 0.375 s neutral. Repeated deterministic audio
  was identical; reference conditioning changed the neutral result. Invalid
  references returned 422. The official Gradio API separately synthesized
  neutral and uploaded-reference audio in 0.401 and 0.551 s.
- Concurrent old-UI/new-service startup initially failed because Windows would
  not replace the mapped user dictionary. Immutable content-keyed dictionary
  versions now avoid that conflict and skip redundant compilation.
- Gradio 4.44.1 failed API-schema generation with Pydantic 2.13.4. The deployment
  now uses the same tested UI combination as the research UI: Pydantic 2.10.6,
  FastAPI 0.115.6 and Gradio 4.44.1. The complete runtime passes `uv pip check`.
- Cold manual readiness measured 35.55 s including Python/process startup and
  the WebUI; the reported service initialization was 32.84 s, including 7.18 s
  UI setup, 17.65 s acoustic load and 1.53 s initial GPU inference. These are
  load costs; the warm synthesis measurements above exclude them.
- An ORT-native serialization experiment preserved all nine deterministic WAVs
  and reduced measured load from 31.43 to 23.58 s, but increased peak working
  set from 1357.62 to 2973.02 MiB. It was rejected; generated cache graphs were
  removed and measurements retained. Accepted acoustic weights/graphs remain
  unchanged. Cold loading remains a measured limitation, not a claimed fix.
- Windows Debug build passed. Fourteen focused Rust tests, twenty existing
  Python adapter/rewrite tests and three reference-cache/input tests passed.
  The new minimal production environment lacks the `onnx` graph-authoring
  package; graph-authoring tests ran in the existing authoring environment.

Startup sync: the verified Debug executable was copied to repository Startup,
SHA-256 `4b83c72f4cff8abc060ead08d6ec9976c4a9525e6b007ae14ded6ace5970c5ac`.
The new manual launcher was also synchronized, SHA-256
`5ab6d5dfcaa9d03e9d7a12f229dc37c2b44aa5bd137b4b8abbf5ae07cb687a71`.
Release was not rebuilt. Only task-owned verification processes are stopped.

Engine dependency-lock commit: `e9839ca` (`chore: pin unified ONNX voice UI and
reference dependencies`). Project integration commit name:
`fix(tts): unify voice startup and enable ONNX reference conditioning`.
The actual batch launcher completed its bounded run and shut down cleanly with
exit code 0. A later model-switch probe overlapped that planned shutdown and was
interrupted. The fresh owned run passed legacy-100 synthesis, switching back to
the configured final model through a request without a model override, and
Torch-free operation. Test services are stopped after verification so the next
normal application launch owns its service lifecycle.

## Scope

The user requests updating the existing Style-Bert v2 installation to use the
completed v3-RP epoch-200 / step-21,400 model with ONNX acceleration. After the
new route is verified, remove the local selectable epoch-103 / step-11,000,
legacy epoch-343 / step-116,000, legacy epoch-350 / step-118,424, and previous
epoch-100 / step-12,058 bundles and their current comparison entries. Retain
legacy epoch-100 / step-41,000 as the baseline. Historical training evidence is
not an active model catalog and must not be recursively deleted.

## Affected Surfaces

- The project-owned ONNX adapter, model factory/export integration and its
  selected-model startup behavior.
- A namespaced deployment of the independent RP engine inside the existing
  installation, preserving legacy model/frontend compatibility.
- A Python 3.12 ONNX environment, the verified inference bundle, graph exports,
  Japanese frontend/dictionary dependencies and acceptance records.
- Local selected-voice settings, the existing listening comparison, and a model-aware
  official WebUI launcher preserving each version's frontend.
- This record and the independent fork's scoped implementation record.

## Implementation

1. Snapshot the touched installation/configuration and record source hashes.
   Preserve unrelated work in both existing Git repositories.
2. Make the RP inference package usable without importing Torch on its ONNX
   path. Install it under a separate package namespace so legacy ONNX graphs
   retain their original phone IDs and frontend behavior.
3. Export the final model with the trained 53-symbol, three-tone/blank-tone-2
   mapping. Share the existing verified Japanese BERT graph where feature
   parity is demonstrated. Reuse the established FP32 graph optimization
   recipes; publish only profiles that pass waveform and latency checks.
4. Select a compatible model factory by explicit bundle configuration, keep
   one acoustic model resident, and prewarm the configured default model.
   Preserve current HTTP endpoints, catalog identity and GPU-only behavior.
5. Verify real CUDA synthesis, legacy compatibility and production request
   identity. Only then switch local defaults and remove the four requested
   selectable bundles/current comparison entries.

## Compatibility And Verification

Reusable code takes explicit roots or derives installed paths; no fixed drive
or username is embedded in production code. Windows and Linux environment
selection is explicit. Windows execution is required for the deployed app;
WSL may prepare graphs using the already-verified training runtime.

Run focused adapter tests and actual short/medium/long Japanese synthesis on
RTX 4070 Laptop. Compare deterministic Torch/ONNX audio and baseline/optimized
ONNX graphs; record latency, waveform differences, GPU providers and memory.
Retain natural stochastic smoke outputs as well. Check the real HTTP model
catalog, selected speaker, invalid requests, model switching and absence of
Torch imports in the ONNX service. Verify the final local model hashes and
that retained comparison audio/metrics are unchanged after removing entries.

## Real Run, Startup Sync And Rollback

Use background-silent executable checks; stop only task-owned test services.
Restore the official listening UI after GPU work. If Rust/app build inputs
change, build Debug and synchronize the verified executable to repository
Startup; Python-only adapter updates execute directly from project paths.
Keep a restorable installation snapshot before activation. Do not overwrite
the validated legacy graphs, reuse their acceptance markers for a different
model, or delete requested old bundles before final-model acceptance.

## Remaining Risks

The RP blank embedding and Japanese frontend must match training. A renamed
checkpoint or an old-vocabulary ONNX export is invalid. Old and new synthesis
frontends have intentional differences. ONNX random noise does not share
Torch's random stream; waveform parity uses explicit deterministic controls.
Acceleration is measured, not inferred from file format. Quality acceptance
remains the user's listening judgment.

## Results

Completed. The final epoch-200 / step-21,400 bundle is the project default,
using its independently accepted FP32 ONNX spatial profile in balanced mode.
The four requested older selectable versions and their current comparison
entries have been removed after acceptance.

The installed namespace and Python 3.12 CUDA runtime can synthesize. Windows
Debug build, the runtime-selection Rust test, and eleven Python adapter/rewrite
tests pass. An obsolete Languages.EN reference in the upstream v3 ONNX tokenizer
was removed. RP uses the exact training dictionary in an explicit instance while
legacy models keep their existing dictionary.

Rejected experiment: onnxsim 0.7.3 reported simplification success but changed
DP duration predictions (a short sentence grew from 221 to 223 acoustic frames).
CPU Torch and the unsimplified ONNX trace agree; the simplified graph does not.
Do not deploy simplified artifacts or reuse their measurements. Keep the raw
trace, and measure ORT session optimization separately with full parity checks.
The initially tested pointwise/spatial session configurations also regressed
latency for this model and were rejected. The separately verified recipe below
has its own per-model acceptance marker.

Evidence root: Voice/Artifacts/sbv2-rp/2026-09-25-v3-deployment. Rejected graph
measurements are retained under rejected-simplified, outside the active catalog.


### Verified deployment recipe

The accepted candidate starts from the unsimplified trace, replaces 154 pointwise
convolutions and 62 non-decoder spatial convolutions with equivalent FP32
matrix operations. RP acoustic sessions use BASIC optimization, two CPU threads,
no worker spinning, HEURISTIC CUDA convolution and transient max workspace.
Legacy session options are preserved. Both independent process pairs passed
waveform/speed/memory gates; the existing spatial acceptance gate is unchanged.

Independent warm medians: 0.704/0.859/1.109 s baseline versus
0.377/0.456/0.588 s candidate (short/medium/long). Candidate peak working set
1346.99 MiB versus 1322.58 MiB; private commit 4439.97 versus 4424.15 MiB.
The initial pair measured 0.849/1.027/1.547 versus 0.379/0.454/0.583 s.
These measurements compare ONNX configurations on this laptop, not training
quality or a general cross-machine speed guarantee.

Real Windows HTTP checks passed new-model synthesis, legacy-100 synthesis,
switching back, configured default requests, invalid-request rejection and
Torch-free operation. Fork compatibility changes committed as 114d7a2.

### Application, listening UI and retirement

The built Windows `tts_provider_smoke.exe` was run with provider
`Style-Bert-VITS2-JPEXTRA`, language `ja`, the final model identity and Neutral.
It produced `project-voice.wav` (685,048 bytes), with the expected model and
`fallback_used=false` in `provider-smoke.json`. The initial invocation used the
frontend label `JP` instead of the application language `ja`; its failure was
retained separately. Bootstrap logged an existing prewarm catalog-registration
race warning; explicit provider activation and the synthesis request succeeded.
The task-owned test service was then stopped so the next app launch reads the
updated model catalog.

Hash-checked retirement removed steps 11,000, 116,000, 118,424 and 12,058,
including the obsolete 350-epoch ONNX export. `retirement.json` records exact
paths and hashes. Legacy epoch-100 / step-41,000 remains available. The current
comparison now contains two models, 96 generated audio files and 102 evaluated
files including references. Retained audio hashes and metrics are unchanged.
Historical report metadata is saved separately; historical training archives
were not recursively modified.

The comparison HTTP server remains available on port 7861. A background Edge
check rendered two model cards and fetched all three selected WAVs (including
the reference) successfully. The official WebUI on port 7860 lists only the two
retained families. Its real Gradio API selected the final model and synthesized
a Japanese question successfully; `webui-verification.json` and
`webui-final-model.wav` preserve the result. This proves the UI's executable
loading/synthesis path, not subjective listening quality or visual ergonomics.

### Build, Startup sync and commits

The Windows Debug build, focused Rust route test, and eleven Python adapter and
rewrite tests passed. The verified Debug executable was synchronized to the
repository `Startup/elaina-tauri-debug.exe`. Source and destination SHA-256:
`1cbb19ddf59574ec8350844ffc19aa5c645c4c3a60a9ff199719ff222ca02095`.
`startup-sync.json` records the copy; the Release executable was not replaced.

Independent RP fork commit: `114d7a2` (`fix: keep RP ONNX inference torch-free and
Japanese-only`). Engine installation commit: `9737a66` (`feat: install isolated
RP inference package and provenance`). Project integration commit name:
`feat: deploy final RP voice through validated ONNX runtime`.

Cold service loading still takes roughly 24 seconds on this machine. Warm
latency improvements are relative to the baseline ONNX configuration, not a
claim of faster training or increased perceptual quality. The ONNX HTTP path
retains its existing reference-audio limitation; reference-audio experiments
remain available through the official Torch WebUI. No new training was run for
this deployment, and the final checkpoint bytes are unchanged.
