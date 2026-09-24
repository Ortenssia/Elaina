"""Exercise the actual API in an owned background process and isolated config."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import time
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen
from urllib.parse import urlencode

from benchmark import TEXTS
from mode import identity


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--prompt", type=Path, required=True)
    parser.add_argument("--alternate-reference", type=Path, required=True)
    parser.add_argument("--alternate-prompt", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--original", action="store_true")
    parser.add_argument("--mode", choices=("balanced", "performance"))
    parser.add_argument("--candidate-graph", action="store_true")
    parser.add_argument("--expect-mode", choices=("balanced", "performance"))
    parser.add_argument("--alternate-gpt-weights", help="Exercise invalidation and recovery in this test-owned server")
    parser.add_argument("--repeat", type=int, default=1, help="Repeat the six-case sequence to exercise cleanup boundaries")
    args = parser.parse_args()
    if args.repeat < 1:
        parser.error("Repeat must be positive")
    import numpy as np
    import psutil
    import soundfile as sf

    root, output = args.engine_root.resolve(), args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    config = output / "tts_infer.yaml"
    shutil.copyfile(root / "GPT_SoVITS/configs/tts_infer.yaml", config)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    base_url = f"http://127.0.0.1:{port}"
    command = [sys.executable, "-u", "-B"]
    command += [str(root / "api_v2.py")] if args.original else [
        str(Path(__file__).with_name("server.py").resolve()), "--engine-root", str(root)
    ]
    command += ["-a", "127.0.0.1", "-p", str(port), "-c", str(config)]
    if args.mode:
        command += ["--mode", args.mode]
    if args.candidate_graph:
        command += ["--candidate-graph"]
    env = dict(os.environ, PYTHONUTF8="1", PYTHONIOENCODING="utf-8")
    env["PYTHONPATH"] = os.pathsep.join([str(root), str(root / "GPT_SoVITS")])
    records = []
    with (output / "server.log").open("w", encoding="utf-8") as log:
        process = subprocess.Popen(command, cwd=root, env=env, stdout=log, stderr=log,
                                   creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        try:
            deadline = time.monotonic() + 180
            while True:
                if process.poll() is not None:
                    raise RuntimeError(f"API exited with {process.returncode}; see server.log")
                try:
                    # Confirm ownership before sending any requests to this port.
                    owned = any(c.laddr.port == port and c.status == psutil.CONN_LISTEN
                                for c in psutil.Process(process.pid).net_connections(kind="tcp"))
                    if owned:
                        with urlopen(base_url + "/openapi.json", timeout=2) as response:
                            assert response.status == 200
                        break
                except (URLError, TimeoutError):
                    pass
                if time.monotonic() > deadline:
                    raise TimeoutError("Owned GPT-SoVITS API did not become ready")
                time.sleep(0.5)
            for index, (alternate, speed, seed) in enumerate([
                (False, 1.0, 1234), (False, 1.0, 1234), (False, 1.0, 1234),
                (True, 1.05, 42), (False, 1.0, 1234), (False, 1.0, 1234),
            ] * args.repeat):
                reference = args.alternate_reference if alternate else args.reference
                prompt = args.alternate_prompt if alternate else args.prompt
                payload = {
                    "text": TEXTS["short"], "text_lang": "ja", "prompt_lang": "ja",
                    "ref_audio_path": str(reference.resolve()),
                    "prompt_text": prompt.read_text(encoding="utf-8-sig").strip(),
                    "text_split_method": "cut5", "parallel_infer": False,
                    "batch_size": 1, "streaming_mode": False, "sample_steps": 32,
                    "speed_factor": speed, "seed": seed,
                }
                request = Request(base_url + "/tts", json.dumps(payload).encode(),
                                  {"Content-Type": "application/json"})
                start = time.perf_counter()
                with urlopen(request, timeout=180) as response:
                    assert response.status == 200
                    wav = response.read()
                elapsed = time.perf_counter() - start
                pcm, sample_rate = sf.read(io.BytesIO(wav), dtype="int16")
                assert sample_rate == 32000 and pcm.ndim == 1 and np.any(pcm)
                filename = f"request-{index}.wav"
                (output / filename).write_bytes(wav)
                records.append({"request": index, "alternate": alternate, "seed": seed,
                                "speed": speed, "seconds": elapsed, "frames": len(pcm),
                                "sample_rate": sample_rate, "wav": filename,
                                "pcm_sha256": hashlib.sha256(pcm.tobytes()).hexdigest()})
            assert records[1]["pcm_sha256"] == records[2]["pcm_sha256"]
            assert records[1]["pcm_sha256"] == records[5]["pcm_sha256"]
            try:
                urlopen(Request(base_url + "/tts", b'{}', {"Content-Type": "application/json"}), timeout=10)
                raise AssertionError("Invalid request was accepted")
            except HTTPError as error:
                assert error.code in (400, 422)
            # An accepted request with a missing reference reaches TTS.run,
            # unlike parameter validation. Verify cleanup and subsequent reuse.
            bad_payload = dict(payload, ref_audio_path=str(output / "missing-reference.wav"))
            try:
                urlopen(Request(base_url + "/tts", json.dumps(bad_payload).encode(),
                                {"Content-Type": "application/json"}), timeout=30)
                raise AssertionError("Missing reference was accepted")
            except HTTPError as error:
                assert error.code == 400
            with urlopen(request, timeout=180) as response:
                pcm, rate = sf.read(io.BytesIO(response.read()), dtype="int16")
            assert rate == records[-1]["sample_rate"]
            assert hashlib.sha256(pcm.tobytes()).hexdigest() == records[-1]["pcm_sha256"]
            health = None
            if not args.original:
                with urlopen(base_url + "/health", timeout=5) as response:
                    health = json.load(response)
                expected = args.expect_mode or ("performance" if args.candidate_graph or args.mode == "performance" else "balanced")
                assert health["mode"] == expected, health
            reloads = []
            if args.alternate_gpt_weights:
                assert not args.original and not args.candidate_graph
                import yaml
                original_weights = yaml.safe_load(config.read_text(encoding="utf-8"))["custom"]["t2s_weights_path"]
                for weights, expected in [(args.alternate_gpt_weights, "balanced"), (original_weights, "performance")]:
                    with urlopen(base_url + "/set_gpt_weights?" + urlencode({"weights_path": weights}), timeout=60) as response:
                        assert response.status == 200
                    with urlopen(request, timeout=180) as response:
                        pcm, rate = sf.read(io.BytesIO(response.read()), dtype="int16")
                        assert rate == 32000 and pcm.ndim == 1 and np.any(pcm)
                    with urlopen(base_url + "/health", timeout=5) as response:
                        current = json.load(response)
                    assert current["mode"] == expected, current
                    reloads.append({"weights": weights, "mode": current["mode"], "reason": current["mode_reason"]})
            (output / "results.json").write_text(json.dumps({
                "original": args.original, "pid": process.pid, "port": port,
                "health": health,
                "identity": identity(root),
                "reloads": reloads,
                "records": records, "invalid_request_rejected": True,
                "inference_error_recovered": True,
            }, indent=2), encoding="utf-8")
        finally:
            if process.poll() is None:
                children = psutil.Process(process.pid).children(recursive=True)
                for child in children:
                    try:
                        child.terminate()
                    except psutil.NoSuchProcess:
                        pass
                process.terminate()
                process.wait(timeout=15)
                psutil.wait_procs(children, timeout=5)
    if not args.original:
        assert "bounded speaker cache enabled" in (output / "server.log").read_text(encoding="utf-8")
    print(json.dumps({"passed": True, "requests": len(records), "output": str(output)}))


if __name__ == "__main__":
    main()
