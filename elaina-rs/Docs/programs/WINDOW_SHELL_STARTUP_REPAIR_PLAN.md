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
