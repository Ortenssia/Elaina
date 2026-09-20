#!/usr/bin/env python
"""Measure what a voice engine costs before any model is loaded.

Each managed TTS engine is a separate Python process, so it pays the
interpreter plus the torch runtime on top of its model weights. This probe
reports that fixed floor without starting a server or loading a voice model, so
the number is safe to reproduce at any time.

Run it with an engine interpreter, from the project root:

    Voice/Engines/Style-Bert-VITS2/venv/Scripts/python.exe \
        elaina-rs/scripts/measure_tts_engine_cost.py torch

    Voice/Engines/Style-Bert-VITS2/venv/Scripts/python.exe \
        elaina-rs/scripts/measure_tts_engine_cost.py onnxruntime

The module argument makes the same probe usable for both runtimes, so the torch
floor and the ONNX Runtime floor are directly comparable.

On Linux the venv interpreter is `Voice/Engines/Style-Bert-VITS2/venv/bin/python`.

Windows-only: the working-set reading uses GetProcessMemoryInfo. On other
platforms the probe reports the import cost only and marks the memory fields
unavailable rather than guessing.
"""

import sys
import time


def _working_set_mb():
    """Return (working_set_mb, peak_working_set_mb) or (None, None)."""
    if sys.platform != "win32":
        return None, None

    import ctypes

    class ProcessMemoryCounters(ctypes.Structure):
        _fields_ = [
            ("cb", ctypes.c_ulong),
            ("PageFaultCount", ctypes.c_ulong),
            ("PeakWorkingSetSize", ctypes.c_size_t),
            ("WorkingSetSize", ctypes.c_size_t),
            ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
            ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
            ("PagefileUsage", ctypes.c_size_t),
            ("PeakPagefileUsage", ctypes.c_size_t),
        ]

    # Declare the signatures explicitly: the default ctypes int conversion
    # truncates the 64-bit process handle and the call silently fails.
    ctypes.windll.kernel32.GetCurrentProcess.restype = ctypes.c_void_p
    ctypes.windll.psapi.GetProcessMemoryInfo.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_ulong,
    ]
    ctypes.windll.psapi.GetProcessMemoryInfo.restype = ctypes.c_int

    process = ctypes.windll.kernel32.GetCurrentProcess()
    counters = ProcessMemoryCounters()
    counters.cb = ctypes.sizeof(ProcessMemoryCounters)
    ok = ctypes.windll.psapi.GetProcessMemoryInfo(
        process, ctypes.byref(counters), ctypes.sizeof(ProcessMemoryCounters)
    )
    if not ok:
        return None, None
    return counters.WorkingSetSize / 1048576, counters.PeakWorkingSetSize / 1048576


def main():
    import importlib

    module_name = sys.argv[1] if len(sys.argv) > 1 else "torch"

    base_mb, _ = _working_set_mb()
    started = time.time()
    module = importlib.import_module(module_name)

    import_seconds = time.time() - started
    after_mb, peak_mb = _working_set_mb()

    def fmt(value):
        return "unavailable" if value is None else f"{value:.0f}"

    version = getattr(module, "__version__", "unknown")
    cuda = "n/a"
    if module_name == "torch":
        cuda = str(module.cuda.is_available())
    print(
        "PROBE "
        f"module={module_name} "
        f"python={sys.version.split()[0]} "
        f"base_mb={fmt(base_mb)} "
        f"after_mb={fmt(after_mb)} "
        f"peak_mb={fmt(peak_mb)} "
        f"import_seconds={import_seconds:.1f} "
        f"version={version} "
        f"cuda_available={cuda}"
    )


if __name__ == "__main__":
    main()
