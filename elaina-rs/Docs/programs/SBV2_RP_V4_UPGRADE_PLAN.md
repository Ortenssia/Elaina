# Style-Bert-VITS2-RP v4 Data & Training Pipeline Plan

Status: Phase 1 complete and uploaded (`Ortensia/Elaina-clean-v4`, commit `3771420`); Phase 2 (L1 training upgrade) in progress (2026-12-03).

## Scope

Build an isolated, version-controlled v4 data-cleaning, multi-speaker purification,
multi-emotion bucketing, and Colab A100 training toolchain under `Tool/voice/sbv2_v4/`,
while keeping large runtime artifacts, checkpoints, and caches under the gitignored
`Voice/Training/sbv2-rp-v4/` directory and leaving the active inference engine
(`Voice/Engines/Style-Bert-VITS2/`) untouched during Phase 1.

This first milestone implements **Phase 1 (Colab A100 High-Purity Data Cleaning,
Speaker Purification, Multi-Emotion Bucketing, and HF Dataset Packaging)**:

- Pull raw sources (`Voice/Data/Raw/` anime 12 episodes, 38 Drama CD tracks, bonus
  clips) from private Hugging Face dataset `Ortensia/Elaina-raw-data` (or read from
  local `Voice/Data/Raw/`).
- Provide a fixed-window acceptance harness (`source / vocals / residual`) before
  running full-corpus BS-RoFormer vocal separation and optional gentle de-reverb,
  plus Drama CD dry-track detection.
- Reuse the repository's pause- and alignment-aware segmentation primitives from
  `Tool/voice/utterance_segmentation.py` (44.1 kHz float working stems, 120/200 ms
  head/tail padding, no mid-word splits, >12 s quarantine) paired with WhisperX
  Japanese word-level alignment and transcript hygiene checks.
- Enforce multi-layer multi-speaker and overlap removal:
  1. Verified Elaina enrollment manifest (SHA-256 checked, dataset-excluded) plus
     optional negative-speaker prototypes.
  2. Whole-clip and sliding sub-window speaker verification (WeSpeaker ResNet34-LM
     and optional ECAPA-TDNN cross-check) to catch intra-clip turn changes.
  3. Neural overlapped-speech detection (pyannote when token access is enabled) with
     automatic fallback to sub-window consistency and quarantine routing.
  4. Explicit flagging of special Drama CD tracks (e.g., voice-changer episodes
     tracks 18-20) so altered voices are reviewed rather than silently merged.
- Perform multi-emotion bucketing (`Neutral`, `Happy`, `Angry`, `Sad`, `Smug`,
  optional `Whisper` gated by minimum clean duration) using `emotion2vec+ large`
  and acoustic prosody features, aligned with `Characters/Elaina/Voice/voice.yaml`.
- Generate deterministic train/val/fixed-30-eval splits (leak-free), Style-Bert-VITS2
  `esd.list`, per-bucket Top-20 + quarantine HTML listening review sheets, and upload
  packaged outputs to private Hugging Face dataset `Ortensia/Elaina-clean-v4`.

## Affected Surfaces

- New planning document: `elaina-rs/Docs/programs/SBV2_RP_V4_UPGRADE_PLAN.md`
- New Python package and Colab notebook under `Tool/voice/sbv2_v4/`:
  - `Tool/voice/sbv2_v4/__init__.py`
  - `Tool/voice/sbv2_v4/config.py`
  - `Tool/voice/sbv2_v4/separation.py`
  - `Tool/voice/sbv2_v4/speaker_purify.py`
  - `Tool/voice/sbv2_v4/emotion_bucket.py`
  - `Tool/voice/sbv2_v4/dataset_export.py`
  - `Tool/voice/sbv2_v4/review_html.py`
  - `Tool/voice/sbv2_v4/phase1_pipeline.py`
  - `Tool/voice/sbv2_v4/phase1_colab_a100_clean_and_bucket.ipynb`
  - `Tool/voice/sbv2_v4/README.md`
- New unit tests: `Tool/voice/tests/test_sbv2_v4_phase1.py`
- No changes to Rust/Tauri crates, Web UI, `Startup/`, or `Voice/Engines/Style-Bert-VITS2/`.

## Path/OS Compatibility Check

- All paths are derived from CLI flags, environment variables, or `Path(__file__)`
  repository-root discovery (`pathlib.Path`), with no hard-coded drive letters or
  user home paths in production scripts.
- Supports both Linux (Google Colab A100) and Windows local execution/testing.
- GPU-only ML dependencies (`audio-separator`, `whisperx`, `funasr`, `pyannote.audio`,
  `speechbrain`) are lazily imported with explicit `supported` / `degraded` /
  `unsupported` capability diagnostics so pure-Python logic and unit tests run cleanly
  on CPU-only Windows/Linux hosts.

## Implementation Steps

1. Write this planning record before creating any tracked code files.
2. Implement `Tool/voice/sbv2_v4/` configuration, raw-asset discovery (including
   Drama CD special-track tagging), separation/de-reverb wrapper with acceptance
   window support, and WhisperX + `utterance_segmentation.py` integration.
3. Implement multi-layer speaker purification (`speaker_purify.py`): enrollment
   manifest validation, whole-clip + sliding sub-window WeSpeaker/ECAPA scoring,
   negative-prototype margin filtering, optional pyannote overlap detection, and
   gold/silver/quarantine/reject decision rules.
4. Implement emotion bucketing (`emotion_bucket.py`), leak-free train/val/eval
   splitting and Style-Bert-VITS2 `esd.list` + manifest export (`dataset_export.py`),
   and self-contained HTML listening review pages (`review_html.py`).
5. Assemble the CLI orchestrator (`phase1_pipeline.py`) and step-by-step Colab A100
   notebook (`phase1_colab_a100_clean_and_bucket.ipynb`) with explicit human
   listening gates before full separation and before HF upload.
6. Add deterministic unit tests (`Tool/voice/tests/test_sbv2_v4_phase1.py`) covering
   multi-speaker rejection, intra-clip turn-change detection, overlap rejection,
   voice-changer track flagging, emotion bucketing + sparse-bucket folding,
   duplicate-free `style2id` export, leak-free split integrity, and HTML review
   generation.
7. Run local verification tests, syntax/ruff checks, notebook JSON validation, and
   documentation link checks; record results below.

## Verification

- `python -m unittest discover -s Tool/voice/tests -p "test_*.py" -v` (or repository
  Python environment with numpy/soundfile)
- `python -m py_compile Tool/voice/sbv2_v4/*.py`
- Notebook JSON & cell syntax validation script
- `npm --prefix elaina-rs/Web run check:docs` (verify documentation links)

## Real-Run Plan

- Local CPU smoke run: synthetic multi-speaker / overlap / emotion fixtures exercised
  end-to-end through `speaker_purify`, `emotion_bucket`, `dataset_export`, and
  `review_html` via `unittest`, plus `--dry-run` manifest inspection against local
  `Voice/Data/Raw/` and `Characters/Elaina/Voice/ref/`.
- Full GPU run: executed by the user on Google Colab A100 using
  `Tool/voice/sbv2_v4/phase1_colab_a100_clean_and_bucket.ipynb` with `HF_TOKEN`,
  passing the fixed-window listening acceptance check before full-corpus processing
  and reviewing the Top-20 emotion/quarantine HTML sheets before uploading to
  `Ortensia/Elaina-clean-v4`.

## Startup Sync Plan

Not applicable for Phase 1 (no Rust/Tauri or frontend files modified).

## Rollback/Follow-Up Risks

- Rollback is removing `Tool/voice/sbv2_v4/`, `Tool/voice/tests/test_sbv2_v4_phase1.py`,
  and this planning record; active TTS inference is unaffected.
- Risks:
  - Pyannote gated overlap models require HF license acceptance; pipeline must
    report `degraded` status explicitly and fall back to sliding-window speaker
    consistency rather than silently claiming neural overlap detection ran.
  - Sparse emotion buckets (such as `Whisper` or `Angry`) may contain too little
    clean audio for discrete style centroids; automatic minimum-duration folding
    prevents under-trained style vectors.
  - Future Phases 3 (L2) and 4 (L3) will modify inference architecture and require
    a dedicated inference/ONNX compatibility plan before deployment.

### Phase 1.5: Local Interactive Audio Curation Workbench

Add a portable, zero-build local web workbench (`Tool/voice/sbv2_v4/workbench.py`) so the user
can visually inspect waveforms, audition clip tails (`Last 1.5s`), trim head/tail other-speaker
bleeds with 10 ms edge fades, reject contaminated clips, adjust emotion buckets/transcripts, and
export a refreshed leak-free clean dataset bundle (`v3`) without mutating the source bundle:

- Affected surfaces:
  - `Tool/voice/sbv2_v4/workbench.py`
  - `Tool/voice/tests/test_sbv2_v4_workbench.py`
- Non-destructive persistence via `curation_edits.json` beside the bundle.
- Export preserves exact `train` / `val` / `eval_30` split integrity, rebuilds `esd.list`,
  `style2id.json`, `style_vectors.npy`, `metadata.jsonl`, and `dataset_manifest.json`, and flags
  trimmed utterances (`trimmed: true`) cleanly.

### Phase 1.5.3: Workbench Background-Noise Cleanup Flag, Dynamic-Range Export & Unlimited Featured Utterances

Extend `Tool/voice/sbv2_v4/workbench.py` and `Tool/voice/tests/test_sbv2_v4_workbench.py` so
curators can flag expressive clips with noticeable background sound for follow-up separation,
preserve natural vocal dynamics on export (`--preserve-dynamics`), and collect unlimited custom
featured utterance tags and sub-segments without hitting an 8-item ceiling:

- **Follow-Up BGM Cleanup Annotation (`needs_bgm_cleanup`)**:
  - Track `needs_bgm_cleanup` in `CurationStore` (backward-compatible with legacy `"有背景声"` /
    `"背景声偏大"` notes and explicit `False` toggle-off), add keep+flag+advance (`[B]`) and
    toggle (`[G]`) actions, one-click quick-note chips, queue badge/filter (`bgm_cleanup`), and
    export `needs_bgm_cleanup.json` plus `metadata.jsonl` flags and manifest counts.
- **Unlimited Featured Utterances & Custom Tags (`custom_ref_tags`, `>=0.45s` splitting)**:
  - Lower `DEFAULT_MIN_TRIMMED_SEC` / frontend `MIN_SEG_SEC` to `0.45s`, persist unlimited
    `custom_ref_tags` in `curation_edits.json` and dynamically union all used `ref_tag` values in
    `list_items_and_stats()` (`POST /api/ref_tags`, `Enter` key + `+ 添加并收藏` button), and
    support per-segment `starred` / `ref_tag` in multi-segment mode without any count cap in
    `reference_anchors.json`.
- **Optional Dynamic-Range Preservation (`--preserve-dynamics`)**:
  - Add `preserve_dynamics: bool = False` to `trim_and_condition_wav` and `CurationStore` so soft
    whispers are not boosted upward while peaks above `-1.0 dBFS` are still attenuated cleanly.
- **Verification & Rollback**: Run `uvx ruff check`, full `unittest` suite including
  `test_sbv2_v4_workbench.py`, `check:docs`, and HTTP smoke checks on local daemons; rollback is
  reverting `workbench.py` and `test_sbv2_v4_workbench.py` with full backward compatibility for
  existing `curation_edits.json` files.

## Phase 2 (L1): Inference-Compatible Training Upgrade (`3.0.0-RP-JP-Extra`)

### Scope

Build an isolated, self-contained L1 training stack under `Tool/voice/sbv2_v4/l1_train/`
that trains a 100% drop-in compatible `3.0.0-RP-JP-Extra` generator (`SynthesizerTrn`,
`n_vocab=53`, `n_tones=3`, `blank_tone_id=2`, `n_languages=1`, `num_styles=3` for
`Neutral/Angry/Happy`) on `Ortensia/Elaina-clean-v4` without modifying `Voice/Engines/Style-Bert-VITS2/`
or breaking ONNX / `rp-runtime` inference compatibility:

- **44.1 kHz Multi-Resolution STFT Discriminator (MRD)** (`discriminators.py`):
  Three 2D-conv STFT magnitude discriminators (`(1024, 120, 600)`, `(2048, 240, 1200)`,
  `(512, 50, 240)`) operating at native 44.1 kHz alongside `MultiPeriodDiscriminator`
  and 16 kHz `WavLMDiscriminator`, with smooth adversarial/feature-matching warmup.
- **Multi-Scale Mel Reconstruction Loss** (`losses_l1.py`):
  FP32 multi-resolution log-Mel L1 across `n_fft ∈ {512, 1024, 2048}` (`n_mels ∈ {64, 80, 128}`)
  covering up to 22.05 kHz Nyquist to sharpen sibilants/plosives and reduce buzzy vocoder artifacts.
- **DurationDiscriminator + WavLM Generator Supervision Fix** (`trainer.py`):
  Enable `DurationDiscriminator` (masked LSGAN) and unconditionally apply WavLM feature-matching
  and adversarial generator losses (fixing the upstream `train_ms_jp_extra.py` bug where WavLM
  generator loss was nested under `if net_dur_disc is not None`).
- **Native A100 `bf16` + Generator EMA** (`ema.py`, `trainer.py`):
  Run true `bfloat16` autocast without `GradScaler`, keep spectral/KL/MAS math in FP32, and
  maintain Exponential Moving Average (`decay=0.999` with step warmup) weights exported as
  inference-ready `.safetensors` (`for_infer=True`, excluding `enc_q.*`).
