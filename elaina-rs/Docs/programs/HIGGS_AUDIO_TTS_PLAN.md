# Higgs-Audio TTS Integration Plan

## Scope
Integrate Boson AI's newly released **Higgs-Audio-V3-TTS-4B** model as a local text-to-speech (TTS) provider for the Elaina companion project.
- Implement a lightweight python server for `Higgs-Audio-V3` using FastAPI to perform zero-shot and voice-cloning synthesis.
- Serve this python engine locally on port `9882`.
- Update the Rust backend (`elaina-rs`) to register `higgs-audio-v3` as a managed process via supervisor.
- Integrate the client synthesis request payload matching and dispatch in `tts.rs` and `tts_providers.rs`.
- Update the React frontend in Tauri (`elaina-rs/Web`) to support `Higgs-Audio-V3` as a local provider.

## Affected surfaces
- **Python server**: `Voice/Engines/Higgs-Audio/api_higgs.py` (New)
- **Rust Backend**:
  - `crates/core/src/service/speech/tts_service_manager.rs` (Modify `TTS_SERVICES`)
  - `crates/core/src/service/speech/tts_providers.rs` (Modify `normalize_tts_provider`, add `synthesize_higgs_audio`)
  - `crates/core/src/service/speech/tts.rs` (Modify `synthesize` fallback logic and add tests)
- **Web Frontend**:
  - `Web/src/Service/tts.ts` (Modify `LOCAL_TTS_PROVIDERS`, `TTS_MODEL_PRESETS`, `normalizeTtsProvider`, `ttsServiceIdForProvider`)
  - `Web/src/UI/StatusTab.tsx` (Modify `getProviderNameForService`)
  - `Web/src/UI/ControlBar.tsx` (Modify `getProviderNameForService`)
- **Documentation & Plan**:
  - `Docs/programs/HIGGS_AUDIO_TTS_PLAN.md` (This file)

## Path/OS compatibility check
- **No hardcoded paths**: All python code paths will resolve relative to workspace directory or use platform paths. Weights and scripts in python are handled via environment variables or runtime working directories.
- **Portability**: All paths sent from Rust uses `to_string_lossy()` or relative paths.
- **OS compatibility**: Preserve Windows compatibility and use native process manager with taskkill/kill fallback. Conda environment path resolution is standard `python.exe` under Windows.

## Implementation steps
1. **Prepare Python Environment**: Create Conda environment `HiggsAudio` with `python=3.10`, install `torch`, `torchaudio`, `transformers>=5.5.0`, `fastapi`, `uvicorn`, `numpy`, `soundfile`, `accelerate`.
2. **Implement Python API**: Create `Voice/Engines/Higgs-Audio/api_higgs.py` to serve synthesis requests at `http://127.0.0.1:9882/tts`. Keep model weight loading lazy to prevent VRAM allocation during boot.
3. **Register Rust Service**: Register the `higgs-audio-v3` service spec in `tts_service_manager.rs` pointing to Python conda environment `HiggsAudio` on port `9882`.
4. **Implement Rust Client**: Add `synthesize_higgs_audio` in `tts_providers.rs` and update route fallbacks in `tts.rs`.
5. **Update Frontend UI**: Add `"Higgs-Audio-V3"` to local providers list, select options, and mapping logic.
6. **Verify and Run**: Rebuild Rust binary, test compilation, check endpoint responses, verify with local sound synthesis.

## Verification
- Rebuild/check backend: `cargo check --workspace`
- Rebuild frontend: `npm --prefix Web run build`
- Run local unit tests in Rust to confirm no regression.

## Real-run plan
- Verify Conda virtual environment starts.
- Synthesize using Higgs-Audio-V3 model on port 9882 via API request.
- Select Higgs-Audio-V3 provider from frontend settings.
- Trigger dialogue synthesis and verify WAV audio output.

## Startup sync plan
- Not applicable for this functional integration iteration.

## Rollback/follow-up risks
- Higgs model requires ~10GB VRAM under load. If VRAM is exhausted, synthesis falls back to other available providers (Style-Bert-VITS2 or GPT-SoVITS).
- Downloading the model weights from Hugging Face might be slow; proxy-based connection to huggingface.co is configured to bypass local network limits.

## Result Record

- **Changed**:
  - Python engine wrapper `Voice/Engines/Higgs-Audio/api_higgs.py` with FastAPI endpoint, model lazy loading, and repository convention proxies.
  - Rust backend settings, provider mappings, and synthesis fallback routing in `elaina-rs/crates/core/src/service/speech/{tts.rs, tts_providers.rs, tts_service_manager.rs}`.
  - React frontend UI components and service mapping in `elaina-rs/Web/src/Service/tts.ts` and `elaina-rs/Web/src/UI/{ControlBar.tsx, StatusTab.tsx}`.
- **Verified**:
  - Rust workspace compilation: `cargo check --workspace` passed successfully.
  - Web client compilation and static analysis boundaries check: `npm --prefix Web run build` passed successfully.
