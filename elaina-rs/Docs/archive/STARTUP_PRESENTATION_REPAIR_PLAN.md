# Startup Presentation and Memory Attribution Repair

## Scope and diagnosis (2026-09-26)

The loading page currently restores the desktop layout before readiness, filling
the multi-monitor desktop. Dismissing the loading animation schedules the opening
without checking engine readiness. The dismissed page also creates an independent
background-loading panel. User speech uses muted text over a translucent surface,
which loses contrast against bright desktop content.

The user also reported an application-group memory value of 4 GB. The application
was no longer running when inspected. Current settings enable voice prewarming
and explicitly disable idle unloading. These settings suggest persistent voice
model residency but do not establish the source of the reported total or a leak.

## Implementation plan

1. Keep startup in a bounded normal window. Restore the saved companion desktop
   surface only after dismissal. Mount the companion stage after final geometry
   settles so its recovery logic cannot rewrite desktop positions for a small
   loading viewport. Serialize asynchronous geometry changes.
2. Remove the separate preparation panel; present unfinished/failed preparation
   through the existing status badge.
3. Retain the selected opening and play it once only after successful bootstrap,
   loading dismissal, and companion window readiness. Cancel it if the user has
   already begun an interaction or an offline journey takes precedence.
4. Increase user-speech contrast using a dark surface and light foreground.
5. Measure an owned, silent voice-engine process using the selected RP model.
   Record resident working set separately from private committed memory, startup,
   synthesis, and idle. Preserve model quality and explicit unload preferences.

Affected surfaces: Web window/bootstrap bindings, loading presentation, companion
status and user bubble, executable startup regression fixtures. No backend
protocol or persisted-layout schema changes are intended. Existing unrelated
working-tree changes must remain outside this update's commit.

## Compatibility and verification

- Keep native window operations behind existing Tauri/desktop adapters. Retain
  normal-window fallback when desktop expansion is unavailable.
- Build Web, run startup-opening and loading-readiness behavioral tests, and
  companion-window regressions. Extend the private-desktop native fixture to
  prove saved desktop restoration is delayed until loading dismissal.
- Build the Windows Debug executable and run the native fixture silently on a
  private desktop. Copy the verified executable to repository-root Startup,
  preserving the previous Debug artifact. Do not deploy Release or OS autostart.
- Sample only a probe-owned engine and its descendants on an unused localhost
  port; save evidence without playing generated audio. Terminate only owned
  processes. Do not install dependencies or modify voice-engine environments.
- Native/background results establish lifecycle and geometry behavior, not
  subjective animation or audible quality. A closed historical process group
  cannot be reconstructed exactly from a screenshot.

## Rollback and risks

Restore the preceding Startup Debug artifact and revert this update to roll back.
Risks include readiness/skip races, stale callbacks, StrictMode cleanup, mixed-DPI
desktop restoration, and accidentally changing saved layout while loading.
Regression scenarios must cover pending/error bootstrap and repeated completion.

## Results

Implemented all four presentation repairs. The opening waits for successful
bootstrap and settled companion geometry, and is cancelled after an early user
interaction. Preparation uses the existing status badge, with failure details.
Layout recovery is not mounted inside the small loading viewport.

### Verification

Windows background evidence: `Data/Runtime/startup-presentation-20260926/`.

| Command / method | Result |
| --- | --- |
| `npm --prefix elaina-rs/Web run build` | Passed TypeScript, boundary gates and Vite. Existing chunk-size/dynamic-import warnings remain. |
| `node elaina-rs/Web/scripts/check-startup-opening.mjs` | Passed opening identity, readiness/geometry gates, failure, early interaction, duplicate callback, unmount cleanup and speech lifetime. |
| `node elaina-rs/Web/scripts/check-loading-readiness.mjs` | Headless Edge passed production/development skip, delayed readiness, failure without opening, progress in the existing badge, absence of the independent panel, region cleanup and user-text contrast above 7:1 over white. |
| `node elaina-rs/Web/scripts/check-companion-window.mjs` | Passed character gestures, layout-only zoom, recovery, mixed-DPI rebasing and rejected-native-operation fallback. |
| `cargo build -p elaina-tauri` and `cargo check --workspace`, from `elaina-rs` | Passed. Unrelated existing unused `HashMap` import warning in dialogue service remains. |
| `build-native-companion-layout-fixture.mjs` and `check-native-companion-layout.py` | Debug and deployed Startup executables both passed on a verified private Windows desktop under React StrictMode. Loading remained within 850x650 logical pixels without maximizing or rewriting layout. Dismissal restored the 5120x1600 physical desktop. Layout editing remained responsive and lost widgets recovered stably. |

