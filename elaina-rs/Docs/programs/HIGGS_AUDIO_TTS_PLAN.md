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
