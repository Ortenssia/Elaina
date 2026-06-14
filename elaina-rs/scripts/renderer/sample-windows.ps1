<#
.SYNOPSIS
  Windows baseline sampler for the native realtime renderer program.

.DESCRIPTION
  Records per-process CPU time, private working set, and child-process identity
  for the Elaina process tree at a configurable sample interval and duration.
  Output is a CSV plus a scenario metadata sidecar. No monitoring product is
  required.

  This is the Slice 0 observation harness referenced by
  Docs/programs/NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md. It is portable: the
  project root and output directory are resolved at runtime from the script
  location and parameters. No absolute path is hard-coded.

.PARAMETER Artifact
  Path to the exact executable under test (the release or debug build). This is
  an externally supplied path; the sampler does not embed one.

.PARAMETER ProcessName
  Process image name to sample (without extension), e.g. elaina-tauri. Defaults
  to elaina-tauri.

.PARAMETER DurationSec
  Total sample duration in seconds. Default 600.

.PARAMETER IntervalSec
  Sample interval in seconds. Default 2.

.PARAMETER Scenario
  Scenario label recorded in the metadata sidecar (e.g. idle_visible). Default
  baseline.

.PARAMETER OutDir
  Directory for evidence output. Defaults to a sibling <repo-root>/evidence
  directory if not provided.

.PARAMETER Note
  Optional free-text note recorded in the metadata sidecar.

.EXAMPLE
  pwsh ./sample-windows.ps1 -Artifact C:\build\elaina-tauri.exe `
    -ProcessName elaina-tauri -DurationSec 600 -IntervalSec 2 `
    -Scenario idle_visible -OutDir D:\evidence

.NOTES
  Platform support: Windows supported; Linux/macOS unsupported (a /proc-based
  sampler is added in a later slice).
#>

[CmdletBinding()]
param(
    [string]$Artifact = "",
    [string]$ProcessName = "elaina-tauri",
    [int]$DurationSec = 600,
    [int]$IntervalSec = 2,
    [string]$Scenario = "baseline",
    [string]$OutDir = "",
    [string]$Note = ""
)

$ErrorActionPreference = "Stop"

# Resolve project root from the script location (two levels up from
# scripts/renderer/). Never hard-code a drive letter or username.
$scriptRoot = $PSScriptRoot
if (-not $scriptRoot) { $scriptRoot = Split-Path -Parent $MyInvocation.MyCommand.Path }
$projectRoot = (Resolve-Path (Join-Path $scriptRoot ".." "..")).Path

if ($OutDir -eq "") {
    $OutDir = Join-Path $projectRoot "evidence"
}
if (-not (Test-Path $OutDir)) {
    New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
}

# Platform support check: this sampler is Windows-only. Other platforms must
# report unsupported and be served by a sibling /proc-based sampler.
$platform = "windows"
$platformSupported = $true
if ($PSVersionTable.Platform -and ($PSVersionTable.Platform -ne "Win32NT")) {
    $platformSupported = $false
    Write-Error "sample-windows.ps1 is unsupported on this platform. Use the Linux sampler."
    exit 2
}

$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
$safeScenario = ($Scenario -replace '[^A-Za-z0-9_.-]', '_')
$csvPath = Join-Path $OutDir ("renderer-baseline_${safeScenario}_${stamp}.csv")
$metaPath = Join-Path $OutDir ("renderer-baseline_${safeScenario}_${stamp}.meta.json")

# CSV header.
$csvHeader = "timestamp_iso,sample_index,process_name,pid,parent_pid," +
             "cpu_time_ms,private_ws_kb,handle_count,thread_count,note"
$csvHeader | Out-File -FilePath $csvPath -Encoding utf8

$samples = 0
$totalSamples = [int]([math]::Floor($DurationSec / [math]::Max(1, $IntervalSec)))
$startUtc = (Get-Date).ToUniversalTime().ToString("o")

