# Isolated ONNX voice runtime

This adapter runs the existing Japanese Style-Bert-VITS2 exports on CUDA without
importing PyTorch. Original weights, precision (FP32), voice controls and the
original Python environment are retained. No renderer or clothing settings change.
Model weights are externalized into ONNX data files to avoid embedding their
large protobuf payloads in the inference process. CUDA convolution workspace is
bounded with the DEFAULT algorithm and `cudnn_conv_use_max_workspace=0`.

The current validated model is `Elaina/Elaina_e100_s41000`. The adapter exposes
`/health`, `/models/info` and the application's GET/POST `/voice` query contract.
Only prepared exports appear in its catalog. Unexported models, non-Japanese
speech and reference-audio style extraction require the original runtime. CUDA
initialization failure is explicit; CPU shape operations are allowed, but a
CPU-only session is rejected. Windows CUDA DLL discovery changes only the child
process environment. Linux has path/platform support but is not validated here.

## Prepare

Run from the repository root with the existing Style-Bert engine and its matching
FP32 BERT/acoustic ONNX exports available. The PowerShell examples below use local
paths; on Linux the venv interpreter is `bin/python` instead of `Scripts/python.exe`.

```powershell
$engine = Join-Path (Get-Location) 'Voice/Engines/Style-Bert-VITS2'
$scripts = Join-Path (Get-Location) 'elaina-rs/scripts/tts_onnx'
$originalPython = Join-Path $engine 'venv/Scripts/python.exe'
$onnxPython = Join-Path $engine 'venv-onnx/Scripts/python.exe'
& $originalPython -B "$scripts/setup_runtime.py" --engine-root $engine
& $onnxPython -B "$scripts/prepare_assets.py" --engine-root $engine
```

Setup creates `venv-onnx`, installs pinned dependencies there, and copies the
existing offline pronunciation dictionary. It does not enable the adapter.
Asset preparation is a one-time operation: it refuses to overwrite generated
graphs. Retain/move the previous generated `onnx-runtime` directory before a full
re-preparation, then rerun setup and validation. Never remove original model
assets. Additional models require matching exports and separate preparation and
validation; the included preparation command prepares one model at a time.

The generated BERT filename `model_fp16.onnx` is required by the bundled upstream
loader. Its tensor values remain **FP32**. `assets.json` records source SHA-256
hashes. Generated environments, graphs, audio and evidence remain local.

## Validate before enabling

Use separate fresh processes for baseline and candidate. Run without `python -O`
so the verification assertions remain active. These commands save WAVs and never
play audio. PowerShell 7 writes the JSON log lines as UTF-8.

```powershell
$evidence = Join-Path (Get-Location) 'Data/Runtime/tts_onnx_validation'
New-Item -ItemType Directory -Force $evidence | Out-Null
& $originalPython -B "$scripts/benchmark.py" torch --engine-root $engine --output "$evidence/normal" *> "$evidence/torch.log"
if ($LASTEXITCODE) { throw 'Baseline failed' }
& $onnxPython -B "$scripts/benchmark.py" onnx --engine-root $engine --output "$evidence/normal" *> "$evidence/onnx.log"
if ($LASTEXITCODE) { throw 'Candidate failed' }
& $originalPython -B "$scripts/benchmark.py" torch --engine-root $engine --output "$evidence/parity" --deterministic
if ($LASTEXITCODE) { throw 'Baseline parity run failed' }
& $onnxPython -B "$scripts/benchmark.py" onnx --engine-root $engine --output "$evidence/parity" --deterministic
if ($LASTEXITCODE) { throw 'Candidate parity run failed' }
& $onnxPython -B "$scripts/compare_audio.py" "$evidence/parity"
if ($LASTEXITCODE) { throw 'Waveform comparison failed' }
& $onnxPython -B "$scripts/smoke_http.py" --engine-root $engine --output "$evidence/http"
if ($LASTEXITCODE) { throw 'HTTP smoke failed' }
& $onnxPython -B "$scripts/accept_runtime.py" --engine-root $engine --baseline "$evidence/torch.log" --candidate "$evidence/onnx.log" --comparison "$evidence/parity/comparison.json" --http-smoke "$evidence/http/http-smoke.json"
```

Acceptance writes `onnx-runtime/validated.json` only after reduced peak working
set, non-increased peak private commit, synthesis faster than playback, waveform
agreement and the CUDA HTTP contract have passed. Working set is resident system
RAM; Windows `peak_pagefile` is peak private committed memory, not VRAM or actual
pagefile I/O. The acceptance tool currently requires Windows memory counters.
Changing weights, dependencies or inference settings requires fresh validation.

On this Windows RTX 4070 Laptop machine, three representative utterances reduced
process peak working set from 1776.59 to 1091.49 MiB (38.6%). Peak private commit
fell from 4703.64 to 4547.14 MiB (3.3%). This is a voice-process benchmark, not a
whole-application or VRAM reduction claim. Longer speech is slower (about 1.11 s
versus 0.57 s in this sample). Model loading is separate from synthesis: the
first HTTP voice request took 15.61 s including acoustic loading. Deterministic
waveforms had correlation above 0.99994 and SNR above 39.5 dB; audible quality
remains unverified by listening.

## Selection and rollback

On application restart, `ELAINA_STYLE_BERT_RUNTIME=auto` (the default) selects
ONNX only with local validation evidence and required artifacts. `onnx` explicitly
requires that preparation; `torch` selects the original service. To roll back for
the current launch, set the environment variable before launching Elaina:

```powershell
$env:ELAINA_STYLE_BERT_RUNTIME = 'torch'
& ./Startup/elaina-tauri-debug.exe
```

For persistent local rollback, rename `onnx-runtime/validated.json` and restart
the application. Existing externally owned services are not replaced; stop them
through their owner before verifying a runtime switch. The original environment
and models are preserved. The normal supervisor and idle-reclamation behavior
continue to own the selected service.
