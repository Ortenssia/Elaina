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
