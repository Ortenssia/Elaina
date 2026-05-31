"""Test microphone capture + VAD + ASR pipeline.

Press Ctrl+C to stop.
Speak into your mic and watch the console for transcription.
"""
import sys, time, threading
from pathlib import Path

PROJ = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(PROJ / "elaina-py" / "Core"))

from Engine.hardware.mic_device import MicCapture
from Loader.bootstrap import build_runtime


def main():
    print("Loading runtime...")
    runtime = build_runtime()
    print("Runtime ready. Starting microphone...")
    print("Speak into your mic. Press Ctrl+C to stop.\n")

    running = True

    def on_speech(pcm_bytes: bytes):
        if not running:
            return
        duration = len(pcm_bytes) / 32000  # 16kHz mono PCM16: 16000 samples/s * 2 bytes
        print(f"\n[听到 {duration:.1f}s 语音，转写中...]")

        text = runtime.task_router.asr.transcribe_bytes(pcm_bytes)
        if text.strip():
            print(f"[ASR] {text}")

            # Get Elaina reply
            try:
                reply = runtime.task_router.reasoner.reply_bilingual(user_prompt=text)
                print(f"[ZH] {reply.zh_text}")
                print(f"[JA] {reply.ja_text}")
            except Exception as e:
                print(f"[ERROR] {e}")
        else:
            print("[ASR] (no speech detected)")

    mic = MicCapture()
    mic.start(on_speech_result=on_speech, mode="vad")

    try:
        while True:
            time.sleep(0.5)
    except KeyboardInterrupt:
        running = False
        mic.stop()
        print("\nDone.")


if __name__ == "__main__":
    main()
