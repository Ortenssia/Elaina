# Voice Data Cleaning And Evaluation Plan

## Status

Active as of 2026-08-09.

## Objective

Make the future Elaina character-voice cleaning pipeline preserve speech while
removing background material and produce complete, natural utterance boundaries
before any new Style-Bert-VITS2 or GPT-SoVITS training run begins. Qwen3-TTS and
visual/mouth-motion multimodal cleaning are explicitly outside this program.

## 2026-08-09 Scope Correction

The user clarified that repackaging or further analyzing already generated
training rows is not the goal. The quality-critical work is:

1. vocal/background/effect separation;
2. sentence and utterance boundary selection;
3. executable acceptance evidence for those two stages.

Speaker verification, provenance, dataset partitioning, and text reasoning are
supporting gates only. Text-only reasoning may resolve ambiguous sentence
boundaries, but it must never cut audio without aligned acoustic evidence.

## Scope

- Keep the already implemented metadata-join, reference-leakage, and effective
  CLI-parameter safeguards as prerequisites, without repackaging the legacy
  1919-row corpus.
- Add explicit, source-aware separation profiles and preserve both vocal and
  residual outputs with configuration and hash provenance.
- Replace forced quietest-point chopping with a two-stage acoustic-island and
  utterance-boundary algorithm using pause evidence, soft/hard duration bounds,
  and aligned text evidence.
- Add a fixed cleaning acceptance suite for separation and segmentation rather
  than a broad TTS-model comparison suite.
- Use the resulting evidence to decide the later Style-Bert-VITS2 and
  GPT-SoVITS retraining route. Model retraining is not part of Steps 1-3.

## Affected Surfaces

- `Tool/voice/package_dataset.py`
- `Tool/voice/build_ref_audio.py`
- `Tool/voice/demix_and_transcribe.py`
- new voice dataset curation and evaluation scripts under `Tool/voice/`
- `Tool/voice/README.md`
- generated cleaning profiles, reports, and review bundles under `Voice/Data/`
- this planning and result record

## Path And OS Compatibility Check

- Production scripts must derive the repository root from their own location or
  accept explicit CLI paths. No drive letter, username, or Windows-only path
  separator may be added.
- Manifests must store portable dataset-relative paths plus content hashes.
- Generated dataset identifiers must be deterministic from manifest content;
  creation time may be recorded as metadata but must not define identity.
- Existing raw, ECAPA, postprocess, and curated dataset audio is immutable input.

## Update 1: Correctness And Provenance

### Implementation Steps

1. Join ECAPA and postprocess metadata by `(source, episode, stem)` and fail on
   ambiguous or missing provenance instead of silently accepting a wrong row.
2. Read quality tiers from the postprocess manifest and preserve source,
   episode, original path, processing options, and hashes in the packaged
   manifest.
3. Add deterministic dataset IDs and write a source-manifest snapshot with
   SHA-256 evidence.
4. Require speaker-reference construction to use an explicit enrollment
   manifest by default; reject candidates that overlap the declared training or
   evaluation corpus by identity or audio hash.
5. Wire the exposed VAD parameters into extraction and make the diarization
   option fail explicitly until a real implementation exists.

### Verification

- Focused Python unit tests for collision-safe joins, deterministic IDs,
  quality-tier provenance, overlap rejection, and CLI parameter plumbing.
- `python -m compileall Tool/voice`
- Non-mutating package and reference dry-runs against the local corpus.
- `git diff --check`

### Real-Run Plan

- Package the existing postprocess corpus into a new versioned directory and
  verify every manifest row resolves to the copied file with the recorded hash.
- Do not modify or remove previous datasets.

### Rollback And Follow-Up Risks

- Strict provenance can quarantine legacy rows that previously passed through
  silent stem-only joins. That is intentional and must be reported rather than
  bypassed.
- A manually curated enrollment set may be needed before reference rebuilding
  can run; the tool must stop with an actionable message if none is supplied.

## Update 2: Separation And Utterance Segmentation

### Implementation Steps

1. Introduce named separation profiles. Cache identity must include model,
   shifts, overlap, segment length, source kind, and input hash; a failed
   separator must not silently continue with the mixed source.
2. Preserve `vocals` and `no_vocals`/residual stems. Do not apply unconditional
   spectral denoising after separation.
