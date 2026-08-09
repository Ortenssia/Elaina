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

Status: Complete; pending human audio-quality acceptance.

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

Startup sync result: Not applicable.

Commit: `docs(voice): record anime Drama-CD-profile comparison`.
