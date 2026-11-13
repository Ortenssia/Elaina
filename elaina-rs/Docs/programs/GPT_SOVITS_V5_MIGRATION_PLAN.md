# GPT-SoVITS V5 Series Migration Plan

Status: complete (2026-11-14).

## Scope

Move every GPT-SoVITS integration surface in this repository to the upstream
V5 series. The active local providers become `gpt-sovits-v5dev` and
`gpt-sovits-v5turbo`; `gpt-sovits-v2proplus` and `gpt-sovits-v4` launcher IDs,
configuration presets, model-catalog entries, UI labels, preflight paths,
service manifests, and maintenance checks are retired. Style-Bert-VITS2 stays
available as the non-GPT-SoVITS fallback. Historical archive documents are not
rewritten.

The migration covers:

- Rust provider identity, provider catalog, local service manifests, startup
  command construction, orphan-process recognition, model scanning, preflight,
  activation, speech routing, and their unit tests.
- Web provider constants, normalization helpers, settings behavior, UI labels,
  and the executable frontend checks that encode retired provider IDs.
- Shell and PowerShell launch entrypoints, launch-entrypoint tests, and the
  V5 base-model downloader/maintenance script.
- Active model documentation and versioned default settings.

Engine code and weights under `Voice/Engines/GPT-SoVITS` are external assets and
are not tracked by Git. The runtime configuration files
`GPT_SoVITS/configs/tts_infer_v5dev.yaml` and
`GPT_SoVITS/configs/tts_infer_v5turbo.yaml`, the `gpt-runtime` marker, and the
V5 pretrained models must be provisioned in the external engine installation.
This repository owns their required paths and launch contracts.

## Compatibility

- Canonical V5 IDs are `gpt-sovits-v5dev` and `gpt-sovits-v5turbo`.
  Human-readable labels are `GPT-SoVITS-V5Dev` and `GPT-SoVITS-V5Turbo`.
- `gpt-sovits-v5dev` uses port 9880 and `tts_infer_v5dev.yaml`; `v5turbo` uses
  port 9881 and `tts_infer_v5turbo.yaml`. Both use the project-owned adapter
  when validated, with upstream `api_v2.py` as the portable fallback.
- V5-ready fine-tuned pairs live in `GPT_weights_v5dev` /
  `SoVITS_weights_v5dev` and `GPT_weights_v5turbo` /
  `SoVITS_weights_v5turbo`. The V5 vocoder and base models live in
  `GPT_SoVITS/pretrained_models/gsv-v5-pretrained`.
- Retired IDs produce an actionable unsupported-provider error. Existing
  `Config/setting.yaml` is local user configuration and is not rewritten.
  Versioned defaults point at `GPT-SoVITS-V5Dev`; users selecting V5 must
  provide an explicit GPT/SoVITS pair.
- The protocol envelope remains unchanged; provider IDs and local model
  catalog entries are payload values, not envelope fields.

## Verification

1. `python elaina-rs/scripts/test_launch_entrypoints.py` for both V5 launch
   IDs and interpreter/config/port behavior.
2. `python -m py_compile Tool/maintenance/check_gpt_sovits_models.py` and
   `python Tool/maintenance/check_gpt_sovits_models.py --check-only` to verify
   the V5 base-model inventory.
3. `cargo test -p elaina-core` (or the narrowest equivalent) for provider
   identity, service manifests, preflight, activation, speech routing, and
   runtime-mode tests.
4. `npm --prefix elaina-rs/Web run build` for TypeScript and the bundled
   frontend checks, including provider/model-catalog and TTS selection gates.
5. `npm --prefix elaina-rs/Web run check:docs` for active documentation links.
6. Rebuild and deploy the Windows debug client with
   `pwsh -File elaina-rs/scripts/deploy-debug.ps1`, then run the strongest
   available background-silent executable smoke. Record Startup sync status.

Real V5 audio synthesis requires the external engine, V5 weights, CUDA
environment, and reference audio. If those assets are absent, static and
executable contract checks are evidence for routing and startup only; audible
quality remains unverified and is recorded as a remaining risk.

## Rollback And Risks

- Rollback is a revert of this repository change plus restoring the previous
  external engine configuration. No tracked asset is deleted by this plan.
- Upstream V5 `v5turbo` has an open long-running CUDA stability issue; the
  default remains `v5dev` until a local sustained-request smoke passes.
- The project-owned CUDA graph adapter was validated against the older V2Pro
  runtime. Its performance mode is therefore disabled for V5 services until
  local validation produces a matching marker; upstream `api_v2.py` remains
  the fallback.
- Old V2ProPlus fine-tuned weights cannot be loaded by V5. Local activation
  requires V5-compatible GPT/SoVITS pairs in the matching V5 folders.

## Results And Commit

- Active code now registers only `gpt-sovits-v5dev` and `gpt-sovits-v5turbo`
  as GPT-SoVITS providers; retired IDs are absent from active code, launchers,
  frontend checks and versioned defaults. Historical archive plans are retained
  as evidence and active backup docs explicitly label v2ProPlus as a snapshot.
- `python elaina-rs/scripts/test_launch_entrypoints.py`: pass (10 tests,
  9 Windows PowerShell-only skips); `python -m py_compile
  Tool/maintenance/check_gpt_sovits_models.py ...`: pass.
- `cargo test -p elaina-core --lib local_tts`: pass (25 passed, 2 ignored).
  A full `cargo test -p elaina-core --lib` run compiled successfully but had
  82 environment-dependent failures: PostgreSQL tests require
  `ELAINA_DATABASE_URL`, worker harness tests require their native fixture, and
  unrelated concurrency/bootstrap tests failed in this environment. The one
  TTS alias test failure was updated to V5 IDs and covered by the focused pass.
- `npm --prefix elaina-rs/Web run build`: pass, including TypeScript, all
  bundled protocol/speech/settings/model-catalog checks and Vite production
  bundle. `npm --prefix elaina-rs/Web run check:docs`: pass (167 links).
- `python Tool/maintenance/check_gpt_sovits_models.py`: expected failure with
  an actionable inventory of missing V5 base assets. The external engine under
  `Voice/Engines/GPT-SoVITS` still lacks `s1v3.ckpt`, BERT/HubERT configs,
  V5 vocoder and V5 dev/turbo base checkpoints; no V5 audio synthesis was
  attempted.
- `pwsh -File elaina-rs/scripts/deploy-debug.ps1`: pass. Debug executable built,
  SHA-256 verified and Startup sync completed; no running copy was stopped.
  Startup sync status: complete.
- Remaining risks: provision the V5 upstream engine/configs/base weights and
  V5-compatible Elaina fine-tuned pairs, then run a local sustained synthesis
  acceptance (especially `v5turbo`) before making it the default. The old CUDA
  graph adapter remains disabled for V5 via the original upstream launch path
  until a V5-specific validation marker exists.
- Commit: `feat(voice): migrate GPT-SoVITS routing to V5 series`.
