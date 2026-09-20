#!/usr/bin/env python
"""Measure a voice-engine ONNX graph on the available execution providers.

The same probe works for the acoustic model and for the BERT frontend: symbolic
dimensions are filled from a small name table, so no per-graph wiring is needed.

    python elaina-rs/scripts/measure_onnx_tts.py <model.onnx> [length] [runs]

    python measure_onnx_tts.py bert/model.onnx 64 3
    python measure_onnx_tts.py model_assets/Elaina/Elaina_e100_s41000.onnx 100 3

Inputs are zeros, so the output audio is meaningless. Only the timing matters.
"""

import sys
import time

import numpy as np
import onnxruntime as ort

# Symbolic dimension names seen in the exported graphs, mapped to a fill value.
# `length` is substituted with the requested sequence length; everything else
# becomes 1.
SYMBOLIC_DIMS = {
    "batch_size": 1,
    "sequence_length": None,
    "x_tst_max_length": None,
}

SCALAR_DEFAULTS = {
    "length_scale": 1.0,
    "sdp_ratio": 0.0,
    "noise_scale": 0.667,
    "noise_scale_w": 0.8,
}


def build_feed(session, length):
    feeds = {}
    for spec in session.get_inputs():
        # `x_tst_lengths` carries the real phoneme count. Filling it with the
        # batch fill instead would make the model synthesise one phoneme and
        # report a meaningless, far too fast timing.
        if spec.name.endswith("_lengths"):
            feeds[spec.name] = np.array([length], dtype=np.int64)
            continue
        shape = []
        for dim in spec.shape:
            if isinstance(dim, str) or dim is None:
                if dim in SCALAR_DEFAULTS:
                    continue
                fill = SYMBOLIC_DIMS.get(dim, 1)
                shape.append(length if fill is None else fill)
            else:
                shape.append(int(dim))
        dtype = np.int64 if "int" in spec.type else np.float32
        if not shape:
            feeds[spec.name] = np.array(
                SCALAR_DEFAULTS.get(spec.name, 1.0), dtype=np.float32
            )
        else:
            feeds[spec.name] = np.zeros(shape, dtype=dtype)
    return feeds


def measure(path, length, runs, providers):
    started = time.time()
    session = ort.InferenceSession(path, providers=providers)
    load_seconds = time.time() - started
    feeds = build_feed(session, length)

    times = []
    for _ in range(runs):
        started = time.time()
        session.run(None, feeds)
        times.append(time.time() - started)

    print(
        f"PATH={path} "
        f"length={length} "
        f"load_seconds={load_seconds:.2f} "
        f"runs={runs} "
        f"first_seconds={times[0]:.3f} "
        f"best_seconds={min(times):.3f} "
        f"providers={session.get_providers()}"
    )


def main():
    if len(sys.argv) < 2:
        raise SystemExit("usage: measure_onnx_tts.py <model.onnx> [length] [runs]")
    path = sys.argv[1]
    length = int(sys.argv[2]) if len(sys.argv) > 2 else 64
    runs = int(sys.argv[3]) if len(sys.argv) > 3 else 3

    available = ort.get_available_providers()
    print("available_providers:", available)

    preferred = ["CUDAExecutionProvider", "CPUExecutionProvider"]
    selected = [p for p in preferred if p in available] or ["CPUExecutionProvider"]
    measure(path, length, runs, selected)

    if "CUDAExecutionProvider" in available and "CPUExecutionProvider" in available:
        print("--- CPU comparison ---")
        measure(path, length, runs, ["CPUExecutionProvider"])


if __name__ == "__main__":
    main()
