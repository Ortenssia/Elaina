# Renderer Baseline Scenario Command Set

This is the documented command set for the Slice 0 baseline observations
required by
[NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md](../../Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md).
Each scenario names the exact artifact to run, the observation window, the
metrics to capture, and the evidence filename pattern produced by
`sample-windows.ps1`.

These observations are **real-run** evidence. They must be performed by the
maintainer on representative hardware against the exact current release
artifact, then referenced from the planning record's Result Record. An automated
run of the sampler by a coding agent does not satisfy the real-run acceptance
requirement.

## Prerequisites

- Build the exact current release artifact: `cd elaina-rs/crates/tauri &&
  cargo build --release`. Synchronize the result to the repository-root
  `Startup` directory per the ENGINEERING_GUIDE Build Constraints before
  sampling.
- Record `git rev-parse HEAD` as `build_commit` in each evidence sidecar.
- Record CPU, GPU, display refresh rate, OS/session, character/outfit, and
  speech provider/model/hot-warm-cold state for every scenario. The performance
  evidence format is defined in the planning record's
  "Performance Evidence Format" section.
- Restore the app to its normal state after sampling.

## Scenarios

Each scenario uses `sample-windows.ps1` with the listed parameters. The
`-Artifact` value is the exact built executable; the `-OutDir` is a maintainer
evidence directory.

### 1. Idle visible

```pwsh
pwsh ./elaina-rs/scripts/renderer/sample-windows.ps1 `
  -Artifact <release exe> -ProcessName elaina-tauri `
  -DurationSec 600 -IntervalSec 2 -Scenario idle_visible -OutDir <evidence>
```

Bring the character to a fully visible idle state and leave it untouched for
the full 10-minute window. Capture combined renderer-path CPU time, private
working set, and any renderer/GPU child process. This is the primary idle
baseline against which the native renderer's "at least 70% lower combined
renderer-path CPU time" gate is measured.

### 2. Minimized / hidden

```pwsh
pwsh ./elaina-rs/scripts/renderer/sample-windows.ps1 `
  -Artifact <release exe> -ProcessName elaina-tauri `
  -DurationSec 300 -IntervalSec 2 -Scenario minimized_hidden -OutDir <evidence>
```

Minimize or hide the character for the full 5-minute window. Confirm whether
the renderer/GPU processes throttle or remain continuously active. The native
target is no continuous frame presentation.

### 3. Fully static

```pwsh
pwsh ./elaina-rs/scripts/renderer/sample-windows.ps1 `
  -Artifact <release exe> -ProcessName elaina-tauri `
  -DurationSec 300 -IntervalSec 2 -Scenario fully_static -OutDir <evidence>
```

Place the character in a fully static configuration (no breathing/blink/motion
if the current build allows disabling them; otherwise note the inability to
reach a static state and document the residual frame work).

### 4. Active speech

Run a single short speech turn while sampling.

```pwsh
pwsh ./elaina-rs/scripts/renderer/sample-windows.ps1 `
  -Artifact <release exe> -ProcessName elaina-tauri `
  -DurationSec 120 -IntervalSec 1 -Scenario active_speech -OutDir <evidence>
```

Record user-send, first stable sentence, synthesis queue/start, first audio
result, first audible playback, final audio result, and playback finish using
the speech timing evidence format in the planning record.

### 5. Short, medium, and long speech

Repeat the active-speech capture three times with deliberately short (a few
words), medium (one paragraph), and long (multi-paragraph) replies. Use a
distinct `-Scenario` label each time (`speech_short`, `speech_medium`,
`speech_long`).

### 6. Speech stop / replacement during synthesis and playback

Issue a stop mid-synthesis and a replacement during playback. Record
cancellation-to-silence and cancellation-to-queue-stop timings.

### 7. Settings-window stress

Open, scroll, resize, and close the settings window repeatedly while sampling
the character process. Confirm whether settings activity stalls character
frames.

```pwsh
pwsh ./elaina-rs/scripts/renderer/sample-windows.ps1 `
  -Artifact <release exe> -ProcessName elaina-tauri `
  -DurationSec 180 -IntervalSec 1 -Scenario settings_stress -OutDir <evidence>
```

### 8. Skin reload loop

Force a character/outfit reload loop for at least 100 reloads and record
process and GPU memory growth. This is the "Memory" gate
("bounded across 100 outfit reloads").

```pwsh
pwsh ./elaina-rs/scripts/renderer/sample-windows.ps1 `
  -Artifact <release exe> -ProcessName elaina-tauri `
  -DurationSec 300 -IntervalSec 2 -Scenario skin_reload_loop -OutDir <evidence>
```

## Approved Visual And Motion References

In addition to the sampler captures, the maintainer captures approved visual
and motion references for the current PSD renderer in the idle visible state
and during the breathing/blink/gaze behaviors. These references are referenced
from the Result Record and used as the parity baseline for Slice 5.

## Absolute Budgets

The maintainer records absolute CPU, GPU, private-working-set, GPU-memory,
startup-time, binary-size, dependency, and input-latency budgets based on the
representative Windows hardware used above. These budgets are the release
acceptance thresholds against which every later slice's relative improvement is
measured. Relative improvement alone is not sufficient for release acceptance.

## Speech And Provider Occupancy Evidence

Separately from the sampler, the maintainer records:

- Current provider process/private memory (Style-Bert-VITS2 and its PyOpenJTalk
  worker).
- GPU residency where available.
- Cold/warm/hot synthesis latency.
- Full-reply latency.
- Speech cache size, growth, hit rate, and eviction behavior.
- Service lifecycle behavior (idle, unload, prewarm, restart).

These feed the Slice 7 provider-lifecycle budgets.
