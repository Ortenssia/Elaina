# Window Shell Startup And Controls Repair

Status: Complete (2026-09-23).

Scope:

- Remove the unintended desktop-sized main-window flash while runtime
  settings are still loading.
- Keep minimize, maximize/restore, and quit controls available on the
  undecorated main window during loading and normal companion use.

Affected surfaces:

- Main Web window sizing effect and its initial runtime-config fallback.
- Main window UI control overlay, click-through hit regions, and Tauri window
  capability permissions.
- The existing window-shell regression checker and Web build. No dialogue,
  provider, managed-window descriptor, or persistence schema changes.

Path/OS compatibility check:

- No paths are introduced. Window operations use Tauri's portable window API.
- Linux continues to choose its configured decorated/degraded mode; the
  additional main-window controls may coexist with native decorations there.
  Managed Settings and Platform windows retain their existing behavior.

Implementation steps:

1. Do not apply any frontend window-size preference until the actual runtime
   configuration is available. The configured 850x650 Tauri window remains
   stable during initial rendering; an explicitly selected desktop overlay
   still expands when configuration arrives.
2. Add small persistent main-window controls above the loading screen and
   companion stage. Wire quit to the existing command and minimize/maximize to
   Tauri; register their bounds in the transparent window hit-region pipeline.
3. Grant only the needed main-window API permissions and extend the focused
   shell checker for the startup fallback and controls contract.

Verification:

- Run the focused Web window-shell check and full Web build.
- Run `cargo check --workspace` and the Debug Tauri build because the Tauri
  capability configuration and shipped Web bundle both change.

Real-run plan:

- Launch the exact Debug executable hidden with the project root as working
  directory. Capture window-size lifecycle evidence via a bounded native
  window geometry probe and confirm no desktop-sized intermediate window in
  the configured 850x650 scenario. Confirm the window survives bootstrap and
  the existing quit command contract remains available. Background evidence
  cannot prove visual polish or pointer ergonomics; report that limit.

Startup sync plan:

- After the verified Debug build, copy only its executable to the repository
  `Startup/elaina-tauri-debug.exe` and compare SHA-256 hashes. Do not build or
  replace Release.

Rollback/follow-up risks:

- Transparent windows require hit-region registration for clickability. A
  native window capability omission would leave minimize/maximize inoperative.
- An explicit desktop-overlay preference still intentionally uses the monitor
  work area; only the provisional startup expansion is removed.

## Result

Changed:

- `MainWindow` no longer substitutes `desktop_overlay` before runtime config
  arrives. `useWindowShell` leaves the initial Tauri size alone until there is
  an actual preference and does not override an already maximized window.
- A persistent three-button control strip is mounted above both the loading
  screen and normal companion stage. It invokes minimize, toggle maximize, and
  the existing protocol-backed quit action. Its bounds are registered with
  the transparent window's interactive hit-region registry.
- A main-window-only capability grants the required Tauri operations; the
  generated capability schema updated with it. The focused shell checker now
  guards the startup fallback, mounting, wiring, hit region, and permissions.

Verified:

- `npm --prefix elaina-rs/Web run check:window-shell`: passed after the final
  checker change.
- `npm --prefix elaina-rs/Web run build`: passed TypeScript, all Web gates,
  and Vite. Existing dynamic-import and large-chunk advisories remain.
- `cargo check --workspace` and `cargo build -p elaina-tauri`: passed in Debug.
- `git diff --check`: passed with only existing CRLF conversion notices.

Real-run result:

- On Windows, the exact Debug executable was launched with `Start-Process
  -WindowStyle Hidden` from the project root. A Win32 `GetWindowRect` probe
  sampled its main-window handle every 50 ms for approximately 16 seconds.
  The handle initially reported a 13x13 creation placeholder at 162 ms, then
  850x650 at 228 ms, and remained 850x650 for the rest of the sample. No
  monitor-sized intermediate frame was recorded. The app remained alive
  through bootstrap, and only the test app and its owned voice children were
  stopped afterward.
