# Cross-Platform Native Realtime Renderer Execution Plan

**Status**: Proposed; planning only

**Date**: 2026-06-14

**Primary owners**: Runtime, renderer, Tauri shell, character asset pipeline

**Target platforms**: Windows 10/11, Linux X11, Linux Wayland safe mode

**Current implementation backend**: Tauri WebView + React + Canvas2D

**Target implementation backend**: Dedicated Rust renderer process using `winit` + `wgpu`

## Purpose

Elaina's realtime character presentation currently shares a WebView lifecycle
with React controls, dialogue presentation, audio playback, hit testing, and
Tauri state synchronization. This makes character smoothness sensitive to UI
renders, browser compositor behavior, JavaScript scheduling, polling, and
cross-process serialization.

This program replaces that ownership model with a dedicated native realtime
renderer. The renderer will own frame scheduling, GPU resources, character
animation, native hit testing, speech playback timing, and the transparent
character window. The Rust runtime will send low-frequency semantic commands
and remain the source of truth for durable character and product state. The
Tauri WebView will become a disposable, on-demand control shell rather than the
realtime character host.

The intended outcome is a generational improvement rather than a collection of
local optimizations:

- Stable character animation that is isolated from React, WebView, AI, and
  settings activity.
- Substantially lower idle CPU/GPU use through event-driven frame scheduling.
- A renderer architecture that can evolve from PSD sprite composition to
  deformable meshes, bones, physics, and animation blending.
- Explicit Windows, Linux X11, and Linux Wayland behavior without making the
  renderer Windows-only.
- A reversible migration that keeps the existing Web renderer available until
  native acceptance gates close.

## Architecture Context

Documents read before this plan:

- `Docs/README.md`
- `Docs/ENGINEERING_GUIDE.md`
- `Docs/reference/LINUX_COMPATIBILITY_PLAN.md`

Rules extracted from those documents:

- Durable state and business behavior remain in the Rust runtime; UI state is
  disposable.
- OS-specific behavior must sit behind explicit compatibility adapters or
  `cfg` boundaries.
- Platform capabilities must report `supported`, `degraded`, `unsupported`, or
  `unknown`.
- Production paths must be resolved from project/runtime roots, app data
  directories, or user configuration. No absolute workspace paths or
  OS-specific separators may enter production contracts.
- Each small implementation slice must be verified, recorded in this plan, and
  committed before the next slice starts.
- Every functional slice requires a real application run. Successful Windows
  Tauri builds must be synchronized to the repository-root `Startup` directory.
- Linux validation must distinguish X11 from Wayland and must expose degraded
  behavior instead of silently assuming desktop-overlay parity.

External technology facts to revalidate when dependency versions are selected:

- `wgpu` is a native cross-platform graphics API with D3D12, Vulkan, Metal, and
  OpenGL/GLES backends:
  <https://docs.rs/wgpu/latest/wgpu/>
- `winit` exposes both X11 and Wayland Unix backends and isolates
  platform-specific extensions:
  <https://docs.rs/winit/latest/winit/>
- Smithay Client Toolkit exposes Wayland shell and layer delegates, but use of
  layer-shell behavior must remain an optional Linux platform adapter:
  <https://docs.rs/smithay-client-toolkit/latest/smithay_client_toolkit/>
- Tauri sidecar packaging requires target-triple-specific binaries:
  <https://v2.tauri.app/develop/sidecar/>

Current local Rust toolchain evidence:

```text
rustc 1.95.0
host: x86_64-pc-windows-msvc
```

Dependency versions must be pinned only after the prototype gates below pass.
Do not upgrade unrelated workspace dependencies as part of renderer slices.

## Current Diagnosis / Baseline

### Confirmed Evidence

- `Web/src/components/MascotCanvas.tsx` owns a continuous
  `requestAnimationFrame` loop and redraws the current PSD layer set on every
  frame.
- The current active PSD cache contains a 1280x1280 scene with 23 visible PNG
  layers.
- The WebView renderer and GPU processes remain heavily active while the app is
  idle. A controlled visible/minimized sample did not show effective background
  throttling.
- `Web/src/Renderer/RenderObjectSync.ts`,
  `Web/src/Renderer/useToolbarRenderSync.ts`,
  `Web/src/UI/SpeechBubble.tsx`, and `MascotCanvas.tsx` periodically send
  frontend-computed geometry to Tauri.
- `crates/tauri/src/lib.rs` performs a 35 ms hit-test polling loop and repeatedly
  inspects renderer objects and window state.
- `Web/src/Service/useCompanionAudio.ts` exposes mouth openness through React
  state while audio playback is active.
- `Web/src/UI/HeaderBadges.tsx` polls Windows system telemetry every two seconds.
  The Tauri implementation launches blocking PowerShell/CIM work, and live
  observation confirmed overlapping telemetry processes.
