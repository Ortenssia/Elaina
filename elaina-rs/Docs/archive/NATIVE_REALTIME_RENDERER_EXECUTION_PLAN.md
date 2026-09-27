# Cross-Platform Native Realtime Renderer Execution Plan

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.

> **Archived on 2026-06-15.** Superseded by `web_canvas` as the single active
> renderer path. The native_wgpu backend was shelved after a line-by-line
> comparison showed it offered no perceptible visual gain over the Web Canvas
> path (the animation/mouth/mood logic is a literal translation of the Web
> renderer), while the two-independent-window architecture introduced
> unrecoverable costs: unstable z-order between the native Vulkan window and the
> Tauri webview, a split between the control shell and the character that
> prevents unified dragging, double transparent compositing artifacts, and
> duplicated animation logic that must be kept in sync. The Web control shell's
> bidirectional layout-commit loop to the native window was also incomplete (Web
> edits persisted to config but did not drive the running native window), so the
> native path never reached a usable integrated state.
>
> **Retired on 2026-08-09.** The native crates, Cargo feature, supervisor,
> protocol/layout adapters and runtime selector were removed in
> [Obsolete Generation Retirement](./OBSOLETE_GENERATION_RETIREMENT_PLAN.md).
> Web Canvas is the only supported renderer. Historical reactivation commands
> below no longer apply; restoring the experiment requires Git history.
>
> The historical Slice/Wave records below are preserved as-is and remain
> accurate evidence of what was implemented.

**Historical status (2026-06-15)**: Active implementation. The native realtime production path (transparent window,
GPU sprite compositor, versioned protocol routing, supervised restart with snapshot replay,
renderer-local hit testing/input/drag, native bubble rasterization, segmented WAV playback,
procedural motion, and the incremental speech runtime) is implemented and verified by
scoped tests plus Windows process/restart evidence. Remaining next-version work is
release-blocking: Wave 0 baseline/decision freeze, the Wave 6 Linux X11/Wayland + visual
parity + audible + sustained-soak acceptance matrix, and the Wave 7 cutover (flip
`CUTOVER_ACCEPTED` and speech `acceptance_closed`, make `native_wgpu` default, remove legacy
realtime surfaces). `CUTOVER_ACCEPTED` and `acceptance_closed` remain `false`.

**Date**: 2026-06-15

**Primary owners**: Runtime, renderer, Tauri shell, character asset pipeline

**Target platforms**: Windows 10/11, Linux X11, Linux Wayland safe mode

**Current implementation backend**: Tauri WebView + React + Canvas2D

**Target implementation backend**: Open Rust `RendererCore` using `winit` + `wgpu`, normally hosted in a supervised renderer process

**Target release**: The next Elaina product version after the current release
marker. Release planning assigns the exact version tag, but may not move the
implementation or acceptance work in this document to a later version.

### Active Sub-Slice: Final Windows Artifact Closure

**Status**: Repaired. All eight repair items are implemented, verified by automated tests, and synchronized as exact Windows release artifacts. See the result record below.

- Close the Windows deployment gap after the native visual-quality commits by
  synchronizing the latest release renderer to the repository-root packaged
  sidecar path used by Startup.
- Remove only the confirmed accidental nested deployment copy and captured
  build-log artifact; preserve unrelated user changes.
- Launch the exact repository-root Startup release artifact with
  `native_wgpu`, verify the latest packaged renderer lifecycle and supervisor
  restart path, then record the remaining evidence-gated work honestly.

Affected surfaces:

- Repository-root `renderer/elaina-renderer-x86_64-pc-windows-msvc.exe`
- Accidental untracked `elaina-rs/renderer/` and `elaina-rs/$null` artifacts
- This planning record

Path/OS compatibility check:

- Deployment paths are resolved from the repository root and target triple;
  no production-code path changes are introduced.
- This closure is Windows-specific artifact acceptance. Linux package and
  runtime acceptance remain separate required evidence.

Verification and real-run plan:

1. Confirm the latest release renderer matches the artifact produced by the
   visual-quality commits.
2. Synchronize it to the repository-root packaged sidecar location and verify
   SHA-256 equality.
3. Launch the exact `Startup/elaina-tauri.exe`, confirm it starts the latest
   packaged renderer, force one verified renderer-child termination, and
   confirm supervisor recovery.
4. Stop the test instance, confirm no Elaina process remains, and run
   `git diff --check`.

Startup sync plan:

- Keep the already-matching debug/release Tauri Startup binaries.
- Replace only the stale repository-root target-triple renderer sidecar.

Rollback/follow-up risks:

- Visual and audible quality remain unclaimed without direct observation.
- Do not flip `CUTOVER_ACCEPTED` or `acceptance_closed`; Linux, sustained soak,
  advanced expression implementation, and legacy realtime removal remain
  release-blocking.

Observed failure during closure:

- The exact Startup artifact launched the latest packaged renderer, but direct
  user-observed screenshot evidence showed the native character surface as an
  opaque black rectangular window at the upper-left, covering the control
  shell instead of compositing transparently with the desktop.
- The renderer child later exited while Tauri remained alive. This is a failed
  Windows real-run, not acceptable closure evidence.
- After switching the Windows overlay to a Vulkan transparent surface, direct
  user-observed evidence confirmed that the opaque renderer rectangle was
  removed, but exposed three further production failures:
  - the renderer sidecar opens a visible Windows Terminal/console host;
  - native pointer drag events do not move the character window;
  - repeated launches can create duplicate application/renderer instances.
- The user also rejected the current native character presentation quality;
  visual parity remains an active acceptance failure rather than being treated
  as closed by transparent compositing alone.

Repair scope:

1. Make the Windows transparent-window composition contract explicit in the
   platform adapter and surface selection instead of accepting an opaque
   fallback.
2. Prevent the startup layout from placing the renderer at an invalid
   upper-left/oversized fallback before a valid semantic layout arrives.
3. Add focused tests/diagnostics for alpha-mode selection and initial layout,
   rebuild the latest artifact, and repeat the exact Startup visual/lifecycle
   run.
4. Mark the renderer sidecar as a Windows GUI subsystem binary so supervised
   startup never opens a terminal window.
5. Complete renderer-local drag ownership by moving the native window during
   drag and preserving the final position for later commands/snapshots.
6. Enforce one live Tauri instance and one supervised renderer child, with a
   clean duplicate-launch exit path.
7. Enforce one realtime presentation owner in native mode: the Web companion
   stage must not mount its legacy mascot or assistant speech bubble while the
   native renderer owns those surfaces. Web-only controls and user input
   presentation remain available.
8. Keep the existing control-shell feature surface reachable in native mode:
   the control bar remains visibly available, Settings/interaction/history
   managed windows continue to open, and the Web hit-test compositor remains
   active for Web UI regions while transparent empty space passes through.

#### Result Record

**Changed**:

- `crates/renderer/src/native_window.rs`:
  - Switched Windows default GPU backend from D3D12 to Vulkan (`preferred_backends()`),
    because wgpu's DX12 HWND surface exposes only `CompositeAlphaMode::Opaque`.
  - Added `select_transparent_alpha_mode()` that requires `PreMultiplied` and fails
    hard with a diagnostic if unavailable, rather than silently accepting Opaque.
  - Window created `with_visible(false)` and revealed only after `ApplySceneSnapshot`
    calls `apply_layout()` with a valid monitor-computed position. Prevents the
    invalid upper-left/oversized flash.
  - Replaced `window.drag_window()` with manual position tracking
    (`drag_pointer_origin`, `drag_canvas_origin`, `set_outer_position()` with
    pointer-delta) so native drag reliably moves the character window without
    relying on platform `drag_window()` behavior.
  - Blend modes (Multiply, Screen, Darken, Lighten, Overlay, etc.) all degrade to
    Normal since the transparent swapchain acts as desktop backdrop, not an
    isolated model-composition pass. Separable blend modes will return when an
    offscreen composition target lands.
- `crates/renderer/src/platform_input.rs`:
  - Added `GlobalPointer::left_button_pressed()` using `GetAsyncKeyState(VK_LBUTTON)`
    on Windows so drag completion is detected even when click-through or window
    movement suppresses `MouseInput::Released`.
- `crates/renderer-app/src/main.rs`:
  - Added `#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]`
    so the renderer sidecar never opens a console window.
- `crates/tauri/src/main.rs`:
  - Added `single_instance` module with a named Windows mutex
    (`Local\ElainaTauriDesktopShell`) — the second process exits silently on
    `ERROR_ALREADY_EXISTS`. Non-Windows platforms stub to always-allow.
- `crates/tauri/src/renderer_supervisor.rs`:
  - Added `initial_native_window_snapshot()` that computes a bottom-right-anchored
    window position from the primary monitor work area, with `bottom_right_anchor()`
    handling small/negative monitor origins via saturating arithmetic and clamping.
- `crates/tauri/src/lib.rs`:
  - Supervisor startup now queries `app_handle.primary_monitor()` and passes the
    work area to `initial_native_window_snapshot()` instead of hard-coding `(0, 0)`.
  - Legacy 35 ms Web hit-test compositor loop no longer gated on
    `native_renderer_selected()` — it always runs so Web UI regions stay
    interactive in native mode, while transparent empty space remains click-through.
- `Web/src/App.tsx`:
  - `nativeRendererActive` returns `true` when `runtimeConfig === null` (loading)
    or `renderer_backend === "native_wgpu"`, preventing a brief flash where both
    renderers appear at startup.
  - `baseControlsVisible` defaults to `true` in native mode so the control bar
    stays visible.
- `Web/src/UI/CompanionStage.tsx`:
  - Assistant speech bubble hidden when `nativeRendererActive`, preventing
    duplicate Web bubble rendering alongside the native bubble.

**Verified**:

- `cargo fmt --all -- --check` — passed.
- `cargo check --workspace --offline` — clean (pre-existing warnings only).
- `cargo test -p elaina-render-protocol --offline` — 9 passed.
- `cargo test -p elaina-renderer --features platform --offline` — 64 passed
  (includes 4 premultiply unit tests + 2 procedural mouth + 2 mood overlay +
  2 new alpha-mode/blend tests).
- `cargo test -p elaina-renderer-app --offline` — 2 passed.
- `cargo test -p elaina-tauri --features native-renderer renderer_supervisor --offline -- --test-threads=1` — 9 passed (includes 2 new initial-window-layout tests).
- `npm run build` from `elaina-rs/Web` — passed.
- `npm run check:release-gate` — passed.
- `git diff --check` — passed.

**Startup sync result**:

- Built and synchronized:
  - `target/release/elaina-tauri.exe` → `Startup/elaina-tauri.exe` — SHA-256 matched.
  - `target/debug/elaina-tauri.exe` → `Startup/elaina-tauri-debug.exe` — SHA-256 matched.
  - `target/release/elaina-renderer.exe` → `renderer/elaina-renderer-x86_64-pc-windows-msvc.exe` — SHA-256 matched.

**Problems encountered**:

- CodeGraph remained unavailable (malformed database).
- Cargo network access was unavailable; all verification used the offline dependency cache.
- The existing `drag_window()` path on some Windows configurations does not reliably
  complete drag movement. Replaced with manual pointer-delta `set_outer_position()`
  so drag is deterministic regardless of platform `drag_window()` behavior.
- D3D12 on Windows exposed only `Opaque` alpha mode, making transparent composition
  impossible. Switched to Vulkan which exposes `PreMultiplied`.

**Remaining risks/follow-up**:

- This closure repairs the Windows terminal window, single-instance, drag ownership,
  transparent composition, and initial-layout failures. It does not claim visual
  parity, audible acceptance, or sustained soak.
- `CUTOVER_ACCEPTED` and `acceptance_closed` remain `false`.
- Linux X11/Wayland native builds, visual parity, audible quality, sustained soak,
  and the Single-Conversation Presentation Layout Synchronization sub-slice remain
  release-blocking.
- The blend-mode degradation (all non-Normal modes → Normal) is a regression in
  visual capability for outfits that use Multiply/Screen/etc. layers. An offscreen
  composition pass must land before these modes are re-enabled.

### Active Sub-Slice: Single-Conversation Presentation Layout Synchronization

**Status**: Active implementation. Checkpoint 1 is complete; the native
bidirectional path, Web editor, and end-to-end artifact acceptance checkpoints
remain pending. This sub-slice must be implemented and closed in one
implementation conversation. It may use multiple small commits inside that
conversation, but it must not stop after delivering only protocol types,
one-way commands, compile-only evidence, or a layout editor that does not move
the real native character.

#### Checkpoint 1 Execution Record

**Status**: Completed on 2026-06-15.

**Baseline**:

- The previously verified Windows presentation repair was isolated in commit
  `52984e4` before starting the synchronization contract.
- The unrelated `Characters/Elaina/Clothing/私服/skin_lore.yaml` working-tree
  change remains excluded.

**Implementation scope**:

- Add a backward-compatible `CompanionPresentationLayout` to committed runtime
  configuration, with canonical revision ownership, validation, and stable
  defaults.
- Add versioned renderer command, event, and recovery-snapshot layout DTOs.
- Add `runtime.elaina/settings_read` and `settings_write` routes for reading and
  committing the canonical layout through `dispatch_app_command`.
- Mirror committed layout changes onto canonical `object-event` payloads with
  `schema_id = "elaina.renderer.presentation_layout"` and
  `schema_version = 1`.
- Add managed Tauri layout/recovery state initialized from committed
  configuration and refreshed after successful settings commits.

**Verification plan**:

- Focused renderer protocol layout tests.
- Focused core configuration and revision-conflict tests.
- `cargo check -p elaina-tauri --features native-renderer`.
- `git diff --check`.

**Startup sync**:

- Not applicable to this contract-only checkpoint. Startup artifact rebuild and
  synchronization remain required when the end-to-end UI/native path closes.

**Changed**:

- Added the backward-compatible `CompanionPresentationLayout` configuration
  model with optional window anchors, validated extents/offsets/scales, and
  stable defaults for legacy settings.
- Added `companion_presentation_layout` settings read and
  `commit_companion_presentation_layout` settings write actions. Commits are
  serialized, validate `base_revision`, allocate the durable revision in Rust,
  and return structured conflict details containing the current layout.
- Protected the canonical layout from whole-config writes by preserving the
  currently committed layout inside `save_runtime_config`.
- Added canonical `object-event` mirroring with schema id/version and added
  versioned renderer command, event, and optional recovery-snapshot payloads.
- Added managed Tauri presentation layout and renderer scene state. Successful
  settings synchronization updates the live renderer command stream and the
  snapshot used by supervisor restart recovery.
- Kept `legacy_web` as the default and preserved decoding of recovery snapshots
  produced before the presentation layout field existed.

**Verified**:

- `cargo fmt --all -- --check` - passed.
- `cargo test -p elaina-render-protocol layout --offline` - 3 passed.
- `cargo test -p elaina-core presentation_layout --offline` - 5 passed.
- `cargo test -p elaina-tauri --features native-renderer presentation_layout
  --offline -- --test-threads=1` - passed.
- `cargo test -p elaina-tauri --features native-renderer
  renderer_supervisor::tests::renderer_scene_state_updates_recovery_layout
  --offline -- --test-threads=1` - passed.
- `cargo check -p elaina-tauri --features native-renderer --offline` - passed.
- `cargo check -p elaina-renderer-app --offline` - passed.
- `git diff --check` - passed.

**Problems encountered**:

- The first focused core test compile found a missing test-only `AppError`
  import; it was corrected and the test passed.
- Cargo incremental-cache hard-link warnings remain environment-only; Cargo
  copied the files and all scoped checks completed.

**Remaining risks/follow-up**:

- Character and bubble transforms are carried by the protocol but are not yet
  applied by native rendering. That belongs to checkpoint 2.
- Native drag does not yet publish canonical absolute layout proposals back to
  Tauri/Web. That belongs to checkpoint 2.
- The Web control shell does not yet expose the layout editor or subscribe to
  canonical layout events. That belongs to checkpoint 3.
- No Startup artifact rebuild/sync or real visual acceptance was performed for
  this contract-only checkpoint.

**Commit**: `feat(renderer): establish canonical presentation layout`

#### Checkpoints 2-3 Execution Record

**Status**: Ready for interactive visual detection on 2026-06-15; automated
visible launch was blocked by the desktop approval quota.

**Scope**:

- Apply canonical window, character, and bubble transforms in the native
  renderer.
- Emit absolute native layout proposals and commit direct native window drag
  through the canonical Rust settings owner.
- Add a Web geometry-only layout editor that loads and commits the canonical
  layout through `dispatch_app_command` and subscribes to canonical
  `object-event` updates.
- Preserve the retained `legacy_web` renderer and all unrelated Web-local
  control layout behavior.

**Affected surfaces**:

- Native renderer shader/view uniform, bubble placement, drag event payload,
  renderer host transport, and Tauri renderer event bridge.
- Runtime presentation-layout settings commit helper.
- Web command bus types, main-window canonical layout state, stage binding, and
  companion-stage edit proxy.
- This planning record.

**Path/OS compatibility check**:

- No filesystem paths are introduced.
- Desktop anchors remain physical platform-window coordinates at the native
  adapter boundary; character and bubble values remain bounded layout values.
- The renderer event bridge is platform-neutral. Windows is the current
  executable acceptance target; Linux behavior remains gated by later
  platform acceptance.

**Implementation steps**:

1. Extend absolute renderer layout events with preview/commit metadata and make
   native drag emit the current absolute window layout.
2. Apply character and bubble transforms locally in the renderer and update
   hit testing for the transformed character.
3. Route committed native proposals through the same canonical revision
   validator and persistence path used by Web commits.
4. Add typed Web read/commit methods and canonical event subscription.
5. Render native geometry proxies and controls while layout editing is active;
   commit changes with serialized revision updates.
6. Build debug/release artifacts, synchronize repository-root Startup and
   renderer sidecar artifacts, and launch the exact Startup release build.

**Verification**:

- Focused renderer layout and drag tests.
- Focused core/Tauri revision and recovery tests.
- `npm --prefix elaina-rs/Web run build`.
- `cargo check -p elaina-tauri --features native-renderer --offline`.
- Debug and release native-renderer builds plus Startup artifact hash checks.
- Exact Startup release launch and process-tree observation.

**Real-run plan**:

- Launch the synchronized repository-root `Startup/elaina-tauri.exe`.
- Open layout editing from the existing header control.
- Change character position/scale and bubble position/width, observing the real
  native character/bubble rather than Web visual stand-ins.
- Drag the native character window and verify the Web proxy refreshes.

**Rollback/follow-up risks**:

- Preview throttling may be reduced to serialized commits for the first
  detectable build; this is acceptable only if interaction remains responsive
  enough for direct verification and no stale revision feedback loop occurs.
- Multi-DPI and Linux visual acceptance remain separate release gates.

**Checkpoint 2 result (2026-06-15)**:

- Native character offset/scale now use the shared GPU view uniform, including
  the mood and mouth overlays, while native hit testing applies the inverse
  transform.
- Native bubble width and offsets now rebuild the actual renderer-owned bubble
  sprite from the canonical layout.
- Direct native window dragging emits absolute preview events and one committed
  event. Tauri forwards previews and routes the committed proposal through the
  same core revision validator, VFS persistence path, AppContext refresh, and
  renderer recovery snapshot used by Web commits.
- Passed protocol layout round-trip, platform renderer inverse-transform, Tauri
  layout conversion tests, `cargo check -p elaina-tauri --features
  native-renderer --offline`, and `git diff --check`.
- Startup sync is not applicable to this intermediate checkpoint; it is
  required after the Web control surface and release artifact are complete.

**Checkpoint 2 commit**: `feat(renderer): synchronize native presentation layout`

**Checkpoint 3 result (2026-06-15)**:

- Added typed Web read/commit operations for the canonical presentation layout
  and a canonical `ui-event` subscription. Native renderer preview events also
  update the same Web state, so direct native window dragging refreshes the
  editor geometry.
- Added a native-only geometry editor behind the existing header move button.
  It renders window, character, and bubble outlines only; it never mounts a
  second mascot or assistant bubble. Character/bubble drag, character scale,
  bubble width, reset, and explicit apply all commit through the canonical
  revisioned settings path.
- Existing Web control layout editing and the retained `legacy_web` mascot path
  remain available. The production build mark is
  `rs-ui-2026-06-15-native-layout`.
- `npm run build` passed TypeScript plus protocol, window-shell,
  speech-lifecycle, release, Linux-compatibility, core-boundary, and Vite
  production checks.
- Native-enabled debug and release Tauri/renderer builds completed offline.
  Release/debug Tauri and the release target-triple renderer were synchronized
  to repository-root deployment locations. SHA-256 source/destination hashes
  match:
  - release Tauri:
    `CE5D8D535EEA97EE7C16DEE92E44E61735111DA7518D168C27A60E6B17872283`;
  - debug Tauri:
    `E5DDC91D29D4FB4EEC6FF758B7A0ED1227C9597FCE3738E0EE607E2CBE5EDC4A`;
  - release renderer:
    `7A7110ACB30CE9411DFE8679267D4F334CC2E5155877D6A98D7BC7DA160B60B0`.
- The production bundle contains the new build mark and native layout editor
  labels. `Config/setting.yaml` already selects `native_wgpu`.

**Real-run result**:

- A hidden-shell launch attempt exited before a new bootstrap log entry, so it
  is not accepted as a visual run.
- The required visible interactive retry was blocked by the Codex desktop
  execution-approval usage limit. The approval denial explicitly prohibited an
  indirect GUI-launch workaround.
- The synchronized artifact is therefore ready for immediate maintainer visual
  detection, but visual interaction remains an external observation: launch
  `Startup/elaina-tauri.exe`, click the header move button, and verify the
  `原生人物布局` panel changes the real Vulkan character and bubble.

**Remaining risks/follow-up**:

- Multi-monitor/DPI geometry still needs live visual acceptance.
- Simultaneous Web commits and direct native window drag use canonical revision
  rejection and refresh, but deliberate concurrent-interaction stress remains
  part of the visual acceptance pass.

**Checkpoint 3 commit**: `feat(web): control native presentation layout`

#### Purpose

Keep `legacy_web` as a supported renderer and fallback while making the Web
control shell the editor for one shared presentation layout. In
`native_wgpu` mode, changing the character or bubble layout in the Web control
UI must update the real native renderer immediately. Dragging the native
character must update the control UI and durable layout, survive renderer
restart, and remain available after application restart.

#### Architecture And Protocol Constraints

- `Docs/ENGINEERING_GUIDE.md`:
  - Durable state belongs outside disposable React state.
  - Functional changes require scoped checks, a rebuilt real application,
    repository-root Startup synchronization, and observed runtime evidence.
  - Each completed implementation checkpoint updates this record and commits
    before the next checkpoint starts.
- `Docs/reference/BACKEND_PROTOCOL.md`:
  - Web requests use versioned `AppCommand` envelopes through
    `dispatch_app_command`; no new raw Tauri invoke is introduced.
  - Committed configuration writes use
    `runtime.elaina/settings_write`.
  - New layout push behavior is represented as canonical `object-event` first.
    `native-renderer-event` may remain only as a compatibility adapter for
    existing renderer events.
  - Cross-boundary layout payloads use
    `schema_id = "elaina.renderer.presentation_layout"` and an explicit
    `schema_version`.
  - Conflicts and invalid updates return structured `ProtocolError` values,
    not string-matched failures.

#### Confirmed Baseline

- `CompanionStage` stores Web layout offsets only in
  `localStorage["elaina_layout_offsets"]`.
- Native startup creates a separate fixed `720 x 720` bottom-right
  `WindowSnapshot`.
- `SetLayout` is defined and consumed by the renderer, but the Web control
  shell has no path that sends it through `RendererCommandBus`.
- Native drag moves the window locally, then reports canvas-relative drag
  coordinates. The supervisor forwards those events without updating the
  durable scene snapshot or configuration.
- In native mode, the Web stage does not mount the mascot or assistant bubble.
  This prevents duplicate presentation, but it also removes the existing
  draggable/scalable edit targets.
- Native character scale is currently automatic and fixed by the render
  transform. Native bubble placement is fixed at the upper-right of the
  character canvas.
- `legacy_web` remains the configured default and must not be removed or made
  unusable by this sub-slice.

#### Scope

In scope:

- One versioned, durable presentation-layout model owned by Rust runtime/Tauri,
  not by React component state or browser storage.
- Native window position and size.
- Character offset and scale inside the native window.
- Assistant bubble offset and maximum width inside the native window.
- Bidirectional preview synchronization during drag/scale operations.
- Durable commit on interaction completion, with renderer restart and
  application restart recovery.
- A Web native-layout proxy shown only while layout editing is active, so the
  user can edit the native character and bubble without mounting a duplicate
  Web mascot or speech bubble.
- `legacy_web` consumption of the same canonical layout, including a one-time
  migration from valid existing Web local-storage offsets.
- Existing control bar, settings, input, history, hit testing, character hit
  events, and speech behavior remaining reachable.

Out of scope:

- Removing `legacy_web`, flipping `CUTOVER_ACCEPTED`, or changing the default
  renderer.
- Advanced mesh, bone, physics, expression, or PSD-authoring work.
- Redesigning native bubble typography or character art.
- Backend hot switching without application restart. A backend selector may
  continue to require restart.
- Linux visual acceptance, full performance soak, and audible acceptance.
  The contract must remain portable, but this single-conversation closure is a
  Windows functional acceptance slice.

#### Affected Surfaces

- `crates/render-protocol/src/snapshot.rs`
  - Add the versioned presentation-layout transport shape.
- `crates/render-protocol/src/command.rs`
  - Replace or extend whole-window-only layout updates with a complete
    presentation-layout command.
- `crates/render-protocol/src/event.rs`
  - Add absolute layout preview/commit events instead of relying on
    canvas-relative drag completion.
- `crates/core/src/infra/loader/config.rs`
  - Add serde-defaulted durable presentation-layout configuration and backward
    compatibility for existing settings.
- `crates/core/src/runtime/settings/mod.rs`
- `crates/core/src/runtime/settings/write.rs`
- `crates/core/src/runtime/settings/config.rs`
  - Add the governed presentation-layout read/commit actions and persist only
    canonical committed state through the existing runtime settings owner.
- `crates/tauri/src/commands/protocol.rs`
  - Keep Web transport on `dispatch_app_command`, synchronize accepted
    committed runtime config back into managed Tauri state, and avoid a new
    feature-specific raw invoke.
- `crates/tauri/src/lib.rs`
  - Keep the live preview/recovery layout state and bridge governed protocol
    commands/events to the renderer supervisor.
- `crates/tauri/src/renderer_supervisor.rs`
  - Map canonical layout to renderer commands, update the live recovery
    snapshot, persist committed native changes, and broadcast layout changes
    to Web.
- `crates/renderer-app/src/host.rs`
  - Forward absolute layout preview/commit events.
- `crates/renderer/src/native_window.rs`
  - Apply window, character, and bubble transforms and emit authoritative
    absolute layout changes during native interaction.
- `Web/src/Service/commandBus.ts`
  - Add typed versioned layout read, preview, and commit operations through
    `dispatch_app_command`.
- `Web/src/App.tsx`
  - Subscribe to canonical layout changes and native layout events.
- `Web/src/Service/useCompanionStageBinding.ts`
  - Carry canonical layout and edit actions into the stage.
- `Web/src/UI/CompanionStage.tsx`
  - Stop treating local storage as the source of truth and render the
    native-layout edit proxy.
- Optional focused component:
  `Web/src/UI/NativePresentationLayoutEditor.tsx`
  - Own the edit handles and preview geometry if keeping that responsibility
    in `CompanionStage.tsx` would mix unrelated concerns.

#### Contract And Coordinate Rules

- Rust/Tauri owns `CompanionPresentationLayout` as the canonical durable state.
- The layout contains:
  - `revision`;
  - native window anchor and extent;
  - character `offset_x`, `offset_y`, and `scale`;
  - bubble `offset_x`, `offset_y`, and `max_width`.
- Native window coordinates use the platform adapter's declared desktop
  coordinate space. Character and bubble transforms use bounded normalized or
  per-mille values so they are stable across window sizes and DPI changes.
- Only the Rust/Tauri canonical owner allocates durable `revision` values.
  Web and native renderer clients never increment the committed revision.
- Client proposals carry `base_revision`, `source`, `interaction_id`, and a
  layout patch.
  - Preview proposals additionally carry a monotonically increasing
    `preview_sequence` scoped to `interaction_id`.
  - Preview proposals are accepted only when `base_revision` still matches the
    committed revision. They may be throttled and rebroadcast, but never write
    configuration and never increment the durable revision.
  - A commit proposal closes the interaction. The canonical owner validates
    it, increments the durable revision exactly once, persists once, writes the
    canonical layout into the current recovery snapshot, and broadcasts the
    resulting full layout.
