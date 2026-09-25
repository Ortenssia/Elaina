# V3-RP Final Voice Deployment

## Scope

The user requests updating the existing Style-Bert v2 installation to use the
completed v3-RP epoch-200 / step-21,400 model with ONNX acceleration. After the
new route is verified, remove the local selectable epoch-103 / step-11,000,
legacy epoch-343 / step-116,000, legacy epoch-350 / step-118,424, and previous
epoch-100 / step-12,058 bundles and their current comparison entries. Retain
legacy epoch-100 / step-41,000 as the baseline. Historical training evidence is
not an active model catalog and must not be recursively deleted.

## Affected Surfaces

- The project-owned ONNX adapter, model factory/export integration and its
  selected-model startup behavior.
- A namespaced deployment of the independent RP engine inside the existing
  installation, preserving legacy model/frontend compatibility.
- A Python 3.12 ONNX environment, the verified inference bundle, graph exports,
  Japanese frontend/dictionary dependencies and acceptance records.
- Local selected-voice settings, the existing listening comparison, and a model-aware
  official WebUI launcher preserving each version's frontend.
- This record and the independent fork's scoped implementation record.

## Implementation

1. Snapshot the touched installation/configuration and record source hashes.
   Preserve unrelated work in both existing Git repositories.
2. Make the RP inference package usable without importing Torch on its ONNX
   path. Install it under a separate package namespace so legacy ONNX graphs
   retain their original phone IDs and frontend behavior.
3. Export the final model with the trained 53-symbol, three-tone/blank-tone-2
   mapping. Share the existing verified Japanese BERT graph where feature
   parity is demonstrated. Reuse the established FP32 graph optimization
   recipes; publish only profiles that pass waveform and latency checks.
4. Select a compatible model factory by explicit bundle configuration, keep
   one acoustic model resident, and prewarm the configured default model.
   Preserve current HTTP endpoints, catalog identity and GPU-only behavior.
5. Verify real CUDA synthesis, legacy compatibility and production request
   identity. Only then switch local defaults and remove the four requested
   selectable bundles/current comparison entries.

## Compatibility And Verification

Reusable code takes explicit roots or derives installed paths; no fixed drive
or username is embedded in production code. Windows and Linux environment
selection is explicit. Windows execution is required for the deployed app;
WSL may prepare graphs using the already-verified training runtime.

Run focused adapter tests and actual short/medium/long Japanese synthesis on
RTX 4070 Laptop. Compare deterministic Torch/ONNX audio and baseline/optimized
ONNX graphs; record latency, waveform differences, GPU providers and memory.
Retain natural stochastic smoke outputs as well. Check the real HTTP model
catalog, selected speaker, invalid requests, model switching and absence of
Torch imports in the ONNX service. Verify the final local model hashes and
that retained comparison audio/metrics are unchanged after removing entries.

## Real Run, Startup Sync And Rollback

Use background-silent executable checks; stop only task-owned test services.
Restore the official listening UI after GPU work. If Rust/app build inputs
change, build Debug and synchronize the verified executable to repository
Startup; Python-only adapter updates execute directly from project paths.
Keep a restorable installation snapshot before activation. Do not overwrite
the validated legacy graphs, reuse their acceptance markers for a different
model, or delete requested old bundles before final-model acceptance.

## Remaining Risks

The RP blank embedding and Japanese frontend must match training. A renamed
checkpoint or an old-vocabulary ONNX export is invalid. Old and new synthesis
frontends have intentional differences. ONNX random noise does not share
Torch's random stream; waveform parity uses explicit deterministic controls.
Acceleration is measured, not inferred from file format. Quality acceptance
remains the user's listening judgment.

## Results

Completed. The final epoch-200 / step-21,400 bundle is the project default,
using its independently accepted FP32 ONNX spatial profile in balanced mode.
The four requested older selectable versions and their current comparison
entries have been removed after acceptance.

The installed namespace and Python 3.12 CUDA runtime can synthesize. Windows
Debug build, the runtime-selection Rust test, and eleven Python adapter/rewrite
tests pass. An obsolete Languages.EN reference in the upstream v3 ONNX tokenizer
was removed. RP uses the exact training dictionary in an explicit instance while
legacy models keep their existing dictionary.

