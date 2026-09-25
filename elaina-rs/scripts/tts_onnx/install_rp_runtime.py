"""Install an isolated RP package and a complete model into an existing engine."""
import argparse
import hashlib
import json
import shutil
from pathlib import Path


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def install(source, engine, bundle):
    source, engine, bundle = source.resolve(), engine.resolve(), bundle.resolve()
    target = engine / "style_bert_vits2_rp"
    if target.exists():
        raise FileExistsError(f"RP runtime already installed: {target}")
    config = json.loads((bundle / "config.json").read_text(encoding="utf-8"))
    if config["model"].get("n_tones") != 3 or config["data"].get("blank_tone_id") != 2:
        raise ValueError("Expected a complete blank-preserving RP model bundle")
    speakers = config["data"]["spk2id"]
    if len(speakers) != 1:
        raise ValueError("The project role deployment expects one speaker")
    # The project provider passes the catalog family as speaker_name.
    family = next(iter(speakers))
    if Path(family).name != family or any(c in family for c in "\\:/"):
        raise ValueError("Unsafe speaker/family name")
    assets = engine / "model_assets" / family
    if assets.exists():
        raise FileExistsError(f"Role bundle already installed: {assets}")
    weights = list(bundle.glob("*.safetensors"))
    if len(weights) != 1:
        raise ValueError("Select a bundle containing exactly one inference checkpoint")
    files = []
    for original in sorted((source / "style_bert_vits2").rglob("*.py")):
        relative = original.relative_to(source / "style_bert_vits2")
        destination = target / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(original.read_text(encoding="utf-8").replace(
            "style_bert_vits2", "style_bert_vits2_rp"), encoding="utf-8")
        files.append({"file": relative.as_posix(), "source_sha256": digest(original),
                      "installed_sha256": digest(destination)})
    shutil.copy2(source / "LICENSE", target / "LICENSE")
    assets.mkdir()
    bundle_files = {}
    for original in [weights[0], bundle / "config.json", bundle / "style_vectors.npy"]:
        destination = assets / original.name
        shutil.copy2(original, destination)
        assert digest(destination) == digest(original)
        bundle_files[original.name] = digest(destination)
    record = {"schema": 1, "namespace": target.name, "files": files,
              "model": family + "/" + weights[0].stem, "bundle_sha256": bundle_files}
    (engine / "rp-runtime.json").write_text(json.dumps(record, indent=2), encoding="utf-8")
    return record


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source-fork", type=Path, required=True)
    p.add_argument("--engine-root", type=Path, required=True)
    p.add_argument("--bundle", type=Path, required=True)
    a = p.parse_args()
    result = install(a.source_fork, a.engine_root, a.bundle)
    print(json.dumps({"model": result["model"], "files": len(result["files"])}))
