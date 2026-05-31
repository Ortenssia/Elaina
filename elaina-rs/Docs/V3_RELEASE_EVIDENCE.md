# V3 Release Evidence

Target: `elaina-object-architecture-v3.0`

Runtime version: `object-architecture-v3.0.0`

Branch: `codex/v3-framework`

## Runtime Gates

- `settings_read { scope: "readiness_gate" }` reports `object-architecture-v3.0.0`.
- `settings_read { scope: "v3_transition_framework" }` defines all four transition turns.
- `settings_read { scope: "proactive_os" }` exposes focus, quiet, companion, and maintenance modes.
- `settings_read { scope: "diagnostics_bundle" }` exposes degraded state, scheduler recovery, and backup/restore smoke metadata.
- `settings_read { scope: "v3_release_gate" }` exposes profiles, installer/update manifest, stable backup/restore flow, release evidence requirements, and final checks.

## Write Evidence Paths

- `settings_write { action: "write_diagnostics_bundle" }` writes JSON under `Data/Runtime/diagnostics`.
- `settings_write { action: "write_v3_release_evidence" }` writes JSON under `Data/Runtime/release_evidence`.

## Verified Commands

- `cargo check --workspace`
- `cargo test -p elaina-core`
- `cargo test --workspace`
- `npm run check:protocol`
- `npm run check:window-shell`
- `npm run check:release-gate`
- `npm run build`

## Soak Status

The soak suite is present as ignored integration tests and listed in the v3 release gate targets:
- `overnight_idle_no_unbounded_growth`
- `interruption_cancels_active_action`
- `tts_failure_visible_recoverable_audited`
- `scheduler_state_corruption_recovers`

The committed gate requires these targets to remain visible in `v3_release_gate.release_evidence.soak_targets` even when live-provider soak execution is deferred.
