# Build Constraint & Idle Trigger Fix Plan

## Purpose

1. Document a project-wide build constraint: modifying a given layer requires rebuilding
   that layer before verification. Currently `cargo build` only rebuilds Rust; frontend
   changes (TSX/CSS) need `npm run build`. This gap caused the preview fix to appear
   non-functional because the frontend dist was never regenerated.

2. Fix the proactive companion idle detection to use dialogue activity instead of mouse
   movement. Currently `last_user_activity_at` is updated on pointer move, which means
   the idle greeting never fires while the user is actively using the computer. The
   intended behavior is that "idle" means the user hasn't spoken to the companion.

3. Fix `save_runtime_config` error propagation — it has the same `.ok()?` silent-failure
   pattern we fixed for `set_skin` in the previous plan.

## Architecture Context

Documents read:
- `Docs/ENGINEERING_GUIDE.md` — plan-before-implement, build/run rules
- `crates/tauri/src/lib.rs` — idle detection loop, `last_user_activity_at`
- `crates/tauri/src/commands/protocol.rs` — dispatch_app_command, dialogue hooks
- `crates/core/src/runtime/settings/config.rs` — save_runtime_config handler

## Current Diagnosis

**Build constraint**: The `cargo build` command only compiles Rust crates. The Tauri
`beforeBuildCommand` (`npm --prefix ../Web run build`) runs only during `cargo build`
inside `crates/tauri/`. Our debugging workflow of `cargo build -p elaina-core` skips
frontend rebuild entirely. There is no documented rule distinguishing which build
command to use for which type of change.

**Idle trigger**: `last_user_activity_at` is set to `Instant::now()` on pointer move
(lib.rs:523). The idle scheduler loop runs periodically and passes `elapsed() / 60`
as `idle_minutes` to the scheduler tick. The `idle_proactive_greeting` job requires
`idle_after_minutes: 30`. With active mouse use, this job never fires.

**save_runtime_config**: Uses `.ok()?` (config.rs:39-46) — identical silent-failure
pattern to `set_skin`. If VFS write or scheduler persist fails, the error is swallowed
and the user sees a misleading "not supported" error.

## Scope

In scope:
- Add build-constraint rule to `ENGINEERING_GUIDE.md`
- Update `last_user_activity_at` in `dispatch_app_command` when a dialogue message is sent
- Fix `save_runtime_config` error propagation (`.ok()?` → explicit `match Result`)

Out of scope:
- Changing the idle threshold (30 minutes)
- Adding a manual idle greeting trigger
- Altering the pointer-based activity tracking (it still serves other purposes)

## Affected Surfaces

| File | Change |
|---|---|
| `elaina-rs/Docs/ENGINEERING_GUIDE.md` | Add build-constraint rule |
| `crates/tauri/src/commands/protocol.rs:97-107` | Update `last_user_activity_at` on dialogue send |
| `crates/core/src/runtime/settings/config.rs:38-51` | Fix `save_runtime_config` error propagation |

## Constraints

- **Layer boundaries**: Activity tracking lives in the Tauri transport layer (protocol.rs);
  scheduler logic lives in core. They communicate via `AppState.last_user_activity_at`.
- **Minimal change**: The `last_user_activity_at` field already exists and is read by the
  idle loop — only the write site changes (pointer move → dialogue send).
  Keep pointer-based tracking for other potential uses (e.g. away-status).
- **Docs language**: All planning docs in English (per ENGINEERING_GUIDE.md rule).

## Implementation Direction

### Step 1: Add build-constraint rule to Engineering Guide

**File**: `elaina-rs/Docs/ENGINEERING_GUIDE.md`

Add a new section under "Core Engineering Rules":

