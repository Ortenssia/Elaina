# Isolated ONNX voice runtime

This adapter runs the existing Japanese Style-Bert-VITS2 exports on CUDA without
importing PyTorch. Original weights, precision (FP32), voice controls and the
original Python environment are retained. No renderer or clothing settings change.
Model weights are externalized into ONNX data files to avoid embedding their
large protobuf payloads in the inference process. Legacy balanced sessions use
the DEFAULT convolution algorithm and `cudnn_conv_use_max_workspace=0`; the RP
profile below uses its independently validated session settings.

The default model is `Elaina_RP_v3_200ep_b16/Elaina_RP_v3_200ep_b16_e200_s21400`;
`Elaina/Elaina_e100_s41000` remains available for comparison. The adapter exposes
`/health`, `/models/info` and the application's GET/POST `/voice` query contract.
Only prepared exports appear in its catalog. The deployed JP-Extra models support
Japanese synthesis. Reference-audio conditioning uses the accepted offline
WeSpeaker ONNX encoder; unexported acoustic weights need an export first. CUDA
initialization failure is explicit; CPU shape operations are allowed, but a
CPU-only session is rejected. Windows CUDA DLL discovery changes only the child
process environment. Linux has path/platform support but is not validated here.

## RP final model deployment

RP bundles with `model.n_tones=3` and `data.blank_tone_id=2` use the
`style_bert_vits2_rp` namespace, preserving the trained Japanese-only vocabulary.
Legacy bundles keep their original model class and dictionary. The namespaced
package is installed by `install_rp_runtime.py` from the independent fork; its
manifest records source and deployed file hashes. Place the exact training
OpenJTalk dictionary under `rp-runtime/dictionary` alongside its hash manifest.

The RP route uses Python 3.12 in `venv-onnx-rp`. The deployment verified
onnxruntime-gpu 1.23.2, numpy 1.26.4, transformers 4.57.6,
pyopenjtalk-plus 0.4.1.post9, and the training fork of e2k 0.6.2 at commit
9920754e15d8c96404bef0bd81d424352fb7a48b. Install that exact e2k wheel, not just
an unqualified package with the same version. The local deployment evidence
contains the complete runtime lock and NVIDIA package versions.

`export_rp_model.py` preserves the unsimplified FP32 trace. Do not reintroduce
onnxsim without waveform acceptance: version 0.7.3 changed duration predictions.
Use `verify_rp_export.py` in separate Torch and ONNX processes to compare phone,
tone, BERT features and deterministic waveform outputs. The RP spatial FP32 profile uses BASIC graph optimization, two CPU threads,
sleeping idle workers and HEURISTIC CUDA convolution with transient workspace.
It does not retain the acoustic arena in balanced mode. Legacy options remain
unchanged. Latency acceptance
markers can be scoped under `onnx-runtime/validation/<family>/<checkpoint>`.

After actual CUDA/HTTP acceptance, `onnx-runtime/rp-deployment.json` with
`schema: 1`, `enabled: true`, and `python_env: "venv-onnx-rp"` selects that
Python environment. `runtime-settings.json.default_model` controls service
prewarming; the app's `runtime.models.tts_primary.model` selects the spoken
voice. Both must reference the same installed identity. Remove the RP marker
and restore the legacy default to roll back.

`launch_webui.py` hosts the original official UI with a model-aware factory,
so retained legacy and RP checkpoints use their respective implementations in a
separate Torch research environment. The installed daily entry point is the
official synthesis UI mounted at `http://127.0.0.1:5000/ui/`: it shares the API's
resident ONNX model, tokenizer, dictionary and reference cache. Selecting another
model through either interface still leaves only one acoustic checkpoint resident.
Null-model weight merging requires a separate export and is hidden in this UI.

### Unified startup and reference audio

The application and `tts_service_launcher` resolve the same Rust service manifest.
Both `Startup/WebUI/10_Style_Bert_VITS2_WebUI.bat` and
`11_Style_Bert_VITS2_API_Server.bat` use that launcher. If Elaina already owns the
service, open `/ui/` directly; the manual launcher refuses to take over an occupied
port. Ctrl+C stops the service owned by the manual launcher. This port replaces
the separate temporary WSL WebUI on 7860; the listening comparison remains on 7861.

After a Windows Debug build of `tts_service_launcher`, run
`python elaina-rs/scripts/tts_onnx/deploy_startup.py --project-root .` from the root
to synchronize its executable and batch entry points. Set local deployment
`rp-deployment.json.webui_enabled` to true to mount the UI. The validated UI
dependency set is Gradio 4.44.1, gradio-client 1.3.0, FastAPI 0.115.6 and
Pydantic 2.10.6; newer Pydantic schemas are incompatible with this upstream UI.