3. Detect short acoustic speech islands first, then assemble them into
   utterances using pause length, target duration, and source-aware soft/hard
   limits. Never force a split merely because a target duration was reached.
4. Transcribe generous utterance contexts and use WhisperX word alignment to
   ensure boundaries do not cross aligned words. Optional text reasoning may
   rank ambiguous punctuation/boundary candidates, but acoustic timing remains
   authoritative.
5. Preserve natural head/tail context and write boundary reason codes and
   confidence into each segment manifest.

### Verification

- Unit tests for separation command/profile identity, non-silent separator
  failure, pause-aware joining, soft/hard limits, word-safe boundaries, reason
  codes, and deterministic manifests.
- Run both stages on short fixed anime and Drama-CD source windows.
- Verify every accepted boundary has acoustic or aligned-text evidence and no
  output exceeds the hard duration limit.
- `git diff --check`

### Real-Run Plan

- Generate a cleaning experiment bundle under `Voice/Data/CleaningRuns/` for
  short raw-source windows. It contains source, vocal, residual, candidate
  utterances, manifests, configuration, hashes, and review metadata. Existing
  datasets remain untouched.

### Rollback And Follow-Up Risks

- Separation without isolated ground truth cannot prove speech preservation;
  vocal/residual paired listening remains mandatory before promoting a profile.
- Text reasoning can improve punctuation but can hallucinate; it must not become
  an unaligned waveform editor.

## Update 3: Cleaning Acceptance Suite

### Implementation Steps

1. Add fixed anime and Drama-CD source windows covering music, effects,
   overlapping speakers, short pauses, long sentences, whispers, and emphatic
   speech.
2. Report non-speech attenuation, vocal/residual energy consistency, clipping,
   boundary activity, pause evidence, duration distribution, aligned-word
   safety, transcript completeness, and runtime. Metrics without ground truth
   are advisory and must be labeled as proxies.
3. Emit paired listening sheets for raw/vocal/residual and complete utterance
   review. Keep unavailable ASR/quality models explicit `not_available`.
4. Accept a separation/segmentation profile only after objective gates and
   targeted human listening both pass.

### Verification

- Schema and fixed-window-count tests.
- Run against deterministic synthetic pause/music fixtures, then against fixed
  short local raw-source windows.
- `python -m compileall Tool/voice`
- `git diff --check`

### Real-Run Plan

- Produce the canonical cleaning report under `Voice/Evaluation/cleaning/`.
  TTS-family generation and model acceptance begin only after the cleaning
  profile is promoted.

### Rollback And Follow-Up Risks

- Automatic metrics are advisory; checkpoint selection still requires blind
  listening and must not be reduced to one aggregate score.
- Japanese CER quality depends on the selected ASR and text normalization
  policy, both of which must be recorded in each report.

## Startup Sync Plan

Not applicable. These updates change offline Python tooling and data manifests,
not the Rust/Tauri executable or repository Startup artifacts.

## Result Records

Results, problems, remaining risks, Startup sync status, and commit names will
be appended after each verified update.

## 2026-08-09 Result Record: Separation And Utterance Cleaning Route

### Changed

- Replaced stem-only package metadata lookup with strict
  `(source, episode, stem)` joins, restored postprocess quality-tier provenance,
  added audio hashes and deterministic dataset identities, and made ambiguous or
  missing metadata a hard error.
- Added strict speaker-enrollment manifest validation. Legacy reference-folder
  scanning is disabled; approved references must have external origin,
  dataset-excluded membership, and verified SHA-256 values.
- Added `voice_separation.py` with source-aware `anime_hq`, `dramacd_hq`, and
  `diagnostic_fast` profiles. Cache identity includes the input hash and every
  Demucs quality parameter. Both vocal and residual stems plus a run manifest
  are mandatory; separator failure no longer falls back to mixed source audio.
- Replaced recursive quietest-point chopping with a two-stage route:
  short Silero speech islands are assembled by pause evidence, then ASR-aligned
  spans may refine boundaries only across timed gaps. Eight seconds is a soft
  target; twelve seconds is a quarantine boundary when no safe pause exists.
- Moved Silero to project-local, CPU-only loading. This removes network lookup
  and avoids slow per-window CUDA synchronization.