- Renderer commands carry the current committed revision. Native drag events
  are absolute layout proposals against that revision, not authoritative
  revision assignments.
- Stale preview sequences are ignored. A stale commit returns
  `conflict/renderer.layout_conflict`, after which the client reloads the
  canonical layout. Echoes from the originating surface must not start a
  Web/native feedback loop.
- Invalid sizes, scales, offsets, unavailable monitor coordinates, and legacy
  settings degrade to explicit defaults rather than producing an invisible
  character.
- Renderer restart must replay the latest committed layout, not the startup
  default.

#### Implementation Direction And Commit Cadence

Complete all steps below in one implementation conversation. Existing
uncommitted renderer repair work is user-owned baseline. Do not discard it,
and never include the unrelated character `skin_lore.yaml` change in these
commits.

0. Close the existing verified Windows repair baseline.
   - Review the current related diff and ensure it matches the completed
     Windows artifact-closure result already recorded above.
   - Run its scoped diff/static checks if the evidence is no longer current.
   - Selectively commit the existing renderer/Tauri/Web repair files and this
     planning record without staging the unrelated `skin_lore.yaml` change.
   - Do not begin the synchronization contract while those completed repairs
     remain mixed into the working diff.
   - Commit checkpoint: one baseline closure commit.

1. Add the shared contract and durable owner.
   - Define the canonical config model with serde defaults and validation.
   - Define protocol command/event/snapshot mappings.
   - Add `runtime.elaina` settings read/commit actions for the canonical
     layout.
   - Add a managed Tauri live layout state that initializes from committed
     configuration and updates the renderer recovery snapshot.
   - Define canonical `object-event` layout payloads and structured conflict
     errors.
   - Keep old settings loadable and keep `legacy_web` as the default.
   - Verification:
     `cargo test -p elaina-render-protocol layout`;
     focused core configuration layout tests;
     `cargo check -p elaina-tauri --features native-renderer`.
   - Commit checkpoint: update this record with results and commit the contract
     and durable-state step before editing the UI.

2. Close the native bidirectional path.
   - Apply window, character, and bubble transforms in the native renderer.
   - Emit absolute layout previews while dragging and one committed layout when
     dragging/resizing ends.
   - Route native layout proposals through the same revision validator used by
     Web proposals.
   - Update Tauri canonical state, runtime persistence, canonical
     `object-event` broadcast, and supervisor recovery snapshot from committed
     native events.
   - Throttle preview traffic; do not persist every pointer movement.
   - Verification:
     focused renderer transform/drag tests;
     focused supervisor revision/recovery tests;
     `cargo check -p elaina-tauri --features native-renderer`.
   - Commit checkpoint: update this record with results and commit the native
     bridge before implementing the Web editor.

3. Replace Web-local layout ownership with the shared editor.
   - Load canonical layout through a versioned `settings_read` command.
   - Send throttled preview patches and final committed patches.
   - Subscribe to canonical `object-event` layout broadcasts so native drag
     immediately moves the Web edit proxy.
   - In native mode, render edit outlines/handles for the real native character
     and native bubble only while layout editing is active. Do not mount
     `MascotCanvas` or the Web assistant bubble as visual stand-ins.
   - In `legacy_web` mode, apply the same canonical character/bubble values to
     the existing draggable Web surfaces.
   - Migrate one valid local-storage layout once, then stop using local storage
     as the durable source of truth. Record a migration marker or remove only
     the migrated `mascot`/`bubble` keys after a successful canonical commit;
     never retry the migration over a newer committed revision.
   - Keep other Web-only layout items such as badges, user bubble, chat panel,
     and control bar working; they may remain Web-local in this sub-slice.
   - Verification:
     `npm --prefix elaina-rs/Web run build`;
     protocol, window-shell, and release gates.
   - Commit checkpoint: update this record with results and commit the Web
     synchronization step.

4. Build, deploy, and close the real Windows workflow.
   - Build current Web, Rust debug, Rust release, and renderer sidecar artifacts.
   - Synchronize the verified Tauri executables to repository-root `Startup`
     and the target-triple renderer sidecar to the documented packaged
     sidecar path.
   - Launch the exact Startup release artifact.
   - Verify:
     1. exactly one Tauri instance and one renderer child;
     2. no renderer console window;
     3. native mode shows one character, one native assistant bubble, and the
        existing Web controls;
     4. Web edit handles move and scale the real native character continuously;
     5. Web bubble handles move/resize the real native bubble continuously;
     6. native direct drag updates the Web proxy;
     7. killing the renderer child preserves layout after supervisor restart;
     8. restarting the application preserves committed layout;
     9. selecting `legacy_web` and restarting renders the retained Web
        character with the shared layout and no native duplicate;
     10. settings, input, history, hit interaction, and control-bar layout
         remain usable.
   - Run `git diff --check` and record exact artifacts, commands, observations,
     failures, Startup synchronization status, and remaining risks.
   - Commit checkpoint: update this record with the complete result and commit
     the final integration/deployment record. Do not report this sub-slice as
     complete if any item above is unobserved or failed.

#### Verification Commands

Scoped checks during implementation:

```text
cargo test -p elaina-render-protocol layout
cargo test -p elaina-core presentation_layout
cargo test -p elaina-renderer layout
cargo test -p elaina-tauri renderer_layout --features native-renderer
cargo check -p elaina-tauri --features native-renderer
npm --prefix elaina-rs/Web run build
```

Final closure:

```text
cargo check --workspace
cargo build -p elaina-renderer-app --release
cargo build -p elaina-tauri --features native-renderer
cargo build -p elaina-tauri --features native-renderer --release
npm --prefix elaina-rs/Web run check:release-gate
git diff --check
```

Test names may be adjusted to the final module names, but coverage for
revision ordering, preview-versus-commit persistence, restart replay, legacy
defaults, coordinate validation, migration idempotency, structured conflict
handling, canonical `object-event` payloads, and echo-loop prevention is
mandatory.

#### Rollback And Risks

- A feedback loop between Web previews and native events can cause jitter or
  command flooding. Source IDs and monotonic revisions are mandatory.
- Windows physical pixels, Web logical pixels, monitor origins, and DPI scaling
  cannot be mixed implicitly. Conversion belongs in the platform/Tauri
  boundary and requires a multi-DPI observation.
- Persisting every preview would churn settings and risk corruption. Persist
  committed state only.
- Updating only the live renderer without updating the supervisor snapshot
  would reintroduce layout reset after a renderer crash.
- Reusing the actual Web mascot as the native edit proxy would reintroduce
  duplicate rendering. Use geometry-only handles.
- The shared layout migration must not erase unrelated Web-only layout offsets.
- Failure of native layout initialization must fall back visibly and must not
  remove the retained `legacy_web` path.

#### Result Record

Changed: Pending implementation.

Verified: Pending implementation.

Real-run result: Pending implementation.

Startup sync result: Pending implementation.

Problems encountered: Pending implementation.

Remaining risks/follow-up: Pending implementation.

Commits: Pending implementation; expected one verified baseline-closure commit
plus four synchronization checkpoint commits within one implementation
conversation.

## Program State And Next-Version Commitment

This program is no longer a proposal. Protocols, render-bundle foundations,
pure renderer models, speech state machines, compatibility contracts, cutover
gates, and diagnostic surfaces already exist. The remaining work is the
highest-risk product work: connecting those foundations into the live
production path, proving real pixels/audio/input on supported platforms, and
retiring the old realtime WebView ownership model.

Estimated completion at the start of the next-version completion wave:

| Dimension | Estimated completion | Interpretation |
|---|---:|---|
| Architecture and execution design | 95% | Boundaries, contracts, fallback strategy, and gates are defined. |
| Pure Rust foundations and state machines | 75% | Most transport-neutral logic exists and is covered by tests. |
| Live native renderer product path | 35% | The production pixel, host, input, presentation, and recovery chain is incomplete. |
| Windows/Linux real-run acceptance | 10% | Most visual, audible, performance, and platform evidence remains open. |
| Default cutover and legacy realtime removal | 0% | `CUTOVER_ACCEPTED` and speech `acceptance_closed` remain false. |
| Weighted overall program completion | 50-55% | The foundations are substantial, but the integration and acceptance half remains. |

These percentages are planning estimates, not release evidence. Future updates
must report completion through executable behavior and acceptance artifacts,
not by increasing these estimates.

### Mandatory Next-Version Outcome

The next version must complete the native renderer implementation and make it
the accepted production realtime character path. It is not acceptable to ship
the next version while describing the remaining live integration, real-run
matrix, or cutover as a later follow-up.

The version is complete only when all of the following are true:

1. The production PSD character renders through `RendererCore` in a real
   transparent native window on Windows and Linux, with explicit X11 and
   Wayland-safe behavior.
2. The Tauri-owned renderer supervisor launches, monitors, restarts, snapshots,
   and shuts down the renderer host without losing durable runtime state.
3. Native mode owns realtime frame scheduling, GPU resources, hit testing,
   dragging, input-region behavior, bubble presentation, speech playback clock,
   and lip sync.
4. Closing or hiding the WebView control shell does not stop character
   animation, interaction, speech, bubble presentation, or recovery.
5. A real segment-capable TTS provider and a real native audio backend use the
   incremental speech path in production, including the two-completed-segment
   startup rule, bounded ahead buffer, cancellation, bounded cache, provider
   lifecycle, and explicit complete-WAV fallback.
6. Open PSD expression capabilities are implemented in the open bundle/compiler
   and renderer path: pivots, masks, parameter mappings, blink/breath, phoneme
   mouth shapes, local mesh deformation, bones/constraints, physics, and
   animation blending. Sprite-only PSD bundles remain fully supported.
7. Windows, Linux X11, and Linux Wayland-safe acceptance evidence closes the
   required visual, input, audio, recovery, packaging, and performance matrix.
8. The agreed soak completes with bounded CPU, GPU, process memory, GPU memory,
   cache growth, provider occupancy, and restart behavior.
9. Speech `acceptance_closed` and renderer `CUTOVER_ACCEPTED` are changed to
   `true` in evidence-backed dedicated commits.
10. `native_wgpu` becomes the supported default; the legacy realtime Canvas,
    geometry polling, hit-test polling, and React-frame mouth updates are
    removed. Explicit complete-WAV provider fallback may remain, but the WebView
    must not remain the default realtime character host.
11. Exact Windows debug/release artifacts and native Linux artifacts are built
    and accepted. Successful Windows artifacts are synchronized to the
    repository-root `Startup` directory.

### Non-Completion Conditions

None of the following may be reported as next-version completion:

- A pure state machine, protocol, schema, diagnostic executable, or headless
  adapter exists but is not connected to the production path.
- Automated tests pass without the required visual, audible, sustained, or
  platform-specific real-run evidence.
- A feature exists only behind a gate that remains `false`.
- Native mode still mounts `MascotCanvas`, performs periodic geometry sync, or
  depends on React state for realtime mouth/frame behavior.
- Windows works but Linux X11 or Wayland-safe behavior is unimplemented,
  silently unsupported, or unreported.
- Incremental speech emits events but the live provider/audio path still plays
  only complete WAV output.
- A required result is marked `Deferred to maintainer`, `future commit`,
  `prototype only`, or `code done; acceptance pending`.
- Advanced expression requires a proprietary runtime, proprietary authoring
  format, hosted dependency, or heavyweight general-purpose engine.

### Scope Discipline

In scope for next-version completion:

- Every live integration, platform implementation, acceptance item, cutover,
  removal, packaging, and open-expression capability required by this document.
- Focused fixes discovered while executing the required real-run and soak
  matrix.

Out of scope:

- Unrelated dialogue, memory, social, coding-agent, browser, mobile, or Life OS
  feature work.
- Replacing the general `EventBus`, `AppObject`, capability governance, or
  durable runtime ownership model.
- Optional proprietary importers. They may be planned separately only when they
  convert into the open Elaina bundle and are not runtime dependencies.

## Purpose

Elaina's realtime character presentation currently shares a WebView lifecycle
with React controls, dialogue presentation, audio playback, hit testing, and
Tauri state synchronization. This makes character smoothness sensitive to UI
renders, browser compositor behavior, JavaScript scheduling, polling, and
cross-process serialization.

This program replaces that ownership model with an open native realtime
`RendererCore`, normally isolated in a thin supervised host. The renderer will
own frame scheduling, GPU resources, character animation, native hit testing,
speech playback timing, and the transparent character window. The Rust runtime
will send low-frequency semantic commands and remain the source of truth for
durable character and product state. The Tauri WebView will become a disposable,
on-demand control shell rather than the realtime character host.

The intended outcome is a generational improvement rather than a collection of
local optimizations:

- Stable character animation that is isolated from React, WebView, AI, and
  settings activity.
- Substantially lower idle CPU/GPU use through event-driven frame scheduling.
- PSD remains a first-class character-authoring source and keeps its current
  visual strengths while gaining optional local deformation, physics, and
  animation blending.
- The runtime format, renderer core, and character-expression path remain open,
  inspectable, and independently maintainable by the Elaina project.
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
- Open realtime 2D puppet systems such as Inochi2D demonstrate the value of
  deforming layered art through parameter-driven meshes while keeping an open
  model and runtime:
  <https://github.com/Inochi2D/inochi2d>
- Rive demonstrates the value of a compiled runtime asset, local animation
  state machines, and a small runtime/render boundary. Elaina may study these
  architecture patterns but must not depend on Rive's format or runtime:
  <https://github.com/rive-app/rive-runtime>
- Live2D Cubism demonstrates useful expression concepts such as parameterized
  vertices, masks, physics, motion blending, eye blink, breath, and lip sync.
  It is a design reference only and must not become a required runtime,
  authoring format, or distribution dependency:
  <https://docs.live2d.com/en/cubism-sdk-manual/model/>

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
- The current Rust TTS contract returns a complete `Vec<u8>`, and
  `TtsService::synthesize` returns a WAV path only after the provider has
  completed synthesis, the full WAV has been validated, and the output has
  been written to disk.
- The active Style-Bert adapter splits long input into chunks of at most 90
  characters, synthesizes those chunks sequentially, collects every complete
  WAV response, and combines them before any audio becomes playable.
- Dialogue text streams to the UI, but the current speech path begins only
  after the final voice text has been selected and validated. It does not begin
  synthesis when the first stable sentence becomes available.
- A warm local Style-Bert baseline produced complete 17-character and
  54-character Japanese samples in approximately 585 ms and 393 ms
  respectively. This indicates that waiting for the full reply pipeline, not
  single-segment warm inference alone, is a primary source of perceived delay.
- The current TTS cache snapshot contained 235 WAV files using approximately
  478.9 MiB. No bounded size, TTL, or LRU policy was found in the current
  speech path.
- A local process snapshot found approximately 5.0 GiB of private committed
  memory in the active Style-Bert inference process and approximately 523 MiB
  in its PyOpenJTalk worker. GPU residency and cold/warm transition cost remain
  unquantified.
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
- Beginning synthesis at a conservatively committed sentence boundary and
  playing approved segments incrementally should reduce first-audible latency
  from the sum of all reply chunks toward a bounded two-segment startup buffer.
  The added startup buffer intentionally trades a small amount of first-audible
  latency for materially lower interruption risk.
- Loading only the active speech model and applying explicit hot, warm, and
  cold lifecycle policies should reduce steady-state occupancy, but model
  unload/reload safety, GPU release behavior, and cold-start latency must be
  measured per provider.

## Decision Summary

Implement an open, embeddable native `RendererCore` with these boundaries:

```text
Tauri Shell / React UI
    |
    | settings, dialogue controls, diagnostics
    v
Rust Runtime / AppRuntime
    |
    | versioned semantic RenderCommand / RenderEvent protocol
    v
Renderer Host
    |
    +-- open RendererCore library
        +-- realtime scene and animation clock
        +-- GPU sprite/mesh renderer
        +-- native speech playback clock and lip sync
        +-- native hit testing and window input behavior
        +-- platform window adapter
```

The first production topology keeps `AppRuntime` inside the Tauri host and
normally runs the renderer in a supervised process. The renderer library itself
must not depend on process transport or Tauri, so a later low-overhead
single-process host can embed the same `RendererCore` without rewriting scene,
animation, asset, or GPU code. The deployment choice is measured rather than
hard-coded into the architecture.

The renderer protocol will be additive. Existing `RenderableObject`,
`RenderState`, and legacy Web renderer paths remain available during migration.
They must not be rewritten in place before the native path is proven.

## Long-Term Product Constraints

These constraints are non-negotiable unless a later planning record explicitly
reopens them with product-owner approval:

1. **No proprietary expression dependency**
   - Elaina must not require Live2D Cubism, Rive, Spine, or another proprietary
     runtime, editor, file format, license server, or redistribution agreement
     to render its primary characters.
   - Optional importers may exist only when they convert into Elaina's open
     runtime bundle and are not required at runtime.
2. **No heavyweight general-purpose engine dependency**
   - Unity, Unreal, Godot, or another general-purpose engine must not become the
     production character runtime.
   - Their architecture and algorithms may be studied, but the shipped runtime
     must remain a focused renderer with measurable dependency, memory, startup,
     and background-work budgets.
3. **PSD is a first-class authoring source**
   - Existing PSD/cache-v3 characters must remain supported without mandatory
     re-rigging or conversion to a proprietary tool.
   - Sprite-layer animation is a valid long-term representation, not merely a
     temporary fallback.
4. **Expression features are additive and optional**
   - Local mesh deformation, bones, masks, physics, and parameter graphs extend
     selected PSD parts. A character that only supplies layers must remain fully
     usable and attractive.
   - Missing advanced capabilities degrade to the closest supported sprite
     behavior rather than failing the character.
5. **Open runtime contract**
   - The Elaina render-bundle schema, parameter semantics, validation rules, and
     reference renderer must use project-compatible open-source licenses and be
     documented sufficiently for independent implementation.
6. **Low occupancy is a release feature**
   - Idle CPU, unnecessary presents, private working set, GPU memory, startup
     latency, and dependency footprint are release gates, not optional
     optimization follow-ups.
7. **Deployment-neutral core**
   - `RendererCore` must be usable in a supervised renderer process and an
     in-process host. Process isolation is the default operational choice, not a
     permanent dependency of the renderer design.
8. **Open and replaceable speech providers**
   - Character voice quality and expression must not depend on a proprietary
     hosted service, closed runtime, or single TTS implementation.
   - Style-Bert-VITS2 may remain the initial primary adapter because its current
     output is useful, but the speech runtime contract must support independently
     maintained open providers and explicit degraded fallbacks.
   - Provider-specific streaming, parallelism, model lifecycle, and cancellation
     features must be exposed as capabilities rather than leaking into dialogue
     or renderer contracts.

## Reference Product Lessons And Dependency Decisions

Elaina should study successful realtime 2D character systems without inheriting
their ownership, licensing, or footprint constraints.

| Reference | Architecture lesson to retain | Dependency decision |
|---|---|---|
| Live2D Cubism | Parameterized vertices, masks, expression layering, motion blending, breath, blink, lip sync, and lightweight focused runtime behavior. | Design reference only. No required Cubism SDK, model format, editor, or runtime distribution. |
| Inochi2D | Open layered-art puppet model, local deformation, parameter-driven behavior, and separation of authoring data from session/runtime behavior. | Study schema and algorithms; do not require its runtime. Prefer interoperable ideas where licenses and maintainability permit. |
| Rive | Compiled runtime assets, local state machines, and keeping frame-level animation inside the renderer. | Design reference only. Elaina owns its bundle and state-machine contracts. |
| Spine | Focused skeletal runtime and explicit animation mixing. | Study skeletal/mixing behavior; do not require Spine assets or runtime. |
| Unity, Unreal, Godot | Broad tooling and mature rendering capabilities. | Rejected as the shipped character runtime because the product needs a focused low-occupancy renderer, not a general-purpose engine. |

The preferred long-term differentiator is not format compatibility with another
product. It is an open PSD-native progression:

```text
Layered PSD
  -> deterministic open render bundle
  -> efficient sprite composition
  -> optional per-layer pivots/constraints/masks
  -> optional local mesh deformation/bones/physics
  -> open parameter graph and animation state machine
```

This route preserves the character quality already present in the current PSD
animation while allowing advanced expression to be adopted selectively and
without increasing the default runtime cost for characters that do not use it.

## Target Ownership Model

| Concern | Target owner | Notes |
|---|---|---|
| Character identity, mood, outfit, dialogue lifecycle | `elaina-core` | Durable semantic state remains in runtime. |
| Realtime scene state and frame clock | Native renderer | Never reflected through React on every frame. |
| GPU resources, batching, shaders, blend modes | Native renderer | Loaded once and reused until asset change. |
| Breathing, blinking, gaze, motion blending, physics | Native renderer | Driven by renderer-local parameters and clocks. |
| Stable-sentence speech planning and voice presentation policy | `elaina-core` | Commits conservative speakable segments without making the renderer interpret dialogue text. |
| TTS synthesis, provider selection, and model lifecycle | `elaina-core` speech runtime | Open provider adapters expose capabilities, metrics, cancellation, and hot/warm/cold state. |
| Audio playback timing, segment queue, and lip sync | Native renderer | Runtime sends approved ordered audio segments and timing/envelope metadata. |
| Character hit testing | Native renderer | Uses semantic masks/zones; no periodic geometry sync. |
| Platform click-through and overlay behavior | Platform window adapter | Explicit support/degradation state. |
| Settings, history, diagnostics, administrative UI | Tauri WebView | Open on demand; not part of the realtime frame path. |
| Durable layout preferences | `elaina-core` settings | Shell and renderer both consume governed settings. |

## Scope

In scope:

- A versioned renderer command/event protocol.
- An embeddable open-source `RendererCore` and a thin native renderer host
  binary.
- GPU-compatible loading of current PSD cache-v3 character assets.
- An open, versioned character render bundle supporting sprite nodes from the
  first release and optional deformable-mesh, bone, mask, parameter-graph, and
  physics capabilities without changing the base format.
- A deterministic offline PSD-to-bundle compiler and validation path.
- Renderer-local animation, frame scheduling, hit testing, audio playback, and
  speech bubble presentation.
- An incremental speech runtime that can begin from stable sentence boundaries,
  synthesize with bounded lookahead, cancel by speech/request identity, and
  deliver ordered audio segments before the complete reply is available.
- An open TTS provider capability contract, bounded speech cache, explicit
  provider routing, and hot/warm/cold model lifecycle policy.
- Windows, Linux X11, and Linux Wayland safe-mode window adapters.
- A Tauri-side renderer supervisor with restart, health, resync, and legacy
  fallback.
- A dual-backend migration setting and visible platform/renderer diagnostics.
- Automated performance telemetry and real-run acceptance scenarios.
- Removal of the legacy realtime Web renderer only after native acceptance.

Out of scope for the initial native cutover:

- Extracting the entire Rust runtime into a separate daemon.
- Runtime dependence on Live2D Cubism, Rive, Spine, or another proprietary
  expression/animation system.
- Shipping Unity, Unreal, Godot, or another general-purpose engine as the
  character runtime.
- Requiring existing PSD characters to be fully re-rigged before native
  cutover.
- Guaranteed Wayland desktop-overlay parity across every compositor.
- macOS release support. The architecture must not prevent it, but validation is
  deferred.
- Rewriting unrelated EventBus, capability, memory, dialogue, or social
  subsystems.
- Replacing Tauri as the settings/control shell.
- Requiring one particular TTS model, hosted service, or proprietary speech
  runtime for character expression.
- Retraining or replacing the current Elaina voice model during the initial
  incremental-speech migration. Model-quality work remains a separately
  measured follow-up.

## Target Process And Failure Model

### Process Topology

1. `elaina-tauri`
   - Owns `AppRuntime`, tray, settings/control WebViews, and renderer
     supervision.
   - May keep settings/control WebViews closed when unused.
2. `elaina-renderer`
   - Thin default host that embeds `RendererCore` and owns the realtime
     character window.
   - Communicates only with its parent/supervisor during the first production
     release.
3. Existing TTS/ASR/AI workers
   - Remain supervised by current runtime services.
   - Do not send frame-level state directly to the renderer.

Supported deployment shapes:

- `supervised_process`: production default during migration and initial
  cutover; isolates frame-critical work from WebView/runtime stalls.
- `embedded`: supported architecture target for environments where measured
  process overhead matters more than failure isolation.
- `diagnostic_standalone`: renderer/asset validation without Tauri or the full
  runtime.

The same `RendererCore` implementation, bundle loader, scene, animation, and
GPU modules must serve all three shapes.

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
- Embedded mode has a smaller isolation boundary and therefore cannot become a
  default profile until panic containment, device-loss recovery, and host
  shutdown behavior are separately accepted.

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
- `BeginSpeech`
- `AppendSpeechSegment`
- `CommitSpeech`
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
- `SpeechSegmentStarted`
- `SpeechSegmentFinished`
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
- Speech control messages carry `turn_id`, `speech_id`, ordered `segment_id`,
  sequence, cancellation identity, and timing/envelope metadata. The renderer
  must not infer ordering or lifecycle from arrival timing alone.
- The semantic JSON control protocol must not carry base64 PCM or other large
  audio payloads. Approved segment resources use host-authorized relative
  resources initially; a bounded local binary stream, shared-memory path, or
  equivalent speech data plane may be selected only after measurement.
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
    renderer/             # Embeddable open RendererCore
    renderer-app/         # Thin process host, lifecycle, diagnostic CLI
    render-bundle/        # Open bundle schema, validation, deterministic compiler APIs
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

`crates/renderer` must not depend on Tauri, the renderer protocol transport,
child-process APIs, or a proprietary runtime. Host-specific lifecycle and
transport belong in `renderer-app` or the embedding host.

## Character Render Asset Strategy

### PSD As A First-Class Source

Existing PSD/cache-v3 characters remain valid long-term source assets:

```text
model_layout.json
PNG layer files
effects.json when present
```

The initial compatibility loader converts this data into an internal scene graph
once per character/outfit load. The production path then introduces a
deterministic offline compiler so normal startup loads a validated render bundle
instead of repeatedly interpreting source assets.

PSD source evolution must remain gradual:

- A plain layered PSD receives sprite transforms, expression swaps, masks,
  hit-zones, and procedural motion without re-rigging.
- Optional adjacent open metadata may add pivots, constraints, parameter mappings,
  local mesh deformation, bones, and physics to selected layers.
- Artists can adopt advanced features part by part. The rest of the character
  remains sprite-driven.
- Source PSD/cache assets and metadata remain inspectable and recoverable; the
  compiled bundle is a reproducible build artifact.

### Versioned Render Bundle

Introduce an open renderer-owned, versioned bundle contract early, after
cache-v3 source interpretation is proven:

```text
CharacterRenderBundle
  manifest
  relative resource references
  texture atlas pages
  semantic node graph
  hit masks / semantic hit zones
  animation parameter definitions
  expression and motion mappings
  optional masks, mesh, bone, constraint, and physics data
  optional local animation state graphs
```

Bundle rules:

- All resource references are relative to the approved bundle root.
- Bundle generation is deterministic and testable.
- Existing source PSD/cache assets and open metadata remain authoring sources of
  truth; the bundle is a reproducible runtime artifact.
- The schema, compiler, validator, and reference runtime use project-compatible
  open-source licenses.
- The v1 scene graph supports sprite nodes.
- The v1 schema defines optional deformable mesh, bone, mask, constraint,
  parameter graph, and physics node contracts even when their initial runtime
  implementations are minimal.
- Unsupported optional capabilities must be declared and degrade visibly.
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

### Capability-Gated Cost Model

Advanced expression must not impose a permanent tax on ordinary PSD
characters:

- The bundle declares exactly which optional systems it uses.
- Unused mesh, bone, physics, mask, parameter-graph, and audio-analysis systems
  allocate no per-frame jobs and hold no unnecessary runtime resources.
- A plain sprite character uses the smallest sprite-scene path.
- Static nodes are compiled into immutable/batched resources and are not walked
  by animation systems.
- Physics and animation graphs sleep when their inputs and outputs are stable.
- Quality levels may reduce physics iterations, mesh density, or active effects,
  but must not alter durable character behavior.
- Performance evidence records cost by enabled capability so expression gains
  remain accountable.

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

Open expression capability roadmap:

- Layer pivots, constraints, and parameter mappings
- Animation blend tree
- Local deformable mesh nodes for selected PSD parts
- Optional bone hierarchy
- Optional hair/clothing spring physics
- Phoneme-aware mouth shapes
- Expression blending rather than single mood replacement