`reference_audio_path` accepts a readable local WAV/FLAC or another libsndfile
format, 0.1–30 seconds, up to 32 MiB and eight channels. Common sample rates from
8–96 kHz are supported. Invalid, silent or missing references return HTTP 422.
The encoder uses the original 16-kHz mono frontend, 80-bin centered Kaldi fbank,
and a validated FP32 ResNet34-LM graph. Its small CPU ONNX session is loaded only
on demand; acoustic/BERT synthesis remains on CUDA. The bounded in-memory cache
holds 16 embeddings keyed by file contents, so replacing a file invalidates its
entry without leaving stale emotion vectors. No Torch import or network download
is required for reference synthesis.

`export_style_encoder.py` exports the local original pyannote checkpoint.
`verify_style_encoder.py` compares original and ONNX embeddings in separate
environments, including stereo and resampling cases, before marking its manifest
accepted. Place the accepted graph/manifest under `onnx-runtime/reference`.
`kaldi-native-fbank==1.22.3` supplies the compatible feature frontend.

User pronunciation dictionaries compile to immutable content versions under
`onnx-runtime/user-dictionaries`, avoiding replacement of a dictionary mapped by
another process. Source changes take effect on the next service start.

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

### Convert an additional installed weight

In settings, select Style-Bert-VITS2 under the voice route and use **Convert to
ONNX** below its weight selector. Choose an installed safetensors checkpoint and
start conversion. The existing original venv and prepared shared ONNX environment
are required; this action does not install dependencies or download assets.

The runtime owns the background task, exposes phase progress and logs, and allows
cancellation/retry. Closing settings leaves it running; exiting Elaina stops it.
CPU graph optimization can take more than ten minutes, with a 30-minute job limit.
Windows owns the actual worker and descendants through a kill-on-close Job Object;
other platforms use the direct child interpreter with the pronunciation worker
disabled. Windows is exercised end to end; Linux export is not yet validated.

The worker stages a copy, calls the bundled FP32 exporter, checks the graph and
finite nonzero CPU synthesis, then publishes a complete graph/data pair under
`onnx-runtime/models`. Original weights and existing exports are preserved. A
source-hash receipt accompanies each export. Failed/cancelled staging is reclaimed
by the next export under an exclusive process lock. The HTTP catalog discovers
completed exports without renumbering current model IDs. Select the new weight
and use **Start and apply** to activate it; conversion does not change the route.

For a manual export from the repository root:

```powershell
& $originalPython -u -B "$scripts/export_model.py" --engine-root $engine --model 'Elaina/Elaina_e350_s118424'
```

This is single-weight format conversion, not waveform-parity or performance
acceptance. It does not update shared BERT assets or validation/profile markers.
Additional weights use the baseline graph until separately validated for an
optimized profile. The full acceptance procedure below remains applicable.

### Runtime and waveform acceptance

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

## Synthesis latency profile

The optional `pointwise-fp32` profile replaces eligible ungrouped, stride-one,
zero-padding 1x1 acoustic convolutions with equivalent MatMul/Add operations.
It retains FP32, TF32 disabled, bounded convolution workspace, and the existing
arena reclamation policy. Both BERT and acoustic sessions use graph optimization
and two intra-op threads. The bundled BERT loader has no SessionOptions argument,
so the adapter registers its session in the upstream language cache, with an
explicit compatibility check. Tokenization, G2P, assist text and inference still
use the bundled upstream implementation.

The production profile is independently gated by
`onnx-runtime/latency-validated.json`. An absent/incomplete marker retains the
original ONNX configuration. Set `ELAINA_ONNX_PROFILE=baseline` and restart to
roll back the latency optimization while retaining ONNX memory savings; removing
or renaming the latency marker has the same effect. The explicit
`pointwise-fp32` override is for candidate validation before enabling `auto`.

Prepare and validate from the repository root using the variables above:

```powershell
& $onnxPython -B "$scripts/convert_candidate.py" "$engine/onnx-runtime/models/Elaina/Elaina_e100_s41000.onnx" "$engine/onnx-runtime/pointwise/models/Elaina/Elaina_e100_s41000.onnx" --mode fp32-matmul
& $onnxPython -B "$scripts/test_latency.py"
& $onnxPython -B "$scripts/experiment.py" --engine-root $engine --output "$evidence/latency-baseline" --rounds 5 --production-profile baseline
& $onnxPython -B "$scripts/experiment.py" --engine-root $engine --output "$evidence/latency-candidate" --rounds 5 --production-profile pointwise-fp32
& $onnxPython -B "$scripts/compare_experiments.py" "$evidence/latency-baseline" "$evidence/latency-candidate"
& $onnxPython -B "$scripts/smoke_http.py" --engine-root $engine --output "$evidence/latency-http" --profile pointwise-fp32
& $onnxPython -B "$scripts/accept_latency.py" --engine-root $engine --comparison "$evidence/latency-candidate/comparison.json" --http-smoke "$evidence/latency-http/http-smoke.json"
```

