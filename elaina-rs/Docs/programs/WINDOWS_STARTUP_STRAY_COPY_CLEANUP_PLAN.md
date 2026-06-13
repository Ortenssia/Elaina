# Windows Startup Stray Copy Cleanup Plan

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