```markdown
## Build Constraints

Every code change requires rebuilding the affected layer before the change can be
verified. The following table defines which build command to use:

| Layer modified | Build command |
|---|---|
| Rust (core, tauri, any `.rs` file) | `cargo build -p elaina-core` (lib only) or `cargo build` in `crates/tauri/` (full app) |
| Frontend (`.tsx`, `.ts`, `.css` in `Web/`) | `npm --prefix elaina-rs/Web run build` |
| Python (`Tool/image/psd/*.py`) | No build needed; run the script directly to verify |
| Both Rust and Frontend | `cargo build` in `crates/tauri/` (triggers `beforeBuildCommand`) |

A full Tauri build (`cargo build` in `crates/tauri/`) runs the `beforeBuildCommand`
defined in `tauri.conf.json` which invokes `npm run build`. When only Rust files
have changed, `cargo build -p elaina-core` is sufficient and much faster (sub-second).

**Verification rule**: After modifying frontend files, always confirm the dist is
up-to-date before reporting that a UI fix does or does not work:
```bash
stat elaina-rs/Web/dist/index.html  # check modification time
```
```

**Verification**: Confirm the rule is readable and unambiguous.

**Commit checkpoint**: verify → commit
- Message: `docs: add build-constraint rule to engineering guide`

---

### Step 2: Change idle trigger from pointer move to dialogue send

**File**: `crates/tauri/src/commands/protocol.rs` (change)
**File**: `crates/tauri/src/lib.rs` (remove pointer-based update)

**2a. Update `last_user_activity_at` on dialogue send** (protocol.rs:97-107):

Add `last_user_activity_at` refresh inside the existing dialogue-success block:
```rust
if matches!(&result, Ok(result) if result.ok) {
    if matches!(
        &command.kind,
        CommandKind::DialogueSendText | CommandKind::DialogueSendAudio
    ) {
        let text = command
            .payload
            .get("text")
            .and_then(serde_json::Value::as_str);
        runtime.record_life_dialogue_interaction(text);

        // Reset idle timer on user dialogue — proactive greetings
        // should fire when the user hasn't spoken, not when the
        // mouse hasn't moved.
        if let Ok(mut state) = app.state::<ManagedAppState>().lock() {
            state.last_user_activity_at = std::time::Instant::now();
        }
    }
}
```

**2b. Remove pointer-based activity update** (lib.rs:521-523):

Remove the `last_user_activity_at` update from the pointer-move handler.
Keep `last_pointer_position` tracking (it serves window-drag purposes).

Before:
```rust
if s.last_pointer_position != current {
    s.last_pointer_position = current;
    s.last_user_activity_at = std::time::Instant::now();
}
```

After:
```rust
if s.last_pointer_position != current {
    s.last_pointer_position = current;
}
```

**Verification**:
- Send a dialogue message → idle timer resets
- Move mouse without sending dialogue → idle timer continues counting
- After 30+ minutes of not sending dialogue, the proactive greeting fires

**Commit checkpoint**: verify → commit
- Message: `feat(tauri): trigger idle detection from dialogue activity not pointer move`

---

### Step 3: Fix `save_runtime_config` error propagation

**File**: `crates/core/src/runtime/settings/config.rs:38-51`

Same pattern as the `set_skin` fix from WARDROBE_SWITCH_FIX plan — replace `.ok()?`
with explicit `match Result`:

Before:
```rust
"save_runtime_config" => {
    let config_value = command.payload.get("config").cloned()?;
    let config: RuntimeConfig = serde_json::from_value(config_value).ok()?;
    save_runtime_config_vfs(&self.vfs_mount, &config).await.ok()?;
    let greeting_job_id = "idle_proactive_greeting";
    if self.scheduler.set_enabled(greeting_job_id, config.companion.proactive_companion).is_none() {
        tracing::warn!("Scheduler job '{}' not found when syncing proactive_companion", greeting_job_id);
    }
    self.persist_scheduler_state().ok()?;
    Some(Ok(serde_json::json!({
        "success": true,
        "proactive_companion": config.companion.proactive_companion,
        "idle_greeting_enabled": config.companion.proactive_companion,
    })))
}
```

After:
```rust
"save_runtime_config" => {
    let config_value = match command.payload.get("config").cloned() {
        Some(v) => v,
        None => return Some(Err(AppError::Parse("missing config in save_runtime_config".into()))),
    };
    let config: RuntimeConfig = match serde_json::from_value(config_value) {
        Ok(c) => c,
        Err(e) => return Some(Err(AppError::Parse(format!("invalid config: {}", e)))),
    };
    if let Err(e) = save_runtime_config_vfs(&self.vfs_mount, &config).await {
        return Some(Err(e));
    }
    let greeting_job_id = "idle_proactive_greeting";
    if self.scheduler.set_enabled(greeting_job_id, config.companion.proactive_companion).is_none() {
        tracing::warn!("Scheduler job '{}' not found when syncing proactive_companion", greeting_job_id);
    }
    if let Err(e) = self.persist_scheduler_state() {
        return Some(Err(e));
    }
    Some(Ok(serde_json::json!({
        "success": true,
        "proactive_companion": config.companion.proactive_companion,
        "idle_greeting_enabled": config.companion.proactive_companion,
    })))
}
```

**Verification**:
```bash
cargo test --lib config::tests  # 5/5 must still pass
cargo build -p elaina-core      # must compile clean
```

**Commit checkpoint**: verify → commit
- Message: `fix(core): preserve error details in save_runtime_config dispatch`

---

### Step 4: Rebuild frontend dist

**File**: No code change — execute build.

```bash
cd elaina-rs/Web && npm run build
```

This ensures all previous TSX fixes (preview defer, hot-switch, cache src_img.png path)
are compiled into the dist that Tauri loads.

**Verification**:
```bash
stat elaina-rs/Web/dist/index.html  # modification time should be after this session
```

**Commit checkpoint**: No commit needed (dist is in .gitignore).

---

### Step 5: Full build and smoke test

```bash
cd elaina-rs/crates/tauri && cargo build --release
```

Launch app and verify:
- [ ] Wardrobe → current skin preview loads immediately
- [ ] Toggle proactive companion → save → send a message → idle timer resets
- [ ] `save_runtime_config` errors now show the real cause instead of "not supported"

**Commit checkpoint**: If issues, return to relevant step; if all pass, plan closed.

---

## Verification Plan

### Static checks
```bash
cargo check -p elaina-core
cargo test --lib config::tests
```

### Runtime verification
| Scenario | Expected | Method |
|---|---|---|
| Modify TSX, build frontend, launch app | UI changes visible | `npm run build` then run app |
| Modify Rust only, skip npm build | App launches with old frontend intact | `cargo build -p elaina-core` |
| Send dialogue after toggle | Idle timer resets | Toggle proactive, send msg, check scheduler |
| Save config with bad data | Error message preserved | Inject invalid config, observe error |

## Rollback / Risks

- **Risk 1**: Removing pointer-based idle update might affect other features that depend
  on `last_user_activity_at`. Mitigation: only the proactive greeting scheduler uses it.
- **Risk 2**: The frontend `npm run build` can be slow (~30s). Acceptable — documented
  as the required workflow for frontend changes.
- **Rollback**: All steps are independent commits; `git revert` per step.

## Result Record

Changed: All 5 steps implemented.
- Step 1: Build-constraint section added to ENGINEERING_GUIDE.md.
- Step 2: Idle trigger changed from pointer move to dialogue send.
- Step 3: `save_runtime_config` error propagation fixed.
- Step 4: Frontend dist rebuilt via `npm run build` (all protocol checks passed).
- Step 5: `cargo build --release` clean (2 pre-existing warnings).

Verified:
- `cargo check` → clean
- `cargo test --lib config::tests` → 5/5 passed
- `npm run build` → built in 1.95s, all gate checks passed
- `cargo build --release` → clean (5m49s)

Problems encountered: None.

Commit: All steps committed.
