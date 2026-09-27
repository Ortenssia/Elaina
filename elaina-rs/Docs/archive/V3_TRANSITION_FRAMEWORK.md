# V3 Transition Framework

Target: `elaina-object-architecture-v3.0`

Baseline: `object-architecture-v2.3.0`

This file is the operating contract for the next four implementation turns. Each turn must leave code, tests, and release-gate evidence behind; route changes should move through object protocol surfaces unless they are explicitly legacy compatibility shims.

## turn_1: Framework and protocol closure

Goal: make the v3 path visible to runtime and close the managed-window protocol gap.

Required outcomes:
- `runtime.elaina` exposes `settings_read { scope: "v3_transition_framework" }`.
- `window.main` supports `window_open` and `window_close`.
- Frontend managed windows call the object protocol instead of `open_window_cmd` / `close_window_cmd`.
- `npm run check:release-gate` exists and is part of `npm run build`.

Exit gate:
- `npm run check:protocol`
- `npm run check:window-shell`
- `npm run check:release-gate`
- `cargo check --workspace`

## turn_2: Proactive OS and permission center

Goal: promote proactive behavior from hidden scheduler jobs into visible daily-control surfaces.

Required outcomes:
- Focus, quiet, companion, and maintenance modes.
- Safe auto-execute policy for scheduler jobs and action plans.
- Task/action timeline UI for user review and interruption.
- Permission center for security grants and audit review.

Runtime surface:
- `runtime.elaina` exposes `settings_read { scope: "proactive_os" }`.
- `runtime.elaina` supports `settings_write { action: "set_proactive_mode", mode }`.
- Scheduler ticks apply `proactive_policy_allows_auto_execute()` before executing due jobs automatically.

Exit gate:
- Scheduler tick tests.
- Permission grant/audit tests.
- Frontend build.

## turn_3: Reliability recovery and diagnostics

Goal: make failures visible, recoverable, and exportable.

Required outcomes:
- Service supervisor degraded-state and restart-limit reporting.
- Diagnostics bundle entry point.
- SQLite backup/restore plan and smoke path.
- Scheduler-state corruption recovery.

Runtime surface:
- `runtime.elaina` exposes `settings_read { scope: "diagnostics_bundle" }`.
- `runtime.elaina` supports `settings_write { action: "write_diagnostics_bundle" }`.
- Scheduler state loading preserves corrupt state files and restores default jobs.
- Service supervisor status reports restart attempts, max restart attempts, and restart-limited state.

Exit gate:
- `cargo test -p elaina-core`
- Supervisor recovery tests.
- Diagnostics bundle smoke test.

## turn_4: Installer profiles and v3 release gate

Goal: close v3.0 as a daily-role OS.

Required outcomes:
- Multi-character/profile management.
- Installer/update manifest runway.
- Stable backup/restore flow.
- Release-gate evidence report.

Runtime surface:
- `runtime.elaina` exposes `settings_read { scope: "v3_release_gate" }`.
- `runtime.elaina` supports `settings_write { action: "write_v3_release_evidence" }`.
- Readiness gate reports `object-architecture-v3.0.0` and includes a `v3_release_gate` check.
- OS Console surfaces profile catalog, installer/update manifest, backup/restore flow, and release evidence path.

Exit gate:
- `cargo test --workspace`
- `npm run build`
- `readiness_gate.ready == true`
- Soak subset evidence for idle, cancellation, TTS recovery, and scheduler-state recovery.

## Release Gate Surface

Required commands:
- `cargo check --workspace`
- `cargo test -p elaina-core`
- `npm run check:protocol`
- `npm run check:window-shell`
- `npm run check:release-gate`
- `npm run build`

Required runtime scopes:
- `readiness_gate`
- `v3_transition_framework`
- `proactive_os`
- `diagnostics_bundle`
- `v3_release_gate`

Required protocol commands:
- `window_quit`
- `window_launch_mode_read`
- `window_open`
- `window_close`
- `window_click_through_update`
- `settings_read`
- `settings_write`
- `plugin_invoke`
