param(
    [ValidateSet("workshop")]
    [string]$Target = "workshop"
)

$ErrorActionPreference = "Stop"

$targets = @()
if ($Target -eq "workshop") {
    $targets += @{ Name = "魔女の工坊.exe"; Spec = "Tool\build\pyinstaller\魔女の工坊.spec" }
}

foreach ($item in $targets) {
    Write-Host "Compiling $($item.Name)..."
    & ".\.conda\envs\Elaina\Scripts\pyinstaller.exe" --clean -y --distpath="Startup" --workpath="Tool\build\work" $item.Spec
}

Write-Host "Cleaning up temporary build folders..."
if (Test-Path "dist") { Remove-Item -Path "dist" -Recurse -Force -ErrorAction SilentlyContinue }
if (Test-Path "Tool\build\work") { Remove-Item -Path "Tool\build\work" -Recurse -Force -ErrorAction SilentlyContinue }

Write-Host "Build complete! Selected executables have been placed directly in the Startup folder."
