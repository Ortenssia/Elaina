"""Deploy the built Debug voice launcher and both project Startup entry points."""
import argparse
import hashlib
import json
import shutil
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--project-root", type=Path, required=True)
    args = parser.parse_args()
    root = args.project_root.resolve()
    built = root / "elaina-rs/target/debug/tts_service_launcher.exe"
    if not built.is_file():
        raise FileNotFoundError("Build the Windows Debug tts_service_launcher first")
    startup = root / "Startup"
    startup.mkdir(exist_ok=True)
    target = startup / built.name
    shutil.copy2(built, target)
    launcher = r'''@echo off
setlocal
chcp 65001 > NUL
for %%I in ("%~dp0..\..") do set "PROJECT_ROOT=%%~fI"
cd /d "%PROJECT_ROOT%"
set "LAUNCHER=%PROJECT_ROOT%\Startup\tts_service_launcher.exe"
if not exist "%LAUNCHER%" (
    echo [ERROR] Verified voice launcher is missing. Build and deploy the Debug voice launcher.
    exit /b 1
)
echo API: http://127.0.0.1:5000/
echo Official synthesis WebUI: http://127.0.0.1:5000/ui/
echo If Elaina already started the service, use the existing WebUI URL.
"%LAUNCHER%" Style-Bert-VITS2-JPEXTRA %*
exit /b %errorlevel%
'''
    directory = startup / "WebUI"
    directory.mkdir(exist_ok=True)
    for name in ("10_Style_Bert_VITS2_WebUI.bat", "11_Style_Bert_VITS2_API_Server.bat"):
        (directory / name).write_bytes(launcher.replace("\n", "\r\n").encode("utf-8"))
    print(json.dumps({"launcher": str(target), "sha256": hashlib.sha256(target.read_bytes()).hexdigest()}))


if __name__ == "__main__":
    main()
