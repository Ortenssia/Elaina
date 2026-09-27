"""Accept the opt-in throughput policy; never change the saved runtime mode."""
import argparse
import json
import math
from pathlib import Path

from runtime import acoustic_graph
from runtime_mode import PERFORMANCE_MARKER, PERFORMANCE_POLICY, digest


def validate(comparisons, smoke):
    if len(comparisons) != 2:
        raise ValueError("Two independent process comparisons are required")
    paths = [Path(item[key]).resolve() for item in comparisons for key in ("reference", "candidate")]
    if len(set(paths)) != 4:
        raise ValueError("Confirmation must use independent process evidence")
    for item in comparisons:
        waves = item["waveforms"]
        if (not item["waveform_gate_passed"] or len(waves) < 15
                or not all(wave["same_shape"] and wave.get("correlation", 0) > .999
                           and wave.get("snr_db", 0) > 35 for wave in waves)):
            raise ValueError("At least fifteen matching deterministic waveforms are required per pair")
        before, after = item["before_warm_medians"], item["after_warm_medians"]
        if (set(before) != {"0", "1", "2"} or before.keys() != after.keys()
                or not all(math.isfinite(before[key]) and math.isfinite(after[key])
                           and 0 < after[key] <= before[key] * .95 for key in before)):
            raise ValueError("All three warm medians must improve by at least 5 percent")
        # Extra memory is the explicit tradeoff of this opt-in mode. Record it,
        # without weakening the separate balanced-profile memory acceptance gate.
        if not all(math.isfinite(item[side + metric]) and item[side + metric] > 0
                   for side in ("before_", "after_") for metric in ("peak_mib", "commit_mib")):
            raise ValueError("Resident and private-commit measurements are required")
    health = smoke["after_synthesis"]
    if (health["active_profile"] != PERFORMANCE_POLICY["profile"] or health["mode"] != "performance"
            or health["torch_imported"] or health["providers"][0] != "CUDAExecutionProvider"
            or not smoke["invalid_requests_rejected"]):
        raise ValueError("Performance-mode CUDA HTTP acceptance did not pass")
    return health["active_model"]


def check_processes(comparisons):
    for item in comparisons:
        for key, mode in (("reference", "balanced"), ("candidate", "performance")):
            report = json.loads((Path(item[key]) / "result.json").read_text(encoding="utf-8"))
            if (report["mode"] != mode or report["active_profile"] != PERFORMANCE_POLICY["profile"]
                    or report["options"]["production_profile"] != PERFORMANCE_POLICY["profile"]
                    or report["options"]["stochastic"] or report["torch_imported"]):
                raise ValueError("Evidence must compare deterministic production balanced/performance runs")
            options = report["acoustic_provider_options"]["CUDAExecutionProvider"]
            expected = PERFORMANCE_POLICY["provider_options"] if mode == "performance" else {
                "cudnn_conv_algo_search": "DEFAULT", "cudnn_conv_use_max_workspace": "0"}
            if options.get("use_tf32") != "0" or any(options.get(k) != v for k, v in expected.items()):
                raise ValueError("Measured CUDA options do not match the mode policy")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--comparison", type=Path, required=True)
    parser.add_argument("--confirmation", type=Path, required=True)
    parser.add_argument("--http-smoke", type=Path, required=True)
    args = parser.parse_args()
    comparisons = [json.loads(path.read_text(encoding="utf-8")) for path in (args.comparison, args.confirmation)]
    smoke = json.loads(args.http_smoke.read_text(encoding="utf-8"))
    identity = validate(comparisons, smoke)
    check_processes(comparisons)
    graph, profile = acoustic_graph(args.engine_root, identity, "auto")
    if profile != PERFORMANCE_POLICY["profile"]:
        raise ValueError("Accept spatial-fp32 before accepting performance mode")
    import onnxruntime as ort
    record = {"schema": 1, "validated_model": identity, "policy": PERFORMANCE_POLICY,
              "runtime_version": ort.__version__, "latency_verified": True, "waveform_verified": True,
              "graph_sha256": digest(graph), "weights_sha256": digest(graph.with_name(graph.name + ".data")),
              "comparison": str(args.comparison.resolve()), "confirmation": str(args.confirmation.resolve()),
              "http_smoke": str(args.http_smoke.resolve()),
              "memory": [{key: item[key] for key in ("before_peak_mib", "after_peak_mib",
                                                     "before_commit_mib", "after_commit_mib")}
                         for item in comparisons]}
    path = args.engine_root / "onnx-runtime" / PERFORMANCE_MARKER
    temporary = path.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    temporary.replace(path)
    print(f"Performance policy accepted: {path}. Saved mode is unchanged.")


if __name__ == "__main__":
    main()
