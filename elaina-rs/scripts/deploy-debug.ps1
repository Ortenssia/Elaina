<#
.SYNOPSIS
  Build the Elaina debug client and deploy it to the repository Startup folder.

.DESCRIPTION
  One command for the routine debug pipeline (ENGINEERING_GUIDE.md):
    1. Frontend: rebuild Web/dist (all npm gates) when any input is newer.
    2. Rust:     cargo build -p elaina-tauri (debug).
    3. Verify:   the binary exists and the embedded Web/dist is current.
    4. Deploy:   stop a running Startup copy (it locks the file), keep the old
                 binary as *.previous, copy via a temporary file, verify SHA-256.
    5. Restart:  relaunch a stopped copy with its original arguments.

  Windows syncs to Startup/elaina-tauri-debug.exe by default. The Linux
  launcher runs target/debug directly, so other platforms skip the sync
  unless -Sync is given. Never touches the OS login Startup folder.

  Compatible with PowerShell 7 and Windows PowerShell 5.1 (ASCII only).

.PARAMETER SkipWeb     Do not pre-build Web/dist (the Tauri build script still refreshes a stale bundle).
.PARAMETER NoRestart   Do not relaunch a copy that was stopped for the deploy.
.PARAMETER Sync        Sync to Startup on non-Windows platforms too.
.PARAMETER NoSync      Build and verify only.

.EXAMPLE
  pwsh -File elaina-rs/scripts/deploy-debug.ps1
  elaina-rs\build_debug.bat
