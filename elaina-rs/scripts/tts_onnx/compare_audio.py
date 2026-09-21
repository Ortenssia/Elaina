"""Compare deterministic smoke waveforms; this does not replace listening QA."""
import argparse
import json
from pathlib import Path

import numpy as np
from scipy.io import wavfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    records = []
    for index in range(3):
        sr, expected = wavfile.read(args.directory / f"torch-{index}.wav")
        actual_sr, actual = wavfile.read(args.directory / f"onnx-{index}.wav")
        assert sr == actual_sr == 44100 and expected.shape == actual.shape
        expected = expected.astype(np.float64) / 32768
        actual = actual.astype(np.float64) / 32768
        error = np.sum((expected - actual) ** 2)
        snr = float(10 * np.log10(np.sum(expected**2) / max(error, 1e-30)))
        correlation = float(np.corrcoef(expected, actual)[0, 1])
        assert correlation > 0.999 and snr > 35, (index, correlation, snr)
        records.append({"run": index, "frames": len(actual), "correlation": correlation,
                        "snr_db": snr, "rmse": float(np.sqrt(np.mean((expected - actual)**2)))})
    (args.directory / "comparison.json").write_text(json.dumps(records, indent=2))
    print(json.dumps(records))


if __name__ == "__main__":
    main()