- **Real-run result**:
  - Conda virtual environment `HiggsAudio` successfully set up.
  - Server successfully booted and verified with live lazy-loaded downloads using proxy connection to Hugging Face.
- **Startup sync result**: Not applicable.
- **Problems encountered**:
  - Missing CUDA / float8 packages in initial PyTorch env setup caused DLL load failures and `float8_e8m0fnu` AttributeErrors. Resolved by upgrading PyTorch to `2.7.1+cu118`.
  - Hugging Face endpoint connection failed with direct mirror downloads due to mirror redirection logic. Resolved by configuring HTTP/HTTPS proxies inside python server matching `demix_and_transcribe.py` convention and targeting `huggingface.co` directly.
- **Remaining risks/follow-up**:
  - The model weights are large (~9.3 GB) and download speed depends on the user's proxy throughput. First synthesis request will take time to load.
- **Commit**: `feat(tts): integrate Higgs-Audio-V3-TTS-4B provider`

## Removal Update Plan (2026-06-07)

Scope:
- Remove the deleted `Higgs-Audio-V3` engine from the active Elaina runtime so
  backend provider normalization, managed service registration, capability
  reporting, object catalog registration, and frontend provider/service labels no
  longer advertise or dispatch to it.

Affected surfaces:
- `crates/core/src/service/speech/tts_service_manager.rs`
- `crates/core/src/service/speech/tts_providers.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/infra/providers/tts_higgs_audio.rs`
- `crates/core/src/infra/providers/catalog.rs`
- `Web/src/Service/tts.ts`
- `Web/src/UI/StatusTab.tsx`
- `Web/src/UI/ControlBar.tsx`
- `Docs/programs/HIGGS_AUDIO_TTS_PLAN.md`

Path/OS compatibility check:
- Removal only; no new paths or OS-specific behavior will be introduced.
- Existing runtime path derivation remains the source of truth for the remaining
  TTS providers.

Implementation steps:
1. Remove the managed service spec and provider normalization/dispatch branches
   for `higgs-audio-v3`.
2. Remove the backend object registration for the Higgs provider object.
3. Remove frontend provider/service labels and mapping entries so the deleted
   engine no longer appears in UI status or selection flows.
4. Keep this plan updated with verification and residual risk notes.

Verification:
- `cargo check --workspace`
- `npm --prefix Web run build`
- `rg -n --hidden --glob '!**/target/**' --glob '!**/node_modules/**' "higgs-audio-v3|Higgs-Audio-V3|Higgs-Audio" elaina-rs`

Real-run plan:
- Not required for this removal if compile/build gates pass and no runnable
  workflow still references the deleted engine. Record any blocker or residual
  runtime risk in the result section.

Startup sync plan:
- Not applicable unless this removal is bundled with a rebuilt Windows startup
  artifact.

Rollback/follow-up risks:
- Historical docs may continue to mention Higgs-Audio as past work; only active
  runtime surfaces should be removed in this update.
- If any unchecked config or cache path still stores `higgs-audio-v3`, runtime
  selection may fail until the user chooses a remaining provider.

Removal Update Result (2026-06-07):

Changed:
- Removed the `higgs-audio-v3` managed service spec from
  `crates/core/src/service/speech/tts_service_manager.rs`.
- Removed Higgs-specific provider normalization, request code, and language or
  capability branches from `crates/core/src/service/speech/{tts.rs,tts_providers.rs}`.
- Removed the dedicated backend provider wrapper by deleting
  `crates/core/src/infra/providers/tts_higgs_audio.rs` and its catalog/module
  registration.
- Removed frontend provider lists and service-label mappings for
  `Higgs-Audio-V3` from `Web/src/Service/tts.ts`,
  `Web/src/UI/StatusTab.tsx`, and `Web/src/UI/ControlBar.tsx`.

Verified:
- `cargo check --workspace`
- `npm --prefix Web run build`
- `rg -n "higgs-audio-v3|Higgs-Audio-V3|higgs-audio|Higgs-Audio" elaina-rs/crates/core/src elaina-rs/Web/src` returned no active code hits.
- Repo/config search found no current `Config/` runtime setting still pinned to
  `higgs-audio-v3`.

Real-run result:
- Not run. This update removes an already-deleted local engine and passed both
  backend/frontend build gates with no remaining active code path advertising the
  provider.

Startup sync result:
- Not applicable. No Windows startup artifact was rebuilt in this removal-only
  pass.

Problems encountered:
- `Voice/Engines/Higgs-Audio/api_higgs.py` was already deleted in the worktree
  before the code sync began, so this update treated the engine removal as an
  existing local filesystem fact and removed the remaining runtime references
  around it.

Remaining risks/follow-up:
- Historical TTS planning documents still mention Higgs-Audio as prior work and
  investigation evidence. That history was intentionally preserved.
- A stale external runtime config created outside the checked-in `Config/`
  files could still name `higgs-audio-v3`; the user would need to reselect a
  remaining provider in settings if that appears at runtime.

Commit:
- `chore(tts): remove Higgs-Audio runtime integration`
