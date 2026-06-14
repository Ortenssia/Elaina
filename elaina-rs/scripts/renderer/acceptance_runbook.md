# Native Renderer Acceptance Runbook (for the maintainer)

This runbook is the concrete, runnable procedure for closing the evidence-
gated acceptance that the autonomous slices could not close. The autonomous
work delivered:

- 12 slice commits (`87c9102` → `5246322`) with 766 passing workspace tests
  and all 6 npm gates green;
- a portable baseline sampler (`scripts/renderer/sample-windows.ps1`), a
  scenario command set (`scripts/renderer/scenarios.md`), and four runnable
  developer diagnostics (`elaina-renderer-diag`, `compile_current_outfit`,
  `plan_gpu_resources`, `hit_test_outfit`), all confirmed to run on the real
  `私服` outfit;
- the cutover gate (`crates/renderer/src/cutover.rs`) and the incremental-
  speech acceptance flag (`IncrementalSpeechConfig::acceptance_closed`), both
  default `false`, both flipped only after the evidence below is recorded.

What it did **not** do — and what only the maintainer can do — is observe real
pixels, real audio, real idle-CPU behavior, and real provider occupancy on
representative hardware, then flip the gates. The ENGINEERING_GUIDE Desktop
Functional Real-Run Standard forbids faking these observations.

## Phase 0 — Build the exact artifacts

```sh
cd elaina-rs/crates/tauri
cargo build                  # debug
cargo build --release        # release
# Sync to repository-root Startup per ENGINEERING_GUIDE Build Constraints:
cp target/release/elaina-tauri.exe ../../Startup/elaina-tauri.exe
cp target/debug/elaina-tauri.exe   ../../Startup/elaina-tauri-debug.exe
```

Record `git rev-parse HEAD` as `build_commit` for every evidence sidecar.

## Phase 1 — Baseline (legacy_web) measurements on your hardware

Run `scripts/renderer/scenarios.md` against the **release** artifact for every
scenario (idle visible 10 min, minimized/hidden 5 min, fully static, active
speech, short/medium/long speech, stop/replacement, settings stress, skin
reload loop ×100). For each:

```pwsh
pwsh ./elaina-rs/scripts/renderer/sample-windows.ps1 `
  -Artifact <release exe> -ProcessName elaina-tauri `
  -DurationSec <per scenario> -IntervalSec 2 `
  -Scenario <name> -OutDir <evidence dir>
