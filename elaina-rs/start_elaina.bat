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

rem 3. Load mobile relay config from the social connector .env.
rem    Values are not printed; the Tauri process inherits them.
set "SOCIAL_CONNECTOR_ENV=F:\Elaina\elaina-rs\social-connector\.env"
set "ELAINA_MOBILE_HTTP_PORT=11451"
if exist "%SOCIAL_CONNECTOR_ENV%" (
    for /f "usebackq tokens=1,* delims==" %%A in ("%SOCIAL_CONNECTOR_ENV%") do (
        if "%%A"=="ELAINA_RUNTIME_URL" set "ELAINA_RUNTIME_URL=%%B"
        if "%%A"=="ELAINA_MOBILE_AUTH_TOKEN" set "ELAINA_MOBILE_AUTH_TOKEN=%%B"
    )
)
if not "%ELAINA_RUNTIME_URL%"=="" (
    for /f "tokens=3 delims=:" %%P in ("%ELAINA_RUNTIME_URL%") do (
        for /f "tokens=1 delims=/" %%Q in ("%%P") do set "ELAINA_MOBILE_HTTP_PORT=%%Q"
    )
)
if "%ELAINA_MOBILE_AUTH_TOKEN%"=="" (
    echo [Warn] ELAINA_MOBILE_AUTH_TOKEN is empty; mobile relay will not start.
) else (
    echo [Start] Mobile relay configured on 127.0.0.1:%ELAINA_MOBILE_HTTP_PORT%
)

rem 4. Start packaged Tauri client
echo [Start] Launching Elaina Tauri Client...
start "" "F:\Elaina\elaina-rs\target\release\elaina-tauri.exe"
