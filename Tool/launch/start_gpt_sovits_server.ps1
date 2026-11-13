# Start GPT-SoVITS API server.
# Default model config: V5Dev.

$ErrorActionPreference = "Stop"
$env:PYTHONUNBUFFERED = 1

$root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$python = $env:GPT_SOVITS_PYTHON
if (-not $python) {
    $python = Join-Path $root ".conda\envs\GPTSoVITS\python.exe"
}

$engine = Join-Path $root "Voice\Engines\GPT-SoVITS"
$api = Join-Path $engine "api_v2.py"
$config = $env:GPT_SOVITS_TTS_CONFIG
if (-not $config) {
    $config = Join-Path $engine "GPT_SoVITS\configs\tts_infer_v5dev.yaml"
}

Push-Location $engine
try {
    & $python $api -p 9880 -c $config
}
finally {
    Pop-Location
}