- The probe verifies geometry, not pixels or pointer interaction. The buttons
  were checked by compiled wiring, scoped permissions, and hit-region checks;
  their on-screen appearance and click ergonomics remain unverified under the
  background-only acceptance policy.

Startup sync result:

- The verified Debug executable was copied to repository-root
  `Startup/elaina-tauri-debug.exe`. Both SHA-256 hashes equal
  `8E443AF995BA724931233C0DC72390D668D9B7DBF25EBAB768919E37D3254E71`.
  Release was not built or changed.

Problems encountered:

- An initial detached `Start-Process` launch did not persist long enough to
  sample; keeping the launch and native geometry sampler in one command
  yielded a complete trace. This was a verification process-lifecycle issue,
  not an application build or startup failure.

Remaining risks/follow-up:

- An explicitly selected `desktop_overlay` will still intentionally fill the
  monitor work area after config loads. Window controls on Linux may coexist
  with native decorations in its normal/diagnostic mode.

Commit:

- `fix(window): keep startup viewport stable and expose window controls`

## 2026-09-26: Startup fit and character-only desktop layout

Status: Complete (2026-09-26).

User requirements and scope:

- Fit startup content to the supported viewport without a scrolling entry
  panel. Make the central star the single quick-entry button in both launch
  modes; keep engine readiness and background loading unchanged.
- Use visible character pixels to admit hover, clicks, drag starts and wheel
  gestures. Remove stage/wrapper rectangles and semantic bounding-box fallbacks
  that capture transparent space. Keep independent toolbar/bubble controls.
- Allow zoom only in explicit layout mode. Character dragging in layout mode
  moves the character; normal dragging keeps the companion arrangement together.
- Expand the layout surface to the physical virtual desktop (including negative
  monitor origins), retain it after saving, and preserve the scene's screen
  position across expansion. Do not clamp layout edits to the old window.

Affected surfaces: LoadingScreen and loading presentation; CompanionStage;
MascotCanvas and its hit testing; portable desktop geometry helper and shell
size persistence; scoped main-window permissions; existing browser harnesses.
No provider, dialogue, model or persistence schema migration is involved.

Compatibility: derive monitor bounds and DPI from Tauri monitor/window APIs.
If desktop geometry is unavailable, report the degraded state and keep the
existing window usable. Use no platform-specific paths in production code.
Transparent input remains controlled by the existing render-object protocol;
alpha-derived rectangular runs preserve holes without a new native protocol.

Verification plan: executable headless browser cases for minimum/normal
startup sizes, mouse and keyboard star activation, transparent/opaque pixels,
layout-only zoom, cancellation, desktop expansion and layout persistence. Run
the full Web build, workspace check and Debug Tauri build. These background
tests exercise production components with an explicit mocked native boundary;
they do not establish physical mouse feel or actual multi-monitor DPI behavior.
Sync the verified Debug executable into repository Startup and record hashes.

Risks: alpha readback and native-region traffic must stay bounded; desktop
resize must not overwrite the saved normal window size or clamp the layout
before coordinate rebasing. Native compositor/platform constraints may degrade
full-desktop placement and must produce a visible notice. Existing concurrent
changes must be preserved and excluded from the scoped commit.

Planned commit: `fix(companion): constrain gestures to character and unlock desktop layout`.

Implementation refinement: the native click-through loop also needs to preserve
an admitted primary-button gesture until release. Otherwise a fast drag across
transparent pixels can lose input before the next alpha-region update. Add a
small Windows button-state adapter and tested capture latch; other platforms
retain their existing compositor behavior when button state is unavailable.

### 2026-09-26 results

Implemented:

- Startup composition adapts to available height, hides optional decoration on
  small viewports, and exposes one central star button in production and
  development. Engine preparation still continues after quick entry.
