"""Compare RP text features and deterministic audio across Torch and ONNX."""
import argparse
import json
import os
import sys
import time
from pathlib import Path

import numpy as np
from scipy.io import wavfile

from experiment import TEXTS


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--engine-root", type=Path, required=True)
    p.add_argument("--model", required=True)
    p.add_argument("--backend", choices=("torch", "onnx"), required=True)
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--reference", type=Path)
    a = p.parse_args()
    engine = a.engine_root.resolve()
    sys.path.insert(0, str(engine))
    os.environ.update(HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1",
                      DISABLE_PYOPENJTALK_WORKER="true")
    a.output.mkdir(parents=True, exist_ok=True)
    if a.backend == "torch":
        import torch
        from rp_adapter import prepare_dictionary
        from style_bert_vits2_rp.constants import Languages
        from style_bert_vits2_rp.nlp import bert_models
        from style_bert_vits2_rp.models.infer import get_text
        from style_bert_vits2_rp.tts_model import TTSModel
        torch.set_num_threads(4)
        torch.backends.cuda.matmul.allow_tf32 = False
        torch.backends.cudnn.allow_tf32 = False
        prepare_dictionary(engine)
        bert = str(engine / "bert/deberta-v2-large-japanese-char-wwm")
        bert_models.load_model(Languages.JP, bert)
        bert_models.transfer_model(Languages.JP, "cuda")
        bert_models.load_tokenizer(Languages.JP, bert)
        family, weight = a.model.split("/")
        bundle = engine / "model_assets" / family
        model = TTSModel(bundle / (weight + ".safetensors"), bundle / "config.json",
                         bundle / "style_vectors.npy", "cuda")
        model.load()
        def features(text):
            return [v.detach().cpu().numpy() for v in get_text(
                text, Languages.JP, model.hyper_parameters, "cuda")]
    else:
        from runtime import OnnxVoice
        voice = OnnxVoice(engine, "balanced")
        model = voice.load(a.model)
        from style_bert_vits2_rp.constants import Languages
        from style_bert_vits2_rp.models.infer_onnx import get_text_onnx
        def features(text):
            return get_text_onnx(text, Languages.JP, model.hyper_parameters, voice.providers)
    records = []
    for index, text in enumerate(TEXTS):
        values = features(text)
        np.savez(a.output / f"features-{index}.npz",
                 **dict(zip(("bert", "phones", "tones", "languages"), values)))
        start = time.perf_counter()
        sr, audio = model.infer(text=text, language=Languages.JP, line_split=False,
                               style="Neutral", style_weight=1.2, sdp_ratio=0,
                               noise=0, noise_w=0)
        record = {"text": text, "seconds": time.perf_counter() - start,
                  "frames": len(audio), "sample_rate": sr}
        wavfile.write(a.output / f"{index}.wav", sr, audio)
        if a.reference:
            ref = np.load(a.reference / f"features-{index}.npz")
            record["ids_equal"] = all(np.array_equal(ref[k], v) for k, v in
                zip(("phones", "tones", "languages"), values[1:]))
            record["bert_max_abs_error"] = float(np.max(np.abs(ref["bert"] - values[0])))
            ref_sr, expected = wavfile.read(a.reference / f"{index}.wav")
            record["same_shape"] = ref_sr == sr and expected.shape == audio.shape
            if record["same_shape"]:
                expected, actual = expected.astype(np.float64), audio.astype(np.float64)
                record["correlation"] = float(np.corrcoef(expected, actual)[0, 1])
                record["snr_db"] = float(10 * np.log10(np.sum(expected**2) /
                    max(np.sum((expected - actual)**2), 1e-30)))
        records.append(record)
        print(json.dumps(record, ensure_ascii=False), flush=True)
    (a.output / "parity.json").write_text(json.dumps(records, indent=2), encoding="utf-8")
    if a.backend == "onnx":
        assert "torch" not in sys.modules
    if a.reference:
        assert all(r["ids_equal"] and r["bert_max_abs_error"] < 0.001 and
                   r["same_shape"] and r.get("correlation", 0) > 0.999 and
                   r.get("snr_db", 0) > 35 for r in records), "See parity.json"


if __name__ == "__main__":
    main()
