"""Export the exact pretrained style encoder's ResNet, with dynamic duration."""
import argparse
import hashlib
import json
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkpoint", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    import torch
    import onnx
    from pyannote.audio.models.embedding.wespeaker import WeSpeakerResNet34

    torch.set_num_threads(2)
    model = WeSpeakerResNet34.load_from_checkpoint(str(args.checkpoint), weights_only=False).eval().cpu()
    args.output.mkdir(parents=True, exist_ok=True)
    graph = args.output / "wespeaker.onnx"
    if graph.exists():
        raise FileExistsError(graph)

    class Embedding(torch.nn.Module):
        def __init__(self):
            super().__init__()
            self.resnet = model.resnet

        def forward(self, features):
            return self.resnet(features)[1]

    with torch.inference_mode():
        torch.onnx.export(Embedding().eval(), torch.zeros(1, 200, 80), str(graph),
            input_names=["features"], output_names=["embedding"], opset_version=17,
            dynamic_axes={"features": {1: "frames"}}, dynamo=False)
    onnx.checker.check_model(str(graph))
    record = {"schema": 1, "model": "pyannote/wespeaker-voxceleb-resnet34-LM",
              "checkpoint_sha256": hashlib.sha256(args.checkpoint.read_bytes()).hexdigest(),
              "graph_sha256": hashlib.sha256(graph.read_bytes()).hexdigest(),
              "sample_rate": model.hparams.sample_rate, "dimension": model.dimension,
              "frontend": dict(model.hparams), "validated": False}
    (args.output / "manifest.json").write_text(json.dumps(record, indent=2, default=str), encoding="utf-8")
    print(json.dumps(record, default=str), flush=True)


if __name__ == "__main__":
    main()