Check every command's exit status before continuing. Conversion refuses to
overwrite an existing destination. Acceptance requires fifteen numerically
matching deterministic waveforms, at least 5% lower warm median time for each
of three text lengths, resident/committed peaks within 2% of the current ONNX
baseline, and a successful actual CUDA HTTP request. The 2% is a measurement
tolerance, not a claimed saving. Timings can vary with concurrent GPU workloads;
repeat in both orders in the intended usage environment. Exact production mode
does not intercept sessions. Other experiment options affect only the disposable
benchmark process and never enable candidates automatically.

`convert_candidate.py` also supports experimental FP16, extracted-decoder FP16,
and dynamic INT8 MatMul candidates. The extracted decoder isolates FP16 casts
from duration/flow computations. Full-model conversion, INT8 and TF32 were not
selected: they failed accuracy/execution checks or did not show a dependable
speed advantage. Larger workspaces were excluded from the balanced route because
they increased memory; the separately measured performance mode below permits
that tradeoff. In the measured CUDA
runtime, dynamic INT8 MatMul ran on CPU; a smaller graph was not faster.
These results apply to this model/provider, not all GPU quantization methods.

Relevant primary documentation: [ORT quantization](https://onnxruntime.ai/docs/performance/model-optimizations/quantization.html),
[FP16/mixed precision](https://onnxruntime.ai/docs/performance/model-optimizations/float16.html),
[CUDA convolution options](https://onnxruntime.ai/docs/execution-providers/CUDA-ExecutionProvider.html),
and [session threading](https://onnxruntime.ai/docs/performance/tune-performance/threading.html).

## Spatial FP32 latency profile

`spatial-fp32` builds on the pointwise graph and expands selected ungrouped,
stride-one spatial convolutions into Pad/Slice/Concat/MatMul/Add operations.
Weights remain FP32. Conversion arguments exclude the waveform decoder and
optionally limit input channels, avoiding large temporary windows at audio resolution.
The current candidate replaces 62 convolutions in the configured JP-Extra voice;
this selection is specific to that model and must be measured for other voices.

Prepare a separate graph; do not replace the pointwise or original exports:

```powershell
& $onnxPython -B "$scripts/convert_candidate.py" "$engine/onnx-runtime/pointwise/models/Elaina/Elaina_e100_s41000.onnx" "$engine/onnx-runtime/spatial/models/Elaina/Elaina_e100_s41000.onnx" --mode fp32-spatial --exclude-prefix /dec/
& $onnxPython -B "$scripts/test_latency.py"
```

Benchmark the actual service configuration with `experiment.py`, using separate
output directories and `--production-profile pointwise-fp32` versus
`--production-profile spatial-fp32`. Use at least five rounds per process; repeat
in reverse order. Run `compare_experiments.py` for each pair and inspect every
command's exit status. Profiling and session interception are separate experiments,
not production timing evidence.

```powershell
& $onnxPython -B "$scripts/smoke_http.py" --engine-root $engine --output "$evidence/spatial-http" --profile spatial-fp32
& $onnxPython -B "$scripts/accept_latency.py" --engine-root $engine --profile spatial-fp32 --comparison "$evidence/spatial-after/comparison.json" --confirmation "$evidence/spatial-after-reverse/comparison.json" --http-smoke "$evidence/spatial-http/http-smoke.json"
```

Spatial acceptance requires matching deterministic waveforms in both independent
process pairs, at least 10% faster short/middle warm medians, and long latency and
resident/committed peaks within 2% of the pointwise reference. The existing
pointwise acceptance criteria are unchanged. Synthesis and cold initialization
are separate metrics; a warm speedup does not establish faster startup.
The spatial profile also lets idle ORT workers sleep instead of spinning; the
pointwise profile retains its previous thread policy. Both retain two intra-op
threads. Balanced mode retains the original arena reclamation and workspace limit.

Only acceptance writes `onnx-runtime/spatial-validated.json`. With `auto`, complete
and validated spatial assets take priority; missing or invalid spatial evidence
falls back to the validated pointwise graph, then the original graph. The health
endpoint reports the selected profile. For rollback set
`ELAINA_ONNX_PROFILE=pointwise-fp32` (previous optimization) or `baseline`
(original ONNX), or rename only the spatial marker and restart. The explicit
`spatial-fp32` override permits candidate HTTP testing before acceptance.
No global CUDA settings, model weights, voice controls or live routes are changed.

## Balanced and performance modes

Modes control runtime resource use independently of the validated graph profile.
Both keep FP32 and disable TF32; neither changes the model weights, speech controls
or application idle shutdown. They take effect on the next voice-service start.

| Mode | Acoustic runtime policy | Intended use |
|---|---|---|
| `balanced` (default) | DEFAULT convolution, limited workspace, upstream per-call arena reclamation | Lower memory use alongside other workloads |
| `performance` | HEURISTIC convolution, larger cuDNN workspace, reuse acoustic CPU/GPU arenas until session unload | Lower warm synthesis latency with more memory available |

In the application, open **Settings > 魔力回路 > 语音合成 > 语音运行模式** with
Style-Bert selected. Choosing Balanced or Performance saves immediately. The
control shows the saved mode separately from the running mode. When an
application-managed service needs a restart, use **重启语音服务并应用**; saving
alone does not interrupt speech. Externally managed services must be restarted
by their owner. Unvalidated performance mode and environment overrides are
shown explicitly, with unavailable choices disabled.

For command-line selection from the repository root, use the variables in Prepare:

```powershell
& $onnxPython -B "$scripts/set_runtime_mode.py" performance --engine-root $engine
# Return to the default policy:
& $onnxPython -B "$scripts/set_runtime_mode.py" balanced --engine-root $engine
```

The selector validates availability before saving
`<engine>/onnx-runtime/runtime-settings.json`, preserving unrelated keys. Its
initial content is `{"mode":"balanced"}`. Priority is explicit server `--mode`,
then `ELAINA_ONNX_MODE`, then this file, then balanced. Application Settings uses
the same selector and validation, without adding a duplicate `setting.yaml` field.
An already running service must be restarted through its owner.
Malformed settings fail explicitly; missing or incompatible performance evidence
falls back to balanced and reports the reason through `/health` and the log.
Health also reports requested and active modes.

`set_runtime_mode.py --engine-root <engine> --json` reads the saved and next-start
policy without loading a model; adding a positional mode saves it and returns the
updated status. The application combines this with live health and supervisor
ownership. A pending mode is not reported as already running.

Performance requires a locally accepted spatial profile and a separate
`performance-validated.json`, binding model identity, graph/weight hashes,
ORT version and policy. Changing those invalidates the mode. Revalidate after
GPU, driver or cuDNN changes as well; the marker does not fingerprint hardware.
Removing only this marker disables performance without removing any graph.

To validate on another machine, use fresh processes with `experiment.py
--production-profile spatial-fp32 --mode balanced` and `--mode performance
--candidate-mode`, at least five rounds and separate output directories. Repeat
in reverse order, then compare each pair with `compare_experiments.py`.
`--candidate-mode` bypasses mode acceptance only for this explicit test process;
it never saves or enables the mode. Verify every command's exit status.

```powershell
& $onnxPython -B "$scripts/smoke_http.py" --engine-root $engine --output "$evidence/modes-http" --profile auto --mode performance --candidate-mode
& $onnxPython -B "$scripts/accept_performance.py" --engine-root $engine --comparison "$evidence/modes-after/comparison.json" --confirmation "$evidence/modes-after-reverse/comparison.json" --http-smoke "$evidence/modes-http/http-smoke.json"
& $onnxPython -B "$scripts/test_runtime_mode.py"
```

Acceptance requires at least 5% lower warm medians for all three text lengths in
both process pairs, fifteen matching deterministic waveforms per pair, finite
resident/commit measurements and real CUDA HTTP acceptance. Higher memory is
recorded, not rejected as it is for a balanced graph optimization. Acceptance
makes performance available; it does not change the saved mode.

On the measured RTX 4070 Laptop, thirteen rounds per process in both orders gave
20–28% lower short, 34–37% lower middle and 28–30% lower long warm medians than
balanced. Peak resident system RAM increased by 99–111 MiB; peak private commit
increased by 83–86 MiB. These counters are not dedicated VRAM measurements.
All 78 deterministic comparisons matched frames/sample rates with SNR >=95.45 dB.
Cold model loading was 0.24–1.13 seconds slower, before acceptance hash checks.
These measurements cover 17/51/92-character Japanese samples, not every request
length or concurrent GPU workload. Larger workspaces have no fixed mode-wide
memory cap; retain balanced when memory availability matters. Numerical parity
does not replace listening acceptance.
