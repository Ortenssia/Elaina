import os
import sys
import time
import subprocess
from pathlib import Path

# Add project root to sys.path
PROJ = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(PROJ))
sys.path.insert(0, str(PROJ / "elaina-py" / "Core"))

from Loader.config_loader import RuntimeConfig, ModelRoute
from Service.speech.tts import TTSService

def test_synthesis():
    print("[TEST] Setting up mock configuration...")
    # Setup mock runtime config
    mock_config = RuntimeConfig(
        reason_primary=ModelRoute("mock", "mock"),
        reason_backup=ModelRoute("mock", "mock"),
        vision_primary=ModelRoute("mock", "mock"),
        asr_primary=ModelRoute("mock", "mock"),
        tts_primary=ModelRoute(provider="gpt-sovits", model="default"),
        providers={}
    )

    # Launch GPT-SoVITS server in background
    python_exe = r"F:\Elaina\.conda\envs\CosyVoice3\python.exe"
    engine_dir = PROJ / "Voice" / "Engines" / "GPT-SoVITS"
    api_script = str(engine_dir / "api_v2.py")
    
    print("[TEST] Launching GPT-SoVITS API server...")
    proc = subprocess.Popen(
        [python_exe, api_script, "-p", "9880"],
        cwd=str(engine_dir),
        creationflags=subprocess.CREATE_NEW_CONSOLE if sys.platform == "win32" else 0,
    )
    
    try:
        service = TTSService(mock_config)
        
        # Poll for healthcheck
        print("[TEST] Polling healthcheck...")
        ready = False
        for i in range(30):
            time.sleep(1)
            if service.healthcheck():
                ready = True
                print("[TEST] Server is ready!")
                break
            else:
                print(f"[TEST] Waiting for server... {i+1}/30")
                
        if not ready:
            print("[TEST] Error: Server failed to become ready in time.")
            return

        # Perform synthesis
        test_text = "こんにちは、旅人さん。イレイナです。"
        print(f"[TEST] Synthesizing: {test_text}")
        start_time = time.time()
        wav_path = service.synthesize(test_text)
        end_time = time.time()
        
        if wav_path and os.path.exists(wav_path) and wav_path.endswith(".wav"):
            sz = os.path.getsize(wav_path)
            print(f"[TEST] Success! WAV written to: {wav_path} (size: {sz} bytes, time: {end_time - start_time:.2f}s)")
        else:
            print(f"[TEST] Failed: Returned path: {wav_path}")
            
    finally:
        print("[TEST] Stopping API server...")
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except Exception:
            proc.kill()
        print("[TEST] Process stopped.")

if __name__ == "__main__":
    test_synthesis()