Write-Host ("Sampling '{0}' every {1}s for {2}s ({3} samples). Output: {4}" -f `
    $ProcessName, $IntervalSec, $DurationSec, $totalSamples, $csvPath)

for ($i = 0; $i -lt $totalSamples; $i++) {
    $iso = (Get-Date).ToUniversalTime().ToString("o")
    # Match by image name; capture the full process tree of the image.
    $procs = Get-CimInstance Win32_Process -Filter ("Name = '" + $ProcessName + ".exe'") `
        -ErrorAction SilentlyContinue
    if ($procs) {
        foreach ($p in $procs) {
            $cpuMs = ""
            $privWsKb = ""
            $handles = ""
            $threads = ""
            try {
                $procObj = Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue
                if ($procObj) {
                    # TotalProcessorTime is a TimeSpan since process start.
                    $cpuMs = [int64]$procObj.TotalProcessorTime.TotalMilliseconds
                    # Private working set (WS-Private) is not on Get-Process directly;
                    # read it from the CIM/Native side via a perf counter fallback.
                    try {
                        $ws = (Get-Counter -CounterNameSet "\Process($ProcessName*)\" `
                            -ErrorAction SilentlyContinue).CounterSamples |
                            Where-Object { $_.CookedValue -ne $null }
                        # Use the WS Private Bytes counter when available.
                        $priv = ($ws | Where-Object { $_.Path -like "*\Private Bytes*" } |
                            Select-Object -First 1).CookedValue
                        if ($priv) { $privWsKb = [int64]([math]::Round($priv / 1KB)) }
                    } catch { }
                    $handles = $procObj.HandleCount
                    $threads = $procObj.Threads.Count
                }
            } catch { }

            $row = [string]::Join(",", @(
                $iso,
                $i,
                $p.Name,
                $p.ProcessId,
                $p.ParentProcessId,
                $cpuMs,
                $privWsKb,
                $handles,
                $threads,
                ""
            ))
            Add-Content -Path $csvPath -Value $row -Encoding utf8
        }
    } else {
        # No matching process; record an empty sample so gaps are visible.
        $row = [string]::Join(",", @($iso, $i, "", "", "", "", "", "", "", "no_match"))
        Add-Content -Path $csvPath -Value $row -Encoding utf8
    }
    Start-Sleep -Seconds $IntervalSec
}

$endUtc = (Get-Date).ToUniversalTime().ToString("o")

# Scenario metadata sidecar. Records everything required by the Slice 0
# Performance Evidence Format so a later reviewer can reproduce the run.
$meta = [ordered]@{
    schema = "elaina.renderer-baseline.v1"
    scenario = $Scenario
    platform = $platform
    platform_supported = $platformSupported
    artifact = $Artifact
    process_name = $ProcessName
    duration_sec = $DurationSec
    interval_sec = $IntervalSec
    sample_count = $samples
    expected_samples = $totalSamples
    started_utc = $startUtc
    ended_utc = $endUtc
    host = $env:COMPUTERNAME
    note = $Note
    csv = (Split-Path -Leaf $csvPath)
    # The following fields are filled by the maintainer during the real run:
    build_commit = ""
    os_session = ""
    cpu = ""
    gpu = ""
    display_refresh_hz = ""
    renderer_backend = "legacy_web"
    character_outfit_bundle = ""
    speech_mode_provider_model = ""
    provider_hot_warm_cold = ""
}
$meta | ConvertTo-Json -Depth 4 | Out-File -FilePath $metaPath -Encoding utf8

Write-Host ("Done. CSV: {0}" -f $csvPath)
Write-Host ("Metadata: {0}" -f $metaPath)
Write-Host ("Fill in build_commit, os_session, cpu, gpu, display_refresh_hz, " +
            "character_outfit_bundle, speech_mode_provider_model, and " +
            "provider_hot_warm_cold before referencing this evidence.")
