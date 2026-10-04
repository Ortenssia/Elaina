# Debug Build And Deploy Pipeline

Status: implemented; Windows real run pending (2026-09-27)

## Planning record

Scope:
Replace the manual two-step routine ("cargo build -p elaina-tauri", then copy
`target/debug/elaina-tauri.exe` to `Startup/elaina-tauri-debug.exe`) with one
script, and make it the documented pipeline step. The manual copy was easy to
forget (Startup ran a 2026-09-26 binary after a new build) and fails while the
client is running because Windows locks the executable.

Affected surfaces:
- New `elaina-rs/scripts/deploy-debug.ps1` (PowerShell 7 and Windows
  PowerShell 5.1, ASCII only) and double-click wrapper
  `elaina-rs/build_debug.bat` (prefers `pwsh`, falls back to `powershell`).
- `Docs/ENGINEERING_GUIDE.md`: mandatory protocol item 7, default workflow
  step 7, deployment rule.
- `start_elaina.bat` and the retired `build.py` point to the new entry.
- `scripts/test_launch_entrypoints.py`: `DeployDebugTests`.

Pipeline:
1. Frontend: `npm ci` if `Web/node_modules` is missing; `npm --prefix Web run
   build` (all gates) when any frontend input is newer than `Web/dist` (same
   inputs as `crates/tauri/build.rs`).
2. `cargo build -p elaina-tauri` (debug only; release stays explicit).
3. Verify the binary exists and `Web/dist` is not older than its inputs.
4. Windows: stop only processes whose image path is the Startup copy, keep
   the replaced file as `elaina-tauri-debug.previous.exe`, copy via
   `*.new`, rename with retries, verify SHA-256. An identical build is not
   replaced. Other platforms skip the sync unless `-Sync` (the Linux launcher
   runs `target/debug` directly).
5. Relaunch a stopped copy from the Startup folder with its original
   arguments (`--dev-mode` if they cannot be read); `-NoRestart` opts out.

Path/OS compatibility check:
All paths derive from the script location; no user profile or drive paths;
never the OS login Startup folder. Process arguments come from CIM on
Windows and `/proc` elsewhere. `cargo`/`npm` can be overridden through
`ELAINA_CARGO`/`ELAINA_NPM` for unusual setups and fixtures.

Verification:
Background fixtures with fake `cargo`/`npm` and a stand-in client process:
stale-frontend build and deploy, no-op frontend on rerun, backup, running
copy stopped and relaunched with its arguments, `-NoRestart`, cargo failure,
npm failure, stale embedded bundle, non-Windows default. Existing launcher
tests must still pass.

Real-run plan:
User runs `elaina-rs\build_debug.bat` on Windows, with the client running,
and confirms the relaunched client shows the current UI.

Startup sync plan: performed by the script itself.

Rollback/follow-up risks:
Revert the commit; the manual commands remain valid. Stopping the running
Startup client during a deploy is intentional and it is relaunched.

## Result record

Changed: as planned.

Verified (Linux, PowerShell 7.5.3, Python 3):
- `python3 elaina-rs/scripts/test_launch_entrypoints.py`: 10 tests passed,
  including 4 new `DeployDebugTests` (all pipeline cases above) and the
  existing launcher and retired-build tests (the retired-build message keeps
  its asserted commands).
- `deploy-debug.ps1` contains only ASCII (Windows PowerShell 5.1 reads BOM-less
  files as ANSI). `build_debug.bat` uses CRLF, per `.gitattributes`.

Real-run result: pending on Windows. Windows PowerShell 5.1 and the CIM
argument lookup are exercised only there.

Problems encountered:
- A fixture relaunch inherited the test's stdout pipes and blocked the test;
  the fixtures now write output to files. Windows `Start-Process` opens its
  own console, so the product path is unaffected.

Remaining risks/follow-up:
- The deploy stops the Startup copy even if the user is mid-conversation;
  run with `-NoRestart` or close the client first if that matters.

Commit: `build: one-step debug build and Startup deploy script`.
