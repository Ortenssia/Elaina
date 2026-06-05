# Linux Compatibility Reference

## Purpose

This document defines the platform contract for running the Rust/Tauri
workspace on Linux without weakening the Windows desktop experience.

The `linux_compatibility` readiness gate is closed for the current release
line. The L0-L6 sections below are retained as implementation evidence and
compatibility scope, not as an open checklist.

Target statement:

```text
Elaina should run on Linux as the same governed object runtime, with platform
features either implemented natively or explicitly degraded with visible status.
```

Linux compatibility is not a cosmetic packaging task. It touches:

- Tauri WebKitGTK build/runtime dependencies.
- Transparent and click-through desktop-window behavior.
- System tray behavior.
- Desktop capture, system stats, volume control, and foreground-window sensing.
- Python/TTS service launch paths.
- Coding-agent process control and tool discovery.
- Asset protocol scope and filesystem paths.
- Start scripts, release gates, and CI.

Primary upstream dependency note: Tauri v2 uses WebKitGTK on Linux and its
official Linux prerequisites currently require `webkit2gtk-4.1` development
packages on Debian/Ubuntu-style systems. Build baselines should follow the
oldest supported Linux distribution that provides the required WebKitGTK 4.1
packages.

References:

- https://v2.tauri.app/start/prerequisites/
- https://v2.tauri.app/reference/webview-versions/
- https://v2.tauri.app/distribute/appimage/
- https://v2.tauri.app/distribute/rpm/

## Compatibility Baseline

### Platform-Neutral Surfaces

- Core object protocol, command dispatch, event bus, runtime settings, Life OS,
  memory, scheduler, and social-account ledgers are platform-neutral Rust.
- SQLite and filesystem persistence already use `PathBuf` in most production
  paths.
- TTS service manifests already choose Windows `Scripts/python.exe` vs Unix
  `bin/python`, and use `;` vs `:` for `PYTHONPATH`.
- Coding-agent command discovery already has a Unix executable lookup path.
- Plugin sidecar runtime already chooses Windows script wrappers vs Unix shell
  scripts in tests.
- Camera capture persists browser-provided data URLs and should remain
  platform-neutral.

### Platform-Specific Surfaces

| Area | Current state | Linux requirement |
|---|---|---|
| Tauri build deps | Windows-first local setup | Document and validate WebKitGTK 4.1, tray, icon, AppImage/deb/rpm dependencies |
| `tauri.conf.json` asset scope | Hard-coded `E:/Elaina` and user picture paths | Generate or configure Linux-safe asset scopes rooted at project/user data dirs |
| Main transparent overlay | Uses transparent, always-on-top, click-through hit-test loop | Validate on X11 and Wayland; degrade to framed/control-window mode when unsupported |
| Managed browser profile | `data_directory` set only under `cfg(target_os = "windows")` | Set platform-specific data directory on Linux too |
| System stats | PowerShell/CIM only, Linux returns `0|0|0` | Add `/proc`, `sysinfo`, or command-backed Linux stats with NVIDIA optional support |
| Desktop capture | PowerShell `System.Windows.Forms` screenshot | Add Linux backend: portal/spectacle/gnome-screenshot/scrot fallback, with permission-aware errors |
| System volume | Windows PowerShell capability | Add Linux PulseAudio/PipeWire backend or mark unsupported with capability status |
| Foreground/idle sensing | Windows `user32`; non-Windows returns zero/None | Add X11/Wayland-aware presence backend; keep Wayland restrictions explicit |
| Start scripts | `start_elaina.bat`, `build_release.bat` | Add `start_elaina.sh`, Linux env loading, and optional systemd user unit docs |
| TTS engine bootstrap | Assumes local Windows-style voice engine setup in docs/scripts | Add Linux environment bootstrap checks and engine availability status |
| Process tree kill | Windows `taskkill`; Unix uses `kill -TERM -<pid>` | Spawn coding-agent sessions in their own process group/session before relying on group kill |
| Default coding workspace prompt | UI prompts `F:/Elaina` | Use runtime/project-root default and display OS-native examples |
| Release gates | Windows local commands only | Add Linux compile/smoke gate and CI matrix once code compiles on Linux |

## Compatibility Policy

Linux support should be honest rather than pretending every desktop feature has
equal semantics everywhere.

Support levels:

```text
supported      Feature implemented and covered by Linux validation.
degraded       Feature works with reduced behavior and explains why.
unsupported    Feature is unavailable on this platform and returns a governed diagnostic.
unknown        Feature has not been validated on the current desktop environment.
```

Required behavior:

- No Linux-only panic for optional desktop capabilities.
- Capabilities that cannot run on Linux must return structured diagnostics,
  not hang or silently succeed.
- Settings/OS Console should show platform support status for desktop capture,
  volume control, environment awareness, click-through overlay, and TTS engines.
- Windows-only implementations may stay, but their fallback path must be
  deliberate and tested.

## Compatibility Dimensions

### L0: Platform Inventory And Gate Surface

Purpose: make platform support visible from code and docs.

Controls:

- Add a `settings_read { scope: "platform_compatibility" }` runtime scope.
- Report OS, arch, Tauri shell support, WebView family, asset scope root,
  optional tool availability, and per-capability support status.
- Add a Rust `PlatformSupportSnapshot` DTO under `interface` or `runtime`
  settings types.
- Add OS Console display for platform compatibility.
- Extend release-gate docs to include the Linux route without requiring Linux
  parity before L1.

Verification:

- Windows reports current supported features.
- Linux builds can report degraded/unsupported features before they are fully
  implemented.
- `npm run check:release-gate` verifies the docs mention the current Linux
  compatibility phase.

### L1: Linux Compile Baseline

Purpose: `cargo check --workspace` and `npm run build` pass on a clean Linux
developer machine.

Controls:

- Update `tauri.conf.json` asset protocol scope so Linux paths are not blocked
  by Windows-only allow entries.
- Ensure all `cfg(target_os = "windows")` APIs have Linux-safe compile paths.
- Move Windows-only command construction behind small platform helper functions
  where direct fallbacks are currently embedded in feature code.
- Add `scripts/linux/install-prereqs-ubuntu.sh` documentation or command block
  for Tauri v2 prerequisites.
- Add `start_elaina.sh` as a Linux launcher that loads `.env` without printing
  secrets and starts the packaged binary or `cargo tauri dev`.

Verification:

- On Ubuntu 22.04 or Debian 12 baseline:
  - `npm --prefix Web install`
  - `npm --prefix Web run build`
  - `cargo check --workspace`
  - `cargo test -p elaina-core -- --test-threads=1`
- Unsupported optional capabilities fail gracefully.

### L2: Tauri Shell And Window Behavior

Purpose: the app can run as a usable Linux desktop app even if overlay behavior is
degraded.

Controls:

- Set browser and managed-window `data_directory` for Linux, not only Windows.
- Validate main transparent window and click-through loop under X11.
- Detect Wayland or unknown compositors and default to a non-click-through
  framed/normal interaction mode if transparent pass-through is unreliable.
- Add a setting for Linux window mode:
  - `desktop_overlay`
  - `normal_window`
  - `diagnostic_safe`
- Audit tray behavior and add fallback menu/status in the main window if tray is
  unavailable.
- Document WebKitGTK CSS/runtime differences to QA: transparency,
  `backdrop-filter`, audio autoplay, scrollbars, multi-window behavior.

Verification:

- App opens on Linux and the user can reach settings without click-through
  trapping input.
- `browser.elaina`, settings window, and platform window can open/close.
- Wayland fallback is explicit and visible.

### L3: Platform Capability Backends

Purpose: replace Windows-only desktop integrations with Linux equivalents or
honest diagnostics.

Controls:

- `get_system_stats`:
  - CPU/memory from `/proc` or a Rust system-info crate.
  - app memory from current process stats.
  - optional NVIDIA GPU via `nvidia-smi` if available.
- `DesktopCaptureCapability`:
  - prefer desktop portal when available.
  - fallback to `gnome-screenshot`, `spectacle`, or `scrot` if installed.
  - return `unsupported` with repair hints when no backend exists.
- `SystemVolumeCapability`:
  - support `wpctl` for PipeWire first.
  - fallback to `pactl` for PulseAudio.
  - otherwise return degraded diagnostic.
- Environment awareness:
  - idle time and active window title through X11 when available.
  - Wayland support only through portal/desktop-specific APIs when safe.
  - keep local-title permission gate unchanged.

Verification:

- Capability descriptors include platform support metadata.
- SecurityGuard behavior and audit entries are unchanged.
- Linux unavailable features produce actionable messages in OS Console.

### L4: Process, Coding-Agent, And Plugin Reliability

Purpose: local agents and sidecars behave predictably on Linux.

Controls:

- Spawn coding-agent sessions in a process group/session on Unix so group kill is
  reliable.
- Validate `codex`, `claude`, and MCP command discovery on Unix paths.
- Replace hard-coded `F:/Elaina` UI defaults with runtime project-root defaults.
- Verify worktree creation, diff collection, approve/discard, and log tail on
  case-sensitive filesystems.