- **Leak-Free Dataset Prep & Automated Fixed-Eval** (`prepare_dataset.py`, `eval_l1.py`):
  Preserve exact `train.list`, `val.list`, and held-out `eval_30.list` splits from
  `Ortensia/Elaina-clean-v4`, precompute `ku-nlp/deberta-v2-large-japanese-char-wwm`
  `.bert.pt` with `blank_tone_id=2`, convert `litagin/Style-Bert-VITS2-2.0-base-JP-Extra`
  `G_0.safetensors` losslessly via `style_bert_vits2_rp.models.migration.convert_state`,
  and synthesize `eval_30.list` periodically with objective validation Mel L1 + HTML listening sheets.

### Phase 2 Affected Surfaces

- New Python package under `Tool/voice/sbv2_v4/l1_train/`:
  - `Tool/voice/sbv2_v4/l1_train/__init__.py`
  - `Tool/voice/sbv2_v4/l1_train/config.py`
  - `Tool/voice/sbv2_v4/l1_train/discriminators.py`
  - `Tool/voice/sbv2_v4/l1_train/losses_l1.py`
  - `Tool/voice/sbv2_v4/l1_train/ema.py`
  - `Tool/voice/sbv2_v4/l1_train/prepare_dataset.py`
  - `Tool/voice/sbv2_v4/l1_train/trainer.py`
  - `Tool/voice/sbv2_v4/l1_train/eval_l1.py`
- New unit tests: `Tool/voice/tests/test_sbv2_v4_l1.py`
- No modifications to `Voice/Engines/Style-Bert-VITS2/`, Rust/Tauri crates, Web UI, or `Startup/`.

### Phase 2 Verification & Real-Run Plan

- Local CPU tests (`uv run --no-project --python 3.11 --with torch --with numpy --with soundfile ...`):
  Verify MRD forward/backward shapes & finite gradients, Multi-Scale Mel L1 gradient flow & FP32 stability,
  EMA shadow tracking + inference state-dict export (`enc_q.*` stripped), v2->v3-RP `convert_state` +
  single-speaker `emb_g` initialization, masked duration discriminator loss, and `ruff check`.
- Colab A100-40GB / L4 / G4 (96 GB Blackwell) real runs:
  Pull `Ortensia/Elaina-clean-v4`, preprocess JP-Extra G2P + DeBERTa `.bert.pt`, run L1 training
  (baseline L4 `batch_size=6, segment_size=16384, epochs=100` on Account 1 + optimized 96 GB G4 run
  `Elaina_RP_v4_L1_G4Opt` on Account 2), upload best EMA `.safetensors` + `config.json` +
  `style_vectors.npy` + `eval_30` audio & HTML comparison sheets to private HF repo
  `Ortensia/Elaina-sbv2-v4-l1`, and stop Colab sessions immediately.

### Phase 2.1 (L1 Optimizer, Cosine Schedule, Bucketed Batching & 96 GB Long-Segment Tuning)

Upgrade `Tool/voice/sbv2_v4/l1_train/{config.py,trainer.py}` while preserving 100% `3.0.0-RP-JP-Extra`
and ONNX drop-in inference compatibility:

- **Decoupled Param-Group `AdamW` + Differential LR + CUDA Fused**:
  - Exclude `bias`, 1D norm/scale parameters (`ndim <= 1`), `weight_g` (weight-norm scales), and
    `emb_*` / `style` parameters from weight decay (`weight_decay=0.0`); apply configurable
    fine-tuning `weight_decay` (default `1e-4`) only to 2D+ Conv/Linear weight tensors.
  - Apply `text_encoder_lr_scale` (e.g. `0.5`) to pretrained `enc_p.*` / `dp.*` / `sdp.*` so
    317-utterance fine-tuning adapts acoustic decoder/flow/vocoder layers at full rate without
    overfitting text/duration priors; optional `disc_lr_scale` / `mrd_lr_scale` for discriminator
    balance; enable CUDA `fused=True` automatically when supported.
- **Warmup + Cosine Annealing LR Schedule (`lr_schedule="cosine"`)**:
  - Linear warmup over `warmup_epochs`, followed by cosine decay down to `min_lr_ratio * lr`
    (retaining `"exp"` as backward-compatible fallback) to eliminate late-epoch high-LR oscillation.
- **Length-Bucketed Batch Sampler (`use_bucket_sampler=True`)**:
  - Group utterances by spectrogram frame length with per-epoch intra-bucket jitter and shuffled
    batch order to cut zero-padding waste by ~30-50% and stabilize batch VRAM.
- **96 GB G4 Long-Segment Acoustic Window (`segment_size=32768`, `batch_size=16..20`, `epochs=200`)**:
  - Double training slice length from 0.37 s (`16384`) to 0.74 s (`32768`, 64 mel frames) so MPD,
    44.1 kHz MRD, and 16 kHz WavLM observe complete multi-syllable transitions and phrase endings
    without altering inference-time architecture.
- **Per-Model HF Artifact Isolation**:
  - Upload `eval` and `logs` under `eval/{model_name}` and `logs/{model_name}` (when distinct from
    default or always namespaced) so parallel runs do not overwrite each other.
- **Verification**:
  - Extend `Tool/voice/tests/test_sbv2_v4_l1.py` with deterministic CPU tests for param-group
    weight-decay/LR partitioning, cosine vs exp schedule bounds, length-bucketed batch sampler
    coverage, and 32768-sample MRD/Mel forward-backward; run `uvx ruff check`, `unittest`, and
    `npm --prefix elaina-rs/Web run check:docs`.

## Phase 3 (L2): Route-A Acoustic Prosody & Zero-Init Global Conditioning

### Root Cause Confirmed by Phase 2 Listening & Code Audit

In single-speaker `3.0.0-RP-JP-Extra` (`n_speakers=1`), `g = emb_g(0)` is constant across all
utterances, so `enc_p.encoder`, `sdp`, `dp`, `flow`, `dec`, and `enc_q` receive zero dynamic
emotion/prosody conditioning; `style_vec` is only added once at the bottom of `TextEncoder` and
comes from speaker-invariant `wespeaker` embeddings (centroid cosines 0.91-0.97, overlapping with
Anime vs DramaCD channel shift 0.9649). Purifying micro-style centroids (Route A) reduced
artifacts, while confirming that expressiveness requires wiring true acoustic prosody into `g`
and `enc_p`.

### Scope

Implement an isolated L2 training stack under `Tool/voice/sbv2_v4/l2_train/` that warm-starts
losslessly from `Elaina_RP_v4_L1_G4Opt_best_ema.safetensors` without touching
`Voice/Engines/Style-Bert-VITS2/` until blind A/B acceptance passes:

- **`ProsodyReferenceEncoder`** (`prosody_modules.py`):
  Lightweight `Conv2d + GroupNorm + SiLU` + `GRU` + bounded `64`-dim `LayerNorm + Tanh`
  bottleneck -> `256`-dim prosody embedding extracted from a randomly cropped (1.1-2.5 s) and
  lightly SpecAugment-masked 128-band 44.1 kHz Log-Mel reference segment to prevent text/content
  leakage. Uses `GroupNorm` (zero batch-size=1 BN drift).
- **Zero-Init Global `g` Modulation (`ZeroInitGlobalGMod`) & `enc_p` Output FiLM (`ZeroInitFiLM`)**:
  - Injects `g_eff = emb_g(sid) + intensity * ZeroInitGlobalGMod(prosody)` into all `gin_channels=512`
    paths (`enc_p.encoder`, `sdp`, `dp`, `flow`, `dec`, `enc_q`).
  - Applies `ZeroInitFiLM` to `enc_p` hidden state `x` before `dp` / `sdp` / `enc_p.proj`.
  - Strict zero-initialization guarantees bit-exact L1 equivalence at Step 0 and at `intensity=0.0`.
  - Applies 12% null-condition dropout during training so inference supports smooth
    `emotion_intensity` scaling (`0.0` neutral -> `1.0` anchor -> `1.3` enhanced) with either
    precomputed Route-A anchor vectors or live reference audio.
- **Two-Stage Warm-Start Trainer** (`trainer.py`):
  - Stage 1 (`freeze_base_epochs=8`): freeze `base` L1 weights so `prosody_enc` / `g_mod` /
    `enc_p_film` align cleanly to the L1 latent manifold and prove prosody uptake (logged via
    `val_mel_with_ref` vs `val_mel_null_ref`).
  - Stage 2: unfreeze full network with differential LR (`l2_adapter=2.0x`, `base_acoustic=0.6x`,
    `base_enc_p=0.3x`), decoupled weight decay, Cosine schedule, length-bucketed batching,
    `segment_size=32768`, 44.1 kHz MRD + FP32 Multi-Scale Mel + DurDisc + WavLM + EMA.
  - Inference overhead on RTX 4070 Laptop: < 2 MB weights, < 1 ms latency (anchor prosody vectors
    precomputed offline; pure `Linear/Conv/SiLU/Mul/Add` TRT-friendly ops).

### Phase 3 Affected Surfaces

- New Python package under `Tool/voice/sbv2_v4/l2_train/`:
  - `Tool/voice/sbv2_v4/l2_train/__init__.py`
  - `Tool/voice/sbv2_v4/l2_train/config.py`
  - `Tool/voice/sbv2_v4/l2_train/prosody_modules.py`
  - `Tool/voice/sbv2_v4/l2_train/trainer.py`
- New unit tests: `Tool/voice/tests/test_sbv2_v4_l2.py`
- No modifications to `Voice/Engines/Style-Bert-VITS2/`, Rust/Tauri crates, Web UI, or `Startup/`.

### Phase 3 Verification & Real-Run Plan

- Local CPU tests (`Tool/voice/tests/test_sbv2_v4_l2.py`):
  Verify bit-exact Zero-Init equivalence against raw `SynthesizerTrn` (`max_abs_diff < 1e-6`),
  Stage-1 frozen-base gradient flow into `prosody_enc`/`g_mod`/`enc_p_film`, random ref Mel
  cropping/masking safety on short clips, EMA `base.enc_q.*` stripping, and differential LR
  grouping; plus `uvx ruff check` and `npm --prefix elaina-rs/Web run check:docs`.
- Colab 96 GB G4 (`parallel-gpu-u2`) real run:
  Warm-start from finished `Elaina_RP_v4_L1_G4Opt_best_ema.safetensors`, train 120 epochs
  (`batch_size=16`, `segment_size=32768`, `bf16`), verify `val_mel_with_ref < val_mel_null_ref`,
  generate side-by-side Route-A anchor & `intensity ∈ {0.0, 1.0, 1.3}` listening HTML against L1,
  and upload artifacts to private HF `Ortensia/Elaina-sbv2-v4-l2`.

### Phase 3 Rollback & Compatibility Notes

- Rollback is removing `Tool/voice/sbv2_v4/l2_train/` and `Tool/voice/tests/test_sbv2_v4_l2.py`;
  L1 artifacts and active `Voice/Engines/Style-Bert-VITS2/` remain untouched.
- Phase 3 introduces new inference keys (`prosody_enc.*`, `g_mod.*`, `enc_p_film.*`) and optional
  `prosody_vec` + `emotion_intensity` inputs; Phase 5 will wire these into the RTX 4070 Laptop
  TensorRT / ONNX deployment pipeline only after listening acceptance passes.

### Phase 1.5.1 Multi-Segment Split (`Elaina - Other - Elaina`) Plan

To raise data utilization on multi-speaker blocks (where clean Elaina utterances bracket a brief
other-speaker interjection), extend the local curation workbench (`Tool/voice/sbv2_v4/workbench.py`)
with non-destructive multi-segment splitting:

- **Backward-compatible `curation_edits.json` schema**: add optional `segments` list
  (`[{"start", "end", "style", "text"}]`) alongside legacy single-clip `trim_start`/`trim_end`.
  Deleting down to 1 segment collapses cleanly back into single-clip mode.
- **Validation & Leak-Free Export**: validate each segment duration `>= 0.6s`, non-overlapping
  chronological ordering, and export multi-segment parents as `{clip_id}_p01.wav`,
  `{clip_id}_p02.wav`, ... with 10 ms cosine edge fades, inheriting the parent's `split`
  (`train`/`val`/`eval_30`) and marking `parent_clip_id`, `curation_split=True`,
  `needs_style_reembed=True`, and `needs_retranscribe` (when segment text is omitted).
- **Waveform & Keyboard UX**: render all kept segments on the waveform canvas, switch active
  segment via segment pills or canvas click, support one-key `X` split-at-cursor / add-segment-at-gap,
  `P` sequential preview of all kept segments, per-segment style/transcript editing, and queue
  filtering for split clips.
- **Verification**: extend `Tool/voice/tests/test_sbv2_v4_workbench.py` with a multi-segment
  HTTP + export round-trip test, run `uvx ruff check`, `unittest`, and `check:docs`, then restart
  the live local workbench daemon on `http://127.0.0.1:8765/`.
- **Single-Style + L2 Reference Anchor Mode (`--single-style`)**: per community SBV2 / AivisSpeech
  best practice and user decision, drop forced coarse emotion bucketing during curation (export
  clean single-bucket `Neutral`, relying on accurate Japanese punctuation `？/！/、/。/……` + DeBERTa
  for syntax/intonation), and replace the coarse style bar with one-key `★` reference-audio starring
  (`F`) + freeform fine-grained tone tags exported to `reference_anchors.json` for L2 inference.

### Phase 1.5.2 Data Hygiene (EP12 Alternate-Voice Guard) & 《魔女之旅》 OpenJTalk Lexicon

1. **Workbench EP12 Alternate-Persona Review Flag** (`Tool/voice/sbv2_v4/workbench.py`):
   - Episode 12 (*A Tale of All the Ashen Witches*) contains multiple alternate-world Elaina
     personas (violent/childish/gloomy) whose vocal timbres diverge from main Elaina.
   - Detect EP12 provenance (`anime_ep12` / `ep12` in `source_asset_id` or `clip_id`), display a
     prominent `⚠️ EP12 异变声线复核` warning badge in the workbench UI, and add a dedicated
     `⚠️ EP12 复核` queue filter so alternate voices can be audited and rejected cleanly.
