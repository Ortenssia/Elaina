"""Accept a local graph only after paired warm measurements and real HTTP parity."""
import argparse
import json
from pathlib import Path
from statistics import median

from mode import identity


def measured_identity(value):
    # Tensor math is covered by paired measurements. Mode selection and API glue
    # are covered by the exact-current-identity HTTP comparison below.
    return {**value, "files": {name: digest for name, digest in value["files"].items()
                              if name not in ("adapter:mode.py", "adapter:server.py")}}


def inspect_pair(record, before_profile="baseline", after_profile="graph-cleanup", minimum_reduction=0.2):
    rows = [row for row in record["records"] if row["round"] > 0]
    metrics, pairs = {}, 0
    for name in ("short", "middle", "long"):
        base = {r["round"]: r for r in rows if r["profile"] == before_profile and r["text"] == name}
        graph = {r["round"]: r for r in rows if r["profile"] == after_profile and r["text"] == name}
        if len(base) < 4 or base.keys() != graph.keys():
            raise ValueError("Need at least four matching warm rounds for every length")
        for index, original in base.items():
            candidate = graph[index]
            for key in ("pcm_sha256", "frames", "sample_rate"):
                if original[key] != candidate[key]:
                    raise ValueError(f"PCM mismatch: {name}, round {index}")
            pairs += 1
        before = median(r["seconds"] for r in base.values())
        after = median(r["seconds"] for r in graph.values())
        if not 0 < after <= before * (1 - minimum_reduction):
            raise ValueError(f"Insufficient warm improvement for {name} against {before_profile}")
        if max(r["rss_mib"] for r in graph.values()) > max(r["rss_mib"] for r in base.values()) + 256:
            raise ValueError("Graph RSS increase exceeds 256 MiB")
        metrics[name] = {"before_seconds": before, "after_seconds": after,
                         "reduction_percent": 100 * (1 - after / before)}
    return {"exact_pcm_pairs": pairs, "metrics": metrics}


def inspect_memory(before, after):
    if before["profile"] != "graph" or after["profile"] != "graph-cleanup":
        raise ValueError("Memory runs must isolate the previous and candidate performance modes")
    if any(before[key] != after[key] for key in ("identity", "gpu", "seed", "speed")):
        raise ValueError("Memory comparison identity or inputs differ")
    a, b = before["records"], after["records"]
    if len(a) != len(b) or len(b) < 64 or b[-1]["full_collections"] < 4:
        raise ValueError("Need at least 64 requests and four full-collection boundaries")
    for x, y in zip(a, b):
        if any(x[k] != y[k] for k in ("text", "round", "pcm_sha256", "frames", "sample_rate")):
            raise ValueError("Sustained-run PCM mismatch")
    rows = [r for r in b if r["round"] > 0]
    window = len(rows) // 3
    metrics = {}
    for key, allowance in (("rss_mib", 64), ("private_mib", 64),
                           ("cuda_allocated_mib", 8), ("cuda_reserved_mib", 32)):
        growth = max(r[key] for r in rows[-window:]) - max(r[key] for r in rows[:window])
        increase = max(r[key] for r in b) - max(r[key] for r in a)
        if growth > allowance or increase > allowance:
            raise ValueError(f"Sustained memory budget exceeded: {key}")
        metrics[key] = {"late_growth": growth, "increase_over_previous": increase}
    return {"requests": len(b), "full_collections": b[-1]["full_collections"], "memory": metrics}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--pairs", type=Path, nargs="+", required=True)
    parser.add_argument("--cleanup-pairs", type=Path, nargs="+", required=True)
    parser.add_argument("--original-http", type=Path, required=True)
    parser.add_argument("--graph-http", type=Path, required=True)
    parser.add_argument("--memory-before", type=Path, required=True)
    parser.add_argument("--memory-after", type=Path, required=True)
    args = parser.parse_args()
    for paths in (args.pairs, args.cleanup_pairs):
        if len(paths) < 2 or len({p.resolve() for p in paths}) != len(paths):
            parser.error("At least two independent runs are required for each comparison")
    all_pairs = [*args.pairs, *args.cleanup_pairs]
    if len({p.resolve() for p in all_pairs}) != len(all_pairs):
        parser.error("Original and focused comparisons must use separate runs")
    root = args.engine_root.resolve()
    current = identity(root)
    results, gpu = [], None
    incremental = []
    for path in all_pairs:
        record = json.loads(path.read_text(encoding="utf-8"))
        if measured_identity(record["identity"]) != measured_identity(current):
            parser.error(f"Runtime/model identity differs: {path}")
        if gpu is not None and record["gpu"] != gpu:
            parser.error("GPU identity differs between runs")
        gpu = record["gpu"]
        if path in args.pairs:
            results.append(inspect_pair(record))
        else:
            incremental.append(inspect_pair(record, "graph", minimum_reduction=0.05))
    memory_before = json.loads(args.memory_before.read_text(encoding="utf-8"))
    memory_after = json.loads(args.memory_after.read_text(encoding="utf-8"))
    if measured_identity(memory_after["identity"]) != measured_identity(current) or memory_after["gpu"] != gpu:
        parser.error("Sustained runs must match the current runtime and GPU")
    memory = inspect_memory(memory_before, memory_after)
    base = json.loads(args.original_http.read_text(encoding="utf-8"))
    graph = json.loads(args.graph_http.read_text(encoding="utf-8"))
    if base.get("identity") != current or graph.get("identity") != current:
        parser.error("HTTP verification must match the current full runtime identity")
    if not base["original"] or graph["health"]["mode"] != "performance" or graph["health"]["mode_reason"]:
        parser.error("Original/graph HTTP routes were not verified")
    if len(base["records"]) != len(graph["records"]) or len(base["records"]) < 6:
        parser.error("Need six matching HTTP cases including reference/speed changes")
    for a, b in zip(base["records"], graph["records"]):
        if any(a[key] != b[key] for key in ("pcm_sha256", "frames", "sample_rate", "alternate", "seed", "speed")):
            parser.error("HTTP PCM parity failed")
    if not base["invalid_request_rejected"] or not graph["invalid_request_rejected"]:
        parser.error("HTTP error handling was not verified")
    if not base.get("inference_error_recovered") or not graph.get("inference_error_recovered"):
        parser.error("HTTP inference error recovery was not verified")
    marker = {"accepted": True, "identity": current, "gpu": gpu, "measurements": results,
              "cleanup_measurements": incremental, "http_exact_pcm_pairs": len(base["records"]),
              "sustained_cleanup": memory}
    path = root / "gpt-runtime/graph-validated.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps(marker, indent=2), encoding="utf-8")
    temporary.replace(path)
    print(json.dumps(marker["measurements"], indent=2))


if __name__ == "__main__":
    main()
