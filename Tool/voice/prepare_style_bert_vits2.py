import os
import shutil
from pathlib import Path

PROJ = Path(__file__).resolve().parents[2]
DATA_DIR = PROJ / "Voice" / "Data"
DATASETS_DIR = DATA_DIR / "DataSets"

target_dir = PROJ / "Voice" / "Engines" / "Style-Bert-VITS2" / "Data" / "Elaina"
target_raw_dir = target_dir / "raw"
target_esd_list = target_dir / "esd.list"


def _latest_dataset_dir() -> Path | None:
    """Return the most recently created DataSet directory, or None."""
    if not DATASETS_DIR.exists():
        return None
    candidates = sorted(
        [d for d in DATASETS_DIR.iterdir() if d.is_dir() and d.name.startswith("Elaina_")],
        key=lambda d: d.name,
        reverse=True,
    )
    return candidates[0] if candidates else None


def main() -> int:
    latest = _latest_dataset_dir()
    if latest is None:
        print(f"ERROR: No DataSet found under {DATASETS_DIR}")
        print("  Run package_dataset.py first to generate a training dataset.")
        return 1

    source_filelist = latest / "filelist.txt"
    if not source_filelist.exists():
        print(f"ERROR: {source_filelist} does not exist in the latest DataSet.")
        return 1

    print(f"Using DataSet: {latest.name}")
    print(f"Source filelist: {source_filelist}")
    print("Starting Style-Bert-VITS2 dataset preparation...")

    # Ensure directories exist
    target_raw_dir.mkdir(parents=True, exist_ok=True)
    print(f"Created target directory: {target_raw_dir}")

    with open(source_filelist, "r", encoding="utf-8") as f:
        lines = f.readlines()

    new_lines = []
    copied_count = 0

    for line in lines:
        line = line.strip()
        if not line:
            continue
        parts = line.split("|")
        if len(parts) != 4:
            print(f"Skipping invalid line: {line}")
            continue

        src_wav_path_str, speaker, lang, text = parts
        src_wav_path = Path(src_wav_path_str)

        if not src_wav_path.exists():
            print(f"Warning: Source WAV not found: {src_wav_path}")
            continue

        wav_name = src_wav_path.name
        dest_wav_path = target_raw_dir / wav_name

        # Copy file if it doesn't exist or is different size
        if not dest_wav_path.exists() or dest_wav_path.stat().st_size != src_wav_path.stat().st_size:
            shutil.copy2(src_wav_path, dest_wav_path)
            copied_count += 1

        # Map ja to JP for Style-Bert-VITS2 compatibility
        if lang.lower() in ("ja", "jp"):
            lang = "JP"

        # Write basename to esd.list format
        new_lines.append(f"{wav_name}|{speaker}|{lang}|{text}\n")

    # Write target esd.list
    with open(target_esd_list, "w", encoding="utf-8") as f:
        f.writelines(new_lines)

    print(f"Successfully processed {len(new_lines)} lines.")
    print(f"Copied {copied_count} new/modified WAV files to {target_raw_dir}")
    print(f"Saved Style-Bert-VITS2 esd.list to {target_esd_list}")
    return 0


if __name__ == "__main__":
    import sys
    sys.exit(main())