The native fixture uses a simple character asset and establishes window geometry,
event-loop responsiveness and persistence, not subjective animation or audible
quality. No foreground desktop automation was used. Native exit was zero;
WebView emitted a window-class unregister warning on teardown.

### Memory attribution

Both probes used the installed `venv-onnx-rp` environment and selected model
`Elaina_RP_v3_200ep_b16/Elaina_RP_v3_200ep_b16_e200_s21400`. They confirmed ONNX
CUDA spatial FP32, the validated balanced fallback for this model, and
`torch_imported=false`. No precision, unload preferences or dependencies changed.

- Existing `scripts/tts_onnx/smoke_http.py`, with explicit model and a free port:
  resident working set after synthesis 1.239 GiB; private commitment 4.057 GiB.
  HTTP synthesis and invalid-request checks passed. No audio playback occurred.
- A probe matching the enabled `--webui` startup option sampled its owned process
  tree every 250 ms, performed six silent syntheses and waited 30 seconds idle.
  Engine working set stayed near 1.296 GiB; sampled process-group peak was
  1.307 GiB. Private commitment peaked at 4.128 GiB and fell to 3.914 GiB during
  idle. The management page does not explain a multi-gigabyte physical-memory
  increase in this measurement. All probe-owned processes were stopped.
- Evidence: `voice-memory/http-smoke.json`, `voice-memory-webui/memory.json`,
  and the retained `probe-memory.py` in the evidence directory. The probe uses
  an unused localhost port and writes health snapshots and process samples.
- Current `prewarm_tts=true` and `tts_idle_unload_minutes=0` keep the model
  resident intentionally. Working set and private commitment are distinct.
  The screenshot's application-group metric is unknown, and the app had closed;
  its historical 4 GB total cannot be assigned exactly to native UI, WebView,
  voice, or other children. This short probe does not establish long-run leak
  freedom. Idle unloading can reduce residency at the cost of the next cold
  startup, but the explicit user preference is preserved.

### Startup sync and commit

- Verified artifact: `Startup/elaina-tauri-debug.exe`.
- SHA-256: `9616770ceaeab7f5e13b476ca9b1af9447b6b00156bb7d6d35a0fcc57a099689`.
- Backup: `Startup/elaina-tauri-debug.pre-startup-presentation-20260926-200036.exe`.
- A deployment verification helper initially used a hashing API unavailable in
  the host Python version. Hashing was corrected; the copied artifact matches
  the build and its native acceptance run passed.
- Release and OS login Startup were unchanged.
- Commit name: `fix: gate startup presentation on readiness`.

## Startup latency and cached opening repair (2026-10-01)

Scope: remove optional voice and offline-story work from the core UI readiness
barrier, bound backend discovery, preserve a single opening even when optional
services fail, and reuse opening text/audio across launches.

Affected surfaces: frontend runtime bootstrap, loading and opening bindings,
opening generator, Tauri bootstrap/transport, TTS prewarming, and executable
startup regression fixtures. No new public command or settings schema is needed.

Path/OS compatibility check: persist the bounded, versioned opening pool through
the existing WebView storage surface with an in-memory fallback; reuse the
runtime-owned, route-sensitive WAV cache. Keep native transport and service
operations in their existing platform adapters and derive all paths from roots.

Implementation steps:
1. Publish Rust core readiness before optional offline-story generation; expose
   terminal bootstrap failure and make status discovery fail fast while pending.
2. Apply one total backend discovery deadline. Fetch optional journey data and
   prepare voice in the background after configuration/persona readiness. Keep
   their progress/failure visible in the existing badge without gating loading.
