"""Batch transcribe using openai-whisper large-v3 on CPU.

Usage: E:/Elaina/.conda/envs/GPTSoVITS/python.exe transcribe_refs.py
"""

import sys
from pathlib import Path
import whisper

REF_DIR = Path(r"E:\Elaina\Characters\Elaina\Voice\ref")
MODEL_PATH = r"E:\Elaina\Voice\Engines\Whisper\large-v3.pt"

# Collect WAVs without transcripts
missing = []
existing_ok = 0
for wav_path in sorted(REF_DIR.rglob("*.wav")):
    transcript_path = wav_path.with_name(f"{wav_path.stem}_transcript.txt")
    if transcript_path.exists():
        existing_ok += 1
        continue
    if "fillers" in str(wav_path):
        continue
    missing.append((wav_path, transcript_path))

print(f"Existing: {existing_ok}, Missing: {len(missing)}\n")
if not missing:
    print("All done.")
    sys.exit(0)

for wav, _ in missing:
    print(f"  {wav.relative_to(REF_DIR)}")
print()

print(f"Loading large-v3 from {MODEL_PATH}...")
model = whisper.load_model(MODEL_PATH)
print("Model ready (CPU).\n")

for i, (wav_path, transcript_path) in enumerate(missing, 1):
    rel = wav_path.relative_to(REF_DIR)
    print(f"[{i}/{len(missing)}] {rel} ...", end=" ", flush=True)
    try:
        result = model.transcribe(str(wav_path), language="ja", fp16=False)
        text = result["text"].strip()
        if not text:
            print("WARN: empty")
            continue
        transcript_path.write_text(text, encoding="utf-8")
        print(f"OK ({len(text)}c): {text[:80]}")
    except Exception as e:
        print(f"FAIL: {e}")

print(f"\nDone. {existing_ok} existing + {len(missing)} new.")
