# Windows Startup Stray Copy Cleanup Plan

> Archived on 2026-09-24. This record preserves past implementation evidence;
> use [current engineering guidance](../README.md) for active work.

## Status

Completed on 2026-06-13.

## Scope

- Remove the stale `elaina-tauri.exe` and its generated `elaina.log` from the
  current user's Windows shell Startup folder.
- Preserve the governed project deployment directory at `E:\Elaina\Startup`.
- Trace the likely source of the stray copy through repository scripts, Git
  history, Windows startup registration, scheduled tasks, shell history, and
  available agent-session evidence.

## Confirmed Evidence

- The Windows shell Startup folder contains a standalone `elaina-tauri.exe`
  created on 2026-06-11 and last written on 2026-06-11.
- Its SHA-256 does not match the current release build or the governed project
  Startup copy.
- Its adjacent log records bootstrap attempts from `C:\Windows\System32`, which
  caused project-root discovery to fall back to that directory and fail with
  access denied.
- The engineering guide defines the project-root `Startup` directory as the
  deployment target. The repository release script also copies only to that
  project directory.

## Affected Surfaces

- Current-user Windows shell Startup folder.
- Deployment and startup documentation evidence.
- No production source code unless tracing proves an active repository path can
  recreate the stray copy.

## Path And OS Compatibility

- Resolve the Windows shell Startup folder through the platform API; do not
  hard-code a user profile path for deletion.
- Delete only exact, verified files named `elaina-tauri.exe` and `elaina.log`
  from that resolved folder.
- Do not alter the project-root `Startup` directory or unrelated startup
  entries.

## Implementation Steps

1. Record file metadata and hashes before cleanup.
2. Delete the two exact stray files after confirming their resolved parent is
   the current user's Windows shell Startup folder.
3. Inspect repository scripts and Git history for Windows shell Startup copy
   behavior.
4. Inspect current-user startup registration, scheduled tasks, PowerShell
   history, and available local agent-session evidence for the creation window.
5. Verify the stray files remain absent and the governed project Startup copy
   remains intact.

## Verification

- Re-list the Windows shell Startup folder.
- Confirm the governed `E:\Elaina\Startup\elaina-tauri.exe` still exists and its
  hash is unchanged.
- Confirm no repository script or active startup registration points to the
  deleted path.
- Run `node scripts/check-planning-record.mjs` and `git diff --check`.

## Real-Run Plan

- No application launch is required for removing a stale, failing autostart
  copy. Verify filesystem and registration state directly.

## Startup Sync Plan

- Do not synchronize the release build as part of cleanup. The project Startup
  deployment remains separate from Windows login autostart.

## Rollback And Follow-Up Risks

- If an external tool or historical manual command recreates the file, the
  repository may not contain enough evidence to identify its exact origin.
- Adding supported Windows login autostart requires a separate platform-aware
  design with an explicit working directory or `ELAINA_ROOT`.

## Result Record

### Changed

- Deleted the stale `elaina-tauri.exe` and its generated `elaina.log` from the
  current user's Windows shell Startup folder.
- Clarified the authoritative engineering guide: repository-root `Startup`
  deployment must never be confused with the Windows shell login Startup
  folder.

### Root Cause

- Codex session `019eb631-7078-70c2-8f97-f427cbeb6192` resolved
  `[Environment]::GetFolderPath("Startup")` and copied the release executable
  there twice while closing V5 release work:
  - At `2026-06-11T13:08:32Z`, it created the stray file from a release build.
  - At `2026-06-11T13:22:32Z`, it replaced the stray file with the final
    release build.
- The first copy created
  `C:\Users\20476\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\elaina-tauri.exe`.
- The second copy replaced it with the final release artifact whose SHA-256 was
  `47DA42BE159E2537221CBD472AD327F12626F509A85A55A4DFB198D9F972C75F`,
  exactly matching the stray executable inspected before deletion.
- Earlier Claude Code history also contains repeated copies of debug builds to
  the same Windows shell Startup folder under `Elaina.exe`, confirming a
  recurring agent-side interpretation error.
- No repository script, Elaina runtime path, Run/RunOnce registry entry, or
  scheduled task was found that automatically recreates the file.

### Verified

- Windows shell Startup now contains only the unrelated `CCX.lnk` and system
  `desktop.ini`.
- `E:\Elaina\Startup\elaina-tauri.exe` remains present and unchanged with
  SHA-256
  `A29D489F5EBFACB289FB99F94AC27FB9D18947B9780B19F35699ECE7BE47D035`.
- Repository scripts deploy only to the project-root `Startup` directory.
- Run/RunOnce registry inspection found no Elaina entry.
- Scheduled-task inspection found no Elaina task.
- PowerShell history contains only the correct project-root Startup copy.
- `node scripts/check-planning-record.mjs`
- `git diff --check`

### Real-Run Result

- Not applicable. This cleanup removes a stale failing autostart artifact and
  does not change application runtime behavior.

### Startup Sync Result

- Not performed. The governed project-root Startup deployment was intentionally
  left unchanged.

### Problems Encountered

- Broad `git log --all` inspection encountered a broken local Codex checkpoint
  ref, so branch/tag history and direct repository searches were used instead.

### Remaining Risks And Follow-Up

- Historical agent session logs retain commands that targeted the Windows shell
  Startup folder, but they do not execute automatically.
