import subprocess
import os
import shutil
import argparse

env_py = r".\.conda\envs\Elaina\python.exe"

SPEC_DIR = "Tool/build/pyinstaller"
WORK_DIR = "Tool/build/work"

TARGETS = {
    "elaina": ("Elaina.exe", f"{SPEC_DIR}/Elaina.spec"),
    "workshop": ("魔女の工坊.exe", f"{SPEC_DIR}/魔女の工坊.spec"),
}

def _compile(name: str, spec: str) -> bool:
    print(f"Compiling {name}...")
    try:
        subprocess.run([env_py, "-m", "PyInstaller", "--clean", "-y", "--distpath=Startup", f"--workpath={WORK_DIR}", spec], check=True)
    except subprocess.CalledProcessError as e:
        print(f"Error compiling {name}: {e}")
        return False
    return True

def run(target: str = "elaina"):
    selected = TARGETS.items() if target == "all" else [(target, TARGETS[target])]
    for _key, (name, spec) in selected:
        if not _compile(name, spec):
            return

    print("Cleaning up temporary build folders...")
    for folder in ["dist", WORK_DIR]:
        if os.path.exists(folder):
            shutil.rmtree(folder, ignore_errors=True)

    print("Build complete!")

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Build selected Elaina executable.")
    parser.add_argument(
        "target",
        nargs="?",
        default="elaina",
        choices=["elaina", "workshop", "all"],
        help="Build target: elaina (default), workshop, or all.",
    )
    args = parser.parse_args()
    run(args.target)