- Added local ASR backend selection. `auto` prefers WhisperX, then the bundled
  OpenAI Whisper checkpoint, then CPU-int8 faster-whisper. The local OpenAI
  Whisper route is active in the verified environment.
- Preserved separated-vocal dynamics during slicing. Final slices are no longer
  peak-normalized to a fixed value; only overflow protection is applied.
- Added semantic review flags and a text-only reasoning queue for connective or
  topic endings. Text decisions are classification/review evidence and cannot
  invent waveform timestamps or split continuous aligned speech.
- Added a fixed anime/Drama-CD cleaning acceptance suite with immutable suite
  identity over raw windows, separation profiles, segmentation configuration,
  and ASR policy. It emits raw/vocal/residual stems, manifests, proxy metrics,
  utterance candidates, and paired listening sheets.
- Rewrote the voice-tool README around separation and utterance boundaries.
  Visual/mouth-motion multimodal cleaning is explicitly outside the active
  route.

### Verified

- `python -m unittest discover -s Tool/voice/tests -p "test_*.py" -v`:
  passed 13 focused tests.
- Python syntax compilation passed for all changed voice-cleaning modules.
- Strict package dry-run completed 1,919 unique joins with 907 Gold and 1,012
  Silver rows and deterministic dataset ID
  `a7326bce97e20be7c6ba50bca6c3a3d882b902f7164f11438d6e952d068be702`.
  Per the user's scope correction, no completed legacy-corpus repack was kept.
- Legacy reference audit checked 30 references against ECAPA/postprocess audio
  and found five exact corpus overlaps: `ref_0017`, `ref_0018`, `ref_0020`,
  `ref_0021`, and `ref_0022`.
- Local Silero smoke loaded from the repository cache and assembled a 60-second
  anime vocal window into nine candidates in 1.812 seconds on CPU.
- Local OpenAI Whisper `medium` smoke transcribed the first real anime candidate
  into valid Japanese with aligned timestamps.
- Final fixed cleaning suite completed as `cleaning-ab7a1fe1002e`:
  - anime HQ Demucs compute: 30.468 seconds for 60 seconds of source;
    non-speech attenuation proxy 29.13 dB, residual/raw level delta -7.13 dB,
    eight accepted utterances, two quarantined short fragments, and two
    semantic-review rows;
  - Drama-CD HQ Demucs compute: 21.296 seconds for 60 seconds of source;
    non-speech attenuation proxy 1.12 dB, residual/raw level delta -19.64 dB,
    eleven accepted utterances, zero acoustic quarantines, and one
    semantic-review row;
  - no accepted utterance exceeded the 12-second hard limit; the longest
    naturally preserved utterance was approximately 10.5 seconds.
- `git diff --check` passed for the governed voice and planning surfaces; only
  existing Windows LF/CRLF conversion notices were printed.

### Real-Run Result

- The anime sample provides strong proxy evidence that meaningful background
  material was removed, so the report recommends
  `separated_vocals_pending_listening`.
- The Drama-CD sample contains very little removable residual and only a 1.12 dB
  non-speech attenuation proxy. The report recommends
  `raw_preferred_pending_listening` to avoid unnecessary separation damage.
- These are routing recommendations, not audible acceptance. The generated
  paired listening sheets remain mandatory before either profile is promoted
  for a full corpus run.
- The segmentation output demonstrates the intended behavior: short VAD pieces
  can be recombined into a natural context, while continuous speech is never
  cut solely to satisfy the eight-second soft target.

### Problems Encountered

- Demucs was absent from both project environments. Demucs 4.0.1 and its
  dependencies were installed into the ignored project-local `GPTSoVITS`
  environment.
- Demucs 4.0.1 accepts only integer `--segment` values. The invalid 7.8-second
  draft stopped before output; all profiles now validate and use seven seconds.
- Legacy Silero loading used a GitHub-style torch-hub route and then placed the
  recurrent VAD on CUDA. Local repository loading plus CPU execution removed
  both the network and performance failures.
- The bundled faster-whisper/CTranslate2 CUDA build expected CUDA 12 while the
  active PyTorch environment uses CUDA 11.8, and its CPU fallback produced
  unacceptable Japanese text on the sample. The verified auto route therefore
  uses the bundled OpenAI Whisper checkpoint.
