"""Enable an FP32 profile only after latency, RAM, waveform and HTTP gates."""
import argparse
import json
import math
from pathlib import Path

from prepare_assets import digest
from runtime import LATENCY_PROFILES


def validate(comparison, smoke, profile="pointwise-fp32"):
    waveforms = comparison["waveforms"]
    if (not comparison["waveform_gate_passed"] or len(waveforms) < 15
            or not all(wave["same_shape"] and wave.get("correlation", 0) > 0.999
                       and wave.get("snr_db", 0) > 35 for wave in waveforms)):
        raise ValueError("At least fifteen matching deterministic waveforms are required")
    before, after = comparison["before_warm_medians"], comparison["after_warm_medians"]
    if len(before) < 3 or before.keys() != after.keys():
        raise ValueError("Matching short/medium/long benchmarks are required")
    if profile == "spatial-fp32":
        if set(before) != {"0", "1", "2"} or not all(
            math.isfinite(before[key]) and math.isfinite(after[key])
            and 0 < after[key] <= before[key] * (0.90 if key in ("0", "1") else 1.02)
            for key in before
        ):
            raise ValueError("Spatial profile requires 10 percent short/middle gains and no long regression beyond 2 percent")
    elif profile == "pointwise-fp32":
        if not all(math.isfinite(before[key]) and math.isfinite(after[key])
                   and 0 < after[key] <= before[key] * 0.95 for key in before):
            raise ValueError("Each warm median must improve by at least 5 percent")
    else:
        raise ValueError("Unknown latency profile")
    for metric in ("peak_mib", "commit_mib"):
        old, new = comparison["before_" + metric], comparison["after_" + metric]
        if not (math.isfinite(old) and math.isfinite(new) and 0 < new <= old * 1.02):
            raise ValueError("Memory exceeds baseline plus 2 percent measurement tolerance")
    health = smoke["after_synthesis"]
    if (health["active_profile"] != profile or health["torch_imported"]
            or health["providers"][0] != "CUDAExecutionProvider"
            or not smoke["invalid_requests_rejected"]):
        raise ValueError("CUDA profile HTTP acceptance did not pass")
    return health["active_model"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--comparison", type=Path, required=True)
    parser.add_argument("--http-smoke", type=Path, required=True)
    parser.add_argument("--profile", choices=LATENCY_PROFILES, default="pointwise-fp32")
    parser.add_argument("--per-model", action="store_true",
                        help="Preserve other models' acceptance records")
    parser.add_argument("--confirmation", type=Path,
                        help="Independent reverse-order comparison; required for spatial-fp32")
    args = parser.parse_args()
    if args.profile == "spatial-fp32" and not args.confirmation:
        parser.error("spatial-fp32 requires --confirmation from a second process pair")
    comparison = json.loads(args.comparison.read_text(encoding="utf-8"))
    smoke = json.loads(args.http_smoke.read_text(encoding="utf-8"))
    identity = validate(comparison, smoke, args.profile)
    if args.confirmation:
        confirmation = json.loads(args.confirmation.read_text(encoding="utf-8"))
        validate(confirmation, smoke, args.profile)
        for key in ("reference", "candidate"):
            if Path(comparison[key]).resolve() == Path(confirmation[key]).resolve():
                raise ValueError("Confirmation must use independent process evidence")
    parts = identity.split("/")
    if len(parts) != 2 or any(part in ("", ".", "..") or "\\" in part or ":" in part for part in parts):
        raise ValueError("Invalid model identity")
    root = args.engine_root.resolve() / "onnx-runtime"
    directory, marker_name = LATENCY_PROFILES[args.profile]
    graph = root / directory / "models" / (identity + ".onnx")
    record = {"schema": 1, "profile": args.profile, "latency_verified": True,
              "waveform_verified": True, "validated_model": identity,
              "graph_sha256": digest(graph), "weights_sha256": digest(graph.with_name(graph.name + ".data")),
              "comparison": str(args.comparison.resolve()), "http_smoke": str(args.http_smoke.resolve())}
    if args.confirmation:
        record["confirmation"] = str(args.confirmation.resolve())
    marker_root = root / "validation" / identity if args.per_model else root
    marker_root.mkdir(parents=True, exist_ok=True)
    temporary = marker_root / (marker_name + ".tmp")
    temporary.write_text(json.dumps(record, indent=2), encoding="utf-8")
    temporary.replace(marker_root / marker_name)
    print(json.dumps(record))


if __name__ == "__main__":
    main()
