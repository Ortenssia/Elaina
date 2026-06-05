import os
import shutil
from pathlib import Path
import subprocess

PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2" / "Data" / "Elaina"
MODELS_DIR = DATA_DIR / "models"
BACKUP_DIR = DATA_DIR / "models_backup"
PYTHON_EXE = os.environ.get("ELAINA_PYTHON_EXE", str(PROJ / ".conda" / "envs" / "GPTSoVITS" / "python.exe"))
if not os.path.exists(PYTHON_EXE):
    import sys
    PYTHON_EXE = sys.executable

print("=== RESTORING MODELS FOR PREPROCESSING ===")

# 1. Restore models folder from backup
if BACKUP_DIR.exists():
    if MODELS_DIR.exists():
        shutil.rmtree(MODELS_DIR)
    shutil.copytree(BACKUP_DIR, MODELS_DIR)
    print("Successfully restored models directory.")
else:
    print("Error: models_backup directory not found! Checkpoints might be missing!")
    exit(1)

# 2. Run preprocess_all.py with correct --use_jp_extra flag
print("Running Style-Bert-VITS2 preprocessing (preprocess_all.py --use_jp_extra)...")
preprocess_script = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2" / "preprocess_all.py"
style_bert_root = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2"
if preprocess_script.exists():
    result = subprocess.run(
        [PYTHON_EXE, str(preprocess_script), "--model_name", "Elaina", "--use_jp_extra"],
        cwd=str(style_bert_root),
        capture_output=False # output directly to terminal/logs
    )
    if result.returncode != 0:
        print(f"Error: preprocess_all.py exited with code {result.returncode}")
        exit(1)
else:
    print("Error: preprocess_all.py not found!")
    exit(1)

# 3. Copy the epoch 100 checkpoints back to the active models directory so it's ready to resume
print("Re-copying epoch 100 checkpoints from models_backup to active models folder...")
checkpoints = ["G_41060.pth", "D_41060.pth", "WD_41060.pth"]
for ckpt in checkpoints:
    src_file = BACKUP_DIR / ckpt
    dst_file = MODELS_DIR / ckpt
    if src_file.exists():
        shutil.copy2(src_file, dst_file)
        print(f"Restored checkpoint: {ckpt}")
    else:
        print(f"Warning: {ckpt} not found in models_backup!")

print("\n=== RESTORATION AND PREPROCESSING FINISHED SUCCESSFULLY ===")
