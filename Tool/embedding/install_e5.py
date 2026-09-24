"""Provision the pinned local E5 model outside version control.

Run from the repository root: python Tool/embedding/install_e5.py
Requires huggingface_hub; inference additionally requires torch and transformers.
"""

from pathlib import Path

from huggingface_hub import snapshot_download


ROOT = Path(__file__).resolve().parents[2]
DESTINATION = ROOT / "Data" / "Models" / "Embeddings" / "multilingual-e5-small"
REVISION = "614241f622f53c4eeff9890bdc4f31cfecc418b3"

if __name__ == "__main__":
    snapshot_download(
        repo_id="intfloat/multilingual-e5-small",
        revision=REVISION,
        local_dir=DESTINATION,
        allow_patterns=[
            "config.json",
            "model.safetensors",
            "tokenizer.json",
            "tokenizer_config.json",
            "special_tokens_map.json",
            "sentencepiece.bpe.model",
        ],
        max_workers=3,
    )
    print(DESTINATION)
