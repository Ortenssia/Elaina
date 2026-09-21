"""Measure a graph in a fresh, torch-free CUDA process (no audio playback)."""
import argparse
import json
import sys
import time
from pathlib import Path

import psutil


def memory(stage):
    value = psutil.Process().memory_info()
    result = {"stage": stage, "rss_mib": round(value.rss / 2**20, 2)}
    for field in ("peak_wset", "private", "peak_pagefile"):
        if hasattr(value, field):
            result[field + "_mib"] = round(getattr(value, field) / 2**20, 2)
    print(json.dumps(result), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("graph", type=Path)
    parser.add_argument("--length", type=int, default=64)
    parser.add_argument("--profile", type=Path)
    args = parser.parse_args()
    memory("base")
    import onnxruntime as ort
    import numpy as np

    from runtime import cuda_providers
    providers = cuda_providers()
    memory("imports")
    options = ort.SessionOptions()
    options.enable_cpu_mem_arena = False
    options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_DISABLE_ALL
    options.intra_op_num_threads = 2
    options.log_severity_level = 3
    if args.profile:
        options.enable_profiling = True
        options.profile_file_prefix = str(args.profile)
    started = time.perf_counter()
    session = ort.InferenceSession(str(args.graph), sess_options=options, providers=providers)
    session.disable_fallback()
    assert session.get_providers()[0] == "CUDAExecutionProvider", session.get_providers()
    print(json.dumps({"load_seconds": time.perf_counter() - started,
                      "providers": session.get_providers()}), flush=True)
    memory("loaded")
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    from measure_onnx_tts import build_feed
    feed = build_feed(session, args.length)
    for name in feed:
        if "mask" in name:
            feed[name].fill(1)
    for index in range(3):
        started = time.perf_counter()
        outputs = session.run(None, feed)
        print(json.dumps({"run": index, "seconds": time.perf_counter() - started,
                          "shapes": [list(x.shape) for x in outputs],
                          "finite": all(bool(np.isfinite(x).all()) for x in outputs)}), flush=True)
        memory("inference")
    if args.profile:
        print(json.dumps({"profile": session.end_profiling()}), flush=True)
    assert "torch" not in sys.modules


if __name__ == "__main__":
    main()
