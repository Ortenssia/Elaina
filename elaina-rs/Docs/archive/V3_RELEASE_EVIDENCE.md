# V3 Release Evidence

Target: `elaina-object-architecture-v3.3`

Runtime version: `object-architecture-v3.3.0`

Branch: `main`

## Runtime Gates

- `settings_read { scope: "readiness_gate" }` reports `object-architecture-v3.3.0`.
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

Two soak tests are now active (no longer `#[ignore]`):
- `soak_scheduler_tick_cycle` — verifies 5 interval ticks complete without errors; includes leak assertion
- `soak_readiness_gate_stability` — verifies 50 readiness gate reads stay consistent; includes leak assertion

Remaining ignored soak tests require external services (TTS, LLM API, camera, desktop capture):
- `soak_tts_style_bert_synthesis`
- `soak_tts_service_lifecycle`
- `soak_camera_capture_frames`
- `soak_desktop_capture`
- `soak_dialogue_roundtrip_with_memory`
- `soak_live_provider_api`

The committed gate requires these targets to remain visible in `v3_release_gate.release_evidence.soak_targets` even when live-provider soak execution is deferred.

## v3.3: Unified Proactive Companionship

- `CompanionConfig.proactive_companion: bool` (default false) — master toggle for all proactive behaviors
- Settings UI: single "主动陪伴" checkbox replaces separate `interactive_mode` and scheduler job controls
- `idle_proactive_greeting` scheduler job: `auto_execute: true`, synced with toggle on config save
- Timed roast gate: `proactive_companion` replaces `interactive_mode` in frontend timer

## v3.2: Structural Re-organization

- `interface/runtime.rs` (2763 lines) modularized into 7 submodule files
- `MemoryRepo` trait split into `MemoryRepo` + `SecurityLedger` + `TaskLedger`
- File-length guidelines reframed: responsibility first, line count second