- CodeGraph impact analysis found the direct migration surface is relatively
  contained:
  - `MascotCanvas`: 2 affected symbols.
  - `syncRenderObject`: 11 affected symbols.
  - `useCompanionAudio`: 5 affected symbols.
- CodeGraph impact analysis also found that replacing general-purpose contracts
  in place would be high risk:
  - `RenderableObject`: 117 affected symbols.
  - `EventBus`: 114 affected symbols.

### Inferences To Validate

- Isolating rendering from the WebView should remove the largest continuous
  source of frame instability, but exact CPU/GPU improvement must be measured
  on representative hardware.
- `wgpu` should provide a portable rendering core, but transparent surface
  behavior and alpha composition must be validated independently on D3D12,
  Vulkan/X11, Vulkan/Wayland, and any GLES fallback.
- Linux X11 should support an experience close to Windows. Wayland overlay,
  absolute positioning, global pointer access, and click-through behavior will
  vary by compositor and must remain capability-driven.
- Moving speech playback into the renderer should produce better lip-sync
  timing, but audio device behavior and output latency must be validated before
  the Web audio path is retired.

## Decision Summary

Implement a dedicated native renderer process with these boundaries:

```text
Tauri Shell / React UI
    |
    | settings, dialogue controls, diagnostics
    v
Rust Runtime / AppRuntime
    |
    | versioned semantic RenderCommand / RenderEvent protocol
    v
Native Renderer Process
    |
    +-- realtime scene and animation clock
    +-- GPU sprite/mesh renderer
    +-- native speech playback clock and lip sync
    +-- native hit testing and window input behavior
    +-- platform window adapter
```

The first production topology keeps `AppRuntime` inside the Tauri host and runs
the renderer as a supervised sidecar. Extracting `AppRuntime` into a persistent
headless daemon is intentionally deferred until the native renderer is accepted.
Renderer isolation delivers the main smoothness benefit without combining two
large migrations.

The renderer protocol will be additive. Existing `RenderableObject`,
`RenderState`, and legacy Web renderer paths remain available during migration.
They must not be rewritten in place before the native path is proven.

## Target Ownership Model

| Concern | Target owner | Notes |
|---|---|---|
| Character identity, mood, outfit, dialogue lifecycle | `elaina-core` | Durable semantic state remains in runtime. |
| Realtime scene state and frame clock | Native renderer | Never reflected through React on every frame. |
| GPU resources, batching, shaders, blend modes | Native renderer | Loaded once and reused until asset change. |
| Breathing, blinking, gaze, motion blending, physics | Native renderer | Driven by renderer-local parameters and clocks. |
| TTS synthesis and provider selection | `elaina-core` | Existing governed speech service remains responsible. |
| Audio playback timing and lip sync | Native renderer | Runtime sends an approved audio resource and speech metadata. |
| Character hit testing | Native renderer | Uses semantic masks/zones; no periodic geometry sync. |
| Platform click-through and overlay behavior | Platform window adapter | Explicit support/degradation state. |
| Settings, history, diagnostics, administrative UI | Tauri WebView | Open on demand; not part of the realtime frame path. |
| Durable layout preferences | `elaina-core` settings | Shell and renderer both consume governed settings. |

## Scope

In scope:

- A versioned renderer command/event protocol.
- A native renderer binary and renderer library crates.
- GPU-compatible loading of current PSD cache-v3 character assets.
- A versioned character render bundle format that can later support sprite and
  deformable-mesh nodes.
- Renderer-local animation, frame scheduling, hit testing, audio playback, and
  speech bubble presentation.
- Windows, Linux X11, and Linux Wayland safe-mode window adapters.
- A Tauri-side renderer supervisor with restart, health, resync, and legacy
  fallback.
- A dual-backend migration setting and visible platform/renderer diagnostics.
- Automated performance telemetry and real-run acceptance scenarios.
- Removal of the legacy realtime Web renderer only after native acceptance.

Out of scope for the initial native cutover:

- Extracting the entire Rust runtime into a separate daemon.
- Full Live2D Cubism compatibility.
- Requiring a proprietary character runtime or proprietary asset format.
- Guaranteed Wayland desktop-overlay parity across every compositor.
- macOS release support. The architecture must not prevent it, but validation is
  deferred.
- Rewriting unrelated EventBus, capability, memory, dialogue, or social
  subsystems.
- Replacing Tauri as the settings/control shell.

## Target Process And Failure Model

### Process Topology

1. `elaina-tauri`
   - Owns `AppRuntime`, tray, settings/control WebViews, and renderer
     supervision.
   - May keep settings/control WebViews closed when unused.
2. `elaina-renderer`
   - Owns the realtime character window and all frame-critical work.
   - Communicates only with its parent/supervisor during the first production
     release.
3. Existing TTS/ASR/AI workers
   - Remain supervised by current runtime services.
   - Do not send frame-level state directly to the renderer.

### Failure Behavior

- If the renderer fails before handshake, the host reports
  `renderer_native = degraded` and starts the legacy Web renderer when the
  fallback setting permits it.