- A legacy package copy was started before the user narrowed scope and was
  stopped. Its incomplete ignored directory
  `Voice/Data/DataSets/Elaina_voice-dataset-v2_a7326bce97e2_anime+dramaCD+extras`
  must not be used. Automated deletion was safety-rejected, so it remains until
  the user explicitly approves removal.

### Startup Sync Result

Not applicable. No Rust/Tauri or repository Startup executable changed.

### Remaining Risks And Follow-Up

- Complete the generated paired listening sheets before promoting anime HQ or
  raw Drama-CD routing. Objective proxies cannot prove absence of musical noise,
  breath loss, fricative damage, or emotional flattening.
- Build a manually reviewed external speaker-enrollment manifest before a full
  speaker-verification extraction run. The old references are intentionally not
  accepted by default.
- Overlap diarization remains explicit unsupported work. Visual/mouth-motion
  cleaning remains out of scope; text-only semantic review is the supported
  optional inference route.
- Review the three text-reasoning queue entries. They may be intentional anime
  fragments, window-edge truncation, or transcription issues; none is
  automatically joined across a long acoustic pause.
- Do not begin Style-Bert-VITS2 or GPT-SoVITS retraining until the listening
  sheet determines the promoted source routes and the full cleaned manifest is
  produced.

Commit: `feat(voice): rebuild separation and utterance cleaning pipeline`.

## 2026-08-09 Human Listening Acceptance Follow-Up

Status: Complete.

### Scope And Decision

- Record the user's audible acceptance of the fixed cleaning-suite candidates.
- The separated-vocal audio in `dramacd_ep01_context_0015` is acceptable for
  continued cleaning with the current conservative `dramacd_hq` separation
  route.
- The other paired candidate, `anime_ep01_context_0060`, is not acceptable and
  must not be promoted to a full-corpus separation run with the current
  `anime_hq` parameters.
- The human feedback covered audio quality only. Utterance-boundary quality was
  not evaluated and remains pending for both candidates.
- This decision establishes usability, not superiority over raw audio. No
  numeric listening scores or failure cause are inferred from the brief human
  feedback.

### Evidence And Verification

- Stored per-window human acceptance records beside the ignored evaluation
  artifacts under `Voice/Evaluation/cleaning/cleaning-ab7a1fe1002e/`.
- Confirmed that the Drama-CD result contains the separated vocal/residual
  evidence covered by the audio-quality acceptance decision.
- Confirmed that the rejected anime result remains evaluation-only and is not
  promoted by changing defaults or starting a corpus run.
- Startup sync is not applicable; no Rust/Tauri or Startup executable changed.

### Follow-Up

- Continue the Drama-CD cleaning route with the current conservative profile.
- Diagnose the anime rejection with a focused listening rubric covering vocal
  damage and residual background/music before tuning separation. Evaluate
  utterance boundaries separately; proxy attenuation alone is not sufficient
  to promote either route.

Commit: `docs(voice): record cleaning listening decision`.

Correction commit: `docs(voice): narrow listening decision to audio quality`.

## 2026-08-09 Anime Cross-Profile Listening Candidate

Status: Complete; rejected by human audio-quality acceptance.

### Scope

- Reprocess the fixed anime evaluation window with the accepted Drama-CD
  separation profile as explicitly requested by the user.
- Preserve the rejected `anime_hq` candidate and write a separate comparison
  candidate; do not replace evidence or start a full-corpus run.
- Run the existing utterance segmentation stage on the new vocal stem for
  pipeline continuity, while keeping audio-quality and boundary acceptance as
  separate human decisions.

### Affected Surfaces And Compatibility

- Generated evaluation artifacts only, plus this planning record.
- Reuse the portable profile and cache interfaces in `Tool/voice`; no source,
  configuration, model, path contract, or platform behavior changes.

### Verification And Real Run

- Run the anime source through `dramacd_hq` (`htdemucs_ft`, one shift, 0.50
  overlap, seven-second segments) without overwriting `anime_hq` output.
- Validate the separation manifest, vocal and residual stems, then run the
  existing segmentation command and validate its manifest/candidate files.
- Present the new vocal candidate for human audio-quality listening. Boundary
  quality remains unreviewed unless the user evaluates it separately.

### Rollback, Startup, And Follow-Up

- Rollback is deletion of the new ignored comparison candidate only; the
  rejected candidate remains intact.