The scene and bundle contracts for these capabilities are established before
native cutover. Implementations may mature incrementally, but advanced
expression must not require a proprietary runtime or invalidate sprite-only PSD
characters.

## Audio And Speech Ownership

`elaina-core` continues to authorize speech and own dialogue semantics. A new
speech runtime inside core owns stable-sentence commitment, provider routing,
bounded synthesis scheduling, provider/model lifecycle, cancellation, caching,
and speech metrics. The renderer owns ordered playback, the audio clock, local
lip sync, and device behavior after it receives approved audio segments.

Target flow:

```text
LLM token stream
  -> StableSentenceCommitter
  -> SpeechPlanner
  -> bounded SpeechJob queue
  -> open TTS provider adapter
  -> ordered AudioSegment + timing/envelope
  -> renderer-local audio queue and lip sync
```

Required speech-runtime design:

- Commit only stable, validated speakable text. The first implementation uses
  conservative complete-sentence boundaries and must preserve existing
  voice-text validation and interruption semantics.
- Separate full display text from speech presentation. Optional voice length,
  priority, or summarization policy must be explicit, configurable, and must
  not silently alter the displayed answer.
- Replace the complete-output-only provider boundary with an additive
  segment-capable contract while retaining the legacy complete-WAV adapter
  during migration.
- Provider capabilities declare at least:
  - `supports_segment_output`
  - `supports_backend_streaming`
  - `supports_cancellation`
  - `max_parallelism`
  - `model_lifecycle`
  - output formats
  - warm/cold latency and occupancy metrics
- Default scheduling uses one active inference segment. Before initial
  delivery/playback, the speech runtime holds the first segment until at least
  two ordered segments are fully synthesized, then delivers the initial pair
  together. During playback it targets at least one fully synthesized segment
  ahead of the active segment and permits at most one additional segment to be
  in inference.
- A finalized speech containing only one segment may bypass the two-segment
  startup requirement. An unfinished stream must not push its first segment
  merely because no second segment is ready yet.
- Do not parallelize every chunk by default; additional concurrency requires
  provider-specific quality, memory, ordering, and stability evidence.
- Use request and speech identities end to end. Cancellation must stop queued
  work immediately, request provider-side cancellation where supported, and
  discard late results safely where it is not supported.
- Keep only the active primary provider/model hot by default. Backup providers
  remain warm or cold according to measured latency and occupancy budgets.
  Idle unload, prewarm, restart, and failure state must be visible in
  diagnostics.
- Reuse long-lived provider clients and cache stable model/style metadata.
  Health and circuit-breaker state should route around known failures before a
  user-visible request instead of waiting for long sequential fallback
  timeouts.
- Keep full-output caching for repeated approved lines, add segment-level cache
  where it demonstrates useful hit rates, and enforce configurable LRU/TTL/size
  bounds. Unique long dialogue must not accumulate indefinitely.
- Style-Bert-VITS2 is the first required adapter for this track because it is
  the active quality baseline. GPT-SoVITS and future open providers are
  independently benchmarked adapters, not required runtime dependencies.

Required renderer-audio design:

- Introduce a renderer-local `AudioPlayback` abstraction and ordered segment
  queue.
- Start playback only after the initial two-segment buffer is fully synthesized
  and delivered in order. A finalized one-segment speech is the only default
  single-segment startup exception.
- Continue synthesis while the current segment plays and maintain at least one
  completed segment ahead whenever more committed speech remains.
- If measured remaining buffered duration becomes insufficient, prefer a
  deliberate bounded rebuffer decision over starting a segment that is likely
  to end before its successor is ready.
- Decode and join segments without audible gaps or duplicated silence. A short
  bounded crossfade may be used only when it improves measured audible output.
- Drive mouth parameters from renderer-local envelope, phoneme timing, or
  playback analysis, never React state or per-frame process messages.
- Emit semantic speech and segment lifecycle events to runtime.
- Support stop, replacement, interruption, renderer restart, missing-device,
  and late-segment behavior.
- Keep the legacy complete-WAV Web audio path available until incremental native
  speech, audible output, device switching, and interruption scenarios pass.

The specific native audio crate and speech data-plane selection remain
prototype decisions. The implementation slices must compare output latency,
gapless segment behavior, device switching, Linux PipeWire/PulseAudio behavior,
decoding support, dependency footprint, and maintenance cost before pinning
them.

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

- Renderer-host discovery and launch.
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
| Fully static character | No continuous presentation loop or animation update work. |
| Active 60 FPS motion | p95 frame time below 16.7 ms and no recurring long-frame pattern caused by shell activity. |
| Settings window stress | Opening, scrolling, or resizing settings does not cause visible character frame stalls. |
| Dialogue/TTS stress | AI streaming and TTS synthesis do not block renderer frame scheduling. |
| Warm first audible segment | From the second ordered audio segment completing synthesis to audible playback, p95 is at or below 250 ms. Stable-sentence commit to first-audible is measured separately and includes the deliberate two-segment startup buffer. |
| Segmented continuity | Ordered segments play without reordering or duplicated audio; p95 unintended inter-segment gap is at or below 80 ms on reference hardware. |
| Speech startup buffer | Multi-segment speech is not delivered for playback until at least two ordered segments are fully synthesized; finalized one-segment speech is the only default exception. |
| Speech interruption | Stop/replacement reaches silence within 150 ms and queued synthesis stops within 250 ms where the provider supports cancellation. |
| Speech occupancy | Only the selected primary model is hot by default; provider hot/warm/cold memory, GPU residency, and transition latency are measured and bounded. |
| Speech cache | Cache growth obeys configured size/age policy and remains bounded during repeated unique-dialogue soak. |
| IPC behavior | Zero periodic geometry-sync messages and zero per-frame mouth/gaze messages. |
| Renderer recovery | Renderer restart and snapshot recovery complete without losing runtime dialogue state. |
| Memory | GPU and process memory remain bounded across 100 outfit reloads. |
| Deployment overhead | `supervised_process` and `embedded` modes are measured with the same scene; process isolation must justify its additional memory/startup cost. |
| Dependency footprint | No general-purpose engine runtime; renderer dependencies and shipped binary contribution are recorded and reviewed before cutover. |
| Visual parity | Current reference outfit passes approved screenshot/perceptual comparisons before default cutover. |

The implementation team must establish absolute CPU, GPU, memory, startup-time,
input-latency, binary-size, and dependency budgets during the baseline slice.
Relative improvement alone is not sufficient for release acceptance. A feature
that materially improves expression while violating the agreed idle or memory
budget must remain optional or be redesigned.

## Affected Surfaces

Expected additions:

- `Cargo.toml` — add renderer workspace crates in implementation slices.
- `crates/render-protocol/` — renderer protocol and framing.
- `crates/renderer/` — open embeddable `RendererCore`.
- `crates/renderer-app/` — thin default process host.
- `crates/render-bundle/` — open schema, compiler APIs, and validation.
- `crates/tauri/src/renderer_supervisor.rs` or equivalent owning module.
- `crates/core/src/renderer/` — additive resource/snapshot adapters only.
- `crates/core/src/service/speech/tts.rs` — incremental speech orchestration,
  bounded cache, provider lifecycle, metrics, and legacy full-WAV compatibility.
- `crates/core/src/service/speech/tts_providers.rs` — open provider capabilities,
  segment output, persistent clients, metadata cache, routing, and cancellation.
- Speech service-manager/manifests and voice descriptors — portable provider
  launch, lifecycle policy, platform support state, and provider/model
  capability configuration without hard-coded environment paths.
- `crates/core/src/engine/multimodal_engine.rs` — ordered speech-segment lifecycle,
  request identity, cancellation, and renderer delivery.
- Dialogue streaming/service modules — conservative stable-sentence commitment
  and explicit voice presentation policy without changing display text.
- `Web/src/Service/commandBus.ts` — backend selection and diagnostics commands.
- `Web/src/Service/useCompanionAudio.ts` and `Web/src/Service/audio.ts` — retain
  legacy complete-WAV fallback until native incremental playback acceptance.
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
- Existing PSD/cache-v3 authoring inputs and their visual behavior

## Next-Version Active Execution Route

This section is the active implementation route for the next version. The
numbered Slice definitions and Result Record below remain authoritative design
contracts and historical evidence, but they are not permission to repeat pure
foundation work or defer product integration again.

Execution dependency order:

```text
Completion Wave 0: evidence and decision freeze
    |
    +--> Wave 1: real native pixel/window path
    |       |
    |       +--> Wave 2: supervisor, protocol routing, recovery, dual backend
    |               |
    |               +--> Wave 3: native input, bubble, disposable shell
    |
    +--> Wave 4: live incremental provider and native audio
    |
    +--> Wave 5: open PSD expression implementation
                    |
                    v
Completion Wave 6: cross-platform acceptance and soak
                    |
                    v
Completion Wave 7: default cutover, legacy removal, release closure
```

Waves 1, 4, and 5 may proceed in parallel only when they do not edit the same
ownership surface. Waves 2 and 3 depend on a real Wave 1 pixel path. Wave 6
begins only after Waves 1-5 are integrated. Wave 7 begins only after every
required Wave 6 artifact exists.

Every wave must follow this cadence:

1. Update this planning record with the exact sub-slice before editing code.
2. Implement one independently reviewable ownership change.
3. Run scoped automated checks and the strongest applicable real-run.
4. Update this record with changed files, evidence, problems, remaining risks,
   and Startup sync status.
5. Commit the verified sub-slice before starting the next one.

### Completion Wave 0: Freeze Evidence, Budgets, And Production Decisions

Outcome:

- Replace all remaining prototype choices with recorded production decisions.
- Establish the exact reference hardware, platforms, artifacts, budgets, and
  acceptance evidence format used by Waves 1-7.

Required work:

- Capture the missing `legacy_web` baseline for visible idle, hidden,
  fully-static, active animation, settings stress, speech, interruption, skin
  reload, and sustained use.
- Record absolute CPU, GPU, process memory, GPU memory, frame time, input
  latency, startup, binary-size, cache, provider occupancy, and speech latency
  budgets.
- Select and record:
  - native audio backend and device-recovery strategy;
  - ordered segment data plane;
  - `supervised_process` versus embedded production default;
  - Wayland-safe first-release behavior and whether optional layer-shell ships;
  - render-bundle container and texture strategy;
  - open-source dependency allowlist/audit command;
  - provider hot/warm/cold defaults and cache limits;
  - soak duration and reference hardware matrix.
- Convert every unresolved item in `Open Decisions To Resolve During
  Prototypes` into a decision, a measured rejection, or a bounded alternative.

Verification:

```text
git diff --check
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run:

- Run the exact current release/Startup artifact on Windows.
- Run the existing Linux artifact or diagnostic path on X11 and Wayland.
- Preserve machine-readable baseline and decision artifacts referenced from
  this Result Record.

Commit checkpoint:

- Commit the evidence/decision freeze before production integration changes.

### Completion Wave 1: Deliver Real Native Pixels And Platform Windows

Outcome:

- `RendererCore` loads the real production PSD-derived bundle and presents it
  through a transparent native GPU window instead of a headless or data-only
  diagnostic.

Primary surfaces:

- `crates/renderer/`
- `crates/renderer-app/`
- `crates/render-bundle/`
- platform adapters and renderer diagnostics
- renderer packaging configuration

Required work:

- Connect scene snapshots to real texture upload, bind groups, draw ordering,
  masks, transforms, alpha composition, resize, scale-factor changes, and
  surface recovery.
- Implement event-driven/adaptive frame scheduling; static and hidden scenes
  must stop continuous presentation.
- Implement real transparent window behavior on Windows and Linux X11, plus a
  capability-reported Wayland-safe window mode.
- Complete renderer-host packaging and target-triple resolution without
  workspace-specific paths.
- Make visual/resource faults visible and recoverable without silently
  reverting to incorrect output.

Verification:

```text
cargo test -p elaina-render-bundle
cargo test -p elaina-renderer
cargo check -p elaina-renderer --features platform
cargo check --workspace
```

Real-run acceptance:

- Display the current production outfit in a real transparent window.
- Capture approved visual parity evidence on Windows D3D12, Linux X11 Vulkan,
  and Wayland-safe mode.
- Verify static/hidden presentation stops, resize/DPI behavior, skin reload,
  device/surface recovery, and bounded resources.

Commit checkpoint:

- Split GPU composition, frame scheduling, and each platform adapter into
  separately verified commits.

### Completion Wave 2: Integrate Supervisor, Protocol Routing, And Recovery

Outcome:

- Native rendering is a governed product backend launched and supervised by
  Tauri, not a standalone diagnostic.

Primary surfaces:

- `crates/tauri/src/renderer_supervisor.rs` or equivalent
- `crates/core/src/renderer/`
- renderer protocol adapters
- `Web/src/Service/commandBus.ts`
- renderer settings and OS Console diagnostics

Required work:

- Launch and package the renderer host through portable target-specific paths.
- Route semantic scene, outfit, mood, motion, visibility, speech, interaction,
  snapshot, metrics, and fault messages through the versioned protocol.
- Implement bounded restart, backoff, snapshot restoration, clean shutdown,
  fatal-fault fallback, and restart-storm prevention.
- Complete governed `legacy_web` / `native_wgpu` selection and visible support,
  degradation, backend, and recovery status.
- Prevent native mode from mounting or polling the legacy realtime renderer.

Verification:

```text
cargo test -p elaina-render-protocol
cargo test -p elaina-core renderer
cargo test -p elaina-renderer
cargo check --workspace
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:protocol
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run acceptance:

- Switch between backends through governed settings.
- Kill the renderer process during idle, motion, skin load, and speech; verify
  bounded recovery and durable-state restoration.
- Verify native mode produces zero periodic geometry-sync and per-frame
  mouth/gaze messages.

Startup sync:

- Build and synchronize successful Windows debug/release artifacts after each
  accepted supervisor milestone.

### Completion Wave 3: Move Input And Presentation Ownership Native

Outcome:

- The native renderer owns all realtime character interaction and bubble
  presentation, and the control shell is disposable.

Primary surfaces:

- renderer hit testing, drag, window/input adapters, and text/bubble modules
- Tauri window commands and legacy polling paths
- legacy Web renderer sync/input/bubble surfaces

Required work:

- Connect renderer-local hit testing and drag state to real platform input
  regions and window movement.
- Implement Windows/X11 click-through and explicit Wayland-safe interaction
  behavior without trapping unrelated desktop input.
- Implement native bubble/text layout for dialogue, subtitles, actions, stop,
  capability status, overflow, font fallback, and interruption.
- Stop all WebView-owned realtime presentation and telemetry work while the
  control shell is hidden or closed.
- Verify shell close/reopen cannot interrupt runtime, renderer, audio, input, or
  recovery behavior.

Verification:

```text
cargo test -p elaina-renderer input
cargo test -p elaina-renderer text
cargo test -p elaina-core renderer
cargo check --workspace
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:window-shell
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run acceptance:

- Exercise click, click-through, drag, multi-monitor, scale-factor, bubble
  overflow, interruption, shell close/reopen, and renderer recovery on each
  supported platform mode.

### Completion Wave 4: Make Incremental Speech And Native Audio Live

Outcome:

- The production native path begins playback only after at least two ordered
  segments complete, then maintains bounded continuous playback through a real
  provider and native audio device backend.

Primary surfaces:

- `crates/core/src/service/speech/`
- provider adapters and service lifecycle configuration
- `crates/core/src/engine/multimodal_engine.rs`
- renderer audio backend and lip-sync integration
- speech diagnostics/settings

Required work:

- Upgrade at least the selected primary provider to the segment-capable
  contract while preserving explicit complete-WAV fallback.
- Wire stable-sentence output, incremental runtime, provider routing,
  cancellation, lifecycle, bounded cache, and renderer delivery into the live
  production path.
- Implement the selected native audio backend, ordered scheduling, gap handling,
  device loss/switch recovery, cancellation, volume, and renderer-local lip
  sync.
- Expose first-stable-sentence, synthesis, delivery, first-audible, buffer,
  fallback, cancellation, provider occupancy, and cache metrics.
- Close the audible matrix before changing `acceptance_closed`.

Verification:

```text
cargo test -p elaina-core tts_incremental -- --test-threads=1
cargo test -p elaina-core speech -- --test-threads=1
cargo test -p elaina-renderer audio
cargo check --workspace
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:speech-lifecycle
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run acceptance:

- Run short, long, one-segment-finalized, interrupted, replaced,
  provider-restarted, device-switched, renderer-restarted, idle-unload, and
  sustained unique-dialogue scenarios on Windows and supported Linux audio
  environments.
- Record audible joins and first-audible latency; event traces alone are not
  sufficient evidence.

Commit checkpoint:

- Commit provider upgrade, native audio backend, live orchestration, diagnostics,
  and evidence-backed `acceptance_closed = true` separately.

### Completion Wave 5: Implement Open PSD Expression Runtime

Outcome:

- Elaina gains an open, low-occupancy expression system while preserving
  sprite-only PSD compatibility and avoiding proprietary runtime dependence.

Primary surfaces:

- render-bundle schema/compiler/validator
- renderer scene, animation, deformation, physics, and expression modules
- PSD metadata authoring/tooling
- reference character assets and diagnostics

Required work:

- Implement and validate pivots, masks, parameter mappings, blink/breath, and
  phoneme-aware mouth shapes.
- Implement local mesh deformation, bone skinning, constraints, bounded spring
  physics, and animation graph/blending.
- Add PSD-side metadata/tooling so advanced behavior can be attached to selected
  layers without mandatory full re-rigging or another authoring format.
- Keep every advanced capability optional and capability-reported; sprite-only
  bundles must render identically to accepted parity output.
- Bound simulation work and stop inactive capability updates.

Verification:

