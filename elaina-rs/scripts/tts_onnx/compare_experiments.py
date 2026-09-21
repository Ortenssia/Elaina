"""Report latency, memory and deterministic waveform differences across runs."""
import argparse
import json
import statistics
from pathlib import Path

import numpy as np
from scipy.io import wavfile


def compare(reference, candidate):
    before = json.loads((reference / "result.json").read_text(encoding="utf-8"))
    after = json.loads((candidate / "result.json").read_text(encoding="utf-8"))
    waveforms = []
    for run in after["runs"]:
        name = f"{run['round']}-{run['text_index']}.wav"
        sr, expected = wavfile.read(reference / name)
        actual_sr, actual = wavfile.read(candidate / name)
        same_shape = sr == actual_sr and expected.shape == actual.shape
        item = {"file": name, "same_shape": same_shape,
                "frame_delta": len(actual) - len(expected)}
        if same_shape:
            expected, actual = expected.astype(np.float64), actual.astype(np.float64)
            error = np.sum((expected - actual) ** 2)
            item.update(correlation=float(np.corrcoef(expected, actual)[0, 1]),
                        snr_db=float(10 * np.log10(np.sum(expected**2) / max(error, 1e-30))))
        waveforms.append(item)
    def warm_medians(report):
        return {str(index): statistics.median(run["seconds"] for run in report["runs"]
                                             if run["round"] > 0 and run["text_index"] == index)
                for index in sorted({run["text_index"] for run in report["runs"]})}
    return {"reference": str(reference), "candidate": str(candidate),
            "before_warm_medians": warm_medians(before), "after_warm_medians": warm_medians(after),
            "before_load_seconds": before["load_seconds"], "after_load_seconds": after["load_seconds"],
            "before_peak_mib": before.get("peak_wset_mib"), "after_peak_mib": after.get("peak_wset_mib"),
            "before_commit_mib": before.get("peak_pagefile_mib"), "after_commit_mib": after.get("peak_pagefile_mib"),
            "waveform_gate_passed": all(item.get("correlation", 0) > 0.999 and
                                         item.get("snr_db", 0) > 35 for item in waveforms),
            "waveforms": waveforms}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    report = compare(args.reference, args.candidate)
    (args.candidate / "comparison.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report))


if __name__ == "__main__":
    main()