- If the renderer crashes after handshake, the supervisor restarts it with
  bounded exponential backoff and sends a fresh scene snapshot.
- A renderer crash must not terminate `AppRuntime`, lose dialogue state, or
  corrupt character assets.
- Renderer restart storms must stop after the configured retry budget and show
  an actionable diagnostic.
- The native renderer must be independently runnable in a diagnostic mode that
  does not require the full Tauri shell.

## Renderer Protocol

Create a pure Rust protocol crate with no Tauri, WebView, GPU, or platform
window dependency.

Proposed crate:

```text
crates/render-protocol/
```

### Envelope Requirements

Every command and event carries:

```text
protocol_version
session_id
message_id
sequence
timestamp
kind
payload
```

Required command families:

- `Handshake`
- `ApplySceneSnapshot`
- `LoadCharacter`
- `SetOutfit`
- `SetMood`
- `SetVisibility`
- `SetLayout`
- `SetGazeTarget`
- `PlayMotion`
- `PlaySpeech`
- `StopSpeech`
- `ShowBubble`
- `HideBubble`
- `SetPlatformMode`
- `RequestMetrics`
- `Shutdown`

Required event families:

- `Ready`
- `CapabilitySnapshot`
- `SceneApplied`
- `CharacterLoaded`
- `Hit`
- `DragStarted`
- `DragMoved`
- `DragFinished`
- `SpeechStarted`
- `SpeechProgress`
- `SpeechFinished`
- `SpeechStopped`
- `Metrics`
- `RecoverableFault`
- `FatalFault`
- `ShutdownComplete`

Protocol rules:

- No per-frame transforms, mouth values, raw pointer samples, or hit-region
  geometry may cross the process boundary.
- Commands such as gaze, mood, and layout updates may be coalesced.
- Commands that affect resource lifetime or speech lifecycle require explicit
  acknowledgement.
- A full `SceneSnapshot` is the recovery and resynchronization mechanism.
- Unknown compatible fields are ignored; incompatible major versions fail the
  handshake with a structured diagnostic.
- Initial transport is length-prefixed JSON over child stdin/stdout. Renderer
  logs use stderr. Binary transport is permitted only if profiling proves the
  low-frequency semantic protocol is a bottleneck.
- Renderer asset paths are resolved and authorized by the host. Protocol
  messages must not contain hard-coded workspace paths.

## Proposed Workspace Layout

Add these members only when their corresponding implementation slice starts:

```text
elaina-rs/
  crates/
    render-protocol/      # Pure DTOs, framing, compatibility tests
    renderer/             # Scene, animation, GPU, assets, audio, platform adapters
    renderer-app/         # Sidecar binary, lifecycle, diagnostic CLI
```

Proposed renderer module ownership:

```text
crates/renderer/src/
  scene/                  # Scene graph, parameters, snapshots
  animation/              # Clock, state machine, blending, physics
  gpu/                    # wgpu device/surface/pipelines/resources
  assets/                 # Cache-v3 compatibility and render-bundle loading
  audio/                  # Playback abstraction, audio clock, lip sync
  input/                  # Local hit testing, drag state, semantic events
  platform/               # PlatformWindow trait and OS adapters
  metrics/                # Frame timing, resource and health metrics
```

The existing `elaina-core/src/renderer/` module remains responsible for
runtime-facing resource resolution and legacy compatibility until cutover. It
must not acquire `wgpu`, `winit`, or platform-window dependencies.

## Character Render Asset Strategy

### Compatibility Stage

The first native renderer must consume the current cache-v3 inputs:

```text
model_layout.json
PNG layer files
effects.json when present
```

The compatibility loader converts this data into an internal scene graph once
per character/outfit load. It must not parse layout JSON, classify layer names,
or calculate static bounds on every frame.

### Versioned Render Bundle

Introduce a renderer-owned, versioned bundle contract after compatibility
rendering is proven:

```text
CharacterRenderBundle
  manifest
  relative resource references
  texture atlas pages
  semantic node graph
  hit masks / semantic hit zones
  animation parameter definitions
  expression and motion mappings
  optional mesh and bone data
```

Bundle rules:

- All resource references are relative to the approved bundle root.
- Bundle generation is deterministic and testable.
- Existing source PSD/cache assets remain the source of truth until bundle
  generation is accepted.
- The v1 scene graph supports sprite nodes.
- The schema reserves explicit node types for future deformable meshes, bones,
  and physics without forcing them into the v1 implementation.
- Texture compression or KTX2/Basis adoption is deferred until image-quality,
  startup-time, and GPU-memory measurements justify it.

## Realtime Rendering Design

### GPU Composition

- Upload character textures at load time and retain GPU resources.
- Use premultiplied alpha consistently and validate transparent-surface output
  on each backend.
- Batch sprite nodes by atlas page and compatible blend mode.
- Store per-node transform, opacity, UV, z-order, and animation parameters in
  renderer-owned buffers.
- Preserve current visual layer ordering and effects before introducing new
  presentation behavior.
