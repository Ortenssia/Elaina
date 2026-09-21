"""Externalize existing ONNX weights without changing their values or precision.

Run offline with the export environment; this step is intentionally separate
from the inference service. Original exports are preserved.
"""
import argparse
import hashlib
import json
from pathlib import Path


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def externalize(source, destination):
    import onnx

    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists() or destination.with_name(destination.name + ".data").exists():
        raise FileExistsError(f"Refusing to overwrite an existing export: {destination}")
    model = onnx.load(str(source))
    onnx.save_model(
        model, str(destination), save_as_external_data=True,
        all_tensors_to_one_file=True, location=destination.name + ".data",
        size_threshold=1024, convert_attribute=False,
    )
    onnx.checker.check_model(str(destination))
    return {"source_sha256": digest(source), "graph": str(destination)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine-root", type=Path, required=True)
    parser.add_argument("--model", default="Elaina/Elaina_e100_s41000")
    args = parser.parse_args()
    engine = args.engine_root.resolve()
    runtime = engine / "onnx-runtime"
    # The upstream loader requires this historical filename. The graph remains
    # FP32: its filename is not a precision conversion.
    bert = externalize(
        engine / "bert/deberta-v2-large-japanese-char-wwm/model.onnx",
        runtime / "bert/model_fp16.onnx",
    )
    acoustic = externalize(
        engine / "model_assets" / (args.model + ".onnx"),
        runtime / "models" / (args.model + ".onnx"),
    )
    manifest = {"schema": 1, "precision": "float32", "model": args.model,
                "bert": bert, "acoustic": acoustic}
    (runtime / "assets.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(json.dumps(manifest), flush=True)


if __name__ == "__main__":
    main()
