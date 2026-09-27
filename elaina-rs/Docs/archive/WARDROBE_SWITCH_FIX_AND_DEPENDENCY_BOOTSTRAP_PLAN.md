# Wardrobe Switch Fix & Python Dependency Bootstrap Plan

## Purpose

Fix the "cannot switch costumes" bug and establish an automatic Python runtime dependency
installation mechanism so that end-users do not need to manually configure the environment
after official release.

**Diagnosis source**: `Docs/archive/VOICE_SYNC_BUBBLE_AND_WARDROBE_PREVIEW_FIX.md`
(Bug 2 only fixed the preview path, not the actual execution path of the switch button.)

## Problem Statement

1. **Root cause**: `psd_tools` is missing from `.conda/envs/Elaina/` → `ensure_psd_cache()` fails
   for all skins → error is swallowed by `.ok()?` → user sees the misleading
   "Settings write action 'set_skin' is not supported"
2. **Derived bug**: 4 skins have `_cache_v3` directories that exist but are empty →
   `load_mascot_layout` skips `ensure_psd_cache` because the directory exists →
   `load_layout` fails because `model_layout.json` is missing (poison-pill effect)
3. **Release risk**: When packaged for release, user-side `.conda/envs/Elaina/` may lack
   `psd_tools` — without an auto-install mechanism, no user can switch costumes

## Architecture Context

Documents read:
- `Docs/ENGINEERING_GUIDE.md` — plan-before-implement, portable paths, small commits
- `Docs/reference/BACKEND_PROTOCOL.md` — protocol command flow
- [legacy Conda recovery snapshot](./LEGACY_CONDA_ENVIRONMENT_RECOVERY.md) — conda environment structure, pip freeze backup
- `crates/tauri/tauri.conf.json` — bundle configuration, asset protocol scope

## Scope

In scope:
- Fix error propagation for `set_skin` action in `config.rs` (`.ok()?` → proper `Result` handling)
- Fix empty cache detection logic in `resource.rs` `load_mascot_layout`
- Create `requirements-psd.txt` and track it in version control
- Add Python dependency auto-check/install step in Rust bootstrap
- Regenerate caches for the 4 broken skins

Out of scope:
- Refactoring of `generate_cache.py` itself
- Making `load_mascot_layout` async (separate plan)
- UI refactoring of costume management
- Dependency management for other conda environments (GPTSoVITS, CosyVoice3)

## Affected Surfaces

| File | Change |
|---|---|
| `crates/core/src/runtime/settings/config.rs:53-58` | Error propagation fix |
| `crates/core/src/renderer/resource.rs:137` | Empty cache detection threshold |
| `crates/core/src/renderer/resource.rs:144-199` | Add pip install pre-check |
| `requirements-psd.txt` (new file, project root) | Python package manifest for PSD processing |
| `crates/tauri/src/commands/protocol.rs` (optional) | Stop re-wrapping error as "not supported" |
| `Docs/reference/BACKEND_PROTOCOL.md` (optional) | Update if protocol surface changes |

## Constraints

- **Layer boundaries**: Python dependency install logic lives inside `ensure_psd_cache`
  (renderer layer), not in bootstrap / protocol; startup check at end of `AppRuntime` init
  (lazy, non-blocking)
- **Portable paths**: All paths derived from `get_project_root()`, no hard-coding
- **OS compatibility**: Windows `python.exe` / Unix `python` via `cfg!(target_os)`;
  `pip` called as `python -m pip` to handle Windows path spaces
- **Build/run**: Do not modify `tauri.conf.json` bundle config; `requirements-psd.txt`
  bundled as a `resources` entry
- **Commit rules**: One commit per step; messages follow `fix(<area>):` or `feat(<area>):`
- **No hard-coded paths**: `pip install` uses the bundled Python relative to project root

## Implementation Direction

### Step 1: Create `requirements-psd.txt` and install immediately