- Add mesh-node support only after sprite compatibility acceptance.

### Frame Scheduling

Use event-driven scheduling rather than an unconditional maximum-rate loop:

| State | Target behavior |
|---|---|
| Hidden/minimized | No presentation; sleep until event. |
| Fully static | No new frame until state changes. |
| Idle breathing/blinking | Adaptive 24-30 FPS unless quality testing requires more. |
| Active motion/speech/drag | Up to monitor-appropriate 60 FPS baseline. |
| Device/surface lost | Recover or report a structured renderer fault. |

The renderer should use the native event loop's wait/deadline behavior. It must
not busy-spin while waiting for the next frame.

### Animation And Expression

The renderer owns a parameter model with stable semantic names:

```text
gaze_x
gaze_y
head_angle
body_offset
breath
blink_left
blink_right
mouth_open
emotion_weight.*
motion_weight.*
```

Initial parity:

- Breathing
- Blinking
- Gaze tracking
- Tap/action motions
- Mood overlays
- Speech mouth openness

Advanced expression wave after cutover:

- Animation blend tree
- Deformable mesh nodes
- Bone hierarchy
- Hair/clothing spring physics
- Phoneme-aware mouth shapes
- Expression blending rather than single mood replacement

## Audio And Speech Ownership

`elaina-core` continues to synthesize and authorize speech. The renderer owns
playback timing after it receives an approved audio resource.

Required design:

- Introduce a renderer-local `AudioPlayback` abstraction.
- Decode/play the current supported TTS output without Web audio.
- Drive lip sync from the playback clock and renderer-local analysis, never
  from React state.
- Emit semantic speech lifecycle events to runtime.
- Support stop/replacement/interruption semantics already expected by the
  companion speech lifecycle.
- Keep the legacy Web audio path available until native speech lifecycle,
  audible output, device switching, and interruption scenarios pass.

The specific audio crate selection remains a prototype decision. The
implementation slice must compare latency, device behavior, Linux PipeWire /
PulseAudio behavior, decoding support, and maintenance cost before pinning it.

## Platform Window Compatibility

Define a narrow renderer-owned platform contract:

```text
PlatformWindow
  capability_snapshot()
  set_mode()
  set_visibility()
  set_position()
  set_size()
  set_always_on_top()
  set_input_region()
  begin_drag()
  monitor_work_area()
```

Platform implementations:

- Windows adapter:
  - Transparent native window.
  - Always-on-top behavior.
  - Native input-region/click-through support.
  - D3D12 preferred through `wgpu`, Vulkan/GLES fallback only when required.
- Linux X11 adapter:
  - Transparent/composited window when a compositor is available.
  - X11 input shape/region support where validated.
  - Vulkan preferred, GLES fallback where required.
- Linux Wayland adapter:
  - Mandatory safe `normal_window` behavior.
  - Optional layer-shell overlay mode only after compositor-specific validation.
  - No reliance on global pointer position or unrestricted absolute window
    positioning.

Required support states:

```text
supported
degraded
unsupported
unknown
```

The existing `platform_compatibility` settings scope and Linux window modes must
be extended rather than replaced. Native renderer support must be visible in the
OS Console before it becomes default.

## Tauri Shell And Runtime Integration

Add a renderer supervisor in the Tauri layer. It owns:

- Sidecar discovery and launch.
- Protocol handshake.
- Command/event framing.
- Process health and restart backoff.
- Scene snapshot replay.
- Renderer metrics forwarding.
- Backend selection and fallback.
- Shutdown coordination.

Proposed setting:

```text
companion.renderer_backend:
  legacy_web
  native_wgpu
```

Migration rules:

- Default remains `legacy_web` until the cutover gate closes.
- Native mode must not mount `MascotCanvas` or start legacy render-sync polling.
- Legacy mode must continue to work during migration.
- Settings and diagnostics WebViews remain usable in both modes.
- Closing the control shell must not stop native character animation or speech.
- The main WebView may only become on-demand after native character, bubble,
  interaction, and recovery paths are accepted.

## Performance And Quality Budgets

Record exact test hardware, OS, display refresh rate, GPU backend, character
bundle, and renderer version for every measurement.

Initial acceptance budgets:

| Scenario | Required result |
|---|---|
| Idle visible character | At least 70% lower combined renderer-path CPU time than the current release baseline on the same machine. |
| Hidden/minimized character | No continuous frame presentation; renderer CPU approaches process-idle behavior. |
| Active 60 FPS motion | p95 frame time below 16.7 ms and no recurring long-frame pattern caused by shell activity. |
| Settings window stress | Opening, scrolling, or resizing settings does not cause visible character frame stalls. |
| Dialogue/TTS stress | AI streaming and TTS synthesis do not block renderer frame scheduling. |
| IPC behavior | Zero periodic geometry-sync messages and zero per-frame mouth/gaze messages. |
| Renderer recovery | Renderer restart and snapshot recovery complete without losing runtime dialogue state. |
| Memory | GPU and process memory remain bounded across 100 outfit reloads. |
| Visual parity | Current reference outfit passes approved screenshot/perceptual comparisons before default cutover. |

