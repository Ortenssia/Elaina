# Models And Original Dataset Backup

Status: complete (2026-10-14).

## Scope

Preserve only the currently selected Elaina Style-Bert-VITS2 voice model, the
GPT-SoVITS v2ProPlus snapshot that was configured at backup time, their required
configuration/style vectors and `Voice/Data/Raw` in two private repositories. Keep
the existing repository-relative paths. GitHub `main` stores only the inventory,
download/verification tool and restore instructions. Preprocessed datasets,
acoustic features, caches, pretrained base models, ASR/embedding models, older
training checkpoints, experiment exports and Python environments are excluded.

## Execution

1. Freeze an explicit asset inventory and calculate SHA-256 for each file.
2. Prepare a portable restore tool which verifies hashes, pins remote revisions
   and refuses to overwrite different local files unless explicitly requested.
3. Authenticate using the user's existing Hugging Face account; create private
   model/dataset repositories and upload the inventory without splitting files.
4. Read back remote sizes and hashes, publish the verified repository revisions
   in the inventory, run the restore-tool and documentation checks, then commit
   and push the task changes to GitHub `main`.

## Constraints And Remaining Work

- Authentication succeeded as `Ortensia`; both private repositories exist.
  All selected voice-model and original-data assets were uploaded and remotely
  verified. The inventory is `verified_uploaded`, with both revisions pinned.
- Require private repositories and stop on quota or permission errors. This
  task does not authorize a subscription or other paid storage purchase.
- Restore paths derive from the repository root or an explicit destination;
  reject escaping paths and avoid following destination links outside it.
- Application/Startup deployment: not applicable (backup tooling only).

## Verification Record

- SHA-256 inventory complete; `--verify-only`: pass for all selected local files.
- `--dry-run` and restore guard/download checks: pass.
- `npm --prefix elaina-rs/Web run check:docs`: pass.
- No application runtime/build changes; Startup sync: not applicable.
- Xet upload timed out; switched to the installed requests-based HTTPS/LFS SDK.
- Scope corrected to the user's two current voice models using local settings
  and GPT-SoVITS's custom inference configuration; original datasets unchanged.
- Remote readback: pass for all six current voice-model/companion files and all
  51 original dataset files; both private repository revisions are pinned.
- Out-of-scope embedding probe removed from the active model repository tree.
- Real private-repository restore and subsequent local verification: pass.
- Final snapshot has only the intended assets; private status confirmed.
- GitHub `main` push and remote commit readback: pass.
- Remaining work: none for this snapshot.
- Commit: `Preserve current Elaina voice models and original datasets`.
