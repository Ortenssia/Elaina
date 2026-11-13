# Voice Models, Character Resources And Original Dataset Restore

The local asset snapshot lives in **private** Hugging Face repositories:
`Ortensia/Elaina-models` (the two current Elaina voice models and companions) and
`Ortensia/Elaina-raw-data` (original dataset), and
`Ortensia/Elaina-character-assets` (character resources). Repository-relative paths are
preserved so restoration places each file back under the Elaina resource root.

[The inventory](../../../Tool/backup/assets-manifest.json) records every path,
size and SHA-256. Its `status` must be `verified_uploaded` and the repositories
must have pinned commit revisions before it can download anything. A prepared
inventory alone is not evidence of a completed backup.

The snapshot contains six model/companion files and 51 original dataset files
(2,953,676,416 bytes total). The current model selection is:

- Style-Bert-VITS2: `Elaina_RP_v3_200ep_b16_e200_s21400.safetensors`,
  its `config.json` and `style_vectors.npy`. This is the local
  `runtime.models.tts_primary` selection.
- Historical GPT-SoVITS v2ProPlus snapshot: `Elaina_v2ProPlus-e20.ckpt` and
  `Elaina_v2ProPlus_e12_s1836.pth`, with `GPT_SoVITS/configs/tts_infer.yaml`.
  These are retained as backup evidence only. Active application routing uses
  the V5Dev/V5Turbo series; V5 fine-tuned weights and external engine assets
  must be provisioned separately before activation.

Dataset selection is only `Voice/Data/Raw`. Older training checkpoints,
experimental exports, downloadable pretrained bases, ASR and embedding models,
preprocessed datasets, caches, environments and databases are outside this snapshot.

The character snapshot adds 1,171 files (517,999,333 bytes): installed wardrobe
PSDs, rendered PNG layers/depth maps, JSON layout metadata, expression and
wardrobe definitions, voice references and Persona/Voice/World-Canon definitions.
The exported render-cache textures are included as wardrobe assets. Editor
backups, logs, temporary folders and generated diary artifacts are excluded.
The full inventory combines these with the voice/data snapshot described above.

## External Resource Library

`Ortensia/Elaina-resource-library` is a separate private dataset repository for
the complete external Elaina resource library: 51 EPUBs, one PDF and 1,604 text
files (1,456,601,295 bytes). It preserves the Chinese novel, Japanese novel and
`Parsed_Text` folders, including every original file in those trees.

[The library inventory](../../../Tool/backup/resource-library-manifest.json)
uses paths relative to the library directory, rather than the project root.
Restore it separately with an explicit destination:

```sh
python Tool/backup/restore_hf_assets.py --manifest Tool/backup/resource-library-manifest.json --root /path/to/Resources/Elaina --dry-run
python Tool/backup/restore_hf_assets.py --manifest Tool/backup/resource-library-manifest.json --root /path/to/Resources/Elaina
python Tool/backup/restore_hf_assets.py --manifest Tool/backup/resource-library-manifest.json --root /path/to/Resources/Elaina --verify-only
```

Replace the example root with the intended library directory. The separate
manifest keeps the external source library distinct from installed character
resources. The default project inventory and `--group` selections below do not
include this library. Existing files have the same overwrite and hash protections.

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
`--group models`, `--group raw_data` or `--group characters` restores only that collection.
For everyday use, restore `models` and `characters`; the original training data
is needed when preparing another training run. The default `all` restores all groups.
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

This snapshot preserves the current trained voice models, character resources
and original data bytes.
Provision voice-engine source code, their downloadable pretrained dependencies,
Python environments, PostgreSQL, API credentials and application settings using
the existing project instructions. Original dataset files still need the
project's preprocessing steps before training. Keep the original file rights
and licenses; the private backup does not grant a new redistribution license.

The change and verification record is
[MODELS_AND_RAW_DATA_SYNC_PLAN.md](../programs/MODELS_AND_RAW_DATA_SYNC_PLAN.md).
Character resource verification is recorded in
[CHARACTER_RESOURCES_BACKUP_PLAN.md](../programs/CHARACTER_RESOURCES_BACKUP_PLAN.md).
