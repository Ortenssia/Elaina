# Style-Bert-VITS2-RP v4 — Phase 1 Pipeline (`Tool/voice/sbv2_v4/`)

Isolated, version-controlled toolchain for Phase 1 high-purity vocal cleaning,
multi-speaker & overlap removal, multi-emotion bucketing, and private Hugging Face
dataset packaging (`Ortensia/Elaina-clean-v4`).

Runtime work directories, caches, and generated datasets stay under the gitignored
`Voice/Training/sbv2-rp-v4/phase1/` directory (or `/content/drive/MyDrive/sbv2_v4_phase1`
on Google Colab) and never modify `Voice/Engines/Style-Bert-VITS2/`.

## Multi-Speaker & Overlap Defense Layers

Because raw anime episodes (12 eps) and Drama CDs (38 tracks) contain many other
characters plus voice-changer gimmick tracks (`変声機`, Drama CD tracks 18–20),
every candidate segment passes four speaker-purity checks before entering training:

1. **Verified Elaina Enrollment**: SHA-256 verified pure Elaina references
   (`Characters/Elaina/Voice/ref/Neutral/Neutral_Soft_*.wav`, pulled automatically
   from `Ortensia/Elaina-character-assets` in Colab), strictly excluded from
   train/val/eval splits.
2. **Dual-Encoder Verification**: Whole-clip cosine similarity on WeSpeaker
   (`pyannote/wespeaker-voxceleb-resnet34-LM`, same 256-dim space as SBV2 style
   vectors) cross-checked with SpeechBrain ECAPA-TDNN, plus optional negative
   speaker prototypes (`sim_elaina - sim_other >= 0.08`).
3. **Intra-Clip Sliding Sub-Window Consistency**: For clips >= 2.4 s, checks 1.5 s
   sliding windows (0.5 s hop) to reject clips where another character interrupts
   mid-utterance.
4. **Overlapped Speech & Special Track Handling**: Uses `pyannote/overlapped-speech-detection`
   when HF gated access is granted (explicitly logging `degraded_subwindow_only`
   otherwise), and routes Drama CD `変声機` tracks into `quarantine` by default for
   manual inspection.

## Local Dry-Run Commands (Windows / Linux)

```powershell
# Check installed dependencies and capabilities
uv run --no-project --python 3.11 --with numpy --with soundfile python -m Tool.voice.sbv2_v4.phase1_pipeline check-env

# Discover raw anime/Drama CD/bonus files and verify special-track flags
uv run --no-project --python 3.11 --with numpy --with soundfile python -m Tool.voice.sbv2_v4.phase1_pipeline discover

# Build SHA-256 verified enrollment manifest from Characters/Elaina/Voice/ref/Neutral
uv run --no-project --python 3.11 --with numpy --with soundfile python -m Tool.voice.sbv2_v4.phase1_pipeline prepare-enrollment
```

## Google Colab A100 Execution

1. Open `Tool/voice/sbv2_v4/phase1_colab_a100_clean_and_bucket.ipynb` in Google Colab
   and select **A100 GPU**.
2. Add your Hugging Face token (`HF_TOKEN`) in Colab Secrets (key icon on the left).
   - Recommended: accept model terms for `pyannote/segmentation-3.0` and
     `pyannote/overlapped-speech-detection` on Hugging Face to enable neural overlap
     detection (otherwise the pipeline automatically reports degraded mode and uses
     sub-window consistency).
3. Pack `Tool/voice` into a small zip (e.g. `sbv2_v4_code.zip`) and upload to Colab
   (or mount via Drive / private git clone) as instructed in Cell 2.
4. Run **Gate 1 (Fixed-Window Acceptance)** and listen inline to confirm
   `BS-RoFormer` vs `BS-RoFormer + De-Reverb` preserves breath and fricatives.
5. Run the full cleaning + purification + emotion bucketing cell.
6. Run **Gate 2 (Top-20 Per-Bucket & Quarantine Review)** to verify zero speaker
   leakage before executing the final cell to upload `Ortensia/Elaina-clean-v4`.