Rejected experiment: onnxsim 0.7.3 reported simplification success but changed
DP duration predictions (a short sentence grew from 221 to 223 acoustic frames).
CPU Torch and the unsimplified ONNX trace agree; the simplified graph does not.
Do not deploy simplified artifacts or reuse their measurements. Keep the raw
trace, and measure ORT session optimization separately with full parity checks.
The initially tested pointwise/spatial session configurations also regressed
latency for this model and were rejected. The separately verified recipe below
has its own per-model acceptance marker.

Evidence root: Voice/Artifacts/sbv2-rp/2026-09-25-v3-deployment. Rejected graph
measurements are retained under rejected-simplified, outside the active catalog.


### Verified deployment recipe

The accepted candidate starts from the unsimplified trace, replaces 154 pointwise
convolutions and 62 non-decoder spatial convolutions with equivalent FP32
matrix operations. RP acoustic sessions use BASIC optimization, two CPU threads,
no worker spinning, HEURISTIC CUDA convolution and transient max workspace.
Legacy session options are preserved. Both independent process pairs passed
waveform/speed/memory gates; the existing spatial acceptance gate is unchanged.

Independent warm medians: 0.704/0.859/1.109 s baseline versus
0.377/0.456/0.588 s candidate (short/medium/long). Candidate peak working set
1346.99 MiB versus 1322.58 MiB; private commit 4439.97 versus 4424.15 MiB.
The initial pair measured 0.849/1.027/1.547 versus 0.379/0.454/0.583 s.
These measurements compare ONNX configurations on this laptop, not training
quality or a general cross-machine speed guarantee.

Real Windows HTTP checks passed new-model synthesis, legacy-100 synthesis,
switching back, configured default requests, invalid-request rejection and
Torch-free operation. Fork compatibility changes committed as 114d7a2.

### Application, listening UI and retirement

The built Windows `tts_provider_smoke.exe` was run with provider
`Style-Bert-VITS2-JPEXTRA`, language `ja`, the final model identity and Neutral.
It produced `project-voice.wav` (685,048 bytes), with the expected model and
`fallback_used=false` in `provider-smoke.json`. The initial invocation used the
frontend label `JP` instead of the application language `ja`; its failure was
retained separately. Bootstrap logged an existing prewarm catalog-registration
race warning; explicit provider activation and the synthesis request succeeded.
The task-owned test service was then stopped so the next app launch reads the
updated model catalog.

Hash-checked retirement removed steps 11,000, 116,000, 118,424 and 12,058,
including the obsolete 350-epoch ONNX export. `retirement.json` records exact
paths and hashes. Legacy epoch-100 / step-41,000 remains available. The current
comparison now contains two models, 96 generated audio files and 102 evaluated
files including references. Retained audio hashes and metrics are unchanged.
Historical report metadata is saved separately; historical training archives
were not recursively modified.

The comparison HTTP server remains available on port 7861. A background Edge
check rendered two model cards and fetched all three selected WAVs (including
the reference) successfully. The official WebUI on port 7860 lists only the two
retained families. Its real Gradio API selected the final model and synthesized
a Japanese question successfully; `webui-verification.json` and
`webui-final-model.wav` preserve the result. This proves the UI's executable
loading/synthesis path, not subjective listening quality or visual ergonomics.

### Build, Startup sync and commits

The Windows Debug build, focused Rust route test, and eleven Python adapter and
rewrite tests passed. The verified Debug executable was synchronized to the
repository `Startup/elaina-tauri-debug.exe`. Source and destination SHA-256:
`1cbb19ddf59574ec8350844ffc19aa5c645c4c3a60a9ff199719ff222ca02095`.
`startup-sync.json` records the copy; the Release executable was not replaced.

Independent RP fork commit: `114d7a2` (`fix: keep RP ONNX inference torch-free and
Japanese-only`). Engine installation commit: `9737a66` (`feat: install isolated
RP inference package and provenance`). Project integration commit name:
`feat: deploy final RP voice through validated ONNX runtime`.

Cold service loading still takes roughly 24 seconds on this machine. Warm
latency improvements are relative to the baseline ONNX configuration, not a
claim of faster training or increased perceptual quality. The ONNX HTTP path
retains its existing reference-audio limitation; reference-audio experiments
remain available through the official Torch WebUI. No new training was run for
this deployment, and the final checkpoint bytes are unchanged.
