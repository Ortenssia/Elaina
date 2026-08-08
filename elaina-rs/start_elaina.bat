@echo off
setlocal EnableExtensions
chcp 65001 > NUL
echo =======================================================
echo   Elaina - Starting Voice Server and Client...
echo =======================================================

set "SCRIPT_DIR=%~dp0"
set "SOCIAL_CONNECTOR_ENV=%SCRIPT_DIR%social-connector\.env"
set "ELAINA_EXE=%SCRIPT_DIR%..\Startup\elaina-tauri-debug.exe"
set "ELAINA_ROOT=%SCRIPT_DIR%"

rem 1. TTS services are started on demand by the Rust supervisor
rem    based on the configured provider — no need to pre-launch
rem    either engine here.

rem 2. Load mobile relay config from the social connector .env.
rem    Values are not printed; the Tauri process inherits them.
if "%ELAINA_MOBILE_HTTP_PORT%"=="" set "ELAINA_MOBILE_HTTP_PORT=11451"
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

rem 3. Validate the same resolved paths without opening the desktop client.
if /i "%~1"=="--check" (
    echo [Check] Project root: "%ELAINA_ROOT%"
    echo [Check] Debug executable: "%ELAINA_EXE%"
    if not exist "%ELAINA_EXE%" (
        echo [Error] Debug executable not found. Build debug and sync it to Startup first.
        exit /B 1
    )
    if exist "%SOCIAL_CONNECTOR_ENV%" (
        echo [Check] Social connector environment file found.
    ) else (
        echo [Check] Social connector environment file is absent ^(optional^).
    )
    echo [Check] Launcher paths are valid.
    exit /B 0
)

rem 4. Start the synchronized debug client with a deterministic project root and cwd.
echo [Start] Launching Elaina Tauri Client...
if not exist "%ELAINA_EXE%" (
    echo [Error] Debug executable not found: "%ELAINA_EXE%"
    echo         Run cargo build -p elaina-tauri, then sync target\debug\elaina-tauri.exe to Startup.
    exit /B 1
)
start "" /D "%SCRIPT_DIR%" "%ELAINA_EXE%"
if errorlevel 1 (
    echo [Error] Failed to start Elaina Tauri Client.
    exit /B 1
)
exit /B 0
