"""Fresh-process cold-load and speech benchmark; never plays generated audio."""
import argparse
import json
import os
import sys
import time
from pathlib import Path

from probe_graph import memory

TEXTS = [
    "こんにちは。今日はいい天気ですね。",
    "私は旅を続けながら、いろいろな町を訪れています。新しい景色を見るたびに、次の出会いが楽しみになります。",
    "こんにちは。今日はいい天気ですね。",
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("backend", choices=["torch", "onnx"])
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--model", default="Elaina/Elaina_e100_s41000")
    parser.add_argument("--deterministic", action="store_true",
                        help="Disable acoustic randomness for cross-runtime waveform comparison")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    engine = args.engine_root.resolve()
    sys.path.insert(0, str(engine))
    os.environ["HF_HUB_OFFLINE"] = "1"
    os.environ["TRANSFORMERS_OFFLINE"] = "1"
    os.environ["DISABLE_PYOPENJTALK_WORKER"] = "true"
    started = time.perf_counter()
    memory("base")
    if args.backend == "onnx":
        from runtime import OnnxVoice
        voice = OnnxVoice(engine)
        model = voice.load(args.model)
    else:
        from style_bert_vits2.constants import Languages
        from style_bert_vits2.nlp import bert_models
        from style_bert_vits2.nlp.japanese.user_dict import update_dict
        from style_bert_vits2.tts_model import TTSModel
        update_dict()
        bert_models.load_model(Languages.JP, device_map="cuda")
        bert_models.load_tokenizer(Languages.JP)
        assets = engine / "model_assets" / args.model.split("/")[0]
        model = TTSModel(engine / "model_assets" / (args.model + ".safetensors"),
                         assets / "config.json", assets / "style_vectors.npy", device="cuda")
        model.load()
    print(json.dumps({"backend": args.backend, "load_seconds": time.perf_counter() - started}), flush=True)
    memory("loaded")
    from scipy.io import wavfile
    import numpy as np
    records = []
    for index, text in enumerate(TEXTS):
        started = time.perf_counter()
        sr, audio = model.infer(text=text, language="JP", line_split=False,
                                style="Neutral", style_weight=1.2,
                                sdp_ratio=0.0 if args.deterministic else 0.2,
                                noise=0.0 if args.deterministic else 0.6,
                                noise_w=0.0 if args.deterministic else 0.8)
        seconds = time.perf_counter() - started
        assert audio.size and np.isfinite(audio).all()
        path = args.output / f"{args.backend}-{index}.wav"
        wavfile.write(path, sr, audio)
        record = {"backend": args.backend, "run": index, "chars": len(text),
                  "seconds": seconds, "audio_seconds": len(audio) / sr,
                  "rms": float(np.sqrt(np.mean((audio.astype(np.float64) / 32768) ** 2))),
                  "sample_rate": sr, "torch_imported": "torch" in sys.modules}
        records.append(record)
        print(json.dumps(record), flush=True)
        memory("inference")
    (args.output / f"{args.backend}-timing.json").write_text(json.dumps(records, indent=2))


if __name__ == "__main__":
    main()