#>
[CmdletBinding()]
param(
    [switch]$SkipWeb,
    [switch]$NoRestart,
    [switch]$Sync,
    [switch]$NoSync
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

# Tool overrides exist for unusual setups and background fixtures.
$cargo = if ($env:ELAINA_CARGO) { $env:ELAINA_CARGO } else { 'cargo' }
$npm = if ($env:ELAINA_NPM) { $env:ELAINA_NPM } else { 'npm' }
$onWindows = ($PSVersionTable.PSEdition -eq 'Desktop') -or ((Test-Path variable:IsWindows) -and $IsWindows)
$suffix = if ($onWindows) { '.exe' } else { '' }

$workspace = Split-Path -Parent $PSScriptRoot          # elaina-rs
$projectRoot = Split-Path -Parent $workspace           # repository root
$web = Join-Path $workspace 'Web'
$built = Join-Path (Join-Path (Join-Path $workspace 'target') 'debug') ("elaina-tauri" + $suffix)
$startupDir = Join-Path $projectRoot 'Startup'
$backupDir = Join-Path $startupDir '.backup'
$deployed = Join-Path $startupDir ("elaina-tauri-debug" + $suffix)
$previous = Join-Path $backupDir ("elaina-tauri-debug.previous" + $suffix)
$doSync = -not $NoSync -and ($onWindows -or $Sync)
$started = Get-Date

function Step([string]$text) { Write-Host ""; Write-Host "==> $text" -ForegroundColor Cyan }
function Info([string]$text) { Write-Host "    $text" }
function Fail([string]$text) { Write-Host ""; Write-Host "[Error] $text" -ForegroundColor Red; exit 1 }

function Invoke-Tool([string]$tool, [string[]]$arguments, [string]$what) {
    & $tool @arguments
    if ($LASTEXITCODE -ne 0) { Fail "$what failed (exit $LASTEXITCODE). See the output above." }
}

# Same inputs as crates/tauri/build.rs.
$webInputs = @('src', 'public', 'index.html', 'package.json', 'package-lock.json',
    'vite.config.ts', 'tsconfig.json', 'tsconfig.node.json')

function Get-WebInputTime {
    $newest = [datetime]::MinValue
    foreach ($name in $webInputs) {
        $path = Join-Path $web $name
        if (-not (Test-Path -LiteralPath $path)) { continue }
        $items = @(Get-Item -LiteralPath $path)
        if ($items[0].PSIsContainer) { $items += @(Get-ChildItem -LiteralPath $path -Recurse -Force) }
        foreach ($item in $items) { if ($item.LastWriteTime -gt $newest) { $newest = $item.LastWriteTime } }
    }
    return $newest
}

function Get-BundleTime {
    $index = Join-Path (Join-Path $web 'dist') 'index.html'
    if (Test-Path -LiteralPath $index) { return (Get-Item -LiteralPath $index).LastWriteTime }
    return [datetime]::MinValue
}

function Get-CommandArguments([System.Diagnostics.Process]$process) {
    # Returns the argument text after the executable, or $null if unknown.
    $line = $null
    try {
        if ($onWindows) {
            $line = (Get-CimInstance Win32_Process -Filter "ProcessId=$($process.Id)").CommandLine
        } else {
            $raw = [System.IO.File]::ReadAllText("/proc/$($process.Id)/cmdline")
            $parts = @($raw.TrimEnd([char]0).Split([char]0))
            if ($parts.Count -le 1) { return '' }
            return (($parts[1..($parts.Count - 1)] | ForEach-Object {
                if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }) -join ' ')
        }
    } catch { return $null }
    if (-not $line) { return $null }
    $line = $line.Trim()
    if ($line.StartsWith('"')) {
        $end = $line.IndexOf('"', 1)
        if ($end -lt 0) { return '' }
        return $line.Substring($end + 1).Trim()
    }
    $space = $line.IndexOf(' ')
    if ($space -lt 0) { return '' }
    return $line.Substring($space + 1).Trim()
}

function Get-DeployedProcesses {
    $name = [System.IO.Path]::GetFileNameWithoutExtension($deployed)
    $target = [System.IO.Path]::GetFullPath($deployed)
    return @(Get-Process -Name $name -ErrorAction SilentlyContinue | Where-Object {
        try { $_.Path -and ([System.IO.Path]::GetFullPath($_.Path) -eq $target) } catch { $false }
    })
}

Write-Host "Elaina debug build and deploy" -ForegroundColor Magenta
Info "Project root: $projectRoot"

# ---------------------------------------------------------------- 1. frontend
Step "1/5 Frontend bundle"
if (-not (Get-Command $npm -ErrorAction SilentlyContinue)) { Fail "npm was not found on PATH." }
if (-not (Get-Command $cargo -ErrorAction SilentlyContinue)) { Fail "cargo was not found on PATH." }
if (-not (Test-Path -LiteralPath (Join-Path $web 'node_modules'))) {
    Info "Web/node_modules is missing; installing locked dependencies (npm ci)..."
    Invoke-Tool $npm @('--prefix', $web, 'ci') 'npm ci'
}
if ($SkipWeb) {
    Info "Skipped by -SkipWeb (the Tauri build script still refreshes a stale bundle)."
} elseif ((Get-BundleTime) -ge (Get-WebInputTime)) {
    Info "Web/dist is current."
} else {
    Info "Web sources changed; running npm run build (includes all frontend gates)..."
    Invoke-Tool $npm @('--prefix', $web, 'run', 'build') 'Frontend build'
}

# ---------------------------------------------------------------- 2. rust
Step "2/5 cargo build -p elaina-tauri (debug)"
Push-Location $workspace
try { Invoke-Tool $cargo @('build', '-p', 'elaina-tauri') 'cargo build' } finally { Pop-Location }

# ---------------------------------------------------------------- 3. verify
Step "3/5 Verify build output"
if (-not (Test-Path -LiteralPath $built)) { Fail "Build output not found: $built" }
if ((Get-BundleTime) -lt (Get-WebInputTime)) {
    Fail "Web/dist is older than the frontend sources, so the binary embeds a stale UI. Unset ELAINA_SKIP_WEB_BUILD or run npm --prefix Web run build."
}
$builtHash = (Get-FileHash -LiteralPath $built -Algorithm SHA256).Hash
Info ("Binary: {0} ({1:N1} MB, {2})" -f $built, ((Get-Item -LiteralPath $built).Length / 1MB), (Get-Item -LiteralPath $built).LastWriteTime)
Info "SHA-256: $builtHash"

if (-not $doSync) {
    Step "4/5 Startup sync skipped"
    if ($NoSync) { Info "Skipped by -NoSync." } else { Info "Not Windows: the Linux launcher runs target/debug directly (use -Sync to copy anyway)." }
    Step "5/5 Done"
    Info ("Finished in {0:N0} s." -f ((Get-Date) - $started).TotalSeconds)
    exit 0
}

# ---------------------------------------------------------------- 4. deploy
Step "4/5 Deploy to Startup"
if (-not (Test-Path -LiteralPath $startupDir)) { New-Item -ItemType Directory -Path $startupDir | Out-Null }
$restart = @()
if ((Test-Path -LiteralPath $deployed) -and ((Get-FileHash -LiteralPath $deployed -Algorithm SHA256).Hash -eq $builtHash)) {
    Info "Startup copy is already this build; nothing to replace."
} else {
    foreach ($process in (Get-DeployedProcesses)) {
        $arguments = Get-CommandArguments $process
        Info "Stopping running Startup copy (PID $($process.Id)) so it can be replaced..."
        # The Startup launcher starts the client from the Startup folder.
        $restart += , @{ Arguments = $arguments; Directory = $startupDir }
        Stop-Process -Id $process.Id -Force
        try { $process.WaitForExit(15000) | Out-Null } catch { }
    }
    $temporary = "$deployed.new"
    Copy-Item -LiteralPath $built -Destination $temporary -Force
    if ((Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash -ne $builtHash) {
        Remove-Item -LiteralPath $temporary -Force -ErrorAction SilentlyContinue
        Fail "Copy verification failed; the Startup copy was not changed."
    }
    if (Test-Path -LiteralPath $deployed) {
        if (-not (Test-Path -LiteralPath $backupDir)) { New-Item -ItemType Directory -Path $backupDir | Out-Null }
        Copy-Item -LiteralPath $deployed -Destination $previous -Force
        Info "Previous build kept as .backup\$(Split-Path -Leaf $previous)"
    }
    $replaced = $false
    for ($attempt = 1; $attempt -le 10 -and -not $replaced; $attempt++) {
        try { Move-Item -LiteralPath $temporary -Destination $deployed -Force; $replaced = $true }
        catch { Start-Sleep -Milliseconds 500 }
    }
    if (-not $replaced) {
        Remove-Item -LiteralPath $temporary -Force -ErrorAction SilentlyContinue
        Fail "Could not replace $deployed (still in use?). Close Elaina and run again."
    }
    if ((Get-FileHash -LiteralPath $deployed -Algorithm SHA256).Hash -ne $builtHash) { Fail "Deployed file hash does not match the build." }
    Info "Deployed $(Split-Path -Leaf $deployed) (SHA-256 verified)."
}

# ---------------------------------------------------------------- 5. restart
Step "5/5 Restart"
if ($restart.Count -eq 0) {
    Info "No running copy was stopped."
} elseif ($NoRestart) {
    Info "Not restarting (-NoRestart). Launch from Startup when ready."
} else {
    foreach ($entry in $restart) {
        $arguments = $entry.Arguments
        if ($null -eq $arguments) { $arguments = '--dev-mode'; Info "Original arguments unavailable; using the launcher default (--dev-mode)." }
        if ($arguments) {
            Start-Process -FilePath $deployed -ArgumentList $arguments -WorkingDirectory $entry.Directory | Out-Null
        } else {
            Start-Process -FilePath $deployed -WorkingDirectory $entry.Directory | Out-Null
        }
        Info "Relaunched $(Split-Path -Leaf $deployed) $arguments"
    }
}
Write-Host ""
Write-Host ("Done in {0:N0} s. Startup now runs the verified debug build." -f ((Get-Date) - $started).TotalSeconds) -ForegroundColor Green
exit 0