- Startup sync is not applicable; no Rust/Tauri or Startup executable changes.
- A pass or failure applies to this fixed window and profile combination only.

### Result

- Completed suite `cleaning-6bdfff6511d6` with the anime 60-second source
  window routed through `dramacd_hq` (`htdemucs_ft`, one shift, 0.50 overlap,
  seven-second segments).
- Separation completed in 27.294 seconds. Both vocal and residual stems passed
  manifest/path validation.
- Proxy metrics remained almost unchanged relative to the rejected two-shift
  anime candidate: non-speech attenuation 29.0370 dB, active-speech level delta
  -0.4138 dB, residual/raw level delta -7.1260 dB, and reconstruction error
  -26.7094 dB. These metrics do not establish audible quality.
- The existing segmentation stage completed with seven accepted candidates and
  two quarantined candidates. This is pipeline evidence only; the user has not
  evaluated boundary quality.
- Stored an explicit pending human-acceptance record beside the new ignored
  evaluation artifacts. No previous candidate was overwritten.

### Problems And Remaining Risk

- No execution error occurred. The ASR auto route selected local OpenAI Whisper
  `medium` on CUDA after backend selection.
- One shift versus two shifts is a narrow Demucs inference change, not a new
  separator model. Audible differences may therefore be small even though the
  candidate is independently generated.
- Human listening is still the gate for separated-vocal audio quality. Do not
  promote this anime route from proxy metrics or segmentation completion.
- The user rejected this candidate because the separated voice has a strong
  echo/reverberant character. Utterance-boundary quality remains unreviewed.

Startup sync result: Not applicable.

Commit: `docs(voice): record anime Drama-CD-profile comparison`.

## 2026-08-09 Anime Pre-Separation Dereverberation Experiment

Status: Complete; rejected by human audio-quality acceptance.

### Scope

- Generate a third fixed Anime listening candidate using the locally available
  GPT-SoVITS UVR5 `onnx_dereverb_By_FoxJoy` model before Demucs separation.
- Use the raw stereo evaluation window as the dereverberation input so the
  model retains the spatial cues that were nearly collapsed in both rejected
  Demucs vocal stems.
- Route the dereverberated main output through the conservative `dramacd_hq`
  Demucs profile, then through the existing segmentation stage.
- Preserve both rejected candidates and keep audio-quality acceptance separate
  from boundary acceptance.

### Affected Surfaces And Compatibility

- Generated ignored evaluation artifacts and this planning record only. No
  source, model weight, runtime dependency, or production default changes.
- Use the checked-in project-relative UVR5 model path and the existing
  project-local GPT-SoVITS Python environment. ONNX Runtime currently exposes
  CPU execution only, so the dereverberation pass may be slow.

### Verification And Real Run

- Run MDX-Net dereverberation on the fixed 60-second stereo Anime source and
  preserve both main and removed/reverberant outputs.
- Validate channel count, duration, finite samples, clipping ratio, and output
  existence before passing the main output to Demucs.
- Run the existing acceptance suite with `dramacd_hq`, validate separation and
  segmentation manifests, and present only the final vocal stem for the next
  human audio-quality decision.

### Rollback, Startup, And Follow-Up

- Rollback is removal of the new ignored experiment directory. Existing
  rejected evidence remains unchanged.
- Startup sync is not applicable; no Rust/Tauri or Startup executable changes.
- The dereverberation model may remove breaths, fricatives, or emotional room
  tone, and its use before music separation may confuse background material
  with reverberation. Human listening remains mandatory.

### Flat Listening Output Update

Status: Complete.

- Change the acceptance runner so every window exposes `source.wav`,
  `vocals.wav`, and `background.wav` directly at the window root, with
  `utterances/` as the only user-facing audio subdirectory.
- Keep reproducible hash/profile caches under a suite-level internal
  `.separation-cache/` directory rather than exposing model/stem/hash nesting
  as the listening path.
- Publish cached stems atomically, verify hashes after copying, and make the
  listening sheet, metrics, and segmentation stages consume the flat paths.
- Add a focused unit test for flat stem publishing, then run the complete voice
  integrity suite and a real one-window cached acceptance smoke.
- No path is hard-coded in production code; all destinations derive from the
  caller-provided suite/window roots. Startup sync remains not applicable.

### Result

