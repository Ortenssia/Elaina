import subprocess
from pathlib import Path

PROJ = Path(__file__).resolve().parents[2]
# Raw\ is read-only user data; extracted audio goes to Process\extracted\anime\
VIDEO_DIR = PROJ / "Voice" / "Data" / "Raw" / "魔女の旅々 动漫"
OUT_DIR = PROJ / "Voice" / "Data" / "Process" / "extracted" / "anime"
OUT_DIR.mkdir(parents=True, exist_ok=True)

def main() -> int:
    # Find all mp4 files
    mp4_files = sorted(list(VIDEO_DIR.glob("*.mp4")))
    print(f"Found {len(mp4_files)} anime episodes in video directory.")

    for i, video_path in enumerate(mp4_files, start=1):
        ep_tag = f"ep{i:02d}"
        out_wav = OUT_DIR / f"{ep_tag}.wav"

        if out_wav.exists():
            print(f"[{ep_tag}] Already extracted: {out_wav.name}")
            continue

        print(f"[{ep_tag}] Extracting audio from {video_path.name}...")
        cmd = [
            "ffmpeg", "-y",
            "-i", str(video_path),
            "-vn",
            "-c:a", "pcm_s24le",
            str(out_wav)
        ]
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
        print(f"[{ep_tag}] Successfully saved to {out_wav}")

    print("Audio extraction completed!")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
