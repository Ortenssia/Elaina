# Models And Original Dataset Backup

Status: active (2026-10-14).

## Scope

Preserve the local model weights, their immediate configuration/tokenizer
companions and `Voice/Data/Raw` in two private Hugging Face repositories. Keep
the existing repository-relative paths. GitHub `main` stores only the inventory,
download/verification tool and restore instructions. Preprocessed datasets,
acoustic features, caches and Python environments are outside this backup.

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
  Asset upload and final remote verification are still in progress. Keep local
  originals until the inventory becomes `verified_uploaded`.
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
- Remaining: finish uploads, read back all hashes and sizes, pin remote commits.
- Commit: `Add private asset inventory and verified restore tooling`.