2. **《魔女之旅》 Custom `pyopenjtalk` User Dictionary** (`Tool/voice/sbv2_v4/g2p_lexicon.py`,
   `Tool/voice/sbv2_v4/elaina_openjtalk_dict.csv`):
   - Maintain a versioned OpenJTalk/MeCab user dictionary CSV for *Majo no Tabitabi* proper nouns
     and signature phrases (`イレイナ`, `フラン`, `サヤ`, `ミナ`, `アムネシア`, `アヴィリア`,
     `ロベリア`, `シーラ`, `ニケ`, `灰の魔女`, `星屑の魔女`, `炭の魔女`, `暗夜の魔女`,
     `魔女の旅々`, etc.) with verified Katakana readings and pitch-accent (`accent/mora`) entries.
   - Provide portable helper APIs (`compile_user_dict`, `apply_user_dict`, `verify_lexicon`) that
     compile to a runtime `.dic` without hard-coded paths and report explicit `supported` /
     `degraded` / `unsupported` status when `pyopenjtalk` is unavailable.

3. **Phase 1.6 Clean-Slate Native Rebuild (`Ortensia/Elaina-native-v1`)**:
   - Discard all legacy `v3-v7` slice boundaries and `dedup_v7` skips; re-slice the full 12.3h lossless CD + 24-bit BD anime/preview masters from scratch with speaker-change-aware micro-merges (`<=0.14s`, cosine `>=0.72`), RMS-valley splitting for long monologues, `expressive_rescue` + `needs_trim` tiers, and uncompressed track-level gain.
   - Persist separated 24-bit/44.1 kHz BS-RoFormer vocal stems under `Ortensia/Elaina-native-v1/vocal_stems/` so downstream re-slicing never repeats separation.

### Phase 5.1 RTX 4070 Laptop & `elaina-rs` (React + Tauri v2) Native Runtime Blueprint

Consolidating validated architecture from `Data/tts_rtx_4070_laptop.html` and
`Data/tensorrt_tts_react_tauri_v2.html` while keeping 800h JP-Extra acoustic priors intact and
fixing all 5 audited prototype defects:

- **Offline DeBERTa Hidden-State Distillation** (`Tool/voice/sbv2_v4/deberta_distill/`):
  - Distill `ku-nlp/deberta-v2-large-japanese-char-wwm` (`328.5M`, `hidden_states[-3]`, `1024`-dim)
    into same-vocab `ku-nlp/deberta-v2-tiny-japanese-char-wwm` (`6.40M`, 3 layers, `hidden=192`) +
    2-layer MLP projector (`192 -> 512 -> 1024`) using masked `MSE + Cosine + sentence-mean Cosine`
    with `1.5x` weight on Japanese punctuation tokens on pure Japanese text (zero Elaina audio
    consumed; runs offline on Colab L4).
  - Capacity fallback: if 3-layer `tiny` hits a cosine ceiling and degrades question/intonation
    quality in blind A/B listening on frozen L1/L2, promote to a 4- or 6-layer student pruned from
    same-vocab `ku-nlp/deberta-v2-base-japanese-char-wwm` (`hidden=768`, ~40–55 MB in FP8, `< 3 ms`).
  - Acceptance gate: held-out `eval_30` cosine/MSE tracking + blind A/B audio comparison against
    full `deberta-v2-large` using the same frozen L1/L2 acoustic model.
- **Latent-`z` Split + Single 64-Frame Sliding-Chunk Vocoder CUDA Graph (`libnvinfer_lean`)**:
  - Runtime host inside `elaina-rs`: Safe Rust + ~250-line C++17 C-ABI shim linking
    `libnvinfer_lean` (version-compatible lean runtime, zero Python/PyTorch runtime dependency).
  - Pure-Rust frontend: `jpreprocess` (pure-Rust OpenJTalk with accent-sandhi rules, compiling
    `Tool/voice/sbv2_v4/elaina_openjtalk_dict.csv`) + HuggingFace `tokenizers` crate (exact 22,012
    char-wwm vocab) producing `(phoneme_ids, tone_ids, bert_ids, word2ph)`.
  - **Algebraic Front-End Fusion (Zero-Approximation, Zero Retraining)**: fuse the distilled
    DeBERTa student's final linear layer (`d -> 1024`) with `TextEncoder.bert_proj` (`1024 -> 192`)
    offline into a single `d -> 192` projection *before* `gather(word2ph)`, shrinking `word2ph`
    memory traffic by `5.33x` while remaining 100% compatible with linear `assist_text` mean pooling.
  - **Engine 1 (Front-End + `SDP` + `Flow` Micro-Graph)**: takes `(phoneme_ids, tone_ids, bert_ids,
    word2ph, prosody_vec, emotion_intensity, assist_text_vec, sdp_ratio, noise_scale, noise_scale_w,
    length_scale)` + host-generated pinned Gaussian noise (`d_z_noise`, `d_sdp_noise`) and emits
    exact frame count `T_frame` + 192-dim latent sequence `z` with zero phoneme-bucket silence
    waste and no 256-phoneme length cap.
  - **Engine 2 (Single Fixed 64-Frame Streaming Chunk Vocoder CUDA Graph)**: replaces 4 frame-bucket
    vocoder contexts with **1 single fixed-shape static CUDA Graph** (`64` core frames ≈ `0.74 s`
    + `12–16` left/right receptive-field context frames for stock HiFi-GAN, `4–8 ms` cosine OLA at
    chunk boundaries, verified `max_abs_diff < 1e-4` against full-utterance synthesis). Keeps even
    stock HiFi-GAN intermediate activations well inside AD106's 32 MB L2 cache and streams the first
    `0.74 s` chunk to WASAPI in ~2–4 ms.
  - Capture with `cudaStreamCaptureModeThreadLocal` on a highest-priority stream
    (`cudaStreamCreateWithPriority`), aliasing a single user-managed device scratch arena via
    `ExecutionContextAllocationStrategy::kUSER_MANAGED` + `setDeviceMemoryV2` (optional Ada L2
    persisting cache window via `cudaLimitPersistingL2CacheSize`, strictly reset on L1/L2 demotion).
  - Conditional L3 vocoder fallback: evaluate lossless BD L1 first; if high-frequency aliasing
    remains, adopt pretrained `Vocos` with 100% pure-convolution `F.conv_transpose1d` fixed Hann
    Fourier basis (eliminating complex `torch.istft` TRT CPU fallbacks without custom C++
    `SnakeBeta` plugins that complicate `nvinfer_lean`).
- **Tauri v2 + React Native Audio, Lip-Sync & Prosody Polish**:
  - **Single Dedicated OS-Thread TTS Actor**: owns `ElainaEngine` / CUDA context exclusively so
    CUDA capture/destroy never races across threads and never blocks Tokio async commands.
  - **Zero PCM over Tauri JSON IPC**: Actor writes 44.1 kHz `f32` PCM (resampled to 48 kHz if OS
    WASAPI device locks to 48 kHz) into a lock-free `ringbuf` SPSC consumed directly by native
    `cpal` (WASAPI low-latency), aligned with `elaina-rs`'s existing voice/MascotCanvas pipeline.
  - **60 Hz Telemetry Channel**: push only lightweight `TtsStreamEvent` (`ClauseStarted`,
    `LipSyncFrame { rms, vowel_a..o }`, `Finished`, `Interrupted`) over `tauri::ipc::Channel`,
    writing mouth parameters directly to canvas refs with zero 60 Hz React re-renders.
  - **Clause Chunking + Cross-Clause Context + Millisecond Barge-in + L2 Reference Anchors**:
    split streaming LLM output on Japanese clause boundaries (`。/！/？/、`); prepend left context
    (previous ~6 chars, plus right lookahead ~4 chars whenever buffered) into distilled DeBERTa
    before slicing the current clause; stitch clauses with target-RMS loudness smoothing + 12 ms
    cosine crossfades (+ optional subtle 35–60 ms lossless Elaina breath pool); interrupt in
    `< 1 ms` via `AtomicU64` `epoch` flush; and bind per-anchor `(sdp_ratio, noise_scale,
    noise_scale_w, length_scale)` defaults + `slerp` + optional LLM `assist_text` (`0.3–0.4`
    weight) to curated `reference_anchors.json`.
- **NVIDIA Optimus Battery D3cold Guard, Speculative Prewarm & Cross-Device Fallback**:
  - **Lazy Cold Start + LLM-Shadow Speculative Prewarm**: boot `elaina-rs` in `L2DeepSleep` (zero
    CUDA context until first speech). When the user sends a message, React fires a non-blocking
    `prewarm_tts` command during the 200–600 ms LLM first-clause wait window to silently wake
    `L2 -> L0` and run a 0.5 ms dummy vocoder chunk that lifts AD106 from P8 (210 MHz) to P0
    before the first clause arrives.
  - **L0 Active** (~225–350 MB VRAM): weights + single shared scratch + single 64-frame vocoder
    CUDA Graph, leaving `> 7 GB` VRAM free on RTX 4070 Laptop 8 GB for local LLM / games.
  - **L1 Warm Standby** (AC power, idle >= 60 s): destroy CUDA Graph + `setDeviceMemoryV2(nullptr, 0)`
    + `cudaFree` shared scratch arena (~203 MB weights resident, millisecond wake).
  - **L2 Deep Sleep** (on battery, OR L1 idle >= 5 min, OR NVML free VRAM < 1 GB): unload engine,
    release CUDA primary context (`cudaDeviceReset` or isolated worker child exit, verified on real
    laptop for D3cold 0W), and suspend the NVML watchdog on `Condvar::wait` (zero periodic NVML
    polling so Optimus never wakes AD106); keep `.engine` in OS `mmap` cache for ~20–50 ms wake.
  - **Eco-Mode / Non-NVIDIA Fallback**: ship quantized `.onnx`, compile SM 8.9 `.engine` lazily
    into `app_local_data_dir()`, and report explicit `degraded` fallback to `ort` (DirectML / CPU)
    when the laptop runs in iGPU Eco mode or on non-NVIDIA hardware.
- **Dialogue Middleware Alignment (`elaina-rs` Zero-Local-LLM Prompt Compiler & Stream Contract)**:
  - Keep existing structured **NDJSON `companion_beat` / `StageBeat`** contract
    (`prompt_contract.rs`, `companion_stream.rs`, `beat.rs`) rather than regressing to fragile
    delimiter-based text tags (`[emotion|action]JP‖ZH`), preserving native `tool_calls`, strict
    anti-injection validation, and multi-speaker VN Theater fields (`speakerId`, `camera`,
    `sceneDirective`, `presenceLevel`, `pauseAfterMs`).
  - **Prompt Caching Static/Dynamic Split (`prompt_builder.rs`)**: pin all static instructions
    (base persona, continuity/tool policies, language & emotion-style rules, `LumosPromptContract`,
    `REQUEST_INTERPRETATION_POLICY`) at the byte-identical prefix of `system_prompt`; move all
    per-turn dynamic blocks (`dynamic_state`, `life_state`, `interruption`, `ELAINA_SHARED_CONTEXT`,
    `ELAINA_HANDBOOK_REFERENCE`, `elaina.dialogue-context.v1`) to the trailing section or latest
    `user` dynamic envelope (retaining `escape_reserved_context_markers`) instead of prepending
    dynamic JSON to `system_prompt` so cloud prefix caching hits cleanly.
  - **Optional v4/v5 Prosody Extensions on `CompanionBeat` / `StageBeat`**: add backward-compatible
    optional fields (`prosodyAnchor`, `styleWeight`, `assistText`) alongside legacy 6-value
    `emotion` so the LLM can drive unlimited curated L2 `reference_anchors.json` targets and
    DeBERTa `assist_text` mood steering.
  - **Speech-First Latency & v4/v5 Acoustic Sanitization (`tts_preflight/text.rs`, `local_tts/text.rs`)**:
    order `speech` ahead of `spokenZh` (or allow early TTS dispatch once `speech` completes inside a
    short beat) paired with LLM-shadow `prewarm_tts`; add a lightweight English/tech-term ->
    Katakana map ahead of `jpreprocess` + `elaina_openjtalk_dict.csv`; and update
    `normalize_style_bert_punctuation` for punctuated v4/v5 models so repeated ellipses fold to a
    single `…` hesitation pause instead of flattening all `…` into `、` / `。`.
- **Phase 2.2 Deterministic Validation & Best-EMA Selection Guard (Pre-v6 Re-Run)**:
  - **Root cause found in `v5_L1`**: `evaluate_validation_mel` called `raw_g(...)` without isolating RNG, causing `commons.rand_slice_segments` and posterior `z` sampling to vary across epochs; combined with unguarded `is_best` selection, underfit `E20 (560 steps, eval30_dur_ratio=0.946x)` locked `best_ema` by `0.003` Mel L1 over converged `E60–E120 (1.016x–1.046x)` and cascaded into `v5_L2` warm-start and Phase 5.2 ONNX export.
  - **Fix**: Wrap `evaluate_validation_mel` in `torch.random.fork_rng(...)` seeded deterministically (`eval_seed`, default `12345`) for exact cross-epoch slice parity without mutating training RNG; add `min_best_epoch` guard to `Phase2L1Config` (`0` = auto `round(0.4 * epochs)` when `epochs >= 40`, else `1`, with guaranteed final-epoch fallback) and record `best_eligible` in `eval_history`.
  - **Affected files & tests**: `Tool/voice/sbv2_v4/l1_train/config.py`, `Tool/voice/sbv2_v4/l1_train/eval_l1.py`, `Tool/voice/sbv2_v4/l1_train/trainer.py`, `Tool/voice/tests/test_sbv2_v4_l1.py`.