- Ran the local UVR5 `onnx_dereverb_By_FoxJoy` model on the fixed 60-second
  stereo Anime window before Demucs. CPU inference completed in 89.203 seconds
  and produced finite, unclipped, 44.1 kHz stereo main/removed outputs.
- The dereverberation main and removed outputs reconstruct their input at
  approximately -66.31 dB error. The main output then passed through
  `dramacd_hq` Demucs in 27.916 seconds.
- The final flat listening directory is
  `Voice/Evaluation/cleaning/anime_dereverb_test/`. It exposes `source.wav`,
  `dereverbed.wav`, `dereverb_removed.wav`, `vocals.wav`, `background.wav`, and
  `utterances/` directly without model/hash/stem nesting.
- Final `vocals.wav` is 60 seconds, stereo, finite, and unclipped. It differs
  materially more from the rejected candidate than the one-shift/two-shift
  comparison, but remains highly correlated; objective differences do not
  establish that the audible echo is sufficiently reduced.
- Segmentation completed with nine acoustic candidates, seven accepted rows,
  two quarantines, 29.112 accepted seconds, and two text-review rows. Boundary
  quality remains unreviewed.

### Flat Output Implementation And Verification

- Added atomic, hash-verified publishing of `vocals.wav` and `background.wav`
  at each acceptance-window root. Metrics, listening sheets, and segmentation
  now consume those flat paths.
- Updated the voice-tool README so the flat listening surface and internal
  cache boundary are explicit.
- Moved reproducible Demucs cache output to a suite-level internal
  `.separation-cache/` directory instead of exposing it below the listening
  window.
- `python -m unittest discover -s Tool/voice/tests -p "test_*.py" -v` passed
  all 14 tests, including the new flat-publishing test. Python syntax
  compilation passed for the changed runner and test file.
- A real five-second acceptance smoke produced `source.wav`, `vocals.wav`, and
  `background.wav` directly at the window root, pointed the report/listening
  paths to those files, and created no legacy `separation/` directory under the
  window. Temporary smoke artifacts were removed after verification.

### Problems And Remaining Risk

- ONNX Runtime exposed CPU execution only; requested CUDA and DirectML
  providers were unavailable. This affects throughput, not artifact validity.
- The new candidate still requires human listening for echo reduction, speech
  naturalness, breath/fricative preservation, and musical artifacts. Do not
  promote the dereverberation stage until it passes that gate.
- The user rejected the globally dereverberated candidate because overall audio
  quality decreased. The previously reported echo appears limited to a special
  portion of the source rather than the entire episode.
- The local MDX implementation warns about inefficient tensor construction;
  optimize only if this route passes quality acceptance.

Startup sync result: Not applicable.

Commit: `feat(voice): publish flat listening stems`.

## 2026-08-09 Full Anime Episode Cleaning Run

Status: Complete; pending full-episode human sampling.

### Scope

- Fully extract, separate, and segment Anime episode 1 (24 minutes) to observe
  quality across normal and unusually reverberant scenes.
- Return to the standard no-dereverberation Anime route. Do not apply global
  dereverberation or other enhancement that can degrade normal dialogue.
- Use the source-specific `anime_hq` Demucs profile, followed by the existing
  pause/alignment-aware utterance segmentation chain.
- Preserve unusual echo as a per-utterance review attribute. Do not
  automatically repair or discard those utterances during this run.

### Affected Surfaces And Compatibility

- Generated ignored artifacts under
  `Voice/Evaluation/cleaning/anime_ep01_full/` and this planning record only.
- The listening surface remains flat: `source.wav`, `vocals.wav`, and
  `background.wav` at the run root, plus `utterances/` and manifests.
- Reuse project-relative models and the project-local Python environment; no
  production path, dependency, profile, or platform changes.

### Verification And Real Run

- Extract the complete 1,440.078-second source audio as 44.1 kHz float stereo.
- Run `anime_hq` Demucs from a temporary internal cache and publish only flat,
  hash-verified vocal/background stems to the run root.
- Validate duration, channels, finite samples, clipping, hashes, and stem
  reconstruction before segmentation.
- Run Silero VAD plus the verified local OpenAI Whisper alignment route across
  the complete vocal stem. Validate every accepted/quarantined file against the
  segmentation manifest and summarize duration/boundary distributions.

### Rollback, Startup, And Follow-Up

