"""Compare ONNX reference embeddings against the original pyannote pipeline."""
import argparse
import json
from pathlib import Path

import numpy as np
import soundfile as sf


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("kind", choices=["torch", "onnx"])
    p.add_argument("--checkpoint", type=Path)
    p.add_argument("--references", type=Path)
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--graph", type=Path)
    args = p.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    if args.kind == "torch":
        import torch
        import torchaudio.functional as af
        from pyannote.audio import Inference
        from pyannote.audio.models.embedding.wespeaker import WeSpeakerResNet34
        torch.set_num_threads(2)
        model = WeSpeakerResNet34.load_from_checkpoint(str(args.checkpoint), weights_only=False).eval().cpu()
        inference = Inference(model, window="whole")
        sources = sorted(args.references.glob("*.wav"))
        # Include stereo and multiple rates, beyond the six listening references.
        samples, rate = sf.read(sources[0], dtype="float32", always_2d=True)
        for target in (8000, 16000, 22050, 48000, 96000):
            altered = af.resample(torch.from_numpy(samples.mean(axis=1)), rate, target).numpy()
            filename = args.output / f"stereo-{target}.wav"
            sf.write(filename, np.stack([altered, altered * 0.7], axis=1), target, subtype="FLOAT")
            sources.append(filename)
        records = []
        for i, source in enumerate(sources):
            audio, sr = sf.read(source, dtype="float32", always_2d=True)
            wave = torch.from_numpy(audio.T.copy())
            with torch.inference_mode():
                embedding = inference({"waveform": wave, "sample_rate": sr})
                mono = af.resample(wave.mean(dim=0, keepdim=True), sr, 16000)
                bank = model.compute_fbank(mono[None]).numpy()
            np.savez(args.output / f"{i}.npz", waveform=mono.numpy().reshape(-1), features=bank, embedding=embedding)
            records.append({"source": str(source.resolve()), "sample": i})
        (args.output / "inputs.json").write_text(json.dumps(records, indent=2), encoding="utf-8")
        print(f"Saved {len(records)} original pyannote reference embeddings")
        return

    import onnxruntime as ort
    from reference_audio import decode, features
    options = ort.SessionOptions()
    options.intra_op_num_threads = 2
    session = ort.InferenceSession(str(args.graph), sess_options=options, providers=["CPUExecutionProvider"])
    results = []
    for record in json.loads((args.output / "inputs.json").read_text(encoding="utf-8")):
        expected = np.load(args.output / f"{record['sample']}.npz")
        waveform = decode(Path(record["source"]).read_bytes())
        bank = features(waveform)
        actual = session.run(None, {"features": bank})[0].reshape(-1)
        baseline = expected["embedding"].reshape(-1)
        cosine = float(np.dot(actual, baseline) / (np.linalg.norm(actual) * np.linalg.norm(baseline)))
        relative = float(np.linalg.norm(actual - baseline) / np.linalg.norm(baseline))
        assert waveform.shape == expected["waveform"].shape
        assert bank.shape == expected["features"].shape
        result = dict(record, cosine=cosine, relative_l2=relative,
            waveform_max_abs=float(np.max(np.abs(waveform - expected["waveform"]))),
            feature_max_abs=float(np.max(np.abs(bank - expected["features"]))))
        results.append(result)
        np.save(args.output / f"{record['sample']}-onnx.npy", actual)
        print(json.dumps(result), flush=True)
    (args.output / "comparison.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    if len(results) < 6 or any(r["cosine"] < 0.99999 or r["relative_l2"] > 0.0005 for r in results):
        raise RuntimeError("Reference encoder parity failed")
    import hashlib
    marker = args.graph.parent / "manifest.json"
    record = json.loads(marker.read_text(encoding="utf-8"))
    assert record["graph_sha256"] == hashlib.sha256(args.graph.read_bytes()).hexdigest()
    record.update(validated=True, validation_samples=len(results),
                  min_cosine=min(r["cosine"] for r in results),
                  max_relative_l2=max(r["relative_l2"] for r in results))
    marker.write_text(json.dumps(record, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
