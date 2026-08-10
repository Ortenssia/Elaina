# Voice Cleaning Tools

The quality-critical route is source separation followed by pause- and
alignment-aware utterance segmentation. Existing packaged datasets are not
rewritten by these tools.

Canonical training audio remains `44.1 kHz`, mono, `PCM_16` or better. Working
separation stems are float WAVs so repeated cleaning stages do not add integer
quantization.

All paths are derived from the repository root:

```text
Voice/Data/
├── Raw/                         # user-owned, read-only source media
├── Process/
│   ├── extracted/               # decoded episode WAVs
│   ├── demucs/                  # profiled separation runs and manifests
│   ├── ecapa/                   # accepted utterances and metadata
│   ├── postprocess/             # optional final conditioning
│   └── ref/                     # reviewed speaker-enrollment audio
├── DataSets/                    # immutable packaged datasets
└── CleaningRuns/                # optional cleaning experiments

Voice/Evaluation/cleaning/       # fixed acceptance windows, reports, listening sheets
```

## 1. Fixed Cleaning Acceptance

Run this before processing a full source collection:

```powershell
.\.conda\envs\GPTSoVITS\python.exe Tool\voice\cleaning_acceptance.py
```

The fixed suite extracts short anime and Drama-CD windows directly from `Raw/`
and produces a flat listening surface for each window:

- `source.wav`, `vocals.wav`, and `background.wav` directly at the window root;
- a separation manifest keyed by input hash and the complete profile;
- proxy metrics for background attenuation, speech-level preservation, stem
  reconstruction, clipping, and residual energy;
- pause-assembled and ASR-aligned utterance candidates;
- paired separation and utterance listening sheets; utterance rows include
  source timestamps and a dedicated per-segment echo/reverb score;
- a text-only reasoning queue for potentially incomplete connective/topic
  endings.

Reproducible model/hash cache entries stay under the suite-level internal
`.separation-cache/` directory and are not exposed as listening paths. Proxy
metrics do not replace listening. A separation route is promoted only after
`source/vocals/background` paired listening confirms that breath, fricatives,
whispers, and emotional delivery survive.

## 2. Separation Profiles

`voice_separation.py` owns the profiles:

- `anime_hq`: `htdemucs_ft`, 2 shifts, 0.50 overlap, 7-second segments.
- `dramacd_hq`: `htdemucs_ft`, 1 shift, 0.50 overlap, 7-second segments.
- `diagnostic_fast`: single shift and 0.25 overlap for quick experiments only.

Every cache key includes the input SHA-256 and every profile parameter. Both
`vocals.wav` and `no_vocals.wav` are retained. If Demucs fails or either stem is
missing, the pipeline stops; it never silently feeds mixed source audio into the
next stage.

Batch separation:

```powershell
.\.conda\envs\GPTSoVITS\python.exe Tool\voice\demix_all.py --source anime
.\.conda\envs\GPTSoVITS\python.exe Tool\voice\demix_all.py --source dramaCD
```

For clean Drama-CD sources, the acceptance report can recommend
`raw_preferred_pending_listening` when very little removable residual is found.
That is a review recommendation, not an automatic bypass. Use `--no-demix` only
after paired listening approves the raw route.

## 3. Utterance Segmentation

The old recursive “split at the quietest point when a clip exceeds N seconds”
route is removed. The active route is:

1. Silero detects short speech islands from the project-local cache on CPU.
2. Islands separated by short pauses are assembled into one utterance.
3. A pause of 650 ms is a strong sentence boundary.
4. Eight seconds is a soft target: it causes a split only with at least 500 ms
   of pause. A punctuation-only internal split requires at least 400 ms, so a
   longer complete sentence wins over a marginal short cut.
5. Twelve seconds is a hard review boundary. Continuous speech without a safe
   pause is quarantined rather than cut through a word.
6. OpenAI Whisper or WhisperX transcribes a generous context. Aligned spans may
   refine a split only between timed speech spans.
7. Text reasoning can mark a fragment or request a split only when an aligned
   acoustic gap exists. It cannot invent waveform timestamps.
8. VAD owns the complete outer head/tail context (120/200 ms by default).
   Adjacent ASR units share one midpoint inside their real pause; their exported
   intervals cannot overlap or drop audio. Boundary reasons and confidence are
   retained for review.

Full extraction example:

```powershell
.\.conda\envs\GPTSoVITS\python.exe Tool\voice\demix_and_transcribe.py `
  --source anime --all `
  --separation-profile anime_hq `
  --vad-threshold 0.50 `
  --vad-min-silence-ms 120 `
  --sentence-pause-ms 650 `
  --max-segment-sec 8 `
  --hard-max-segment-sec 12 `
  --head-pad-ms 120 `
  --tail-pad-ms 200
```

`--pyannote` currently fails explicitly because diarization/overlap handling is
not implemented in this route. Visual or mouth-motion multimodal cleaning is
not part of the active pipeline.

## 4. Speaker Enrollment And Packaging

Speaker verification requires an explicit `Process/ref/enrollment_manifest.json`
with approved, externally sourced, dataset-excluded references and verified
SHA-256 values. Legacy reference-directory scanning is disabled because exact
candidate/reference leakage was found in the old corpus.

`package_dataset.py` joins metadata by `(source, episode, stem)`, preserves
postprocess quality tiers, hashes copied audio, and generates a deterministic
dataset ID. Use `--dry-run` before packaging. Packaging is downstream of
cleaning and is not a substitute for separation/boundary acceptance.

## Recommended Order

1. Decode source media with `extract_audio.py` / `prepare_drama_cd.py`.
2. Run the fixed cleaning acceptance suite and complete both listening sheets.
3. Approve a source-specific separation route.
4. Run profiled separation and pause/alignment-aware segmentation.
5. Review quarantine and text-reasoning queues.
6. Apply only conditional postprocessing; unconditional spectral denoising is
   disabled by default.
7. Package a new immutable dataset.
8. Only then retrain and compare Style-Bert-VITS2 and GPT-SoVITS.