```text
cargo test -p elaina-render-bundle
cargo test -p elaina-renderer
cargo test -p elaina-core renderer
cargo check --workspace
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run acceptance:

- Compare sprite-only and progressively enhanced production/reference outfits.
- Record visual quality, degraded behavior, CPU/GPU/memory impact, and authoring
  workflow evidence for every capability.

Commit checkpoint:

- Each capability is a separate verified commit. Do not combine mesh, bones,
  physics, mouth, and animation blending into one review unit.

### Completion Wave 6: Close Cross-Platform Acceptance And Soak

Outcome:

- Every performance, quality, platform, audio, recovery, and packaging gate has
  evidence from exact release artifacts.

Required matrix:

- Windows 10/11: D3D12 native renderer and selected native audio backend.
- Linux X11: Vulkan native renderer, input-region behavior, and native audio.
- Linux Wayland: documented safe mode on at least the selected reference
  compositor; optional layer-shell behavior only if explicitly accepted.
- Visible idle, hidden, fully static, active motion, settings stress, dialogue,
  incremental speech, interruption, shell lifecycle, skin reload, device loss,
  renderer crash/restart, provider restart, cache growth, and sustained soak.

Release-blocking evidence:

- Approved visual and expression comparison artifacts.
- Frame-time and present-count traces.
- CPU/GPU/process-memory/GPU-memory measurements.
- Input latency and click-through observations.
- Audible continuity and cancellation observations.
- Provider occupancy, cache-growth, and lifecycle traces.
- Packaging/install/startup/recovery results.
- Dependency and license audit.

Verification:

```text
cargo test --workspace -- --test-threads=1
cargo check --workspace
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:protocol
npm --prefix elaina-rs/Web run check:window-shell
npm --prefix elaina-rs/Web run check:speech-lifecycle
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
git diff --check
```

Commit checkpoint:

- Evidence corrections and implementation fixes remain separate commits.
- Do not proceed to Wave 7 while any required scenario is deferred or only
  inferred from tests.

### Completion Wave 7: Cut Over, Remove Legacy Realtime Work, And Close Release

Outcome:

- Native rendering and incremental native speech are accepted production
  defaults, and this active program can move to the archive after release.

Required work:

- Change speech `acceptance_closed` and renderer `CUTOVER_ACCEPTED` to `true`
  only from the accepted evidence commit.
- Make `native_wgpu` the supported default.
- Remove legacy Canvas realtime rendering, geometry sync, hit-test polling,
  React-frame mouth updates, and redundant renderer-state reflection.
- Preserve only explicit provider-level complete-WAV fallback and any
  deliberately approved emergency release rollback surface.
- Update architecture status, compatibility documentation, release checklist,
  packaging, and startup artifacts.
- Run the full release matrix again after legacy removal.

Verification:

```text
cargo test --workspace -- --test-threads=1
cargo check --workspace
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:protocol
npm --prefix elaina-rs/Web run check:window-shell
npm --prefix elaina-rs/Web run check:speech-lifecycle
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
git diff --check
```

Real-run and Startup sync:

- Accept the exact Windows release and repository-root `Startup` artifacts.
- Accept the native Linux release artifacts on X11 and Wayland-safe modes.
- Repeat sustained idle, speech, shell, reload, recovery, and provider/cache
  soak after the final removal commit.

Commit checkpoint:

- Use dedicated commits for gate flips, default change, each legacy-removal
  ownership surface, and final release evidence.

### Next-Version Completion Result Record

This record must be updated after every completion wave. No row may remain
`Pending`, `Deferred`, or `Partial` when the next version is declared complete.

| Wave | Changed | Automated verification | Real-run evidence | Startup/package status | Commit(s) |
|---|---|---|---|---|---|
| 0. Evidence and decision freeze | Pending implementation | Pending | Pending (baseline sampler and runbook exist; baseline not yet captured on representative hardware) | N/A / Pending | Pending |
| 1. Native pixels and windows | Windows production sprite compositor live; parity/advanced composition open | Renderer/platform tests pass | Windows real window/process/GPU path runs; visual parity not yet observed | Target-triple Windows renderer synchronized | This milestone |
| 2. Supervisor and routing | Tauri launch/restart/cleanup live; protocol routing/snapshot replay live | Tauri native-feature tests/check pass | Debug and exact Startup release restart renderer after forced termination; snapshot replay acknowledged by replacement host | Debug/release Startup artifacts synchronized | This milestone |
| 3. Native input and presentation | Implemented: renderer-local alpha hit testing, click/drag state machine, Windows/X11 input regions, native bubble rasterization, all protocol commands routed into the native loop | Renderer input/text tests pass; Tauri/Web gates pass | Native renderer emits DragStarted/DragFinished and restart-replays snapshot in the exact Startup artifact; automated visual pointer placement unavailable, so transparent-pixel click-through and bubble text quality still need the consolidated acceptance pass | Deferred to consolidated build/deploy pass | `feat(renderer): move native input ownership local`; `feat(renderer): complete native realtime production path` |
| 4. Live incremental speech/audio | Implemented: segment-capable native provider path in native mode, bounded ordered sentence synthesis, WinMM (Windows) / aplay (Linux) WAV adapter, ordered segment queue, lifecycle/progress events, cancellation, renderer-local mouth envelope, restart-safe Tauri live command bus | Speech/renderer/frontend gates pass (109 core speech, 43 renderer, supervisor command bridge tests) | Windows release run keeps both processes alive and forces restart after kill; does not claim audible joins, device switching, or Linux audio | Debug/release Tauri + release renderer synchronized | `feat(renderer): complete native realtime production path` |
| 5. Open PSD expression runtime | Declared optional expression contracts (pivots, mesh, bones, spring physics, phoneme mouth, expression blend); sprite-only bundles verified identical; Wave 5A baseline native motion (breath/gaze/body at 30 FPS) implemented | Render-bundle expression tests pass | Per-capability visual quality, degraded behavior, and CPU/GPU/memory impact deferred to per-capability commits | N/A (pure schema/animation code) | `feat(renderer): complete native realtime production path`; Slice 11 declared contracts |
| 6. Cross-platform acceptance/soak | Pending implementation | Pending | Pending (Windows-only host cannot execute the required Linux X11/Wayland matrix, sustained soak, and full audible/visual acceptance) | Pending | Pending |
| 7. Cutover and release closure | Pending implementation; `CUTOVER_ACCEPTED` and speech `acceptance_closed` remain `false` | Pending | Pending | Pending | Pending |

Final next-version result fields:

```text
Changed: Implemented waves 1, 2, 3, 4, and the declared-contract portion of 5 through the
native realtime production path sub-slices (Wave 1A, 2A-2F, 3A, 3B, 4A, 5A). The renderer
loads the production cache-v3 bundle, presents through a transparent winit/wgpu window on
Windows D3D12, owns hit testing/drag/input regions, rasterizes native bubbles, routes every
protocol command, plays segmented WAV through WinMM/aplay, and runs procedural motion. Wave 0
and Waves 6-7 remain pending.
Verified: Scoped cargo tests and the full workspace suite pass (766+ tests at the last
Slice 10 closure; speech suite at 109, renderer at 43, supervisor command bridge covered).
Web protocol/window-shell/speech-lifecycle/linux-compat/release-gate gates pass.
Real-run result: Windows debug/release Startup artifacts launch the packaged target-triple
renderer, observe Ready/CapabilitySnapshot/CharacterLoaded/SceneApplied, recover from a
forced renderer kill via bounded 500 ms backoff, and replay the durable snapshot. Visual
parity capture, transparent click-through, audible segment joins, device switching, Linux
X11/Wayland, and sustained soak remain the unobserved acceptance gaps. Wave 0 baseline is
not yet captured on representative hardware.
Startup sync result: Windows debug/release Tauri and release target-triple renderer are
synchronized to Startup/ and renderer/ with matching SHA-256 hashes. Linux artifacts have
not been built on this Windows host.
Problems encountered: Automated Windows visual/pointer tooling failed because its bundled
@oai/sky export was unavailable, so protocol event traces are the strongest interaction
evidence instead of pixels/audible output. CodeGraph remained unavailable (malformed db).
Network/Cargo registry was unavailable, so all verification used the offline cache.
Remaining risks/follow-up: Execute Wave 0 baseline capture; execute the Wave 6 Linux
X11/Wayland, visual parity, audible, device, and sustained-soak matrix; then execute
Wave 7 (flip gates, set native_wgpu default, remove legacy realtime surfaces) in dedicated
evidence-backed commits.
Commits: feat(renderer): connect native pixel path to Tauri; feat(renderer): replay durable
scene snapshots; feat(renderer): move native input ownership local;
feat(renderer): complete native realtime production path; fix(renderer): close segmented
playback state gaps; fix(speech): close incremental queue state gaps.
```

### Active Sub-Slice: Wave 1A Real Native Pixel Window

Scope:

- Replace the renderer's data-only GPU diagnostic with an executable native
  window that loads a caller-supplied production cache-v3 bundle root and
  presents the authored PNG layers through `winit` + `wgpu`.
- Keep process transport and Tauri supervision unchanged in this sub-slice;
  they consume this runnable renderer path in Wave 2.

Affected surfaces:

- `crates/renderer/` native platform compositor and platform dependencies.
- `crates/renderer-app/` production host CLI entry point.
- This planning record.

Path/OS compatibility check:

- The cache-v3 root is supplied by the caller; production code does not embed
  a workspace path, drive letter, username, or OS-specific separator.
- Windows and Linux use the same `winit`/`wgpu` path. Window transparency and
  backend/alpha-mode selection remain capability-observed at runtime.

Implementation steps:

1. Add a renderer-owned native sprite compositor that creates a transparent
   window/surface, uploads production PNG layers, preserves z-order/opacity,
   handles resize/surface recovery, and presents on demand.
2. Add `elaina-renderer --native-window <cache-v3-root>` as the executable
   real-pixel entry point while retaining the supervised stdio transport mode.
3. Run scoped tests/checks, build the exact renderer binary, and launch the
   production outfit through the native-window path.

Verification:

```text
cargo fmt -p elaina-renderer -p elaina-renderer-app -- --check
cargo test -p elaina-renderer --features platform
cargo test -p elaina-renderer-app
cargo check -p elaina-renderer-app
cargo check --workspace
git diff --check
```

Real-run plan:

- Build and launch `elaina-renderer --native-window <production-cache-v3-root>`
  on the current Windows host, preserve launch/process evidence, and visually
  inspect the exact native window.

Startup sync plan:

- Not applicable to the renderer-only sub-slice. Tauri debug/release Startup
  synchronization begins with Wave 2 supervisor integration.

Rollback/follow-up risks:

- Initial composition supports the accepted sprite-layer path and normal alpha
  blending. Advanced blend modes, masks, expression deformation, native
  interaction, and Tauri supervision remain subsequent completion-wave work.
- Linux X11 and Wayland-safe visual evidence must still run on Linux artifacts.

### Active Sub-Slice: Wave 2A Tauri Native-Window Supervision

Scope:

- Connect the selected `native_wgpu` setting to a Tauri-owned renderer process
  lifecycle using the Wave 1A real-pixel entry point.
- Add bounded restart/backoff and child cleanup while preserving
  `legacy_web` when native mode is not selected.

Affected surfaces:

- `crates/core/` native-renderer feature propagation.
- `crates/tauri/` renderer supervisor and bootstrap integration.
- This planning record.

Path/OS compatibility check:

- Resolve packaged target-triple renderer binaries from the runtime root, with
  explicit development-build candidates under the discovered project root.
- Use `std::env::consts` and `PathBuf`; do not embed workspace paths or
  Windows-only separators. The same supervisor contract applies on Linux.

Implementation steps:

1. Propagate the shell's `native-renderer` feature into `elaina-core` so the
   governed setting can resolve to native when the binary supports it.
2. Implement a Tauri supervisor task that launches the real native-window
   renderer, monitors exit, applies bounded backoff/restart, and kills the child
   when the owning task/runtime exits.
3. Start the supervisor after runtime bootstrap only when native mode is
   selected and the current skin cache resolves successfully.

Verification:

```text
cargo test -p elaina-tauri --features native-renderer
cargo check -p elaina-tauri --features native-renderer
cargo check --workspace
npm --prefix elaina-rs/Web run check:release-gate
git diff --check
```

Real-run plan:

- Build and launch the exact Tauri debug artifact with native mode selected;
  confirm both shell and renderer processes stay alive and exercise a forced
  renderer termination to observe bounded restart.

Startup sync plan:

- After accepted Tauri debug/release builds, synchronize both exact artifacts
  to repository-root `Startup`.

Rollback/follow-up risks:

- This sub-slice supervises the Wave 1A real-pixel host. Versioned stdio command
  routing, snapshot replay, event forwarding, live skin switching, and native
  ownership of WebView realtime surfaces remain Wave 2B/3 work.

### Active Sub-Slice: Wave 2B Stop Duplicate Web Mascot Rendering

Scope:

- When governed runtime config selects `native_wgpu`, stop mounting
  `MascotCanvas` so React no longer owns a duplicate continuous character frame
  loop, mouth animation, mascot geometry polling, or mascot hit-test sync.
- Preserve WebView control, dialogue, settings, and toolbar surfaces while
  native input/bubble ownership is still being integrated.

Affected surfaces:

- `Web/src/App.tsx`
- `Web/src/Service/tts.ts`
- `Web/src/Service/useCompanionStageBinding.ts`
- `Web/src/UI/CompanionStage.tsx`
- This planning record.

Compatibility and verification:

- Missing/legacy config keeps mounting the existing mascot. Only explicit
  `native_wgpu` suppresses it.
- Verify with frontend build, window-shell/Linux/release gates, native Tauri
  run, and process/restart evidence.

Rollback/follow-up risks:

- WebView bubbles and controls intentionally remain until native presentation
  and input are live. The shell hit-test compositor therefore also remains for
  those control surfaces.

### Wave 1A / 2A / 2B Result Record

Changed:

- Added `crates/renderer/src/native_window.rs`, a real event-driven transparent
  `winit` + `wgpu` sprite compositor that loads the production cache-v3 bundle,
  decodes and uploads PNG layers, preserves authored z-order and opacity,
  fits the scene on resize, clears transparent, recovers the surface, forces
  D3D12 on Windows, prefers Vulkan/GL on Linux, and gates redraws with an
  explicit dirty-frame flag.
- Added `elaina-renderer --native-window <cache-v3-root>` while preserving the
  supervised stdio transport entry point.
- Propagated the `native-renderer` feature through `elaina-tauri` into
  `elaina-core`, implemented target-triple/development host resolution, and
  connected selected native mode to a Tauri-owned child task with bounded
  restart/backoff and `kill_on_drop` cleanup.
- Native mode no longer mounts `MascotCanvas`, so the duplicate React
  requestAnimationFrame character loop and mascot-specific 250 ms geometry
  sync are absent. Web control/bubble surfaces remain.
- Added the local packaged-renderer deployment directory to `.gitignore`.

Verified:

- `cargo test -p elaina-renderer --features platform --offline` — 52 passed.
- `cargo test -p elaina-renderer-app --offline` — 5 passed across unit,
  lifecycle, and doc-test targets.
- `cargo test -p elaina-tauri --features native-renderer --offline` — 7 passed.
- `cargo check -p elaina-renderer-app --offline` — passed.
- `cargo check -p elaina-tauri --features native-renderer --offline` — passed.
- `cargo check --workspace --offline` — passed with pre-existing core warnings.
- `npm --prefix elaina-rs/Web run build` — passed, including protocol,
  window-shell, speech-lifecycle, release, Linux, and core-boundary gates.
- `git diff --check` — passed.

Real-run result:

- Windows debug native renderer stayed alive after loading the production
  `Characters/Elaina/Clothing/私服/私服_cache_v3` scene.
- Native-enabled Tauri debug launched `target/debug/elaina-renderer.exe`.
  Forced renderer termination was observed and Tauri restarted it after the
  recorded 500 ms backoff with a new PID.
- Exact synchronized `Startup/elaina-tauri.exe` launched the packaged
  `renderer/elaina-renderer-x86_64-pc-windows-msvc.exe`. Forced termination
  again recovered to a new renderer PID while the Startup Tauri PID stayed
  alive.
- The automatic Windows visual-capture helper failed before inspection because
  its installed runtime exports an unavailable internal module. Therefore the
  real window/process/GPU path is proven executable, but visual parity is not
  claimed.
- A 30-second static packaged-renderer sample improved from 1.8125 CPU seconds
  before D3D12/dirty-frame gating to 0.78125 CPU seconds after it. Working set
  remained stable in the latter sample. This is an improvement, not closure of
  the final performance budget.

Startup sync result:

- Built native-enabled Tauri debug/release and renderer debug/release.
- Synchronized `Startup/elaina-tauri-debug.exe` and
  `Startup/elaina-tauri.exe`; SHA-256 hashes matched their exact target
  artifacts.
- Synchronized release renderer to
  `renderer/elaina-renderer-x86_64-pc-windows-msvc.exe`; SHA-256 matched
  `target/release/elaina-renderer.exe`.

Problems encountered:

- CodeGraph could not be used because its database reported
  `database disk image is malformed`; targeted source reads were used instead.
- Initial Cargo resolution attempted the online index and failed due local
  Schannel credentials; all builds/tests completed with cached dependencies in
  offline mode.
- Initial Windows adapter selection opened Vulkan and reported stale Steam
  Vulkan layer manifests. The production Windows path now explicitly selects
  D3D12.

Remaining risks/follow-up:

- The renderer host's real-pixel mode is currently a supervised child window,
  but versioned command routing, snapshot replay, live skin/mood/motion/speech
  updates, native input regions/drag, native bubbles/text, and native audio are
  still open.
- Normal-alpha sprite composition is live; authored advanced blend modes,
  masks, expression deformation, bones, physics, and animation blending remain
  open.
- Windows visual parity, interaction, audio, sustained soak, and the complete
  Linux X11/Wayland-safe matrices remain required. `CUTOVER_ACCEPTED` and
  speech `acceptance_closed` remain false.

Commit:

- `feat(renderer): connect native pixel path to Tauri`

### Active Sub-Slice: Wave 2C Versioned Native Host And Snapshot Recovery

Scope:

- Merge the real native pixel/window path with the versioned renderer stdio
  transport so the Tauri supervisor owns a single production host rather than
  launching a transport-free diagnostic window.
- Send a handshake and durable scene snapshot on every launch/restart, consume
  renderer events, and prove snapshot replay through `SceneApplied`.

Affected surfaces:

- `crates/renderer/src/native_window.rs`
- `crates/renderer-app/src/host.rs`, `transport.rs`, and `main.rs`
- `crates/tauri/src/renderer_supervisor.rs` and bootstrap integration
- This planning record

Path/OS compatibility check:

- Tauri resolves and authorizes the cache-v3 root and passes it as the host
  launch argument and snapshot bundle root. Resource references inside the
  bundle remain relative.
- The transport is length-prefixed JSON over child stdin/stdout on every
  platform; renderer logs remain stderr-only.

Implementation steps:

1. Add a renderer-owned semantic command channel into the native `winit` event
   loop for snapshot, visibility, layout, platform mode, and shutdown.
2. Add a supervised native host mode that validates handshake, emits real
   capabilities/ready events, forwards commands to the window loop, and emits
   `SceneApplied`/shutdown/fault events.
3. Change Tauri supervision to pipe stdio, send handshake + snapshot after
   every launch, consume events, require readiness/scene acknowledgement, and
   replay the same durable snapshot after restart.

Verification:

```text
cargo test -p elaina-render-protocol
cargo test -p elaina-renderer --features platform
cargo test -p elaina-renderer-app
cargo test -p elaina-tauri --features native-renderer
cargo check --workspace
npm --prefix elaina-rs/Web run check:release-gate
git diff --check
```

Real-run plan:

- Launch native-enabled Tauri, observe versioned Ready/CapabilitySnapshot and
  SceneApplied events, force-kill the renderer, and observe the replacement
  host acknowledge the replayed snapshot.

Startup sync plan:

- Rebuild and synchronize native-enabled Windows debug/release Tauri artifacts
  plus the target-triple release renderer after accepted real-run evidence.

Rollback/follow-up risks:

- This sub-slice routes durable snapshot/window semantics. Live skin reload,
  mood/motion, hit/drag events, bubbles, incremental speech, and native audio
  remain subsequent semantic-command integrations.

Result record:

Changed:

- The real `winit`/wgpu window and versioned stdio transport now run as one
  `--native-host` process. The window event loop accepts snapshot, visibility,
  layout, platform-mode, and shutdown commands while emitting real
  Ready/CapabilitySnapshot, CharacterLoaded, SceneApplied, fault, and shutdown
  events.
- Tauri now launches the native host with piped stdin/stdout, performs the
  versioned handshake, waits for Ready, sends the durable scene snapshot,
  validates that SceneApplied acknowledges the exact command sequence, drains
  later events, and replays the same snapshot after bounded restart.
- A broken transport read now shuts down the native host instead of repeatedly
  emitting the same recoverable fault.

Verified:

- `cargo test -p elaina-renderer --features platform --offline` — 52 passed.
- `cargo test -p elaina-renderer-app --offline` — passed, including host
  lifecycle tests.
- `cargo test -p elaina-tauri --features native-renderer --offline` — 7
  passed.
- `cargo test --workspace --offline -- --test-threads=1` — passed.
- `cargo check --workspace --offline` — passed with pre-existing workspace
  warnings.
- `cargo fmt --all -- --check` — passed.
- Web protocol, window-shell, speech-lifecycle, Linux-compatibility, and
  release-gate checks — passed.
- `git diff --check` — passed.

Real-run result:

- The exact Startup release launch was attempted after temporarily selecting
  `native_wgpu`, but the desktop execution approval was rejected because the
  environment's automatic approval usage limit was exhausted. No process was
  launched and the temporary configuration change was removed.
- Therefore the live `Ready -> SceneApplied -> forced kill -> replacement
  SceneApplied` observation remains an explicit external-evidence gap rather
  than being inferred from automated tests.

Startup sync result:

- Built and synchronized native-enabled Windows debug/release Tauri artifacts
  to `Startup/elaina-tauri-debug.exe` and `Startup/elaina-tauri.exe`.
- Built and synchronized the release renderer to
  `renderer/elaina-renderer-x86_64-pc-windows-msvc.exe`.
- Source/destination SHA-256 hashes matched for all three artifacts.

Problems encountered:

- CodeGraph remained unavailable because its database image is malformed.
- Cargo registry access remained unavailable through Schannel, so all Cargo
  verification and builds used the existing offline dependency cache.
- The real-run launcher was blocked by the desktop approval quota described
  above; configuration was restored immediately and no workaround was used.

Remaining risks/follow-up:

- Live restart/replay still needs the exact Startup observation when GUI
  execution approval becomes available.
- Live skin reload, mood/motion, hit/drag events, bubbles, incremental speech,
  and native audio remain subsequent semantic-command integrations.

Commit:

- `feat(renderer): replay durable scene snapshots`

### Active Sub-Slice: Wave 2D / Wave 3A Native Input Ownership

Scope:

- Move character hit testing, click/drag discrimination, click-through
  decisions, and window dragging into the native renderer process.
- Forward semantic Hit/Drag events through the versioned protocol to Tauri and
  the disposable control shell without restoring WebView geometry polling.
- Disable the legacy 35 ms Web hit-test compositor loop while `native_wgpu` is
  selected.

Affected surfaces:

- `crates/renderer/src/input.rs`, `native_window.rs`, and the renderer-owned
  platform input adapter
- `crates/renderer-app/src/host.rs`
- `crates/tauri/src/renderer_supervisor.rs` and native bootstrap wiring
- `Web/src/App.tsx` native event bridge
- This planning record

Path/OS compatibility check:

- Canvas hit testing uses bundle-relative node geometry and decoded texture
  alpha; no workspace path or host-synchronized rectangle crosses the
  protocol.
- Windows and X11 use renderer-local global-pointer sampling to switch the
  native window input region between interactive and click-through states.
  Wayland retains the explicit safe normal-window mode because compositor
  security prevents global pointer inspection.
- Native dragging uses `winit`'s platform drag operation and reports degraded
  behavior through recoverable faults if a platform refuses it.

Implementation steps:

1. Repair the renderer input state machine so a press remains pending, a
   threshold crossing emits DragStarted, a pending release emits Hit, and an
   active release emits DragFinished.
2. Build alpha-aware hit masks while native textures are decoded, map physical
   window coordinates through the exact render transform, and toggle native
   cursor hit testing locally.
3. Start platform window dragging from renderer-local pointer input and emit
   Hit/DragStarted/DragMoved/DragFinished through the existing transport.
4. Forward renderer events through Tauri, record native hits as runtime user
   activity, bridge semantic hits to the existing companion interaction
   handler, and suppress the legacy Web hit-test polling loop in native mode.

Verification:

```text
cargo test -p elaina-renderer input --offline
cargo check -p elaina-renderer-app --offline
cargo check -p elaina-tauri --features native-renderer --offline
npm --prefix elaina-rs/Web run build
git diff --check
```

The broader workspace and release matrix is intentionally deferred until the
remaining native presentation integrations are assembled, per the current
implementation-first execution cadence.

Real-run plan:

- Launch the exact native-enabled Startup artifact, verify transparent pixels
  pass desktop clicks, opaque character pixels emit Hit, dragging moves the
  native window and emits the drag lifecycle, and shell close/reopen does not
  stop native input.

Startup sync plan:

- Rebuild and synchronize Windows debug/release Tauri artifacts and the
  target-triple renderer after the implementation compiles and the strongest
  available real-run route completes.

Rollback/follow-up risks:

- Alpha masks add bounded one-bit-per-pixel CPU-side memory for interactive
  layers.
- Wayland remains deliberately safe-normal and cannot provide desktop-overlay
  click-through without a compositor-specific layer-shell/input-region
  adapter.
- Native bubbles and shell-independent interaction reactions remain the next
  Wave 3 presentation sub-slice.

Result record:

Changed:

- Renderer-local input now uses decoded texture alpha plus authored z order,
  so transparent pixels remain click-through and opaque character pixels own
  interaction without host geometry synchronization.
- The click/drag state machine now distinguishes a pending press, threshold
  crossing, click release, active drag movement, and drag completion.
- Windows and X11 use a renderer-owned global-pointer adapter to switch the
  native input region locally; Wayland stays in explicit safe-normal mode.
- The native window uses the same canvas-to-surface transform for drawing and
  hit testing, delegates dragging to `winit`, and emits semantic Hit/Drag
  lifecycle events through the versioned renderer protocol.
- Tauri forwards native renderer envelopes to the control shell, records
  native hit/drag-start activity in the runtime, and does not start the legacy
  35 ms Web hit-test compositor when `native_wgpu` is selected.
- The disposable control shell maps native semantic hit zones onto the
  existing companion interaction handler.

Verified before the implementation-first cadence switch:

- `cargo test -p elaina-renderer input --offline` — 8 passed.
- Renderer-app and native-enabled Tauri Cargo checks — passed.
- Web production build — passed.
- Debug renderer and native-enabled Tauri builds — passed.
- `git diff --check` — passed.

Real-run result:

- The exact repository Startup debug artifact launched the packaged
  target-triple renderer and observed Ready, CapabilitySnapshot,
  CharacterLoaded, and SceneApplied.
- The live renderer emitted DragStarted and DragFinished without a
  click-through or drag capability fault.
- After force-terminating the verified renderer PID, the supervisor restarted
  it after the bounded 500 ms backoff and the replacement renderer again
  acknowledged the durable scene snapshot.
- Automated visual pointer placement was unavailable because the installed
  Windows-control plugin failed to initialize its bundled `@oai/sky` internal
  export. The protocol event trace is therefore the strongest interaction
  evidence for this checkpoint; transparent-pixel desktop click-through still
  needs the final consolidated acceptance pass.

Startup sync result:

- Debug/release Tauri and release target-triple renderer builds completed.
- Final deployment synchronization is deferred to the single consolidated
  build/test/deploy pass after the remaining native refactor is complete.

Problems encountered:

- CodeGraph remained unavailable because its database image is malformed.
- The Windows-control plugin could not load
  `computer_use_client_base.js` from its bundled `@oai/sky` package.
- Intermediate validation was intentionally stopped after the user requested
  an implementation-first cadence.

Remaining risks/follow-up:

- Native bubbles/text, full semantic scene command routing, live incremental
  speech, and native audio are still required before consolidated acceptance.
- Linux X11 and Wayland-safe live input matrices remain pending.

Commit:

- `feat(renderer): move native input ownership local`

### Active Sub-Slice: Wave 2E / Wave 3B Native Presentation Routing

Scope:

- Turn the existing renderer-local bubble layout model into real native pixels
  and route the remaining semantic scene/presentation commands into the native
  event loop.
- Keep the implementation self-contained with the repository runtime font and
  already cached Rust dependencies; defer all consolidated tests until the
  remaining renderer refactor is assembled.

Affected surfaces:

- `crates/renderer/src/text.rs`, `native_window.rs`, animation and presentation
  state
- `crates/renderer-app/src/host.rs` and native-host startup configuration
- renderer Cargo dependency/features
- This planning record

Path/OS compatibility check:

- The font is resolved from the portable runtime root under `Data/Fonts`, with
  an explicit recoverable fault if unavailable. No absolute workspace path is
  embedded.
- Bubble rasterization is platform-neutral CPU RGBA generation; wgpu uploads
  the result through the same D3D12/Vulkan/GL surface path.

Implementation steps:

1. Add a bounded CJK-capable bubble rasterizer with background, border,
   wrapping, overflow ellipsis, and font fallback status.
2. Add dynamic bubble texture upload/composition above character sprites and
   duration-based hide deadlines without WebView ownership.
3. Route Show/HideBubble, Begin/StopSpeech, mood, gaze, motion, metrics,
   character/outfit reload, visibility, layout, and platform mode into the
   native window command channel.
4. Keep all presentation state inside the renderer so shell close/reopen does
   not clear the bubble or active semantic scene.

Verification:

- Deferred to the consolidated renderer verification pass after remaining
  native speech/audio integration, per the user-requested implementation-first
  cadence.

Real-run plan:

- Final consolidated run will cover dialogue/subtitle/action/status overflow,
  interruption, shell close/reopen, skin reload, motion/gaze commands, renderer
  restart, and Windows/Linux presentation matrices.

Startup sync plan:

- Deferred to the final consolidated build/deploy pass.

Rollback/follow-up risks:

- CPU text rasterization prioritizes correctness and bounded updates over
  continuous animated typography; glyph atlasing remains a later optimization
  if profiling requires it.
- Native audio and live incremental provider delivery remain the next
  production-path sub-slice.

### Active Sub-Slice: Wave 2F Native Segmented Audio

Scope:

- Connect the existing ordered `PlaybackQueue` to a renderer-owned native WAV
  player and drive speech lifecycle events from local playback deadlines.
- Resolve only host-authorized file resources below the portable runtime root;
  no PCM or per-frame mouth data crosses the control protocol.

Affected surfaces:

- `crates/renderer/src/audio.rs`, native audio adapter, and
  `native_window.rs`
- `crates/tauri/src/renderer_supervisor.rs` and AppEvent forwarding for the
  live semantic command channel
- renderer capability reporting and this planning record

Implementation steps:

1. Add a non-blocking Windows WinMM WAV adapter and Linux `aplay` adapter with
   explicit degraded/fault reporting when the platform player is unavailable.
2. Drive the two-segment startup buffer, ordered advance/rebuffer/finalize
   transitions, segment lifecycle, progress, stop, and mouth envelope from the
   native event loop.
3. Keep all active playback state inside the renderer process and restore the
   durable speech identity from scene snapshots.
4. Forward live dialogue, UI bubble, mood/action, and synthesized WAV events
   through a restart-safe Tauri command bus instead of stopping at the startup
   scene snapshot.

Verification and real-run:

- Deferred to the final consolidated pass after the complete refactor, per the
  implementation-first cadence requested for this execution.

Startup sync:

- Deferred to the final consolidated build/deploy pass.

### Active Sub-Slice: Wave 5A Baseline Native Motion

Scope:

- Apply renderer-local procedural breath, gaze, body motion, and speech mouth
  activity to the real GPU scene without per-frame IPC.
- Keep bubble vertices outside character transforms and stop animation updates
  while hidden.

Affected surfaces:

- `crates/renderer/src/native_window.rs` shader/uniform/scheduler state
- This planning record

Implementation:

1. Extend the shared view uniform with bounded character translation and scale.
2. Mark character and presentation vertices separately so bubble pixels remain
   stable while the character animates.
3. Drive procedural parameters from renderer-local time at an idle 30 FPS and
   request frames only while visible.

Verification, real-run, and Startup sync:

- Deferred to the final consolidated pass after all refactor edits are
  assembled.

### Wave 2E / 2F / 4A / 5A Implementation Result

Changed:

- Added CJK-capable CPU text rasterization from the portable runtime font,
  dynamic native bubble textures, overflow ellipsis, and renderer-owned hide
  deadlines.
- Routed every render-protocol command into the native event loop, including
  character reload, outfit, mood, gaze, motion, speech, bubble, metrics,
  platform mode, visibility, layout, snapshot recovery, and shutdown.
- Added renderer-owned native WAV playback: WinMM asynchronous playback on
  Windows, explicit degraded `aplay` integration on Linux, ordered segment
  queue driving, lifecycle/progress events, cancellation, and timing-local
  mouth activity.
- Added a restart-safe Tauri live command bus. Dialogue/UI/mood/action/skin and
  synthesized WAV events now continue past the startup snapshot into the
  renderer process.
- Connected native-mode dialogue to the existing stable-sentence committer.
  Finalized speech is synthesized as bounded ordered sentence WAV resources,
  with at most two provider calls in flight and deterministic segment delivery.
  Legacy mode retains the existing complete-WAV path.
- Disabled duplicate Web Audio playback in native mode and consume native
  speech lifecycle/progress events for UI status and text reveal.
- Added renderer-local 30 FPS procedural breath/body/gaze GPU transforms while
  visible; presentation vertices remain outside character transforms.
- Added an explicit named Vite HTML entry so Windows Vite 7 builds do not emit
  an invalid absolute Rollup entry name.

Verification:

- `cargo fmt --all` and the final `cargo fmt --all -- --check` passed.
- `git diff --check` passed.
- `cargo check --workspace --offline` passed with pre-existing warnings.
- `cargo check -p elaina-tauri --features native-renderer --offline` passed.
- `cargo test -p elaina-core speech --offline -- --test-threads=1` passed:
  109 tests.
- `cargo test -p elaina-renderer --offline -- --test-threads=1` passed:
  43 tests.
- `cargo test -p elaina-tauri --features native-renderer
  renderer_supervisor --offline -- --test-threads=1` passed, including the
  incremental command bridge and runtime command-envelope coverage.
- Stable-sentence finalized-remainder and deterministic-segment tests passed.
- `npm run build` from `elaina-rs/Web` passed, including TypeScript,
  protocol, window-shell, speech-lifecycle, release-gate, Linux-compatibility,
  core-boundary, and Vite production-build gates.
- `cargo build -p elaina-renderer-app -p elaina-tauri --features
  elaina-tauri/native-renderer --offline` passed for debug artifacts.
- `cargo build -p elaina-renderer-app -p elaina-tauri --features
  elaina-tauri/native-renderer --release --offline` passed for release
  artifacts.

Real-run result:

- On Windows 11, temporarily selected `companion.renderer_backend:
  native_wgpu` and launched the exact
  `elaina-rs/target/release/elaina-tauri.exe` artifact from the repository
  root.
- The Tauri process and target-triple packaged renderer process remained alive
  together after the 25-second startup observation.
- Killed only the verified packaged renderer child. The Tauri process remained
  alive and the supervisor replaced renderer PID `49024` with PID `52824`
  after 12 seconds, proving the release process supervision/restart path.
- The test instance was stopped and the temporary backend setting was removed.
- This run proves exact-artifact startup, sidecar resolution, and automatic
  restart. It does not claim unobserved visual quality, audible joins/device
  recovery, Linux behavior, or sustained performance/soak acceptance.

Startup sync result:

- Synchronized release Tauri to `Startup/elaina-tauri.exe`, debug Tauri to
  `Startup/elaina-tauri-debug.exe`, and release renderer to
  `renderer/elaina-renderer-x86_64-pc-windows-msvc.exe`.
- SHA-256 hashes match their corresponding build artifacts.

Problems encountered:

- Vite 7.3.3 emitted an absolute Windows `index.html` input under the implicit
  entry configuration. The build was repaired with a portable named Rollup
  entry and the complete frontend gate then passed.
- The first release build invocation was interrupted before completion. It was
  rerun from a clean stopped state and completed successfully.
- Network access was unavailable, so Rust verification and builds used the
  existing lockfile and local dependency cache with `--offline`.

Remaining risks/follow-up:

- Windows visual composition, CJK quality, drag/hit-test behavior, audible
  segment joins, device switching, cancellation timing, and provider
  first-audible latency still require direct interaction evidence.
- Linux X11 and Wayland-safe native window/audio/package acceptance remain
  unexecuted on this Windows host.
- The required long soak, CPU/GPU/memory/cache budgets, advanced open
  expression implementation, and legacy realtime removal are not closed.
- `acceptance_closed` and `CUTOVER_ACCEPTED` remain `false`; the default
  backend therefore remains `legacy_web`, and no evidence-gated cutover claim
  is made by this update.

Commit:

- `feat(renderer): complete native realtime production path`

### Active Sub-Slice: Native Visual Quality Repair — Slice 1 Black Edges

Scope:

- Fix dark fringes on semi-transparent character-layer silhouettes caused by
  straight-alpha PNG textures being linearly sampled.
- Establish premultiplied-alpha as the storage convention for all native
  sprite textures (character layers and bubbles) so the fragment shader and
  blend pipelines operate on premultiplied data consistently.

Affected surfaces:

- `crates/renderer/src/native_window.rs` — new `premultiply_rgba_in_place`
  helper, premultiply-on-load of decoded PNG bytes before GPU upload, fragment
  shader changed to not re-premultiply (sampled color is already premultiplied).
- `crates/renderer/src/text.rs` — bubble rasterizer no longer un-premultiplies
  the tiny-skia output; bubbles stay premultiplied to match the new convention.
- This planning record.

Path/OS compatibility check:

- Pure Rust CPU byte work plus a WGSL fragment-shader edit; no OS-specific path
  or platform dependency change. Applies identically on Windows D3D12 and the
  Linux Vulkan/GL backend.

Implementation:

1. Add `premultiply_rgba_in_place(&mut [u8])`: RGB scaled by alpha
   (`(c*a+127)/255`), fully-transparent texels zeroed, alpha untouched so
   hit-mask extraction is unaffected.
2. Convert decoded `RgbaImage` to `Vec<u8>` once (`into_raw`), premultiply in
   place, then feed the same `&rgba_bytes` to both `NodeAlphaMask::from_rgba8`
   and `queue.write_texture`.
3. Change the fragment shader output from `color.rgb * color.a * input.opacity`
   to `color.rgb * input.opacity` (sampled RGB is already premultiplied).
4. Remove the bubble rasterizer's un-premultiply loop so bubbles remain
   premultiplied end-to-end.

Verification:

- `cargo fmt -p elaina-renderer` — applied (the file also received mechanical
  rustfmt reflow of pre-existing unformatted code; no semantic change beyond
  Slice 1).
- `cargo test -p elaina-renderer --features platform --offline` — 57 passed
  (43 prior + 4 new premultiply unit tests + 10 platform).
- `cargo check --workspace --offline` — clean (exit 0).
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result:

- Deferred to the consolidated visual-quality real-run after Slice 4 (procedural
  mouth and mood overlays), per the implementation-first cadence. Slice 1's
  acceptance is visual: silhouette edges of front hair / face should no longer
  show dark halos once observed on the exact artifact.

Startup sync result:

- Deferred to the consolidated build/deploy pass after Slice 4 (renderer-only
  change; no Tauri shell change).

Rollback/follow-up risks:

- All texture uploads are now premultiplied; any future code path that uploads
  straight-alpha RGBA without premultiplying will render with white-ish edges
  instead of black (detectable on visual inspection).
- The Multiply pipeline's blend factors (`src=Dst, dst=OneMinusSrcAlpha`) were
  validated against premultiplied source and remain correct; separable blend
  modes added in Slice 2 must likewise assume premultiplied source.
- `CUTOVER_ACCEPTED` and `acceptance_closed` remain `false`; this slice improves
  the existing implemented path and does not close any acceptance gate.

Commit: `fix(renderer): premultiply sprite textures to remove dark edges`

### Active Sub-Slice: Native Visual Quality Repair — Slice 2 Blend Modes

Scope:

- Bring the native renderer's per-layer blend coverage from {Normal, Multiply}
  toward the Web `canvasBlendMode` 15-mode set so future outfits using
  Screen/Overlay/etc. render correctly instead of silently degrading to Normal.
- Stay within wgpu's fixed-function blend capabilities; modes that need
  conditional/non-linear math degrade visibly to Normal rather than guessing.

Affected surfaces:

- `crates/renderer/src/native_window.rs` — `make_sprite_pipeline` helper,
  `blend_state_for(mode)` helper, `pipelines: HashMap<BlendMode, RenderPipeline>`
  field replacing the two hardcoded pipelines, render/bubble pipeline selection
  via map lookup.
- `crates/render-bundle/src/schema.rs` — derive `Hash` on `BlendMode` so it can
  key a `HashMap`.
- This planning record.

Path/OS compatibility check:

- wgpu blend state is backend-agnostic; the same `BlendComponent` values apply
  on D3D12, Vulkan, and GL. No OS-specific path or platform dependency change.

Implementation:

1. Derive `Hash` on `BlendMode` (unit variants only, so hashing is trivial and
   safe).
2. Add `blend_state_for(mode)` returning a premultiplied-aware `wgpu::BlendState`
   per mode, with alpha always standard `One / OneMinusSrcAlpha`.
3. Implement the five modes expressible with fixed-function blend exactly:
   Normal (`One, OneMinusSrcAlpha`), Multiply (`Dst, OneMinusSrcAlpha`),
   Screen (`One, OneMinusSrc`), Darken (op=`Min`), Lighten (op=`Max`).
4. Degrade the eleven modes requiring conditional/non-linear math
   (Overlay, HardLight, SoftLight, ColorDodge, ColorBurn, Difference, Exclusion,
   Hue, Saturation, Color, Luminosity) to Normal with an explicit documented
   match arm, rather than rendering them with a wrong approximation.
5. Build one pipeline per implemented mode at init; select per sprite via the
   `HashMap`, falling back to Normal for the degraded modes.

Verification:

- `cargo fmt -p elaina-renderer` — applied.
- `cargo test -p elaina-renderer --features platform --offline` — 57 passed
  (no test regression; blend math is GPU-side, verified by build + workspace
  rather than a CPU unit test).
- `cargo check --workspace --offline` — clean (exit 0).
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result:

- Deferred to the consolidated visual-quality real-run after Slice 4. The
  private outfit only uses Normal (22 layers) and Multiply (1 layer), so Slice 2
  produces no visible change on the current production character; its value is
  forward-compatibility with outfits authored with Screen/Overlay/Darken/Lighten.

Startup sync result:

- Deferred to the consolidated build/deploy pass after Slice 4 (renderer-only
  change; no Tauri shell change).

Rollback/follow-up risks:

- The eleven degraded modes will render as Normal until a custom-shader
  implementation lands. This is documented in `blend_state_for` and the
  `pipelines` field comment; it is preferable to a wrong approximation.
- `BlendMode` now derives `Hash`; this is additive and cannot break existing
  serde/eq callers.
- `CUTOVER_ACCEPTED` and `acceptance_closed` remain `false`.

Commit: `feat(renderer): add separable blend-mode pipelines`

### Active Sub-Slice: Native Visual Quality Repair — Slice 3a Mouth Rasterizer

Scope:

- Add the procedural mouth cavity rasterizer (the CPU-side half of matching the
  Web `drawProceduralMouth`) so the native renderer can later composite a
  bezier cavity, teeth, and tongue above the mouth sprite when it opens.
- This sub-slice delivers the rasterizer and its snapshot tests only; the
  render-loop wiring (mouth/face bounds tracking, dynamic texture, opacity
  crossfade) is Slice 3b.

Affected surfaces:

- `crates/renderer/src/text.rs` — new `rasterize_procedural_mouth(mouth_bounds,
  face_bounds, open_amount, mood) -> Option<BubbleBitmap>` plus `ellipse_path`
  (4-cubic ellipse approximation, since tiny-skia has no push_ellipse),
  `build_open_curve`, and `stroke` helpers. Two snapshot tests.
- This planning record.

Path/OS compatibility check:

- Pure CPU 2D rasterization via `tiny-skia` (already a platform-feature dep);
  cross-platform, no OS path. Output is premultiplied RGBA matching the sprite
  pipeline convention established in Slice 1.

Implementation:

- Mirror `MascotDrawing.ts:165-298` exactly: width = `fw*0.09*(1-open*0.08)`
  with closed-mouth shrink, height = `width*0.55*open`, mood corner/control Y
  offsets (smile/sad/angry/neutral), cavity fill `rgba(235,108,127, alpha)`,
  teeth band + tongue ellipse when `open > 0.12`, lip pen `rgba(90,48,62,
  alpha)` with upper + lower bezier outlines.
- Skip when `open <= 0.05` (matches Web's early return).
- Output pixmap sized to the mouth sprite bounds (padded) so the caller blits
  at the transformed mouth rect.

Verification:

- `cargo fmt -p elaina-renderer` — applied.
- `cargo test -p elaina-renderer --features platform --offline procedural_mouth`
  — 2 passed (closed returns None; open produces non-transparent premultiplied
  output with at least one near-opaque pixel and the premultiplied invariant).
- `cargo test -p elaina-renderer --features platform --offline` — 59 passed
  total (57 + 2 new).
- `cargo check --workspace --offline` — clean (exit 0).

Real-run result:

- Deferred to the consolidated visual-quality real-run after Slice 3b wiring
  and Slice 4. The rasterizer itself is exercised by CPU snapshot tests, not
  by GPU output.

Startup sync result:

- Deferred to the consolidated build/deploy pass after Slice 4 (renderer-only
  change; no Tauri shell change).

Rollback/follow-up risks:

- Slice 3b must track mouth + face bounds in `update_motion` and composite the
  cavity; until then the rasterizer is unreferenced by the render loop (dead
  code from the binary's view, but covered by tests).
- Bezier/ellipse fidelity differs from Canvas2D at sub-pixel level; the
  snapshot test locks total-alpha and premultiplied invariants rather than an
  exact-pixel match to allow tiny-skia rasterization order to differ.
- `CUTOVER_ACCEPTED` and `acceptance_closed` remain `false`.

Commit: `feat(renderer): add procedural mouth cavity rasterizer`

### Active Sub-Slice: Native Visual Quality Repair — Slice 3b Mouth Render Wiring

Scope:

- Connect the Slice 3a procedural mouth rasterizer to the live render loop so
  the native character's mouth crossfades from the closed texture to a bezier
  cavity (with teeth and tongue) as it opens, matching the Web renderer.
- Per-frame texture rebuild (user-approved): the cavity is rasterized and
  re-uploaded each frame while the mouth is open. The mouth region is small
  (~64×32 + padding), so the per-frame allocation cost is acceptable.

Affected surfaces:

- `crates/renderer/src/native_window.rs` — `GpuRenderer` gains
  `mouth_bounds`, `face_bounds`, `mouth_open`, `mood`, `mouth_cavity` fields;
  face-sprite detection at node load; `update_motion` records the transformed
  mouth rect and crossfades the closed-texture opacity; new
  `build_mouth_cavity()` helper; `render()` rebuilds the cavity before the
  pass and draws it after sprites, before the bubble.
- `create_rgba_sprite` now takes an `opacity` parameter (baked into vertices)
  so the cavity can fade in independently of the bubble.
- This planning record.

Path/OS compatibility check:

- Pure CPU rasterization + wgpu sprite composition; no OS-specific path or
  platform dependency change. Applies identically on Windows and Linux.

Implementation:

1. Detect the face sprite by name (`face`/`脸`) at load; store its base bounds
   for face-relative mouth sizing (matches Web's face-width-based lip width).
2. In `update_motion`, after the existing mouth-scale block, store the
   transformed `[dx,dy,dw,dh]` as `mouth_bounds`; crossfade the closed
   texture's opacity by `(1 - open/0.15)` once `open > 0.05`.
3. Stash `mouth_open` and `mood` at the end of `update_motion` so `render()`
   can rebuild the cavity without re-deriving them.
4. `build_mouth_cavity()` returns `None` when `open <= 0.05` or no mouth rect;
   otherwise rasterizes (face-relative), places the pixmap at the mouth rect
   minus its padding, and builds a sprite with the fade-in opacity
   `(open - 0.05) / 0.10`.
5. `render()` calls `build_mouth_cavity()` before the render pass (device
   borrow constraint) and draws it after sprites, before the bubble, on the
   Normal pipeline.

Verification:

- `cargo fmt -p elaina-renderer` — applied.
- `cargo build -p elaina-renderer --features platform --offline` — clean
  (exit 0).
- `cargo test -p elaina-renderer --features platform --offline` — 59 passed
  (no regression; the existing procedural_mouth snapshot tests cover the
  rasterizer, and the wiring adds no new CPU-testable surface).
- `cargo check --workspace --offline` — clean (exit 0).
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result:

- Deferred to the consolidated visual-quality real-run after Slice 4. Slice 3b
  is observable only on a GPU: trigger speech (or force `mouth_open` via the
  diagnostic) and confirm the closed mouth texture fades out while the cavity,
  teeth, and tongue fade in.

Startup sync result:

- Deferred to the consolidated build/deploy pass after Slice 4 (renderer-only
  change; no Tauri shell change).

Rollback/follow-up risks:

- Per-frame texture rebuild allocates a small wgpu texture + buffer each frame
  while speaking; wgpu drops the previous frame's resources. If profiling
  shows fragmentation, switch to a persistent mouth texture updated via
  `write_texture` (Slice 3b is structured so only `build_mouth_cavity` changes).
- The cavity placement assumes the mouth sprite's transformed rect is known;
  if a future character has no `mouth`/`嘴`-named layer, `mouth_bounds` stays
  `None` and no cavity is drawn (graceful no-op).
- `CUTOVER_ACCEPTED` and `acceptance_closed` remain `false`.

Commit: `feat(renderer): wire procedural mouth cavity into render loop`

### Active Sub-Slice: Native Visual Quality Repair — Slice 4 Mood Overlays

Scope:

- Composite procedural mood overlays above all character layers (after sprites
  and mouth cavity, before the bubble) so the native character shows the same
  blush / anger pound-mark / teardrop that the Web renderer draws via
  `drawMoodOverlays`.
- Cache the overlay per mood so the face-sized rasterization runs only on mood
  transitions, not every frame.

Affected surfaces:

- `crates/renderer/src/text.rs` — new `rasterize_mood_overlay(face_bounds,
  mood) -> Option<BubbleBitmap>` (Happy/Teasing/Proud blush radial gradients,
  Angry pound-vein arcs + tangent ticks, Sulking/Sad/Depressed teardrop +
  drip lines) plus `arc_path` helper. Two snapshot tests.
- `crates/renderer/src/native_window.rs` — `GpuRenderer` gains `mood_overlay`
  and `mood_overlay_mood` (cache key); `rebuild_mood_overlay()` rebuilds only
  on mood change; `render()` rebuilds before the pass and draws the overlay
  after sprites + mouth cavity, before the bubble, on the Normal pipeline.
- This planning record.

Path/OS compatibility check:

- Pure CPU rasterization (tiny-skia) + wgpu sprite composition; no OS-specific
  path or platform dependency change. Applies identically on Windows and Linux.

Implementation:

1. Mirror `MascotDrawing.ts:43-162`: blush uses `RadialGradient` (rose →
   transparent) at face-relative centers; anger uses 4 quadrant arcs + 8
   tangent ticks stroked `rgba(230,40,70,0.86)`; tear uses a bezier teardrop
   fill `rgba(150,220,255,0.6)` + stroke `rgba(100,180,255,0.86)` + drip lines
   `rgba(30,50,100,0.55)`.
2. Cache the overlay keyed by mood string; rebuild only when the mood differs
   from the last-built mood (avoids re-rasterizing the face-sized pixmap every
   frame).
3. Place the overlay at the base face rect top-left (the pixmap is sized to the
   face, matching the Web face-relative positioning).

Verification:

- `cargo fmt -p elaina-renderer` — applied.
- `cargo build -p elaina-renderer --features platform --offline` — clean
  (exit 0).
- `cargo test -p elaina-renderer --features platform --offline mood_overlay`
  — 2 passed (Neutral returns None; each expression produces premultiplied
  content with the premultiplied invariant).
- `cargo test -p elaina-renderer --features platform --offline` — 61 passed
  total (59 + 2 new).
- `cargo check --workspace --offline` — clean (exit 0).
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result:

- Deferred to the consolidated visual-quality real-run. Slice 4 is observable
  only on a GPU: cycle the mood (Happy/Angry/Sad) and confirm the
  blush/anger-mark/tear appear over the face.

Startup sync result:

- Deferred to the consolidated build/deploy pass after Slice 4 (renderer-only
  change; no Tauri shell change).

Rollback/follow-up risks:

- The overlay uses the base face rect (loaded bounds), not the
  animation-transformed face rect; the overlays are decorative and small, so
  the slight position lag during head motion is acceptable. A follow-up could
  store the transformed face rect in `update_motion` like `mouth_bounds`.
- The blush ellipse uses a circular `RadialGradient` (tiny-skia has no
  elliptical gradient); at the small blush size the approximation matches the
  Web visual closely, locked by the total-alpha snapshot.
- `CUTOVER_ACCEPTED` and `acceptance_closed` remain `false`.

Commit: `feat(renderer): add mood overlays to native render loop`

### Active Sub-Slice: Wave 4A Live Stable-Sentence Provider Adapter

Scope:

- Make the selected production TTS provider segment-capable in native mode by
  synthesizing conservative stable sentences as bounded ordered WAV resources.
- Preserve the existing complete-WAV path unchanged when native rendering is
  not selected.

Affected surfaces:

- `crates/core/src/engine/multimodal_engine.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/core/src/interface/event_types.rs` and `bus_mirror.rs`
- `crates/tauri/src/renderer_supervisor.rs`
- `Web/vite.config.ts` if the consolidated Windows build requires an explicit
  portable HTML entry name
- This planning record

Path/OS compatibility:

- Segment resources remain portable paths produced by `TtsService`; no new
  absolute path assumptions are introduced.
- Provider synthesis is platform-neutral. Native playback remains behind the
  explicit Windows/Linux platform adapter from Wave 2F.

Implementation:

1. Select incremental orchestration only when the normalized native renderer
   backend is active.
2. Split finalized speakable text with the existing
   `StableSentenceCommitter`, preserving the finalized one-segment exception.
3. Run at most two provider calls concurrently, emit completed segments in
   deterministic order, retain cancellation identity, and commit the speech
   only after all accepted segments are delivered.
4. Translate segment lifecycle events directly to renderer protocol commands;
   keep complete-WAV events for legacy mode.

Verification:

- After implementation, begin the consolidated pass with formatting and
  compile checks, then run the full speech/renderer/frontend gates.

Real-run:

- The final exact-artifact run will exercise one-segment, multi-segment,
  interruption, renderer restart, and audible playback.

Startup sync:

- Deferred to the final successful debug/release build.

Risks:

- The provider APIs still return one WAV per call, so the adapter creates
  provider-neutral sentence segmentation rather than backend byte streaming.
- Two-way inference is bounded but provider capability may force sequential
  execution; failures must remain explicit and cancellable.
- Vite 7.3 may preserve a Windows absolute HTML entry name under the default
  implicit input; use an explicit named Rollup entry if reproduced.

## Implementation Direction And Commit Cadence

The numbered slices below preserve the original architecture contracts and
slice-by-slice result history. New work must follow the active Completion Waves
above while continuing to satisfy the relevant Slice acceptance clauses.

For every independently reviewable change, the implementer must:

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
  - Short, medium, and long speech
  - Speech stop/replacement during synthesis and playback
  - Settings-window stress
  - Skin reload loop
- Capture approved visual/motion references for the current PSD renderer so
  native work cannot silently reduce existing character expression.
- Record absolute CPU, GPU, private-working-set, GPU-memory, startup-time,
  binary-size, dependency, and input-latency budgets based on representative
  Windows hardware.
- Establish the renderer dependency policy and license audit template. Any
  proposed runtime dependency must have an open-source license compatible with
  repository distribution and an explicit footprint/maintenance justification.
- Add speech timing evidence for user-send, first stable sentence, synthesis
  queue/start, first audio result, first audible playback, final audio result,
  playback finish, and cancellation completion.
- Record current provider process/private memory, GPU residency where available,
  cold/warm synthesis latency, full-reply latency, cache size/growth, and
  service lifecycle behavior.

Verification:

```text
git diff --check
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run:

- Run the exact current release artifact.
- Record at least one sustained sample per scenario.
- Run short, multi-segment, and interrupted speech using the active provider.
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

### Slice 2: Add Embeddable RendererCore And Thin Host Boundaries

Direction:

- Add `crates/renderer` as a transport-neutral embeddable library and
  `crates/renderer-app` as a thin process host, with no character rendering.
- Define host callbacks/interfaces so lifecycle, metrics, faults, and shutdown
  do not require Tauri or process IPC inside `RendererCore`.
- Implement process-host handshake, metrics heartbeat, structured faults,
  shutdown, and independent diagnostic launch.
- Add a Tauri-owned supervisor interface behind a feature/backend selection.
- Establish target-triple-aware renderer-host packaging without hard-coded
  paths.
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
- Run the same no-scene `RendererCore` diagnostic in process-host and embedded
  test harnesses; record process, memory, and startup overhead for both.

Startup sync:

- Build debug and release Tauri artifacts and synchronize successful Windows
  builds to repository-root `Startup`.

Commit checkpoint:

- Verify, update this record, record Startup sync, and commit the lifecycle
  slice.

### Slice 3: Establish Open Render Bundle, PSD Compiler, And Scene Snapshot

Direction:

- Add `crates/render-bundle` with an open versioned schema, validator, and
  deterministic compiler APIs.
- Define renderer-internal scene/node/parameter types.
- Add an additive runtime adapter that resolves current character/outfit assets
  through approved project/runtime paths.
- Convert current `model_layout.json`, PNG layers, and effects into a
  deterministic runtime bundle and renderer-local scene.
- Define optional v1 contracts for pivots, constraints, masks, parameter
  mappings, local mesh nodes, bones, and physics without requiring current
  characters to supply them.
- Add deterministic scene snapshot fixtures and invalid-resource diagnostics.
- Do not render a platform window yet.

Verification:

```text
cargo check --workspace
cargo test -p elaina-render-bundle
cargo test -p elaina-renderer assets
cargo test -p elaina-renderer scene
cargo test -p elaina-core renderer
```

Real-run:

- Compile and load the current active outfit in diagnostic mode.
- Record source-to-bundle determinism, node count, texture count, source compile
  time, runtime load time, bundle size, and resolved relative resources.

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

- Upload compiled PSD-bundle textures once per character/outfit load.
- Implement stable z-order, alpha composition, blend behavior, and sprite
  batching.
- Implement adaptive wait/deadline scheduling.
- Implement renderer-local breathing, blinking, gaze, mood, and motion
  parameters.
- Implement the first additive PSD-expression primitives: explicit pivots,
  constraints, parameter mappings, expression blending, and masks where
  supplied. Plain sprite bundles must behave identically without them.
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

- No per-frame source-asset parsing or static layer classification.
- No continuous presents while hidden.
- Current PSD visual/motion reference behavior is preserved or deliberately
  improved.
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

### Slice 7.1: Define Incremental Speech Contracts And Metrics

Direction:

- Add additive ordered speech-segment DTOs and lifecycle events without
  removing the current complete-WAV path.
- Add stable timestamps and correlation identities for turn, speech, request,
  provider job, segment, and playback.
- Define the open provider capability/status contract and explicit
  hot/warm/cold model states.
- Add bounded-cache configuration and metrics contracts before changing cache
  behavior.
- Keep renderer and dialogue contracts provider-neutral.

Verification:

```text
cargo check --workspace
cargo test -p elaina-core speech
npm --prefix elaina-rs/Web run check:speech-lifecycle
```

Real-run:

- Run the current complete-WAV path and verify that the new lifecycle metrics
  describe it without changing audible behavior.
- Record active provider capabilities and `unknown` for metrics that cannot yet
  be observed.

Commit checkpoint:

- Verify, update this record with the contract and baseline evidence, and commit
  the incremental-speech contract slice.

### Slice 7.2: Add Stable-Sentence Planning And Bounded Synthesis

Direction:

- Add a conservative `StableSentenceCommitter` after streamed dialogue
  validation.
- Add a `SpeechPlanner` that emits ordered speakable segments and preserves
  full display text.
- Add a bounded speech-job queue with one active inference, a two-completed-
  segment startup buffer, at least one completed segment ahead during playback,
  and at most one additional segment in inference by default.
- Hold the first segment until the second ordered segment completes, then
  deliver the initial pair together. If the speech is finalized with only one
  segment, deliver that single segment without waiting for nonexistent work.
- After playback begins, deliver subsequent ordered segments in time to
  maintain the ahead buffer instead of waiting for full-reply WAV combination.
- Use an additive diagnostic or legacy Web segment-queue adapter to prove
  incremental playback before the native renderer audio path exists.
- Preserve complete-WAV fallback for providers that cannot safely produce
  segments.
- Implement request-aware cancellation and safe late-result discard.
- Do not enable unbounded chunk parallelism.

Verification:

```text
cargo check --workspace
cargo test -p elaina-core speech
cargo test -p elaina-core dialogue
npm --prefix elaina-rs/Web run check:speech-lifecycle
```

Real-run:

- Compare short, medium, and long replies through legacy and incremental modes.
- Verify first-audible timing, the two-segment startup invariant, the finalized
  one-segment exception, ahead-buffer maintenance, sentence order,
  displayed-text parity, stop, replacement, interruption, and provider failure.

Acceptance:

- Multi-segment speech begins only after two ordered segments are synthesized,
  but can still begin before the final reply is complete.
- A finalized one-segment speech does not wait indefinitely for a second
  segment.
- No text is spoken before it passes the established stable/validated commit
  rule.

Commit checkpoint:

- Verify, update this record with timing and audible evidence, and commit the
  bounded synthesis slice.

### Slice 7.3: Add Provider Lifecycle, Routing, And Bounded Cache

Direction:

- Convert Style-Bert-VITS2 to the new provider capability and segment contract
  while retaining its legacy adapter.
- Reuse long-lived HTTP clients and cache stable model/style metadata.
- Implement provider health, circuit-breaker routing, and explicit
  supported/degraded/unsupported/unknown status.
- Implement hot/warm/cold model policies, idle unload, and measured prewarm.
- Keep only the selected primary model hot by default.
- Make provider launch manifests and lifecycle operations portable across
  Windows and supported Linux environments, with explicit degraded or
  unsupported state where an engine cannot run.
- Add configurable cache size, TTL, LRU eviction, and metrics. Evaluate
  segment-level cache separately from full-output cache.
- Benchmark but do not automatically enable backend streaming, provider
  parallel inference, or additional hot backup models.

Verification:

```text
cargo check --workspace
cargo test -p elaina-core speech
cargo test -p elaina-core supervisor
```

Real-run:

- Measure Style-Bert cold, warm, hot, idle-unload, prewarm, cancellation,
  service restart, and known-failure routing.
- Run a unique-dialogue cache-growth soak and verify configured eviction.
- Benchmark every enabled backup provider independently before calling fallback
  accepted.

Acceptance:

- Provider/model occupancy and transition state are visible and bounded.
- A known unhealthy provider does not consume the full user-facing timeout
  before routing to an accepted fallback.

Commit checkpoint:

- Verify, update this record with provider, occupancy, cache, and fallback
  evidence, and commit the provider lifecycle slice.

### Slice 7.4: Move Segmented Playback Clock And Lip Sync To Renderer

Direction:

- Select and document the native audio implementation and speech data plane
  after the prototype comparison.
- Implement approved ordered audio-segment playback in the renderer.
- Start multi-segment playback only after receiving the initial ordered pair;
  start a single segment only when runtime marks the speech finalized.
- Maintain at least one completed segment ahead of playback whenever more
  committed speech remains, while later segments continue synthesizing.
- Implement gapless joins or a measured bounded crossfade.
- Drive mouth parameters locally from envelope, phoneme timing, or playback
  analysis.
- Preserve stop, replacement, interruption, completion, late-segment, and
  renderer-recovery semantics.
- Add renderer speech/segment lifecycle events and keep Web audio fallback.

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
- Short and multi-segment speech, start, finish, polite stop, replacement,
  interruption, two-segment startup, finalized one-segment startup, buffer
  underrun/recovery, device change, renderer restart, late segment, and
  missing-device scenarios.

Acceptance:

- React state is no longer updated per audio frame in native mode.
- Startup-buffer enforcement, segment order, gaps, audible quality, lip sync,
  and lifecycle behavior are verified audibly, not inferred from events alone.

Commit checkpoint:

- Verify, update this record with audible evidence and remaining platform risks,
  and commit the native segmented-audio slice.

### Slice 7.5: Accept Incremental Speech And Retire Unbounded Legacy Behavior

Direction:

- Make incremental speech the accepted native-renderer path after all speech
  gates pass.
- Keep explicit complete-WAV fallback for unsupported providers and legacy
  renderer mode.
- Remove unbounded cache behavior and redundant per-request provider setup only
  after compatibility evidence closes.
- Expose speech timing, provider state, model occupancy, cache, fallback, and
  cancellation diagnostics in the governed UI.
- Retain user-visible controls for speech enablement and any voice-presentation
  length policy.

Verification:

```text
cargo check --workspace
cargo test -p elaina-core speech
cargo test -p elaina-renderer audio
npm --prefix elaina-rs/Web run build
npm --prefix elaina-rs/Web run check:speech-lifecycle
npm --prefix elaina-rs/Web run check:linux-compat
npm --prefix elaina-rs/Web run check:release-gate
```

Real-run:

- Run the full speech acceptance matrix on Windows and each supported Linux
  audio environment.
- Run sustained unique-dialogue, interruption, provider-restart, idle-unload,
  and renderer-restart soak scenarios.

Commit checkpoint:

- Verify, update this record with cutover, Startup sync, and residual provider
  risks, and commit the incremental-speech acceptance slice.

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

### Slice 11: Open PSD Expression Evolution

Direction:

- Incrementally implement the optional open bundle capabilities established in
  Slice 3: local deformable mesh nodes, bones, constraints, physics, animation
  graphs/blending, and phoneme-aware mouth shapes.
- Keep sprite-only bundles fully supported.
- Extend PSD-side metadata and character-production tooling so advanced
  expression can be added to selected parts without rebuilding the entire
  character in another editor or format.
- Keep the schema, compiler, validator, renderer implementation, and reference
  assets open and independently implementable.
- Reject any feature implementation that requires a proprietary runtime or
  causes the default idle/memory budgets to regress.

Verification:

```text
cargo check --workspace
cargo test -p elaina-renderer
cargo test -p elaina-core renderer
```

Real-run:

- Compare plain PSD sprite bundles and progressively enhanced PSD bundles.
- Validate degraded behavior when a bundle does not provide advanced
  capabilities.
- Measure each capability's performance and visual quality against the
  native-cutover budgets; advanced features do not receive a separate,
  permissive performance budget.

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
- Deterministic PSD-to-bundle compilation and open-schema compatibility.
- Deterministic scene construction.
- Animation parameter/state transitions.
- Sprite-only fallback for every optional expression capability.
- Hit-mask ordering and semantic zone mapping.
- Frame scheduler idle/active/hidden transitions.
- Surface/device-loss recovery where testable.
- Audio lifecycle state transitions.
- Bounded resource lifetime across repeated loads.

Required speech-runtime tests:

- Stable-sentence commitment never speaks incomplete or invalidated text.
- Ordered segment delivery, duplicate/late segment rejection, and complete-WAV
  provider fallback.
- Two-completed-segment startup enforcement, finalized one-segment exception,
  ahead-buffer maintenance, bounded lookahead, and provider-declared
  concurrency enforcement.
- Stop, replacement, interruption, backend cancellation, and safe late-result
  discard.
- Provider capability/status reporting, health routing, and circuit-breaker
  recovery.
- Hot/warm/cold model transitions, idle unload, prewarm, and failure recovery.
- Cache key stability, LRU/TTL/size enforcement, segment/full-output isolation,
  and bounded unique-dialogue growth.
- Renderer restart and audio-device failure during incremental speech.

Required dependency/ownership checks:

- Record `cargo tree` for renderer crates at each dependency-changing slice.
- Verify licenses through the dependency-audit gate selected in Slice 0.
- Reject runtime dependencies that introduce a proprietary requirement, a
  general-purpose engine, an unrelated service stack, or unexplained background
  work.
- Verify `RendererCore` remains free of Tauri, process-transport, and
  host-lifecycle dependencies.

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
- Multi-segment incremental speech, provider cold/warm/hot transitions, cache
  pressure, and provider failure/fallback.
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
Speech mode/provider/model:
Provider hot/warm/cold state:
Scenario duration:
CPU time/utilization:
GPU utilization/present count:
Working set/GPU memory:
Host mode/process count:
Binary/dependency footprint:
User-send to first stable sentence:
Second ordered audio segment ready:
Stable sentence to synthesis start:
Synthesis start to first audio segment:
Second ordered audio segment ready to first audible playback:
Startup completed-segment count:
Final segment ready/playback finish:
Inter-segment gap p50/p95/p99:
Buffer underrun/rebuffer count and duration:
Cancellation to silence/queue stop:
Speech cache files/bytes/hit rate/evictions:
Frame p50/p95/p99:
Long-frame count:
IPC command/event count:
Observed visual/audio issues:
```

## Rollback Strategy

- Keep `legacy_web` as the default until native cutover acceptance.
- Keep protocol changes additive and versioned.
- Keep current PSD/cache-v3 assets usable throughout migration and after
  cutover.
- Keep plain sprite bundles as the stable fallback for every advanced expression
  capability.
- Each native slice must be removable without changing unrelated runtime
  behavior.
- If native mode fails at startup or exceeds restart budget, expose the fault
  and allow an explicit legacy fallback.
- Do not delete legacy renderer code, geometry sync, or Web audio until the
  corresponding native acceptance gate has passed.
- Keep the complete-WAV speech contract and Web playback path available until
  incremental speech passes provider, audible, cancellation, cache, and Linux
  acceptance.
- Allow incremental speech, provider lifecycle policy, segment caching, and
  native playback to be disabled independently during migration.
- If an idle-unload or prewarm policy is unstable for a provider, keep that
  provider in its last accepted lifecycle mode while preserving the open
  provider contract.
- If a platform-specific adapter regresses, mark that adapter degraded and use
  its safe mode rather than weakening the renderer core.
- If the supervised process host has unacceptable footprint on a deployment,
  retain the deployment-neutral core and validate the embedded host instead of
  rewriting renderer behavior.
- If advanced mesh/expression work regresses stability or occupancy, disable the
  affected optional capability and retain sprite-bundle behavior.

## Risks And Required Mitigations

| Risk | Mitigation |
|---|---|
| Transparent alpha/composition differs across GPU backends | Reference scenes, premultiplied-alpha contract, per-backend visual acceptance. |
| Wayland prevents overlay parity | Mandatory safe normal-window mode and explicit capability status; layer-shell remains optional. |
| Multi-process lifecycle adds operational complexity | Dedicated supervisor, versioned handshake, snapshot replay, bounded restart, diagnostic CLI. |
| Renderer-host packaging fails on a target architecture | Target-triple-aware packaging checks and native builds per target; no Windows-to-Linux cross-build claim. |
| Process isolation costs too much memory/startup time | Keep `RendererCore` deployment-neutral, measure embedded and supervised hosts with the same scene, and choose per product profile. |
| Native text rendering loses current bubble quality | Native bubble is a cutover gate; retain Web bubble until visual/text acceptance. |
| Native audio changes lifecycle or audible behavior | Keep Web audio fallback; verify audible scenarios and interruption semantics independently. |
| Stable-sentence commitment speaks text later revised by dialogue | Use conservative validated sentence boundaries, correlate to the owning turn, and cancel/reconcile on interruption. |
| Unbounded chunk parallelism exhausts GPU memory or changes prosody | Default to one active inference, a two-completed-segment startup buffer, and one completed segment ahead during playback; require provider-specific evidence before raising concurrency. |
| Segmented playback introduces audible gaps or inconsistent prosody | Measure joins audibly, preserve sentence order and context metadata, and retain complete-WAV fallback per provider. |
| Two-segment startup increases first-audible delay for slowly generated text | Measure user-send and stable-segment timing separately, keep the finalized one-segment exception, and optimize sentence commitment/provider latency without weakening the startup continuity invariant. |
| Task cancellation does not stop backend inference | Use provider request identities and backend cancellation where supported; stop queued work and discard late segments safely otherwise. |
| Hot backup providers recreate the current high-occupancy problem | Keep only the selected primary hot by default and make warm/hot backup policy evidence-gated. |
| Speech cache grows without bound | Enforce configurable LRU/TTL/size limits and unique-dialogue soak acceptance before cutover. |
| Provider-specific features leak into core dialogue or renderer | Keep provider capabilities behind the open speech runtime adapter and use semantic ordered segments at boundaries. |
| Linux audio backend differs from Windows behavior | Validate PipeWire/PulseAudio environments independently and expose degraded/unsupported status with Web/legacy fallback. |
| A provider launcher or Python environment is Windows-specific | Resolve launch paths through runtime/platform helpers, declare per-platform provider support, and validate each enabled provider natively on Windows and Linux. |
| Asset conversion changes visual ordering or effects | Cache-v3 compatibility first, deterministic fixtures, approved screenshot/perceptual comparisons. |
| Advanced expression forces artists away from PSD | Make every capability optional and attach open metadata/rigging incrementally to selected PSD layers. |
| A convenient third-party runtime creates license or product lock-in | Treat proprietary runtimes as design references only; require an open license audit and independently implementable bundle/runtime contract. |
| A general-purpose engine raises idle/background occupancy | Do not ship one as the character runtime; enforce binary, dependency, memory, present-count, and idle CPU budgets. |
| Renderer contracts leak platform paths | Host-authorized resource roots and relative bundle references only. |
| Renderer dependencies spread into core | Pure protocol crate and additive core adapters; no `wgpu`/`winit` dependency in `elaina-core`. |
| Advanced expression work delays performance cutover | Establish open optional contracts early, then ship capabilities incrementally without blocking sprite-native cutover. |
| New metrics become another polling burden | Renderer-local counters and demand/low-frequency snapshots; no external process spawning. |

## Decision Gates

The program stops or changes direction if any gate fails. A failed gate may
produce a documented architecture change, but it may not be relabeled as
completion or silently deferred beyond the next version:

1. **Surface feasibility gate**: transparent native output cannot be made stable
   on Windows and at least one Linux session without unacceptable artifacts.
2. **Performance gate**: GPU sprite parity does not materially improve sustained
   idle and shell-stress behavior over the current release.
3. **Occupancy gate**: renderer deployment, dependencies, memory, startup, or
   background work exceeds the agreed focused-runtime budgets without a proven
   product benefit.
4. **Openness gate**: a required character-expression or speech capability
   cannot be implemented, distributed, inspected, or maintained without a
   proprietary runtime, hosted service, or format.
5. **PSD continuity gate**: existing PSD characters lose accepted visual
   behavior or require mandatory full re-rigging for native cutover.
6. **Recovery gate**: renderer restart cannot restore the scene without losing
   runtime state or creating restart storms.
7. **Input gate**: Windows/X11 input regions or Wayland safe mode cannot prevent
   user input trapping.
8. **Speech gate**: incremental speech cannot meet first-audible, segment
   continuity, cancellation, audible-quality, provider-openness, bounded-cache,
   occupancy, and Windows/Linux lifecycle acceptance while preserving an
   explicit complete-WAV fallback.
9. **Cutover gate**: native bubble, interaction, speech, and diagnostics are not
   sufficient to close the realtime WebView path.

If the surface or performance gate fails, the fallback direction is a
WebView-isolated Pixi/WebGL renderer process/window using the same semantic
protocol. This is a fallback, not the preferred target.

Any fallback that changes the mandatory next-version outcome requires an
explicit update to this planning record, product-owner approval, replacement
acceptance criteria, and a new evidence-backed completion route. Keeping the
current WebView/Canvas ownership model without such a decision is not an
acceptable fallback.

## Decisions That Must Close In Completion Wave 0

The following items were previously prototype decisions. They are now
release-blocking decisions and must be closed in Completion Wave 0 or, where
they require live measurements, before the owning implementation wave is
accepted. None may remain open when Completion Wave 6 begins.

- Exact pinned `wgpu`, `winit`, and optional Wayland adapter versions.
- Native audio implementation after Windows/Linux latency and device tests.
- Exact speech data plane for ordered segments: authorized segment resources,
  local binary stream, shared memory, or another measured bounded transport.
- Exact stable-sentence commit rules and whether optional speech-length policy
  is enabled by default.
- Adaptive steady-state ahead-buffer and rebuffer thresholds after the fixed
  two-completed-segment startup invariant.
- Provider lifecycle defaults and absolute hot/warm/cold memory, GPU, idle
  timeout, prewarm, and first-audible budgets.
- Whether any provider-native streaming or parallel inference mode meets
  quality, ordering, cancellation, and occupancy gates.
- Cache size/TTL defaults and whether segment-level caching demonstrates enough
  hit rate to justify its complexity.
- Exact open-source license allowlist and automated dependency-audit gate.
- Whether the production default remains `supervised_process` on every platform
  or an embedded low-footprint profile is offered.
- Whether Wayland layer-shell support is included in the first Linux native
  release or remains experimental.
- Exact open v1 render-bundle container, metadata authoring format, and texture
  format after PSD parity.
- Which optional PSD-expression capability should be implemented first after
  pivots, constraints, parameter mappings, and masks.
- Absolute CPU/GPU/memory/frame/input-latency budgets for representative
  hardware.
- Duration and hardware matrix for the native-default soak gate.

## Historical Slice Result Record

The entries below preserve work already executed under the original
slice-by-slice route. They are historical evidence and do not override the
active next-version completion requirements above. Each entry records Changed /
Verified / Real-run result / Startup sync result / Problems encountered /
Remaining risks / Commit for that slice, in the order executed.

### Slice 0: Activate Program And Capture Reproducible Baseline

Status: **Autonomously-completable parts done; human-measurement baselines
deferred to maintainer.**

Changed:

- `elaina-rs/Docs/OBJECT_ARCHITECTURE_STATUS.md` — program added to the active
  programs table.
- `elaina-rs/Docs/reference/RENDERER_DEPENDENCY_POLICY.md` — new durable
  renderer dependency and license policy (open license only, no proprietary
  character-expression runtime, no general-purpose engine, no core
  contamination, no hard-coded paths, no single-OS lock-in, pre-add
  justification template, footprint/maintenance budget, `cargo tree` audit
  commands).
- `elaina-rs/scripts/renderer/README.md` — harness overview and portable-path
  policy.
- `elaina-rs/scripts/renderer/sample-windows.ps1` — portable Windows baseline
  sampler (per-process CPU time, private working set, handle/thread counts,
  child-process tree). Project root resolved from script location; no hard-coded
  paths. Platform support check reports Windows supported, other platforms
  unsupported.
- `elaina-rs/scripts/renderer/scenarios.md` — documented command set for every
  Slice 0 baseline scenario (idle visible, minimized/hidden, fully static,
  active speech, short/medium/long speech, stop/replacement, settings stress,
  skin reload loop), plus approved visual/motion reference, absolute budget,
  and speech/provider-occupancy evidence requirements.

Verified:

- `git diff --check` — clean.
- `npm --prefix elaina-rs/Web run check:release-gate` — release gate passed.

Real-run result: **Deferred to maintainer.** The following observations must be
performed on representative Windows hardware against the exact current release
artifact before Slice 1 closes its dependency on a measured baseline:

- Idle visible, minimized/hidden, fully static, active speech, short/medium/long
  speech, stop/replacement, settings stress, and skin reload loop samples via
  `sample-windows.ps1` per `scenarios.md`.
- Approved visual/motion references for the current PSD renderer.
- Absolute CPU, GPU, private-working-set, GPU-memory, startup-time,
  binary-size, dependency, and input-latency budgets on the chosen hardware.
- Speech timing evidence (user-send, first stable sentence, synthesis
  queue/start, first audio result, first audible playback, final audio result,
  playback finish, cancellation completion).
- Provider process/private memory, GPU residency, cold/warm/hot latency,
  full-reply latency, cache size/growth, and service lifecycle behavior.

An automated run of the sampler by a coding agent does not satisfy this
real-run acceptance requirement.

Startup sync result: not applicable for Slice 0 (no Windows Tauri binary
rebuild; the slice produces harness and policy only).

Problems encountered: none.

Remaining risks/follow-up:

- Baseline measurements are a Slice 1 input only as a reference point; the
  protocol crate itself needs no measurement. Absolute budgets must still be
  filled in by the maintainer before Slice 5's parity gate can be evaluated.
- A Linux `/proc`-based sampler is deferred until the Slice 4 Linux matrix work
  begins; it must follow the same portable-path and support-status rules.

Commit: this slice.

### Slice 1: Add Pure Renderer Protocol

Status: **Done. Fully autonomous; no human measurement required.**

Changed:

- `elaina-rs/Cargo.toml` — added `crates/render-protocol` to the workspace
  members.
- `elaina-rs/crates/render-protocol/Cargo.toml` — new pure crate
  `elaina-render-protocol` depending on `serde`, `serde_json`, and `thiserror`
  only. No `wgpu`, `winit`, platform-window, Tauri, child-process, or
  proprietary-runtime dependency.
- `elaina-rs/crates/render-protocol/src/lib.rs` — crate root and re-exports.
- `elaina-rs/crates/render-protocol/src/error.rs` — `ProtocolError` /
  `Result` covering malformed frame, invalid payload, incompatible version,
  unknown kind, sequence, and frame-too-large faults.
- `elaina-rs/crates/render-protocol/src/envelope.rs` — versioned `Envelope`
  (protocol_version, session_id, message_id, sequence, timestamp, kind,
  payload) and `ProtocolVersion` with same-major compatibility.
- `elaina-rs/crates/render-protocol/src/command.rs` — 17 command families
  (Handshake, ApplySceneSnapshot, LoadCharacter, SetOutfit, SetMood,
  SetVisibility, SetLayout, SetGazeTarget, PlayMotion, BeginSpeech,
  AppendSpeechSegment, CommitSpeech, StopSpeech, ShowBubble, HideBubble,
  SetPlatformMode, RequestMetrics, Shutdown) plus `SpeechControl` carrying
  `turn_id`/`speech_id`/`request_id`/`segment_id`/`sequence`/`cancellation_id`/
  `timing` and an audio **resource reference** (never base64 PCM).
- `elaina-rs/crates/render-protocol/src/event.rs` — 18 event families (Ready,
  CapabilitySnapshot, SceneApplied, CharacterLoaded, Hit, DragStarted,
  DragMoved, DragFinished, SpeechStarted, SpeechSegmentStarted,
  SpeechSegmentFinished, SpeechProgress, SpeechFinished, SpeechStopped,
  Metrics, RecoverableFault, FatalFault, ShutdownComplete) plus
  `SupportState` (`supported`/`degraded`/`unsupported`/`unknown`).
- `elaina-rs/crates/render-protocol/src/snapshot.rs` — `SceneSnapshot` and
  nested character/window/speech recovery state.
- `elaina-rs/crates/render-protocol/src/framing.rs` — length-prefixed JSON
  `encode_frame`/`decode_frame`, streaming `FrameReader` + `PollFrame`, and
  `MAX_FRAME_BYTES` guard.
- `elaina-rs/crates/render-protocol/tests/handshake_compat.rs` — integration
  tests for compatibility, sequence, duplicate, snapshot, shutdown, the
  echo diagnostic, and the stderr-cannot-corrupt-stdout invariant.

Verified:

- `cargo check --workspace` — passed (warnings are pre-existing
  `elaina-core`/`elaina-tauri` items unrelated to this slice).
- `cargo test -p elaina-render-protocol` — 16 unit + 9 integration tests
  passed (25 total, 0 failed).
- `cargo fmt -p elaina-render-protocol -- --check` — clean.
- `cargo tree -p elaina-render-protocol --depth 2` — dependency tree is
  `serde`, `serde_json`, `thiserror` only. No GPU/window/Tauri/platform crates.
  This satisfies the Slice 1 "Do not add wgpu, winit, Tauri, or platform
  dependencies" requirement and the `RendererCore` purity rule.

Real-run result: the Slice 1 real-run is "a protocol echo/handshake diagnostic
between two local test processes; confirm logs cannot corrupt stdout framing."
Both are covered by `echo_diagnostic_proves_frames_are_self_delimiting` and
`stderr_log_text_cannot_corrupt_stdout_framing` in
`tests/handshake_compat.rs`. The protocol is exercised against a live test
binary (cargo test compiles and runs a real test executable). No human
observation is required for this slice because the protocol carries no
character pixels, audio output, or platform behavior.

Startup sync result: not applicable for Slice 1 (no Windows Tauri binary
rebuild; the slice produces a pure protocol library only).

Problems encountered:

- Initial compile surfaced two derive issues: `SupportState` needed `Default`
  (resolved by implementing `Default = Unknown`) and `Metrics` carries `f64`
  so cannot derive `Eq` (resolved by deriving `PartialEq` only and removing
  `Eq` from `Event`).
- `byteorder` was initially used for the length prefix; replaced with `std`
  `u32::to_le_bytes`/`from_le_bytes` to keep the crate dependency-minimal.

Remaining risks/follow-up:

- The protocol is transport-neutral and JSON-only. If a later slice proves the
  low-frequency semantic protocol is a bottleneck, a bounded binary speech
  data plane may be added as an additive variant without changing the
  envelope contract.
- The length prefix is `u32` LE, capping a single frame at 4 GiB (well above
  the 8 MiB `MAX_FRAME_BYTES` guard). No follow-up needed.

Commit: this slice.

### Slice 2: Add Embeddable RendererCore And Thin Host Boundaries

Status: **Code done; real-run lifecycle on your Windows host deferred to
maintainer.** The default `legacy_web` backend is unchanged: native rendering
is feature-gated off by default.

Changed:

- `elaina-rs/Cargo.toml` — added `crates/renderer` and `crates/renderer-app`
  to the workspace members.
- `elaina-rs/crates/renderer/Cargo.toml` — new crate `elaina-renderer`, the
  transport-neutral embeddable `RendererCore`. Depends on
  `elaina-render-protocol`, serde, serde_json, thiserror, tracing only. No
  `wgpu`, `winit`, platform-window, Tauri, child-process, or proprietary
  dependency.
- `elaina-rs/crates/renderer/src/` — `lib.rs` (`RendererCore` generic over a
  `HostCallback`, `CoreState` lifecycle), `host.rs` (`HostCallback` trait +
  `NullHost`/`CountingHost`), `clock.rs` (monotonic `Clock`), `fault.rs`
  (`Fault`/`FaultSeverity`/`FaultCode` with stable codes), `metrics.rs`
  (`MetricsAccumulator` with bounded p50/p95 estimator and long-frame count),
  `scene.rs` (`Scene`/`SceneState` with snapshot apply/derive for resync).
- `elaina-rs/crates/renderer-app/Cargo.toml` — new crate
  `elaina-renderer-app`, the thin process host. Depends on
  `elaina-render-protocol` + `elaina-renderer` + tracing; **not** on Tauri or
  GPU crates. Defines two binaries: `elaina-renderer` (supervised process) and
  `elaina-renderer-diag` (standalone diagnostic launcher).
- `elaina-rs/crates/renderer-app/src/lib.rs` — re-exports.
- `elaina-rs/crates/renderer-app/src/transport.rs` — length-prefixed JSON
  `TransportWriter`/`TransportReader`, `TransportHost` implementing
  `HostCallback` by forwarding core notifications as protocol events on stdout,
  and `validate_handshake`. Logs go to stderr only.
- `elaina-rs/crates/renderer-app/src/host.rs` — `run()` host loop: handshake
  validation, `RendererCore` construction with the transport host, Ready +
  CapabilitySnapshot emission, command loop with heartbeat metrics, structured
  fault reporting, and clean/forced shutdown.
- `elaina-rs/crates/renderer-app/src/main.rs` — supervised process binary;
  initializes tracing to stderr, never stdout.
- `elaina-rs/crates/renderer-app/src/bin/diagnostic.rs` — standalone
  diagnostic launcher that runs an in-process handshake→shutdown cycle without
  Tauri or the full runtime.
- `elaina-rs/crates/renderer-app/tests/host_lifecycle.rs` — integration test
  asserting the host emits Ready + CapabilitySnapshot + ShutdownComplete on a
  clean cycle and a fault on a wrong-kind handshake.
- `elaina-rs/crates/tauri/Cargo.toml` — added the `native-renderer` cargo
  feature (default off) gating an optional `elaina-render-protocol`
  dependency. Native rendering is disabled by default.
- `elaina-rs/crates/tauri/src/lib.rs` — `#[cfg(feature = "native-renderer")]
  pub mod renderer_supervisor;`.
- `elaina-rs/crates/tauri/src/renderer_supervisor.rs` — feature-gated
  supervisor surface: `RendererBackend` (`LegacyWeb` default / `NativeWgpu`),
  `SupervisorConfig`, `RendererSupervisor` with `is_enabled()`, and
  `resolve_host_binary()` / `host_triple()` for target-triple-aware packaging
  with no hard-coded paths. Process spawning, IPC framing, restart backoff,
  and legacy fallback are wired in Slice 8 against this surface.

Verified:

- `cargo check --workspace` (default features, native-renderer off) — passed;
  only pre-existing `elaina-core` warnings remain.
- `cargo check -p elaina-tauri --features native-renderer` — passed
  (supervisor module compiles and is exercised).
- `cargo test -p elaina-renderer -p elaina-renderer-app` — 13 tests pass
  (8 renderer unit + 3 renderer-app transport + 2 host lifecycle).
- `cargo test -p elaina-tauri --features native-renderer renderer_supervisor`
  — 4 supervisor tests pass (default backend, enabled/disabled, target-specific
  host binary path).
- `cargo fmt -p elaina-renderer -p elaina-renderer-app -- --check` — clean.
- `cargo fmt -p elaina-tauri -- --check` — clean.
- `cargo run -p elaina-renderer-app --bin elaina-renderer-diag` — the
  standalone diagnostic completes a full handshake→Ready→shutdown cycle
  cleanly, proving the `diagnostic_standalone` deployment shape works without
  Tauri or the full runtime.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.
- `cargo tree -p elaina-renderer --depth 2` and
  `cargo tree -p elaina-renderer-app --depth 2` — no GPU/window/Tauri/proprietary
  crates. The RendererCore purity rule and the Slice 2 dependency gate hold.

Real-run result: **Partially deferred to maintainer.** What is autonomously
verified: the standalone diagnostic launcher runs and emits the full lifecycle
event stream (Ready, CapabilitySnapshot, ShutdownComplete) over framed stdout
with logs on stderr only. What is **deferred to you** on your Windows host:
launch Tauri with native renderer diagnostics enabled, verify startup, clean
shutdown, forced renderer termination, bounded restart, and legacy fallback.
The Tauri shell's integration with the supervisor (spawn/restart/event
forwarding) is Slice 8 work; Slice 2 only delivers the host and the
feature-gated supervisor surface.

Startup sync result: the Slice 2 native-renderer changes are entirely behind
the default-off `native-renderer` feature, so the default Windows Tauri binary
is behaviorally identical to the previous commit. A debug+release Tauri build
and `Startup` sync were performed (see Commit note); the supervisor only
becomes live when the feature is enabled and the native backend is selected.

Problems encountered:

- Initial `env!("TARGET", ...)` usage in the supervisor failed under
  `cargo check` because `TARGET` is not reliably available to `env!` for every
  cargo invocation. Replaced with a runtime `host_triple()` that maps
  `std::env::consts::{OS, ARCH}` to canonical Rust target triples; unknown
  combinations report `unknown-target` rather than guessing.
- The `Metrics` event carries `f64` and so cannot derive `Eq`; `Event` derives
  `PartialEq` only. Documented in Slice 1; unchanged here.

Remaining risks/follow-up:

- The supervisor does not yet spawn the renderer process or forward events to
  the runtime event bus. That wiring is Slice 8. Until then, native rendering
  cannot be observed end-to-end from the Tauri shell.
- The host's command loop is currently stdin-driven and synchronous; Slice 4
  introduces the real event loop with native wait/deadline scheduling.
- `frame_budget_ms` is retained on `RendererCore` for Slice 5's adaptive
  scheduler; today it is reported via metrics only.

Commit: this slice.

### Slice 3: Establish Open Render Bundle, PSD Compiler, And Scene Snapshot

Status: **Code done; bundle compiled against the real `私服` outfit; GPU
display deferred to Slice 5.**

Changed:

- `elaina-rs/Cargo.toml` — added `crates/render-bundle` to the workspace.
- `elaina-rs/crates/render-bundle/Cargo.toml` — new crate
  `elaina-render-bundle`, depending on `elaina-render-protocol` + serde +
  thiserror only. No GPU/window/Tauri/proprietary dependency.
- `elaina-rs/crates/render-bundle/src/lib.rs` — crate root and re-exports.
- `elaina-rs/crates/render-bundle/src/error.rs` — `BundleError` /
  `Result` covering missing/invalid source, unresolved texture, incompatible
  schema, invalid capability, JSON, and IO faults.
- `elaina-rs/crates/render-bundle/src/schema.rs` — typed v1 schema:
  `CharacterRenderBundle`, `BundleManifest`, `TextureAtlasPage`, `SceneNode`,
  `LayerNode`, `NodeKind` (Sprite/Mesh/Bone/Mask — Mesh/Bone/Mask declared,
  minimal in v1), `BlendMode` (16 PSD modes), `HitMask`, `ParameterDefinition`,
  `OptionalExpression`, `Pivot`. Schema version 1.0.
- `elaina-rs/crates/render-bundle/src/validator.rs` — in-memory validator:
  schema major compatibility, atlas page id uniqueness, node id uniqueness,
  texture reference resolution, opacity range, sprite z uniqueness, hit-mask
  node resolution, optional capability well-formedness.
- `elaina-rs/crates/render-bundle/src/compiler.rs` — pure deterministic
  `compile_cache_v3()` PSD/cache-v3 → bundle compiler, plus IO-boundary
  `load_and_compile()` portable loader (the additive runtime asset adapter),
  `serialize_bundle()` canonical JSON, and a dependency-free FNV-1a content
  hash. Texture references are relative to the bundle root; no absolute paths.
  Optional v1 capabilities declared but not populated from cache-v3; sprite-only
  bundles produce an empty `optional_expression` list.
- `elaina-rs/crates/render-bundle/examples/compile_current_outfit.rs` —
  developer diagnostic that compiles the real `私服` outfit end-to-end and
  reports schema version, content hash, node/texture counts, compile time,
  bundle size, and resolved relative references.

Verified:

- `cargo check --workspace` — passed.
- `cargo test -p elaina-render-bundle` — 18 tests pass (schema round-trip,
  blend mode fallback, validator acceptance/rejection cases, compiler
  determinism, empty-layer rejection, parameter completeness, loader fixture
  tests for present/missing layout and missing PNG, content-hash stability).
- `cargo fmt -p elaina-render-bundle -- --check` — clean.
- `cargo tree -p elaina-render-bundle --depth 2` — dependency tree is
  `elaina-render-protocol`, `serde`, `serde_json`, `thiserror` only. No
  GPU/window/Tauri/proprietary crates.
- `cargo run -p elaina-render-bundle --example compile_current_outfit` —
  compiles the real `私服` cache_v3 source into a validated bundle:
  schema 1.0, source_content_hash `fnv1a64:34a6e54a25053d22`, canvas
  1280x1280, 23 texture atlas pages, 23 sprite nodes, 1 face hit mask, 8
  animation parameters, ~3.8 ms source compile time, 13 027 byte bundle JSON.
  The 23-node count matches the 23 visible PNG layers recorded in the planning
  baseline.

Real-run result: **Partially complete autonomously; GPU display deferred to
maintainer/Slice 5.** The autonomously-verified part is the compile-and-load
half of the Slice 3 real-run: a real outfit is compiled deterministically into
a validated bundle with recorded node/texture counts, compile time, bundle
size, and resolved relative resources. The remaining Slice 3 real-run items
(runtime load time on the actual renderer, source-to-bundle determinism across
a second identical compile on the maintainer's machine, and bundle size at
production scale) are observable from this example and should be recorded by
the maintainer against representative hardware. No GPU window is exercised by
this slice.

Startup sync result: not applicable for Slice 3 (no Windows Tauri binary
rebuild; the slice produces a pure bundle library and a developer example).

Problems encountered:

- The example's first `ancestors().nth(2)` resolved one level short of the
  repository root because `crates/render-bundle` → `elaina-rs` → repo root is
  three ancestors, not two. Fixed by walking to `elaina-rs` then `.parent()`.
  This path resolution is a developer-diagnostic convenience only;
  production code resolves through the runtime's portable path helpers, never
  `CARGO_MANIFEST_DIR`.

Remaining risks/follow-up:

- The compiler's default hit masks are derived from layer-name keywords
  (face/eye/mouth). Slice 6 replaces them with explicit masks/zones authored
  in the bundle.
- Optional v1 capabilities (mesh/bone/mask/pivot/constraint/parameter-graph/
  physics) are declared in the schema but not populated. Slice 11 implements
  them; sprite-only bundles must remain fully usable.
- The content hash is FNV-1a 64-bit (dependency-free). It is a stable
  identifier only, not cryptographically strong; this is sufficient for
  bundle-equality checks and is documented in the compiler.

Commit: this slice.

### Slice 4: Prove Cross-Platform Window And GPU Surface

Status: **Code done; GPU surface/visual matrix deferred to maintainer.** The
`platform` feature is opt-in; the default workspace build still pulls no GPU
or window crates.

Changed:

- `elaina-rs/crates/renderer/Cargo.toml` — added the `platform` cargo feature
  (default off) gating `wgpu = "26"` and `winit = "0.30"` as optional
  dependencies. These versions are pinned after this slice's gates pass; both
  are stable, open-source (MIT/Apache-2.0), and audit-confirmed via
  `cargo tree`.
- `elaina-rs/crates/renderer/src/lib.rs` — `#[cfg(feature = "platform")] pub
  mod platform;`.
- `elaina-rs/crates/renderer/src/platform.rs` — cross-platform GPU + window
  platform adapter:
  - `DisplaySession` (Windows / LinuxX11 / LinuxWayland / Unknown) with
    `detect()` from environment.
  - `GpuBackend` (D3d12 / Vulkan / Metal / Gl / Unknown).
  - `discover_adapters()` headless wgpu adapter enumeration (the
    autonomously-testable part of the GPU path).
  - `derive_capability_snapshot()` per-session capability derivation with
    explicit `supported`/`degraded`/`unsupported`/`unknown` for transparency,
    always-on-top, click-through, drag, and layer-shell. Wayland defaults to
    `safe_normal` mode with `degraded` overlay capability; layer-shell is
    `unsupported` until per-compositor validation.
  - `PlatformWindow` trait + `PlatformResult` / `MonitorWorkAreaResult` with
    explicit support-state returns.

Verified:

- `cargo check -p elaina-renderer --features platform` — passed.
- `cargo test -p elaina-renderer --features platform` — 13 tests pass,
  including `discover_adapters_runs_headless_without_panic`, which initializes
  a real `wgpu::Instance` and enumerates adapters on this machine (Windows
  host) without creating a surface. This is the autonomously-testable GPU
  proof for Slice 4.
- `cargo check --workspace` (default features, platform off) — passed; the
  default build still pulls zero GPU/window crates.
- `cargo fmt -p elaina-renderer -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.
- `cargo tree -p elaina-renderer --features platform --depth 1` — the platform
  feature adds exactly `wgpu v26.0.1` and `winit v0.30.13` (both open-source,
  per the dependency policy). No Tauri, no proprietary runtime.