3. Gate opening text on core/persona and window readiness only. Cancel after user
   interaction, not after an unread handbook notice. Retain speech lifecycle and
   playback cancellation ownership.
4. Persist a bounded opening pool so later launches reuse exact text and its
   existing synthesis cache. Share successful voice warm-up by model/language
   and managed-process identity; retain uncached probing after a real restart.
   Replace iteration-based service waiting with a wall-clock deadline.
5. Exercise delayed/failed voice, backend failure/deadline, journey notices,
   cache reload/corruption, exactly-once opening and cancellation scenarios.

Verification: production-hook deterministic clocks, existing headless loading
and speech lifecycle fixtures, frontend build/gates, relevant Rust tests,
`cargo check --workspace`, and Windows Debug build.

Real-run plan: run background-silent browser behavior fixtures against rebuilt
production modules and the exact deployed executable's reliability smoke.
Use isolated temporary state/loopback providers; do not play audio, call paid
providers, or use foreground desktop control. Record limits of native evidence.

Startup sync plan: use `scripts/deploy-debug.ps1 -NoRestart` to build and sync the
verified Debug artifact into repository-root Startup, preserve its previous copy,
and verify the deployed artifact through a hidden, owned-process smoke.

Rollback/follow-up risks: restore the preceding Startup Debug artifact and revert
this update. Cached audio must retain model/language/tuning identity; cached text
must tolerate unavailable/corrupt storage. Background voice must not block text
or interrupt a new conversation. Cold model initialization itself still costs
about 52 seconds, but it must no longer hold the UI loading barrier.

### Results (2026-10-01)

Changed:
- Core readiness is published before offline-story enrichment. Status discovery
  fails fast while pending, terminal bootstrap errors stop retries, and frontend
  discovery has a 30-second total budget including IPC latency.
- Journey and TTS preparation are background steps. Core/persona and settled
  geometry gate opening text; unread handbook notices do not cancel it. User
  interaction and playback-intent cancellation continue to prevent interruptions.
- A validated, versioned pool of at most 30 openings survives WebView launches.
  Corrupt/unavailable storage falls back to generation. Companion speech reaches
  Rust without a frontend engine-start gate, allowing the existing model,
  language, delivery and outfit-sensitive WAV cache to serve offline playback.
- Successful prewarming is shared for the same route and live managed PID.
  Restarts, changed routes and unhealthy processes require fresh uncached probes.
  Readiness uses a 90-second wall-clock budget instead of counting slow probes.

Verified:
- Full Windows frontend build passed TypeScript and all existing boundary,
  speech, settings, protocol and release gates.
- Production-hook checks passed optional-service failure/pending states, core
  failure, a hung IPC deadline, exactly-once opening, user cancellation, opening
  cache reload/corruption/unavailable storage and direct cached-speech dispatch.
- Headless Edge exercised production modules: automatic entry while voice was
  pending, failed voice with one text opening, repeated callbacks, native-region
  cleanup, polling cleanup and existing window controls. Three entries produced
  exactly three openings. Native APIs/provider readiness were controlled fixtures.
- Six TTS unit tests and seven existing cache/lifecycle behavior tests passed.
  Two special fixture entry points remained intentionally ignored. Cached WAV
  synthesis succeeded; corrupted/different-model audio required inference and
  cached audio could not satisfy an uncached readiness probe.
- Windows `cargo check --workspace` and Debug Tauri build passed.

Real-run result: the exact deployed Startup executable passed
`--reliability-smoke` with `ok=true`, eight embedded assets, governed settings,
100 disposable database rows and 12 deterministic loopback requests. It exited
zero in 7.526 seconds. This is a local orchestration smoke, not a measurement of
full GUI startup, audible quality, live-provider quality or prolonged operation.

Startup sync result: the versioned `scripts/deploy-debug.ps1 -SkipWeb -NoRestart`
deployed the isolated, verified Debug build through a junction to the project's
Startup directory. The previous executable was retained; no running copy was
stopped. Deployed SHA-256:
`044892f6d5e5a1b06baa0b4b20f7441ad8ccbacfc2527a05adb5f4a41858dd59`.

