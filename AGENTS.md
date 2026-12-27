# Repository Agent Rules

These rules apply to the whole `E:\Elaina` workspace.

## Docs-First Change Protocol

Before editing any governed file, a coding agent must:

1. Read `elaina-rs/Docs/README.md`.
2. Read `elaina-rs/Docs/ENGINEERING_GUIDE.md`.
3. Use the guide's "When To Read More" table to choose at most one relevant
   `elaina-rs/Docs/reference/` or `elaina-rs/Docs/programs/` document.
4. Create or update the relevant planning record before changing code,
   scripts, hooks, configuration, or product documentation.
5. After verification, update the same planning record with results, problems,
   remaining risks, Startup sync status when applicable, and the commit name.

No plan, no code change.

## Build & Release Discipline

- **Debug-first during all development and iteration**: For all feature
  development, bug fixes, refactors, and iterative testing, always build and
  verify with Debug builds (`cargo build -p elaina-tauri`, and deploy to
  `Startup/elaina-tauri-debug.exe` when desktop smoke/testing is needed).
- **Release only on formal release**: Do NOT build `--release` or overwrite
  `Startup/elaina-tauri.exe` during routine R&D iteration; run Release builds
  and `Startup/elaina-tauri.exe` deployment ONLY when the user explicitly asks
  for a formal release.

## Local Enforcement

This repository has a versioned pre-commit hook under `.githooks/`. It checks
staged changes and rejects governed commits unless a planning record is staged
with the same commit.

Enable it in a local checkout with:

```sh
git config core.hooksPath .githooks
```

The hook is commit-time enforcement. It complements, but does not replace, the
pre-edit docs reading requirement above.

## Structural Code Search

When CodeGraph is available, use it for structural questions such as symbol
definitions, callers, callees, impact analysis, or architecture tracing. Use
literal text search only for concrete strings, comments, logs, or when the exact
file is already known.

## Cloud-Only Model Conversion & Artifact Delivery

All model training, distillation, ONNX export, graph simplification (`onnxsim`),
FP16/INT8 quantization, and model format conversion MUST be executed on Colab
cloud servers — NEVER on the local machine.

- **No local conversion environments**: Do not pull temporary `torch`,
  `onnxsim`, or heavy ML conversion dependencies via `uv` / `pip` locally to
  export or convert models.
- **Ready-to-run artifacts only**: Only finalized, validated inference
  artifacts (e.g., ready-to-load `.onnx` + `.onnx.data` + `.onnx.json`,
  `model_distill_fp16.onnx`, `style_vectors.npy`, `config.json`) may be
  downloaded to the local workspace.
- **Finish export before stopping Colab**: Whenever a model finishes training
  or distillation on Colab, complete all ONNX export, simplification, FP16
  conversion, ORT parity verification, and Hugging Face upload in the same
  cloud session before terminating the VM.