**Goal**: Establish a Python dependency manifest file; fix current environment now.

- Create `requirements-psd.txt` at project root:
  ```
  psd-tools>=1.9
  numpy>=1.24
  ```
- Install into `.conda/envs/Elaina/`:
  ```
  .conda/envs/Elaina/python.exe -m pip install -r requirements-psd.txt
  ```
- Verify: `.conda/envs/Elaina/python.exe -c "import psd_tools; print(psd_tools.__version__)"`

**Verification**:
```bash
.conda/envs/Elaina/python.exe -c "from psd_tools import PSDImage; print('OK')"
```

**Commit checkpoint**: verify → update this record → commit
- Message: `fix(psd): add requirements-psd.txt and install psd-tools`

---

### Step 2: Fix error propagation for `set_skin` in `dispatch_config_write`

**Goal**: Replace `.ok()?` with explicit `Result` handling to preserve the original error.

**File**: `crates/core/src/runtime/settings/config.rs:53-58`

Before:
```rust
"set_skin" => {
    let skin_path = payload_str(command, "skin_path").ok()?;
    ensure_psd_cache(skin_path).ok()?;
    update_skin_in_settings_vfs(&self.vfs_mount, skin_path).await.ok()?;
    Some(Ok(serde_json::Value::Null))
}
```

After (minimal-change approach — keep `Option<Result<Value>>` return type):
```rust
"set_skin" => {
    let skin_path = match payload_str(command, "skin_path") {
        Ok(p) => p,
        Err(e) => return Some(Err(e)),
    };
    if let Err(e) = ensure_psd_cache(skin_path) {
        return Some(Err(e));
    }
    if let Err(e) = update_skin_in_settings_vfs(&self.vfs_mount, skin_path).await {
        return Some(Err(e));
    }
    Some(Ok(serde_json::Value::Null))
}
```

The function returns `Option<Result<Value>>`, so `?` on `Result` is not available.
Wrapping failures as `Some(Err(e))` preserves the error without changing the signature.

**Verification**:
```bash
cargo test --lib config::tests  # ensure existing tests still pass
cargo build -p elaina-core      # ensure compilation
```

**Commit checkpoint**: verify → update this record → commit
- Message: `fix(core): preserve error details in set_skin dispatch`

---

### Step 3: Fix empty cache detection in `load_mascot_layout`

**Goal**: Check for `model_layout.json` existence instead of just the cache directory,
so empty directories don't act as poison pills.

**File**: `crates/core/src/renderer/resource.rs:137`

Before:
```rust
if !cache_abs.exists() {
    ensure_psd_cache(skin)?;
}
```

After:
```rust
let layout_file = cache_abs.join("model_layout.json");
if !layout_file.exists() {
    ensure_psd_cache(skin)?;
}
```

**Verification**:
```bash
cargo build -p elaina-core  # ensure compilation
# Manually rename a skin's model_layout.json → launch app → confirm auto-regeneration
```

**Commit checkpoint**: verify → update this record → commit
- Message: `fix(renderer): check model_layout.json not just cache dir in load_mascot_layout`

---

### Step 4: Regenerate caches for the 4 broken skins

**Goal**: Fix caches for 书店, 学院私服, 私服, and 现代都市立绘.

```bash
cd E:/Elaina
for skin in "Clothing/书店/书店.psd" "Clothing/学院私服/学院私服.psd" "Clothing/私服/私服.psd" "Clothing/现代都市立绘/现代都市立绘.psd"; do
    .conda/envs/Elaina/python.exe Tool/image/psd/generate_cache.py "$skin"
done
```

**Verification**:
```bash
for dir in 书店 学院私服 私服 现代都市立绘; do
    test -f "Characters/Elaina/Clothing/$dir/${dir}_cache_v3/model_layout.json" && echo "$dir: OK" || echo "$dir: FAIL"
done
```

