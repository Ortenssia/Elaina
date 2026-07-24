# Start GPT-SoVITS API server.
# Default model config: v2ProPlus.

$ErrorActionPreference = "Stop"
$env:PYTHONUNBUFFERED = 1

$python = $env:GPT_SOVITS_PYTHON
if (-not $python) {
    $python = "F:\Elaina\.conda\envs\GPTSoVITS\python.exe"
}

$engine = "F:\Elaina\Voice\Engines\GPT-SoVITS"
$api = Join-Path $engine "api_v2.py"
$config = $env:GPT_SOVITS_TTS_CONFIG
if (-not $config) {
    $config = Join-Path $engine "GPT_SoVITS\configs\tts_infer.yaml"
}

Push-Location $engine
try {
    & $python $api -p 9880 -c $config
}
finally {
    Pop-Location
}
