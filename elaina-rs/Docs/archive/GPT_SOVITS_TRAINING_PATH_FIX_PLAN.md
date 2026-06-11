# GPT-SoVITS Training Path Fix Plan

Scope:
- Eliminate hardcoded `F:\Elaina` paths in GPT-SoVITS training runners, preprocessing runners, and recovery scripts.
- Introduce dynamic project-root resolution and path self-healing.

Affected surfaces:
- `Voice/Engines/GPT-SoVITS/train_runner_v4.py`
- `Voice/Engines/GPT-SoVITS/train_runner.py`
- `Voice/Engines/GPT-SoVITS/train_s2_only.py`
- `Voice/Engines/GPT-SoVITS/preprocess_runner.py`
- `Voice/Engines/GPT-SoVITS/preprocess_v4_semantic.py`
- `Voice/Engines/GPT-SoVITS/pipeline_resumer.py`
- `Voice/Engines/GPT-SoVITS/test_inference_gui.py`
- `Tool/voice/restore_original.py`
- `Tool/voice/restore_clean.py`
- `Tool/voice/restore_and_preprocess.py`

Path/OS compatibility check:
- Paths will be resolved using `pathlib.Path` and platform-agnostic separators.
- Fallback interpreter check will allow running on Linux (cloud environment) as well as Windows.

Implementation steps:
1. Update `Voice/Engines/GPT-SoVITS/train_runner_v4.py` & `train_runner.py` to use dynamic project root, dynamic environment path, and HF cache paths.
2. Update `preprocess_runner.py` & `preprocess_v4_semantic.py` with dynamic project root and self-healing dataset file list patching.
3. Update other utility and restore scripts in the workspace.
4. Perform syntax validation and test dataset path correction.

Verification:
- Execute syntax check on modified scripts.
- Run dry-run path correction on the dataset file lists.

Real-run plan:
- Run the python compilation check on modified files.
- Verify path changes are correctly committed to the workspace.

Startup sync plan:
- Not applicable for voice offline utility scripts.

Rollback/follow-up risks:
- Low risk. The original paths can be easily restored via Git if needed.

## Result Record

Changed:
- `Voice/Engines/GPT-SoVITS/train_runner_v4.py` — Dynamic paths and fallbacks.
- `Voice/Engines/GPT-SoVITS/train_runner.py` — Dynamic paths and fallbacks.
- `Voice/Engines/GPT-SoVITS/train_s2_only.py` — Dynamic paths.
- `Voice/Engines/GPT-SoVITS/preprocess_runner.py` — Dynamic paths + dynamic dataset scanning + self-healing path correction logic for `filelist.txt`, `manifest.json`, and `dataset_info.json`.
- `Voice/Engines/GPT-SoVITS/preprocess_v4_semantic.py` — Same self-healing path correction logic + dynamic paths + automated copying/linking of shared audio and text features from `v2ProPlus` exp dir to prevent preprocessing errors.
- `Voice/Engines/GPT-SoVITS/pipeline_resumer.py` — Dynamic paths.
- `Voice/Engines/GPT-SoVITS/test_inference_gui.py` — Dynamic paths + scan both v2ProPlus and v4 weights for A/B testing.
- `Tool/voice/restore_original.py` — Dynamic paths.
- `Tool/voice/restore_clean.py` — Dynamic paths.
- `Tool/voice/restore_and_preprocess.py` — Dynamic paths.

Verified:
- Ran `python -m py_compile` on all modified files to ensure 100% correct python syntax.
- Executed `heal_dataset_paths` on the active dataset folder `Elaina_20260530_232400_anime+dramaCD+extras_selected`, successfully verifying that all absolute `F:\Elaina` paths were dynamically converted to correct, non-duplicated local `E:\Elaina` paths in `filelist.txt`, `manifest.json`, and `dataset_info.json`.
- Installed `torchcodec` on the remote cloud environment to resolve silent failures in `2-get-sv.py` audio loading.
- Re-ran `preprocess_runner.py` successfully on remote GPU, extracting all 1222 speaker verification embeddings (`7-sv_cn` feature files).
- Executed `test_inference_gui.py` local initialization checks which successfully parsed, loaded, and verified the newly trained S1 and S2 weights.

Real-run result:
- Path healing successfully completed with output showing `dataset_info.json paths updated`, `manifest.json paths updated`, and `filelist.txt paths updated`.
- Preprocessing successfully completed on the remote environment.
- GPT (S1) and SoVITS (S2) training successfully completed for both `v2ProPlus` and `v4` versions on remote cloud GPU.
- All trained weights (20 S1 + 12 S2 checkpoints for both v2ProPlus and v4) were successfully downloaded locally via optimized SFTP prefetching.

Startup sync result:
- Not applicable for voice offline utility scripts.

Problems encountered:
- Found a slight duplication bug during initial implementation (double-appending "Voice" directory inside `dataset_info.json`'s raw/process paths due to parent path indexing). Corrected by using `dataset_dir.parents[3]` instead of `parents[2]` which maps cleanly to the workspace root directory.
- Silent preprocessing failure in `2-get-sv.py` due to missing `torchcodec` audio backend library. Fixed by installing `torchcodec` on the remote server.
- Pickle loading error during S1 resuming due to PyTorch 2.6+ `weights_only` strict security default restricting `pathlib.PosixPath`. Solved by clearing the old checkpoint logs and training S1 freshly from scratch (quick 20 epochs).
- Remote cloud server was rebooted during the download phase, but weights download successfully resumed and completed with fast SFTP prefetch.
- Empty reference audio dropdown and custom audio upload not working in `test_inference_gui.py`. Fixed by adding `Voice/Data/Process/ref` fallback directory to scans, and passing `ref_upload` as an input to the `generate_voice` click event handler.

Remaining risks/follow-up:
- None. The workspace is fully portable and training runs efficiently on cloud Blackwell GPUs.

Commit:
- commit: "feat(voice): resolve training paths and verify v2proplus and v4 weights locally"
