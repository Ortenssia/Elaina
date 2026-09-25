"""Export an installed RP checkpoint without changing its trained vocabulary."""
import argparse
import json
import os
import sys
from pathlib import Path

from prepare_assets import digest, externalize


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--engine-root", type=Path, required=True)
    p.add_argument("--model", required=True)
    p.add_argument("--output", type=Path, required=True)
    a = p.parse_args()
    from export_model import model_source
    engine = a.engine_root.resolve()
    source = model_source(engine, a.model)
    a.output.mkdir(parents=True, exist_ok=True)
    graph = a.output / (source.stem + ".onnx")
    if graph.exists():
        raise FileExistsError(graph)
    sys.path.insert(0, str(engine))
    os.environ.update(HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1",
                      DISABLE_PYOPENJTALK_WORKER="true")
    import numpy as np
    import onnx
    import torch
    from style_bert_vits2_rp.constants import Languages
    from style_bert_vits2_rp.nlp import bert_models
    from style_bert_vits2_rp.models.infer import get_text
    from style_bert_vits2_rp.tts_model import TTSModel

    torch.set_num_threads(4)
    torch.manual_seed(42)
    bert_path = str(engine / "bert/deberta-v2-large-japanese-char-wwm")
    bert_models.load_model(Languages.JP, bert_path)
    bert_models.load_tokenizer(Languages.JP, bert_path)
    model = TTSModel(source, source.parent / "config.json",
                     source.parent / "style_vectors.npy", "cpu")
    model.load()
    hps = model.hyper_parameters
    assert hps.model.n_tones == 3 and hps.data.blank_tone_id == 2
    bert, phones, tones, languages = get_text(
        "今日はいい天気ですね。", Languages.JP, hps, "cpu")
    inputs = (phones[None], torch.tensor([len(phones)]), torch.tensor([0]),
              tones[None], languages[None], bert[None],
              torch.from_numpy(model.get_style_vector(0))[None],
              torch.tensor(1.0), torch.tensor(0.2), torch.tensor(0.6), torch.tensor(0.8))
    names = ["x_tst", "x_tst_lengths", "sid", "tones", "language", "bert",
             "style_vec", "length_scale", "sdp_ratio", "noise_scale", "noise_scale_w"]

    class Acoustic(torch.nn.Module):
        def __init__(self, network):
            super().__init__()
            self.network = network

        def forward(self, x, lengths, sid, tones, language, bert, style,
                    length_scale, sdp_ratio, noise_scale, noise_scale_w):
            return self.network.infer(x, lengths, sid, tones, language, bert, style,
                length_scale=length_scale, sdp_ratio=sdp_ratio,
                noise_scale=noise_scale, noise_scale_w=noise_scale_w)[0]

    # Keep the established node names usable by the project FP32 graph recipes.
    network = model.net_g
    original_forward = network.forward
    wrapper = Acoustic(network)
    network.forward = lambda *args: wrapper.forward(*args)
    raw = a.output / (source.stem + ".raw.onnx")
    dynamic = {name: {0: "batch_size", 1: "phonemes"}
               for name in ("x_tst", "tones", "language")}
    dynamic.update(x_tst_lengths={0: "batch_size"}, sid={0: "batch_size"},
                   bert={0: "batch_size", 2: "phonemes"}, style_vec={0: "batch_size"},
                   output={0: "batch_size", 2: "samples"})
    try:
        with torch.inference_mode():
            torch.onnx.export(network, inputs, str(raw), input_names=names,
                output_names=["output"], dynamic_axes=dynamic, opset_version=17,
                dynamo=False)
    finally:
        network.forward = original_forward
    np.savez(a.output / "export-inputs.npz", **{
        name: value.detach().cpu().numpy() for name, value in zip(names, inputs)})
    # onnxsim 0.7.3 changed this model's duration predictions while reporting
    # success. Preserve the traced graph; validate explicit rewrites separately.
    onnx.checker.check_model(str(raw))
    externalize(raw, graph)
    record = {"schema": 1, "model": a.model, "source_sha256": digest(source),
              "graph_sha256": digest(graph),
              "data_sha256": digest(graph.with_name(graph.name + ".data")),
              "precision": "float32", "symbols": 53, "tones": 3, "blank_tone_id": 2,
              "simplified": False}
    (a.output / "export.json").write_text(json.dumps(record, indent=2), encoding="utf-8")
    print(json.dumps(record), flush=True)


if __name__ == "__main__":
    main()
