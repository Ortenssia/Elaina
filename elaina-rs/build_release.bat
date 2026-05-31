@echo off
chcp 65001 > NUL
echo =======================================================
echo   Elaina - Building Release (Tauri)...
echo =======================================================

rem 切换到 elaina-rs 目录
cd /d "%~dp0"

rem 构建 release
echo [Build] Running cargo tauri build...
cargo tauri build
if %errorlevel% neq 0 (
    echo.
    echo [Error] Build failed! Please check the errors above.
    pause
    exit /B 1
)

echo.
echo [Sync] Copying release build to Startup directory...
copy /Y "target\release\elaina-tauri.exe" "..\Startup\elaina-tauri.exe"
copy /Y "target\release\elaina_tauri_lib.dll" "..\Startup\elaina_tauri_lib.dll" 2>NUL

echo.
echo =======================================================
echo   Build complete! All copies are now up to date.
echo =======================================================
pause
