@echo off
chcp 65001 > NUL
echo =======================================================
echo   Elaina - Starting Voice Server and Client...
echo =======================================================

rem 1. Start Style-Bert-VITS2 Voice Server minimized
echo [Start] Starting Style-Bert-VITS2 Voice Server in background...
start /min "Style-Bert-VITS2 Voice Server" cmd /c "cd /d F:\Elaina\Voice\Engines\Style-Bert-VITS2 && Server.bat"

rem 2. Wait 3 seconds for Voice Server initialization
timeout /t 3 /nobreak > NUL

rem 3. Start packaged Tauri client
echo [Start] Launching Elaina Tauri Client...
start "" "F:\Elaina\elaina-rs\target\release\elaina-tauri.exe"
