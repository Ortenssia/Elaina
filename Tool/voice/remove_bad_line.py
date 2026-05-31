from pathlib import Path

PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Data"
DATASETS_DIR = DATA_DIR / "DataSets"
ESD_LIST = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2" / "Data" / "Elaina" / "esd.list"


def _latest_dataset_filelist() -> Path | None:
    if not DATASETS_DIR.exists():
        return None
    candidates = sorted(
        [d for d in DATASETS_DIR.iterdir() if d.is_dir()],
        key=lambda d: d.name, reverse=True,
    )
    for ds in candidates:
        fl = ds / "filelist.txt"
        if fl.exists():
            return fl
    return None


FILELIST = _latest_dataset_filelist()
if FILELIST is None:
    print("WARNING: No DataSet filelist.txt found. Run package_dataset.py first.")

TARGET_WAV = "ep12_seg0098"

def clean_file(file_path: Path):
    if not file_path.exists():
        print(f"File not found: {file_path}")
        return
        
    print(f"Cleaning {file_path.name}...")
    lines = file_path.read_text(encoding="utf-8").splitlines()
    
    cleaned_lines = []
    removed_count = 0
    for line in lines:
        if TARGET_WAV in line:
            print(f"  Removed line: {line}")
            removed_count += 1
            continue
        cleaned_lines.append(line)
        
    file_path.write_text("\n".join(cleaned_lines) + "\n", encoding="utf-8")
    print(f"Successfully removed {removed_count} lines from {file_path.name}")

clean_file(FILELIST)
clean_file(ESD_LIST)
print("Clean-up finished!")