- Rollback is removal of this new ignored full-episode run only. Existing
  evaluation evidence and raw media remain unchanged.
- Startup sync is not applicable; no Rust/Tauri or Startup executable changes.
- Full-episode completion does not imply quality acceptance. Human sampling
  should cover ordinary dialogue, music/effects, whispers, and the previously
  echo-heavy context before promoting the route.

### Full-Run Validation Follow-Up

Status: Complete.

- Add source start/end timestamps and an explicit per-utterance
  `echo_or_reverb_1_to_5` field to the listening sheet so scene-specific echo
  can be reviewed without global enhancement.
- Standardize acoustic and ASR quarantine rows on one `quarantine_reason`
  schema. The full run exposed legacy acoustic rows using `reason`, which makes
  aggregate review appear to have missing causes even though the data exists.
- Add focused tests for both contracts, normalize the generated episode
  manifest without rerunning separation/ASR, and revalidate all accepted audio
  paths, hashes, durations, and quarantine reasons.

### Result

- Extracted the complete 1,440.078-second episode as 44.1 kHz float stereo to
  `Voice/Evaluation/cleaning/anime_ep01_full/source.wav`.
- Ran the standard no-dereverberation `anime_hq` profile. Demucs completed in
  486.377 seconds and published `vocals.wav` and `background.wav` directly at
  the run root. Both output stems are finite, stereo, full-duration, and have
  zero clipped samples.
- The source decode contains a very small ratio of over-unity float samples;
  Demucs outputs peak below unity. Stem/source reconstruction error is
  approximately -14.43 dB and remains proxy evidence, not a listening score.
- Full-episode segmentation used local OpenAI Whisper `medium` on CUDA. The
  core segmentation run completed in 514.865 seconds and produced 242 manifest
  rows: 186 accepted utterance files and 56 quarantines.
- Accepted audio totals 638.084 seconds. Durations range from 0.86 to 11.26
  seconds, median 2.93 seconds and p90 6.36 seconds; no accepted utterance
  exceeds the 12-second hard boundary.
- All 186 accepted files exist directly under `utterances/`, have unique paths,
  match their manifest SHA-256 values and durations, contain finite non-empty
  audio/text, and have no clipped files.
- Quarantine provenance is complete after normalization: 55 `too_short` rows
  and one `over_hard_limit_without_safe_pause` row. No quarantine reason is
  missing.
- Generated a 186-row flat `utterance_listening_sheet.csv` with source
  start/end timestamps and `echo_or_reverb_1_to_5`. Ten utterances overlapping
  the prior 60–120 second echo context are marked in `notes`; the score remains
  blank for human review.

### Changed And Verified

- Added explicit source timestamps and a per-segment echo/reverb rating to the
  utterance listening contract.
- Standardized acoustic and aligned-ASR quarantine rows on
  `quarantine_reason`, full timing fields, and explicit ASR status.
- Updated the voice-tool README for the new review fields.
- `python -m unittest discover -s Tool/voice/tests -p "test_*.py" -v` passed
  all 16 tests. Python syntax compilation passed for the changed runner and
  focused test file.

### Problems And Remaining Risk

- The first whole-episode Demucs attempt was stopped by a 120-second command
  timeout rather than a model failure. Its exact temporary cache was removed,
  and the clean retry completed under a 30-minute bound.
- The full episode is mechanically complete but not quality-approved. Sample
  ordinary scenes and the ten previously echo-focused rows before promoting
  this route.
- No automatic echo detector or selective dereverberation was applied. The
  listening sheet intentionally captures the human label required before such
  a stage is designed.

Startup sync result: Not applicable.

Commit: `feat(voice): add per-segment echo review`.

## 2026-08-10 Completeness-First Boundary Correction

Status: Complete; pending focused human listening.

### Scope

- Correct the small set of unnatural or stuttering utterance cuts reported by
  the user after full-episode listening.
- Prefer a longer complete sentence over a shorter clip whenever the evidence
  for an internal split is marginal.
- Keep the accepted no-global-dereverberation separation result unchanged;
  this update owns segmentation and slicing only.

### Affected Surfaces And Compatibility

- `Tool/voice/utterance_segmentation.py` for completeness-first pause defaults
  and deterministic allocation of audio around aligned internal boundaries.
