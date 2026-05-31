Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$root = Resolve-Path "$PSScriptRoot\..\.."
$env:PYTHONPATH = "$root\elaina-py\Core"
python -m Main.runtime_main
