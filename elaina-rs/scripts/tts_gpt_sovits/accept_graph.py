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


def inspect_pair(record):
    rows = [row for row in record["records"] if row["round"] > 0]
    metrics, pairs = {}, 0
    for name in ("short", "middle", "long"):
        base = {r["round"]: r for r in rows if r["profile"] == "baseline" and r["text"] == name}
        graph = {r["round"]: r for r in rows if r["profile"] == "graph" and r["text"] == name}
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
        if not 0 < after <= before * 0.8:
            raise ValueError(f"Less than 20% warm improvement for {name}")
        if max(r["rss_mib"] for r in graph.values()) > max(r["rss_mib"] for r in base.values()) + 256:
            raise ValueError("Graph RSS increase exceeds 256 MiB")
        metrics[name] = {"before_seconds": before, "after_seconds": after,
                         "reduction_percent": 100 * (1 - after / before)}
    return {"exact_pcm_pairs": pairs, "metrics": metrics}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--pairs", type=Path, nargs="+", required=True)
    parser.add_argument("--original-http", type=Path, required=True)
    parser.add_argument("--graph-http", type=Path, required=True)
    args = parser.parse_args()
    if len(args.pairs) < 2 or len({p.resolve() for p in args.pairs}) != len(args.pairs):
        parser.error("At least two independent paired runs are required")
    root = args.engine_root.resolve()
    current = identity(root)
    results, gpu = [], None
    for path in args.pairs:
        record = json.loads(path.read_text(encoding="utf-8"))
        if measured_identity(record["identity"]) != measured_identity(current):
            parser.error(f"Runtime/model identity differs: {path}")
        if gpu is not None and record["gpu"] != gpu:
            parser.error("GPU identity differs between runs")
        gpu = record["gpu"]
        results.append(inspect_pair(record))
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
    marker = {"accepted": True, "identity": current, "gpu": gpu, "measurements": results,
              "http_exact_pcm_pairs": len(base["records"])}
    path = root / "gpt-runtime/graph-validated.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps(marker, indent=2), encoding="utf-8")
    temporary.replace(path)
    print(json.dumps(marker["measurements"], indent=2))


if __name__ == "__main__":
    main()
