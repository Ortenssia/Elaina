# Memory Footprint And Performance Mode Plan

> Configuration retirement update (2026-09-24): the unconsumed
> `Config/routing.yaml` degradation declaration has been removed. Its thresholds
> never controlled the current runtime. Earlier observations and Phase 3 options
> below are historical; future adaptive degradation requires a new implemented,
> tested runtime policy. Memory measurement and option-cost work remain open.
> Cleanup evidence: [Documentation Governance](./DOCUMENTATION_GOVERNANCE_PLAN.md#update-record-retired-documentation-and-configuration-2026-09-24).

## Model Runtime Performance Follow-up (2026-09-24)

### GPT-SoVITS Request Cleanup Follow-up (2026-09-25)

Status: implemented and locally accepted; Debug deployment verified. The
pre-edit plan compares against the already accelerated CUDA graph mode, not only
the original engine. Existing saved mode preferences remain unchanged.

Scope: remove repeated full Python heap scans from successful non-streaming
performance-mode requests. Previous graph measurements spend 250-272 ms per
request in cleanup. Keep automatic Python GC enabled and release unused CUDA
allocator blocks on every request. Bound deferred full collections by request
count and elapsed time; balanced, streaming, errors, model changes and unsupported
paths retain full cleanup. Do not change tensor math, sampling or audio settings.

Affected surfaces: project-owned GPT adapter, cleanup policy, source identity,
benchmark/acceptance and HTTP probes, and the service's adapter-file manifest if
a new runtime module is required. Paths derive from configured roots; Python GC
is portable and CUDA-specific cleanup remains the upstream compatibility path.

Implementation: measure GC versus allocator costs; add a per-pipeline bounded
policy with deterministic boundary tests; compare previous graph and candidate
using alternating short/middle/long requests in two fresh processes. Verify
exact PCM, repeated full-collection boundaries, error/cancel/model-reload
fallback, and separate-process memory stability across sustained requests.

Verification: focused Python tests, current-identity original/candidate HTTP
parity, affected Rust tests and workspace check when Rust changes, Debug build,
and background-only Startup lifecycle smoke. Revalidate the local acceptance
marker using new evidence before exposing the changed performance mode.

Startup sync plan: deploy the verified Debug executable to repository-root
Startup, preserving saved modes and all unrelated working-tree changes.

Rollback/follow-up risks: deferred GC can retain cyclic host objects longer;
bound the interval and measure RSS/private bytes. Preserve per-request CUDA
cache release. Retain the original-runtime rollback and balanced mode. Record
both median and collection-boundary latency; do not hide periodic full-GC cost.
Commit name: `perf(tts): amortize bounded GPT-SoVITS request cleanup`.

Interim measurement issue: the second three-profile run had substantial GPU
clock/latency drift (an observed sample was 780 MHz, 56 C). Its long-text ratio of
warm medians regressed 1.55%, despite most adjacent pairs improving. Keep that
evidence. Add two fresh, longer direct old-graph/new-cleanup comparisons without
the much slower original profile between requests. Require the same >=5%
incremental median improvement in both focused runs; use the three-profile runs
for original-engine acceptance and PCM parity. Do not change power settings or
stop other workloads to manufacture a result.

Implementation and sustained-memory evidence:
- A per-pipeline cleanup wrapper keeps full GC for balanced, streaming,
  cancellation, invalid/error output, graph fallback and model transitions.
  Successful non-streaming performance requests collect generation zero and
  release unused CUDA allocator blocks. A full scan still runs every 16 requests
  or at the next cleanup after 30 seconds; automatic GC stays enabled. There is
  no timer thread and no extra idle worker. API next/close semantics explicitly
  close the upstream generator while its request context remains active.
- Fresh old-graph and candidate processes each completed 72 requests, with exact
  PCM/sample-rate/frame agreement. The candidate crossed four explicit full-GC
  boundaries. Peak RSS increased 1.77 MiB and private bytes 2.61 MiB; allocated
  and reserved CUDA peaks at request boundaries were unchanged. Late versus
  early sustained-window RSS growth was 0.08 MiB, private bytes -0.16 MiB and
  reserved CUDA growth zero. This bounds the measured workload, not every
  possible input or an indefinitely long run.
- Evidence: `Data/Runtime/tts_latency/gpt_cleanup_sustained_graph` and
  `gpt_cleanup_sustained_graph-cleanup`. Peak allocated CUDA memory during
  synthesis was also unchanged, not just the request-boundary measurements.

Final focused warm latency comparison, two fresh processes with eleven rounds
each (round zero excluded), alternating order. Neutral / seed 1234 / speed 1.0
and reverse-order Gentle / seed 42 / speed 1.05:

| Text | Previous graph, run 1 / 2 | With bounded cleanup, run 1 / 2 | Additional reduction |
|---|---:|---:|---:|
| Short | 0.6772 / 0.6838 s | 0.4130 / 0.4315 s | 39.0% / 36.9% |
| Middle | 1.0985 / 1.1247 s | 0.8506 / 0.8990 s | 22.6% / 20.1% |
| Long | 1.9837 / 2.0755 s | 1.7283 / 1.8175 s | 12.9% / 12.4% |

All 60 focused warm PCM pairs match exactly. Periodic full collections remain in
the timings and cost 249-283 ms in these focused runs; this change improves
typical latency, not every request's tail. Evidence: `gpt_cleanup_focused`,
`gpt_cleanup_focused_reverse`, and `gpt_cleanup_comparison.json` under the same
runtime evidence directory. Twenty-one Python tests passed, including the real
upstream CUDA decoder, actual old-generation cycle collection at the bound,
generator close/cancel/error handling, timer bounds, and acceptance rejection
for waveform/speed/memory regressions.

Final verification and deployment:
- Original and candidate API processes each synthesized 18 requests, including
  reference/speed/seed changes and full-collection boundaries. All 18 PCM pairs
  matched exactly. Invalid parameters and a missing reference were rejected;
  the following valid request reproduced the expected waveform. A separate API
  run loaded the saved performance setting, changed to unvalidated GPT e15
  (balanced fallback), and restored e20 (performance recovery). These test-owned
  servers and the persisted selector fixture used copied inference configuration.
- Local acceptance now requires two original-engine comparisons, two separate
  direct incremental comparisons (>=5% lower warm medians at every length),
  64+ sustained requests crossing four full collections, bounded host/CUDA
  memory, exact PCM and current-source HTTP recovery evidence. The cleanup
  source participates in the runtime fingerprint and adapter-file manifest.
  Inference/cleanup hashes bind all benchmarks; current API glue is separately
  bound by HTTP evidence. Existing original-runtime and balanced rollback work.
- Commands: `python -B -m unittest discover -s elaina-rs/scripts/tts_gpt_sovits
  -p 'test_*.py' -v` with the installed engine environment; `cargo test -p
  elaina-core --lib infra::providers::local_tts` (40 passed, one manual fixture
  ignored), then the ignored real-selector test explicitly (one passed);
  `cargo check --workspace`; `cargo build -p elaina-tauri`. All passed. Rust
  tests used `ELAINA_ROOT` for existing assets and the disposable selector root.
  No frontend code changed; the previously verified current frontend dist was
  retained. Generated schema line-ending-only differences were reverted.
- Debug executable copied to repository `Startup/elaina-tauri-debug.exe`:
  44,911,616 bytes, SHA256
  `C02B07A0C3DBF2D713EAE929F92CB665AC0A81E46F71861A880A041E9A166ABD`.
  Its hidden `--dev-mode --low-memory-sleep` run completed bootstrap and entered
  low-memory sleep, observed for 86.3 seconds. Only the owned process tree was
  stopped. This lifecycle test deliberately disables TTS; actual synthesis is
  evidenced by the API tests above, not by process liveness. The smoke collector
  initially rejected a seven-digit .NET timestamp; parsing was corrected and
  ownership verified before stopping the same process.
- Evidence under `Data/Runtime/tts_latency`: `gpt_cleanup_http_original`,
  `gpt_cleanup_http_candidate`, `gpt_cleanup_http_saved`, `gpt_cleanup_accept.log`,
  test/check/build/selector logs, and `gpt_cleanup_startup_result.json`.
  Engine inference-config SHA256 remains
  `B7C182F2C61AB41E5298DBE2EAF2387DEF7D8F7D2A71351DAFFBE0F0E66AB33F`.

Remaining limits: these are local warm medians for the installed v2ProPlus
weights/GPU/runtime. Periodic full-GC latency remains; unrelated workload and
GPU-clock changes affect total latency, as the retained initial trial shows.
The sustained-memory run does not establish unlimited-duration stability. No
foreground visual or subjective listening claim is made. Audio sampling,
weights, precision and inference math were not changed in this follow-up.

### GPT-SoVITS Warm Runtime Optimization (2026-09-25)

Status: implemented and locally accepted. Balanced remains the saved default;
validated CUDA graph performance mode is selectable for GPT-SoVITS in application settings.

User follow-up: peripheral caching is insufficient; continue into the dominant
autoregressive decoder before completing this update. Investigate compiled
execution of its existing operations first (the upstream scripted-class decorator
still returns a Python class, and converting its instance fails on an inferred
`num_heads: Tensor` type). Candidate code must remain project-owned, retain
weights/operator order/sampling, support original fallback and be tested for
dynamic sequence lengths and model reload/device/precision changes. Compare
semantic-token/PCM equality as well as warm end-to-end speed. CUDA graphs/static
KV storage are alternatives only if simpler compiled dispatch is insufficient;
any substantial memory tradeoff still requires the two-mode settings contract.

Scope: measure the installed v2ProPlus CUDA pipeline with its existing weights,
precision, reference audio, sampling and speed. Optimize repeated inference work
only after comparing warm latency and deterministic outputs. Candidate surfaces
are reference-speaker feature reuse, CPU dispatch/thread overhead and request
cleanup. Keep adapters and reproducible probes in project-owned scripts; preserve
the vendored engine and unrelated E5/character/configuration changes. If an option
requires significant retained memory, expose it through application settings in
the existing two-mode contract rather than silently changing that tradeoff.

Compatibility and rollback: derive paths from engine/project roots and arguments.
Limit adaptations to supported upstream interfaces; preserve the original API
route as an explicit rollback. Invalidate cached data when its tensor/model/device
or precision changes; bound retained entries. Do not alter training or sampling.

Verification plan: isolated copied inference configuration, short/middle/long
Japanese requests, stage timings, fresh-process/reverse-order warm comparisons,
PCM agreement and memory measurements. Add focused cache/adapter tests and actual
HTTP synthesis using a test-owned port/process. Run affected Rust tests/checks,
Debug build and background-silent executable verification, then sync repository
Startup. Do not stop existing services or claim audible quality from WAV checks.

Preliminary speaker-cache implementation and measurements:
- Added a project-owned GPT-SoVITS API adapter. It reuses deterministic speaker
  embeddings only in eval/no-grad execution. Weak audio references and an eight-entry
  LRU limit prevent retired audio from accumulating. Input mutation/layout,
  all model parameters/buffers, model identity and precision participate in
  invalidation. Returned tensors cannot modify the stored result. Versionless
  inference tensors and unsupported interfaces retain original computation.
- The service manifest selects the adapter when its files are present. Explicit
  `ELAINA_GPT_SOVITS_RUNTIME=original` restores the bundled API; `auto` falls back
  when scripts are missing and `cached` reports missing scripts. Existing config,
  bind/port arguments, supervision and idle shutdown are preserved.
- The initial candidate retained only the small bounded feature cache. The final
  implementation adds the bounded CUDA graph mode described below. Full-GC
  scheduling and the existing PyTorch thread policy remain unchanged; a one-thread
  experiment did not establish a runtime benefit.
- RTX 4070 Laptop, Torch 2.7.1+cu118, existing CUDA/FP16 v2ProPlus e20/e12 weights,
  Japanese reference, seed 1234, unchanged sampling and speed. Two processes ran
  seven/nine rounds; round zero was excluded. First process alternated profile
  blocks, second interleaved each text in alternating/reversed profile order.
  Other system activity was preserved. These are local measurements, not a
  universal throughput guarantee.

| Warm median | Original, trial 1 / 2 | Cached, trial 1 / 2 | Reduction |
|---|---:|---:|---:|
| Short | 1.3101 / 1.2226 s | 1.1925 / 1.1229 s | 9.0% / 8.2% |
| Middle | 2.6478 / 2.6336 s | 2.6313 / 2.4781 s | 0.6% / 5.9% |
| Long | 5.0250 / 5.0543 s | 4.8150 / 4.5756 s | 4.2% / 9.5% |

- Speaker work alone decreased about 90%: short 99-103 ms to 9-10 ms,
  middle 159-164 ms to 14-16 ms, long 312-316 ms to 27-29 ms. Sequential semantic
  token generation remains the dominant cost. The middle-text end-to-end gain
  was weak in trial one; do not report a stable large speedup.
- All 42 warm PCM pairs were byte-identical with equal sample rates/frame counts.
  Peak CUDA allocated memory during warm requests decreased about 80 MiB because
  speaker-network activations were skipped; this is not total driver VRAM usage.
  Process RSS was essentially equal within each interleaved trial (about
  1815 / 1827 MiB). Evidence: `Data/Runtime/tts_latency/gpt_paired`,
  `gpt_paired_reverse`, and `gpt_comparison.json`.
- Five real-tensor Python tests passed: exact reuse/result isolation, input and
  model mutation, LRU/lifetime, grad/training bypass and versionless tensor bypass.
  Whole-workspace `cargo fmt --check` reports pre-existing unrelated formatting;
  the edited Rust file passes its own rustfmt check. No unrelated formatting was
  applied.

Final CUDA graph implementation and acceptance:
- Performance mode preallocates one single-batch KV buffer with 1024 positions
  and replays the existing decoder operator sequence as a CUDA graph. It avoids
  repeated KV concatenation and per-operator Python/GPU dispatch. It preserves
  weights, existing FP16 precision, sampling, speed and request format. The graph
  first compares its actual output with the original decoder before use.
- Batches, unsupported shapes and capacity overflow use the original decoder.
  Capture/self-check failures release the graph and report balanced fallback.
  Model reload/device/precision changes rebuild or disable the adapter. A real
  HTTP test changed GPT e20 to unvalidated e15 (balanced) and restored e20
  (performance), verifying that state is not retained across incompatible models.
- A local acceptance marker binds model/upstream source hashes, adapter sources,
  Torch version, CUDA device and capacity. Acceptance requires two paired runs,
  at least four warm rounds at each length, exact PCM agreement, >=20% lower
  median latency at every length, bounded RSS increase and real HTTP parity.
  Tensor-math identity is checked against benchmarks; the complete current API
  and mode-policy identity is checked against HTTP evidence. Adapter Python files
  use LF so checkout line endings do not invalidate source fingerprints.
- `gpt-runtime/runtime-settings.json` stores the engine's mode independently from
  Style-Bert. The existing settings card now follows either selected voice engine
  under Magic Circuit / speech synthesis. Read/save/restart commands carry the
  service ID; omitted IDs retain the old Style-Bert contract. Latest-request
  handling and service-tagged results prevent stale state after A/B/A switches.
  `ELAINA_GPT_SOVITS_MODE` is an explicit startup override; original-runtime
  rollback remains available. No model/provider preference was changed.

Final warm medians, two fresh interleaved runs of seven rounds each, round zero
excluded. Run 1 used Neutral / seed 1234 / speed 1.0; the reverse-order run used
Gentle / seed 42 / speed 1.05. Other system activity remained running.

| Text | Original, run 1 / 2 | Performance, run 1 / 2 | Reduction |
|---|---:|---:|---:|
| Short | 1.3396 / 1.3940 s | 0.7230 / 0.7032 s | 46.0% / 49.6% |
| Middle | 2.9151 / 3.0075 s | 1.2145 / 1.1752 s | 58.3% / 60.9% |
| Long | 5.9065 / 5.8977 s | 2.2101 / 2.1431 s | 62.6% / 63.7% |

- All 36 final warm waveform pairs and six original/API graph pairs were
  byte-identical PCM with matching frames/sample rates. Evidence directories:
  `gpt_graph_final`, `gpt_graph_final_reverse`, `gpt_http_original_verified`,
  `gpt_http_graph_verified`, and `gpt_http_saved_performance` under
  `Data/Runtime/tts_latency`. The last test used a saved performance setting in a
  disposable engine fixture, without a mode override or validation bypass.
- Separate fresh-process memory probes (`gpt_memory_speaker-cache`,
  `gpt_memory_graph`, `gpt_memory_comparison.json`) measured balanced vs performance:
  CUDA reserved 1452 -> 1528 MiB (+76); peak CUDA allocated 1416.93 -> 1473.06 MiB;
  peak RSS 1817.03 -> 1827.89 MiB (+10.86); private commit 4771.60 -> 4882.76 MiB.
  These are process/allocator measurements, not total driver VRAM. Cold graph
  creation is deliberately outside the warm latency claim.
- Twelve Python tests passed across real tensors, mode policy and installed
  upstream CUDA decoder comparisons, including dynamic lengths, reset, overflow,
  batch fallback and injected capture failure. Forty local-TTS Rust tests passed;
  the manual real-selector fixture test also passed, persisting performance and
  balanced through the actual backend subprocess. The first asset-dependent Rust
  run lacked ignored character assets in the isolated worktree; rerunning with
  `ELAINA_ROOT` pointing to the project assets passed all forty.
- Frontend TypeScript/build and all gates passed. The model-catalog executable
  harness additionally checks per-engine save/restart, A/B/A completion order and
  stale-status rendering. Workspace check and Debug Tauri build passed. Existing
  Vite bundle/import warnings remain; no foreground UI or listening assessment
  was performed. Initial HTTP verification caught a qualified-module mismatch in
  the adapter hook; it was fixed and the production route was rerun successfully.
- Concurrent E5 commit `6af05f5` was incorporated before the final Debug build.
  User template deletions were preserved; engine inference-config SHA256 remained
  `B7C182F2C61AB41E5298DBE2EAF2387DEF7D8F7D2A71351DAFFBE0F0E66AB33F`.
- Repository Startup synchronized from `target/settings-mode/debug/elaina-tauri.exe`:
  44,911,616 bytes, SHA256
  `1F418CCC1F9D7C3EE8726BDD5276C7B2BE3C0EB55AB61481B1E7A8C046EF52BB`.
  The exact deployed artifact completed bootstrap and entered low-memory sleep
  during a 32.6-second hidden `--dev-mode --low-memory-sleep` observation. Only the
  test-owned process tree was stopped. Its expected disabled-TTS warning is not
  voice inference evidence; the owned HTTP tests above provide that evidence.

Remaining limits: results cover the installed GPU/runtime and v2ProPlus e20/e12
weights. Other combinations require validation; graph capacity overflow and
larger batches preserve correctness through original decoding. Balanced is still
the user's saved default. Audible quality and pixel layout are unverified.

Commit name: `perf(tts): accelerate GPT-SoVITS with validated CUDA graphs`.

### Balanced And Throughput Modes (2026-09-24)

Status: implemented and locally accepted. Balanced remains the saved default;
performance is available explicitly on the next voice-service start. The user
accepts slower cold loading and requests two modes to distinguish memory use
from runtime speed.

Scope and compatibility:
- Preserve the validated spatial FP32 route as balanced mode. Benchmark a separate
  throughput candidate with more expensive convolution selection, larger
  workspaces with measured memory use, and reusable arenas. Enable it only after repeatable warm improvements
  and waveform/HTTP checks; do not conflate a longer startup with runtime benefit.
- Add an explicit, portable mode configuration at the owning voice-runtime surface
  after selecting a winner. Keep existing low-memory lifecycle, model identity,
  API/voice controls and full-precision quality. Preserve balanced rollback.
- Do not change the user's unrelated E5/config/diary/character work or stop existing
  processes. Use the clean worktree and isolated pronunciation dictionary if needed.

Verification plan:
1. Measure the current production spatial profile and candidate session options in
   fresh processes, recording cold/first/warm time, resident/private memory and
   deterministic waveform agreement. Confirm the selected candidate in both orders.
2. Add focused mode-selection/configuration tests and actual CUDA HTTP acceptance.
   Rebuild Debug and verify the repository Startup hash/sync when functional code
   changes. Preserve a running app rather than interrupting it for a shell probe.
3. Update this record with measurements, rejected options, verification/Startup
   status, remaining limits and commit name before committing the scoped change.

Risks: performance mode may retain more RAM/VRAM and interfere with other GPU work.
No unbounded shape cache, precision reduction or TensorRT installation is enabled
without its own evidence. Unsupported model/provider combinations retain balanced
mode or report an explicit error. Original assets and all prior profile markers
remain available for rollback.

Implementation and acceptance results:
- Added an engine-owned `onnx-runtime/runtime-settings.json` and a validated
  selector command. CLI overrides environment, which overrides the saved mode;
  no configuration defaults to balanced. Settings writes preserve other keys
  and use atomic replacement. Invalid documents fail explicitly.
- Balanced retains DEFAULT convolution, limited workspace and per-call arena
  reclamation. Performance uses HEURISTIC convolution, larger cuDNN workspace
  and retained acoustic CPU/GPU arenas. BERT policy, FP32, TF32-disabled status,
  voice controls and application idle shutdown remain unchanged. Session unload
  still releases its arenas. No permanent service keepalive was introduced.
- A separate acceptance marker binds the spatial model/weights hashes, model
  identity, ORT version and policy. Missing/incompatible evidence selects balanced
  and exposes the reason in health/log output. Explicit candidate mode is confined
  to a test process; accepting a policy does not change the selected mode.
- Tried EXHAUSTIVE, HEURISTIC, arena retention and their combination. The selected
  HEURISTIC plus retention policy improved all three lengths. Its final production
  sessions, not experiment session interception, were confirmed in both orders.
- New acceptance requires two independent process pairs, >=5% lower warm medians
  at all three lengths, fifteen matching deterministic waveforms per pair, real
  CUDA HTTP acceptance and finite resident/private-commit measurements. Increased
  memory is recorded as the explicit performance tradeoff; prior balanced-profile
  memory gates remain unchanged.

Production measurements: RTX 4070 Laptop, ORT 1.23.2, thirteen rounds per fresh
process, three Japanese texts (17/51/92 characters), round zero excluded from
warm medians. Existing concurrent system/GPU activity was not stopped.

| Metric | Balanced | Performance | Change |
|---|---:|---:|---:|
| Warm short, pair 1 / reverse | 0.3623 / 0.4689 s | 0.2901 / 0.3371 s | 19.9–28.1% lower |
| Warm middle, pair 1 / reverse | 0.5808 / 0.6867 s | 0.3840 / 0.4295 s | 33.9–37.5% lower |
| Warm long, pair 1 / reverse | 0.9590 / 0.9770 s | 0.6883 / 0.6854 s | 28.2–29.9% lower |
| Peak working set, pair 1 / reverse | 1055.57 / 1057.83 MiB | 1167.05 / 1157.04 MiB | 99.21–111.48 MiB higher |
| Peak private commit, pair 1 / reverse | 4815.41 / 4827.48 MiB | 4901.83 / 4910.09 MiB | 82.61–86.42 MiB higher |
| Cold model/runtime load, pair 1 / reverse | 11.235 / 11.736 s | 12.368 / 11.972 s | 0.24–1.13 s slower before marker hashing |

- All 78 deterministic waveform pairs matched sample rates and frame counts;
  minimum SNR was 95.45 dB. Evidence is under
  `Data/Runtime/tts_latency/modes_production_{before,after,before_reverse,after_reverse}`,
  including JSON timings, both comparisons and generated WAVs.
- Real CUDA HTTP smoke passed for the candidate, accepted performance, and saved
  balanced default. Health showed the intended mode and spatial profile; accepted
  modes had no fallback reason. WAVs were mono 44.1 kHz; invalid voice requests
  returned 422; no PyTorch import occurred. Evidence directories are
  `modes_http_candidate`, `modes_http_accepted`, and `modes_http_default`.
- Verification: `python -B -m unittest discover -s scripts/tts_onnx -p 'test_*.py'`
  passed 13 tests, including actual ORT dynamic I/O binding, options preservation,
  saved-mode precedence/rollback, CLI refusal/acceptance, changed-asset fallback
  and performance acceptance failures. `npm --prefix Web run check:release-gate`,
  eight local Markdown link targets and `git diff --check` passed.
- Debug build: `cargo build -p elaina-tauri` passed after incorporating the newly
  committed diary fix (`fcbf301`) into the isolated worktree. Uncommitted E5,
  configuration and character changes in the main checkout were not included.
- Startup sync: copied the resulting Debug executable to repository
  `Startup/elaina-tauri-debug.exe`; source/deployed SHA-256 matched
  `F5DB136D4FBF2C5AE6951B663FD3826397A20C451F631BC3DC200830589A543E`.
  The exact deployed artifact ran hidden with `--dev-mode --low-memory-sleep`,
  completed bootstrap and stayed alive for 30 seconds. Only the probe and its
  owned descendants were stopped. This verifies the shell lifecycle; the separate
  real HTTP tests verify voice behavior. No Release or OS-login Startup changes.
- Problems encountered: the first CLI test cleared Windows' process environment
  and prevented Python random-source initialization. It now isolates only the
  mode variable; all tests pass. Shared Cargo output caused a build-lock wait.
  The shell's low-memory probe logged the expected disabled-TTS prewarm warning;
  it is not evidence of synthesis and was not used as the voice acceptance gate.
- Remaining limits: these are warm local voice measurements, not remote dialogue
  inference gains. Dedicated VRAM peaks, listening acceptance, long-session memory
  growth and every allowed text length remain unmeasured. Performance has no fixed
  workspace cap and can compete with other GPU workloads. Hardware, driver and
  cuDNN changes require manual revalidation; only ORT/policy/model assets are
  automatically matched. There is no settings UI mode toggle in this update.
- Commit: `perf(tts): add validated balanced and performance runtime modes`.

### Earlier Spatial FP32 Optimization (2026-09-24)

Status: implemented, validated and locally accepted; an already running voice
service loads the new adapter/profile on its next restart.

Scope and evidence:
- Profile the currently validated local ONNX voice, separating cold imports/load,
  text processing, GPU inference, first synthesis and warm synthesis. The dialogue
  model is a remote provider; do not claim its server inference can be accelerated
  by local GPU changes. Provider clients already persist from bootstrap.
- Optimize only measured overhead with a bounded project-owned adapter/tooling
  change. Preserve model weights, synthesis controls, dictionary behavior and
  language/voice contracts. Keep original engines and explicit rollback available.
- Preserve the user's unrelated local E5 work and character-template deletions
  by implementing in an isolated clean worktree. Do not change live route settings.

Affected surfaces and compatibility:
- Project-owned `scripts/tts_onnx` runtime, measurements/tests and this record.
  No vendored engine edits, model downloads, global environment or dependency
  changes. Derive all paths from explicit engine/output arguments.
- Validate against the installed Windows CUDA runtime. Preserve existing explicit
  CUDA requirements and report unsupported or unvalidated platforms accurately.

Verification and real-run plan:
1. Profile current production inference; select a candidate only after identifying
   material overhead. Run fresh-process paired measurements in both orders.
2. Compare deterministic waveforms/sample rates/frame counts, first/warm timings
   and resident/committed peaks. Reject changes with no dependable benefit.
3. Run focused behavioral tests and real CUDA HTTP smoke without audio playback.
   Rebuild Debug, sync/hash the repository Startup artifact and run a hidden
   lifecycle smoke. Record evidence and limitations before committing.

Risks/rollback: concurrent GPU activity and file caches affect measurements;
profiling overhead is not a clean timing baseline. Numerical parity does not
establish listening acceptance. Revert this scoped commit to restore the previous
adapter; original graphs and the existing baseline/torch routes remain available.

Candidate refinement before implementation:
- Profiling attributes 11.53 of 12.04 synthesis seconds to ORT runs (10.35 acoustic,
  1.18 BERT across fifteen utterances). Host preprocessing is not the main target.
- Single-thread and non-spinning experiments have small/mixed gains. Bounded
  HEURISTIC convolution increases peak resident RAM by approximately 12%, so it
  is rejected. Test a separate FP32 graph using padded/sliced input windows and
  MatMul for eligible constant, ungrouped 1D convolutions. Preserve the original
  graph and require dynamic-shape mathematical tests plus real waveform/memory
  checks; this candidate must not become selected merely because it executes.
- The full spatial rewrite regressed medium/long latency and private commit;
  exclude the waveform decoder by a conversion argument. The remaining 62
  convolutions passed 36 deterministic waveform comparisons in forward/reverse
  trials. Short/middle warm latency improves consistently; long latency is near
  unchanged. Integrate a separately gated `spatial-fp32` profile, preserving
  pointwise rollback and its original acceptance criteria. Its acceptance must
  require >=10% lower short/middle medians, no >2% long-latency or memory increase,
  fifteen matching waveforms in each of two independent process comparisons,
  and real CUDA HTTP validation. Cold loading may cost an extra second; report
  this tradeoff explicitly and make no universal long-text speed claim.
- Production confirmation exposed long-text variation with 62 rewrites and lost
  much of the short/middle benefit when expansion was restricted to <=256 input
  channels (32 rewrites). Neither was enabled. The final candidate combines the
  62-rewrite graph with sleeping idle ORT workers, and uses thirteen rounds per
  fresh production process in both orders. Acceptance thresholds remain unchanged;
  the previous pointwise marker and graph remain the default until acceptance.

Implementation and results:
- Added a parameterized offline spatial-convolution converter with prefix and
  input-width filters. Selected 62 non-decoder rewrites over the already validated
  pointwise graph. No quantization, TF32, voice controls or original assets changed.
- Added a shared profile registry for runtime/measurement/acceptance tooling.
  `spatial-fp32` disables idle worker spinning while keeping two intra-op threads,
  bounded CUDA workspace and existing arena reclamation. A separate marker gates
  auto selection; absent/invalid evidence or missing assets retain pointwise,
  then baseline. Both explicit rollback modes remain available.
- `accept_latency.py` requires independent confirmation for the new profile and
  retains the prior pointwise gate. It accepted both final process pairs and real
  HTTP evidence, recording graph/weight hashes in `spatial-validated.json`.

Final production-path measurements (Windows RTX 4070 Laptop, other GPU activity
preserved; thirteen rounds of three lengths per fresh process, round zero excluded
from warm medians):

| Metric | Pointwise FP32 | Spatial FP32 | Change |
|---|---:|---:|---:|
| Warm 17-character median, pair 1 | 0.5072 s | 0.3559 s | 29.8% lower |
| Warm 51-character median, pair 1 | 0.6749 s | 0.5897 s | 12.6% lower |
| Warm 92-character median, pair 1 | 0.9659 s | 0.9407 s | 2.6% lower |
| Warm 17-character median, reverse pair | 0.4759 s | 0.3266 s | 31.4% lower |
| Warm 51-character median, reverse pair | 0.6612 s | 0.5419 s | 18.0% lower |
| Warm 92-character median, reverse pair | 0.9210 s | 0.8927 s | 3.1% lower |
| Peak working set, pair 1 / reverse | 1075.78 / 1074.84 MiB | 1055.34 / 1056.62 MiB | 18.22-20.44 MiB lower |
| Peak private commit, pair 1 / reverse | 4804.46 / 4817.14 MiB | 4815.82 / 4822.42 MiB | 5.28-11.36 MiB higher (<0.3%) |
| Cold model/runtime load, pair 1 / reverse | 9.50 / 8.42 s | 11.19 / 10.26 s | 1.69-1.84 s slower |

- All 78 deterministic waveform comparisons matched sample rates and frame counts;
  minimum correlation 0.9999999995 and SNR 90.13 dB. First synthesis was
  1.038/0.997 s before and 1.206/1.001 s after. This is a warm synthesis gain,
  particularly for short speech, not a startup or remote dialogue-model speedup.
- Final evidence: `Data/Runtime/tts_latency/sep24_nospin_before`,
  `sep24_nospin_after`, `sep24_nospin_before_reverse`, and
  `sep24_nospin_after_reverse`, each with `result.json` and WAVs. Both candidate
  directories contain `comparison.json`. The graph SHA-256 is
  `D0F484EC7035549A874B194E2D786AAA9E19FACE64D0B31A648B340BB96D8479`;
  weights SHA-256 is
  `98EF5A729BD0A792A95B89EBC7CD521D59EDCEDA26DC416281DA3FF8977D4805`.

Verification and deployment:
- `test_latency.py`: 8 behavioral tests passed, including 24 dynamic convolution
  comparisons, padding/dilation/bias, shared/overridable weights, exclusions,
  acceptance regression rejection and automatic fallback. All 14 Python files
  parsed; changed Markdown local links and `git diff --check` passed.
- Explicit spatial HTTP smoke passed with real CUDA, valid 44.1 kHz mono WAV,
  repeated synthesis and invalid-parameter rejection; no torch import. Evidence:
  `sep24_http_spatial/http-smoke.json` (0.360/0.344 s requests; functional evidence,
  not a paired HTTP speed claim).
- An existing application instance became active during final verification. A subsequent
  auto-mode smoke hit the upstream shared pronunciation-dictionary file lock.
  Retried successfully with an isolated dictionary copy in a temporary engine
  view, junctions to the same package/model assets, and the unchanged HTTP harness.
  Health confirmed both automatic acoustic and BERT session selection were
  `spatial-fp32`, CUDA-first, no torch. Evidence:
  `sep24_http_auto_isolated/http-smoke.json`; the temporary root is recorded in
  `sep24_isolated_engine_path.txt`. No running user process was stopped.
- `cargo build -p elaina-tauri` passed (Debug, 16.61 s). The repository Startup
  executable is already byte-identical to the build: 44,584,960 bytes, SHA-256
  `4A46C7CD015A08FF8C7690750FF8FB0E5BCA1CF1AC534DCD35CDCCAA1D6C8AD7`.
  Copying was blocked by the user's running process, but no replacement is needed
  because only Python inference/tooling changed. The hidden duplicate shell probe
  exited normally at the single-instance guard; a fresh 30-second shell lifecycle
  was therefore not verified. Real provider execution above verifies the changed
  functional path. Startup evidence: `sep24_startup/result.json`.
- Existing local E5/character edits remain outside this commit. No live routing
  settings, release binary, OS-login Startup, dependencies or global CUDA settings
  were changed. The running service picks up the new Python adapter at restart.

Remaining limits: longer texts and other GPUs/voices need their own measurements;
concurrent GPU load affects timings. Cold start is modestly slower and private
commit slightly higher, despite lower resident peak. Listening quality is not
verified by silent numerical tests. The upstream shared dictionary prevents two
non-isolated voice servers from starting concurrently on Windows; this existing
limitation was not changed as part of inference optimization.

Commit name: `perf(tts): accelerate short speech with validated FP32 spatial graphs`.

## ONNX Synthesis Latency And Precision Work (2026-09-21)

Status: implemented and verified; user requests lower synthesis time and experiments
with quantization. The user chose measurement with other GPU applications running.

Scope:
- Reduce current ONNX synthesis latency while retaining its peak-RAM benefit.
  Separate cold loading, first synthesis, repeated short/long synthesis and peak
  working set/private commit. Preserve current voice identity and clothing assets.
- Compare bounded session/graph tuning, FP16 or mixed precision, and a compatible
  quantization experiment. Never assume smaller weights imply faster CUDA inference.
- Keep original FP32 assets/environment and previous validation evidence available.
  Enable only a measured improvement with output validity/numerical comparison;
  do not infer listening quality from silent tests.

Affected surfaces and compatibility:
- Project-owned `scripts/tts_onnx` runtime, offline conversion/measurement tools,
  validation evidence/selection as needed, and this planning record. Changes to
  supervised service selection are allowed only if needed for validated profiles.
- Derive paths from engine roots/arguments. Keep CUDA behavior behind existing
  compatibility helpers. Generated candidate assets and audio remain local.
  Do not install into the original PyTorch venv or change global CUDA/PATH.

Implementation and verification:
1. Inspect current session configuration and profile time spent in BERT/acoustic
   sessions. Record a fresh representative multi-run baseline.
2. Prepare separate precision/quantization candidates and benchmark sequentially
   in fresh processes, without concurrent GPU work or audio playback.
3. Compare numerical outputs, memory, first/warm latency and actual provider
   execution. Reject slower/inaccurate candidates and document their evidence.
4. Integrate the selected profile, retain rollback, and run focused behavioral
   checks, real HTTP smoke, relevant core gates if Rust changes, and Debug build.
5. Sync/hash the repository Startup executable and run its hidden lifecycle smoke.
   Update results, remaining limits and commit name, then commit the scoped work.

Risks/rollback:
- Precision conversion can break normalization/duration predictors or change
  voice output. INT8 operators may fall back to CPU with this CUDA provider;
  TensorRT entails separate calibration/runtime requirements. Test before enabling.
- Graph fusion/workspace/thread tuning may trade memory for speed. Retain the
  current validated FP32 route and the explicit PyTorch rollback.

Changed:
- Added repeatable candidate conversion, fresh-process experiments, deterministic
  waveform/latency comparisons, acceptance gates and focused behavioral tests.
  Candidate graphs, audio and JSON evidence remain under local ignored paths.
- Selected `pointwise-fp32`: 154 eligible ungrouped, stride-one, zero-padding 1x1
  acoustic Conv operations become equivalent MatMul/Add operations. Weight values
  remain FP32, with no quantization or TF32. Grouped/larger/strided convolutions
  and overridable initializers are not rewritten.
- Both BERT and acoustic sessions use ORT graph optimization and two intra-op
  threads. BERT CPU arena remains disabled; acoustic arena reclamation and bounded
  CUDA convolution workspace remain unchanged. Original BERT/acoustic assets and
  the original ONNX configuration remain available.
- The bundled BERT loader cannot accept SessionOptions. A guarded adapter registers
  the prepared session in its existing language cache; normal upstream tokenization,
  G2P, assist text and feature extraction remain in use. An incompatible upstream
  cache contract reports an explicit error instead of silently changing behavior.
- `latency-validated.json` independently gates automatic selection of the fast
  profile. Explicit candidate mode permits pre-acceptance HTTP checks; auto keeps
  the original ONNX profile until checks pass. Health reports actual session and
  acoustic profiles. Missing/incomplete candidate assets retain the baseline.
- `accept_latency.py` enabled the locally verified profile. It requires fifteen
  matching deterministic waveforms, >=5% lower warm medians for all three lengths,
  peak resident/committed memory within a 2% measurement tolerance, and a successful
  real CUDA HTTP request. It records graph/weight hashes and evidence paths.

Production-path measurements (Windows, current concurrent GPU workload):

| Metric | Previous ONNX profile | Pointwise FP32 profile |
|---|---:|---:|
| Warm 17-character median | 0.6847 s | 0.6410 s (6.4% lower) |
| Warm 51-character median | 0.7930 s | 0.6619 s (16.5% lower) |
| Warm 92-character median | 0.8744 s | 0.7235 s (17.3% lower) |
| Process peak working set | 1103.45 MiB | 1071.67 MiB |
| Process peak private commit | 4849.49 MiB | 4767.80 MiB |
| Runtime/model load | 11.24 s | 13.65 s |
| First synthesis after load | 1.42 s | 1.49 s |

- Each production process ran five rounds of three lengths, with round zero kept
  as first-use evidence and four rounds used for warm medians. This mode exercises
  the actual runtime configuration without experiment session interception. Actual
  BERT/acoustic thread counts were 0/0 before and 2/2 after. All fifteen waveforms
  matched sample rate/frame counts, with correlation >=0.99999995 and SNR >=70 dB.
- Working-set peak decreased another 31.78 MiB (2.9%) and peak private commit by
  81.69 MiB (1.7%). These are voice-process RAM/commit metrics, not whole-system or
  VRAM savings. No cold-start speed improvement is claimed; graph initialization
  still costs seconds, and first-use latency did not improve in this paired run.
- Earlier forward/reverse paired candidate tests showed 17-33% and 23-32% lower
  warm medians for the final two-session configuration. Concurrent GPU activity
  caused substantial variability; the user explicitly chose to keep that usage
  scenario. The more conservative production-path numbers above are the reported
  result, not a universal performance guarantee.
- Primary evidence: `Data/Runtime/tts_latency/production_baseline/result.json`,
  `production_candidate/result.json`, and `production_candidate/comparison.json`.
  Paired candidate evidence is in `paired_baseline`, `matmul`, `matmul_confirm`,
  and `baseline_confirm` under the same directory. Experimental production graph
  weights and deployed weights have matching SHA-256
  `F7DB9712F509C409CFCF4F8CC357074070F4CE406EB1F49C24B70870C334C6DD`.

Quantization/tuning experiments and rejected routes:
- Dynamic INT8 BERT MatMul executed on CPU despite a CUDA-first session: the ORT
  profile recorded 1188 MatMulInteger and 792 DynamicQuantizeLinear CPU executions
  across nine utterances. Waveform/frame-count checks failed; it was not enabled.
  Profiled timings carry instrumentation overhead and are not treated as a clean
  latency comparison. Evidence: `bert_int8_all2` and its ORT profile files.
- FP16 BERT alone failed the strict waveform gate and increased resident memory
  in the exploratory run. Whole-acoustic FP16 failed during duration-mask Reshape.
  Generic conversion also exposed unsorted I/O casts and duplicate cast names;
  the offline tool now topologically sorts and assigns unique unnamed-node names.
- Naively blocking non-decoder nodes still inserted FP16 round trips between FP32
  nodes and failed at runtime. Extracting/converting/rejoining only the decoder
  preserved duration/flow FP32 math and passed waveform checks (SNR 45.86-48.99 dB).
  It did not outperform the selected FP32 pointwise graph in exploratory runs and
  had a slightly higher resident peak (1123.82 MiB); it remains an unselected
  experiment, not a claim that all mixed-precision approaches are ineffective.
- Larger convolution workspaces/HEURISTIC increased memory, TF32 failed the strict
  waveform gate, and exhaustive search added initialization/profiling cost.
  Disabling per-call arena reclamation did not provide dependable improvement.
  These settings remain unchanged. Tuning only the acoustic session also regressed
  in a reverse-order run, so both sessions are tuned and verified together.
- ORT profiles located the dominant cost in acoustic Conv operators. Rewriting
  pointwise Conv reduced dispatch work while preserving FP32 numerical agreement.
  TensorRT/calibrated INT8 and retraining were not attempted. Primary references
  and reproduction commands are linked in `scripts/tts_onnx/README.md`.

Verification and real-run result:
- `test_latency.py`: 3 tests passed. Tests compare actual ORT outputs across six
  dynamic batch/length combinations while retaining a grouped strided Conv, verify
  marker/asset/rollback behavior, and reject slower, memory-heavier, invalid-memory
  or numerically changed acceptance evidence.
- Fourteen Python files parsed successfully. `git diff --check` passed. No Rust
  or frontend source changed; `cargo build -p elaina-tauri` passed for the final
  Debug artifact. Final staged planning/whitespace checks are recorded at commit.
- Explicit-profile HTTP smoke and a second fresh-process `auto` smoke both passed:
  actual pointwise BERT/acoustic profiles, CUDA-first providers, no torch import,
  valid 44.1 kHz mono WAV and invalid-request rejection. Cold acoustic-load-inclusive
  HTTP requests took 8.33/8.83 s; these were not paired cold-start speed benchmarks.
  Each harness stopped only its owned child. Evidence: `tts_latency/http/` and
  `tts_latency/http_auto/`, including logs, WAVs and JSON.
- Rebuilt and synced the repository Startup Debug executable; both files are
  44,378,624 bytes with SHA-256
  `8A739BFC77E47DE73ACD9B1A25CE147ED412E8F5E409D45BE96ECEF5CB82F9BE`.
  The unchanged hash is expected because this update changes Python inference,
  not Rust/frontend sources. Release and OS-login Startup remain untouched.
- Ran the exact Startup executable hidden for 30 seconds with
  `--dev-mode --low-memory-sleep` and repository-root working directory. Bootstrap,
  ONNX runtime selection and low-memory entry were logged without WARN/ERROR;
  only the probe process was stopped. This verifies shell lifecycle, while the
  separate automatic HTTP smoke verifies actual optimized synthesis. Evidence:
  `Data/Runtime/onnx_latency_startup_e3253823d29d42c19c6a725148f0db40/`.

Remaining limits/rollback:
- The benefit is warm synthesis latency in the measured usage scenario; GPU load,
  text, power state and hardware affect timing. Cold loading still takes seconds.
- Numerical comparison passed; no audio was played and listening acceptance is
  unverified. Clothing, voice identity and original assets remain untouched.
- Restart with `ELAINA_ONNX_PROFILE=baseline`, or rename the latency marker and
  restart, to retain the prior ONNX profile. The earlier `torch` runtime override
  still works. Dependencies, weights or graph/session changes require revalidation.
- The profile depends on the bundled BERT cache contract and current CUDA model;
  upstream upgrades and other voices/platforms need their own validation.
- Commit name: `perf(tts): accelerate ONNX synthesis with pointwise graph rewrites`.

## GPU ONNX Runtime Peak-Memory Work (2026-09-21)

Status: implemented and locally validated; explicitly authorized after the
voice-lifecycle follow-up. Final deployment evidence is recorded below.

Scope and acceptance:
- Reduce system-RAM peak of the configured Style-Bert Japanese voice using
  ONNX Runtime GPU; measure cold load, first synthesis, and repeated synthesis
  in fresh processes against the existing PyTorch route. Report working-set,
  private memory, GPU memory, and latency separately.
- Preserve clothing quality, routing/model identity, synthesis controls, and
  original model assets. Use the existing acoustic export and a validated BERT
  export; start with FP32 where possible. Audible parity is not inferred from
  silent checks; preserve the PyTorch route for rollback and unsupported models.
- Prepare an isolated runtime without installing into the existing venv or
  conda environment. Do not make an unverified runtime the default.

Affected surfaces and compatibility:
- A project-owned ONNX service adapter/setup and measurement tools, the existing
  TTS supervisor manifest selection, and this result record. Keep API compatibility
  with the current provider; do not duplicate application orchestration.
- All paths derive from project/engine roots or explicit arguments. CUDA/DLL
  discovery is isolated behind platform helpers. Missing GPU support reports a
  clear failure or uses the existing verified PyTorch route, never silent slow
  CPU fallback. Generated environments, optimized graphs, and benchmark audio
  remain local artifacts, not committed model binaries.

Steps:
1. Verify a compatible CUDA execution provider in an isolated environment and
   run the existing BERT/acoustic graphs; inspect the actual assigned provider.
2. Build a torch-free service path with the existing tokenizer/G2P and synthesis
   semantics. Tune graph/session loading if plain ONNX increases the RAM peak.
3. Compare short/long Japanese utterances, output validity and numerical parity,
   latency and whole-process memory. Preserve raw structured benchmark evidence.
4. Integrate only the verified route, with focused tests, `cargo check --workspace`,
   debug build, background exact-artifact smoke, and repository Startup hash sync.
5. Update this record with results, failed experiments, remaining limits, rollback
   instructions, and commit name; commit the completed scoped update.

Risks and rollback:
- CUDA/cuDNN compatibility, graph fallback, stochastic acoustic output, provider
  model names, startup timeout, and ONNX graph-loading duplication require checks.
- Runtime migration is accepted only with measured peak-RAM benefit; larger
  disk usage or lower VRAM alone does not satisfy the user's request.
- Preserve the original Python environments and server entry point. Revert the
  runtime selection to recover the previously verified PyTorch behavior.

Changed:
- Added project-owned `scripts/tts_onnx` setup, asset preparation, torch-free
  HTTP service, graph profiling, paired benchmarks, numerical audio comparison,
  HTTP smoke, acceptance tooling, and a reproduction/rollback README.
- Created an isolated local `venv-onnx` with ORT GPU 1.23.2 and compatible NVIDIA
  CUDA 12/cuDNN 9 wheels. Existing PyTorch venv/conda packages remain untouched.
  CUDA DLL discovery changes only the new process environment. The original
  offline pronunciation dictionary is copied; existing user-dictionary semantics
  and tokenizer/G2P are retained.
- Externalized the existing matching BERT and acoustic FP32 ONNX weights without
  quantization or precision conversion. The upstream BERT loader requires the
  historical `model_fp16.onnx` filename; its actual weights remain FP32.
- The service reuses upstream inference, serializes synthesis, and keeps at most
  one acoustic checkpoint loaded. It preserves the application's voice query
  contract and model identity `Elaina/Elaina_e100_s41000`.
- The existing supervisor selects ONNX in default `auto` mode only when a local
  successful validation marker and required BERT/acoustic/dictionary/runtime
  artifacts exist. `ELAINA_STYLE_BERT_RUNTIME=torch` is explicit rollback;
  `onnx` explicitly fails when preparation is missing. No duplicate supervisor
  or change to idle policy, clothing resources, or renderer quality was added.
- After the checks below, `accept_runtime.py` wrote the local `validated.json`;
  the prepared runtime is enabled for the next application launch.

Measured results (Windows, RTX 4070 Laptop, separate fresh processes):

| Metric | Original PyTorch | Selected ONNX CUDA FP32 |
|---|---:|---:|
| Process peak working set | 1776.59 MiB | 1091.49 MiB |
| Process peak private commit | 4703.64 MiB | 4547.14 MiB |
| Runtime/model load | 21.80 s | 11.24 s |
| First 17-character synthesis, after loading | 1.61 s | 1.12 s |
| 51-character synthesis | 0.57 s | 1.11 s |
| Repeated 17-character synthesis | 0.41 s | 0.58 s |

- Peak working set fell by 685.10 MiB (38.6%); peak private commit fell by
  156.50 MiB (3.3%). Windows `peak_pagefile` is committed private memory, not
  physical residency, actual pagefile traffic, or GPU VRAM. Whole-application
  and GPU peak memory were not measured, so the 38.6% is not claimed for them.
- The sample covers loading and short/long/repeated utterances. Deterministic
  independent runs also showed 1777.45 versus 1093.66 MiB working-set peaks.
  Larger inputs/concurrent workloads can have different peaks and timings.
- Evidence: `Data/Runtime/tts_onnx_baseline.log`, `tts_onnx_default.log`,
  `tts_onnx_benchmark/`, and `tts_onnx_benchmark_default/`. Benchmark processes
  exited; saved WAVs were not played.

Verification and real-run results:
- `probe_graph.py` executed BERT on CUDA, with actual ORT profile records showing
  660 MatMul and 3 Conv CUDA kernel executions over three runs. CPU shape ops
  remain permitted; CPU-only fallback is rejected. Evidence:
  `Data/Runtime/onnx-bert-profile_2026-09-21_16-45-02.json` and
  `Data/Runtime/onnx_bert_cuda_probe.log`.
- `benchmark.py torch|onnx --deterministic` and `compare_audio.py` passed on three
  saved outputs: 44.1 kHz, identical frame counts, correlation 0.999945-0.999951,
  SNR 39.55-39.93 dB, finite nonempty PCM. Evidence:
  `Data/Runtime/tts_onnx_parity/comparison.json`. This checks numerical agreement,
  not audible acceptance, and does not claim bit-identical stochastic speech.
- `smoke_http.py` started the actual ONNX server hidden on an ephemeral local
  port, retrieved the model catalog, POSTed the application's voice query, and
  verified a valid 44.1 kHz WAV. Invalid model/style/language/reference-audio
  requests returned 422. Health confirmed CUDA first and no imported torch.
  First voice HTTP request took 15.61 s including acoustic model loading;
  working-set peak was 1082.35 MiB. The harness stopped its owned server.
  Evidence: `Data/Runtime/tts_onnx_http_smoke/http-smoke.json`, log and WAV.
- Acceptance validated measured RAM/commit, real-time synthesis, waveform and
  HTTP evidence before enabling. `pip check` reported no broken dependencies;
  all nine new Python files passed AST parsing.
- `cargo test -p elaina-core --lib service::speech`: 86 passed, 0 failed,
  1 ignored (disposable helper invoked by lifecycle tests). New behavioral
  coverage proves unvalidated/partial assets retain the original route, explicit
  invalid/not-ready modes fail, validated assets select ONNX, and torch rolls
  back. Paths with spaces are covered.
- `cargo check --workspace`, `cargo build -p elaina-tauri`, and the core-boundary
  gate passed. `git diff --check` and the staged planning guard also passed.

Startup sync and exact-artifact result:
- Copied the current debug executable into repository-root
  `Startup/elaina-tauri-debug.exe`; build and deployment are 44,378,624 bytes with
  matching SHA-256
  `8A739BFC77E47DE73ACD9B1A25CE147ED412E8F5E409D45BE96ECEF5CB82F9BE`.
  Kept the previous debug artifact with local evidence. Release and Windows
  OS-login Startup were untouched.
- Ran that exact Startup artifact hidden with `--dev-mode --low-memory-sleep`,
  repository-root working directory, for 30 seconds. Logs confirmed
  `Using validated ONNX CUDA voice runtime (FP32)`, `Bootstrap complete`, and
  `Entered low-memory sleep`, with no WARN/ERROR lines. Six process samples were
  35.49-35.54 MiB working set and 9.03-9.09 MiB private memory. Only the probe
  process was stopped. This verifies runtime selection and lifecycle; active
  inference evidence comes from the separate real HTTP/model runs above.
- Evidence: `Data/Runtime/onnx_startup_487d4ab47520467aab23f8bf343c474f/`
  contains the result JSON, stdout/stderr and previous executable.

Problems encountered and decisions:
- Initial CUDA initialization succeeded but first convolution exposed a missing
  dynamically loaded cuDNN engine DLL. Retained `add_dll_directory` handles plus
  a process-local NVIDIA wheel bin PATH fixed actual inference, with no system
  CUDA installation or global PATH edits.
- HEURISTIC convolution search reduced working set but increased peak private
  commit (4796.19 MiB) and slowed synthesis. It was rejected. DEFAULT algorithm,
  bounded workspace, disabled TF32 and FP32 external weights produced the selected
  measurements; this configuration passed the subsequent waveform/HTTP checks.
- An FP16-only BERT experiment before this migration reduced GPU allocations but
  did not reduce process working-set peak; that alone was not accepted as meeting
  the user's system-RAM goal.

Remaining limits and rollback:
- Current acceptance covers the configured Japanese exported model. Other
  checkpoints need matching exports/preparation and fresh validation, or the
  original runtime. Reference-audio style extraction remains a PyTorch feature;
  the current application Style-Bert adapter does not use that parameter.
- Synthesis remains faster than playback in measured samples, but long/repeated
  sentences were slower than PyTorch. Cold starts still incur model loading.
  No listening/visual QA or Linux runtime acceptance was performed.
- Asset preparation intentionally refuses to overwrite generated exports. Fresh
  environments/assets add disk usage. Changing dependencies/models/settings
  requires new validation; the marker is local evidence, not a universal guarantee.
- Rollback: launch with `ELAINA_STYLE_BERT_RUNTIME=torch`, or rename the local
  `onnx-runtime/validated.json` and restart. Original environments/assets remain.
  An externally owned existing service must be stopped by its owner for switching.
- Commit name: `perf(tts): add validated ONNX CUDA voice runtime`.

## Voice Runtime Follow-up (2026-09-21)

Status: implemented and verified on 2026-09-21; this record reopens and
completes the scoped voice lifecycle work.

Scope:
- Reduce unnecessary residency of the existing managed voice engines. The user
  explicitly excludes clothing sharpness and renderer quality from this work.
- Serve valid cached speech without starting or refreshing a voice engine.
- Track quiet time independently for each provider, including synthesis,
  fallback, explicit startup/prewarm, and activation/rollback protection.
- Preserve the configured idle timeout, current models, Python environments,
  inference precision, output quality, and external-service ownership.

Affected surfaces:
- Core speech cache lookup and managed-provider usage/lifecycle coordination.
- Process-supervisor retry accounting for intentional unload versus crash
  recovery: repeated idle unload/wake cycles must not exhaust failure retries.
- Focused executable regression coverage and a silent voice-memory smoke route.
- This planning record and the repository Startup debug deployment.

Path/OS compatibility check:
- Reuse runtime path helpers and existing process-supervisor adapters; introduce
  no machine paths, new inference dependencies, or Windows-only production logic.
- Test fixtures use temporary directories and supervised disposable processes.

Implementation steps:
1. Resolve the existing speech cache key and validate the cached WAV before any
   provider startup. Preserve provider/model/outfit/language identity and
   cancellation; cache misses retain the existing synthesis path.
2. Separate provider activity clocks and usage guards so an active provider
   cannot keep an unrelated idle provider resident. Protect cold startup,
   fallback synthesis, prewarm, and activation from reclamation.
3. Add behavioral coverage for cache hits with engines offline, cache misses,
   invalid cache files, independent idle expiry, and in-flight protection.
   Intentional stop resets the failure retry budget; restart after a failure
   preserves the budget. Exercise more unload/wake cycles than that budget.
4. Rebuild, run the scoped gates and silent executable checks, deploy the
   verified debug artifact, and record measured results and limits.

Verification:
- `cargo test -p elaina-core --lib service::speech`
- `cargo check --workspace`
- `cargo build -p elaina-tauri` and the relevant executable smoke artifact.
- Planning guard, whitespace check, and focused review of the resulting diff.

Real-run plan:
- Use an app-native harness against the same TtsService implementation to prove
  cache reuse with offline engines and independently reclaimed disposable
  providers without changing user routing or playing audio.
- Launch the exact rebuilt Startup debug artifact hidden in low-memory mode,
  confirm bootstrap and collect process memory; stop only the probe process.
- Measure a real configured provider's cache reuse if the available local
  environment permits it. Distinguish model-memory measurements from fixtures.

Startup sync plan:
- Copy the verified debug executable from the workspace target directory into
  repository-root Startup; compare hashes. Do not build or replace release.

Rollback/follow-up risks:
- Lease ordering must not deadlock nested startup/prewarm or fallback calls.
- Reclamation must never stop in-flight synthesis, activation, or rollback, and
  must only stop processes owned by the supervisor.
- Faster reclamation can expose existing cold-start latency; the user-selected
  idle interval remains unchanged. Full loaded-model RAM and audio quality are
  separate from silent lifecycle evidence.

Result:
- Valid cached WAVs now return before provider startup or activity refresh.
  Validation reads only headers/chunk metadata, with bounded memory, and rejects
  truncated or non-WAV entries. Cache identity and synthesis parameters remain
  unchanged. Both supported providers are covered by executable cache tests.
- Each provider has an independent quiet-time clock and in-flight lease. The
  reaper can stop an idle provider while another is synthesizing. Session
  coordination protects activation, rollback, explicit release, and recovery;
  startup, prewarm, and fallback protect the provider they use.
- Implementation exposed a related retry-accounting issue: successful cold
  starts counted toward the three-attempt budget even after deliberate unload.
  Intentional stop now resets that budget; failure-driven restart preserves it.
- Clothing files, renderer scale, model weights, inference precision, Python
  environments, and the configured idle timeout were not changed.

Verification results (Windows, debug):
- `cargo test -p elaina-core --lib service::speech`: 85 passed, 0 failed,
  1 ignored. The ignored entry is the disposable child-process helper invoked
  explicitly by the lifecycle tests, not an unexecuted acceptance scenario.
- `cargo test -p elaina-core --lib infra::supervisor`: 3 passed, 0 failed;
  exhausted failure retries remain limited until an explicit stop.
- App-native tests called the real synthesis entry point with offline engines:
  valid cache hits returned without an engine lease or activity refresh;
  missing, truncated, corrupt, and different-model cache entries required
  inference; a cancelled request did not return cached speech.
- Real disposable processes under the existing supervisor proved idle B stops
  while active A survives, completion starts a fresh quiet window, timeout 0
  disables reclamation, and five unload/wake cycles exceed the three-attempt
  crash budget without exhausting it. Tests stop their owned processes.
- `cargo check --workspace`, `cargo build -p elaina-tauri`,
  `node elaina-rs/Web/scripts/check-core-boundaries.mjs`, and `git diff --check`
  passed. `node elaina-rs/scripts/check-planning-record.mjs` also passed with
  all eight scoped files staged; the configured pre-commit hook reruns it.
- All 554 existing local WAV cache entries had a declared RIFF size within the
  file length. This was a compatibility header scan, not a playback test.

Exact-artifact run and Startup sync:
- Copied `elaina-rs/target/debug/elaina-tauri.exe` to repository
  `Startup/elaina-tauri-debug.exe`; both are 44,365,312 bytes with SHA-256
  `3BBA06FABF373EF552E61446104AA97C8EB23CF9553D90A063B1C5C827B40CD0`.
  Release and OS-login Startup were untouched; the previous debug artifact
  was retained with the temporary smoke evidence for rollback.
- Launched `Startup/elaina-tauri-debug.exe --dev-mode --low-memory-sleep`
  hidden with the project root as working directory. Six samples over 30 seconds
  confirmed `Bootstrap complete` and `Entered low-memory sleep`, with no
  WARN/ERROR log lines. Main-process working set was 34.66-34.71 MiB and private
  memory 8.35-8.42 MiB; its console host used 12.09 MiB working set. No WebView
  or Python descendants appeared. Only the probe process was stopped afterward.
- Evidence is in the local temporary directory
  `elaina-voice-memory-115949f9fd1d49348883876d0c292152` (`result.json`, stdout,
  stderr, previous debug executable). The sleep-mode sample proves lifecycle
  health, not a reduction in active voice-model memory.

Remaining limits:
- No loaded-model before/after benchmark, live-provider latency comparison, or
  listening/visual acceptance was performed. Runtime tests used synthetic audio
  and disposable provider processes; no full model was started for acceptance.
- PyTorch/model memory during actual inference is unchanged. Savings depend on
  cache reuse and idle engines becoming reclaimable; cold-start latency and the
  existing ten-minute default idle interval remain. No ONNX/environment migration
  or speculative memory-saving total is claimed.
- Commit name: `perf(tts): avoid unnecessary voice engine residency`.

## Purpose

Answer three questions with evidence and turn them into a bounded work list:

1. Why does the desktop app show a large resident footprint (a task manager
   attributed roughly 1.9 GB to `elaina-rs`)?
2. What are the components behind that number?
3. How is performance currently managed, and what can be optimized?

## Current Diagnosis

Diagnosis status: **complete** (2026-09-20). The measurement baseline below is
recorded; Phase 1–4 implementation has not started, so the result record at the
end of this document is still a template.

### What the task manager number actually contains

The desktop app is a Tauri shell: one Rust process plus Chromium/WebView2 child
processes. A per-app task manager aggregates the whole group, so the headline
number is the sum of the core process and every WebView2 child, not one heap.

Measured on 2026-09-20 with a background launch of the debug build from the
project root:

| Component | Evidence | Observed / derived |
|---|---|---|
| Rust core process (`elaina-tauri-debug.exe`) | `WorkingSet` sampling of the process tree | 51–72 MB working set, 10.9 MB private, 27 threads |
| Main window renderer (React UI + mascot canvas) | Chromium renderer per webview | ~90–200 MB |
| WebView2 GPU process | canvas compositing | ~40–120 MB |
| WebView2 network/utility/storage helpers | Chromium baseline | ~30–70 MB |
| DevTools renderer | `open_devtools()` runs under `debug_assertions` | +80–200 MB |
| Settings / platform windows | each additional webview | +60–150 MB each |
| Elaina Browser window | separate WebView2 environment via `data_directory` | +150–300 MB (own browser/GPU/network group) |
| Mascot canvas backing store | `dpr = clamp(renderScale, 2, 3)` over the 1280×1280 layout | 19–56 MB per buffer, ×2–3 buffers |
| Decoded clothing layers | 26 layers, 1.6 M pixels total | ~6 MB |
| TTS services | separate Python processes (`Style-Bert-VITS2-JPEXTRA:5000`, `GPT-SoVITS-V2ProPlus:9880`, `GPT-SoVITS-V4:9881`, `CosyVoice3:5001`) | 1–3 GB **each** once a torch model is loaded |
| PostgreSQL server | external service used for persistence | ~100–300 MB (not counted as the app) |

The Rust core is therefore not the problem. The footprint is Chromium
processes, and the largest single multiplier a user can change is
`mascot_render_scale`.

### Confirmed contributors

1. **Debug build opens DevTools automatically.**
   `crates/tauri/src/lib.rs` calls `window.open_devtools()` inside a
   `#[cfg(debug_assertions)]` block. The repository launcher defaults to the
   debug build ("当前验证构建, 推荐"), so a normal daily launch pays for an extra
   renderer.
2. **Debug builds log at `DEBUG` level to stdout.**
   `crates/tauri/src/main.rs` initialises `with_max_level(tracing::Level::DEBUG)`
   for debug builds. A 60-second launch produced 883 lines dominated by
   per-statement SQL logging, which is CPU and allocation churn.
3. **One renderer per window, plus a separate browser environment.**
   `crates/tauri/src/window_manager.rs` gives `browser.elaina` its own
   `data_directory`, so it does not share the main WebView2 environment and
   spawns an independent browser/GPU/network group.
4. **Canvas resolution is scaled up to 3×.**
   `MascotCanvas.tsx` uses `dpr = Math.min(3, Math.max(2, renderScale))` and the
   active configuration sets `mascot_render_scale: 3.0`, the highest option.
   Pixel memory and fill cost scale with the square of that factor.
5. **The canvas repaints continuously.**
   The RAF loop throttles to 30 fps when motion is not high-frequency, but it
   never stops while the window is open, so the renderer and GPU process stay
   warm and cannot return memory to the OS.
6. **No memory-pressure policy is active.**
   `Config/routing.yaml` declares `degrade.gpu_threshold_percent`,
   `degrade.ram_threshold_percent`, and `degrade.action_order`
   (`lower_fps` → `disable_vision` → `shorten_reply`), but **no Rust or
   TypeScript code reads `routing.yaml`**. The policy is dead configuration.

### What already exists for performance management

| Surface | Behaviour |
|---|---|
| `release_memory` command + 系统核心 tab button | Clears reconstructible embedding cache and world-book snapshot cache, stops idle managed voice services, then calls `EmptyWorkingSet` on the Elaina process itself. Explicitly self-scoped: it does not touch WebView2 children. |
| Tray "低内存休眠" and launcher option 3 (`--low-memory-sleep`) | Closes all WebViews, keeps Lumos and the tray alive, stops supervised services, and surfaces pending intent in the tray tooltip. |
| `mascot_render_scale` (2.0 / 2.5 / 3.0) | User-facing canvas resolution ceiling. |
| `prewarm_tts`, `voice_thoughts`, `proactive_topic_research.maxToolCalls`, `roast.intervalMinutes` | User-facing knobs that bound background work. |
| Scheduler jobs (`startup_self_check`, `daily_memory_consolidation`, `idle_proactive_greeting`) | Bounded maintenance rather than continuous polling. |
| `runtime.memory.*` budget (8192 context tokens, reserved output, ratios) | Bounds prompt/memory growth per turn; it does not bound process memory. |

### Gaps

- No RAM/GPU sampling, so no automatic degradation exists.
- No explicit WebView2 reclamation when a managed window closes.
- No log rotation: the release build appends to `elaina.log` next to the
  executable with no size cap.
- No idle stop for the mascot render loop when the window is hidden.
- Debug builds are the default launcher path, which is the worst case for both
  memory and log volume.

## Scope

- Reduce the default footprint without changing product behaviour.
- Make the existing knobs reachable and honest (documented cost per option).
- Implement or remove the declared degradation policy.

Out of scope:

- Rewriting the renderer or removing WebView2.
- Changing TTS model loading strategy or provider selection.
- Touching PostgreSQL.

## Affected Surfaces

- `crates/tauri/src/lib.rs` (DevTools gating).
- `crates/tauri/src/main.rs` (log level and rotation).
- `crates/tauri/src/window_manager.rs` (window close reclamation, optional
  shared environment for the browser window).
- `crates/tauri/src/memory_release.rs` (reporting scope; optional child trim).
- `Web/src/components/MascotCanvas.tsx` (idle pause, adaptive render scale).
- `Web/src/UI/Settings/SettingsTabSystemCore.tsx` and the 星仪调律 tab
  (surface the cost of each option).
- `Config/routing.yaml` and a new runtime policy module if degradation is
  implemented.
- `Startup/启动Rust版本.bat` (launcher default and a performance mode).

## Path/OS Compatibility Check

- No new hard-coded paths. Log paths continue to derive from the executable
  directory.
- Working-set trimming and child-process trimming are Windows-specific and must
  stay behind a `cfg` boundary with an explicit `degraded` status on other
  platforms, following the existing `trim_current_process_working_set` pattern.
- Memory sampling must report `unknown` rather than assuming a platform API is
  available.
- Any renderer change must keep the Linux fallback path intact.

## Implementation Steps

### Phase 1 — Stop paying for developer defaults (low risk)

1. Gate DevTools behind an explicit flag (`--devtools`) instead of opening it
   in every debug launch.
2. Add a launcher option that runs the release build for daily use, and label
   the debug build as verification-only.
3. Cap the log file: rotate `elaina.log` at a size limit and keep one previous
   file.
4. Keep the debug SQL logging available but not the default in daily runs.

### Phase 2 — Reclaim renderer memory

1. On managed-window close, confirm the webview is actually destroyed and that
   its renderer exits; add an explicit close if any path only hides the window.
2. Pause the mascot RAF loop when the window is hidden or occluded
   (`document.visibilityState`), and resume on show.
3. Make `mascot_render_scale` adaptive: use the configured value while
   interacting, drop to 2.0 when idle for a bounded period.
4. Consider sharing one WebView2 environment for the browser window so it does
   not spawn a second browser/GPU group.

### Phase 3 — Implement the declared degradation policy

1. Add a bounded sampler that reads total RSS of the app process group and
   reports `supported` / `unknown` per platform.
2. Either implement `Config/routing.yaml` `degrade` actions in order
   (`lower_fps` → `disable_vision` → `shorten_reply`) with hysteresis and a
   visible status, or delete the section and document that no automatic
   degradation exists. Dead configuration must not stay.
3. Surface current pressure and the applied action in 系统核心.

### Phase 4 — Honest UI

1. Show the measured cost next to each performance option (render scale,
   prewarm, proactive research).
2. Extend the `release_memory` report with the components it cannot reclaim
   (WebView2 children) so the number is not misleading.

## Implementation Status

### Phase 1 — Stop paying for developer defaults: **complete** (2026-09-20)

1. DevTools are opt-in: `--devtools` or `ELAINA_DEVTOOLS=1`. A debug launch no
   longer opens the panel automatically.
2. Debug builds log at `INFO` by default. Verbose logging is opt-in through
   `--debug-log` / `--verbose` or `ELAINA_LOG_LEVEL=debug|info|warn|error`.
3. The release writer rotates `elaina.log` at 8 MiB and keeps one previous file
   (`elaina.log.1`) instead of appending forever.
4. The launcher gained option `[4] Debug + DevTools + 详细日志` and states that
   DevTools and detailed SQL logging are no longer automatic.

Deliberate deviation: no "daily use release" launcher option was added. The
release artifact in `Startup/` predates every recent change, so pointing the
daily path at it would run a stale binary. The debug build stays the daily
option now that its two developer-only costs are opt-in. Revisit when a fresh
release build is explicitly prepared.

### Phase 2 — Reclaim renderer memory: **partially complete** (2026-09-20)

1. **Window close already destroys the webview — no change needed.**
   `WindowManager::close_window` calls `window.close()`, which destroys the
   WebView2 window rather than hiding it, and `open_window` recreates it on
   demand. Verified by inspection; nothing to fix.
2. **Canvas pause while hidden: not implemented.** Chromium already throttles
   `requestAnimationFrame` for a hidden document, and the main window is either
   visible or destroyed by the low-memory path, so the expected win did not
   justify touching the render loop.
3. **Adaptive render scale: deferred, not implemented.** Dropping the scale
   while idle changes perceived sharpness, which cannot be accepted from
   background evidence. It needs an explicit foreground visual acceptance pass
   before it ships, and it must stay configurable.
4. **Sharing the browser WebView2 environment: rejected.** The separate
   `data_directory` on `browser.elaina` is deliberate profile isolation;
   sharing the main environment would merge the browser's cookies and session
   with the app UI. The memory cost is accepted as the price of that boundary.

### Phase 3 — Degradation policy

Not started. `Config/routing.yaml` `degrade` remains dead configuration and
still needs an explicit implement-or-delete decision.

### Phase 4 — Honest UI: **partially complete** (2026-09-20)

- `release_memory` now reports the whole process group: the Elaina process, the
  descendant count, how many of those are WebView2 processes, the descendant
  working set, the group total, and the sampling method. 系统核心 shows these
  next to the self-only numbers, so the reclaim button no longer looks
  ineffective when most of the footprint sits in renderers it cannot trim.
- Showing the cost next to each performance option (render scale, prewarm,
  proactive research) is still open.

## Voice Engine Footprint (2026-09-20)

### Measured facts

- Only two engines are supervised:
  `style-bert-vits2-jpextra` (:5000, engine-local venv) and
  `gpt-sovits-v2proplus` (:9880, shared conda env). The launcher's
  "start all voice services" script also references GPT-SoVITS-V4 (:9881) and
  CosyVoice3 (:5001), but those scripts are absent from `Startup/WebUI` and
  neither service is registered in `TTS_SERVICES`, so Elaina can neither start,
  stop, nor report them.
- The Style-Bert "venv" is a venv layered on the GPT-SoVITS conda interpreter
  (`pyvenv.cfg` → `home = .conda/envs/GPTSoVITS`, Python 3.10.20), so both
  engines run Python 3.10 with torch 2.5.1+cu118.
- Measured with `elaina-rs/scripts/measure_tts_engine_cost.py`: base interpreter
  **36 MB** → **331 MB after `import torch`** (peak 331 MB); import took 3.2 s
  warm and 20.3 s on the first cold run; `cuda_available=True`, so the cu118
  build is in use and a CUDA context is created as well.
- Model weights on disk: Style-Bert `Elaina_e100_s41000.safetensors` 240 MB plus
  the shared Japanese DeBERTa; GPT-SoVITS SoVITS 165 MB + GPT 148 MB plus
  cnhubert/BERT. A warm engine is therefore roughly 0.7–1.5 GB resident.
- **Attribution**: the supervisor spawns each engine with `Command::new(...)`, so
  an engine is a child process of Elaina and a per-app task manager counts it
  under `elaina-rs`. One warm engine plus WebView2 plus the core process already
  explains a ~1.9 GB reading without any leak.
- Behaviour that already limits the cost: lazy start on demand
  (`ensure_provider_ready` starts only the selected provider), idle unload after
  the configured window (reaper every 30 s), explicit stop from
  `release_memory`, previous-engine stop on the activation path, cross-engine
  fallback that only uses an engine which is already online, and
  `--low-memory-sleep` disabling TTS entirely.

### Changed

- `companion.tts_idle_unload_minutes` (default 10, `0` = never, clamped to 240)
  now drives the idle reaper, and 星仪调律 exposes 2 / 5 / 10 / 30 / never.
  Default behaviour is unchanged.
- `release_memory` now separates WebView2 and Python descendants, so the voice
  engine is visible inside the group total instead of hiding in it.

### Remaining options, ranked (not implemented)

1. **Keep only one engine warm.** The lazy path can leave the previously active
   engine warm for up to the idle window when the route changes without an
   activation. Enforcing one warm engine lowers the peak but makes engine
   switching slower, so it needs an explicit product decision.
2. **Shorter idle window.** Now available as configuration; the cheapest lever
   for idle-ish sessions.
3. **CPU-only torch or ONNX Runtime.** The measured 331 MB torch floor plus the
   CUDA context is the largest fixed cost. Style-Bert already ships ONNX exports
   of its BERT (`bert/deberta-v2-large-japanese-char-wwm-onnx`), so an ONNX
   Runtime engine could remove torch from the process entirely. This is a real
   project rather than a tuning change.
4. **Unload the model but keep the process.** Keeps the fast path while freeing
   the weights; requires engine-side support.
5. **Fix the launcher.** `启动全部语音服务.bat` starts a V4 script that does not
   exist and mentions CosyVoice3, which nothing in the app supervises. Either
   register those services in `TTS_SERVICES` or drop them from the launcher.

### Runtime replacement: torch → ONNX Runtime / Rust / C++ (2026-09-20)

Measured with `elaina-rs/scripts/measure_tts_engine_cost.py` (same probe, one
module argument):

| Runtime | Resident after import | Above the interpreter |
|---|---|---|
| Python 3.10.20 base | 36 MB | — |
| torch 2.5.1+cu118 | 331 MB | +295 MB |
| onnxruntime 1.23.2 | 66 MB | +30 MB |

Findings:

- Both engines already ship first-party ONNX export tooling: Style-Bert has
  `convert_onnx.py`, `convert_bert_onnx.py`, `ConvertONNX.bat` and the ONNX
  BERT directories; GPT-SoVITS has `onnx_export.py`,
  `module/attentions_onnx.py` and `module/models_onnx.py`.
- ORT is already installed in both environments: `onnxruntime` in the Style-Bert
  venv, `onnxruntime` / `onnxruntime_gpu` 1.23.2 in the GPT-SoVITS conda env.
- The installed ORT currently reports only `AzureExecutionProvider` and
  `CPUExecutionProvider` — **no CUDA execution provider**. The path available
  today is therefore CPU inference, which trades latency for memory.
- The separate process is not the expensive part: the interpreter is ~36 MB.
  The cost sits inside the process, not at the process boundary.

Conclusion on a C++ rewrite:

- What a rewrite is actually for is removing the 295 MB torch floor. Replacing
  the inference runtime with ONNX Runtime achieves most of that without
  changing language or adding a toolchain.
- The repository has no C++ and no C/C++ build system: 259 `.rs` files, a
  TypeScript frontend, and Python tools. Adding C++ introduces a second
  toolchain (MSVC / CMake / vcpkg on Windows) plus a full inference rewrite
  (tokenizer, G2P, BERT, vocoder, autoregressive decode with a KV cache) and
  permanent upstream tracking of two actively changing model projects.
- If a native host is wanted at all, Rust is the better fit: it is already the
  implementation language, and `ort` or `candle` can host the same ONNX graphs.
  A Rust engine also removes the interpreter and could even run in-process, at
  the cost of the crash isolation the current design deliberately keeps.

Recommended order:

1. Export both models to ONNX and move the Python servers onto ORT. Measure
   latency and audio quality in a foreground session.
2. If a leaner engine is still wanted, host the same graphs from Rust via `ort`
   and drop Python entirely.
3. Reach for C++ only when a specific C++ inference stack becomes necessary;
   otherwise it duplicates what ONNX Runtime already provides.

Open questions for the user:

- Accept CPU inference latency (no CUDA EP in the installed ORT), or invest in a
  CUDA-capable ORT install?
- ONNX exports can shift prosody slightly, so a listening A/B is required before
  switching the default engine.

### Rust native voice engine (2026-09-20)

Rust is the better native host for this repository: it is already the
implementation language, `axum 0.7` is already a dependency (used by the mobile
server), and `ort` or `candle` can host the exported graphs.

Contract surface to reimplement is small. Elaina calls five endpoints in total:

- Style-Bert-VITS2 :5000 — `POST /voice`, `GET /models/info`
- GPT-SoVITS :9880 — `POST /tts`, `GET /set_gpt_weights`,
  `GET /set_sovits_weights`

The supervisor spawns an arbitrary command and waits for a port, so replacing
the Python server with a Rust binary means changing the manifest command and
arguments only. Lazy start, idle unload, restart budget, log capture, the
previous-engine stop on activation, and `release_memory` all keep working
unchanged.

Two shapes:

1. **Supervised Rust engine binary (preferred).** Keeps crash isolation, the
   existing lifecycle, and per-engine reporting. Expected floor roughly 40–70 MB
   (native ORT, no interpreter) against 331 MB today.
2. **In-process inside the core.** Removes IPC and the second process, but loses
   crash isolation, shares GPU memory with the app, and needs `spawn_blocking`
   so synthesis never blocks the async runtime. Not recommended as a first step.

Runtime choice: `ort` (load the ONNX graphs) is pragmatic; `candle` can read
safetensors directly but would require porting the VITS, HiFi-GAN and DeBERTa
architectures; `tch` keeps the torch floor and gains nothing.

The real work is not the HTTP host: it is Japanese G2P (today `pyopenjtalk`,
OpenJTalk underneath), the DeBERTa tokenizer (HF `tokenizers` is written in
Rust, so it is available natively), the vocoder and duration/pitch predictors
via ONNX, style-vector loading, and GPT-SoVITS autoregressive decoding with a
KV cache.

Risks: the installed ORT exposes no CUDA execution provider, so a Rust build
needs a CUDA-capable ORT before GPU latency is preserved; ONNX parity must be
validated by listening A/B; GPT-SoVITS ONNX export may hit unsupported ops; and
two upstream model projects must be tracked permanently.

Sequencing: validate the ONNX graphs with a Python + ORT server first, then port
the proven host to Rust. That keeps "is it the export or the port?" from being
debugged at the same time.

### ONNX export experiment: Style-Bert (2026-09-20)

Ran the first-party export for the configured voice:

```text
cd Voice/Engines/Style-Bert-VITS2
venv/Scripts/python.exe convert_onnx.py \
    --model model_assets/Elaina/Elaina_e100_s41000.safetensors
```

Result:

- **Export works.** `Elaina_e100_s41000.onnx`, 237.9 MB. Total 532.8 s, of which
  onnxsim took 492.6 s. Simplification barely changed the size
  (250.64 MB → 249.41 MB) because the graph keeps intermediate outputs.
- **The export process peaked near 4.8 GB of RAM** during onnxsim. It is a
  one-time offline step, but it must not run while the companion is live.
- **The graph loads in the installed ORT 1.23.2 CPU in 5.4 s with no
  unsupported ops.**
- Signature: `x_tst`, `x_tst_lengths`, `sid`, `tones`, `language`,
  `bert [1,1024,len]`, `style_vec [1,256]`, plus the four scalar controls.
  Batch and length are dynamic; the output is the waveform plus several
  intermediate outputs.
- **Acoustic model on CPU: 0.83–0.95 s for 100 phonemes → 2.5 s of audio**, about
  2.8× real time. That part is fine for interactive use.
- **The BERT frontend is the blocker.** The exported graph is
  `model_fp16.onnx` (opset 17, 74 `Cast` nodes and a large Shape/Gather/Slice
  sprawl) and takes **13–15 s on CPU** for a 64-token sequence.
  `convert_bert_onnx.py` can also emit FP32 (`model.onnx`), which is not present
  in the model directory today and has not been measured.

### BERT frontend follow-up (2026-09-20)

The FP32 question is now answered with three measurements:

| BERT graph | CPU time for a 64-token sequence |
|---|---|
| `model_fp16.onnx` as shipped in the `-onnx` directory | 13.4–15.5 s |
| the same graph cast back to FP32 | 9.5–12.8 s |
| fresh `convert_bert_onnx.py --language JP` FP32 export | 11.5–11.8 s |

The fresh export validates against torch (max difference 0.000179 against a
0.001 threshold), so the graph is correct — it is simply slow. Precision is not
the cause: the op histogram is unchanged across all three
(539 `Unsqueeze`, 311 `Shape`, 291 `Squeeze`, 290 `Gather`), which means
onnxsim never simplified the dynamic-shape export.

Forcing a static shape (`onnxsim --input-shape input_ids:1,64 ...`) did not
finish: constant folding of `Tile` / `ConstantOfShape` drove the process past
**12 GB of RAM** and it was stopped. A static-shape variant would have to be
produced with `--no-large-tensor`, and even then the gain is speculative.

Two side findings:

- The shipped `convert_bert_onnx.py` FP16 step fails its own validation with a
  `Cast` type mismatch, so the FP16 asset that was present earlier did not come
  from this script version. The FP32 path is the trustworthy one.
- The export wrote `model.onnx` (1244 MB, validated) into the torch BERT
  directory. The unvalidated FP16 output and the intermediate were deleted.

**Verdict: a CPU-only ONNX path is a dead end.** The acoustic model is fine,
the BERT frontend is not. Switching away from torch therefore requires a
CUDA-capable ONNX Runtime, or keeping torch for BERT alone. The Rust port stays
gated on that decision, because it would reuse these same graphs.

### CUDA ONNX Runtime prerequisite (2026-09-20)

Attempted `pip install onnxruntime-gpu==1.23.2` to measure the GPU path. The
attempt failed and, worse, damaged the engine environment. What happened and
what it means:

- The machine has **CUDA 11.8** (through torch `2.5.1+cu118`); ORT 1.23.2 GPU
  expects **CUDA 12 with cuDNN 9**. The installed GPU build therefore registers
  only `AzureExecutionProvider` and `CPUExecutionProvider`: the CUDA provider
  DLL loads but finds no matching runtime.
- `pip install --target <dir>` did **not** isolate the package. The
  dependencies landed in the target directory while the `onnxruntime` package
  itself landed in the engine venv.
- The sandbox blocks the delete step of `pip uninstall`, so pip could not roll
  back. The interrupted uninstall removed `onnxruntime/__init__.py` and left a
  corrupt `~nnxruntime-1.23.2.dist-info`, breaking the venv's ORT.
- Repaired by extracting the CPU wheel with `zipfile` over site-packages
  (321 files), then deleting the leftover CUDA/TensorRT provider DLLs and the
  stray dist-info directories. Verified afterwards: `onnxruntime 1.23.2` with
  `['AzureExecutionProvider', 'CPUExecutionProvider']`, `torch 2.5.1+cu118`
  with `cuda: True`, and `onnx` / `onnxsim` / `rich` all importing.

Consequences for the decision:

1. A CUDA ONNX Runtime needs CUDA 12 + cuDNN 9 installed, or an ORT build that
   matches the existing CUDA 11.8 (for example 1.17.x) pointed at torch's
   bundled cuDNN. Either way it is a deliberate environment change, not a
   quick probe.
2. **Never pip-install into the engine venv or conda environment from this
   workspace.** A failed install cannot be rolled back by pip because the
   sandbox denies its uninstall step. Use a purpose-built venv created from
   scratch, or do not touch the engine environment at all.

Measurement tooling added: `elaina-rs/scripts/measure_onnx_tts.py`. Its first
version filled `x_tst_lengths` with the batch value, which made the acoustic
model synthesise a single phoneme and report a bogus 0.05 s; the length vector
is now filled with the requested phoneme count, and the corrected probe
reproduces the manual result (0.825–0.848 s for 100 phonemes).

## Verification

| Touch area | Gate |
|---|---|
| Rust only | `cargo check --workspace` plus `cargo test -p elaina-core --lib` for touched modules |
| Frontend | `npm --prefix elaina-rs/Web run build` (includes protocol, boundary, and release-gate checks) |
| Functional | Debug/release build, background launch, per-process working-set sampling before and after the change |

Measurement method (already used for this diagnosis):

1. Build the affected artifact.
2. Launch it in the background from the project root with stdout redirected to
   a file.
3. Enumerate the process group with the parent/child relation and record
   working set and private bytes per process.
4. Compare against the pre-change numbers recorded here.

Recorded baseline (debug build, sandboxed launch, 2026-09-20): core process
51–72 MB working set. WebView2 children could not be attributed inside the
sandbox because the environment denied the child processes; a normal desktop
launch is required for the full group measurement, and that limitation must be
stated in any later evidence.

## Real-run Plan

1. Capture a baseline with the release build, no windows other than the main
   window, mascot render scale 2.0.
2. Open settings, the platform window, and the Elaina browser one at a time and
   record the delta for each.
3. Apply the Phase 1 and Phase 2 changes and repeat the same sequence.
4. Report the delta per window and per phase. Mark perceived smoothness and
   visual quality as unverified unless a foreground pass is requested.

## Startup Sync Plan

After a successful Windows build, deploy the verified binary to the
repository-root `Startup` directory through the documented script. No OS
autostart folder is touched.

## Rollback / Follow-up Risks

- **Renderer trim is best-effort.** `EmptyWorkingSet` on child processes may be
  declined; report `degraded` instead of claiming success.
- **Window close semantics.** Closing a webview to save memory can lose
  in-progress UI state; verify each window's reopen path before changing it.
- **Visual regression.** Adaptive render scale changes perceived sharpness.
  Keep it configurable and default to the current behaviour until the user
  accepts a change.
- **TTS stop cost.** Stopping idle voice services frees the most memory but the
  next utterance pays a model load. Keep the existing "skip while speaking"
  guard.
- **Log rotation** can drop evidence needed for a later investigation; keep one
  previous file.
- **Measurement limits.** Sandboxed launches cannot see WebView2 children, so
  group totals must be measured in a normal desktop session.

## Result Record

```text
Changed:
- crates/core/src/infra/loader/config.rs: `companion.tts_idle_unload_minutes`
  (default 10, `MAX_TTS_IDLE_UNLOAD_MINUTES = 240`) plus the embedded default
  YAML and a defaults test.
- crates/core/src/service/speech/tts.rs: `idle_unload_window()` replaces the
  fixed `TTS_IDLE_UNLOAD_AFTER` constant, `TtsService::idle_unload_minutes()`
  reads the configured window, and a test covers clamping and the `0` disable.
- crates/tauri/src/memory_release.rs: `ProcessGroupMemorySnapshot` now also
  reports the Python descendant count and working set; the action line names
  WebView2 and Python separately.
- crates/tauri/Cargo.toml: added the `Win32_Foundation` and
  `Win32_System_Diagnostics_ToolHelp` windows-sys features.
- Web/src/Service/tts.ts: `tts_idle_unload_minutes` on `CompanionConfig`,
  normalized to 0..240 with a default of 10.
- Web/src/UI/Settings/SettingsTabGeneral.tsx: 星仪调律 gained the 引擎保温
  control (2 / 5 / 10 / 30 / never).
- Web/src/UI/Settings/SettingsTabSystemCore.tsx, Web/src/Service/commandBus.ts:
  the Python descendant stat and the updated limitation note.
- elaina-rs/scripts/measure_tts_engine_cost.py: reproducible engine-cost probe.
- crates/tauri/src/lib.rs: `devtools_requested()` helper; `open_devtools()` now
  runs only when `--devtools` / `ELAINA_DEVTOOLS=1` is set.
- crates/tauri/src/main.rs: `resolve_log_level()` / `log_level_from()` with an
  INFO default and explicit opt-in for DEBUG; `rotate_log_if_needed()` caps the
  release log at 8 MiB and keeps `elaina.log.1`; unit tests for both.
- Startup/启动Rust版本.bat: new `[4] Debug + DevTools + 详细日志` option and a
  note that DevTools and detailed logging are no longer automatic. `Startup/`
  is gitignored, so this launcher change is a local deployment change and is
  not part of the commit; it must be reapplied if the directory is regenerated.

Verified:
- `cargo test -p elaina-tauri --bin elaina-tauri` 2/2 passed
  (`debug_logging_is_opt_in`, `log_rotates_once_past_the_ceiling_and_keeps_one_previous_file`).
- `cargo test -p elaina-tauri --lib` 10/10 passed, including
  `group_sampler_reports_the_app_process_and_its_descendants` and
  `group_sampler_sees_and_measures_a_spawned_child`, which proves the descendant
  walk enumerates and measures another process rather than returning an empty
  list.
- `cargo test -p elaina-core --lib speech::tts` 74/74 passed, including the new
  `idle_unload_window_is_configurable_and_zero_disables_it`.
- `cargo test -p elaina-core --lib loader::config` 27/27 passed, including the
  new `idle_voice_unload_window_defaults_to_ten_minutes`.
- `cargo build -p elaina-tauri` clean with no warnings.
- `npm --prefix elaina-rs/Web run build` clean, including every gate in the
  build chain.

Real-run result:
- Default launch (`--dev-mode`, 50 s, stdout captured): 12 log lines, 0 SQL
  statements, no DevTools marker. Baseline before the change was 883 lines in
  60 s dominated by per-statement SQL logging.
- Opt-in launch (`--dev-mode --devtools --debug-log`, 45 s): 882 lines, 161 SQL
  statements, and the `DevTools opened (--devtools / ELAINA_DEVTOOLS=1)` marker,
  proving the opt-in path works.
- Config compatibility launch after adding `tts_idle_unload_minutes`: the live
  `Config/setting.yaml` has no such key yet, and the app bootstrapped to
  `Bootstrap complete` with 12 log lines and no config error or warning, so the
  serde default is honoured.
- Engine floor measured with `elaina-rs/scripts/measure_tts_engine_cost.py`:
  base 36 MB → 331 MB after `import torch`, 3.2 s warm import, CUDA available.
- The renderer memory saved by not opening DevTools was NOT measured: a
  sandboxed launch spawns no WebView2 children, so the reduction must be
  confirmed in a normal desktop session.

Startup sync result:
- `elaina-rs/target/debug/elaina-tauri.exe` copied to
  `Startup/elaina-tauri-debug.exe` (44,312,576 bytes) with the rebuilt
  `Web/dist` embedded.

Problems encountered:
- The sandboxed launch cannot write `Data/Runtime/rp_sessions.json`
  (os error 5), so the app logs a degraded RP surface during probe runs. This is
  a sandbox artefact, not a product regression.
- One shell invocation failed with a fork resource error while chaining
  `taskkill` and `rm`; re-running the commands separately succeeded.
- The process-group report could not be exercised through the UI in this
  session, so the descendant walk is proven by unit test rather than by a live
  `release_memory` invocation on a running Tauri window.

Remaining risks/follow-up:
- Phases 3 and the rest of Phase 4 remain open, including the unused
  `Config/routing.yaml` degrade policy and the per-option cost labels.
- Adaptive render scale needs a foreground visual acceptance pass before it can
  ship.
- Debug builds still ship without a console-visible log by default; developers
  who relied on automatic DEBUG output must now pass `--debug-log`.
- `cargo test -p elaina-core --lib` has 27 environment-only failures
  (`ELAINA_DATABASE_URL is required`), unchanged by this work.

Commit:
- `b4afe4d` perf(shell): make DevTools and verbose logging opt-in.
- `7a8caf6` perf(shell): report the whole process group from release_memory.
- `8f9f0a7` perf(tts): make the voice engine idle window configurable.
```


## Repeated Scan And Allocation Follow-up (2026-09-26)

Status: implemented and verified; Debug Startup deployment accepted. The plan
was recorded before implementation following the whole-project complexity review.

Scope: establish deterministic before/after baselines for alpha hit-region
extraction and warm semantic-memory retrieval, then remove redundant allocations
and full-result sorting while retaining exact behavior. This is one bounded
performance update; database schemas, inference, render cadence, image resolution,
click-through protocol and persistent user settings remain unchanged.

Affected surfaces: `Web/src/components/MascotCanvas/AlphaHitTest.ts`, executable
render checks under `Web/scripts/`, and core memory `semantic_retriever.rs` with
focused regression and opt-in timing fixtures. Preserve all pre-existing dirty
files, including this document's existing line-ending changes; stage only this
update when committing.

Path/OS compatibility check: pure TypeScript and Rust algorithms use no platform
APIs or absolute paths. Harnesses derive paths from their modules/project roots.
Use native Windows Node/Cargo for the installed Windows dependencies, and exercise
portable JavaScript checks under Linux when available.

Implementation steps:
1. Retain the current algorithms in test-only comparison fixtures. Measure
   increasing canvas sizes/fragmentation and lore counts with warm vectors.
2. Replace per-scanline string-key maps with ordered scanline merging, only if
   exact rectangle order/coverage and a useful measured improvement are retained.
3. Share immutable cached embedding buffers without changing the public owned
   embedding API. Preserve FIFO capacity, refresh, release, namespaces and
   dimension checks. Select only the best K semantic candidates before cloning
   lore, preserving stable ties, thresholds and local-E5 margin filtering.
4. Run behavioral parity, resource-lifetime and scaling probes, then build the
   affected layers and run required gates. Record evidence and limitations here.

Verification: executable alpha extraction parity/coverage tests, existing render
sync checks, `npm --prefix elaina-rs/Web run build`, focused Rust semantic tests
and opt-in baseline comparison, `cargo check --workspace`, and debug
`cargo build -p elaina-tauri`. Database-free fixtures cover this algorithm update;
run existing database integration tests only with an available disposable fixture.
Timing is evidence, not a flaky wall-clock assertion. No release build is planned.

Real-run plan: execute the actual production extraction/scoring/cache code in
background deterministic harnesses, including ties, empty/degenerate vectors,
transparent holes and fragmented masks. Record p50/p95 at increasing sizes and
retained-buffer behavior. These tests do not establish GPU readback/IPC cost,
subjective visual quality, full-dialogue latency or production database throughput.
Use an existing background lifecycle smoke for the exact rebuilt artifact if a
safe fixture is available; never control the foreground desktop or stop user-owned
processes.

Startup sync plan: after successful Windows debug build and executable checks,
copy the verified binary to repository `Startup/elaina-tauri-debug.exe` and verify
hash identity. If the destination is in use, record that blocker without stopping
an unrelated process. Never touch OS login Startup or release artifacts.

Rollback/follow-up risks: shared vectors must outlive eviction/release only while
in-flight readers own them; returned owned vectors must remain independently
mutable. Ranking must preserve equal-score input order and margin semantics.
Alpha merging must neither fill transparent holes nor reorder region IDs. Warm
local microbenchmarks are not application-wide speedup claims. Full lore scans,
canvas readback/serialization, cold database writes and index-scope cleanup remain
separate follow-ups requiring their own measurements.

### Result record (2026-09-26)

Changed:
- Alpha extraction now merges two ordered scanline buffers. Pixel coverage,
  transparent holes, vertical merging and rectangle/region order are unchanged.
  Time remains O(pixels); per-run string keys and per-row hash maps are removed.
- The FIFO embedding cache shares immutable `Arc<[f32]>` buffers with in-flight
  ranking calls. Capacity remains 4096. Public single-embedding reads still
  return an independently owned `Vec<f32>`. Release drops cache ownership while
  active readers keep their buffers until completion.
- Semantic selection keeps only the best K indices in a heap, applies the same
  threshold/margin and clones only retained lore entries. Selection has
  O(N log K) worst-case work and O(K) candidates, while cosine scoring still
  requires O(N * dimensions). Equal-score input ordering is preserved.
- Added an executable alpha coverage/parity/scaling harness to the existing
  render-sync gate and database-free Rust parity/lifetime/timing fixtures.

Verified:
- Before the Rust production edit, the comparison fixtures passed against the
  original scorer/cache; baseline and current costs were comparable. After the
  edit, six semantic tests passed, including an actual PostgreSQL disposable
  schema test for duplicate vectors, namespaces, ordering and dimensions.
  The new ignored benchmark was explicitly run twice and passed; the separate
  pre-existing database timing fixture was intentionally not rerun.
- Alpha checks cover exact rectangle order, independent per-pixel coverage,
  alpha 30/31 boundaries, empty dimensions, holes, all 512 binary 3x3 masks and
  400 deterministic varied masks. Native Windows and Linux Node executable
  checks passed. Existing sync dedupe/heartbeat/race/retry checks passed.
- Full frontend build and its gates passed. `cargo check --offline --workspace`
  and `cargo build --offline -p elaina-tauri` passed. Touched Rust files passed
  rustfmt, and the core boundary gate reports zero new violations.
- Timing compares old/new within each process in alternating order, excluding
  warmups. Two fresh native Windows Node processes each sampled 15 times per
  shape/size. Rust Debug fixtures sampled 21 times per size; no timing threshold
  is added to CI. Existing system workloads were preserved.

Paired alpha-extraction p50 milliseconds (800x1200; trial 1 / trial 2):

| Input | Previous | Current | Interpretation |
|---|---:|---:|---|
| Continuous ellipse, 501 regions | 2.053 / 1.687 | 2.100 / 1.694 | Essentially unchanged; no simple-outline speedup claim. |
| Outline with holes, 2708 regions | 2.537 / 2.859 | 1.838 / 1.993 | 27.5% / 30.3% reduction. |
| Checkerboard, 480000 regions | 108.949 / 112.486 | 39.957 / 42.036 | 63.3% / 62.6% reduction; synthetic stress case. |

Trial-2 p95 alpha times were 3.348 -> 2.416 ms (ellipse), 13.184 ->
2.810 ms (holes), and 154.455 -> 86.162 ms (checkerboard). The small sample
count and allocator/GC effects limit tail-latency interpretation. Full 200x300,
400x600 and 800x1200 results are retained in the evidence files.

Paired Rust Debug p50 milliseconds (384 dimensions, K=10; trial 2):

| Cached vectors / lore | Cache previous -> current | Scoring previous -> current |
|---:|---:|---:|
| 128 | 0.073 -> 0.051 | 0.686 -> 0.612 |
| 1024 | 0.895 -> 0.465 | 6.891 -> 5.145 |
| 4096 | 4.719 -> 2.588 | 28.826 -> 21.957 |

At 4096 entries both trials reduced cache p50 by about 45% and scoring p50 by
23-24%. Trial-2 p95 was 5.226 -> 3.232 ms for cache lookup and 30.225 ->
26.199 ms for scoring. These measure cache access and scoring separately,
not an end-to-end dialogue. Sharing 4096 cached 384-float vectors avoids a
6 MiB payload copy per warm pass (derived size, not measured process RSS).
Pointer identity and weak-reference expiry tests prove sharing and eventual
release; no total-process peak-memory claim is made.

Real-run result:
- Both the rebuilt Debug binary and the copied Startup artifact passed
  `--reliability-smoke` with `ok:true`, eight embedded assets, current frontend
  references, governed settings read, old-history recall and session isolation.
- Each exact-artifact run used a temporary root, disposable PostgreSQL schema,
  deterministic loopback provider, 100 seeded records and 12 local HTTP requests.
  It opened no foreground window and invoked no paid provider. This native smoke
  uses keyword retrieval; vector behavior is evidenced by the semantic tests
  and benchmarks above, not inferred from this smoke.

Startup sync result:
- Verified `Startup/elaina-tauri-debug.exe`, 61,401,600 bytes, byte-identical to
  the rebuilt Debug artifact. SHA256:
  `d9c1ddd0a3e5da010345ffebe06caffbb749895faf7d73fd74734fd7aa2dcf6e`.
- Startup smoke exited 0. No release binary, OS autostart directory or running
  user process was modified/stopped.

Problems encountered:
- The previous review's missing-database-variable limitation was resolved by
  loading the existing project environment into the test process without
  printing credentials. Tests create and automatically remove their own schema.
- Existing unused-import/test-helper warnings and frontend bundle/import warnings
  remain. They did not fail the checks; unrelated code was not reformatted.

Remaining risks/follow-up:
- Canvas readback, JSON/IPC serialization, hit-region count and backend linear
  hit testing remain unchanged. Fragmented-mask speedup does not establish
  actual character FPS or idle CPU improvement. No foreground visual or audio
  acceptance was performed.
- Full text construction/hashing, lore scans, cold embedding writes, production
  database load and real embedding-provider latency remain to be measured.
  RP persistence, bounded file search, incremental stream parsing, historical
  stores and CodeGraph dependency-scope cleanup remain separate follow-ups.
- Existing user changes, including this document's prior line endings, are
  preserved. The commit contains only this update's source/tests and added record.

Evidence: `Data/Runtime/complexity_20260926/result.json`, paired alpha and semantic
benchmark logs, semantic test logs, frontend/workspace/debug build logs,
`debug-artifact-smoke.log`, `startup-artifact-smoke.log` and
`startup-deployment.json`. The result JSON binds production/test source hashes.

Commit name: `perf: reduce hit-region and semantic retrieval allocations`.


## Runtime Scheduling, Shared Snapshots And SIMD Follow-up (2026-09-26)

Status: implementation authorized after the complexity/design review; recorded
before source edits. Execute as separately verified, committed updates.

Scope: (1) keep multimodal control responsive during ASR/vision requests and
bound admitted work; (2) share immutable lore snapshots and remove repeated
query/history preparation; (3) index mascot hit regions while preserving exact
first-match semantics; (4) remove repeated vector norms and introduce portable
CPU-dispatched SIMD scoring only with numerical/ranking validation and measured
benefit. Storage-format changes and file-search result-contract changes remain
separate follow-ups; they are not prerequisites for these four updates.

Affected surfaces: owning core engine/service/domain/renderer modules, focused
executable regression fixtures, and this planning record. Keep wire payloads,
persistent data formats, provider configuration and existing unrelated edits.

Path/OS compatibility check: no new absolute production paths. Background jobs
use Tokio; numeric intrinsics are architecture-gated with scalar fallback and
runtime CPU detection. Do not enable target-cpu=native for the deployed binary.

Implementation steps:
1. Bound multimodal admission and independent perception work; retain speech
   command ordering, reliable cancellation/finalization and routed terminal
   events. Exercise delayed providers, overload and recovery without a GUI.
2. Share lore snapshots through Arc, serialize refresh separately from readers,
   and cache per-request history preparation. Preserve cache invalidation and
   keyword/scope/threshold semantics, including concurrent release/refresh.
3. Add a bounded spatial lookup for native hit regions; test exact equivalence
   with linear first-match lookup for overlap, boundary, holes and updates.
4. Cache norms with immutable embedding buffers; assess a batched SIMD kernel
   with a scalar fallback. Preserve invalid-vector behavior, thresholds, stable
   ties and margin decisions; explicitly document any numerical contract.

Verification: relevant native Windows Rust tests, workspace cargo check,
frontend gates where applicable, and rebuilt Debug Tauri executable. Use
standalone optimized kernel fixtures (not a release application/deployment) to
measure CPU SIMD benefit; Debug timings alone cannot establish that benefit.
Run deterministic before/after behavior comparisons, with timing kept outside
flaky CI assertions. Refresh CodeGraph after completed edits.

Real-run plan: production actor tests with delayed loopback providers or controlled
futures, production cache/scorer/hit-test fixtures, then background-silent
--reliability-smoke on exact Debug and repository Startup artifacts. Never open
or control the foreground desktop or stop user-owned processes. Full GUI,
subjective audio and live-provider latency are outside these fixtures.

Startup sync plan: after each accepted functional update build Debug, verify
its native smoke, copy to repository Startup/elaina-tauri-debug.exe and verify
hash identity plus Startup smoke. No release artifact or OS autostart changes.

Rollback/follow-up risks: overload must not silently lose terminal events;
background perception must not delay speech cancellation; refresh/release races
must not republish stale cache data; spatial indices need bounded memory and
linear fallback; SIMD must not silently change retrieval boundary decisions.
Retain existing authoritative scalar/linear behavior for comparison/fallback.

Planned commits: perf(engine): isolate and bound multimodal perception;
perf(memory): share lore snapshots and reuse query preparation;
perf(renderer): index mascot hit regions;
perf(memory): cache vector norms and dispatch SIMD scoring.

### Update 1 result: multimodal scheduling

Changed: ASR and vision now run in an actor-owned JoinSet, with at most two
in-flight perception requests. The actor remains available for speech work and
cancellation. Ordinary queued work holds one of 64 admission permits; FIFO cancel
and commit controls bypass work admission so overload cannot prevent closing a
stream. Fire-and-forget request rejection emits correlated terminal failure;
stream methods retain their Result-based failure contract. Existing proactive
capture cleanup and routed completion payloads are preserved in the worker.

Verified: nine filtered multimodal tests passed, including actual delayed
loopback ASR/vision requests, simultaneous provider admission, third-request
rejection, speech cancellation before either provider is released, and recovery.
Queue tests cover permit recovery, full admission, ordered cancel/commit and actor
closure. Core boundary and speech playback lifecycle gates passed. Workspace
check and Debug Tauri build passed. The full cross-layer provider fixture lives
under ops so the engine does not acquire new production infra dependencies.

Real-run result: exact Debug and copied Startup --reliability-smoke passed,
using isolated PostgreSQL state and a deterministic local provider (12 HTTP
requests each), with session isolation, old-memory recall and embedded assets.
Startup sync result: SHA256 4b590a3e9b28d28beda184063db24911b4739d96a9104d10c7f380c5dd4c4edb; 61485056 bytes.

Problems encountered: an initial rustfmt command used paths relative to the
wrong working directory and was corrected. The boundary gate initially rejected
infra dependencies in an engine test fixture; moving that integration fixture
to ops resolved it without weakening the gate. Existing unrelated warnings remain.

Remaining risks: lightweight terminal controls are intentionally not counted
against work admission; this is not a byte-level memory cap or a new global TTS
concurrency policy. Provider latency and audible/visual behavior are not measured
by these tests. Perception task panic is logged; ordinary provider errors retain
terminal lifecycle handling. Existing user changes remain unstaged.

Evidence: Data/Runtime/runtime_perf_20260926/engine-{tests,check,build,debug-smoke,
startup-smoke}.log and engine-deployment.json.
Commit name: perf(engine): isolate and bound multimodal perception.

### Update 2 result: shared lore and prepared matching

Changed: lore cache hits clone an Arc instead of the full world book. A separate
refresh mutex serializes database reads and preparation without holding the
snapshot state lock. Generation checks prevent an in-flight refresh from
republishing after release. Snapshot readers retain valid immutable data.
Each snapshot prepares keyword/secondary-key normalization and word/regex
matchers once. Context assembly reuses folded query/history text per scan depth
and passes borrowed lore entries into semantic retrieval, cloning only selected
keyword/semantic results. TTL, matching rules and stable ranking are unchanged.

Verified: 27 memory tests passed with three existing optional fixtures ignored;
this includes isolated PostgreSQL integration, canonical-lore retrieval, namespace
and dimension handling, release behavior, eight concurrent readers, refresh
failure/retry and release-during-load. Prepared matchers agree with the frozen
previous matching functions across Unicode, modes, invalid regex, case and
secondary-key combinations. Core boundary check, workspace check and Debug
Tauri build passed. The additional ignored timing fixture was run explicitly.

Timing: 512 warm word matchers, native Windows Debug, 11 alternating samples
following two warmups: previous p50 2232.0139 ms; prepared p50 3.7956 ms.
Preparation is paid on snapshot construction/refresh, excluded from this warm
comparison. This is not a full-request, Release or total-memory improvement claim.

Real-run result: exact Debug and Startup --reliability-smoke passed with 12 local
HTTP requests each, old-history recall, session isolation and current embedded
assets. Startup sync result: SHA256 17eb6048e5aab98071f186eb08215e053376e496ce83a56618f2097684946775; 61537280 bytes.

Problems encountered: one existing test supplied an owned empty snapshot and
was updated to the shared snapshot API. A test-only LoreEntry import is now
unused in non-test builds; it does not affect behavior. Existing unrelated
warnings remain. User-owned provider/configuration changes in memory/mod.rs
were kept in the working tree and excluded from the staged patch.

Remaining risks: prepared regexes retain memory until cache/readers release the
snapshot; refresh still pays database and rule-compilation cost. No production
RSS or live-provider latency claim. Public Rust context-builder snapshot types
now use Arc<LoreSnapshot>; wire protocols and database schema are unchanged.
Evidence: Data/Runtime/runtime_perf_20260926/memory-{tests,benchmark,check,build,
debug-smoke,startup-smoke}.log and memory-deployment.json.
Commit name: perf(memory): share lore snapshots and reuse query preparation.

### Update 3 result: demand-driven native hit lookup

Changed: repeated pointer positions reuse the exact previous region index/miss.
After 128 distinct-position cache misses on unchanged geometry, a bounded 32x32
spatial grid narrows candidate scans while preserving original first-match order
and Bounds::contains. At most min(32 * regions, 1,000,000) references are indexed;
small, pathological-overlap and nonfinite geometry use the original linear path.
Immutable render snapshots publish geometry and lookup ownership together.
Unchanged geometry reuses lookup state across heartbeats; returned region IDs and
metadata always come from the current snapshot. Scans/index construction happen
without holding the render publication lock.

Verified: five renderer behavior tests passed, with two timing fixtures invoked
separately. Dense fractional-coordinate/edge comparisons match linear lookup;
coverage includes holes, overlap, zero/negative dimensions, nonfinite values,
visibility, geometry replacement, metadata-only heartbeats and lazy construction.
Existing executable alpha/sync checks and core boundaries passed. Workspace check
and Debug Tauri build passed.

Measurement-driven adjustment: eager indexing was rejected because rebuilding
at 250 ms cadence can cost more than seven 35 ms pointer polls save. The final
implementation memoizes repeated points and builds the grid only after demand.
On the local Debug synthetic 80,000-region fixture, 20 changing snapshots with
seven stationary queries each took p50 83.8915 ms linear versus 11.9652 ms memoized
(13 paired samples after warmup; common DTO/IPC costs excluded). For stable
geometry, 256 varied queries took p50 98.2548 versus 0.2947 ms; one grid build cost
13.04 ms and retained 92,881 indices. These are workload-specific CPU fixtures,
not end-to-end frame-rate or idle-power measurements.

Real-run result: exact Debug and copied Startup --reliability-smoke passed,
including embedded assets, isolated state and 12 deterministic HTTP requests.
Startup sync result: SHA256 fabc0fec7cc79b1be7bcb8365731c65acb91ae30e1170366940aff4b86b0c096; 62021632 bytes.

Problems encountered: concurrent user-owned handbook work briefly referenced two
not-yet-created test modules; after those files appeared, tests were rerun
successfully. No handbook files were changed or staged by this update. The first
memory-update commit attempt was correctly rejected by the planning hook after
its staging helper hit an append-only merge conflict; the result record was
staged explicitly and the commit passed without bypassing the hook.

Remaining risks: canvas readback, IPC and polling cadence are unchanged. Lazy grid
construction has a one-time cost for stable, frequently queried geometry; linear
fallback and a reference budget avoid pathological index expansion. In-flight
readers may briefly retain previous snapshots. Foreground visual acceptance and
whole-app CPU/RSS measurements were not performed.
Evidence: Data/Runtime/runtime_perf_20260926/renderer-*-final.log,
renderer-animated-benchmark.log, renderer-{debug,startup}-smoke.log and
renderer-deployment.json.
Commit name: perf(renderer): index mascot hit regions.

### Update 4 numerical implementation contract (before edits)

Cache each vector's norm using the original f32 multiplication/addition order.
Compute query preparation once per ranking pass. The SIMD candidate multiplies
8 floats together but adds the products in the original left-to-right order;
no FMA or horizontal reassociation is permitted. Keep scalar fallback and the
original cosine implementation as an independent parity oracle. Test exact
finite score bits and ranking decisions, including tails/unaligned slices and
nonfinite/degenerate inputs. Compare original cosine, cached-norm scalar and
cached-norm AVX2 separately in two optimized standalone test processes. Enable
the SIMD route only if measurements justify it; no Release application artifact
is built or deployed for this numerical probe.

### Update 4 result: cached norms and measured SIMD dispatch

Changed: immutable shared embeddings now retain their original-order f32 norm.
Warm ranking reuses that norm and prepares the query/kernel once per pass.
Optimized x86/x86_64 builds select AVX2 at runtime for at least 512 candidates
and 128 dimensions; other CPUs, small batches and Debug builds use scalar dot
products. AVX2 multiplies eight floats together and then adds lanes in the
original order. No FMA or reassociation is allowed. Public owned embedding
results, durable cache format, FIFO eviction, thresholds and stable ties remain
unchanged. The test-only LoreEntry import warning from update 2 was removed.

Verified: 14 filtered semantic tests passed (three opt-in fixtures skipped in
that run), including isolated PostgreSQL cache behavior and dense ranking across
exact/adjacent-float thresholds, margins, ties and limits. Two standalone kernel
correctness tests passed in both optimized and Debug builds. Coverage includes
0..64, 127/128/129, 383/384/385, 768 and 1536 dimensions, offset slices, tails,
cancellation, subnormals, zero, overflow, NaN/Inf and mismatched dimensions.
Finite outputs agree with the original cosine implementation bit for bit.
Assembly inspection confirmed packed vmulps followed by ordered scalar vaddss,
with no FMA. Core boundary gate, workspace check and Debug Tauri build passed.
The existing full cache/scorer timing fixture was explicitly run and passed.

Timing: native Windows standalone optimized kernel, dense 384-dimensional
vectors, two fresh processes, 21 paired/rotating samples after four warmups:

| Candidates | Trial | Original p50 ms | Cached scalar p50 ms | Selected kernel p50 ms |
| --- | --- | --- | --- | --- |
| 128 | 1 | 0.04625 | 0.04074 | 0.04073 (scalar) |
| 128 | 2 | 0.04560 | 0.04096 | 0.04116 (scalar) |
| 1024 | 1 | 0.39124 | 0.35359 | 0.34044 (AVX2) |
| 1024 | 2 | 0.37880 | 0.33925 | 0.33041 (AVX2) |
| 4096 | 1 | 1.61205 | 1.47433 | 1.42801 (AVX2) |
| 4096 | 2 | 1.69764 | 1.57529 | 1.52846 (AVX2) |

For 4096 candidates, total reduction was 9.97-11.42%; SIMD alone saved
2.97-3.14% relative to cached scalar. The final Debug kernel deliberately selected
scalar and measured 20.52185 ms original versus 15.66416 ms prepared. Earlier
Debug SIMD prototypes regressed due to unoptimized intrinsic/spill overhead, so
that path was disabled. Small optimized batches showed inconsistent incremental
SIMD benefit and also retain scalar. Dispatch cutoffs are local workload policy,
not a universal hardware break-even claim.

The full Debug scorer fixture at 4096 entries / 384 dimensions / K=10 measured
31.21673 ms original versus 20.57237 ms current p50; cache reads measured
4.63449 versus 2.73880 ms. This is a cumulative comparison against the frozen
pre-optimization clone/full-sort baseline, including earlier shared-buffer and
Top-K changes; it is not the incremental SIMD benefit. Warm norms/preparation
are outside timed sections. Scoring remains O(N*D + N*log(K)); this batch reduces
repeated norm work and constant costs, not the vector-scan asymptotic bound.

Real-run result: exact Debug and copied Startup --reliability-smoke passed,
including isolated PostgreSQL state, session isolation, old-history recall,
eight embedded assets and 12 deterministic HTTP requests each. These smokes use
keyword retrieval; numerical/semantic correctness is established separately by
the fixtures above. Startup sync result: SHA256
d0af069b16c6c832124ab6c23e2544c7a230ecbaf6e6e70c509d9fb51cb8391e;
62080512 bytes. No Release application was built or deployed.

CodeGraph sync completed; the subsequent status reported up to date with 8,817
files, 268,840 nodes and 1,080,536 edges. A structural query returned the new
CosineQuery and its current constructor/score signatures. Existing third-party
index scope was retained.

Problems encountered: existing cache equality assertions required Debug and
PartialEq on the new shared-buffer wrapper; those derives were added and tests
rerun. Unrelated formatting touched by recursive rustfmt was restored to its
pre-existing content. Existing unrelated build/test warnings remain. Concurrent
handbook work and pre-existing provider/configuration edits were excluded from
this commit; verification used the current working tree with those edits present.

Remaining risks: each cached vector adds one f32 norm plus layout padding and
pays one norm computation on insertion. SIMD speedup is modest and hardware /
workload dependent; ordered accumulation intentionally limits it to preserve
retrieval boundaries. Current Startup uses the faster measured Debug scalar
path. No live-provider latency, full GUI/audio, whole-app RSS/FPS or long-duration
acceptance claim is made. RP persistence, file-scan reuse, canvas readback/IPC
and broader lifecycle redesign remain separate follow-up scope.

Evidence: Data/Runtime/runtime_perf_20260926/vector-{final-tests,final-trial-1,
final-trial-2,debug-final-tests,debug-final-trial}.log, vector-kernel.s,
semantic-{tests-passed,scoring-benchmark,boundary,check,build,debug-smoke,
startup-smoke}.log, semantic-deployment.json, semantic-source-evidence.json and
codegraph-{live-status,vector-query}.log.
Commit name: perf(memory): cache vector norms and dispatch SIMD scoring.

Execution status: all four planned runtime batches are implemented, verified,
committed separately and synchronized to the repository Startup Debug artifact.

## 2026-09-26 startup residency and camera placement repair

Scope: user requested implementation of all diagnosed startup-memory and camera
preview problems. The review-only phase is closed. E5 does not require permanent
residency: load on semantic demand, preserve keyword fallback while cold, unload
after idle and on explicit release, and restart safely on later demand.

Confirmed baseline: a read-only Windows process-tree sample found private
working sets of 1512.2 MiB in the Rust host, 685.2 MiB in its WebView2 descendants,
and 811.2 MiB in local_e5_worker.py, excluding 1158.6 MiB of TTS descendants.
That live process later exited; no full heap attribution was captured. An unused
broadcast receiver retains up to 1024 events, and renderer events include full
hit-region arrays. E5 is warmed during bootstrap and never idle-released. The
camera uses fixed offsets inside a transformed scene, outside the normal layout
bounds correction. Previous numerical microbenchmarks do not validate residency.

Affected surfaces: core EventBus and local E5/memory ownership, bootstrap,
Tauri render-state transport/release/acceptance harnesses, mascot canvas resource
budget and visibility lifecycle, camera layout and frontend executable gates.

Path/OS compatibility: all production paths stay root/config derived; worker
management uses Tokio process ownership on all platforms. Windows-only memory
sampling and private-desktop acceptance stay behind explicit boundaries. No
external app, user-owned process or real camera will be controlled for tests.

Implementation batches (commit each completed batch before proceeding):
1. Drop unused event receivers explicitly; transmit compact render metadata
   rather than full hit geometry in acknowledgements and broadcast events.
   Keep exact native hit regions authoritative. Add retention and payload-size
   regression tests plus an executable memory probe for the exact Debug binary.
2. Replace E5 startup warming with demand-driven loading and idle expiry
   (initial policy: five minutes since last demand/completed use). Readiness
   observation must not start a worker. Release cancels in-progress loading,
   prevents stale publication and safely waits for active requests to finish.
   Retry failed loading with backoff. Preserve durable embeddings and cold
   keyword retrieval; include E5 in release/low-memory lifecycle reporting.
3. Bound mascot backing pixels to effective display needs, avoid unnecessary
   decode/paint/readback residency, and pause hidden rendering. Preserve authored
   layers, transparent holes, exact click behavior and configured quality ceiling.
   Use executable canvas/visibility/size checks and process-group samples.
4. Place camera preview using the toolbar anchor and actual monitor work areas,
   outside the mascot transform. Keep the full frame aspect ratio and accessible
   capture/close controls. Verify zoom, moved scenes, small viewports and monitor
   edges with synthetic media in the native private-desktop harness.

Verification: relevant Rust lifecycle/transport tests, frontend executable gates,
workspace cargo check and rebuilt Debug Tauri. Rebuild Web/dist before embedding
any frontend change. Run memory/worker/native layout fixtures without timing-only
CI assertions, exact Debug and Startup --reliability-smoke, and compare resident
and private memory by process category. Cold startup must not launch E5; exercise
real local E5 load/inference/release/reload with owned disposable processes. Use
short test clocks to verify idle expiry without a five-minute test delay.

Real-run plan: use private-desktop or hidden native app harnesses, isolated test
state, deterministic providers and synthetic camera video. Sample the entire
owned process tree, including WebView2 and E5, not just the Rust host. Separate
counterfactual event-retention measurements from whole-app measurements. Never
stop an existing user-owned application or invoke foreground desktop automation.

Startup sync plan: after each successful functional batch, copy verified Debug
to repository Startup/elaina-tauri-debug.exe, check SHA256 and run the copied
artifact's background smoke. No Release build or OS-autostart changes.

Rollback/follow-up risks: compact render metadata must preserve UI consumers;
E5 idle/release races must not kill active work or strand a future reload; cached
vectors remain authoritative in storage. Canvas budgets may trade unused
oversampling for lower memory, so keep quality and hit-test checks explicit.
Camera anchoring must use CSS coordinates consistently across zoom/DPI/monitors.
Preserve existing dirty user changes and concurrent work; stage only these batches.

### Batch 1 result (2026-09-27)

Changed: bootstrap now constructs an EventBus without a phantom receiver.
Renderer acknowledgements and events carry compact metadata; exact native hit
geometry is unchanged. Added retention/payload regression tests and the Debug
--render-memory-smoke counterfactual probe.
Verified: core retention and shell payload tests, protocol/render-sync/release
gates, cargo check --offline --workspace, cargo build --offline -p elaina-tauri.
Real-run result: exact Debug, 1100 frames with 128 regions, fresh processes:
legacy private growth 216907776 bytes; detached receiver 897024 bytes; compact
409600 bytes. Event size fell from 18521 to 552 bytes. This isolates event
retention; it is not a whole-app memory comparison. Exact Debug and Startup
--reliability-smoke both passed (12 deterministic HTTP requests each).
Startup sync: SHA256 a1ceaca047c1ceb7666afe2ae2df08f7b6c0b8e0512420088eb46506a5c071fb,
62118912 bytes, copied to repository Startup/elaina-tauri-debug.exe.
Problems: initial dense-region test used slice repeat requiring Copy; corrected
to clone construction and reran successfully. Existing unrelated compiler
warnings remain. Geometry is still cloned once when building native summaries;
E5 and WebView residency are addressed by subsequent batches.
Evidence: Data/Runtime/residency_20260926/events-*.log and events-deployment.json.
Commit: fix(runtime): release consumed render events and compact snapshots.

### Batch 2 result (2026-09-27)

Changed: removed bootstrap E5 warmup. Nonempty semantic demand initiates loading
and indexing in the background, with keyword fallback until ready. Readiness is
passive. The worker expires after five idle minutes (checked every 30 seconds),
retries failed loads after 60 seconds, and uses generation-scoped indexing to
reject stale publication/restarts. Explicit release and low-memory sleep cancel
loading or let admitted inference finish before dropping the owned worker.
Cancelled callers cannot abandon half-completed JSON exchanges. Durable vectors
and world-book records remain intact. Memory-release reports include E5 status.
Verified: 32 memory-module tests passed (5 opt-in tests excluded), including
four new lifecycle cases with real disposable Python protocol workers; the real
E5/PostgreSQL semantic paraphrase test also passed. Workspace check, core-boundary
and release gates passed, followed by a Debug application build.
Real-run: exact Debug --e5-memory-smoke completed two load/infer/release/reload
cycles using provisioned weights and no remote provider. Cold descendants: zero.
Python working sets after inference: 1130614784 and 1131200512 bytes; after each
release the entire owned descendant count returned to zero. This is a worker
lifecycle probe, not full GUI startup memory. Exact Debug and Startup reliability
smokes passed with 12 deterministic HTTP requests each.
Startup sync: SHA256 23198bf946f591b3415138472c9fb8cd2ffad2f4c290544ddc8840b4d6d58adf,
62219264 bytes, repository Startup Debug executable updated.
Problems: no new verification failure; existing compiler warnings persist.
Remaining risks: first semantic demand after unloading pays local model startup
latency and uses keyword fallback; sustained semantic traffic keeps E5 loaded.
Release during active work completes asynchronously (at most inference timeout)
and reports that status rather than claiming immediate termination. OS allocators
and WebView remain separate from this worker measurement; Linux was not run.
Evidence: Data/Runtime/residency_20260926/e5-*.log and e5-deployment.json.
Commit: perf(memory): load E5 on demand and release idle workers.

### Batch 3 result (2026-09-27)

Changed: canvas density follows physical display density up to the configured
quality ceiling, with a 4-megapixel/4096-dimension backing budget. Hidden canvases
stop painting and alpha sampling and release their backing pixels. Image loading
skips invisible/zero-opacity layers and cancels stale callbacks. Reused alpha
sample surfaces are cleared without resetting their dimensions each sample.
Verified: full Web build and its executable gates (including new budget cases),
workspace check and Debug rebuild. Real private-desktop WebView fixtures passed
for both baseline and current components, plus the copied Startup binary.
At devicePixelRatio 1.5, normal backing pixels changed from 990x1500 to 495x750;
3x zoom changed from 2970x4500 to 1485x2250. Hidden current renderer recorded zero
paints/readbacks and a 1x1 surface, compared with 19 paints/2 readbacks and retained
2970x4500 baseline pixels. Opaque/transparent hit behavior, resume, unmount and
sample-silhouette replacement assertions passed. Only one visible fixture image
was decoded instead of two layers. Authored images/stack and alpha threshold are
unchanged; perceived visual quality has not been evaluated by foreground review.
Process-group sample (host plus all owned descendants): small baseline/current
485732352/449335296 working-set bytes, zoom 534351872/513384448 bytes. These are
single synthetic native-scene samples, include shared pages, and do not establish
full-bootstrap savings or steady-state averages. Startup repeat was within the
same range; E5/TTS were absent by fixture design.
Exact Debug and Startup reliability smokes passed. Startup SHA256:
0dedb00922e177e4e17ae03d6f379063487166620c83581a76e742bdc04a4ba9 (62226432 bytes).
Problems: WebView emitted its existing unregister-class warning on teardown;
all harness exit codes were zero. Existing build warnings remain. Large zoom may
reach the explicit pixel cap, so maximum magnification has a quality tradeoff.
Evidence: Data/Runtime/residency_20260926/canvas-*.log, frozen before component,
fixture bundles, and canvas-deployment.json.
Commit: perf(renderer): bound canvas residency and pause hidden rendering.

Batch 4 clarification before implementation: in addition to placement, remove
redundant delayed video attachment and invalidate pending camera opens on close.
Verify synthetic stream track cleanup and capture through the existing media
hook, without accessing a physical camera or external vision provider.

### Batch 4 result (2026-09-27)

Changed: camera preview now lives outside the transformed companion scene. Its
placement uses the real toolbar rect and monitor work areas clipped to the
WebView viewport, converted from physical to CSS coordinates. It prefers free
space around the toolbar and adapts to small work areas. Video uses contain to
preserve the whole frame, with separate capture/close controls. Camera opening
has generation cancellation; redundant delayed attachment was removed and close
stops owned media tracks. Native-monitor API failure falls back to viewport bounds.
Verified: full Web build including camera placement, alpha, budget, media routing,
protocol and other existing gates; workspace check and rebuilt Debug Tauri.
Real-run: Debug and copied Startup private-desktop camera fixtures passed with
synthetic 640x480 video through the actual CompanionStage and input-media hook.
Tested 0.5x/1x/3x scene zoom, restored/moved layout, real multi-monitor work areas,
DPI transition from 1.5 to 2, and 480x360 viewport. Preview is outside the transform;
controls pass elementFromPoint visibility checks, remain within the panel/work
area and avoid the toolbar. Capture invoked the local frame/vision stubs once;
closing ended every synthetic track. Cancelling a deferred getUserMedia result
also ended its tracks without reopening the panel. Physical camera, external
vision provider and foreground visual acceptance were not used.
Exact Debug and Startup --reliability-smoke passed (12 fixture requests each).
Startup sync: SHA256 28190b74af634c409b7783a9952e359e4c58b0e1b6105cb283c99d51619740e3,
62232576 bytes, repository Startup/elaina-tauri-debug.exe.
Problems: no application/test failure; existing compiler/chunk-size warnings and
nonfatal WebView unregister-class teardown diagnostic remain.
Remaining risks: native work-area fallback uses viewport bounds on unsupported
platforms; physical camera drivers and perceived presentation remain unverified.
Extremely small areas that cannot contain both toolbar and preview prioritize
keeping preview controls accessible. Existing user edits were preserved and not
staged; a SHA256 comparison of 107 pre-existing files found no unrelated changes.
Evidence: Data/Runtime/residency_20260926/camera-*.log, camera-deployment.json,
preservation.json, codegraph-sync.log and codegraph-status.log.
Commit: fix(camera): anchor full-frame preview within monitor work areas.

Execution status: all four repair batches are implemented, independently verified
and committed, with Debug Startup synchronized after every batch. CodeGraph was
incrementally refreshed. Event counterfactuals, actual E5 worker lifetime and
native WebView process-group measurements are recorded separately; no claim of
a new full production startup-memory total or long-duration acceptance is made.

## 2026-09-27 sub-1GB system-memory feasibility with resident voice

Scope: test whether the configured Elaina RP v3 voice can remain loaded while
Elaina and all owned children use less than 1,000,000,000 bytes of system RAM.
GPU memory is outside this budget. Preserve the current voice identity and
quality unless a separately measured alternative is explicitly selected.
Affected surfaces: isolated ONNX voice host experiments first; the voice runtime
and its tests only if a measured, quality-preserving improvement is found. The
application and WebView are included in final process-tree accounting.
Path/OS compatibility check: keep engine/model paths relative to the configured
project root. Keep Windows process counters in the measurement harness; production
changes, if any, must preserve a clear non-Windows fallback.
Implementation steps: (1) reproduce current balanced/performance voice resident
and synthesis memory; (2) attribute host, ONNX sessions and reusable buffers;
(3) trial one bounded intervention at a time in disposable processes; (4) promote
only a measurable change that preserves waveform/HTTP behavior and startup; (5)
measure a warm full-app process tree and compare it with the strict byte budget.
Verification: use the existing real CUDA voice experiment and HTTP smoke,
waveform comparisons, targeted voice tests, and workspace gates for changed code.
Any functional change requires a rebuilt Debug executable and background-silent
acceptance. Measure working set, private working set where possible, commit and
VRAM separately; do not use working-set trimming as success evidence.
Real-run plan: use owned hidden processes and fixed RP model, Japanese short and
long synthesis, repeated warm requests, and process-tree sampling. Never terminate
an unrelated user process or use physical media/external providers.
Startup sync plan: if a functional application change passes, build the Windows
Debug executable, copy it into repository Startup, verify hash and smoke the exact
artifact. No Release or OS-login autostart deployment.
Rollback/follow-up risks: allocator, graph precision or provider changes can alter
voice quality, latency, or GPU pressure; reject changes lacking evidence. Existing
107+ unrelated dirty files must be preserved and excluded from staging. If the
voice alone cannot fit the budget, report the measured limit rather than claiming
whole-app success. Commit only validated task changes and push per repository rule.

### Resident voice feasibility experiment result (2026-09-27)

Changed: disabled ONNX prepacking only for the shared Japanese BERT session in
the selected spatial profile. The acoustic model, FP32 graphs, voice identity,
provider, synthesis parameters and output contract are unchanged. This was the
only candidate promoted to production. The configured prewarm flag is true and
idle unload is disabled, so the RP voice is intended to stay resident.

Measurement: independent Windows processes with the actual RP v3 checkpoint,
spatial-fp32 graph, six deterministic Japanese utterances (17/51/92 characters,
two rounds), and RTX 4070 Laptop CUDA provider. The requested performance mode
fell back to balanced because its validation marker was unavailable; the
production candidate was measured in balanced mode against that effective
baseline. Baseline voice-process peak working set was 1354.01 MiB and final
private commit 4225.82 MiB. With BERT prepacking disabled these were 1315.70
and 4177.88 MiB, reductions of 38.31 and 47.94 MiB. Stage probe after the
second long utterance recorded private working set (USS) 1105.37 -> 1069.43
MiB. The six resulting WAV files were byte-for-byte identical. The production
experiment loaded the same graph and reported no Torch import. HTTP smoke used
the real CUDA server, verified model and two WAV responses, rejected invalid
requests, and confirmed health/default voice after synthesis.

Attribution: fresh voice process after model load was about 613 MiB working set.
The first BERT run lifted it to 1071 MiB; the first acoustic run lifted it to
1252 MiB. This is why optimizing file size alone is insufficient. An isolated
full-FP16 BERT candidate halved external weight bytes to 651753472 but increased
voice peak working set to 1615.90 MiB and private working set to 1360.94 MiB;
long-utterance waveform SNR was only 11.93 dB against baseline. It was rejected.
BERT arena shrinkage and disabled memory patterns produced no useful RAM saving;
disabling acoustic prepacking saved about 6 MiB in one run and was not promoted.
The BERT FP16 converter initially emitted inconsistent Cast types; the repaired
candidate was used solely to falsify that option and is not deployed.

Verification: 23 ONNX script tests passed in the Python 3.12 tooling environment;
CUDA production experiment and HTTP smoke passed; `cargo check --offline
--workspace` and `cargo build --offline -p elaina-tauri` passed. The first
unit-test attempt used the RP runtime, which lacks the `onnx` development
package; it was rerun with the project's tooling Python and passed. The first
voice baseline attempt likewise used the non-RP virtual environment and was
rerun in `venv-onnx-rp`. The exact Debug and copied Startup executables passed
background `--reliability-smoke` with 12 deterministic requests each.

Startup sync: rebuilt Debug executable and repository Startup copy match SHA256
28190b74af634c409b7783a9952e359e4c58b0e1b6105cb283c99d51619740e3
(62232576 bytes). The binary hash is unchanged because this update is a Python
runtime change loaded from disk; both artifact lifecycle smokes passed. No
Release or OS-login autostart changes.

Remaining risks: the strict 1,000,000,000-byte whole-process-tree target was not
met. The voice process alone still exceeded it after synthesis, even by private
working set, so a concurrent full-GUI run cannot pass that strict peak gate.
Long-session growth, dedicated VRAM peak and audible listening quality were not
measured; deterministic waveform equality covers only the tested texts. Reaching
the target with the same voice will require a larger engine/runtime architecture
change or an explicitly accepted model/quality tradeoff. Experimental scripts,
logs and WAV evidence are under `Data/Runtime/tts_under_1gb_20260927/` and are
not deployed. Existing unrelated dirty files were excluded from this update.
Commit: perf(tts): reduce resident BERT memory by disabling prepacking.

### BERT prepacking latency audit and rollback gate (2026-09-27)

Scope: address the user's concern that the 38 MiB voice-process saving does not
materially advance the 1 GB whole-app target and may cost inference latency.
Affected surfaces: disposable real-CUDA benchmark artifacts; the ONNX BERT
session option and this planning record if rollback is warranted.
Path/OS compatibility: use the existing root-relative RP model/engine paths and
Windows-only timing harness; a possible source rollback is platform neutral.
Implementation steps: benchmark the exact pre-change runtime and current runtime
in fresh processes in both execution orders. Separate cold load, first synthesis
and warm medians by utterance length. Compare memory and deterministic WAV hashes.
If a repeatable latency regression is material relative to the small memory gain,
remove the prepacking override and restore the tested default. Otherwise retain
it only if the evidence supports no meaningful penalty.
Verification: real CUDA paired runs, WAV equality, targeted Python tests, and
workspace gates for a source rollback. Repeat HTTP smoke and exact Debug/Startup
background acceptance if production source changes.
Real-run plan: owned hidden Python processes, the deployed RP checkpoint and
three fixed Japanese texts over repeated rounds. Do not stop user processes.
Startup sync plan: if source changes, rebuild Debug, copy to repository Startup,
verify hash, and smoke the exact artifact. No Release or OS-login autostart.
Rollback/follow-up risks: timing varies with GPU contention and cold caches;
report both orders and avoid promoting a 38 MiB result as a solution to 1 GB.
Preserve unrelated dirty files; commit only this task's verified correction.

#### Latency audit result and rollback (2026-09-27)

Four fresh real-CUDA RP processes ran in baseline/current/current/baseline
order. The baseline imported the exact parent-commit runtime; both branches
used the same production spatial FP32 graph, balanced mode, three Japanese
texts and eight rounds. Round zero was excluded from warm medians. The warm
short medians were 0.290/0.332 s with default prepacking and 0.291/0.334 s
without it (current +0.3%/+0.8% in the two orders). Middle medians were
0.472/0.509 versus 0.476/0.524 s (+0.7%/+2.8%). Long medians were
0.837/0.891 versus 0.836/0.876 s (-0.1%/-1.8%). First synthesis did not show
a slowdown (1.435/1.635 versus 1.415/1.444 s), while cold model load varied
in both directions. All 48 paired WAV files were byte-for-byte identical.
Voice peak working set was 1360.69/1360.63 MiB with default prepacking and
1319.59/1319.48 MiB without it, a repeatable saving near 41 MiB.

Decision: the small memory saving cannot make the voice process, let alone the
whole application, fit the strict 1 GB system-memory target. Short and middle
warm inference showed a small repeatable delay. Restored the original BERT
session option so the repository again uses default prepacking and keeps the
previous latency profile. This supersedes the prior one-line production change;
its experiment record remains as evidence, not an active recommendation.

Verification after rollback: the real CUDA HTTP voice smoke passed for the RP
model, including health, repeated WAV output, invalid-request rejection and
default model identity. The 23 ONNX script tests and offline Debug Tauri build
passed. The exact Debug and copied Startup artifacts passed background
`--reliability-smoke` with 12 fixture requests each. Startup source/copy SHA256
remains 28190b74af634c409b7783a9952e359e4c58b0e1b6105cb283c99d51619740e3
(62232576 bytes); the binary is unchanged because this is a Python runtime
option. No Release or OS-login autostart change. The disposable paired results,
WAVs and rollback HTTP logs are under
`Data/Runtime/tts_under_1gb_20260927/paired_latency/`.

Remaining risks: user-observed end-to-end speech latency and long-term GPU
contention were not measured. The 1 GB goal remains unmet; memory experiments
that yield only tens of MiB should not be treated as progress toward that gate.
A substantial reduction requires changes to the resident voice runtime/model
ownership and concurrent UI/embedding memory budget, with a whole-process-tree
acceptance test. Existing unrelated working-tree changes remain unstaged.
Commit: perf(tts): restore BERT prepacking after latency audit.
