import os
import re
import shutil
import subprocess
from pathlib import Path

PROJ = Path(__file__).resolve().parents[2]
# Raw\ is read-only user data; extracted audio goes to Process\extracted\dramaCD\
RAW_DIR = PROJ / "Voice" / "Data" / "Process" / "extracted" / "dramaCD"
RAW_DIR.mkdir(parents=True, exist_ok=True)

SOURCE_DIR = PROJ / "Voice" / "Data" / "Raw" / "魔女の旅々 特装版ドラマCD"

def get_ep_num(path):
    name = path.name
    match = re.search(r' - (\d+)\.', name)
    return int(match.group(1)) if match else 999

def main():
    if not SOURCE_DIR.exists():
        print(f"ERROR: Source directory {SOURCE_DIR} does not exist.")
        return 1
        
    mp3_files = sorted(list(SOURCE_DIR.glob("*.mp3")), key=get_ep_num)
    if not mp3_files:
        print(f"ERROR: No .mp3 files found in {SOURCE_DIR}.")
        return 1
        
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("ERROR: ffmpeg not found in PATH.")
        return 1
        
    print(f"Found {len(mp3_files)} MP3 files in {SOURCE_DIR}.")
    
    for idx, mp3_path in enumerate(mp3_files, start=1):
        ep_tag = f"ep{idx:02d}"
        target_path = RAW_DIR / f"{ep_tag}.wav"
        
        print(f"[{ep_tag}] Converting: {mp3_path.name}")
        cmd = [
            ffmpeg,
            "-y",
            "-i", str(mp3_path),
            "-vn",
            "-c:a", "pcm_s24le",
            str(target_path)
        ]
        
        try:
            subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            print(f"      Saved to: {target_path}")
        except subprocess.CalledProcessError as e:
            print(f"      ERROR converting {mp3_path.name}: {e}")
            return 1
            
    print("All MP3 files decoded to lossless PCM 24-bit WAV files.")
    return 0

if __name__ == "__main__":
    import sys
    sys.exit(main())
