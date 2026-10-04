# Release Checklist

Steps for cutting product release `X.Y.Z`. The version rules are in
[ENGINEERING_GUIDE.md](./ENGINEERING_GUIDE.md#versioning).

## Before Tagging

1. Close or explicitly defer the milestone's open items in its program and in
   [STATUS.md](./STATUS.md).
2. Set `[workspace.package] version` in `elaina-rs/Cargo.toml`, then the same
   version in `Web/package.json` and the `Web/package-lock.json` root entries.
3. Add a `CHANGELOG.md` entry at the repository root.
4. Run from `elaina-rs/`:

   ```text
   cargo check --workspace
   cargo test -p elaina-core        # repository tests use isolated schemas
   npm --prefix Web run build       # includes check:release-gate and check:docs
   ```

5. Build and deploy with `pwsh -File scripts/deploy-debug.ps1`, then run the
   exact Startup artifact with `--reliability-smoke` and confirm `ok: true`.
   The smoke needs `ELAINA_DATABASE_URL` and `ELAINA_CODE_HARNESS_FIXTURE_ROOT`
   in its environment.
6. Move completed one-off records from `programs/` to `archive/` and update
   [archive/README.md](./archive/README.md) and [STATUS.md](./STATUS.md).
7. Build a release artifact only when the user explicitly asks for one.

## Tag

- Commit `chore(release): X.Y.Z` with the planning record.
- Create the annotated tag: `git tag -a vX.Y.Z -m "Elaina X.Y.Z"`.
- Push the commit and the tag only after the user approves.

## Not Covered By Release Gates

- Visual layout, animation, audible output and live-provider quality are judged
  by the user.
- Linux and macOS packaging are paused; see [STATUS.md](./STATUS.md).
