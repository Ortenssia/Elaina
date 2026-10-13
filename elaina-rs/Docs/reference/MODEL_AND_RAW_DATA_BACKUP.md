# Models And Original Dataset Restore

The local asset snapshot lives in two **private** Hugging Face repositories:
`Ortensia/Elaina-models` (the two current Elaina voice models and companions) and
`Ortensia/Elaina-raw-data` (original dataset). Repository-relative paths are
preserved so restoration places each file back under the Elaina resource root.

[The inventory](../../../Tool/backup/assets-manifest.json) records every path,
size and SHA-256. Its `status` must be `verified_uploaded` and both repositories
must have pinned commit revisions before it can download anything. A prepared
inventory alone is not evidence of a completed backup.

The snapshot contains six model/companion files and 51 original dataset files
(2,953,676,416 bytes total). The current model selection is:

- Style-Bert-VITS2: `Elaina_RP_v3_200ep_b16_e200_s21400.safetensors`,
  its `config.json` and `style_vectors.npy`. This is the local
  `runtime.models.tts_primary` selection.
- GPT-SoVITS v2ProPlus: `Elaina_v2ProPlus-e20.ckpt` and
  `Elaina_v2ProPlus_e12_s1836.pth`, with `GPT_SoVITS/configs/tts_infer.yaml`.
  These are the GPT/SoVITS pair in the local custom inference configuration.

Dataset selection is only `Voice/Data/Raw`. Older training checkpoints,
experimental exports, downloadable pretrained bases, ASR and embedding models,
preprocessed datasets, caches, environments and databases are outside this snapshot.

## Restore

Use Python 3.11 or later. Authenticate with an account which can read the private
repositories; put the token in the CLI's hidden prompt, never in the command
arguments or committed files. The restore tool does not save credentials.

Run from the cloned Elaina repository:

```sh
python -m pip install "huggingface_hub>=0.32"
hf auth login
python Tool/backup/restore_hf_assets.py --dry-run
python Tool/backup/restore_hf_assets.py
python Tool/backup/restore_hf_assets.py --verify-only
```

With an older CLI, `huggingface-cli login` uses the same local token cache.
`--group models` or `--group raw_data` restores only that collection.
`--root /path/to/Elaina` selects another resource root. The default derives from
the script location and does not depend on a drive letter or current directory.

Matching local files are skipped after size and hash verification. Different
existing files cause an error; `--overwrite` explicitly enables replacement.
Downloads use pinned commits and must pass size/SHA-256 verification before
atomic replacement. Paths escaping the destination are rejected. `--dry-run`
does not authenticate, download or write files; `--verify-only` checks local
files without network access.

Allow space for the restored files and the download cache under
`.cache/hf-asset-restore`. After successful verification, this dedicated cache
can be removed if its temporary duplicate storage is no longer needed.

## Reproduction Boundaries

This snapshot preserves the current trained voice models and original data bytes.
Provision voice-engine source code, their downloadable pretrained dependencies,
Python environments, PostgreSQL, API credentials and application settings using
the existing project instructions. Original dataset files still need the
project's preprocessing steps before training. Keep the original file rights
and licenses; the private backup does not grant a new redistribution license.

The change and verification record is
[MODELS_AND_RAW_DATA_SYNC_PLAN.md](../programs/MODELS_AND_RAW_DATA_SYNC_PLAN.md).
