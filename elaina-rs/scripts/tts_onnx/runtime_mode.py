"""Persistent voice-runtime policy, independent of synthesis and CUDA loading."""
import json
import os
from pathlib import Path

from prepare_assets import digest

MODES = ("balanced", "performance")
SETTINGS_FILE = "runtime-settings.json"
PERFORMANCE_MARKER = "performance-validated.json"
PERFORMANCE_POLICY = {
    "profile": "spatial-fp32",
    "provider_options": {"cudnn_conv_algo_search": "HEURISTIC", "cudnn_conv_use_max_workspace": "1"},
    "retain_acoustic_arena": True,
}


def read_settings(engine):
    path = Path(engine) / "onnx-runtime" / SETTINGS_FILE
    if not path.exists():
        return {}
    try:
        record = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as error:
        raise ValueError(f"Cannot read ONNX settings: {path}") from error
    if not isinstance(record, dict):
        raise ValueError("ONNX runtime settings must be a JSON object")
    return record


def requested_mode(engine, override=None):
    mode = override if override is not None else os.environ.get("ELAINA_ONNX_MODE")
    if mode is None:
        mode = read_settings(engine).get("mode", "balanced")
    if mode not in MODES:
        raise ValueError("ONNX mode must be balanced or performance")
    return mode


def performance_record(engine):
    try:
        record = json.loads((Path(engine) / "onnx-runtime" / PERFORMANCE_MARKER).read_text(encoding="utf-8"))
        return record if isinstance(record, dict) else {}
    except (OSError, ValueError):
        return {}


def select_mode(engine, requested, identity, profile, graph, runtime_version, *, candidate=False):
    if requested not in MODES:
        raise ValueError("ONNX mode must be balanced or performance")
    if requested == "balanced":
        return "balanced", None
    if profile != PERFORMANCE_POLICY["profile"]:
        return "balanced", "Performance mode requires the validated spatial-fp32 profile"
    if candidate:
        return "performance", "Candidate validation; not accepted for normal startup"
    record = performance_record(engine)
    if not (record.get("schema") == 1 and record.get("validated_model") == identity
            and record.get("policy") == PERFORMANCE_POLICY
            and record.get("runtime_version") == runtime_version
            and record.get("latency_verified") is True and record.get("waveform_verified") is True):
        return "balanced", "Performance validation missing or incompatible; using balanced mode"
    try:
        if (record.get("graph_sha256") != digest(graph)
                or record.get("weights_sha256") != digest(graph.with_name(graph.name + ".data"))):
            return "balanced", "Performance model assets changed; revalidation required"
    except OSError:
        return "balanced", "Performance model assets unavailable"
    return "performance", None


def save_mode(engine, mode):
    """Preserve other settings; publish the new document atomically."""
    if mode not in MODES:
        raise ValueError("ONNX mode must be balanced or performance")
    record = read_settings(engine)
    record["mode"] = mode
    path = Path(engine) / "onnx-runtime" / SETTINGS_FILE
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    temporary.replace(path)
    return path