### Phase 4 (Unified Architecture): Single-Stage Non-Collapsible Style-Prosody & Cumulative-Rounding Fast Tempo

#### Root Causes Identified by End-to-End Architecture Audit (`v6_L1` / `v6_L2` Diagnosis)

1. **Hard-coded duration gradient detach**: `StochasticDurationPredictor`, `DurationPredictor`, and `DurationDiscriminator` in `style_bert_vits2_rp/models/models.py` call `torch.detach(x)` and `torch.detach(g)`, blocking `loss_dur` from sending any gradient to `enc_p_film` or `g_mod` (`0.00s` anchor duration variance).
2. **L1 train/infer `style_vec` mismatch & wrong SSL space**: L1 trained with per-clip WeSpeaker `wav.npy` (speaker-ID space) but inferred `--single-style` with a single calm-dominated global mean `style_vectors[0]`, suppressing anger on polite-form exclamations (`〜ましょう！`).
3. **L2 posterior shortcut & zero-init saddle**: `enc_q(y)` observes full ground-truth spectrogram `y` (`45x loss_mel` shortcut), while `ZeroInit` `fc2(weight=0, bias=0)` + per-clip Mel 2D z-score + `64x` Conv2d downsampling collapsed all 49 anchors to `cos = 0.999556`.
4. **Fast-tempo `torch.ceil` quantization trap**: `torch.ceil(w * length_scale)` with `add_blank=True` pins blank (`w≈1`) and short consonant (`w≈1.8`) tokens at `1` and `2` frames (`0%` speedup at `0.75x`) while truncating only vowels, and Phase 5 `exporter.py` only exported L1 (`SynthesizerTrn`).

#### Scope & Affected Surfaces

