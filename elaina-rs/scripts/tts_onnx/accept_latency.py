"""Enable the FP32 pointwise graph only after latency, RAM, waveform and HTTP gates."""
import argparse
import json
import math
from pathlib import Path

from prepare_assets import digest


def validate(comparison, smoke):
    waveforms = comparison["waveforms"]
    if (not comparison["waveform_gate_passed"] or len(waveforms) < 15
            or not all(wave["same_shape"] and wave.get("correlation", 0) > 0.999
                       and wave.get("snr_db", 0) > 35 for wave in waveforms)):
        raise ValueError("At least fifteen matching deterministic waveforms are required")
    before, after = comparison["before_warm_medians"], comparison["after_warm_medians"]
    if len(before) < 3 or before.keys() != after.keys():
        raise ValueError("Matching short/medium/long benchmarks are required")
    if not all(0 < after[key] <= before[key] * 0.95 for key in before):
        raise ValueError("Each warm median must improve by at least 5 percent")
    for metric in ("peak_mib", "commit_mib"):
        old, new = comparison["before_" + metric], comparison["after_" + metric]
        if not (math.isfinite(old) and math.isfinite(new) and 0 < new <= old * 1.02):
            raise ValueError("Memory exceeds baseline plus 2 percent measurement tolerance")
    health = smoke["after_synthesis"]
    if (health["active_profile"] != "pointwise-fp32" or health["torch_imported"]
            or health["providers"][0] != "CUDAExecutionProvider"
            or not smoke["invalid_requests_rejected"]):
        raise ValueError("CUDA pointwise HTTP acceptance did not pass")
    return health["active_model"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--comparison", type=Path, required=True)
    parser.add_argument("--http-smoke", type=Path, required=True)
    args = parser.parse_args()
    comparison = json.loads(args.comparison.read_text(encoding="utf-8"))
    smoke = json.loads(args.http_smoke.read_text(encoding="utf-8"))
    identity = validate(comparison, smoke)
    parts = identity.split("/")
    if len(parts) != 2 or any(part in ("", ".", "..") or "\\" in part or ":" in part for part in parts):
        raise ValueError("Invalid model identity")
    root = args.engine_root.resolve() / "onnx-runtime"
    graph = root / "pointwise/models" / (identity + ".onnx")
    record = {"schema": 1, "profile": "pointwise-fp32", "latency_verified": True,
              "waveform_verified": True, "validated_model": identity,
              "graph_sha256": digest(graph), "weights_sha256": digest(graph.with_name(graph.name + ".data")),
              "comparison": str(args.comparison.resolve()), "http_smoke": str(args.http_smoke.resolve())}
    temporary = root / "latency-validated.json.tmp"
    temporary.write_text(json.dumps(record, indent=2), encoding="utf-8")
    temporary.replace(root / "latency-validated.json")
    print(json.dumps(record))


if __name__ == "__main__":
    main()