Problems encountered: another authorized Lumos/Stardust migration was editing
the shared workspace and temporarily prevented combined builds. Acceptance used
an isolated snapshot of `e816be5` plus this task's changes; unrelated App and
transport hunks were excluded from its patch. Dependencies/target/Startup used
native directory junctions. Shell-launched tools lacked usable extension lookup;
temporary native tool adapters supplied Windows PATHEXT. The snapshot's required
root resource was restored before the successful build. Shared migration files
were preserved. Evidence is retained under the system temporary directory in
`elaina-startup-fix-20261001/` (build, browser, Rust, cache and Startup smoke logs).

Remaining risks/follow-up: cold model initialization remains about 52 seconds in
the background; an uncached first voice still waits for it. Cache storage may be
cleared by the WebView/user and regenerates safely. Full desktop timing and
audible output were not measured. The concurrent migration needs its own
combined build and deployment after completion.

Commit: `fix(startup): decouple optional readiness and cache openings`.

## Prepared opening audio and Lumos handbook access (2026-10-02)

Scope: choose startup openings from valid, already synthesized audio for the
current voice route; prepare a small reserve silently after model readiness;
expose archived travel notes from Settings > Lumos.

Affected surfaces: TTS cache lookup through the existing `speech_synthesize`
service command, opening selection/bootstrap/loading, companion audio playback,
Lumos settings navigation, and executable behavior fixtures.

Path/OS compatibility check: use the existing runtime-owned WAV cache and its
model/language/outfit/delivery identity. No absolute production paths or native
engine assumptions. Cache lookup must never start a provider. Preserve the text
fallback when no matching audio exists, voice is disabled, or storage is cleared.

Implementation steps:
1. Add bounded cache-only candidate lookup to the existing TTS service command;
   reuse synthesis preflight/cache identity and reject invalid batch payloads.
2. Select a cached candidate before persona readiness, with a short lookup
   deadline. Pass the same opening to loading and welcome presentation. Play
   validated complete WAVs through the existing companion playback intent and
   completion callbacks, retaining cancellation and audio-surface ownership.
3. Prepare at most three reserve openings sequentially after voice readiness,
   without playback/events or delaying the loading barrier.
4. Add a visible travel-handbook card to Lumos settings. Close settings and use
   existing handbook navigation to open the journey chapter without consuming
   unread state prematurely.

Verification: frontend build/gates, cache-selection and welcome ownership tests,
Rust offline cache-only hit/miss/corruption/model-change/batch validation tests,
headless loading/settings-handbook browser fixture, workspace check and Debug
Tauri rebuild. Real-run plan: hidden exact-artifact reliability smoke and silent
local cache preparation/lookup where executable tooling is available. Record
provider and audible-output limitations; do not use foreground desktop control.

Startup sync plan: use `scripts/deploy-debug.ps1 -NoRestart` to deploy the verified
Debug artifact to repository-root Startup and verify its SHA-256.

Rollback/follow-up risks: restore the prior Startup Debug executable and revert
this update. A clean installation or changed voice identity has no matching cache
until preparation succeeds; cached audio must never override a newer user
interaction, selected route, disabled voice, or a different audio surface.

Commit name: `fix(lumos): prepare opening audio and expose travel handbook`.

Implementation clarification: Settings is a separate managed WebView. Handbook
navigation must use a targeted Tauri event to `main`, received through the
existing safe-listener adapter. The settings close coordinator must invoke that
navigation only after successful save/discard confirmation and before destroying
the settings WebView. Extend browser coverage to assert the native event target,
close callback ordering, cancelled close, and listener cleanup; rebuild and sync
the final embedded frontend after this integration correction.

### Results (2026-10-02)

Changed:
- The existing TTS service synthesis command accepts bounded cache-only candidate
  discovery (1–30 entries). It validates the payload and WAV files with the same
  provider/model/language/reference/outfit/delivery key as synthesis. Misses never
  acquire a provider lease or start inference; discovery does not flood logs.
- Startup selects an already cached candidate before persona readiness, with a
  one-second lookup limit. Loading and welcome presentation share that choice.
  Cached complete WAVs use existing companion playback intents and completion
  callbacks, bypassing incremental synthesis. New input, a different audio
  surface and disabled voice suppress playback.