- Any future OS-login autostart feature must define the working directory or
  `ELAINA_ROOT`; a bare executable in the shell Startup folder will otherwise
  resolve runtime data under `C:\Windows\System32`.

### Commit

- `docs(startup): distinguish project deployment from Windows autostart`

## 2026-08-07 Portable Project Launcher Follow-Up

Status: in progress.

Scope:

- Repair `start_elaina.bat`, which currently hard-codes both the social
  connector environment file and release executable to `F:\Elaina` and cannot
  launch the current `E:\Elaina` checkout or any relocated checkout.
- Make project-root discovery deterministic even when the launcher is invoked
  from another working directory.
- Restore the documented `ELAINA_ROOT` override contract. The current runtime
  scans `cwd` ancestors first, so an isolation root is ignored whenever a smoke
  or test starts inside the real checkout and can consequently open live
  configuration and SQLite state.

Affected surfaces:

- `start_elaina.bat`
- `crates/core/src/infra/loader/paths.rs`
- repository `.gitattributes` line-ending policy for Windows batch launchers
- this planning and result record

Path/OS compatibility check:

- Resolve every repository path from `%~dp0`; do not embed a drive letter,
  username, or caller working directory.
- Quote all resolved paths so checkouts containing spaces remain supported.
- Set `ELAINA_ROOT` and the launched process working directory to the script
  directory so runtime root discovery cannot fall back to `System32`.

Implementation steps:

1. Define script-relative environment and executable paths.
2. Fail clearly when the release executable is absent instead of letting
   `start` fail asynchronously.
3. Add a non-launching `--check` mode that validates the same resolved paths.
4. Remove the pre-launch delay whose comment claimed to wait for a window that
   had not yet been started.
5. Enforce CRLF checkout for `.bat` files; LF-only batch input is misparsed by
   Windows `cmd.exe`.
6. Resolve a non-empty `ELAINA_ROOT` before automatic ancestor detection and
   cover the precedence rule through a pure helper rather than mutating process
   environment in parallel tests.

Verification:

- Run `--check` from the repository root.
- Run the same absolute launcher path with the caller working directory set to
  `C:\Windows\System32`.
- Copy the launcher into a temporary path containing spaces with a matching
  dummy release layout and prove `--check` succeeds there.
- Confirm the file contains no `F:\Elaina`, `E:\Elaina`, or user-profile path.
- Run focused project-root tests for override precedence, empty override, and
  automatic marker discovery.
- Run the same root-resolution probe from both the real checkout and a temporary
  working directory; both must choose the explicit isolation root.
- Run `cargo check -p elaina-core`.
- Run `node scripts/check-planning-record.mjs` and `git diff --check`.

Real-run plan:

- Use `--check` for background-silent evidence. Do not open the desktop GUI as
  part of this launcher-only portability repair.

Startup sync plan:

- Not applicable. The launcher change does not rebuild the application or
  change the governed repository-root `Startup/` artifacts.

Rollback/follow-up risks:

- `target\release\elaina-tauri.exe` remains a developer-build location; a
  separately packaged distribution should use its own launcher layout.
- The social connector `.env` remains optional. Check mode must report its
  resolved path without printing secrets or failing solely because it is absent.

### Result

Completed and verified on 2026-08-07.

- `start_elaina.bat` now derives the project root, optional connector
  environment file, release executable, and child working directory from
  `%~dp0`. It contains no drive-letter or user-profile path.
- The launcher now reports a missing release executable synchronously and
  provides `--check` to validate the exact launch paths without opening the GUI.
- Repository batch files are checked out with CRLF through `.gitattributes`.
  This is required because `cmd.exe` misparsed the initially generated LF-only
  launcher by dropping leading characters from commands.
- A non-empty `ELAINA_ROOT` now wins before ancestor auto-detection. Empty or
  absent overrides retain marker-based discovery, and the precedence rules are
  covered by three environment-independent tests.

Verification results:

- `start_elaina.bat --check` passed from the repository root and when invoked
  by absolute path from `C:\Windows\System32`.
- A copied launcher passed `--check` from a temporary project path containing
  spaces with a dummy release executable and no connector `.env`.
- Literal-path scanning found no embedded drive-letter or user-profile path in
  the launcher.
- All three focused project-root resolution tests passed.
- `cargo check -p elaina-core` passed.
- The first full `elaina-core` library run had one unrelated intermittent
  coding-agent worktree assertion failure. The exact test then passed, and a
  clean full rerun passed with 878 tests passed, 0 failed, and 7 ignored.
- All tracked batch launchers report a CRLF working-tree encoding.
- Targeted `rustfmt --check`, the staged planning-record guard, and
  `git diff --cached --check` passed.

Problems encountered:

- The first LF-only launcher revision failed under real `cmd.exe`; converting
  it to CRLF and adding the repository line-ending rule fixed the parser error.
- The planning guard was invoked once while only the launcher had been staged,
  so it correctly rejected the incomplete staged set. The plan and all scoped
  files were staged together before the final guard run.

Remaining risks:

- The GUI itself was intentionally not launched; `--check` supplies the
  background-silent launcher verification requested by this plan.
- A packaged distribution may need a different executable layout than the
  developer `target\release` tree.
- This change proves root-selection precedence in isolation. It does not run a
  destructive full-bootstrap smoke against live configuration or SQLite data.

Startup sync status:

- Not applicable. No application binary or repository-root `Startup/` artifact
  changed in this follow-up.

### Commit

- `fix(startup): make project root resolution portable`
