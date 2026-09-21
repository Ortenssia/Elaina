"""Enable a prepared runtime only after local memory, waveform and HTTP evidence."""
import argparse
import json
from pathlib import Path


def read_log(path):
    return [json.loads(line) for line in path.read_text(encoding="utf-8-sig").splitlines()
            if line.startswith("{")]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--comparison", type=Path, required=True)
    parser.add_argument("--http-smoke", type=Path, required=True)
    args = parser.parse_args()
    before, after = read_log(args.baseline), read_log(args.candidate)
    def peak(records, metric):
        return max(record[metric] for record in records if metric in record)
    old_peak, new_peak = peak(before, "peak_wset_mib"), peak(after, "peak_wset_mib")
    assert new_peak < old_peak, "No measured physical RAM peak reduction"
    assert peak(after, "peak_pagefile_mib") <= peak(before, "peak_pagefile_mib"), "Commit peak increased"
    runs = [record for record in after if "run" in record]
    assert len(runs) >= 3 and all(record["torch_imported"] is False for record in runs)
    assert all(0 < record["seconds"] < record["audio_seconds"] for record in runs), "Slower than real-time synthesis"
    comparison = json.loads(args.comparison.read_text())
    assert len(comparison) >= 3 and all(record["correlation"] > 0.999 and record["snr_db"] > 35 for record in comparison)
    smoke = json.loads(args.http_smoke.read_text())
    health = smoke["after_synthesis"]
    assert health["runtime"] == "onnx-cuda" and not health["torch_imported"]
    assert health["providers"][0] == "CUDAExecutionProvider" and smoke["invalid_requests_rejected"]
    marker = args.engine_root.resolve() / "onnx-runtime/validated.json"
    record = {"schema": 1, "runtime": "onnx-cuda", "peak_ram_verified": True,
              "baseline_peak_mib": old_peak, "onnx_peak_mib": new_peak,
              "validated_model": health["active_model"],
              "evidence": {key: str(getattr(args, key).resolve()) for key in
                           ("baseline", "candidate", "comparison", "http_smoke")}}
    temporary = marker.with_suffix(".json.tmp")
    temporary.write_text(json.dumps(record, indent=2))
    temporary.replace(marker)
    print(json.dumps(record))


if __name__ == "__main__":
    main()
