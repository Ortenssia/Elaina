# Renderer Baseline Observation Harness

This directory contains the repeatable performance and speech observation
harness for the native realtime renderer program
([NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md](../../Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md),
Slice 0).

The harness is intentionally tool-independent. It records process CPU time,
private working set, renderer/GPU child-process behavior, frame cadence, and
scenario metadata without depending on a specific monitoring product. It is the
"repeatable renderer performance observation harness or documented command set"
required by Slice 0.

## Files

- `sample-windows.ps1` — Windows PowerShell sampler. Resolves the project root
  from the script location at runtime; never embeds a drive letter, username, or
  absolute workspace path. Records per-process CPU time, private working set,
  and child-process identity at a configurable sample interval and duration.
- `scenarios.md` — the documented command set for each Slice 0 baseline
  scenario (idle visible, minimized/hidden, active speech, short/medium/long
  speech, stop/replacement, settings stress, skin reload). Each scenario names
  the exact artifact to run, the observation window, the metrics to capture,
  and the evidence filename pattern.

## Portable Path Policy

All scripts resolve the project root through the script's own location
(`$PSScriptRoot`) and walk up to the repository root. They accept an optional
`-Artifact` parameter for the exact executable under test and an optional
`-OutDir` for evidence output. No absolute path is hard-coded. This complies
with the Mandatory Change Protocol (no hard-coded paths, no single-OS lock-in).

The Windows sampler is the initial Windows reference. A Linux equivalent
(`/proc`-based, or `ps`/`pidstat`-based) is added in a later slice alongside the
Linux X11/Wayland acceptance matrix; it must follow the same portable-path rule
and report `supported`/`degraded`/`unsupported`/`unknown` status for any
platform-specific counter it cannot read.

## Usage

```pwsh
# Resolve the built exact release artifact and sample an idle-visible scenario.
pwsh ./elaina-rs/scripts/renderer/sample-windows.ps1 `
  -Artifact <path-to-elaina-tauri.exe> `
  -ProcessName elaina-tauri `
  -DurationSec 600 `
  -IntervalSec 2 `
  -Scenario idle_visible `
  -OutDir <evidence-dir>
```

See `scenarios.md` for the full scenario list and the evidence format each
sample must satisfy.

## Real-Run Owner

This harness produces raw samples only. The sustained idle, minimized, speech,
stress, and skin-reload observations required by Slice 0 are performed by the
maintainer on representative hardware against the exact release artifact, then
referenced from the planning record's Result Record. Automated runs of this
harness by a coding agent do not satisfy the real-run acceptance requirement.
