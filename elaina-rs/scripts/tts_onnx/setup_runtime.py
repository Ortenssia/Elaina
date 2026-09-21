"""Prepare an isolated ONNX environment; does not enable it in the application."""
import argparse
import json
import os
import shutil
import subprocess
from pathlib import Path


def python_in(root):
    return root / ("Scripts/python.exe" if os.name == "nt" else "bin/python")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--base-python", type=Path)
    parser.add_argument("--skip-install", action="store_true")
    args = parser.parse_args()
    engine = args.engine_root.resolve()
    base = args.base_python or python_in(engine / "venv")
    target = python_in(engine / "venv-onnx")
    if not target.exists():
        subprocess.run([str(base), "-m", "venv", str(engine / "venv-onnx")], check=True)
    if not args.skip_install:
        subprocess.run([str(target), "-m", "pip", "install", "--disable-pip-version-check",
                        "-r", str(Path(__file__).with_name("requirements.txt"))], check=True)
    dictionary = engine / "onnx-runtime/dictionary"
    if not dictionary.exists():
        query = "import importlib.util; print(importlib.util.find_spec('pyopenjtalk').origin)"
        source = Path(subprocess.check_output([str(base), "-B", "-c", query], text=True).strip())
        shutil.copytree(source.parent / "open_jtalk_dic_utf_8-1.11", dictionary)
    subprocess.run([str(target), "-B", "-c",
                    "import importlib.util; assert importlib.util.find_spec('torch') is None, 'Isolated runtime contains torch'"], check=True)
    print(json.dumps({"python": str(target), "dictionary": str(dictionary), "enabled": False}))


if __name__ == "__main__":
    main()