The implementation team must establish absolute CPU, GPU, memory, startup-time,
and input-latency budgets during the baseline slice. Relative improvement alone
is not sufficient for release acceptance.

## Affected Surfaces

Expected additions:

- `Cargo.toml` — add renderer workspace crates in implementation slices.
- `crates/render-protocol/` — renderer protocol and framing.
- `crates/renderer/` — realtime renderer library.
- `crates/renderer-app/` — sidecar binary.
- `crates/tauri/src/renderer_supervisor.rs` or equivalent owning module.
- `crates/core/src/renderer/` — additive resource/snapshot adapters only.
- `Web/src/Service/commandBus.ts` — backend selection and diagnostics commands.
- `Web/src/UI/Settings/` — renderer backend and capability status.
- `Web/scripts/check-linux-compatibility.mjs` — renderer support markers.
- `build_release.bat`, `build_release.sh`, and packaging configuration — include
  the target-specific renderer binary.

Expected migration/removal surfaces after acceptance:

- `Web/src/components/MascotCanvas.tsx`
- `Web/src/components/MascotCanvas/`
- `Web/src/Renderer/RenderObjectSync.ts`
- `Web/src/Renderer/useToolbarRenderSync.ts`
- Legacy renderer-specific portions of `Web/src/Renderer/HitRegionRegistry.ts`
- The 35 ms renderer hit-test polling path in `crates/tauri/src/lib.rs`
- Renderer geometry synchronization in `crates/tauri/src/commands/window.rs`
- React-frame mouth openness in `Web/src/Service/useCompanionAudio.ts`

Surfaces to preserve unless a later plan explicitly changes them:

- General `EventBus`
- General `AppObject` and capability governance
- Dialogue, memory, Life OS, social, coding-agent, and provider contracts
- Existing character/outfit semantic descriptors

## Implementation Direction And Commit Cadence

Every numbered slice below is a separate implementation checkpoint. The
implementer must:

1. Complete only the scoped slice.
2. Run the listed scoped verification and applicable real-run scenario.
3. Update this planning record with changed files, results, problems, remaining
   risks, and Startup sync status.
4. Commit the verified slice before starting the next slice.

### Slice 0: Activate Program And Capture Reproducible Baseline

Direction:

- Add this program to the active-program status when implementation begins.
- Add a repeatable renderer performance observation harness or documented
  command set that records process CPU time, working set, renderer/GPU process
  behavior, frame cadence, and scenario metadata.
- Capture current release evidence for:
  - Idle visible
  - Minimized/hidden
  - Active speech
  - Settings-window stress
  - Skin reload loop
- Record absolute acceptance budgets based on representative Windows hardware.

Verification:

```text
git diff --check
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run:

- Run the exact current release artifact.
- Record at least one sustained sample per scenario.
- Restore the app to its normal state after sampling.

Commit checkpoint:

- Verify, update this record, and commit the baseline/harness slice before
  adding renderer crates.

### Slice 1: Add Pure Renderer Protocol

Direction:

- Add `crates/render-protocol`.
- Define versioned command/event/snapshot envelopes and length-prefixed JSON
  framing.
- Add compatibility, malformed-frame, sequence, and snapshot round-trip tests.
- Do not add `wgpu`, `winit`, Tauri, or platform dependencies.

Verification:

```text
cargo check --workspace
cargo test -p elaina-render-protocol
```

Real-run:

- Run a protocol echo/handshake diagnostic between two local test processes.
- Confirm logs cannot corrupt stdout framing.

Commit checkpoint:

- Verify, update this record, and commit the protocol slice.

### Slice 2: Add Renderer Process Skeleton And Supervisor Boundary

Direction:

- Add `crates/renderer` and `crates/renderer-app` with no character rendering.
- Implement renderer lifecycle, handshake, metrics heartbeat, structured faults,
  shutdown, and independent diagnostic launch.
- Add a Tauri-owned supervisor interface behind a feature/backend selection.
- Establish target-triple-aware sidecar packaging without hard-coded paths.
- Keep native rendering disabled by default.

Verification:

```text
cargo check --workspace
cargo test -p elaina-render-protocol
cargo test -p elaina-renderer
```

Real-run:

- Launch Tauri with native renderer diagnostics enabled.
- Verify startup, clean shutdown, forced renderer termination, bounded restart,
  and legacy fallback.

Startup sync:

- Build debug and release Tauri artifacts and synchronize successful Windows
  builds to repository-root `Startup`.

Commit checkpoint:

- Verify, update this record, record Startup sync, and commit the lifecycle
  slice.

### Slice 3: Implement Cache-v3 Asset Compatibility And Scene Snapshot

Direction:

- Define renderer-internal scene/node/parameter types.
- Add an additive runtime adapter that resolves current character/outfit assets
  through approved project/runtime paths.
- Convert current `model_layout.json`, PNG layers, and effects into one
  renderer-local scene at load time.
- Add deterministic scene snapshot fixtures and invalid-resource diagnostics.
- Do not render a platform window yet.

Verification:

```text
cargo check --workspace
cargo test -p elaina-renderer assets
cargo test -p elaina-renderer scene
cargo test -p elaina-core renderer
```

Real-run:

- Load the current active outfit into diagnostic mode.
- Record node count, texture count, load time, and resolved relative resources.

Commit checkpoint:

- Verify, update this record, and commit the asset/scene slice.

### Slice 4: Prove Cross-Platform Window And GPU Surface

Direction:

- Implement the platform-neutral `winit` + `wgpu` surface path.
- Implement the Windows adapter and Linux X11/Wayland capability detection.
- Render a transparent diagnostic scene with known alpha/blend output.
- Add explicit Wayland safe-mode behavior.
- Prototype layer-shell support separately; do not make it mandatory for the
  first Linux release.
- Record selected `wgpu`, `winit`, and optional Wayland dependency versions only
  after this slice passes.

Verification:

```text
cargo check --workspace
cargo test -p elaina-renderer platform
cargo build -p elaina-renderer-app
```

Real-run matrix:

- Windows 10/11: preferred D3D12 backend.
- Linux X11: preferred Vulkan backend.
- Linux Wayland: safe normal-window mode.
- Optional GLES fallback smoke where available.

Acceptance:

- Transparency, DPI scaling, resize, device loss, clean shutdown, and support
  status are observed independently on each tested platform/session.

Commit checkpoint:

- Verify, update this record with each platform result, and commit the
  window/surface slice.

### Slice 5: Implement GPU PSD Parity Renderer And Adaptive Frame Loop

Direction:

- Upload cache-v3 textures once per character/outfit load.
- Implement stable z-order, alpha composition, blend behavior, and sprite
  batching.
- Implement adaptive wait/deadline scheduling.
- Implement renderer-local breathing, blinking, gaze, mood, and motion
  parameters.
- Add frame-time and present-count metrics.

Verification:

```text
cargo check --workspace
cargo test -p elaina-renderer scene
cargo test -p elaina-renderer animation
cargo test -p elaina-renderer gpu
```

Real-run:

- Compare approved reference outfit output against the current renderer.
- Measure idle, active, hidden, and shell-stress scenarios on Windows.
- Repeat basic visual/performance validation on Linux X11 and Wayland safe mode.

Acceptance:

- No per-frame asset parsing or static layer classification.
- No continuous presents while hidden.
- Performance budgets show a material improvement before integration continues.

Commit checkpoint:

- Verify, update this record with metrics and visual evidence, and commit the
  GPU parity slice.

### Slice 6: Move Hit Testing, Dragging, And Window Input To Renderer

Direction:

- Generate or load semantic hit masks/zones into renderer-local resources.
- Perform local z-aware hit testing.
- Emit semantic hit and drag events.
- Implement platform input regions/click-through where supported.
- Keep safe, explicit degraded behavior where platform support is unavailable.
- Do not use periodic geometry synchronization.

Verification:

```text
cargo check --workspace
cargo test -p elaina-renderer input
cargo test -p elaina-core renderer
npm --prefix elaina-rs/Web run check:linux-compat
```

Real-run matrix:

- Windows transparent click-through and interactive character zones.
- Linux X11 input-region behavior.
- Linux Wayland safe-mode interaction with no trapped input.
- Multi-monitor and mixed-DPI drag scenarios.

Commit checkpoint:

- Verify, update this record with support states, and commit the input slice.

### Slice 7: Move Speech Playback Clock And Lip Sync To Renderer

Direction:

- Select and document the native audio implementation after the prototype
  comparison.
- Implement approved audio resource playback in the renderer.
- Drive mouth parameters locally from playback timing/analysis.
- Preserve current stop, replacement, interruption, and completion semantics.
- Add renderer speech lifecycle events and recovery behavior.
- Keep Web audio as fallback.

Verification:

```text
cargo check --workspace
cargo test -p elaina-renderer audio
cargo test -p elaina-core speech
npm --prefix elaina-rs/Web run check:speech-lifecycle
```

Real-run matrix:

- Windows default output device.
- Linux PipeWire/PulseAudio target environment.
- Start, finish, polite stop, replacement, interruption, renderer restart, and
  missing-device scenarios.

Acceptance:

- React state is no longer updated per audio frame in native mode.
- Audible and lifecycle behavior is verified, not inferred from events alone.

Commit checkpoint:

- Verify, update this record with audible evidence and remaining platform risks,
  and commit the audio slice.

### Slice 8: Integrate Dual Backend And Visible Diagnostics

Direction:

- Add governed `legacy_web` / `native_wgpu` backend selection.
- Extend `platform_compatibility` and OS Console with renderer process, GPU
  backend, window mode, audio backend, and support status.
- Route semantic mood, motion, outfit, visibility, speech, and interaction
  events through the renderer protocol in native mode.
- Prevent native mode from mounting `MascotCanvas` or starting legacy
  render-sync polling.
- Preserve immediate fallback to legacy mode.

Verification:

```text
cargo check --workspace
cargo test -p elaina-core renderer
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:protocol
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run:

- Switch backends through governed settings.
- Validate native startup, legacy fallback, renderer crash recovery, skin
  switch, dialogue, interaction, and settings-window stress.

Startup sync:

- Build and synchronize successful Windows debug/release artifacts to
  repository-root `Startup`.

Commit checkpoint:

- Verify, update this record, record Startup sync, and commit the dual-backend
  integration slice.

### Slice 9: Move Realtime Bubble And Make Control Shell Disposable

Direction:

- Implement native renderer text/bubble presentation sufficient for current
  speech, subtitle, action, stop, and capability-status behavior.
- Keep complex settings/history/chat surfaces in Tauri.
- Ensure closing/hiding the control shell does not stop character animation,
  audio, interaction, or runtime behavior.
- Stop WebView-owned realtime telemetry and presentation work when the shell is
  closed.

Verification:

```text
cargo check --workspace
cargo test -p elaina-renderer text
cargo test -p elaina-renderer speech
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:speech-lifecycle
```

Real-run:

- Dialogue reveal, scrolling/overflow, subtitle, interruption, capability
  status, shell close/reopen, and renderer recovery.
- Verify text quality and font fallback on Windows, Linux X11, and Linux
  Wayland safe mode.

Commit checkpoint:

- Verify, update this record, and commit the native presentation slice.

### Slice 10: Native Default Cutover And Legacy Realtime Removal

Prerequisites:

- Native backend passes all required Windows and Linux acceptance scenarios.
- Performance budgets close.
- Native renderer has completed an agreed soak period with bounded memory and no
  restart storm.
- Legacy fallback has been exercised from a native failure.

Direction:

- Change the supported default to `native_wgpu`.
- Remove legacy realtime Canvas, geometry polling, hit-test polling, React
  mouth-frame updates, and redundant renderer-state reflection.
- Preserve a temporary release fallback only if product policy requires it.
- Update architecture status, release gates, and compatibility documentation.

Verification:

```text
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:protocol
npm --prefix elaina-rs/Web run check:window-shell
npm --prefix elaina-rs/Web run check:speech-lifecycle
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run:

- Full Windows acceptance using the exact release and Startup artifacts.
- Linux X11 and Wayland-safe acceptance using native Linux artifacts.
- Sustained idle, speech, settings stress, skin reload, renderer restart, and
  shell lifecycle soak.

Startup sync:

- Synchronize verified Windows debug and release artifacts to repository-root
  `Startup`.

Commit checkpoint:

- Verify, update this record and release status, record Startup sync, and commit
  the cutover/removal slice.

### Slice 11: Advanced Character Expression Wave

Direction:

- Introduce the versioned render-bundle build path.
- Add deformable mesh nodes, bones, physics, animation blending, and
  phoneme-aware mouth shapes behind explicit bundle capabilities.
- Keep sprite-only bundles fully supported.
- Establish character-production tooling and validation for the advanced format.

Verification:

```text
cargo check --workspace
cargo test -p elaina-renderer
cargo test -p elaina-core renderer
```

Real-run:

- Compare sprite and advanced bundles.
- Validate degraded behavior when a bundle does not provide advanced
  capabilities.
- Measure performance and visual quality independently from the native-cutover
  budgets.

Commit checkpoint:

- Split this wave into small feature commits. Verify and update this record
  after every independently reviewable capability.

## Verification Plan

### Static And Automated Gates

Use the narrow gate for each slice, then run the full gate before default
cutover:

```text
cargo check --workspace
cargo test --workspace -- --test-threads=1
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:protocol
npm --prefix elaina-rs/Web run check:window-shell
npm --prefix elaina-rs/Web run check:speech-lifecycle
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
git diff --check
```

Required protocol tests:

- Version compatibility and incompatibility.
- Malformed/truncated frame handling.
- Sequence and duplicate handling.
- Snapshot replay and restart recovery.
- Graceful and forced shutdown.

Required renderer tests:

- Asset/layout parsing and invalid assets.
- Deterministic scene construction.
- Animation parameter/state transitions.
- Hit-mask ordering and semantic zone mapping.
- Frame scheduler idle/active/hidden transitions.
- Surface/device-loss recovery where testable.
- Audio lifecycle state transitions.
- Bounded resource lifetime across repeated loads.

### Runtime Acceptance Matrix

| Platform/session | Required first-release mode | Required evidence |
|---|---|---|
| Windows 10/11 x64 | Full native overlay | Visual parity, click-through, drag, speech, shell isolation, crash recovery, performance sample. |
| Linux X11 | Native overlay when compositor supports it | Transparency, input regions, speech, fallback diagnostics, performance sample. |
| Linux Wayland | Safe normal-window mode | Usable interaction, no input trapping, explicit degraded status, speech, clean lifecycle. |
| Linux Wayland layer-shell | Optional/experimental until validated | Per-compositor evidence and safe fallback. |

Required scenarios on every supported variant:

- Cold start and warm start.
- Character/outfit load and reload.
- Idle visible for at least ten minutes.
- Hidden/minimized for at least five minutes.
- Active speech, stop, replacement, and interruption.
- Character click and drag.
- Settings/control shell open, stress, close, and reopen.
- Renderer forced termination and recovery.
- Multi-monitor/DPI change where supported.
- GPU/backend failure or fallback where practical.

### Performance Evidence Format

Each performance record must include:

```text
Build/commit:
Artifact:
OS/session:
CPU/GPU:
Display/refresh:
Renderer backend:
Character/outfit/bundle:
Scenario duration:
CPU time/utilization:
GPU utilization/present count:
Working set/GPU memory:
Frame p50/p95/p99:
Long-frame count:
IPC command/event count:
Observed visual/audio issues:
```

## Rollback Strategy

- Keep `legacy_web` as the default until native cutover acceptance.
- Keep protocol changes additive and versioned.
- Keep current cache-v3 assets usable throughout migration.
- Each native slice must be removable without changing unrelated runtime
  behavior.
- If native mode fails at startup or exceeds restart budget, expose the fault
  and allow an explicit legacy fallback.
- Do not delete legacy renderer code, geometry sync, or Web audio until the
  corresponding native acceptance gate has passed.
- If a platform-specific adapter regresses, mark that adapter degraded and use
  its safe mode rather than weakening the renderer core.
- If advanced mesh/expression work regresses stability, retain sprite-bundle
  support as the production fallback.

## Risks And Required Mitigations

| Risk | Mitigation |
|---|---|
| Transparent alpha/composition differs across GPU backends | Reference scenes, premultiplied-alpha contract, per-backend visual acceptance. |
| Wayland prevents overlay parity | Mandatory safe normal-window mode and explicit capability status; layer-shell remains optional. |
| Multi-process lifecycle adds operational complexity | Dedicated supervisor, versioned handshake, snapshot replay, bounded restart, diagnostic CLI. |
| Sidecar packaging fails on a target architecture | Target-triple-aware packaging checks and native builds per target; no Windows-to-Linux cross-build claim. |
| Native text rendering loses current bubble quality | Native bubble is a cutover gate; retain Web bubble until visual/text acceptance. |
| Native audio changes lifecycle or audible behavior | Keep Web audio fallback; verify audible scenarios and interruption semantics independently. |
| Asset conversion changes visual ordering or effects | Cache-v3 compatibility first, deterministic fixtures, approved screenshot/perceptual comparisons. |
| Renderer contracts leak platform paths | Host-authorized resource roots and relative bundle references only. |
| Renderer dependencies spread into core | Pure protocol crate and additive core adapters; no `wgpu`/`winit` dependency in `elaina-core`. |
| Advanced expression work delays performance cutover | Treat mesh/bones/physics as a separate post-cutover wave. |
| New metrics become another polling burden | Renderer-local counters and demand/low-frequency snapshots; no external process spawning. |

## Decision Gates

The program stops or changes direction if any gate fails:

1. **Surface feasibility gate**: transparent native output cannot be made stable
   on Windows and at least one Linux session without unacceptable artifacts.
2. **Performance gate**: GPU sprite parity does not materially improve sustained
   idle and shell-stress behavior over the current release.
3. **Recovery gate**: renderer restart cannot restore the scene without losing
   runtime state or creating restart storms.
4. **Input gate**: Windows/X11 input regions or Wayland safe mode cannot prevent
   user input trapping.
5. **Speech gate**: native playback cannot preserve audible quality and current
   interruption semantics.
6. **Cutover gate**: native bubble, interaction, speech, and diagnostics are not
   sufficient to close the realtime WebView path.

If the surface or performance gate fails, the fallback direction is a
WebView-isolated Pixi/WebGL renderer process/window using the same semantic
protocol. This is a fallback, not the preferred target.

## Open Decisions To Resolve During Prototypes

- Exact pinned `wgpu`, `winit`, and optional Wayland adapter versions.
- Native audio implementation after Windows/Linux latency and device tests.
- Whether Wayland layer-shell support is included in the first Linux native
  release or remains experimental.
- Exact v1 render-bundle container and texture format after cache-v3 parity.
- Absolute CPU/GPU/memory/frame/input-latency budgets for representative
  hardware.
- Duration and hardware matrix for the native-default soak gate.

## Result Record

Changed: Pending implementation.

Verified: Pending implementation.

Real-run result: Pending implementation.

Startup sync result: Pending implementation.

Problems encountered: Pending implementation.

Remaining risks/follow-up: Pending implementation.

Commit: Pending implementation.