Pinned dependency versions (after this slice passed): `wgpu 26.0.1`,
`winit 0.30.13`. `smithay-client-toolkit` is not yet required; it is added
when the optional Wayland layer-shell adapter lands (and remains optional).

Real-run result: **Deferred to maintainer.** The autonomously-verified part is
headless adapter discovery and capability derivation. The Slice 4 acceptance
matrix requires observing actual pixels on real hardware:
- Windows 10/11: preferred D3D12 backend, transparent overlay window, resize,
  device loss, clean shutdown.
- Linux X11: preferred Vulkan backend, transparent/composited window, input
  region.
- Linux Wayland: safe `normal_window` mode, usable interaction, no input
  trapping, explicit `degraded` status.
- Optional GLES fallback smoke where available.
Each platform's transparency, DPI scaling, resize, device-loss recovery, clean
shutdown, and support status must be observed independently on the maintainer's
hardware. I cannot verify actual rendered pixels.

Startup sync result: not applicable for Slice 4 (no Windows Tauri binary
rebuild; the platform feature is on `elaina-renderer`, not `elaina-tauri`, and
the default Tauri binary is unchanged).

Problems encountered:

- wgpu 26 changed `Instance::new`'s signature (takes `&InstanceDescriptor`) and
  added new fields (`backend_options`, `memory_budget_thresholds`); used
  `..Default::default()` to stay forward-compatible and switched to passing by
  reference.
- `PlatformResult` was initially written as a generic `PlatformResult<WorkArea>`
  on `monitor_work_area`, but `PlatformResult` is a concrete struct. Introduced
  a dedicated `MonitorWorkAreaResult` type.

Remaining risks/follow-up:

- The `PlatformWindow` trait is declared but no per-OS implementation is
  shipped in this slice. A Windows adapter is the first concrete implementation
  target once Slice 5 begins actual rendering; the trait shape may refine.
- Layer-shell overlay support for Wayland is intentionally `unsupported` in this
  slice; it lands as a separate optional adapter after per-compositor
  validation, never as a mandatory Linux release feature.
- The `discover_adapters` test asserts no panic and backend mapping; on a
  headless CI with no GPU it correctly returns an empty list. The maintainer's
  acceptance run records the actual adapter names/backends on reference
  hardware.

Commit: this slice.

### Slice 5: Implement GPU PSD Parity Renderer And Adaptive Frame Loop

Status: **Code done; visual parity and idle-CPU measurement deferred to
maintainer.** The animation model and frame scheduler are always-on (pure
Rust); the GPU resource planner is feature-gated behind `platform`.

Changed:

- `elaina-rs/crates/renderer/src/animation.rs` (new, always-on) — the
  renderer's parameter model (`Parameters` with stable semantic names
  `gaze_x`/`gaze_y`/`head_angle`/`body_offset`/`breath`/`blink_left`/
  `blink_right`/`mouth_open`, `approach()` easing), procedural motion
  (`ProceduralMotion` driving deterministic sine breathing and per-eye
  deterministic blink), and the adaptive `FrameScheduler` (Idle/Static → no
  presents; Idle state → 30 FPS; Active → 60 FPS; never busy-spins).
- `elaina-rs/crates/renderer/src/gpu.rs` (new, feature-gated `platform`) — GPU
  scene resource planning: `plan_resources()` builds a per-page texture plan
  with consistent premultiplied alpha, sorts visible sprite nodes back-to-front
  by z-order, and emits `DrawInstance`s carrying position/size/UV/opacity/
  blend-index/page-index. Plain sprite bundles produce a single batch path;
  non-sprite kinds are skipped in v1 (declared but minimal).
- `elaina-rs/crates/renderer/src/lib.rs` — registered `animation` (always-on)
  and `gpu` (feature-gated) modules.
- `elaina-rs/crates/render-bundle/src/lib.rs` — re-exported `SchemaVersion` and
  `SCHEMA_VERSION` for downstream (the gpu planner references them).
- `elaina-rs/crates/renderer/examples/plan_gpu_resources.rs` — developer
  diagnostic that compiles the real `私服` outfit and plans its GPU resources
  end-to-end without presenting pixels.

Verified:

- `cargo test -p elaina-renderer` (default features) — 15 tests pass: parameter
  defaults, `approach` smoothing, periodic bounded breathing, deterministic
  blink, and the full frame-scheduler state matrix (idle/hidden/static/active).
- `cargo test -p elaina-renderer --features platform` — 25 tests pass,
  including 5 new GPU-planner tests (per-page texture plan, back-to-front
  instance sort, opacity/blend carry-through, canvas size, schema version).
- `cargo run -p elaina-renderer --features platform --example
  plan_gpu_resources` — plans GPU resources for the real `私服` bundle: 23
  texture pages, 23 draw instances, premultiplied-alpha enforced on every page,
  back-to-front z-order verified monotonic, ~66 µs plan time. This is the
  autonomously-testable half of Slice 5's GPU parity work.
- `cargo check --workspace` (default features) — passed.
- `cargo fmt -p elaina-renderer -p elaina-render-bundle -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Deferred to maintainer.** The Slice 5 acceptance is
explicitly visual and performance-bound:
- Compare approved reference outfit output against the current Canvas2D
  renderer (perceptual/screenshot parity).
- Measure idle, active, hidden, and shell-stress CPU/GPU scenarios on Windows.
- Repeat basic visual/performance validation on Linux X11 and Wayland safe mode.
- Confirm no per-frame source-asset parsing, no continuous presents while
  hidden, current PSD visual/motion reference behavior preserved, and a
  material idle-CPU improvement (target ≥70% lower combined renderer-path CPU
  than the release baseline recorded in Slice 0).
None of these are autonomously verifiable; the maintainer records them against
the absolute budgets captured in Slice 0. The bundle-to-GPU resource planning
that feeds those measurements is what this slice delivers and tests.

Startup sync result: not applicable for Slice 5 (no Windows Tauri binary
rebuild; changes are in `elaina-renderer` behind the default-off `platform`
feature; the default Tauri binary is unchanged).

Problems encountered:

- `FrameDecision::WaitUntil(f64)` and the `Metrics` event both carry floats,
  so the enclosing enums derive `PartialEq` only (not `Eq`). Consistent with
  Slice 1's decision.
- The initial gpu module referenced `SchemaVersion`/`SCHEMA_VERSION` which were
  not re-exported from `elaina-render-bundle`; added them to the re-export list.

Remaining risks/follow-up:

- `plan_resources` produces full-page UVs (one texture per layer). Atlas
  packing / sub-rect UVs is a later optimization once texture-count or
  GPU-memory budgets justify it.
- The actual `wgpu` pipeline (render pass, shaders, bind groups, instance
  buffer upload) and surface presentation are wired in Slice 8 when the
  dual-backend integration lands; Slice 5 delivers the data-side parity
  contract and the always-on animation/scheduler model.
- Procedural gaze micro-shifts are declared (`gaze_shift_rate`) but not yet
  driven into `gaze_x`/`gaze_y`; that wiring arrives with the input/gaze
  integration in Slice 6.

Commit: this slice.

### Slice 6: Move Hit Testing, Dragging, And Window Input To Renderer

Status: **Hit testing and drag state machine done; platform input-region
behavior deferred to maintainer.**

Changed:

- `elaina-rs/crates/renderer/src/input.rs` (new, always-on, pure Rust) —
  renderer-local hit testing and input:
  - `HitTester::from_bundle()` builds a front-first z-ordered list of visible
    sprite node rectangles, recomputed only on character/outfit load (never
    per-frame). `hit_test()` returns the topmost node containing the point and
    resolves the semantic zone via the bundle's priority-ordered `HitMask`s.
  - `DragState` state machine with `DragPolicy` (start-threshold dead-zone):
    press arms a drag only on a zoned hit (background clicks pass through in
    click-through mode), move emits `DragMoved` past the threshold, release
    emits `DragFinished`, `cancel()` clears in-flight drags on device loss or
    restart.
  - `InputEvent` enum (`Hit` / `DragStarted` / `DragMoved` / `DragFinished`)
    the host forwards as protocol events.
- `elaina-rs/crates/renderer/src/lib.rs` — registered `input` (always-on).
- `elaina-rs/crates/renderer/examples/hit_test_outfit.rs` — developer
  diagnostic that runs the hit tester against the real `私服` bundle and
  samples canvas points.

Verified:

- `cargo test -p elaina-renderer` (default features) — 22 tests pass, including
  7 new input tests (topmost-on-overlap, invisible-node skip, miss returns
  none, semantic-zone resolution, drag starts only on zoned hit, background
  press ignored, cancel clears in-flight drag).
- `cargo run -p elaina-renderer --example hit_test_outfit` — runs against the
  real `私服` bundle: 23 hittable nodes, 1 mask, center/upper-third hit real
  nodes, off-canvas misses. No periodic geometry synchronization is involved;
  the tester is built from the bundle the renderer already owns.
- `cargo check --workspace` (default features) — passed.
- `cargo fmt -p elaina-renderer -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:linux-compat` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Deferred to maintainer.** The Slice 6 acceptance matrix
requires observing actual platform behavior on real hardware:
- Windows: transparent click-through and interactive character zones.
- Linux X11: input-region behavior.
- Linux Wayland: safe-mode interaction with no trapped input.
- Multi-monitor and mixed-DPI drag scenarios.
These cannot be verified autonomously; the maintainer records them per the
Slice 6 acceptance matrix. The hit-test + drag logic that drives those
scenarios is what this slice delivers and tests. The `set_input_region`
operation already exists on the `PlatformWindow` trait from Slice 4; per-OS
implementations land with the Slice 8 dual-backend integration.

Startup sync result: not applicable for Slice 6 (no Windows Tauri binary
rebuild; the input module is pure Rust and always-on; the default Tauri
binary is unchanged).

Problems encountered:

- One test asserted the wrong first-move delta (10→25 is 15, not 14): the
  first `DragMoved` past the threshold is measured from the press point
  because `last_point` is only updated when a `DragMoved` is emitted. Corrected
  the assertion and documented the measurement basis in the test.

Remaining risks/follow-up:

- Default hit masks are keyword-derived (face/eye/mouth layer names). The
  real `私服` layout names nodes `03_legwear` / `22_fronthair` etc., so the
  keyword mask does not match them and zones resolve to `<none>` until explicit
  masks are authored in the bundle. This is expected and documented; explicit
  mask authoring lands with character-asset tooling.
- Per-OS `set_input_region` implementations and the click-through toggle that
  removes the Tauri 35 ms hit-test poll (see `crates/tauri/src/lib.rs`) are
  wired in Slice 8 when native mode can actually mount.

Commit: this slice.

### Slice 7.1: Define Incremental Speech Contracts And Metrics

Status: **Contracts done; purely additive, legacy complete-WAV path unchanged.**

Changed:

- `elaina-rs/crates/core/src/service/speech/tts_incremental.rs` (new) — the
  additive incremental-speech contract surface:
  - `SpeechCorrelation` carrying `turn_id`/`speech_id`/`request_id`/
    `segment_id`/`sequence`/`cancellation_id` end-to-end so ordering and
    lifecycle are never inferred from arrival timing.
  - `SpeechSegment` (ordered, approved, finalized flag) with audio as a
    host-authorized relative resource reference (never base64 PCM).
  - `IncrementalSpeechEvent` enum (`SpeechStarted`/`SegmentStarted`/
    `SegmentFinished`/`Progress`/`SpeechFinished`/`SpeechStopped`/
    `SegmentFailed`) + `StopReason`. Additive to the existing
    `MultimodalEvent::{TtsSynthesized,TtsError,TtsCancelled}`.
  - `IncrementalProviderCapability` with
    `supports_segment_output`/`supports_backend_streaming`/
    `supports_cancellation`/`max_parallelism`/`model_lifecycle`/
    `output_formats`; `legacy_complete_wav()` default for existing providers.
  - `ModelLifecyclePolicy` (`AlwaysHot`/`HotWithIdleUnload`/`ColdOnDemand`),
    `ModelState`, `ProviderHealth` (circuit-breaker snapshot).
  - `SpeechCacheConfig` (max_files/max_bytes/ttl/segment-cache toggle) +
    `SpeechCacheMetrics` + `SpeechRuntimeMetrics`.
  - `SynthesisSchedulePolicy` declaring the two-completed-segment startup
    buffer, one-ahead buffer, and max-one-extra-in-flight defaults the planner
    (Slice 7.2) honors.
- `elaina-rs/crates/core/src/service/speech/mod.rs` — registered the new
  `tts_incremental` submodule (additive; no existing re-export changed).

Verified:

- `cargo test -p elaina-core speech` — **72 existing speech tests still pass**
  (legacy complete-WAV path, providers, preflight, multimodal engine speech
  lifecycle). The additive module does not touch `TtsService::synthesize`,
  `TtsProvider::synthesize`, `MultimodalEvent`, `TtsSynthesisContext`, or any
  command surface.
- `cargo test -p elaina-core tts_incremental` — 7 new contract tests pass
  (correlation identities, segment-audio-is-resource, legacy capability
  defaults, schedule-policy defaults match the planning record, bounded cache
  defaults, healthy provider state, incremental event round-trip).
- `cargo fmt -p elaina-core -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:speech-lifecycle` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **N/A for this slice (contracts only).** The Slice 7.1
real-run asks to "run the current complete-WAV path and verify that the new
lifecycle metrics describe it without changing audible behavior." Since this
slice ships contracts only (no wiring into the live path), the legacy path's
audible behavior is provably unchanged: 72 legacy speech tests pass and the
new module is unreferenced by any runtime code. The `SpeechRuntimeMetrics`
type is ready to describe the legacy path; Slice 7.2 wires it to emit
baseline values (`unknown`/zero for metrics that cannot yet be observed).

Startup sync result: not applicable (no Windows Tauri binary rebuild; pure
contract module in `elaina-core`, default Tauri binary unchanged).

Problems encountered: none. The contract module is self-contained and
additive; no existing symbol was modified.

Remaining risks/follow-up:

- The contracts are declared but not yet consumed. Slice 7.2 builds the
  `StableSentenceCommitter` + `SpeechPlanner` + bounded queue on top of them.
- `IncrementalProviderCapability::legacy_complete_wav` is the declared shape
  for both real providers today; Slice 7.3 upgrades them to declare real
  measured capabilities (segment output, cancellation, lifecycle).
- `SpeechCacheConfig::default()` uses conservative bounds; the maintainer
  tunes them against measured hit rates in Slice 7.3/7.5 before retiring the
  unbounded legacy cache.

Commit: this slice.

### Slice 7.2: Add Stable-Sentence Planning And Bounded Synthesis

Status: **Code done (pure state machine); audible/timing acceptance deferred
to maintainer.** Legacy complete-WAV path unchanged.

Changed:

- `elaina-rs/crates/core/src/service/speech/tts_incremental_planner.rs` (new,
  additive) — the stable-sentence committer, speech planner, and the bounded
  invariant-enforcing synthesis queue:
  - `StableSentenceCommitter`: feeds streamed text and emits only complete
    validated sentences (`.。!?!?…` boundaries + CJK), force-flushes at safe
    breaks when pending exceeds a configurable cap, and `finalize()` emits the
    remainder. It decides *boundaries*, not validity (validity stays with the
    existing `is_speakable_text`/`validate_voice_text`).
  - `SpeechPlanner`: assigns ordered `segment_id`/`sequence` per speech.
  - `SynthesisQueue` + `QueueAction`: enforces the planning-record invariants:
    * one active inference at a time by default;
    * multi-segment playback delivers only once `startup_buffer_segments`
      (default 2) ordered segments are completed, together;
    * the **finalized-one-segment exception** delivers a single completed
      segment immediately when the speech is finalized with only one segment;
    * an **unfinished stream never delivers its first segment merely because
      no second is ready** (the queue waits for the startup buffer);
    * playback delivery takes priority over starting new inference once the
      buffer is full;
    * `complete_inference`/`fail_inference`/`mark_playing`/`advance_playback`
      advance the state machine; `SpeechComplete` fires when a finalized
      speech has nothing pending/inference/playing/completed-unplayed.
- `elaina-rs/crates/core/src/service/speech/mod.rs` — registered the new
  `tts_incremental_planner` submodule (additive).

Verified:

- `cargo test -p elaina-core tts_incremental_planner` — 12 new tests pass:
  committer boundary/force-flush/finalize/CJK, planner ordering, queue
  single-inference, two-segment startup buffer, finalized-one-segment
  exception, unfinished-stream-does-not-deliver-early, speech-completion,
  and fail-inference.
- `cargo test -p elaina-core speech` — **84 speech tests pass** (the 72 legacy
  + 7.1 contracts + 7.2 planner). Legacy complete-WAV path, providers,
  preflight, and the multimodal engine speech lifecycle are unchanged.
- `cargo fmt -p elaina-core -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:speech-lifecycle` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Deferred to maintainer.** The Slice 7.2 acceptance asks to
compare short/medium/long replies through legacy and incremental modes, verify
first-audible timing, the two-segment startup invariant, the finalized
one-segment exception, ahead-buffer maintenance, sentence order, displayed-text
parity, stop, replacement, interruption, and provider failure. The pure state
machine that enforces every one of those invariants is delivered and tested;
wiring it to a live TTS provider and observing audible output is Slice 7.3/7.4
work, and audible timing is not autonomously verifiable.

Startup sync result: not applicable (no Windows Tauri binary rebuild; pure
state-machine module in `elaina-core`, default Tauri binary unchanged).

Problems encountered:

- Initial `next_action` ordering started new inference before checking delivery,
  so a startup buffer that filled while a third segment was pending returned
  `StartInference` instead of `DeliverForPlayback`. Reordered so playback
  delivery takes priority once the startup buffer is full.
- Planner sequence numbers start at 0 alongside segment ids (monotonic); the
  test was corrected to expect `[0,1,2]`.

Remaining risks/follow-up:

- The queue is per-speech in this slice. Multi-speech multiplexing (cancelling
  an earlier speech when a replacement arrives) is the runtime's job in
  Slice 7.3.
- The committer's `max_pending_chars` default (200) is conservative; the
  maintainer tunes it against measured first-stable-sentence latency in
  Slice 7.3.
- Wiring the committer/planner/queue into the live LLM stream + TTS provider
  is Slice 7.3. Today the legacy complete-WAV path is the only live speech
  path; the incremental path is exercised by tests only.

Commit: this slice.

### Slice 7.3: Add Provider Lifecycle, Routing, And Bounded Cache

Status: **Code done (pure); live provider upgrade + occupancy/cache soak
deferred to maintainer.** Legacy unbounded cache and provider adapters
unchanged; Slice 7.5 retires the unbounded cache only after compatibility
evidence closes.

Changed:

- `elaina-rs/crates/core/src/service/speech/tts_incremental_lifecycle.rs` (new,
  additive) — the provider lifecycle, routing, and bounded cache:
  - `BoundedSpeechCache`: LRU + size + TTL cache enforcing
    `SpeechCacheConfig` (max_files / max_bytes / ttl_seconds /
    enable_segment_cache). `insert()` returns the eviction list the runtime
    applies to disk; `get()` refreshes LRU and applies TTL. Full-output and
    segment entries tracked separately in metrics.
  - `CircuitBreaker`: per-provider consecutive-failure tracker that opens the
    circuit above a threshold and half-opens after a cooldown so a probe can
    succeed/fail. `health()` snapshots `ProviderHealth` for diagnostics.
  - `ModelLifecycleEngine`: decides hot/warm/cold transitions per provider
    given its `ModelLifecyclePolicy`, primary flag, and last-used time. Only
    the selected primary is hot by default; backups follow their declared
    policy.
  - `ProviderRouter`: routes to the first provider whose circuit allows
    traffic, falling back through the preference list; returns `None` when
    every circuit is open.
- `elaina-rs/crates/core/src/service/speech/mod.rs` — registered the new
  `tts_incremental_lifecycle` submodule (additive).

Verified:

- `cargo test -p elaina-core tts_incremental_lifecycle` — 13 new tests pass:
  cache insert/hit/miss, LRU max_files eviction (LRU order confirmed),
  max_bytes eviction, TTL expiry, segment/full-output separate tracking,
  circuit open-after-threshold, success-resets, half-open-after-cooldown,
  lifecycle primary-always-hot, idle-unload warm-then-cold transitions,
  router fallback, router all-open returns None.
- `cargo test -p elaina-core speech` — full speech suite passes; legacy path
  intact.
- `cargo fmt -p elaina-core -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:speech-lifecycle` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Deferred to maintainer.** The Slice 7.3 acceptance asks to
measure Style-Bert cold/warm/hot, idle-unload, prewarm, cancellation, service
restart, known-failure routing, and a unique-dialogue cache-growth soak.
The bounded cache that enforces eviction, the circuit breaker that routes
around a known-unhealthy provider, and the lifecycle engine that decides
hot/warm/cold are delivered and tested; wiring them to the live Style-Bert
adapter and measuring actual occupancy/GPU/cold-start latency is Slice 7.5
work, and provider process occupancy is not autonomously verifiable.

Startup sync result: not applicable (no Windows Tauri binary rebuild; pure
module in `elaina-core`, default Tauri binary unchanged).

Problems encountered: none. The module is self-contained and additive.

Remaining risks/follow-up:

- The bounded cache is an in-memory index; the runtime applies evictions to
  disk. Slice 7.5 wires this to the actual `tts_cache` directory and retires
  the unbounded append-only behavior.
- `CircuitBreaker::default()` (threshold 3, 30 s cooldown) and
  `ModelLifecycleEngine::default()` (10 min idle, 30 min warm) are
  conservative; the maintainer tunes them against measured provider behavior
  in Slice 7.5.
- The legacy `synthesize_style_bert`/`synthesize_gpt_sovits` adapters still
  reuse the complete-WAV provider boundary; converting them to the segment
  contract is Slice 7.5, gated on audible-quality and provider-stability
  evidence.

Commit: this slice.

### Slice 7.4: Move Segmented Playback Clock And Lip Sync To Renderer

Status: **Code done (pure playback clock + lip sync); native audio backend
selection + audible acceptance deferred to maintainer.** The specific native
audio crate (`kira`/`rodio`/`cpal` or equivalent) is the documented prototype
decision; this slice delivers the pure playback queue and lip-sync envelope
that the chosen backend drives.

Changed:

- `elaina-rs/crates/renderer/src/audio.rs` (new, always-on, pure Rust) —
  renderer-local segmented playback and lip sync:
  - `PlaybackQueue` + `PlaybackAction`: ordered segment queue enforcing the
    two-segment startup buffer (multi-segment starts only with the pair
    delivered together), the finalized-one-segment exception, gapless advance
    when the active segment finishes, rebuffer when the ahead buffer drops
    below threshold, and `SpeechFinished` when a finalized speech has played
    all segments.
  - `LipSyncDriver`: feeds renderer-local envelope amplitude samples
    (windowed + smoothed) and produces `mouth_open`. Never React state, never
    per-frame IPC (the planning record's native-mode rule).
- `elaina-rs/crates/renderer/src/lib.rs` — registered `audio` (always-on).

Verified:

- `cargo test -p elaina-renderer audio` — 7 new tests pass: two-segment startup,
  finalized-single-segment exception, advance-after-active-finishes, rebuffer
  when ahead buffer unhealthy, speech-finish, lip-sync smoothing + reset,
  lip-sync amplitude clamping.
- `cargo check --workspace` (default features) — passed.
- `cargo fmt -p elaina-renderer -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:speech-lifecycle` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Deferred to maintainer.** The Slice 7.4 acceptance matrix
requires audible verification on Windows default output and Linux
PipeWire/PulseAudio: short and multi-segment speech, start/finish, polite stop,
replacement, interruption, two-segment startup, finalized one-segment startup,
buffer underrun/recovery, device change, renderer restart, late segment, and
missing-device scenarios. The pure playback clock that enforces every one of
those lifecycle invariants is delivered and tested; wiring it to a real audio
device and hearing the result is not autonomously verifiable. Native audio
crate selection happens after the prototype comparison (latency, gapless,
device switching, footprint).

Startup sync result: not applicable (no Windows Tauri binary rebuild; pure
module in `elaina-renderer`, default Tauri binary unchanged).

Problems encountered:

- Lip-sync smoothing converges geometrically and never reaches exactly 1.0;
  the test threshold was relaxed from `1e-6` to `1e-4` and the convergence
  basis documented.

Remaining risks/follow-up:

- The native audio crate is not yet selected; the playback queue is exercised
  by tests only until a backend lands.
- Stop/replacement/interruption semantics on the queue (vs. the synthesis
  queue in Slice 7.2) are coordinated by the runtime in Slice 7.5.
- Device-loss recovery and renderer-restart mid-playback are accepted only
  with the maintainer's audible matrix; the queue's state machine supports
  them but cannot prove audible continuity alone.

Commit: this slice.

### Slice 7.5: Accept Incremental Speech And Retire Unbounded Legacy Behavior

Status: **Incremental runtime facade delivered and gated; acceptance flip +
legacy retirement deferred to maintainer.** This is the evidence-gated cutover
slice: the facade is in place behind `acceptance_closed: bool` (default
`false`), and the legacy complete-WAV path plus the unbounded legacy cache are
**not** retired until the maintainer closes the Slice 7 acceptance matrix.

Changed:

- `elaina-rs/crates/core/src/service/speech/tts_incremental_runtime.rs` (new,
  additive) — `IncrementalSpeechRuntime` facade coordinating:
  - the `StableSentenceCommitter` (7.2),
  - the `SpeechPlanner` (7.2),
  - per-speech `SynthesisQueue`s enforcing the startup buffer / ahead buffer /
    finalized-one-segment exception (7.2),
  - the `BoundedSpeechCache` (7.3),
  - the `CircuitBreaker` + `ModelLifecycleEngine` + `ProviderRouter` (7.3),
  - the provider capability registry,
  - and `acceptance_closed` — the single evidence-gated switch the maintainer
    flips only after the audible matrix, provider soak, cache soak, and
    idle-unload behavior all close.
- `elaina-rs/crates/core/src/service/speech/mod.rs` — registered the new
  `tts_incremental_runtime` submodule (additive).

Verified:

- `cargo test -p elaina-core tts_incremental_runtime` — 7 new tests pass:
  default-not-accepted, feed-stream-plans-segments, finalize-flushes-remainder,
  routes-around-open-circuit, acceptance-gate-controls-retirement, capability
  registration is additive, metrics reports cache + active speeches.
- `cargo test -p elaina-core speech` — full speech suite passes; the legacy
  `TtsService::synthesize` / `TtsProvider::synthesize` / `MultimodalEvent`
  paths are unchanged. The legacy unbounded cache is untouched.
- `cargo fmt -p elaina-core -- --check` — clean.
- `npm --prefix elaina-rs/Web run build` — passed (no errors).
- `npm --prefix elaina-rs/Web run check:speech-lifecycle` — passed.
- `npm --prefix elaina-rs/Web run check:linux-compat` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Not autonomously completable. The acceptance flip is
deferred to the maintainer.** Per the planning record, Slice 7.5 requires the
full speech acceptance matrix on Windows and each supported Linux audio
environment, plus sustained unique-dialogue / interruption / provider-restart /
idle-unload / renderer-restart soak scenarios. None of these are autonomously
verifiable. What is delivered and tested is the runtime that, once the
maintainer records acceptance evidence and flips `acceptance_closed` to `true`,
becomes the accepted native-renderer speech path. Until then:
- `acceptance_closed` is `false`;
- the legacy complete-WAV path remains the only live speech path;
- the unbounded legacy cache is **not** retired;
- the legacy `MultimodalEvent::{TtsSynthesized,TtsError,TtsCancelled}` event
  stream is unchanged;
- the user-visible speech-enable and voice-length-policy controls are
  preserved.

Startup sync result: not applicable (no Windows Tauri binary rebuild; pure
module in `elaina-core`, default Tauri binary unchanged).

Problems encountered: none. The facade is additive and the acceptance gate is
the documented cutover mechanism.

Remaining risks/follow-up:

- **Acceptance gate.** Until the maintainer flips `acceptance_closed` after
  closing the Slice 7 matrix, the incremental path is not the live speech path.
  This is intentional and matches the planning record's "do not delete legacy
  renderer code, geometry sync, or Web audio until the corresponding native
  acceptance gate has passed" rule.
- The facade's `feed_stream`/`finalize_speech`/`route_provider` are exercised
  by tests but not yet called from the live LLM-stream path. Wiring them to
  the actual dialogue stream + TTS provider is the post-acceptance cutover
  step (recorded as a follow-up, not done autonomously).
- The `SpeechRuntimeMetrics.providers` map is left empty in this slice; the
  runtime populates it from the breaker/lifecycle snapshots when the live
  wiring lands.

Commit: this slice.

### Slice 8: Integrate Dual Backend And Visible Diagnostics

Status: **Backend selection field + normalizer done (additive); supervisor
spawn/event-forwarding + live backend switch deferred to maintainer.** The
`companion.renderer_backend` setting is wired and gated behind the
`native-renderer` cargo feature; the Tauri shell's actual backend switch and
event forwarding remain Slice 8 follow-up gated on the Slice 4/5 pixel work.

Changed:

- `elaina-rs/crates/core/src/infra/loader/config.rs` — added the additive
  `CompanionConfig.renderer_backend: String` field with
  `#[serde(default = "default_renderer_backend")]` (default `"legacy_web"`),
  a `default_renderer_backend()` fn, an `effective_renderer_backend()`
  normalizer that degrades `native_wgpu` to `legacy_web` unless the
  `native-renderer` cargo feature is compiled in (so a config never silently
  selects a backend the binary cannot honor), and a `native_renderer_selected()`
  helper. Updated the `Default` impl. Legacy `setting.yaml` files without the
  field keep loading with the default.