- Replace the split L1+L2 wrapper flow with a single-stage unified package under `Tool/voice/sbv2_v4/unified_train/`:
  - `Tool/voice/sbv2_v4/unified_train/__init__.py`
  - `Tool/voice/sbv2_v4/unified_train/config.py`
  - `Tool/voice/sbv2_v4/unified_train/prosody_features.py`: leak-free offline extractor producing fixed 256-D `*.emo_prosody.npy` (`[245D train-fit whitened PCA of frozen paralinguistic emotion SSL | 3D Arousal/Dominance/Valence z-scores | 8D physical prosody z-scores: log_rms, f0_med_st, f0_iqr_st, f0_p95_st, spectral_tilt_db, high_band_ratio, voiced_ratio, net_speaking_rate]`) plus rare-emotion oversampling weights.
  - `Tool/voice/sbv2_v4/unified_train/model_unified.py`: `SynthesizerTrnUnified` decoupling speaker identity (`g_spk = emb_g(sid)` only into `enc_q` and `dec`) from bias-free zero-init `s_vec [B, 256]` conditioning across `enc_p` (`style_proj` + `prior_film`), un-detached `SDP`/`DP` (`sdp_style_cond`, `dp_style_cond`), and `Flow` (`flow_style_adapter`), plus `compute_durations_rounded` (elastic punctuation compression + blank-aware cumulative rounding).
  - `Tool/voice/sbv2_v4/unified_train/trainer.py`: Expressive rare-mode oversampled bucket sampler (`ExpressiveBucketBatchSampler`), Stage-1 text-frozen style/duration alignment + Stage-2 full joint lossless fine-tuning, deterministic validation (`ref_s_vec` vs `null_s_vec` gain), curated anchor bank export, and HF upload.
  - `Tool/voice/sbv2_v4/unified_train/acceptance_suite.py`: Versioned 6-category Elaina Roleplay & Persona Acceptance Benchmark featuring mandatory anime opening/ending narcissistic self-Q&A (evaluated in both single-pass and two-beat theatrical-pause anchor-switched synthesis via `stitch_two_beat_clauses`, including EP09 tragic and Drama CD self-deprecating variants), polite cold rage & fierce scolding (Row #05/#07 + wallet fury), smug/money-loving tease, fast tsukkomi & `1.00x -> 1.47x` cumulative-rounding tempo sweep, warm Fran-sensei/companion dialogue, and whisper/somber monologue.
- Update `Tool/voice/sbv2_v4/export_trt/exporter.py` so `Engine1LatentZ192` natively exports both `SynthesizerTrn` and `SynthesizerTrnUnified` (including `prior_film`, styled `SDP`/`DP`, `flow_style_adapter`, and cumulative duration rounding) with identical 11-input ONNX ABI.
- Add deterministic CPU tests in `Tool/voice/tests/test_sbv2_v4_unified.py` and extend `Tool/voice/tests/test_sbv2_v4_export_trt.py`.
- No changes to `Voice/Engines/Style-Bert-VITS2/`, Rust/Tauri crates, Web UI, or `Startup/` in this step.

#### Path/OS Compatibility, Verification, Real-Run, Startup Sync & Risks

- **Path/OS compatibility**: `pathlib.Path` root discovery only; lazy ML imports (`transformers`, `torchaudio`) with explicit `supported`/`degraded`/`unsupported` capability status on CPU/Windows and Linux/Colab.
- **Verification**: `uvx ruff check Tool/voice/sbv2_v4 Tool/voice/tests/test_sbv2_v4_*.py`, full 7-suite `unittest`, and `npm --prefix elaina-rs/Web run check:docs`.
- **Real-run plan**: On Colab 96 GB Blackwell G4 (`high-gpu-a1`), pull lossless `Ortensia/Elaina-clean-v7` (`elaina_clean_v7_bundle.zip`), extract 256-D `audeering/wav2vec2-large-robust-12-ft-emotion-msp-dim` + 8D physical prosody features, warm-start from `Elaina_RP_v6_L1` (`l1_latest.pt` + `best_ema`), train `Elaina_RP_v7_Unified`, export Phase 5 ONNX bundle, and generate an A/B listening page testing held-out Row #05 anger transfer and `1.0x -> 1.45x` cumulative-rounding + `speaking_rate_z` fast speech.
- **Startup sync plan**: Not applicable (Python training/export toolchain only).
- **Rollback/follow-up risks**: Isolated under `Tool/voice/sbv2_v4/unified_train/` and backward-compatible in `export_trt/exporter.py`; existing `v6` checkpoints remain intact. `v7` WAVs still carry Phase 1 peak ceiling until L4 `v8` track-level `-18 dBFS` mining finishes, so `spectral_tilt_db` and `audeering` arousal/dominance/valence carry primary vocal-effort signal on `v7`.
- **Affected Surfaces & Verification**:
  - `Tool/voice/sbv2_v4/workbench.py`, `Tool/voice/sbv2_v4/g2p_lexicon.py`,
    `Tool/voice/sbv2_v4/elaina_openjtalk_dict.csv`, `Tool/voice/sbv2_v4/deberta_distill/`,
    `Tool/voice/sbv2_v4/export_trt/` (Phase 5.2 algebraic DeBERTa `d -> 1024 -> 192` fusion,
    latent-`z` Engine 1 wrapper, and fixed 64-frame + context sliding-chunk Engine 2 vocoder
    with cosine OLA equivalence verification), and unit tests under `Tool/voice/tests/`.
  - Future Phase 5.3 runtime integration: `elaina-rs/crates/core`, `elaina-rs/crates/tauri`,
    `elaina-rs/Web/src/` (gated by `cargo check --workspace`, `cargo test`, `npm run build`,
    `deploy-debug.ps1`, and real RTX 4070 Laptop D3cold / latency measurement).
  - Local gates (current): `uvx ruff check`, `unittest`, and `npm --prefix elaina-rs/Web run check:docs`.
  - Remote real-run: Colab L4 (`phase3-a1`) offline DeBERTa distillation (`Base-8L` frozen
    `bert_proj` prosodic subspace) + Colab G4 (`parallel-gpu-u2`) lossless BD Option A,
    `Elaina-clean-v5` assembly (363 lossless v3 + 394 hand-curated segments + 24 anchors),
    and `Elaina_RP_v5_L1` -> `Elaina_RP_v5_L2` training + ONNX export validation.

### Phase 4.2: Ellipsis Hygiene, Compact 48-PC Prosody & Prior-Through-Vocoder Emotion Supervision (`v7.1` Method Probe)

Root-cause diagnosis of `Elaina_RP_v7_Unified` listening issues:
1. **Ellipsis (`……` / `......`) phantom groans**: `style_bert_vits2_rp` normalizer turns `…` into `...` without collapsing repeats, expanding `……` into 6 consecutive `.` punctuation tokens (`12` tokens after blank interspersion). Whisper transcripts aligned breaths/sighs/room tone onto `……` during MAS, causing `-17 dBFS` phantom moaning across `1.0–1.8s` spans on `……` prompts (`M02`, `Q01`, `Q05`).
2. **Zero acoustic gradient into emotion adapters (`prosody_mel_gain = 0.00000`)**: `enc_q` and `dec` strictly excluded `s_eff`, so 45x Mel loss and `WavLMDiscriminator` delivered zero gradient to `prior_film`/`style_proj`. Only 1.0x single-mode KL drove `s_eff`, fading to `kl_gain = +0.0246` by Epoch 55.
3. **245-D whitened PCA noise & no-decay `"style"` bug**: Full-rank whitening amplified tail noise across `245` dims while `_is_no_decay_param` exempted Linear weights containing `"style"` from AdamW weight decay, enabling memorization on `token_bert` instead of generalizing prosody.

Planned scope:
- Add `Tool/voice/sbv2_v4/text_hygiene.py` (`sanitize_training_transcript`, `split_and_sanitize_inference_clauses`, `synthesize_clauses_with_pauses`) and wire `sanitize_ellipsis` into `Tool/voice/sbv2_v4/l1_train/{config.py,prepare_dataset.py}`.
- Fix `_is_no_decay_param` and add `L1WavLMLoss.feature_matching_only` in `Tool/voice/sbv2_v4/l1_train/trainer.py`.
- Upgrade `Tool/voice/sbv2_v4/unified_train/prosody_features.py` (`active_pca_dim=48`, damped power whitening, non-ep12/vc disjoint 3-medoid anchors), `model_unified.py` (`token_bert_dropout`, `sample_prior_latent_aligned`), `config.py` / `trainer.py` (grad-isolated Prior-Through-Vocoder Mel + WavLM prior losses + contrastive batch margin + `prior_mel_gain` validation), and `acceptance_suite.py` (clean clause-split synthesis helpers).
- Verification & Real-run: `uvx ruff check`, `unittest` (`test_sbv2_v4_*.py`), live G4 `Elaina_RP_v7_1_Probe` on isolated `dataset_v7_v71`, plus `check:docs`.

### Phase 4.3: Clean-Slate `Elaina-native-v1` (61m Dry Snapshot) Training & Curated `Tag_*` Centroid Anchors

- Scope: Export a non-destructive pure-dry snapshot (`12_native_v1_snap61m_clean`: `status == "kept"` and `not needs_bgm_cleanup`, `~1,349` parent clips -> `~1,393` segments / `~61.25 min`, 44.1 kHz PCM_16 with preserved dynamics and 10 ms edge fades) into a stratified leak-free `train` / `val (64)` / `eval_30 (28)` split without touching `12_native_v1_candidates/curation_edits.json` or interrupting the active `:8767` workbench; extend `Tool/voice/sbv2_v4/unified_train/prosody_features.py` so `extract_dataset_unified_prosody` builds norm-preserving `Tag_{tag}` centroids for each curated `reference_anchors.json` emotion tag and records `auto_anchor_pairwise_cos_mean`; free cached CUDA blocks in `unified_train/trainer.py` on Stage-2 transition (`epoch == freeze_text_epochs + 1`); run exact-span CUDA `openai/whisper-large-v3` re-transcription on trimmed/split segments lacking custom text, train `Elaina_RP_v8_NativeV1` (`48-PC`, `bs`/`segment_size` matched to snagged `G4`/`H100`/`A100` VRAM) to `Ortensia/Elaina-sbv2-v8-native`, export Phase 5 ONNX, and generate the 7-category A/B listening suite (`v8_native_v1_acceptance.html`).
- Affected surfaces: `Tool/voice/sbv2_v4/unified_train/{prosody_features,trainer}.py`, `Tool/voice/tests/test_sbv2_v4_unified.py`, `elaina-rs/Docs/programs/SBV2_RP_V4_UPGRADE_PLAN.md`.
- Compatibility & Verification: `uvx ruff check`, `unittest` (`test_sbv2_v4_unified.py`), `check:docs`, live Colab training/export, and 200 ms dB envelope check on `……` prompts + `:8766` HTTP 200 verification.

### Phase 4.4: Eliminate Phase-Incoherent Prior-Vocoder Buzz via Forward Flow KL-Contrastive Supervision (`v8.1`)

Root-cause diagnosis of `Elaina_RP_v8_NativeV1` metallic electronic buzz on voiced vowels:
1. **8-way ablation (`CPP` harmonicity on held-out val utterance)**: studio GT = `0.822`, `v8` posterior `dec(enc_q(y))` = `0.906` (`base.enc_q` + `base.dec` + `GeneratorEMA` + `--preserve-dynamics` are 100% clean), pretrained `G_0` prior inference = `1.265`, full `v8` prior inference = `0.627`, and `v8` prior `z` decoded through untouched `G_0` `dec` = `0.566` — isolating 100% of the artifact inside `base.flow(..., reverse=True)`.
2. **Exact mechanism**: Phase 4.2 optimized non-adversarial pointwise L1 losses (`c_mel_prior=8.0`, `c_z_prior=1.5`, `c_wavlm_prior=2.0`) through `z_prior = flow^-1(m_p + 0.55 * sigma_p * eps)` without any phase-sensitive `MPD`/`MRD` discriminator on `o_prior`. Because `m_p` is piecewise-constant per phoneme and random `eps` lacks glottal phase, `flow^-1` learned phase-cancelling averaging + frame-rate modulation sidebands (`86.13 Hz`).
3. **Phase-free replacement (`c_kl_contrast`)**: disable pointwise inverse-flow losses (`c_z_prior=0.0`, `c_z_contrast=0.0`, `c_mel_prior=0.0`, `c_wavlm_prior=0.0`) by default and supervise emotion discrimination purely in the exact phase-coherent forward-flow direction (`z_p = flow(_z, g_flow(s_eff))`), pairing `kl_true_ex` with detached shuffled-anchor `kl_shuf_ex` via contrastive margin `relu(kl_contrast_margin + kl_true_ex - kl_shuf_ex)` while updating checkpoint scoring so no inverse-prior blur is rewarded.
- Affected surfaces: `Tool/voice/sbv2_v4/unified_train/{config,trainer}.py`, `Tool/voice/tests/test_sbv2_v4_unified.py`, `elaina-rs/Docs/programs/SBV2_RP_V4_UPGRADE_PLAN.md`.
- Compatibility & Verification: backwards-compatible dataclass defaults (callers can still inspect fields without ABI breaks), `uvx ruff check Tool/voice/sbv2_v4 Tool/voice/tests/test_sbv2_v4_*.py`, `python3 -m unittest Tool/voice/tests/test_sbv2_v4_unified.py -v`, `npm --prefix elaina-rs/Web run check:docs`, plus live G4 `Elaina_RP_v8_1_CleanFlow` run (surgical warm-start keeping `v8` `enc_q`/`dec`/lexical-`enc_p`/discriminators while restoring clean `G_0` `flow`/`enc_p.proj`/`sdp`/`dp`, Step-0 `CPP >= 0.80` gate, 24 epochs, Phase 5 ONNX, and listening audit on `:8766`).

### Phase 6 Stock Official FP32 Deployment (`Elaina_Official_JPExtra_Studio_e200_s18693`) & Neutral-Only Voice Policy

- **Scope**:
  - Install stock official FP32 `Style-Bert-VITS2 2.7.0-JP-Extra` checkpoint `Elaina_Official_JPExtra_Studio_e200_s18693` (trained on 736 dual-ASR aligned studio-dry Drama CD/PV clips, 200 epochs / 18,693 steps, zero architecture hacks) into local `Voice/Engines/Style-Bert-VITS2/model_assets/` and export its FP32 ONNX graph into `Voice/Engines/Style-Bert-VITS2/onnx-runtime/models/` via `elaina-rs/scripts/tts_onnx/export_model.py`.
  - Update local runtime selectors (`Config/setting.yaml`, `Voice/Engines/Style-Bert-VITS2/onnx-runtime/runtime-settings.json`, `rp-deployment.json`) to `Elaina_Official_JPExtra_Studio/Elaina_Official_JPExtra_Studio_e200_s18693`.
  - Per user listening decision ("不要搞风格特化了，效果不好"), remove multi-style specialization in `Characters/Elaina/Voice/voice.yaml` by mapping all `style_overrides` (`Normal`, `Happy`, `Angry`, `Sad`) to `Neutral` so single-style stock inference runs cleanly without forced style switching.
- **Affected surfaces**:
  - Tracked: `Characters/Elaina/Voice/voice.yaml`, `elaina-rs/Docs/programs/SBV2_RP_V4_UPGRADE_PLAN.md`.
  - Local/untracked runtime assets: `Voice/Engines/Style-Bert-VITS2/model_assets/Elaina_Official_JPExtra_Studio/`, `Voice/Engines/Style-Bert-VITS2/onnx-runtime/{models/Elaina_Official_JPExtra_Studio,runtime-settings.json,rp-deployment.json}`, `Config/setting.yaml`.
  - No Rust/Tauri/Web/Startup binary changes.
- **Verification & Real-Run Plan**:
  - Run `export_model.py` (includes `onnx.checker.check_model` + finite nonzero CPU synthesis check + externalized weight publish).
  - Run live ONNX Runtime CUDA synthesis smoke via `Voice/Engines/Style-Bert-VITS2/venv-onnx-rp` loading `Elaina_Official_JPExtra_Studio/Elaina_Official_JPExtra_Studio_e200_s18693` with `style=Neutral` and `use_assist_text=False`, verifying valid 44.1 kHz WAV output and latency.
  - Run `npm --prefix elaina-rs/Web run check:docs`.
- **Rollback**:
  - Previous `Elaina_RP_v3_200ep_b16` weights and ONNX exports are retained untouched; revert `Config/setting.yaml`, `runtime-settings.json`, `rp-deployment.json`, and `Characters/Elaina/Voice/voice.yaml` to roll back.

### Phase 6.1 Pure-Rust In-Process ONNX Execution (`elaina-tts-native` + `ort` + `jpreprocess`)

- **Scope**:
  - Replace the placeholder `UnavailableBackend` in `elaina-rs/crates/core/src/infra/providers/tts_elaina_native.rs` with a real in-process Rust ONNX Runtime backend (`OrtStockSbv2Backend`) in `elaina-rs/crates/tts-native/` so Elaina synthesizes Japanese speech directly inside the Rust/Tauri process with zero Python and zero PyTorch.
  - Extend `bundle.rs` to discover the prepared stock official `2.7.0-JP-Extra` ONNX bundle under `Voice/Engines/Style-Bert-VITS2/onnx-runtime/` (`runtime-settings.json`, `models/<default_model>.onnx`, `bert/model_fp16.onnx`, `bert/deberta-v2-large-japanese-char-wwm/vocab.txt`, `model_assets/<family>/style_vectors.npy`, and dynamic ORT library directory) without hard-coded drive letters.
  - Add pure-Rust Japanese G2P (`jp_g2p.rs`, using `jpreprocess` with bundled `naist-jdic`, exact SBV2 `SYMBOLS`, `LANGUAGE_ID_MAP["JP"]=1`, `LANGUAGE_TONE_START_MAP["JP"]=6`, `add_blank` interspersing, and character-level `vocab.txt` DeBERTa tokenizer) and pure-Rust ORT dynamic-load CUDA/CPU backend (`ort_backend.rs`, `ort = "=2.0.0-rc.11"`, `load-dynamic` + `cuda`, reading row 0 `Neutral` from `style_vectors.npy`, zero style specialization).
  - Update local untracked `Config/setting.yaml` to set `runtime.models.tts_primary.provider: elaina-native-tts`.
- **Compatibility & Platform Notes**:
  - Uses `ort` `load-dynamic` (no compile-time CUDA SDK dependency); Windows CUDA/cuDNN DLL directory registration sits behind `#[cfg(windows)]` with portable non-Windows fallback; reports `Supported` (CUDA), `Degraded` (CPU fallback), or `Unsupported` (missing bundle/dylib).
- **Verification & Real-Run Plan**:
  - `cargo test -p elaina-tts-native --features ort-runtime` (unit tests for G2P/tokenizer/npy parser + real end-to-end Rust ONNX CUDA synthesis producing a valid 44.1 kHz WAV from `Elaina_Official_JPExtra_Studio_e200_s18693.onnx`).
  - `cargo check --workspace` and `cargo test -p elaina-core tts`.
  - Rebuild and sync debug executable to repository `Startup/` via `pwsh -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart`.
  - `npm --prefix elaina-rs/Web run check:docs`.
- **Rollback**:
  - Revert `elaina-rs/crates/tts-native/`, `elaina-rs/crates/core/Cargo.toml`, and `tts_elaina_native.rs`; `onnx-runtime` model assets remain untouched.

### Phase 6.2 Remove Waiting Speech Filler Cues (`waitingSpeech.ts`)

- **Scope**:
  - Per user request ("我觉得直接删除算了，没有这个必要，我们的延迟很低了"), remove the waiting-speech filler subsystem (`Web/src/Service/waitingSpeech.ts`, `Web/src/Service/useCompanionWaitingSpeech.ts`) and its wiring in `Web/src/App.tsx`, `Web/src/Service/useCompanionEventBridge.ts`, and `Web/scripts/check-companion-speech-ownership.mjs`.
  - Eliminates background pre-synthesis of 11 waiting phrases on startup and automatic filler lines before each dialogue reply.
- **Verification & Real-Run Plan**:
  - `npm --prefix elaina-rs/Web run build` (typecheck + ownership/docs gates + Vite bundle).
  - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart` (rebuilds debug `elaina-tauri` embedding the updated `Web/dist/` and syncs `Startup/elaina-tauri-debug.exe`).
- **Rollback**:
  - Restore the two deleted files and the 3 call-site diffs from Git history.

### Phase 6.3 Disable Pre-Generated & Canned Speech Paths

- **Scope**:
  - Per user request ("把这些给关了吧，我们现在不需要这种，就直接生成"):
    1. Disable background startup opening pre-synthesis (`prepareOpeningReserve` no-op and direct live synthesis in `showWelcomeBubble` in `elaina-rs/Web/src/Service/openingAudio.ts` & `useCompanionInteractions.ts`, updating `check-startup-opening.mjs` accordingly).
    2. Switch mascot head/body click voice playback in `useCompanionInteractions.ts` from legacy pre-recorded `Characters/Elaina/Voice/interactive/*.wav` to live `speakText(...)` synthesis via native Rust TTS.
    3. Disable canned quick replies by creating `Config/fast_replies.yaml` with `fast_replies: []` (per `Config/README.md` canonical override contract) so all greetings/replies go through real LLM + live TTS.
- **Verification & Real-Run Plan**:
  - `npm --prefix elaina-rs/Web run build` (all 13 gates + Vite build).
  - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`.
- **Rollback**:
  - Remove `Config/fast_replies.yaml` and revert `openingAudio.ts`, `useCompanionInteractions.ts`, `check-startup-opening.mjs`.

### Phase 1.5.4 Prune Unused Workbench Reference Tags

- **Scope**:
  - Per user request, remove the 5 unused preset reference tags (`自恋自问自答`, `慌张吐槽`, `温柔安慰`, `轻声耳语`, `慵懒毒舌`) from `DEFAULT_REF_TAGS` (Python + embedded HTML JS) in `Tool/voice/sbv2_v4/workbench.py`, keeping only the 6 active presets (`得意轻笑`, `冷冽怒斥`, `气急反问`, `疑惑反问`, `认真严肃`, `平静独白`).
  - Remove the typo custom tag `温柔回应ff` from local `Voice/Training/sbv2-rp-v4/phase1/12_native_v1_candidates/curation_edits.json` (`custom_ref_tags` and its 2 clip references).
- **Verification & Real-Run Plan**:
  - Run `uv run --no-project --with numpy --with soundfile python -m unittest Tool.voice.tests.test_sbv2_v4_workbench`.
  - Restart local workbench server on `http://127.0.0.1:8765/` and verify `/api/state` no longer returns the 5 pruned defaults or `温柔回应ff`.
- **Rollback**:
  - Revert the `DEFAULT_REF_TAGS` edit in `Tool/voice/sbv2_v4/workbench.py`.

### Phase 6.4 DirectML Low-RAM GPU Backend & Colab Subspace-Aligned Distilled FP16 Pipeline Preparation

- **Scope**:
  - Prepare the full local runtime and Colab distillation/export toolchain for resident low-RAM + low-VRAM **GPU-accelerated** native TTS (zero CPU TTS fallback, eliminating the ~2.4 GB CUDA/cuDNN/cuBLAS DLL mapping and unfreeable CUDA driver context inside `Elaina.exe` while shrinking DeBERTa + acoustic VRAM via Colab subspace-aligned distillation and safe mixed-precision FP16 export).
  - **Colab distillation & safe FP16 export toolchain (`Tool/voice/sbv2_v4/deberta_distill/`)**:
    - Add `subspace_fp16_pipeline.py` (CLI + reusable Python helpers) supporting:
      1. Extracting the frozen `enc_p.ja_bert_proj` (`1024 -> 192`) weight/bias from any stock `2.7.0-JP-Extra` `.safetensors` checkpoint (e.g. `Elaina_Official_JPExtra_Studio_e200_s18693.safetensors` or future newly trained base models).
      2. Training or fine-tuning a pruned 4-layer / 6-layer / 8-layer DeBERTa-v2 student (`ku-nlp/deberta-v2-base-japanese-char-wwm`, warm-startable from `Ortensia/Elaina-deberta-distill`) using weighted prosodic-subspace distillation (`65% 192-dim frozen ja_bert_proj subspace + 35% 1024-dim teacher hidden_states[-3] + 3x punctuation/final-particle weighting`).
      3. Exporting a 2-input (`input_ids`, `attention_mask`) -> FP32 `hidden_state` (`[B, L, 1024]`) ONNX graph and converting it to **overflow-safe mixed-precision FP16** (`model_distill_fp16.onnx`, keeping `LayerNorm`, `Softmax`, `ReduceMean`, `Pow`, `Sqrt`, `Div`, `Cast`, and graph I/O in FP32 while storing linear/MatMul/Gemm/Gather weights in FP16) with automated numerical parity gates (`cosine_sim >= 0.999`, zero NaN/Inf).
      4. Converting stock acoustic ONNX models (e.g. `Elaina_Official_JPExtra_Studio_e200_s18693.onnx`, 234.5 MB FP32) to **overflow-safe mixed-precision FP16** (`<stem>_fp16.onnx`, ~117 MB) preserving phase/normalization/SDP/STFT-sensitive ops in FP32, with automated numerical/audio parity checks.
    - Add deterministic CPU unit tests in `Tool/voice/tests/test_sbv2_v4_lexicon_and_distill.py` verifying frozen-projector extraction, subspace distillation loss math, 2-input ONNX export, and safe mixed-precision FP16 op-blocklist conversion.
  - **Local Rust DirectML GPU backend & distilled/FP16 bundle discovery (`crates/tts-native/`, `crates/core/`)**:
    - Add explicit `ExecutionProviderPreference` (`Auto`, `DirectMl`, `Cuda`, `CpuOnly`) to `OrtStockSbv2Backend` (`crates/tts-native/src/ort_backend.rs`), fixing the previous bug where `prefer_cuda` was discarded before `build_session()`.
    - Implement Windows `DirectMLExecutionProvider` support (`ort` `load-dynamic` + `DirectMLExecutionProvider::default().with_device_id(id)`, `with_memory_pattern(false)`, `with_parallel_execution(false)`) using a dedicated lightweight `onnx-runtime/ort-dml/` DLL directory (`onnxruntime.dll` + `DirectML.dll`, zero `nvidia/*/bin` DLL registration), with clean fallback to CUDA (`Auto`) or CPU and explicit `CapabilityStatus` reporting.
    - Auto-detect whether the loaded BERT ONNX expects `token_type_ids` (supporting both 2-input and 3-input DeBERTa ONNX graphs transparently).
    - Update `bundle.rs` to discover:
      - `bert/model_distill_fp16.onnx` -> `bert/model_distill.onnx` -> `bert/model_fp16.onnx`
      - optional `<stem>_fp16.onnx` acoustic companion alongside `<stem>.onnx` (enabled when `ELAINA_NATIVE_TTS_PREFER_FP16_ACOUSTIC` or DirectML/FP16 artifact is present and validated)
      - dedicated `ort_dml_dylib_dir` (`onnx-runtime/ort-dml/`) separate from CUDA `ort_dylib_dir`.
    - Add `tts_native_device` (`"auto"` / `"directml"` / `"cuda"` / `"cpu"`, default `"cuda"` until DirectML live parity is verified by the user, overrideable via `ELAINA_NATIVE_TTS_DEVICE`) to `CompanionConfig` (`crates/core/src/infra/loader/config.rs`) and wire both `tts_native_device` and `tts_idle_unload_minutes` into `shared_native_tts_actor()` (`crates/core/src/infra/providers/tts_elaina_native.rs`).
    - Provision the local untracked lightweight `Voice/Engines/Style-Bert-VITS2/onnx-runtime/ort-dml/` directory (`onnxruntime.dll` + `DirectML.dll` from `onnxruntime-directml`) ready for immediate GPU switchover without touching active Colab L4 training.
- **Affected surfaces**:
  - Tracked:
    - `Tool/voice/sbv2_v4/deberta_distill/subspace_fp16_pipeline.py`
    - `Tool/voice/sbv2_v4/deberta_distill/__init__.py`
    - `Tool/voice/tests/test_sbv2_v4_lexicon_and_distill.py`
    - `elaina-rs/crates/tts-native/Cargo.toml`
    - `elaina-rs/crates/tts-native/src/{lib.rs,bundle.rs,ort_backend.rs}`
    - `elaina-rs/crates/core/src/infra/{loader/config.rs,loader/defaults/setting.yaml,providers/tts_elaina_native.rs}`
    - `elaina-rs/Docs/programs/SBV2_RP_V4_UPGRADE_PLAN.md`
  - Local untracked runtime assets:
    - `Voice/Engines/Style-Bert-VITS2/onnx-runtime/ort-dml/{onnxruntime.dll,DirectML.dll}`
- **Path/OS compatibility check**:
  - All bundle and runtime DLL paths are discovered relative to project root with zero hard-coded drive letters.
  - `DirectMLExecutionProvider` is strictly gated behind `#[cfg(target_os = "windows")]` (non-Windows builds cleanly skip DirectML and use CUDA/CPU fallback with explicit `CapabilityStatus`).
  - `ort-dml` DLL search path registration is isolated to `DirectMl` mode so CUDA/cuDNN DLLs are never loaded in DirectML mode.
- **Implementation steps**:
  1. Write `Tool/voice/sbv2_v4/deberta_distill/subspace_fp16_pipeline.py` (frozen `ja_bert_proj` extraction, subspace-aligned distillation runner, 2-input ONNX export, safe mixed-precision FP16 converter with numerical gate for BERT & acoustic models) and unit tests.
  2. Upgrade `crates/tts-native` (`ExecutionProviderPreference`, `DirectMLExecutionProvider`, isolated `ort_dml_dylib_dir`, 2/3-input BERT auto-detection, distilled/FP16 bundle discovery) and wire `tts_native_device` + `tts_idle_unload_minutes` in `crates/core`.
  3. Populate lightweight `Voice/Engines/Style-Bert-VITS2/onnx-runtime/ort-dml/` DLLs from `onnxruntime-directml`.
  4. Verify Python unit tests (`ruff` + `unittest`), Rust unit tests (`elaina-tts-native` + `elaina-core`), docs links (`check:docs`), and sync debug binary to `Startup/`.
- **Verification & Real-Run Plan**:
  - `uv run --no-project --python 3.11 --with torch --with numpy --with onnx --with onnxconverter-common --with safetensors python -m unittest Tool.voice.tests.test_sbv2_v4_lexicon_and_distill -v`
  - `uvx ruff check Tool/voice/sbv2_v4/deberta_distill Tool/voice/tests/test_sbv2_v4_lexicon_and_distill.py`
  - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tts-native --features ort-runtime`
  - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core tts`
  - `cargo check --manifest-path elaina-rs/Cargo.toml --workspace`
  - `npm --prefix elaina-rs/Web run check:docs`
  - `powershell -ExecutionPolicy Bypass -File elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`
  - Deferred Colab GPU run (after user's L4 base-model training finishes): run `subspace_fp16_pipeline.py` on Colab GPU, pull `model_distill_fp16.onnx` + `<stem>_fp16.onnx` locally, then run live DirectML GPU RAM/VRAM/latency acceptance.
- **Startup sync plan**:
  - Sync verified debug build to `Startup/elaina-tauri-debug.exe` via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`.
- **Rollback/follow-up risks**:
  - Default `tts_native_device` stays backward-compatible (`"cuda"` / `"auto"` fallback) so active TTS behavior does not regress before live DirectML + distilled FP16 acceptance.
  - Risk: DirectML EP on dynamic-shape VITS2 ops (e.g. `Resize`/`ConvTranspose`/`GatherND`) must be verified on real RTX 4070 hardware once user authorizes live GPU test; if any acoustic op triggers CPU fallback in DirectML, keep DirectML for BERT or adjust graph opset/fixed shape bounds.

## Result Record

Changed:
- Added `Tool/voice/sbv2_v4/` Phase 1 pipeline modules (`config.py`, `separation.py`, `speaker_purify.py`, `emotion_bucket.py`, `dataset_export.py`, `review_html.py`, `phase1_pipeline.py`, `README.md`) and Colab A100 notebook `phase1_colab_a100_clean_and_bucket.ipynb`.
- Synced calibrated Phase 1 bimodal thresholds (`gold=0.68`, `silver=0.62`, `quarantine=0.55`, `ecapa=0.58`, active-speech 2.0s sub-window check, `dramacd_bypass_dry_tracks=True`, `min_bucket_seconds=90`, multi-emotion enrollment) back into `Tool/voice/sbv2_v4/`.
- Added Phase 1.5 interactive local audio curation workbench (`Tool/voice/sbv2_v4/workbench.py`) and tests (`Tool/voice/tests/test_sbv2_v4_workbench.py`), and extended it in Phase 1.5.1 with multi-segment splitting (`segments` schema, `X` cursor split / gap add, `Q` segment switch, `P` sequential preview, per-segment style/transcript, and `_p01`/`_p02` leak-free export).
- Added Phase 2 (L1) training stack under `Tool/voice/sbv2_v4/l1_train/` (`config.py`, `discriminators.py`, `losses_l1.py`, `ema.py`, `prepare_dataset.py`, `eval_l1.py`, `trainer.py`), browser Colab notebook `Tool/voice/sbv2_v4/phase2_l1_colab_train.ipynb`, and tests (`Tool/voice/tests/test_sbv2_v4_l1.py`).
- Upgraded Phase 2.1 (`config.py`, `trainer.py`, `test_sbv2_v4_l1.py`) with decoupled param-group `AdamW` (zero weight decay on norms/bias/embeddings/style/weight_g, differential `0.5x` LR on pretrained `enc_p`/`dp`/`sdp`, optional `mrd_lr_scale`, CUDA `fused=True`), Warmup + Cosine Annealing LR schedule, length-bucketed batch sampling (`LengthBucketBatchSampler`), 32768-sample (0.74 s) long-segment support, and per-model HF `eval/` & `logs/` namespacing.
- Implemented Phase 3 (L2) Route-A Acoustic Prosody & Zero-Init Global Conditioning under `Tool/voice/sbv2_v4/l2_train/` (`__init__.py`, `config.py`, `prosody_modules.py`, `trainer.py`), updated `l1_train/ema.py` to strip `base.enc_q.*`, and added `Tool/voice/tests/test_sbv2_v4_l2.py`.
- Added Phase 1.5.2 EP12 alternate-persona review guard (`is_ep12` detection, `⚠️ EP12` queue badge & banner, `ep12` filter, `alt_voice` reject reason) to `Tool/voice/sbv2_v4/workbench.py`, and created the 26-entry *Majo no Tabitabi* OpenJTalk user dictionary (`Tool/voice/sbv2_v4/elaina_openjtalk_dict.csv`, `Tool/voice/sbv2_v4/g2p_lexicon.py`).
- Upgraded `Tool/voice/sbv2_v4/workbench.py` & `Tool/voice/tests/test_sbv2_v4_workbench.py` (Phase 1.5.3): added `needs_bgm_cleanup` workflow (`[B]` keep+flag+advance, `[G]` toggle, quick-note chips, legacy `"有背景声"` detection with explicit `False` persistence, `bgm_cleanup` queue badge/filter, exported `needs_bgm_cleanup.json`), removed the ~8-item custom tag/split ceiling (`DEFAULT_MIN_TRIMMED_SEC = 0.45`, unlimited `custom_ref_tags` persistence, `POST /api/ref_tags`, `Enter` key + `+ 添加并收藏` button, per-segment `starred`/`ref_tag`, live total counter), and added optional `--preserve-dynamics` export clamping only peaks above `-1.0 dBFS`.
- Added Phase 5.1 offline DeBERTa hidden-state distillation package under `Tool/voice/sbv2_v4/deberta_distill/` (`__init__.py`, `model.py`, `trainer.py`) and deterministic CPU tests (`Tool/voice/tests/test_sbv2_v4_lexicon_and_distill.py`).
- Added Phase 5.2 TRT/ONNX export & equivalence package under `Tool/voice/sbv2_v4/export_trt/` (`__init__.py`, `fusion.py`, `chunk_vocoder.py`, `exporter.py`) with algebraic `768 -> 1024 -> 192` pre-gather projection fusion (supporting wrapped `FeatureProjector`), latent-`z` Engine 1 export, fixed 64-frame + 16-frame context sliding-chunk Engine 2 vocoder with raised-cosine OLA (`interior_snr_db` seam check), and unit tests (`Tool/voice/tests/test_sbv2_v4_export_trt.py`).
- Documented Phase 5.1 Rust dialogue middleware alignment (NDJSON `companion_beat`/`StageBeat`, Prompt Caching static-prefix split, optional `prosodyAnchor`/`styleWeight`/`assistText`, speech-first + EN->Katakana + punctuated ellipsis handling).
- Fixed Phase 2.2 L1 validation & `best_ema` selection guard (`Tool/voice/sbv2_v4/l1_train/config.py`, `eval_l1.py`, `trainer.py`, `test_sbv2_v4_l1.py`): isolated `evaluate_validation_mel` RNG via `torch.random.fork_rng` (`val_eval_seed=12345`) for exact cross-epoch slice parity without mutating training RNG, and added `min_best_epoch` (`effective_min_best_epoch()`, auto `round(0.4 * epochs)` for `epochs >= 40`) so early underfit checkpoints cannot lock `best_ema`.
- Implemented single-stage non-collapsible `unified_train/` (`__init__.py`, `config.py`, `prosody_features.py`, `model_unified.py`, `trainer.py`, `acceptance_suite.py`), extended `export_trt/exporter.py` `Engine1LatentZ192` to wrap both `SynthesizerTrn` and `SynthesizerTrnUnified` (with cumulative duration rounding), and added `Tool/voice/tests/test_sbv2_v4_unified.py`.
- Added Phase 4.2 ellipsis hygiene & prior-through-vocoder emotion supervision (`Tool/voice/sbv2_v4/text_hygiene.py`, `l1_train/{config,prepare_dataset,trainer}.py`, `unified_train/{config,prosody_features,model_unified,trainer}.py`, `tests/test_sbv2_v4_{l1,unified}.py`) with `batch_size=12` Stage-2 VRAM budget, 48-PC damped whitening, `_is_no_decay_param` style weight-decay fix, short `.spec.pt` cache self-healing, and grad-isolated `o_prior` Mel + WavLM supervision.
Verified:
- `uvx ruff check Tool/voice/sbv2_v4 Tool/voice/tests/test_sbv2_v4_*.py` -> pass (0 errors across all 7 SBV2-RP v4 modules & test suites).
- Full local 7-suite `unittest` (`test_sbv2_v4_phase1`, `test_sbv2_v4_workbench`, `test_sbv2_v4_l1`, `test_sbv2_v4_l2`, `test_sbv2_v4_lexicon_and_distill`, `test_sbv2_v4_export_trt`, `test_sbv2_v4_unified`) -> pass (44/44 OK, including `bgm_cleanup`, >8 custom tags/starred segments, `preserve_dynamics` workbench tests, and Phase 4.2 ellipsis/prior-vocoder tests).
- `npm --prefix elaina-rs/Web run check:docs` -> pass (165 links in 40 files).
- Live local daemons verified HTTP 200: workbenches `http://127.0.0.1:8765/` (`08_v4_finegrained_candidates`, verified `curation_edits.json` SHA-256 unchanged), `http://127.0.0.1:8767/` (`12_native_v1_candidates` full `Elaina-native-v1` 3,706 clips / 235.45 min, `--single-style --preserve-dynamics`, `curation_edits.json` SHA-256 preserved across Batch 2 append), and review server `http://127.0.0.1:8766/` serving all review pages plus `v7_canonical_elaina_acceptance.html` (`82` WAVs) and `v7_unified_anger_tempo_ab.html` (`57` WAVs).
Real-run result:
- Local Windows CPU smoke passed (`discover`: 51 raw assets; `prepare-enrollment`: 6 SHA-256 refs).
- Full Colab A100-40GB Phase 1 run (`phase1-a100`, 29.3 CU, stopped) -> Gate 2 curated `v3` (`363` clips, `24.66` min) uploaded to `Ortensia/Elaina-clean-v4`.
- Colab G4 (`parallel-gpu-u2`) lossless BD upgrade & fine-grained extraction (`8.6 min`):
  - Upgraded `221/221` curated `v3` anime clips to 24-bit/48 kHz lossless BD (`0` fallbacks, median `>6 kHz` HF retention `1.034x`).
  - Extracted `1,282` new fine-grained candidates (`56.61` min effective; `gold_new: 561`, `silver_trimmed: 433`, `silver_borderline: 261`, `split_candidate: 27`, `ep12: 91`).
- Colab L4 (`phase3-a1`) DeBERTa distillation (`Ortensia/Elaina-deberta-distill`):
  - `Base-6L` (`62.39M`, 3 epochs, raw 1024-dim MSE+Cos): `val cos=0.8141`, `eval_30 cos=0.7591` (`mean_cos=0.8703`), archived as fast variant (`base6_linear_v1/`).
  - `Base-8L` frozen `bert_proj` prosodic-subspace mainline (`76.56M`, layers `[0,1,3,5,7,9,10,11]`, 5 epochs, 65% frozen `192`-dim subspace + 35% `1024`-dim + 3x punct/final-particle weight): `val cos192=0.9074` (`scos192=0.9604`), unseen `eval_30 cos192=0.8760` (`scos192=0.9316`), uploaded to `base8_subspace_v1/` with 4-way A/B listening pack (`112` WAVs).
  - Non-destructive acoustic pre-scorer for remaining `933` unreviewed clips (`37.4s`): `fast_keep: 68` (`3.68` min), `review_carefully: 644`, `likely_reject_or_trim: 221`, saved to `phase1/08_v4_finegrained_candidates/unreviewed_priority_scores.json` without modifying `curation_edits.json`.
- Colab G4 (`parallel-gpu-u2`) Option A control (`Elaina_RP_v4_L1_BD_SingleStyle_65k`, 220 epochs on `317` lossless `v3` single-style clips, `segment_size=65536`): `ema_val_mel` `0.4925 -> 0.4519` (`E100`), `eval30_dur_ratio=1.026..1.066`, uploaded to `Ortensia/Elaina-sbv2-v4-l1`.
- Non-destructive `Elaina-clean-v5` assembly (`Ortensia/Elaina-clean-v5`): exported user's `336 kept` clips (`394` hand-curated segments, `26.62` min + `24` starred reference anchors), re-transcribed exact spans with punctuated `openai/whisper-large-v3` bf16 + hallucination guard (`0` dropped), merged with `363` lossless `v3` clips -> **`757` pure lossless clips / `53.50` min** (`train: 692` [48.60 min], `val: 37` [2.69 min], `eval_30: 28` [2.21 min], single-style `Neutral`).
- Colab G4 `Elaina_RP_v5_L1` (`123.0 min`, `120` epochs = `3,360` steps, `segment_size=65536`, `bs=24`, 27-entry `elaina.dic`, MRD+MPD+WavLM+DurDisc+EMA): `best_val_ms_mel_l1 = 0.46227` (`E020`), `E120 raw_val_mel = 0.46545`, `eval30_dur_ratio = 1.005..1.046`; uploaded to `Ortensia/Elaina-sbv2-v5` with 3-generation same-seed A/B (`84` WAVs).
- Colab G4 `Elaina_RP_v5_L2` (`38.3 min`, `70` epochs = `1,960` steps, warm-started from `v5_L1_best_ema`, `freeze_base_epochs=8`, `prosody_bottleneck_dim=32`, `segment_size=32768`): `best_val_mel_ref = 0.47912 @ E70` (`g_mod=1.43`, `film=1.92`, `prosody_gain > 0`); uploaded to `Ortensia/Elaina-sbv2-v5` with 6-anchor curated transfer showcase (`76` WAVs).
- Colab G4 Phase 5.2 real-model ONNX export & numerical proof (`14.9s`, `Ortensia/Elaina-sbv2-v5/phase5_onnx/`):
  - `deberta_fused_192.onnx` (`Base-8L`, `304.31 MB` FP32 -> ~76 MB FP8): `max_abs_diff = 2.50e-06`, `mean_abs_diff = 3.77e-07`, `cosine_sim = 1.0` (`passed: true`).
  - `deberta_base6_fast_fused_192.onnx` (`Base-6L`, `247.46 MB` FP32 -> ~62 MB FP8): `max_abs_diff = 2.15e-06`, `cosine_sim = 1.0` (`passed: true`).
  - `engine1_latent_z.onnx` (`191.45 MB` FP32) & `engine2_vocoder_64f.onnx` (`58.67 MB` FP32, `remove_weight_norm()`): real HiFi-GAN 64-frame (+16 context, 256-sample cosine OLA) achieved `interior_max_abs_diff = 4.38e-07`, `interior_snr_db = 93.81 dB` (`passed: true`).
- Colab G4 (`high-gpu-a1`) `Elaina_RP_v7_Unified` (`133.34 min`, `55` epochs = `6,363` steps on `Elaina-clean-v7` `1,668` clips, warm-started from `v6_L1`, `256-D` `audeering` + 8D physical prosody, `anchor_s_cos_mean = 0.0187`): `best_epoch = 30` (`best_score = 0.53922`, `val_mel_ref = 0.49484`, `kl_gain = +0.0550`, `dur_gain = +0.0081`), `E055 kl_gain = +0.0246`; zero collapse (`prior_film cos = -0.0576`, `dp_style_cond cos = 0.0389`, 7-anchor duration range `4.99s..6.72s`). Phase 5 unified ONNX export verified (`engine2_vocoder_64f interior_snr_db = 59.06 dB`, `passed: true`; `deberta_fused_192 cosine_sim = 1.0`, TF32 `max_abs_diff = 1.68e-3`), plus 6-category Canonical Elaina Acceptance pack (`19` prompts / `82` WAVs, `8.7s`) uploaded to `Ortensia/Elaina-sbv2-v7-unified`.
- Dual-GPU clean-slate `Ortensia/Elaina-native-v1` build (`126.8 min` G4 + `117.0 min` reverse-order L4 co-separation saving `17` BD vocal stems + `7` cache skips): rebuilt `3,706` lossless native candidates (`235.45 min`, zero `dedup_v7`: Drama CD `2,285` / `166.40 min`, BD Anime `1,373` + Preview `48` / `69.05 min`; `gold_native: 677`, `silver_native: 977`, `expressive_rescue: 1,975`, `needs_trim: 77`, `whisper_soft_clips: 456`) and archived `54` 24-bit/44.1kHz BS-RoFormer stems under `vocal_stems/`; extracted non-destructively into `Voice/Training/sbv2-rp-v4/phase1/12_native_v1_candidates` and mounted on `http://127.0.0.1:8767/`.
- Colab G4 (`high-gpu-a1`) `Elaina_RP_v7_1_Probe` partial validation: prepared sanitized `dataset_v7_v71` (`1,570` train / `70` val / `28` eval_30, `47` ellipsis `.bert.pt` re-extracted, 48-PC `anchor_pairwise_cos_mean = 0.0307`), completed Stage 1 (`E008 pmel_gain = +0.0687`, `kl_gain = +0.0669`, `dur_gain = +0.0084`), resolved `bs=24` Stage-2 OOM (`94.97 GiB`) via `bs=12`, and verified stable Stage-2 execution (`E009`, `62,858 / 97,887 MiB`, `pmel = 0.8396`) before Colab idle timeout recycled the session prior to Epoch 45.
- Clean-slate `Elaina-native-v1` `snap61m` training (`61.90 min`, `1,409` segments, `145` anchors) & Phase 4.4 buzz root-cause fix (`Elaina_RP_v8_1_CleanFlow`):
  - Audited electronic buzz in `Elaina_RP_v8_NativeV1` via 8-way `CPP` ablation + ear check: dataset, `dec`, `enc_q`, and base `G_0` were clean (`CPP = 0.822..1.265`), while inverse-flow prior losses (`c_mel_prior = 8.0`, `c_z_prior = 1.5`, `c_wavlm_prior = 2.0`) through `flow^-1` degraded phase coherence (`CPP = 0.566..0.627`).
  - Replaced inverse-flow prior reconstruction with phase-free forward-flow `c_kl_contrast = 0.75` (`kl_contrast_margin = 0.12`) and launched surgical warmstart `Elaina_RP_v8_1_CleanFlow` on `ultra2::v8-native-u2` (`RTX PRO 6000 96GB`, `24` epochs, `bs=16`, `segment_size=49152`, `71.87 min`): `best_epoch = 24`, `best_score = 0.51312`, `val_mel_ref = 0.47549`, `val_prior_mel_ref = 0.84691` (`prior_mel_gain = +0.0772`), `prosody_kl_gain = +0.1141`, `prosody_dur_gain = +0.0075`; Phase 5 chunked ONNX export passed (`interior_snr_db = 91.71 dB`, `interior_max_abs_diff = 6.89e-07`); `CPP` recovered cleanly (`Q01: 0.0738 -> 0.1392`, `A01: 0.1058 -> 0.1906`, `T03: 0.0844 -> 0.1589`) with zero audible buzz across `Q01`/`Q04`/`Q05`/`A01`/`M02`.
- Parallel GPT-SoVITS `v8.2` (`elaina_v8_2_pvgold`) comparison on `default::v8-exp-a1` (`A100 40GB`):
  - Retired `v5turbo` (4-step shortcut CFM metallic phase overfit at e4); extracted 4 zero-BGM studio dry clips from theatrical teaser PV (`studio_pv_gold_anchors`, including `pv_gold_02_selfqa_full.wav` `8.55s`) plus pure single-speaker Drama CD emotion anchors; applied `cut0` single-pass segmentation and deterministic `私 -> わたし` reading normalization; trained S1 (`15` ep, `162.5s`) + `v5dev` LoRA r16 (`3` ep, `211.7s`, 48 kHz, `rtf = 0.8279..0.8819`) + `v2ProPlus` (`12` ep, `647.7s`, 32 kHz, `rtf = 0.2986`); published unified A/B review pages on `:8766` (`v8_1_vs_gsv_v8_2_master_ab.html` & `v8_vs_gsv_v5_master_ab.html`, all tested HTML/WAV HTTP `200`).
- Phase 6 local deployment of stock official FP32 `Elaina_Official_JPExtra_Studio_e200_s18693`:
  - Installed `Elaina_Official_JPExtra_Studio_e200_s18693.safetensors`, `config.json`, and `style_vectors.npy` into `Voice/Engines/Style-Bert-VITS2/model_assets/Elaina_Official_JPExtra_Studio/` (retained `Elaina_RP_v3_200ep_b16` as rollback).
  - Exported FP32 ONNX graph via `elaina-rs/scripts/tts_onnx/export_model.py` (`onnx.checker` + finite nonzero CPU synthesis + externalized weights published to `Voice/Engines/Style-Bert-VITS2/onnx-runtime/models/Elaina_Official_JPExtra_Studio/`).
  - Updated local active selectors (`Config/setting.yaml`, `Voice/Engines/Style-Bert-VITS2/onnx-runtime/runtime-settings.json`, `rp-deployment.json`) to `Elaina_Official_JPExtra_Studio/Elaina_Official_JPExtra_Studio_e200_s18693`.
  - Updated `Characters/Elaina/Voice/voice.yaml` to disable style specialization (`style_overrides` all mapped to `Neutral`, `speed_overrides` unified to `1.0`).
  - Live local RTX 4070 Laptop CUDA ONNX HTTP smoke (`venv-onnx-rp`, `server.py`, `torch_imported: false`, `providers: [CUDAExecutionProvider, CPUExecutionProvider]`): `/health` OK (`active_model = Elaina_Official_JPExtra_Studio/Elaina_Official_JPExtra_Studio_e200_s18693`, startup `8.74s`, acoustic load `3.78s`, RSS `1.03 GiB`), `/models/info` lists `id=0` (`spk2id: {Elaina: 0}`, `style2id: {Neutral: 0}`), cold synthesis `9.06s` WAV in `637 ms`, warm synthesis `6.03s` WAV in `429 ms` (`RTF = 0.0712`).
- Phase 6.1 pure-Rust in-process ONNX CUDA execution (`elaina-tts-native` + `elaina-core`):
  - Removed obsolete `Elaina_RP_v3_200ep_b16` weights/ONNX caches (`957.8 MB` freed).
  - Downloaded prebuilt `jpreprocess` `naist-jdic` (`v0.17.0`) into `Voice/Engines/Style-Bert-VITS2/onnx-runtime/jpreprocess-dict/naist-jdic/`.
  - Implemented pure-Rust Japanese G2P + DeBERTa character tokenizer (`crates/tts-native/src/jp_g2p.rs`), stock ONNX bundle + ORT dylib + `jpreprocess-dict` discovery (`crates/tts-native/src/bundle.rs`), and dynamic-load ONNX Runtime CUDA/CPU backend (`crates/tts-native/src/ort_backend.rs`, `ort = "=2.0.0-rc.11"`, `ConvAlgorithmSearch::Heuristic`, `error_on_failure()` CUDA verification, Neutral row-0 `style_vectors.npy`, zero style specialization, zero Python/PyTorch).
  - Wired `OrtStockSbv2Backend` into `elaina-core` (`crates/core/src/infra/providers/tts_elaina_native.rs`) and updated local `Config/setting.yaml` `tts_primary.provider` to `elaina-native-tts`.
  - Verified:
    - `cargo test -p elaina-tts-native --features ort-runtime` -> 14/14 passed.
    - `cargo test -p elaina-tts-native --features ort-runtime live_pure_rust_onnx_cuda_synthesis_smoke -- --ignored --nocapture` -> passed (`status: Supported`, `Pure-Rust in-process ONNX Runtime (CUDA active)`, prewarm `6.60s`, synth1 `8.16s` WAV in `2592 ms` [`RTF 0.3176`], synth2 `5.44s` WAV in `2081 ms` [`RTF 0.3823`] in debug profile).
    - `cargo check --workspace` -> passed (0 errors).
    - `cargo test -p elaina-core tts` -> 16/16 speech/TTS tests passed (1 unrelated `diary_narration_tests` requires `ELAINA_DATABASE_URL`).
    - `npm --prefix elaina-rs/Web run check:docs` -> passed.
- Phase 6.2 removal of waiting-speech filler subsystem:
  - Deleted `elaina-rs/Web/src/Service/waitingSpeech.ts` and `elaina-rs/Web/src/Service/useCompanionWaitingSpeech.ts`.
  - Removed all wiring and waiting-speech test blocks from `elaina-rs/Web/src/App.tsx`, `elaina-rs/Web/src/Service/useCompanionEventBridge.ts`, and `elaina-rs/Web/scripts/check-companion-speech-ownership.mjs`.
  - Verified: `npm --prefix elaina-rs/Web run build` -> passed all 13 gates (`tsc`, `check:protocol`, `check:window-shell`, `check:render-sync`, `check:speech-lifecycle`, `check:mouth-signal`, `check:release-gate`, `check:docs` [169 links in 44 files], `check:linux-compat`, `check:core-boundaries`, `check:settings-boundary`, `check:model-catalog`, `check:media-routing`, `check:lumos`, `vite build`).
- Phase 6.3 disable pre-generated / canned speech paths:
  - Disabled startup opening background reserve pre-synthesis (`prepareOpeningReserve` no-op and direct live synthesis in `elaina-rs/Web/src/Service/openingAudio.ts` and `useCompanionInteractions.ts`, updated `check-startup-opening.mjs`).
  - Switched mascot head/body click and long-hover voice playback in `elaina-rs/Web/src/Service/useCompanionInteractions.ts` from legacy pre-recorded `Characters/Elaina/Voice/interactive/*.wav` to live `speakText(...)` synthesis via `elaina-native-tts`.
  - Created `Config/fast_replies.yaml` with `fast_replies: []` to disable legacy `Data/fast_replies.yaml` canned quick replies.
  - Verified: `npm --prefix elaina-rs/Web run build` passed all 13 gates + `vite build`.
- Phase 1.5.4 prune unused workbench reference tags:
  - Removed 5 unused defaults (`自恋自问自答`, `慌张吐槽`, `温柔安慰`, `轻声耳语`, `慵懒毒舌`) from `DEFAULT_REF_TAGS` in `Tool/voice/sbv2_v4/workbench.py` (Python + embedded HTML JS), and removed typo tag `温柔回应ff` from local `curation_edits.json` (`34 -> 33` custom tags, cleared `v8n_dramaCD_cd16_s0020` and `v8n_anime_ep02_s0171`).
  - Verified: `uv run --no-project --with numpy --with soundfile python -m unittest Tool.voice.tests.test_sbv2_v4_workbench` -> 8/8 OK; restarted local workbench on `http://127.0.0.1:8765/`.
- Phase 6.4 DirectML low-RAM GPU backend & Colab subspace-aligned FP16 distillation preparation:
  - Added `Tool/voice/sbv2_v4/deberta_distill/subspace_fp16_pipeline.py` (exported in `__init__.py`) for frozen `enc_p.ja_bert_proj` (`1024 -> 192`) extraction, weighted prosodic-subspace distillation (`65% 192-D + 35% 1024-D`, 3x prosody punctuation boost), 2-input drop-in ONNX export, and overflow-safe mixed-precision FP16 conversion + numerical parity gate for both DeBERTa and stock acoustic ONNX models.
  - Upgraded `crates/tts-native/src/{ort_backend.rs,bundle.rs,lib.rs}` with `ExecutionProviderPreference` (`Auto`/`DirectMl`/`Cuda`/`CpuOnly`), Windows `DirectMLExecutionProvider` isolated from `nvidia/*/bin` CUDA/cuDNN DLLs, automatic 2-input vs 3-input BERT detection (`token_type_ids`), and priority discovery of `bert/model_distill_fp16.onnx`, `<stem>_fp16.onnx`, and `onnx-runtime/ort-dml/`.
  - Wired `CompanionConfig::tts_native_device` (default `"cuda"`, env override `ELAINA_NATIVE_TTS_DEVICE`) and `tts_idle_unload_minutes` into `crates/core/src/infra/providers/tts_elaina_native.rs` and `defaults/setting.yaml`.
  - Provisioned local untracked `Voice/Engines/Style-Bert-VITS2/onnx-runtime/ort-dml/` (`DirectML.dll` + `onnxruntime.dll` + `onnxruntime_providers_shared.dll`, `37.77 MB` total from `onnxruntime-directml 1.23.0`).
  - Verified:
    - `uvx ruff check Tool/voice/sbv2_v4/deberta_distill Tool/voice/tests/test_sbv2_v4_lexicon_and_distill.py` -> pass.
    - `uv run --no-project --python 3.11 --with torch --with numpy --with onnx --with onnxscript --with onnxconverter-common --with onnxruntime --with safetensors python -m unittest Tool.voice.tests.test_sbv2_v4_lexicon_and_distill -v` -> 7/7 OK.
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-tts-native --features ort-runtime` -> 18/18 passed.
    - `cargo test --manifest-path elaina-rs/Cargo.toml -p elaina-core tts -- --skip diary_narration` -> 15/15 passed.
    - `cargo check --manifest-path elaina-rs/Cargo.toml --workspace` -> pass.
    - `npm --prefix elaina-rs/Web run check:docs` -> pass (172 links in 46 files).
  - Real-run / live DirectML GPU verification (2026-12-11):
    - Added `SafeFp16LayerNorm` + opset-17 `export_safe_fp16_deberta_onnx()` to `subspace_fp16_pipeline.py` (bypassing `onnxconverter-common` graph-walk stall and PyTorch 2.10 dynamo opset-18 `Reshape` incompatibility with DirectML) and added post-`load_l0()` `EmptyWorkingSet` trimming in `ort_backend.rs`.
    - Exported studio-aligned 6-layer Safe-FP16 DeBERTa (`model_distill_fp16.onnx`, `120.25 MB` single file, `-90.3%` vs `1,243.1 MB` FP32 teacher, FP32 parity `cos=0.999998`, finite, `17.5 ms` warm on DirectML).
    - Side-by-side pure-Rust `elaina-tts-native` live smoke on RTX 4070 Laptop:
      - Old CUDA + 1,243.1 MB FP32 BERT: prewarm `22,873 ms`, cold synth `9,671 ms` (`RTF 1.1274`), warm synth `2,379 ms` (`RTF 0.4208`), resident RAM `~1,050 MB`.
      - DirectML + 6-layer Safe-FP16 BERT (`120.25 MB`, Ep 1 `cos192=0.8802`): prewarm `5,843 ms`, cold synth `3,032 ms` (`RTF 0.3554`), warm synth `1,844 ms` (`RTF 0.3424`), live speaking RAM `380.2 MB` WS.
      - DirectML + **8-layer Safe-FP16 BERT (`147.50 MB`, 5 total epochs on Colab A100, `cos192=0.9086`, `scos192=0.9497`, `cos1024=0.8146`, FP16 `SNR=66.63 dB`, `cos=1.000000`)**: prewarm `4,157 ms` (`5.5x` faster, `0.5 MB` WS post-trim), cold synth `2,696 ms` (`RTF 0.3084`), warm synth `1,658 ms` (`RTF 0.3065`), live speaking RAM `386–406 MB` WS (`-61%`, zero CUDA/cuDNN DLLs).
    - Installed the 8-layer `147.50 MB` `model_distill_fp16.onnx` locally, switched `Config/setting.yaml` to `tts_native_device: directml` and `defaults/setting.yaml` / `config.rs` default to `"auto"`, synced `Startup/elaina-tauri-debug.exe`, generated 3-way listening comparison under `Data/tts_cache/directml_preview/ab_preview.html`, and terminated `colab2::distill-b8` (leaving `colab` account 1 untouched).
    - Note: final HF upload of `base8_studio_fp16` hit `Ortensia` private storage quota (`BadRequestError: Private storage limit reached`); final `147.50 MB` `model_distill_fp16.onnx` and metrics were downloaded directly from A100 before VM shutdown.
- Phase 6.5 `v14_120m` 100-epoch acoustic + subspace-distilled `base8_v14_120m_fp16` deployment & Cloud-Only Model Conversion policy (`2026-12-11` / `2026-12-12`):
  - Trained 100-epoch (`57,191` steps) FP32 `Elaina_Official_JPExtra_v14_120m_40k` on `2,260` dual-ASR-aligned clean curated clips (`Ortensia/Elaina-sbv2-v8-native/official_jp_extra_fp32_v14_120m_40k/`).
  - Distilled 8-layer `Base-8L` DeBERTa student anchored to frozen `e100_s57191` `enc_p.bert_proj` (`cos192=0.911330`, `scos192=0.951565`, `cos1024=0.815429`, `val_loss=0.499746`; FP16 ONNX `146.62 MB`, ORT parity `cosine_sim=1.0`, `snr_db=68.37 dB`), archived to `Ortensia/Elaina-deberta-distill/base8_v14_120m_fp16/`.
  - Deployed both models locally under `Voice/Engines/Style-Bert-VITS2/` (`runtime-settings.json`, `rp-deployment.json`, `bert/model_distill_fp16.onnx`, `models/Elaina_Official_JPExtra_v14_120m_40k/`), verified end-to-end ORT CPU synthesis (`LOAD_OK=2.41s`, `BERT=58.6ms`, `ACOUSTIC=426.2ms`, `89,600` samples, `rms=0.0712`, `peak=0.3714`).
  - Codified the mandatory **Cloud-Only Model Conversion & Artifact Delivery** rule in workspace `AGENTS.md`: all model training, distillation, ONNX export, `onnxsim` graph simplification, and quantization/FP16 conversion must run on Colab cloud servers; only ready-to-use final artifacts may be pulled to the local machine.
Startup sync result: deployed (`Startup/elaina-tauri-debug.exe` synced via `elaina-rs/scripts/deploy-debug.ps1 -NoRestart -SkipWeb`, SHA-256 verified).
Problems encountered:
- PyTorch 2.9+ legacy `dynamo=False` ONNX tracing stalled in Windows unit tests; switched `export_two_input_onnx` to use default `torch.export` with `dynamo=False` fallback only on exception (test runtime dropped to 5.6s).
- Existing engine venvs pointed to moved Python paths; verified via `uv run --no-project --python 3.11`.
- Early `v5` L1 launch caught two wiring bugs at Epoch 4 (`l1_work/dataset` fallback and `v3` episode-level `val` over-routing); immediately fixed via explicit symlink + 95/5 split and verified at exact `692` train clips (`28` steps/epoch).
- Pre-trim Whisper hallucination (`※この動画は...`) detected in anchor text and fixed by exact-span bf16 `whisper-large-v3` re-transcription across all 394 curated segments (`0` dropped).
- `deberta_student.projector` wraps `nn.Linear` inside `FeatureProjector(.net)`; added `_unwrap_linear_projector` in `export_trt/fusion.py` and unit-tested it.
- Stopped incremental `v8` mining on L4 (`parallel-gpu-u2`) to replace legacy-derived `v3-v7` cuts with clean-slate `Elaina-native-v1` on G4; training audit of `v7_Unified` identified Stage-2 `kl_gain` decay from 245-dim whitened PCA tail noise, `_is_no_decay_param` skipping weight decay on `"style"` adapters, text memorization during `style_cond_dropout=0.15`, `segment_size=32768`, and posterior-only `val_mel_gain=0.0` blind spot (to fix in `v7.1` on `Elaina-native-v1`).
- In `v8_native_v1`, inverse-flow prior losses without adversarial/phase supervision degraded decoder/flow phase coherence into metallic buzz (resolved in `Elaina_RP_v8_1_CleanFlow`); in GSV self-Q&A benchmarks, absence of `"……そう、私です"` in the 61.90 min set, `cut5` mid-word splitting, OpenJTalk `私 -> わたくし`, and mismatched two-beat anchor acoustics caused unnatural delivery (resolved in `GSV v8.2` + `cut0` + PV studio gold + `わたし` normalization).
Remaining risks/follow-up:
- Complete user listening review on `:8766` (`v8_1_vs_gsv_v8_2_master_ab.html`) between `GSV v5dev v8.2`, `GSV v2ProPlus v8.2`, and `SBV2 v8.1 CleanFlow`; keep both Colab GPUs (`default::v8-exp-a1` and `ultra2::v8-native-u2`) alive for next-round iteration, optionally distill/export TRT `.engine` plans on RTX 4070 Laptop after model selection, and integrate into `elaina-rs`.
Commit: `feat(sbv2-v4): add unified prosody architecture, ellipsis text hygiene, and Phase 4.4 CleanFlow KL-contrastive fix`.
