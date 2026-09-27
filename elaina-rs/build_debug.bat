@echo off
setlocal EnableExtensions
chcp 65001 > NUL
rem Build the debug client (frontend + Rust) and deploy it to ..\Startup.
rem Arguments are passed through, e.g. -NoRestart, -SkipWeb, -NoSync.
rem Set ELAINA_NO_PAUSE=1 to skip the final pause (automation).
cd /d "%~dp0"
where pwsh >NUL 2>NUL
if %errorlevel%==0 (set "ELAINA_PS=pwsh") else (set "ELAINA_PS=powershell")
%ELAINA_PS% -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\deploy-debug.ps1" %*
set "ELAINA_DEPLOY_EXIT=%errorlevel%"
if not "%ELAINA_NO_PAUSE%"=="1" pause
exit /B %ELAINA_DEPLOY_EXIT%