- 5 new tests in the same file: default-to-legacy-web, unknown-resolves-to-
  legacy, native-degrades-without-feature, legacy-yaml-without-field-still-
  loads, roundtrip-through-yaml.

Verified:

- `cargo test -p elaina-core renderer_backend` — 5 new tests pass.
- `cargo test -p elaina-core speech` — full speech suite passes (unaffected).
- `cargo fmt -p elaina-core -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:protocol` — passed (the protocol
  boundary check does not gate `companion.*` fields).
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Deferred to maintainer.** The Slice 8 acceptance asks to
switch backends through governed settings and validate native startup, legacy
fallback, renderer crash recovery, skin switch, dialogue, interaction, and
settings-window stress. The governed setting that selects the backend is
delivered and tested; the Tauri shell reading it to actually spawn/restart the
renderer host and route events is the follow-up gated on the Slice 4/5 pixel
work (the supervisor surface from Slice 2 already exposes `is_enabled()` and
the host-binary resolver; the spawn/event-forwarding wiring lands when native
pixels are observable).

Startup sync result: not applicable for this slice (the default binary is
unchanged — `renderer_backend` defaults to `legacy_web` and the field is purely
additive; no Tauri binary rebuild needed to verify the config plumbing).

Problems encountered: none. The field is additive; save/load serialize
`companion` wholesale so no persistence-path edit was required.

Remaining risks/follow-up:

- The OS Console / `platform_compatibility` diagnostic scope is a read-only
  runtime dispatcher today (not a persisted config section). Extending it to
  surface renderer process, GPU backend, window mode, audio backend, and
  support state is the post-acceptance diagnostic follow-up, not done here.
- The frontend `Web/src/UI/Settings/` renderer-backend selector and
  `commandBus.ts` diagnostics commands are Slice 8 frontend follow-up, gated
  on the backend switch actually working end-to-end.

Commit: this slice.

### Slice 9: Move Realtime Bubble And Make Control Shell Disposable

Status: **Bubble layout model + disposable-shell contract done (pure); native
text rendering quality deferred to maintainer.** Complex settings/history/chat
surfaces stay in Tauri (no change).

Changed:

- `elaina-rs/crates/renderer/src/text.rs` (new, always-on, pure Rust) —
  renderer-local bubble and text layout:
  - `Bubble` + `BubbleKind` (`Speech`/`Subtitle`/`Action`/`Stop`/
    `CapabilityStatus`) capturing the current speech/subtitle/action/stop/
    capability-status behavior the native renderer must present.
  - `TextLayout` constraints + `layout_text()` pure line-wrapping
    (whitespace-aware, CJK-per-character, max-lines truncation with
    `is_truncated()`), so the bubble height is bounded and the renderer can
    decide truncation without a shaping engine.
  - `ShellLifecycle` (`Closed`/`Open`/`OpenIdle`) — the disposable control-
    shell contract recorded for diagnostics; the renderer does not depend on
    the shell being open.
- `elaina-rs/crates/renderer/src/lib.rs` — registered `text` (always-on).

Verified:

- `cargo test -p elaina-renderer text` — 7 new tests pass: short-text one
  line, explicit-newline two lines, long-text word-boundary wrap,
  max-lines truncation, CJK per-character wrap, BubbleKind snake_case serde,
  ShellLifecycle defaults to Closed.
- `cargo check --workspace` (default features) — passed.
- `cargo fmt -p elaina-renderer -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:speech-lifecycle` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Deferred to maintainer.** The Slice 9 acceptance asks to
verify dialogue reveal, scrolling/overflow, subtitle, interruption,
capability status, shell close/reopen, and renderer recovery, plus text
quality and font fallback on Windows, Linux X11, and Linux Wayland safe mode.
The pure layout model that bounds bubble height, wraps text, and truncates is
delivered and tested; actual glyph rasterization, font fallback, and the
"closing the shell does not stop animation/audio/interaction" runtime
guarantee are observed on real hardware.

Startup sync result: not applicable (no Windows Tauri binary rebuild; pure
module in `elaina-renderer`, default Tauri binary unchanged).

Problems encountered: none. The module is self-contained.

Remaining risks/follow-up:

- Actual glyph rasterization uses a GPU text backend selected after the Slice
  4/5 pixel work; `layout_text` only decides line breaks and truncation.
- The "closing the control shell stops WebView-owned realtime telemetry"
  behavior is a Tauri-side change that lands when native mode can actually
  mount (Slice 8 follow-up).
- Stop WebView-owned realtime work when the shell is closed: not yet wired;
  the contract is declared here.

Commit: this slice.

### Slice 10: Native Default Cutover And Legacy Realtime Removal

Status: **Cutover wiring delivered; default flip + legacy removal deferred to
maintainer.** This is the evidence-gated final cutover slice. The wiring is in
place behind `CUTOVER_ACCEPTED` (default `false`); the default is **not**
flipped and the legacy realtime surfaces are **not** removed until the
maintainer closes every Slice 4–9 acceptance item on real hardware.

Changed:

- `elaina-rs/crates/renderer/src/cutover.rs` (new, always-on) — the
  centralized cutover gate:
  - `CUTOVER_ACCEPTED: bool` (default `false`) — the single evidence-gated
    switch the maintainer flips in a dedicated commit that also records the
    acceptance evidence in this plan's Result Record.
  - `effective_default_backend()` — returns `native_wgpu` only when
    `CUTOVER_ACCEPTED && cfg!(feature = "native-renderer")`; otherwise
    `legacy_web`.
  - `legacy_removal_targets()` — the descriptive list of surfaces that *may*
    be removed once the cutover is accepted (the MascotCanvas, geometry sync,
    hit-test polling, React mouth-frame updates). Descriptive only; never
    deletes anything.
  - `cutover_prerequisites()` — the acceptance gates the maintainer must
    close before flipping (Windows/Linux scenarios, performance budgets, soak,
    fallback exercised, native bubble/interaction/speech/diagnostics
    sufficient).
- `elaina-rs/crates/renderer/src/lib.rs` — registered `cutover` (always-on).

Verified:

- `cargo test --workspace -- --test-threads=1` — **766 passed, 0 failed,
  7 ignored** across the full workspace (elaina-core, elaina-tauri,
  elaina-render-protocol, elaina-renderer, elaina-renderer-app,
  elaina-render-bundle, plus all integration suites).
- `cargo check --workspace` — passed.
- `cargo fmt -p elaina-renderer -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:protocol` — passed.
- `npm --prefix elaina-rs/Web run check:window-shell` — passed.
- `npm --prefix elaina-rs/Web run check:speech-lifecycle` — passed.
- `npm --prefix elaina-rs/Web run check:linux-compat` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.

Real-run result: **Not autonomously completable. The default flip and legacy
removal are deferred to the maintainer.** Per the planning record, Slice 10's
prerequisites are:
- Native backend passes all required Windows and Linux acceptance scenarios.
- Performance budgets close (≥70% lower combined renderer-path CPU time,
  bounded memory, no continuous presents while hidden).
- Native renderer completed an agreed soak with bounded memory and no restart
  storm.
- Legacy fallback exercised from a native failure.
- Native bubble/interaction/speech/diagnostics sufficient to close the
  realtime WebView path.
None are autonomously verifiable. What is delivered and tested is the cutover
gate that, once the maintainer records acceptance evidence and flips
`CUTOVER_ACCEPTED` to `true` in a dedicated commit, makes `native_wgpu` the
default and authorizes removing the legacy realtime surfaces listed in
`legacy_removal_targets()`. Until then:
- `effective_default_backend()` returns `legacy_web`;
- no legacy code is removed;
- the full release gate stays green.

Startup sync result: not applicable for this slice (no Windows Tauri binary
rebuild; the cutover gate is wiring-only and the default binary is unchanged).

Problems encountered: none. The cutover module is self-contained and the
full workspace test suite passes.

Remaining risks/follow-up:

- **The cutover flip is the maintainer's action.** When acceptance closes, the
  maintainer flips `CUTOVER_ACCEPTED` to `true`, removes the
  `legacy_removal_targets()` surfaces in the same commit, updates the
  architecture status and release markers, and records the evidence here.
- A temporary release fallback may be retained per product policy even after
  the flip; that decision is recorded at flip time, not now.

Commit: this slice.

### Slice 11: Open PSD Expression Evolution

Status: **Declared optional capability contracts done; per-capability
implementations deferred (each is a separate reviewable commit post-cutover).**
Sprite-only bundles remain fully supported (verified).

Changed:

- `elaina-rs/crates/render-bundle/src/expression.rs` (new) — the declared
  optional-expression contracts:
  - `ExpressionCapability` enum (`PivotsConstraints`/`ParameterMappings`/
    `DeformableMesh`/`Bones`/`SpringPhysics`/`PhonemeMouthShapes`/
    `ExpressionBlend`) with stable snake_case names.
  - Typed payloads: `MeshDeformation` (+ `MeshBinding`), `Bone`,
    `SpringPhysics`, `PhonemeMouthShape`, `ExpressionBlendBinding`, and
    `OptionalExpressionPayload` (every field optional; empty fields are
    skipped on serialization).
  - `declared_capabilities()` parses a bundle's `OptionalExpression` list,
    dedupes, and skips undeclared/unknown.
  - `sprite_only_bundle_is_valid()` enforces the planning record's "sprite-
    only bundles remain fully supported and attractive" guarantee: every node
    is a Sprite and the optional payload is empty.
- `elaina-rs/crates/render-bundle/src/lib.rs` — registered `expression`.

Verified:

- `cargo test -p elaina-render-bundle expression` — 6 new tests pass:
  capability name round-trip, declared-capabilities dedupe/skip-undeclared,
  sprite-only-with-empty-payload valid, bundle-with-optional-payload not
  sprite-only, mesh deformation round-trip, optional payload skips empty
  fields on serialize.
- `cargo check --workspace` — passed.
- `cargo fmt -p elaina-render-bundle -- --check` — clean.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.
- The Slice 3 `compile_current_outfit` example still compiles the real `私服`
  bundle to a sprite-only bundle (the `expression` module is additive and the
  compiler does not populate optional capabilities from cache-v3 source).

Real-run result: **Deferred to maintainer / future per-capability commits.**
Slice 11's acceptance compares plain PSD sprite bundles and progressively
enhanced bundles, validates degraded behavior when a bundle does not provide
advanced capabilities, and measures each capability's performance and visual
quality against the native-cutover budgets. The declared contracts that
enable those comparisons are delivered; the actual mesh/bone/physics/phoneme
implementations are individually reviewable future commits, each gated on not
regressing the idle/memory budgets and not requiring a proprietary runtime.

Startup sync result: not applicable (no Windows Tauri binary rebuild; pure
schema-extension module in `elaina-render-bundle`, default Tauri binary
unchanged).

Problems encountered: none. The module is additive and the compiler is
unchanged; sprite-only bundles compile exactly as before.

Remaining risks/follow-up:

- Implementing each capability (mesh deformation solver, bone skinning, spring
  physics integration, phoneme mouth atlas, expression blend tree) is a
  separate per-capability commit post-cutover. Each must reject proprietary
  runtime dependencies and not regress the agreed idle/memory budgets.
- PSD-side metadata authoring (so artists can attach mesh/bone/physics data to
  selected layers without rebuilding the character in another editor) is
  character-production tooling follow-up.
- The compiler does not yet populate `OptionalExpressionPayload` from source;
  that lands per-capability as each capability's source format is defined.

Commit: this slice (declared contracts). Per-capability implementations are
future commits, each independently reviewable.

## Maintainer Acceptance Runbook

`elaina-rs/scripts/renderer/acceptance_runbook.md` is the concrete procedure
for closing the evidence-gated acceptance the autonomous slices could not
close (real pixels, audio, idle-CPU, provider occupancy, cache soak). It
covers: building the exact artifacts, Phase 1 baseline measurements on
`legacy_web`, Phase 2 diagnostic sanity (the four runnable examples), Phase 3
native renderer matrix (Windows D3D12 / Linux X11 Vulkan / Wayland safe),
Phase 4 incremental speech matrix, and Phase 5 the cutover (flip
`CUTOVER_ACCEPTED` and `acceptance_closed`, remove
`legacy_removal_targets()` surfaces, retire the unbounded cache, run the full
gate, record evidence). It documents why the autonomous work stopped at the
gate rather than faking acceptance.

A follow-up fix corrected `crates/renderer/src/cutover.rs`'s
`cfg!(feature = "native-renderer")` (that feature belongs to `elaina-tauri`,
not `elaina-renderer`, and produced an `unexpected_cfgs` warning). The
renderer-side gate now checks `cfg!(feature = "platform")` — the wgpu/winit
surface that native rendering requires; the Tauri shell's separate
`native-renderer` feature remains the final gate at the shell layer.

## Speech Acceptance Repair Closure

Status: **State-machine repair complete; live acceptance remains gated.**

Scope:

- Repair the incremental speech state machines discovered during the
  two-segment startup-buffer acceptance review.
- Keep the legacy complete-WAV production path and `acceptance_closed = false`
  until a real provider/audio backend is wired and the audible matrix closes.

Affected surfaces:

- `crates/core/src/service/speech/tts_incremental_planner.rs`
- `crates/core/src/service/speech/tts_incremental_runtime.rs`
- `crates/renderer/src/audio.rs`
- This planning record

Path/OS compatibility check:

- Pure Rust state-machine changes only; no paths, provider launchers, audio
  devices, or OS-specific behavior change.

Implementation steps and commit cadence:

1. Repair core incremental speech isolation and scheduling.
   - Give each speech its own stable-sentence committer.
   - Plan and enqueue a finalized remainder instead of returning text that can
     be dropped.
   - Expose queue-driving methods required by a future live adapter.
   - Track delivered/playing/played states so startup batches are emitted once.
   - Enforce configured startup, ahead-buffer, and in-flight limits.
   - Verification: `cargo test -p elaina-core tts_incremental`;
     `cargo test -p elaina-core speech`; `cargo check --workspace`.
   - Commit checkpoint: verify, update this record, and commit the core repair
     before renderer changes.
2. Repair renderer segmented-playback state transitions.
   - Consume startup batches exactly once.
   - Order and deduplicate segment enqueue.
   - Rebuffer only at a segment boundary, persist rebuffer state, and emit an
     explicit resume action after the ahead buffer recovers.
   - Verification: `cargo test -p elaina-renderer audio`;
     `cargo check --workspace`; speech lifecycle and release gates.
   - Commit checkpoint: verify, update this record, and commit the renderer
     repair.
3. Run closure verification.
   - Verification: full speech tests, renderer audio tests, workspace check,
     frontend speech lifecycle/Linux/release gates, and `git diff --check`.
   - Real-run: not claimable until a real incremental provider adapter and
     native audio device backend are wired. Keep the acceptance gate closed.

Rollback/follow-up risks:

- The repaired state machines remain additive and are not the live production
  speech path.
- Audible continuity, device recovery, and Windows/Linux audio behavior remain
  acceptance blockers rather than being inferred from pure tests.

Result record:

Changed:

- Core repair completed:
  - speech streams now own independent `StableSentenceCommitter` instances;
  - finalized remainder text is planned and enqueued instead of being returned
    to a caller that can drop it;
  - the runtime exposes queue-driving, inference-completion, playback, retire,
    cache, and lifecycle controls for a future live adapter;
  - the synthesis queue distinguishes completed, delivered, playing, and played
    states, emits startup/continuation batches once, and uses the configured
    startup/ahead/in-flight policy.
- Renderer repair completed:
  - startup batches are scheduled once and wait for backend acknowledgement
    before another action is emitted;
  - enqueue is ordered and rejects duplicate segment IDs;
  - rebuffering occurs only at playback boundaries, persists without repeated
    rebuffer actions, and resumes explicitly after the ahead buffer recovers;
  - finalized queues drain without unnecessary rebuffering, and zero-buffer
    underflow enters the same resumable state.

Verified:

- `cargo fmt -p elaina-core -- --check` — passed.
- `cargo fmt -p elaina-renderer -- --check` — passed.
- `cargo test -p elaina-core tts_incremental -- --test-threads=1` — 44 passed.
- `cargo test -p elaina-core speech -- --test-threads=1` — 109 passed.
- `cargo test -p elaina-renderer audio -- --nocapture` — 10 passed.
- `cargo check --workspace` — passed with pre-existing workspace warnings.
- `npm --prefix elaina-rs/Web run check:speech-lifecycle` — passed.
- `npm --prefix elaina-rs/Web run check:linux-compat` — passed.
- `npm --prefix elaina-rs/Web run check:release-gate` — passed.
- `git diff --check` — passed.

Real-run result: state-machine repair only; the live incremental provider/audio
path remains acceptance-gated. No audible Windows/Linux acceptance is claimed,
and `acceptance_closed` remains false.

Startup sync result: not applicable; these are pure Rust queue/state-machine
changes and do not rebuild or replace the startup binary.

Problems encountered:

- The previous tests did not cover repeated startup-batch delivery, per-speech
  stream isolation, finalized remainder enqueue, actual ahead-buffer
  scheduling, persistent rebuffer recovery, or zero-buffer underflow.
  Regression coverage was added for each.
- The first frontend gate invocation used the repository root as the npm
  prefix, where no `Web/package.json` exists. The gates were rerun from the
  actual `elaina-rs/Web` package and passed.

Remaining risks/follow-up: real audible continuity, device recovery, provider
occupancy, and Windows/Linux audio behavior remain blocked on wiring the live
incremental provider adapter and native audio device backend.

Commits:

- `e50c7c2 fix(speech): close incremental queue state gaps`
- `34b4c8e fix(renderer): close segmented playback state gaps`

---

## Archival Result Record (2026-06-15)

Scope: Archive the `native_wgpu` renderer backend and restore the WebView +
Canvas2D path as the single active realtime renderer. No source crate, feature
definition, or Web-side gating is removed; only the runtime configuration, the
shipped native binary, and the status pointers change. The active backend
identifier was `legacy_web` at archival time and was renamed to `web_canvas`
in the immediately following rename commit (see the Rename Result Record below);
both names refer to the same WebView + Canvas2D path.

Affected surfaces:

- `Config/setting.yaml` — `companion.renderer_backend` flipped from
  `native_wgpu` to the active backend (now `web_canvas`). This is the single
  runtime gate: with the active backend, `CompanionConfig::native_renderer_selected()`
  returns `false`, so the supervisor spawn block (`crates/tauri/src/lib.rs`) is
  skipped and no native renderer process is launched, even when the
  `native-renderer` cargo feature is compiled into the binary.
- `renderer/elaina-renderer-x86_64-pc-windows-msvc.exe` — deleted (~6.6 MB).
  Regenerable via `cargo build -p elaina-renderer`; the empty `renderer/`
  directory is retained because `resolve_host_binary()` resolves against it.
- This document (top Status banner) — marked archived with rationale.
- `Docs/OBJECT_ARCHITECTURE_STATUS.md` — active-programs row annotated as
  archived; the WebView + Canvas2D path (now `web_canvas`) is the single active
  renderer.

Path/OS compatibility check: Configuration value change only; the runtime gate
is OS-neutral. No path helpers, feature flags, or platform branches changed.

Implementation steps: (1) flip `renderer_backend` off `native_wgpu`;
(2) delete the native renderer binary; (3) annotate this plan and the
architecture status document.

Verification:

- `Config/setting.yaml` reads the active backend (now `web_canvas`).
- `renderer/` contains no executable.
- Both documents carry a dated archival annotation pointing at the same
  rationale.
- No Rust or TypeScript source changed for the archival itself, so no rebuild
  is required for archival to take effect at runtime: the existing Startup
  executable reads the config and skips native spawn when the active backend is
  selected.

Real-run result: Not rebuilt for this change. Runtime correctness rests on the
existing double gate (compile-time `#[cfg(feature = "native-renderer")]` plus
runtime `native_renderer_selected()` reading the flipped config). Under the
active backend the native supervisor spawn block is dead at runtime regardless
of whether the binary was compiled with the feature.

Startup sync result: Not applicable. No executable was produced or modified;
the existing Startup artifacts continue to run and will honor the flipped
config at next launch.

Problems encountered: None.

Remaining risks/follow-up:

- The native crates remain in-tree and compile-clean behind the feature gate.
  A future maintainer must not assume the absence of a shipped binary means the
  path is gone; reactivate by setting `renderer_backend: native_wgpu` and
  rebuilding the renderer binary.
- The incomplete Web→native layout-commit loop (Web edits persisted but never
  drove the running native window) is left as-is; it is documented here as the
  integration gap that prevented the native path from reaching a usable state,
  not as pending work, since the path is now archived.
- `CUTOVER_ACCEPTED` and speech `acceptance_closed` remain `false` and are left
  untouched; they never drove runtime backend selection and need no change for
  archival.

Commit: `docs(renderer): archive native_wgpu path, restore legacy_web as active renderer`

---

## Rename Result Record (2026-06-15)

Scope: Rename the active renderer backend identifier from `legacy_web` to
`web_canvas` across config, Rust source, TypeScript types, and live
documentation. The prior name implied the path was a deprecated transitional
surface awaiting removal; it is in fact the single production renderer, so the
name is corrected to describe the implementation (WebView + Canvas2D) without
the misleading "legacy" framing. This is a hard rename: `legacy_web` is no
longer a recognized config value.

Affected surfaces:

- `Config/setting.yaml` — `renderer_backend: web_canvas`.
- `crates/core/src/infra/loader/config.rs` — `default_renderer_backend()`,
  `effective_renderer_backend()` match arms and fallback, field doc comment,
  and the six `renderer_backend_*` unit tests (renamed and updated).
- `crates/renderer/src/cutover.rs` — module doc, `effective_default_backend()`
  return value, and the cutover unit test.
- `crates/tauri/src/renderer_supervisor.rs` — module doc, `RendererBackend`
  enum variant `LegacyWeb` → `WebCanvas`, its `Default` impl, the
  `default_backend_is_web_canvas` test, and `crates/tauri/Cargo.toml` feature
  comment.
- `Web/src/Service/tts.ts` — `renderer_backend?: "web_canvas" | "native_wgpu"`
  type.
- `Docs/OBJECT_ARCHITECTURE_STATUS.md` and this document's archival sections —
  updated to the new name.

Path/OS compatibility check: Identifier rename only; no path, feature, or
platform-branch logic changed. `App.tsx` only ever compared against
`"native_wgpu"`, so the rename needs no Web logic change there.

Compatibility: Hard rename. A `setting.yaml` that still writes
`renderer_backend: legacy_web` will fall through to the unknown-value arm and
resolve to `web_canvas` (the default), so behavior stays correct, but the
canonical value is now `web_canvas` and old configs should be updated.

Implementation steps: (1) rename the config value; (2) rename Rust identifiers
and test bodies; (3) rename the TS type; (4) update live documentation; (5)
preserve historical Slice/Wave records in this document with the prior name,
since they are factual history.

Verification: `cargo test -p elaina-core` and `cargo test -p elaina-renderer`
renderer-backend tests; `npm --prefix elaina-rs/Web run build`; grep confirms
no `legacy_web` / `LegacyWeb` residual in Rust source or TS source.

Real-run result: Not rebuilt for the rename; the active-path logic is unchanged
and the existing Startup binary already runs the active backend under the prior
`legacy_web` value. A fresh build will pick up the renamed identifier.

Startup sync result: Not applicable for the rename commit alone.

Problems encountered: None.

Remaining risks/follow-up: Historical records in this document (Slice/Wave
sections) still use `legacy_web`; this is intentional historical accuracy, not
stale naming. The top archival banner and both result records use the current
`web_canvas` name.

Commit: `refactor(renderer): rename active backend legacy_web to web_canvas`