- Add Linux plugin sidecar smoke using executable shell scripts and JSON stdin.

Verification:

- `cargo test -p elaina-core coding_agent -- --test-threads=1` passes on Linux.
- Fake adapter worktree flow passes on Linux.
- Unix process cancellation reports deterministic terminal causes.

### L5: TTS, Voice, And Media Runtime

Purpose: voice services can be started or diagnosed on Linux.

Controls:

- Document Linux Python/conda layout for each voice engine.
- Add a preflight command that checks engine directories, Python executables,
  expected ports, model paths, and executable permissions.
- Ensure service logs are written under the same `Data/Logs/services` contract.
- Make `start_elaina.sh` optionally start a configured default TTS service.
- Verify browser audio output and microphone capture under WebKitGTK.

Verification:

- OS Console can start/stop/restart supported Linux TTS services.
- Missing engines are reported as setup gaps, not runtime crashes.
- Audio/microphone behavior has a manual QA checklist.

### L6: Packaging And CI

Purpose: produce a Linux artifact and keep it from regressing.

Controls:

- Add CI or documented local job for Ubuntu 22.04 or Debian 12.
- Build AppImage/deb/rpm only on Linux.
- Keep the build baseline old enough for target distributions with WebKitGTK
  4.1 packages.
- Add `npm run check:linux-compat` once the platform snapshot exists.
- Add release checklist items for Linux build, launch smoke, managed-window
  smoke, and degraded capability diagnostics.

Verification:

- Linux artifact launches on the supported baseline.
- Release evidence records distro, desktop session (`X11`/`Wayland`), WebKitGTK
  version, and unsupported/degraded features.

## Historical First Implementation Slice

The first code slice was scoped as L0 plus the cross-cutting parts of L1:

1. Add `PlatformSupportSnapshot`.
2. Add `settings_read { scope: "platform_compatibility" }`.
3. Add OS Console panel entry.
4. Normalize `F:/Elaina` UI defaults to runtime project root.
5. Update Tauri asset scope plan or config so Linux app assets can load.
6. Add release-gate/doc check marker for `linux_compatibility`.

That slice established a truth surface before backend-specific Linux behavior
was implemented. It also kept Windows behavior stable while Linux support grew.

## Appendix: WebKitGTK QA Compatibility Checklist

This checklist documents key rendering, multimedia, and windowing behavior
differences between WebView2 on Windows and WebKitGTK on Linux.

### Transparency And Compositing

- **WebKitGTK on X11**: transparency is supported but requires an active
  compositing manager, such as picom on i3/Xmonad or a built-in X11 compositor.
  Without compositing, transparent areas can render black.
- **WebKitGTK on Wayland**: standard Tauri transparency is active, but input
  click-through is not natively supported through `set_ignore_cursor_events` in
  standard Wayland windowing. Elaina degrades to a framed `normal_window` to
  avoid mouse lockouts.

### CSS And Layout Details

- **Backdrop filter**: `backdrop-filter` overlays can be unreliable or ignored
  in WebKitGTK unless hardware acceleration is enabled and supported by the GPU
  driver. Overlay paths should keep solid translucent fallbacks for readability.
- **Scrollbars**: custom `::-webkit-scrollbar` styles are supported but can
  render differently depending on the GTK theme. Prefer standard CSS overflow
  behavior when exact visuals are not required.

### Media And Autoplay

- **Autoplay policy**: WebKitGTK defaults to strict audio autoplay blocking
  without prior user interaction. The Tauri startup config uses
  `--autoplay-policy=no-user-gesture-required`, but manual QA should still
  verify character voice playback.
- **Formats**: audio assets should use broadly supported formats such as `.wav`
  or `.ogg`. WebKitGTK uses GStreamer underneath, so target systems need the
  required `gstreamer` plugin sets installed.

## Compatibility Boundaries

- Full Wayland click-through parity.
- Guaranteed desktop capture on every compositor.
- Bundling voice models or CUDA dependencies.
- Cross-compiling Linux artifacts from Windows.
- Replacing Tauri/WebKitGTK with another shell.

## Decisions To Revalidate Before Linux Release Evidence

- First supported baseline: Ubuntu 22.04, Ubuntu 24.04, Debian 12, or Arch?
- Should Linux default to `normal_window` instead of `desktop_overlay`?
- Which voice engines are required for Linux v1 support?
- Should desktop capture require portal-only permission flow, or allow legacy
  screenshot tools as fallback?
- Should Linux social connector run as a sidecar process, systemd user service,
  or manual developer process in the first pass?