- After verified model readiness, up to three distinct reserve openings are
  prepared sequentially without playback or speech events. Empty/new caches
  retain the existing text/synthesis fallback.
- Settings > Lumos has a visible travel-handbook card. The managed settings
  window sends a targeted native event to `main` after save/discard confirmation
  and before destruction. Main opens the existing journey chapter; cancelled
  close requests do not navigate and visiting settings does not mark pages read.

Verified:
- Final isolated frontend build passed TypeScript and every npm build gate,
  including startup identity, cache selection, cache-lookup timeout, direct-WAV
  playback ownership, muted/superseded speech and settings close ordering.
- Headless startup fixture passed three entries/three openings, delayed/failed
  voice, automatic entry, selected-opening identity, and timer/region cleanup.
- Headless handbook fixture passed native event targeting to main, settings
  closure, journey archive access and unchanged unread state while viewing
  settings, as well as existing editing, geometry and persistence scenarios.
  Native IPC/backend records were controlled fixtures.
- Rust cache/lifecycle tests: eight passed, two dedicated fixture entry points
  intentionally ignored. Cache-only hit/miss, corrupt WAV, changed model, invalid
  or oversized candidate batches and absence of inference/logging passed.
- Windows workspace check and final Debug Tauri build passed in the isolated
  snapshot. Final bundle excludes the concurrent provider-update methods.

Real-run result:
- A temporary native helper called the actual application TTS service with the
  installed primary Japanese model and prepared three canonical opening WAVs.
  All three immediately passed cache-only lookup in 3 ms total. Cache preparation
  covered the actual Windows launcher root spelling as well as the shell alias.
  Only helper-owned engine processes were stopped; externally owned services
  were preserved. No audio was played.
- The exact final Startup executable passed `--reliability-smoke`, `ok=true`,
  eight embedded assets, governed settings, 100 disposable database rows and
  twelve deterministic loopback requests; exit zero in 8.356 seconds. This proves
  embedded-artifact/orchestration behavior, not full GUI timing or audible output.

Startup sync result: the versioned `scripts/deploy-debug.ps1 -SkipWeb -NoRestart`
built the final isolated source, refreshed its stale frontend through the Tauri
build script, and deployed through a native junction to repository-root Startup.
Previous Debug artifact preserved; no running copy was stopped. Final SHA-256:
`8dbcd19e7e01e160931191b4af387aa27e3b890db535267e069fac867817219a`.

Problems encountered:
- Default sandbox process creation failed; approved shell execution was used.
  Existing bundled Playwright supplied the missing browser dependency without
  installing packages. The old handbook fixture used localized energy/mood
  labels instead of current enum values; its data was corrected.
- A concurrent Stardust global-settings update temporarily failed the shared
  TypeScript build. Acceptance used `09c86fe` plus only this task's source in
  `D:/Temp/elaina-opening-handbook-20261002/source`. The project volume does not
  support native junction creation, so the snapshot used the NTFS temporary
  volume. Shared command-bus provider hunks were excluded from build and staging.
  All other task changes were preserved. Initial incomplete-snapshot invocation
  and helper error conversion were corrected before successful acceptance.
- Automatic approval rejected a broad HEAD-tail formatting restore. No restore
  occurred; surrounding rustfmt-only changes were retained without changing
  behavior or blocking the task.
- Logs, preparation helper and verification tools remain in the ignored
  `Data/Runtime/opening-handbook-20261002/` evidence directory.
- The first commit attempt correctly stopped at the planning guard because the
  non-login shell lacked Node on PATH. The existing Linux Node runtime was added
  to that command's PATH; the hook remains enabled.

Remaining risks/follow-up: a clean cache or changed model/language/outfit requires
new preparation, and the initial uncached synthesis can still wait for cold model
startup. Only three audio reserves are prepared, while the text pool remains
bounded at thirty. Audible quality and real desktop window interaction were not
measured. The concurrent Stardust update needs its own combined build/deployment.

Commit: `fix(lumos): prepare opening audio and expose travel handbook`.