- `Tool/voice/demix_and_transcribe.py` for applying one shared cut point per
  adjacent transcript unit while retaining full VAD-owned outer context.
- Focused voice integrity tests, the voice-tool README, this planning record,
  and a new ignored boundary-regression listening candidate.
- All paths remain caller/project-derived. No model, dependency, source audio,
  Demucs profile, OS contract, or Startup executable changes.

### Implementation Steps

1. Raise the soft-duration split pause from 320 ms to 500 ms and the
   punctuation-only split pause from 100 ms to 400 ms. The 650 ms strong
   sentence pause and 12-second safety boundary remain unchanged.
2. Make VAD boundaries authoritative for the first head and final tail of each
   acoustic chunk; ASR timestamps may propose only internal boundaries.
3. Allocate every internal gap once at a shared midpoint. The left unit ends
   where the right unit starts, so slicing cannot overlap, duplicate, or drop
   audio around a pause.
4. Add regression tests proving marginal punctuation pauses join, strong
   pauses split, outer context is preserved, and adjacent allocated intervals
   are monotonic and lossless.
5. Update the README and run unit/syntax gates.

### Verification And Real Run

- Run the complete voice integrity suite and Python compilation.
- Re-segment a focused copy of the existing episode-1 vocal stem around the
  previously observed 60–120 second context. Do not rerun Demucs.
- Verify no accepted adjacent intervals overlap, no internal boundary leaves a
  negative/duplicated gap, no clip exceeds the hard limit, and all generated
  files match their manifest hashes and durations.
- Preserve the old full-episode artifacts for comparison; do not overwrite
  human-reviewed evidence in this update.

### Rollback, Startup, And Follow-Up

- Rollback is the code/test/document commit plus removal of the new ignored
  focused candidate. Existing separated stems and full-episode cuts remain
  intact.
- Startup sync is not applicable.
- The focused candidate still requires audible comparison. If it passes, rerun
  segmentation for the complete episode from the existing `vocals.wav` without
  repeating separation.

### Result

- Raised the marginal soft split requirement from 320 ms to 500 ms and the
  punctuation-only split requirement from 100 ms to 400 ms. The strong 650 ms
  sentence pause and 12-second hard safety boundary remain unchanged.
- Added deterministic complete-unit boundary allocation: the VAD chunk owns
  the outer head/tail, and every ASR-internal gap is assigned exactly once at
  a shared midpoint. Adjacent slices therefore cannot overlap or lose pause
  audio because of independent padding.
- Re-segmented episode 1 from 60 to 120 seconds using the existing separated
  `vocals.wav`; Demucs was not rerun. The focused run produced 7 accepted
  utterances totaling 29.24 seconds and 2 quarantines.
- The previously touching pair is now one complete utterance:
  `魔術試験合格おめでとう！イレイナあなたは私たちの誇りよ。`
- Accepted intervals have zero overlaps, zero touching boundaries, and a
  minimum adjacent acoustic gap of 416 ms. All focused files match recorded
  hashes and durations and contain finite samples.

### Changed And Verified

- Added regression coverage for marginal punctuation joins, clear pause
  splits, completeness past the soft target, retained outer context, and one
  shared lossless internal cut.
- `python -m unittest discover -s Tool/voice/tests -p "test_*.py" -v` passed
  all 19 tests.
- Python syntax compilation passed for the segmentation module, runner,
  acceptance helper, and focused test file.
- Generated the flat listening candidate at
  `Voice/Evaluation/cleaning/anime_ep01_boundary_fix_60_120/` with its own
  manifest and pending human-acceptance record.

### Problems And Remaining Risk

- The historical standalone 60-second candidate was not available at the
  expected path, so the mechanical comparison used rows from the preserved
  full-episode manifest that overlap 60--120 seconds. Those rows have different
  surrounding ASR context; the comparison is directional rather than a
  byte-identical A/B test.
- The last focused utterance reaches the artificial 120-second window edge and
  is textually incomplete. It remains review evidence only; a successful
  listening decision should be followed by a full-episode segmentation rerun,
  where that artificial edge does not exist.
- Human listening remains authoritative for whether the changed pauses remove
  the reported unnatural/stuttering cuts without over-merging dialogue.

Startup sync result: Not applicable.

Commit: `fix(voice): prefer complete utterance boundaries`.