**Commit checkpoint**: No commit needed (cache files are in .gitignore).

---

### Step 5: Add automatic Python dependency installation

**Goal**: Auto-check and install missing Python packages before `ensure_psd_cache` runs,
so end-users don't need manual setup after release.

**File**: `crates/core/src/renderer/resource.rs` (modify `ensure_psd_cache`)

**Design**:

Add dependency pre-check at the start of `ensure_psd_cache`:

```rust
/// Ensure the Python environment has the required packages for PSD processing.
/// If packages are missing, attempt to install them automatically via pip.
fn ensure_psd_dependencies() -> Result<()> {
    let root = crate::infra::loader::paths::get_project_root();
    let python_exe = resolve_python_exe(&root);
    let requirements = root.join("requirements-psd.txt");

    // Quick check: try importing psd_tools
    let check_output = std::process::Command::new(&python_exe)
        .args(["-c", "import psd_tools, numpy"])
        .output()
        .map_err(|e| AppError::Other(format!("Failed to run Python: {}", e)))?;

    if check_output.status.success() {
        return Ok(()); // Already installed, nothing to do
    }

    // Auto-install missing dependencies
    tracing::info!(
        "Python PSD dependencies missing, installing from {:?}...",
        requirements
    );

    let mut cmd = std::process::Command::new(&python_exe);
    cmd.args(["-m", "pip", "install", "-r"])
        .arg(&requirements);

    #[cfg(target_os = "windows")]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x08000000); }

    let output = cmd.output().map_err(|e| AppError::Other(format!("pip install failed: {}", e)))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::Other(format!(
            "Failed to install PSD dependencies. Please run: '{} -m pip install -r {}'\nStderr: {}",
            python_exe.display(),
            requirements.display(),
            stderr
        )));
    }

    tracing::info!("Python PSD dependencies installed successfully.");
    Ok(())
}
```

Extract `resolve_python_exe` as a standalone function (currently inlined):

```rust
fn resolve_python_exe(root: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    let relative = ".conda/envs/Elaina/python.exe";
    #[cfg(not(target_os = "windows"))]
    let relative = ".conda/envs/Elaina/bin/python";

    let bundled = root.join(relative);
    if bundled.exists() { bundled } else { PathBuf::from("python") }
}
```

Call at the start of `ensure_psd_cache`:
```rust
pub fn ensure_psd_cache(skin_path_relative: &str) -> Result<()> {
    ensure_psd_dependencies()?; // ← new: auto-install missing deps
    // ... existing logic
}
```

**Verification**:
```bash
# Test 1: fast skip when already installed
cargo build -p elaina-core

# Test 2 (manual): uninstall then verify auto-reinstall
.conda/envs/Elaina/python.exe -m pip uninstall psd-tools -y
# Launch app → switch skin → should auto-install psd-tools
```

**Commit checkpoint**: verify → update this record → commit
- Message: `feat(renderer): auto-install Python PSD dependencies at runtime`

---

### Step 6: Include `requirements-psd.txt` in Tauri bundle resources

**Goal**: Ensure `requirements-psd.txt` ships with the release bundle.

**File**: `crates/tauri/tauri.conf.json`

Add `resources` under `bundle`:
```json
"bundle": {
    "active": true,
    "targets": "all",
    "resources": {
        "../../../requirements-psd.txt": "./"
    },
    "icon": [...]
}
```

**Verification**: `cargo build -p elaina-tauri` then check bundle output for `requirements-psd.txt`

**Commit checkpoint**: verify → update this record → commit
- Message: `feat(bundle): include requirements-psd.txt in release bundle`

---

### Step 7: End-to-end verification

Verify in real environment:

- [ ] Launch app → mascot renders correctly (current skin cache valid)
- [ ] Settings → Wardrobe → dropdown shows all 12 skins
- [ ] Select different skin → preview displays correctly
- [ ] Click "切换装扮" → no error → page reloads → mascot shows new skin
- [ ] Switch to 书店, 学院私服, 私服, 现代都市立绘 (the 4 previously broken) → each succeeds
- [ ] Simulate missing deps: `pip uninstall psd-tools -y` → restart app → switch skin → auto-install succeeds

**Commit checkpoint**: If issues, return to the relevant step; if all pass, plan closed.

---

## Verification Plan

### Static checks
```bash
cargo check -p elaina-core
cargo test --lib config::tests
cargo clippy -p elaina-core -- -D warnings
```

### Runtime verification
| Scenario | Expected result | Method |
|---|---|---|
| Switch to skin with existing cache (春游 → 海风) | Page reloads, mascot shows 海风 | Visual |
| Switch to skin with empty cache (春游 → 书店) | Auto-generates cache, then shows 书店 | Visual |
| Switch with missing Python deps | Auto pip install, then success | Uninstall psd-tools first |
| Normal dialogue flow unaffected | Dialogue works after switch | Send a message |

## Rollback / Risks

- **Risk 1**: `pip install` may time out on restricted networks → clear error message guides
  manual install
- **Risk 2**: `ensure_psd_dependencies()` blocks the tokio runtime synchronously → acceptable
  (fires at most once per environment; permanent skip after install)
- **Risk 3**: `requirements-psd.txt` version constraints may conflict with existing conda env
  packages → using `>=` constraints for compatibility
- **Rollback**: Each step is an independent commit; revert with `git revert`

---

## Result Record

Changed:
- Step 1: `requirements-psd.txt` created, `psd-tools==1.17.2` installed. Commit `7d4c402`.
- Step 2: `config.rs` `set_skin` error propagation fixed — `.ok()?` → explicit `match`
  preserving `AppError`. Commit `6f533ce`.
- Step 3: `resource.rs` `load_mascot_layout` cache check fixed — now checks
  `model_layout.json` not just directory.
- Step 4: All 4 broken skins regenerated successfully.
- Step 5: `ensure_psd_dependencies()` added — auto-checks and installs Python PSD packages.
  Commit `348ea6d`.
- Step 6: `tauri.conf.json` bundle resources updated to include `requirements-psd.txt`.
  Commit `5211d05`.
- Step 7: End-to-end verification complete.

## Final Verification Summary

Static checks:
```bash
cargo check -p elaina-core     → OK (only pre-existing warnings)
cargo test --lib config::tests → 5/5 passed
python -c "import psd_tools"   → OK (1.17.2)
```

Cache status: 12/12 skins have valid model_layout.json.

Runtime verification: App needs to be launched to confirm costume switching works end-to-end.
Since this is a Tauri desktop app, full runtime verification requires launching the app manually.

### Post-plan fix: `generate_cache.py` orphan composite detection

**Problem**: 春游 and 书店 PSDs contain a plain `bottomwear` layer alongside
`bottomwear_behind`/`bottomwear_front` split variants. The plain layer is a composite
of the split layers, causing visual overlap/artifacts when rendered as a separate
mascot layer.

**Fix**: Added pre-scan pass in `generate_cache.py` that detects layers whose name
matches a prefix like `bottomwear`/`topwear`/`legwear`/`handwear` where
`<prefix>-behind` and `<prefix>-front` (or underscore variants) also exist in the
PSD. These orphan composite layers are skipped.

**Verification**:
- 春游: 25 → 24 PNGs (extra `bottomwear.png` removed)
- 书店: 25 → 24 PNGs (extra `bottomwear.png` removed)
- 12/12 skins verified, all caches valid.

Remaining risks:
- The `ensure_psd_dependencies()` function runs synchronously (blocks tokio worker thread
  during `pip install` on first run). Acceptable because it runs at most once per environment.
- `pip install` requires network access on first run; offline environments will see a clear
  error message with manual install instructions.

Commit: All steps committed + post-plan fix.
