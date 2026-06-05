from pathlib import Path
import shutil

import os

PROJ = Path(__file__).resolve().parents[2]
# NOTE: Training filelists are now in Voice\Data\DataSets\<name>\filelist.txt
# This script only manages the Style-Bert-VITS2 engine workspace.
CONFIG_JSON = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2" / "Data" / "Elaina" / "config.json"
ESD_LIST = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2" / "Data" / "Elaina" / "esd.list"

print("=== REVERTING STYLE-BERT-VITS2 WORKSPACE ===")

# 1. Reset config.json epochs limit back to 100 and remove style2id mappings
if CONFIG_JSON.exists():
    print("Reverting config.json epochs and styles mapping...")
    import json
    cfg = json.loads(CONFIG_JSON.read_text(encoding="utf-8"))
    
    # Revert epochs to 100
    cfg["train"]["epochs"] = 100
    cfg["train"]["batch_size"] = 2
    cfg["train"]["bf16_run"] = False
    cfg["train"]["fp16_run"] = False
    
    # Remove styles mapping if it wasn't there originally (only spk2id was present)
    if "num_styles" in cfg["data"]:
        del cfg["data"]["num_styles"]
    if "style2id" in cfg["data"]:
        del cfg["data"]["style2id"]
        
    CONFIG_JSON.write_text(json.dumps(cfg, indent=2, ensure_ascii=False), encoding="utf-8")
    print("Successfully reverted config.json.")

# 3. Synchronize dataset back using the restored prepare_style_bert_vits2.py
print("Running prepare_style_bert_vits2.py to restore raw/ and esd.list...")
# Import or run it via subprocess to ensure standard path translation fallback
import subprocess
python_exe = os.environ.get("ELAINA_PYTHON_EXE", str(PROJ / ".conda" / "envs" / "GPTSoVITS" / "python.exe"))
if not os.path.exists(python_exe):
    import sys
    python_exe = sys.executable
subprocess.run([python_exe, str(PROJ / "Tool" / "voice" / "prepare_style_bert_vits2.py")], cwd=str(PROJ))

print("\n=== STYLE-BERT-VITS2 WORKSPACE REVERTED SUCCESSFULLY ===")
