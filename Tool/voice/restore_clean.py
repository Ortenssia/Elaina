import os
import shutil
from pathlib import Path
import json
import subprocess

PROJ = Path(__file__).resolve().parents[2]
# NOTE: Training filelists are now in Voice\Data\DataSets\<name>\filelist.txt
# This script only manages the Style-Bert-VITS2 engine workspace.
DATA_DIR = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2" / "Data" / "Elaina"
CONFIG_JSON = DATA_DIR / "config.json"
ESD_LIST = DATA_DIR / "esd.list"
MODELS_DIR = DATA_DIR / "models"
BACKUP_DIR = DATA_DIR / "models_backup"
RAW_DIR = DATA_DIR / "raw"
WAVS_DIR = DATA_DIR / "wavs"
PYTHON_EXE = os.environ.get("ELAINA_PYTHON_EXE", str(PROJ / ".conda" / "envs" / "GPTSoVITS" / "python.exe"))
if not os.path.exists(PYTHON_EXE):
    import sys
    PYTHON_EXE = sys.executable

print("=== STARTING STYLE-BERT-VITS2 WORKSPACE CLEANUP ===")

# 1. Revert config.json epochs and train parameters
if CONFIG_JSON.exists():
    print("Reverting config.json...")
    cfg = json.loads(CONFIG_JSON.read_text(encoding="utf-8"))
    
    cfg["train"]["epochs"] = 100
    cfg["train"]["batch_size"] = 2
    cfg["train"]["bf16_run"] = False
    cfg["train"]["fp16_run"] = False
    
    CONFIG_JSON.write_text(json.dumps(cfg, indent=2, ensure_ascii=False), encoding="utf-8")
    print("Successfully reverted config.json.")
else:
    print("Warning: config.json not found!")

# 3. Clean and restore active models directory from backup
if BACKUP_DIR.exists():
    print("Restoring active models directory from models_backup...")
    if MODELS_DIR.exists():
        shutil.rmtree(MODELS_DIR)
    shutil.copytree(BACKUP_DIR, MODELS_DIR)
    print("Successfully restored models directory.")
else:
    print("Warning: models_backup directory not found! Cannot restore original checkpoints.")

# 4. Clean raw and wavs directories to remove anime files
print("Clearing out raw and wavs directories...")
for folder in [RAW_DIR, WAVS_DIR]:
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True, exist_ok=True)
print("Successfully cleared raw and wavs directories.")

# 5. Delete extra list files
extra_files = [
    DATA_DIR / "esd.list.cleaned",
    DATA_DIR / "train.list",
    DATA_DIR / "val.list",
]
for f in extra_files:
    if f.exists():
        f.unlink()
        print(f"Deleted extra file: {f.name}")

# 6. Run prepare_style_bert_vits2.py to copy the correct 808 wav files and build esd.list
print("Syncing 808 drama CD wav files and creating clean esd.list...")
prepare_script = PROJ / "Tool" / "voice" / "prepare_style_bert_vits2.py"
style_bert_root = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2"
if prepare_script.exists():
    result = subprocess.run([PYTHON_EXE, str(prepare_script)], cwd=str(style_bert_root), capture_output=True, text=True)
    print(result.stdout)
    if result.returncode != 0:
        print("Error running prepare_style_bert_vits2.py:")
        print(result.stderr)
else:
    print("Error: prepare_style_bert_vits2.py not found!")

# 7. Run Style-Bert-VITS2 preprocessing steps to make the workspace 100% ready for clean training
print("Running Style-Bert-VITS2 preprocessing (preprocess_all.py)...")
preprocess_script = style_bert_root / "preprocess_all.py"
if preprocess_script.exists():
    result = subprocess.run([PYTHON_EXE, str(preprocess_script), "--model_name", "Elaina"], cwd=str(style_bert_root), capture_output=True, text=True)
    print(result.stdout)
    if result.returncode != 0:
        print("Error running preprocess_all.py:")
        print(result.stderr)
else:
    print("Error: preprocess_all.py not found!")

print("\n=== STYLE-BERT-VITS2 WORKSPACE CLEANUP COMPLETE ===")
