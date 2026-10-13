# Character Resource Backup

Status: complete (2026-10-14).

## Scope

Preserve the installed Elaina character wardrobe: original PSDs, rendered PNG
layers and depth maps, JSON layout metadata and wardrobe/expression definitions.
Include the Persona, Voice and World/Canon definitions that accompany the
character. Retain the exported render-cache textures used by the wardrobe.
Exclude editor backup files, logs, temporary folders and generated
World/Artifacts diary content. Keep all project-relative paths unchanged.

## Implementation

1. Freeze and hash the selected local files; retain the existing voice-model and
   original-dataset manifest entries and pinned repository revisions.
2. Upload the character snapshot into `Ortensia/Elaina-character-assets`, a
   private Hugging Face dataset repository. Stop on quota/permission failure;
   no paid plan is authorized.
3. Verify every remote size/content hash and restore representative character
   files through the download tool into an isolated destination.
4. Add a `characters` restore group, update restore instructions and this record,
   run script/documentation checks, then commit and push GitHub `main`.

## Compatibility And Verification

Paths derive from the selected resource root; the existing path traversal,
hash verification and overwrite protection apply to the character group.
This task changes backup tooling and documentation, without modifying application
rendering or voice behavior. App/Startup deployment: not applicable.

Verification: local inventory verification, character-group dry run, existing
restore guards, real private-repository restore, and `check:docs`.

## Result Record

- Inventory/local verification: pass; 1,171 character files, 517,999,333 bytes.
- Private repository confirmed; all remote sizes and content hashes verified.
- Character revision pinned; existing voice/data revisions preserved.
- Python compilation, restore-group and overwrite/path guards: pass.
- Real PSD/PNG/JSON/definition/audio restore and local hash verification: pass.
- `npm --prefix elaina-rs/Web run check:docs`: pass.
- Network timeouts and server-busy commits resolved through readback/retries.
- Application/Startup deployment: not applicable; no rendering behavior changed.
- Runtime dependencies, credentials and PostgreSQL remain outside this snapshot;
  a clean-machine application launch has not been verified.
Commit: `Back up Elaina character resources to a private HF repository`.

## External Resource Library Extension (2026-10-14)

Status: complete. Preserve every file in the separately stored Elaina resource
library, including Chinese/Japanese novels and the Parsed_Text tree. Keep paths
relative to that library root in a separate private dataset repository and
manifest, so they cannot overwrite the installed character tree.

1. Freeze file sizes, timestamps and content hashes for the complete library.
2. Upload to `Ortensia/Elaina-resource-library`; verify private visibility and
   every remote size/content hash. No paid storage or local deletion is authorized.
3. Pin the completed revision in `Tool/backup/resource-library-manifest.json`.
   Reuse the existing restore tool with an explicit manifest and library root.
4. Verify the local inventory and representative real restores, run documentation
   checks, record results, then commit and push `main`.

Keep existing voice/data/character revisions unchanged. This extension changes
backup metadata and instructions only; application/Startup deployment is not
applicable. The destination root is caller-selected, without a production drive
letter or user-specific path.

### Extension Result Record

- Complete library inventory: 1,656 files, 1,456,601,295 bytes; local hashes pass.
- Private visibility confirmed; all remote sizes and content hashes match.
- Completed library revision pinned in the separate manifest.
- Existing voice/data/character inventories and pinned revisions are unchanged.
- Explicit-root dry run and Unicode folder layout verification: pass.
- Real restore of Chinese/Japanese EPUBs, PDF and both text language trees: 5/5 pass.
- Documentation link check: 167 links in 33 files pass; diff whitespace check passes.
- No upload failure, paid storage or local original deletion occurred.
- Application/Startup deployment: not applicable; no runtime behavior changed.
- Environment, credentials and database provisioning remain separate; complete
  fresh-machine application startup has not been tested.
Commit: `Preserve the external Elaina resource library in a private HF repository`.