- The rendered canvas alpha admits character hover, clicks, drag starts and
  layout wheel zoom. Alpha scanline runs replace layer and wrapper rectangles
  in native hit testing, preserving transparent margins and interior holes.
  Blank stage drag/resize handlers and toolbar native drag regions are removed.
- Zoom controls and reset are guarded by explicit layout mode. Zoom keeps the
  character's feet fixed and scales the arrangement together. Layout dragging
  moves the selected element; ordinary character dragging moves the arrangement.
- Entering layout expands to the physical monitor union, including negative
  monitor origins and the full monitor height. Scene coordinates are rebased
  across DPI/window-origin changes. Saving retains the desktop surface and
  layout; StrictMode restoration shares one native transition. Rejected native
  geometry restores the previous window and reports a visible notice.
- The Windows click-through loop retains an admitted primary-button gesture
  across transparent regions until release. Non-Windows environments retain
  their existing compositor behavior when global button state is unavailable.

Verification (background only):

- Full Windows-node `npm --prefix elaina-rs/Web run build`: passed TypeScript,
  all configured gates and Vite. Existing chunk-size/dynamic-import notices
  remain; no unrelated source cleanup was included.
- `node elaina-rs/Web/scripts/check-companion-window.mjs`: passed the production
  React fixture with transparent margins and an interior hole, native alpha
  regions, normal-mode wheel rejection, virtual-desktop expansion, screen
  position preservation, independent layout movement beyond the old window,
  foot-anchored zoom, cancellation/Escape, persistence, StrictMode restore,
  capture suppression, mixed-DPI coordinate math and rejected native geometry.
- `node elaina-rs/Web/scripts/check-loading-readiness.mjs`: passed at browser
  window sizes 520x480, 850x750 and 1275x1070, including no scroll overflow,
  reachable central star/progress, keyboard focus, exactly-once completion,
  continued background readiness and failure/unmount cleanup. The minimum
  scenario was rerun after the final responsive SVG adjustment.
- `node elaina-rs/Web/scripts/check-window-controls-ui.mjs`: passed control
  visibility, focus, hover, native action routing and moved-toolbar ownership.
- `cargo check --workspace`: passed. `cargo test -p elaina-tauri
  pointer_capture::tests -- --nocapture`: 2 passed. Final
  `cargo build -p elaina-tauri`: passed in Debug and embeds the final Web bundle.
  Existing unused-import/test-helper warnings remain outside this change.
- Scoped staged `git diff --check`: passed. Pre-existing workspace edits were
  preserved and excluded from the commit using a pre-edit baseline.

Problems encountered and limits:

- Linux Node could not load the installed Windows Rollup native dependency;
  rerunning the full build with the bundled Windows Node/npm succeeded. One
  browser run raced Vite's asset-directory replacement and was rerun after
  the build completed. Both were verification-environment issues.
- Browser harnesses execute production UI with an explicit mocked Tauri/model
  boundary. They verify DOM geometry and interaction contracts, not physical
  desktop pointer feel, live model output or native multi-monitor compositor
  behavior. Actual mixed-DPI window-manager behavior and visual polish remain
  unverified; unsupported geometry produces the documented degraded notice.
- Native hit regions sample the latest rendered alpha every 250 ms at no more
  than CSS/source resolution. Animated edges may have a short native hover
  delay; gesture admission checks the current frame and active drags are held.

Startup sync:

- The final Debug binary was copied to repository `Startup/elaina-tauri-debug.exe`
  through a verified temporary copy and recoverable previous-file rename.
  Source and deployed SHA-256 both equal `47c74b065fadec442398af1e13fc6ef9db5f155f0ab19855ef507125324225e8`.
  No running user process was stopped. Release was not built or replaced.
- Detailed local evidence is under `Data/Runtime/character-layout-20260926/`.

Commit name: `fix(companion): constrain gestures to character and unlock desktop layout`.
