# Start CosyVoice3 TTS server
# Requires: conda env CosyVoice3

$env:PYTHONUNBUFFERED = 1
$env:PYTHONPATH = "F:\Elaina\Voice\Engines\CosyVoice;F:\Elaina\Voice\Engines\CosyVoice\third_party\Matcha-TTS;$env:PYTHONPATH"
Push-Location "F:\Elaina\Voice\Engines\CosyVoice"
try {
    & "F:\Elaina\.conda\envs\CosyVoice3\python.exe" "F:\Elaina\Voice\Engines\CosyVoice\cosyvoice_server.py"
}
finally {
    Pop-Location
}
