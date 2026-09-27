"""Exercise the real HTTP voice contract and terminate only the owned server."""
import argparse
import io
import json
import os
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import wave
from pathlib import Path

import psutil
from runtime import PROFILE_CHOICES
from runtime_mode import MODES


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--model", default="Elaina/Elaina_e100_s41000")
    parser.add_argument("--switch-model", help="Exercise another installed frontend before returning to the default")
    parser.add_argument("--profile", choices=PROFILE_CHOICES)
    parser.add_argument("--text", default="こんにちは。音声の確認をしています。")
    parser.add_argument("--mode", choices=MODES)
    parser.add_argument("--candidate-mode", action="store_true")
    args = parser.parse_args()
    if args.candidate_mode and args.mode != "performance":
        parser.error("--candidate-mode requires --mode performance")
    args.output.mkdir(parents=True, exist_ok=True)
    with socket.socket() as available:
        available.bind(("127.0.0.1", 0))
        port = available.getsockname()[1]
    url = f"http://127.0.0.1:{port}"
    evidence = {}
    env = dict(os.environ, PYTHONUTF8="1", PYTHONUNBUFFERED="1")
    if args.profile:
        env["ELAINA_ONNX_PROFILE"] = args.profile
    mode_args = ["--mode", args.mode] if args.mode else []
    if args.candidate_mode:
        mode_args.append("--candidate-mode")
    with (args.output / "server.log").open("wb") as log:
        process = subprocess.Popen(
            [sys.executable, "-B", str(Path(__file__).with_name("server.py")),
             "--engine-root", str(args.engine_root.resolve()), "--port", str(port),
             "--default-model", args.model, *mode_args],
            stdout=log, stderr=log, env=env,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0,
        )
        try:
            deadline = time.monotonic() + 60
            while True:
                if process.poll() is not None:
                    raise RuntimeError(f"Server exited ({process.returncode}); see server.log")
                try:
                    with urllib.request.urlopen(url + "/health", timeout=2) as response:
                        evidence["startup"] = json.load(response)
                    break
                except (OSError, urllib.error.URLError):
                    if time.monotonic() >= deadline:
                        raise TimeoutError("ONNX server did not become healthy")
                    time.sleep(0.2)
            assert evidence["startup"]["runtime"] == "onnx-cuda"
            assert evidence["startup"]["active_model"] == args.model
            assert evidence["startup"]["first_inference_seconds"] > 0
            assert evidence["startup"]["acoustic_load_seconds"] > 0
            with urllib.request.urlopen(url + "/models/info") as response:
                catalog = json.load(response)
            family, weight = args.model.split("/", 1)
            selected = next(value for value in catalog.values()
                            if Path(value["model_path"]).stem == weight)
            assert selected["spk2id"].get(family) is not None
            query = {"text": args.text, "encoding": "utf-8",
                     "language": "JP", "style": "Neutral", "style_weight": "1.2",
                     "length": "1.0", "sdp_ratio": "0.2", "noise": "0.6", "noisew": "0.8",
                     "auto_split": "false", "split_interval": "0.18",
                     "model_name": weight, "speaker_name": family}
            request = urllib.request.Request(url + "/voice?" + urllib.parse.urlencode(query), method="POST")
            started = time.monotonic()
            with urllib.request.urlopen(request, timeout=60) as response:
                audio = response.read()
                assert response.headers.get_content_type() == "audio/wav"
            with wave.open(io.BytesIO(audio)) as wav:
                assert wav.getframerate() == 44100 and wav.getnchannels() == 1
                assert wav.getnframes() > 4410
                first_frames = wav.getnframes()
            evidence["voice"] = {"seconds": time.monotonic() - started,
                                 "frames": first_frames, "bytes": len(audio)}
            (args.output / "http-voice.wav").write_bytes(audio)
            started = time.monotonic()
            with urllib.request.urlopen(request, timeout=60) as response:
                repeat_audio = response.read()
                assert response.headers.get_content_type() == "audio/wav"
            with wave.open(io.BytesIO(repeat_audio)) as wav:
                assert wav.getframerate() == 44100 and wav.getnchannels() == 1
                evidence["voice_repeat"] = {"seconds": time.monotonic() - started,
                                             "frames": wav.getnframes(),
                                             "bytes": len(repeat_audio)}
            for key, value in (("model_name", "missing-model"), ("style", "missing-style"),
                               ("language", "EN"), ("reference_audio_path", "unsupported.wav")):
                invalid = dict(query, **{key: value})
                request = urllib.request.Request(url + "/voice?" + urllib.parse.urlencode(invalid), method="POST")
                try:
                    urllib.request.urlopen(request, timeout=10)
                    raise AssertionError(f"Invalid {key} was accepted")
                except urllib.error.HTTPError as error:
                    assert error.code == 422
            evidence["invalid_requests_rejected"] = True
            if args.switch_model:
                switch_family, switch_weight = args.switch_model.split("/", 1)
                switch_query = dict(query, model_name=switch_weight, speaker_name=switch_family)
                with urllib.request.urlopen(url + "/voice?" + urllib.parse.urlencode(switch_query), timeout=60) as response:
                    assert response.headers.get_content_type() == "audio/wav"
                    (args.output / "switched-voice.wav").write_bytes(response.read())
                with urllib.request.urlopen(url + "/health") as response:
                    evidence["switched"] = json.load(response)
                assert evidence["switched"]["active_model"] == args.switch_model
            default_query = {k: v for k, v in query.items()
                             if k not in ("model_name", "speaker_name")}
            with urllib.request.urlopen(url + "/voice?" + urllib.parse.urlencode(default_query), timeout=60) as response:
                assert response.headers.get_content_type() == "audio/wav"
                assert len(response.read()) > 1000
            with urllib.request.urlopen(url + "/health") as response:
                evidence["after_synthesis"] = json.load(response)
            assert not evidence["after_synthesis"]["torch_imported"]
            assert evidence["after_synthesis"]["active_model"] == args.model
            evidence["default_model_verified"] = True
        finally:
            if process.poll() is None:
                parent = psutil.Process(process.pid)
                children = parent.children(recursive=True)
                for child in reversed(children):
                    try:
                        child.terminate()
                    except psutil.NoSuchProcess:
                        pass
                process.terminate()
                psutil.wait_procs(children, timeout=5)
                process.wait(timeout=5)
    (args.output / "http-smoke.json").write_text(json.dumps(evidence, indent=2))
    print(json.dumps(evidence), flush=True)


if __name__ == "__main__":
    main()
