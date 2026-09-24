"""Persistent GPT-SoVITS modes and local validation identity; no Torch import."""
import hashlib
from importlib.metadata import version
import json
import os
from pathlib import Path
import tempfile

import yaml

MODES = ("balanced", "performance")
GRAPH_CAPACITY = 1024


def identity(root, config=None):
    if config is None:
        config = yaml.safe_load((root / "GPT_SoVITS/configs/tts_infer.yaml").read_text(encoding="utf-8"))["custom"]
    files = ["GPT_SoVITS/AR/models/t2s_model.py", "GPT_SoVITS/TTS_infer_pack/TTS.py", "GPT_SoVITS/sv.py",
             config["t2s_weights_path"], config["vits_weights_path"]]
    hashes = {}
    for name in files:
        with (root / name).open("rb") as stream:
            digest = hashlib.sha256()
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
        hashes[name] = digest.hexdigest()
    for name in ("decoder.py", "graph_decoder.py", "runtime.py", "cleanup.py", "server.py", "mode.py"):
        hashes["adapter:" + name] = hashlib.sha256(Path(__file__).with_name(name).read_bytes()).hexdigest()
    return {"schema": 1, "torch": version("torch"), "capacity": GRAPH_CAPACITY,
            "device": config["device"], "is_half": config["is_half"], "files": hashes}


def read_settings(root):
    path = root / "gpt-runtime/runtime-settings.json"
    value = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}
    if not isinstance(value, dict) or value.get("mode", "balanced") not in MODES:
        raise ValueError("Invalid GPT-SoVITS runtime settings")
    return value


def status(root, requested=None, config=None):
    saved = read_settings(root).get("mode", "balanced")
    override = os.environ.get("ELAINA_GPT_SOVITS_MODE")
    if override is not None and override not in MODES:
        raise ValueError("ELAINA_GPT_SOVITS_MODE must be balanced or performance")
    requested = requested or override or saved
    if requested not in MODES:
        raise ValueError("Mode must be balanced or performance")
    available, reason = False, None
    try:
        marker = json.loads((root / "gpt-runtime/graph-validated.json").read_text(encoding="utf-8"))
        if not isinstance(marker, dict):
            raise ValueError("Invalid graph validation record")
        available = marker.get("identity") == identity(root, config) and marker.get("accepted") is True
        if not available:
            reason = "GPT-SoVITS model or runtime changed; repeat local graph validation."
    except (OSError, ValueError, KeyError):
        reason = "GPT-SoVITS CUDA graph has not been validated on this installation."
    return {"saved_mode": saved, "requested_mode": requested,
            "effective_mode": requested if available else "balanced",
            "performance_available": available, "reason": reason,
            "override_mode": override}


def save(root, mode):
    policy = status(root, mode)
    if policy["override_mode"]:
        raise ValueError("Remove the runtime environment override before saving")
    if mode == "performance" and not policy["performance_available"]:
        raise ValueError(policy["reason"])
    value = read_settings(root)
    value["mode"] = mode
    directory = root / "gpt-runtime"
    directory.mkdir(parents=True, exist_ok=True)
    handle, temporary = tempfile.mkstemp(prefix="runtime-settings-", suffix=".tmp", dir=directory)
    try:
        with os.fdopen(handle, "w", encoding="utf-8") as stream:
            json.dump(value, stream, indent=2)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, directory / "runtime-settings.json")
    finally:
        Path(temporary).unlink(missing_ok=True)
    return status(root)
