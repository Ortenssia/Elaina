# GPT-SoVITS V5 Cleanup And Retraining Plan

Status: stopped at the user's request (2026-11-14). Local legacy-weight cleanup
is complete; V5 training did not start.

## Scope

Retire the local pre-V5 GPT-SoVITS model assets and bootstrap the upstream V5
series for a fresh Elaina fine-tune. This plan covers:

- Removing local v2ProPlus/v4 fine-tuned checkpoints, their weight folders,
  and the legacy `tts_infer.yaml` / `tts_infer_v4.yaml` inference configs under
  `Voice/Engines/GPT-SoVITS`. No v4 weight folders exist in this checkout.
- Preserving `Voice/Data/Raw`, `Voice/Data/Process`, Style-Bert-VITS2 assets,
  private Hugging Face backups, historical archive documents, and the asset
  inventory itself. The inventory remains a record of the pinned remote
  snapshot, not a promise that every retired local file still exists.
- Installing the upstream GPT-SoVITS `main` codebase into the existing
  `Voice/Engines/GPT-SoVITS` engine directory, provisioning V5 base models,
  and writing `tts_infer_v5dev.yaml` / `tts_infer_v5turbo.yaml`.
- Updating the V5 model preflight to discover the real V5 base filenames from
  Hugging Face instead of storing opaque filename placeholders.
- Validate the complete BERT/HubERT weights, tokenizer and preprocessing assets,
  pin the model revision, and verify both V5 config paths against real files.
- Install training dependencies into the isolated engine-local Python 3.11
  environment and execute CUDA/model-loading and training CLI checks. Keep the
  installation separate from other voice engines and global Python.
- Preparing the V5 fine-tuning environment and identifying a transcribed
  training corpus. The user cancelled this work after confirming that the
  previous annotated dataset was probably deleted.

This plan does not change the Rust/Tauri application contract, provider IDs,
ports, or protocol envelopes. Those remain on the V5Dev/V5Turbo routing
established by `GPT_SOVITS_V5_MIGRATION_PLAN.md`.

## Compatibility

- Active provider IDs stay `gpt-sovits-v5dev` / `gpt-sovits-v5turbo`.
- External V5 engine paths stay repository-relative. The upstream engine is
  installed in place under `Voice/Engines/GPT-SoVITS`, so existing service
  specs, launchers, and scan folders remain valid.
- `v5dev` is the conservative 32-step/CFG path and remains the default.
  `v5turbo` remains the 4-step low-latency path with the known sustained-CUDA
  stability caveat.
- Old v2ProPlus checkpoints are not loadable by V5. Local deletion is safe for
  active routing only because the private backup snapshot is retained; a
  rollback requires restoring those remote files explicitly.

## Verification

1. Confirm every deletion target resolves under the engine root, then remove
   only the named retired folders/configs. Re-list the engine tree.
2. `git status --short` to confirm unrelated user changes remain untouched.
3. Clone upstream GPT-SoVITS and verify `api_v2.py`, `webui.py`,
   `GPT_SoVITS/s2_train_v3_lora.py`, and V5 module files exist locally.
4. Download V5 shared and dev/turbo base assets with `huggingface_hub`; verify
   sizes and write V5 inference configs.
5. `python -m py_compile Tool/maintenance/check_gpt_sovits_models.py` and
   `python Tool/maintenance/check_gpt_sovits_models.py` report no missing V5
   base assets.
6. `npm --prefix elaina-rs/Web run check:docs` for active documentation links.
7. For any tracked script change, run the focused Python check. No Tauri build
   or Startup sync is required unless application code changes.
8. Record training readiness: environment, accepted dataset, filelist/
   features, and whether a real V5 LoRA run started. If a required gate is
   missing, stop before training and record the exact blocker.

## Rollback And Risks

- Rollback of repository changes is a revert of this plan and script/doc
  updates. Restoring retired local weights requires the private HF snapshot.
- Downloading or replacing the external engine is not covered by Git; keep the
  deleted asset list and remote repository revisions in this record.
- Any future V5 fine-tune requires a transcribed training corpus or rebuilding
  one from the retained original media. No audible quality was evaluated.
- CodeGraph is not initialized in this checkout and no `codegraph_*` MCP tool
  is exposed. This task uses literal path/asset inventory rather than
  structural symbol queries; no codegraph re-verification is claimed.

## Results And Commit

- Retired local v2ProPlus weights and configuration were deleted in the previous
  execution. No v4 weights were present. Upstream V5 code and acoustic base
  weights are installed; the historical backup directory contains no files.
- PyTorch 2.6.0+cu124 and torchaudio 2.6.0+cu124 installed successfully in the
  isolated Python 3.11 environment; the earlier download has completed.
- The first model inventory incorrectly treated BERT/HubERT config files as
  readiness. Expand it to require their actual model weights and companion
  files before reporting success.
- The project data tree contains only original media and generated TTS cache;
  neither is an accepted WAV/transcript fine-tuning corpus. The user's private
  Hugging Face dataset repositories also contain only the backed-up raw media,
  character resources and text resource library. Asked for the prior annotated
  training corpus location while continuing environment preparation. The user
  replied that the dataset was probably deleted and cancelled the fine-tune.
- Stopped the task-owned requirements installation and companion model
  download, including their child processes. Verified no matching install,
  download, GPT training or SoVITS training process remained. No fine-tuned V5
  checkpoint was created.
- External engine revision: `6d51ffceafbf240145619af4c92408a6e54b7924`.
  V5 acoustic dev/turbo bases, vocoder, shared GPT base and both variant
  inference configs are retained. Complete HubERT assets were downloaded.
  BERT model weights and tokenizer remain missing; the environment is not
  reported as ready for inference or training.
- The model inventory now requires complete BERT/HubERT companions, nonempty
  files, derives acoustic filenames from the V5 variant, and pins downloads to
  `8f8857563c040d542de108a2c18b0425abd6c9c5`. Check-only operation does not
  create the model directory. Existing nonempty files are not hash-verified.
- `python -m py_compile Tool/maintenance/check_gpt_sovits_models.py`: pass.
  The offline model inventory correctly exits 1 and lists the two missing
  BERT files for both variants. All v2/v2Pro/v2ProPlus/v4 GPT/SoVITS weight
  directories are absent. Original media and private backup snapshots remain.
- `npm --prefix elaina-rs/Web run check:docs`: pass (167 links, 36 files).
  Task-scoped `git diff --check`: pass.
- Startup sync: not applicable; no Rust/Tauri or frontend files changed in this
  cleanup/preparation task.
- Commit name: `chore(voice): record legacy cleanup and stopped V5 setup`.