```

Fill the metadata sidecar (`build_commit`, `os_session`, `cpu`, `gpu`,
`display_refresh_hz`, `character_outfit_bundle`, `speech_mode_provider_model`,
`provider_hot_warm_cold`). These are the **absolute budgets** the native path
must beat (Slice 5 gate: ≥70% lower combined renderer-path CPU time).

Capture approved visual/motion references for the current PSD renderer in the
idle visible state (screenshots + a short video of breathing/blink/gaze).

## Phase 2 — Diagnostic sanity (autonomously verified, re-confirm on your host)

```sh
cargo run -p elaina-renderer-app --bin elaina-renderer-diag
cargo run -p elaina-render-bundle --example compile_current_outfit
cargo run -p elaina-renderer --features platform --example plan_gpu_resources
cargo run -p elaina-renderer --example hit_test_outfit
```

All four should print `OK: ...`. Record their output as the diagnostic-
completeness evidence.

## Phase 3 — Native renderer real-run matrix (gates Slice 4, 5, 6, 9)

Build the Tauri shell with the native-renderer feature and select
`companion.renderer_backend: native_wgpu` in `setting.yaml`:

```sh
cd elaina-rs/crates/tauri
cargo build --release --features native-renderer
cp target/release/elaina-tauri.exe ../../Startup/elaina-tauri.exe
```

Observe on each platform (record screenshots + video + sampler CSVs):

- **Windows 10/11 (D3D12):** transparent overlay, always-on-top, click-through,
  drag, DPI scaling, resize, device loss recovery, clean shutdown, idle visible
  10 min, settings-window stress.
- **Linux X11 (Vulkan):** transparency, input region, drag, fallback
  diagnostics.
- **Linux Wayland (safe normal-window):** usable interaction, no input
  trapping, explicit degraded status, clean lifecycle.

For Slice 5 parity: side-by-side compare native output against the Phase 1
visual references. Confirm no per-frame source-asset parsing, no continuous
presents while hidden, and the ≥70% idle-CPU improvement against Phase 1.

For Slice 6: Windows click-through, X11 input region, Wayland safe mode,
multi-monitor/mixed-DPI drag.

For Slice 9: dialogue reveal, scrolling/overflow, subtitle, interruption,
capability status, shell close/reopen (animation/audio/runtime continue),
renderer recovery, font fallback on all three platforms.

## Phase 4 — Incremental speech acceptance (gates Slice 7.x, flips
`acceptance_closed`)

Run the full speech acceptance matrix on Windows default output and Linux
PipeWire/PulseAudio: short and multi-segment speech, start/finish, polite
stop, replacement, interruption, two-segment startup, finalized one-segment
startup, buffer underrun/recovery, device change, renderer restart, late
segment, missing-device. Then sustained unique-dialogue, interruption,
provider-restart, idle-unload, and renderer-restart soak scenarios.

Record speech timing per the Performance Evidence Format (user-send → first
stable sentence → synthesis start → first audio → first audible → final audio
→ playback finish → cancellation completion; inter-segment gap p50/p95/p99;
buffer underrun count; cancellation-to-silence; cache files/bytes/hit
rate/evictions). Verify the bounded cache evicts under the configured
`SpeechCacheConfig` and stays bounded through the soak.

## Phase 5 — Cutover (Slice 10)

When **every** Phase 3 + Phase 4 item is recorded and passes:

1. Flip `CUTOVER_ACCEPTED` to `true` in
   `elaina-rs/crates/renderer/src/cutover.rs`.
2. Flip `acceptance_closed` to `true` in the
   `IncrementalSpeechConfig::default()` in
   `elaina-rs/crates/core/src/service/speech/tts_incremental_runtime.rs`.
3. Remove the surfaces listed in `cutover::legacy_removal_targets()` in the
   same commit:
   - `Web/src/components/MascotCanvas.tsx` and `MascotCanvas/`
   - `Web/src/Renderer/RenderObjectSync.ts`, `useToolbarRenderSync.ts`
   - legacy portions of `Web/src/Renderer/HitRegionRegistry.ts`
   - the 35 ms hit-test polling loop in `crates/tauri/src/lib.rs`
   - renderer geometry sync in `crates/tauri/src/commands/window.rs`
   - React mouth-frame updates in `Web/src/Service/useCompanionAudio.ts`
4. Retire the unbounded legacy TTS cache (enforce `BoundedSpeechCache` against
   the real `tts_cache` directory).
5. Run the full gate:

   ```sh
   cargo check --workspace
   cargo test --workspace -- --test-threads=1
   npm --prefix elaina-rs/Web run build
   npm --prefix elaina-rs/Web run check:protocol
   npm --prefix elaina-rs/Web run check:window-shell
   npm --prefix elaina-rs/Web run check:speech-lifecycle
   npm --prefix elaina-rs/Web run check:linux-compat
   npm --prefix elaina-rs/Web run check:release-gate
   ```

6. Update `elaina-rs/Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md`
   Slice 10 Result Record with the acceptance evidence, then commit.

## Why the autonomous work stopped here

The cutover flip and legacy removal are the **single most irreversible**
actions in the program. Doing them without recorded evidence would:

- violate the ENGINEERING_GUIDE Desktop Functional Real-Run Standard (no
  faking real-run evidence);
- violate the planning record's Decision Gates (the program "stops or changes
  direction if any gate fails");
- defeat the entire evidence-gated design that slices 7.5 and 10 deliberately
  installed (`acceptance_closed` and `CUTOVER_ACCEPTED` are the documented,
  auditable switches).

The code is ready for the flip; the evidence is the maintainer's to record.
