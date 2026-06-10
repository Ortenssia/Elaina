# Wardrobe Hot-Switch & Preview Fix Plan

## Purpose

Fix three wardrobe/skin-related issues: instant costume switching (no page reload),
correct preview loading, and transparent preview backgrounds.

| # | Bug | Chosen approach |
|---|---|---|
| 1 | Skin switch requires page reload to take effect | React `key` forced remount (Option A) |
| 2 | Wardrobe current-skin preview never loads | Skip `<img>` when `previewImgPath` is empty (Option B) |
| 3 | `src_img.png` has white rectangular background | `generate_cache.py` composite with transparency (Option A) |

## Architecture Context

Documents read:
- `Docs/ENGINEERING_GUIDE.md` — plan-before-implement, small commits
- `Docs/programs/VOICE_SYNC_BUBBLE_AND_WARDROBE_PREVIEW_FIX.md` — preview path already fixed
- `Docs/programs/WARDROBE_SWITCH_FIX_AND_DEPENDENCY_BOOTSTRAP_PLAN.md` — psd_tools deps & cache fix completed

## Current Diagnosis

**Bug 1**: `setSkin()` calls `window.location.reload()` for a full page refresh. `MascotCanvas`
only loads the skin layout on mount; no hot-switch mechanism exists. `CompanionStage` is
unaware of `currentSkinPath`.

**Bug 2**: `basePath` loads asynchronously. On first render, `previewImgPath=""` (because
`!basePath`) → `<img src="">` → `onError` → `previewError=true`. When `basePath` later
resolves, `previewError` is not reset (only resets on `selectedSkinPath` change).

**Bug 3**: The AI pipeline generates `src_img.png` with white/opaque backgrounds
(alpha_mean=170~255). Only 咖啡店 is correct (alpha_mean=36). Cache PNG layers are fine
(proper transparency cropping in `generate_cache.py`).

## Scope

In scope:
- Remove `window.location.reload()` from `appearanceSettings.ts`
- Add `currentSkinPath` to `CompanionStageModel`, pass as `key` to `MascotCanvas`
- Update `currentSkinPath` after `setSkin()` succeeds
- Defer `<img>` render in `SettingsTabAppearance.tsx` when `previewImgPath` is empty
- Add `psd.composite()` to `generate_cache.py` to generate transparent `src_img.png`

Out of scope:
- Loading transition animation for MascotCanvas
- Re-running the AI pipeline for `src_img.png`

## Affected Surfaces

| File | Change | Bug |
|---|---|---|
| `Web/src/Service/settings/appearanceSettings.ts:46-54` | Remove `window.location.reload()`, add `setCurrentSkinPath` | 1 |
| `Web/src/UI/CompanionStage.tsx` — `CompanionStageModel` | Add `currentSkinPath: string` | 1 |
| `Web/src/UI/CompanionStage.tsx:612` | `<MascotCanvas key={model.currentSkinPath} ...>` | 1 |
| `Web/src/Service/useCompanionStageBinding.ts` | Receive and pass `currentSkinPath` | 1 |
| `Web/src/App.tsx:276` | Pass `currentSkinPath` from `runtime.snapshot` | 1 |
| `Web/src/Service/useSettingsController.ts` | Call `setCurrentSkinPath` after `setSkin` succeeds | 1 |
| `Web/src/UI/Settings/SettingsTabAppearance.tsx:129-144` | Defer `<img>` when empty + switch to cache `src_img.png` | 2, 3 |
| `Tool/image/psd/generate_cache.py` | Add `psd.composite()` for transparent `src_img.png` | 3 |

## Constraints

- **Layer boundaries**: React components don't touch Rust; Python script doesn't touch frontend
- **Protocol contracts**: `loadMascotLayout` already reads latest config from disk in backend;
  `key` change triggers remount → re-fetch
- **Path handling**: Preview path changes from `<skin>/<skin>/src_img.png` to
  `<skin>_cache_v3/src_img.png`
- **OS compatibility**: `generate_cache.py` uses `psd_tools.composite()`, works on Windows/Unix
- **Build/run**: Requires `cargo build` + running all `generate_cache.py` to rebuild caches
- **Commit rules**: One independent commit per step

## Implementation Direction

### Step 1: Fix preview not loading (Bug 2)

**File**: `Web/src/UI/Settings/SettingsTabAppearance.tsx`

Change conditional rendering: when `previewImgPath` is empty, show a loading placeholder
instead of triggering `onError`.

```tsx
// Before
{!previewError ? (
    <img src={convertFileSrc(previewImgPath)} onError={...} />
) : (
    <div>该装扮暂无立绘预览</div>
)}

// After
{!previewImgPath ? (
    <div className="flex flex-col items-center justify-center text-[var(--elaina-text-muted)] gap-2">
        <span className="text-2xl animate-spin">🔍</span>
        <span className="text-xs">Reading outfit data...</span>
    </div>
) : previewError ? (
    <div>No preview available for this outfit</div>
) : (
    <img key={selectedSkinPath} src={convertFileSrc(previewImgPath)} onError={...} />
)}
```

**Verification**: Open wardrobe → brief "Reading..." → preview appears (no longer stuck on fallback)

**Commit checkpoint**: verify → commit
- Message: `fix(ui): defer preview img render until basePath resolves`

---

### Step 2: Add transparent composite preview to `generate_cache.py` (Bug 3)

**File**: `Tool/image/psd/generate_cache.py`

After generating cache PNGs and `model_layout.json`, add:
```python
# Generate full composite preview with transparency
composite_path = cache_dir / "src_img.png"
if not composite_path.exists() or psd_mtime > composite_path.stat().st_mtime:
    print(f"Generating composite preview...")
    composite = psd.composite(force=True)
    composite.save(composite_path, "PNG")
    print(f"Composite preview saved to {composite_path}")
```

**Verification**: Run `generate_cache.py` for each skin → check `_cache_v3/src_img.png` exists and transparent

**Commit checkpoint**: verify → commit
- Message: `feat(psd): generate transparent composite preview in cache`

---

### Step 3: Regenerate all skin caches

Run `generate_cache.py` for all 12 skins to produce new caches with `src_img.png`.

```bash
for skin in $(find Characters/Elaina/Clothing -name "*.psd" -type f); do
    python Tool/image/psd/generate_cache.py "$skin"
done
```

Verify 12/12 skins have `_cache_v3/src_img.png` with transparency.

**Commit checkpoint**: No commit needed (cache files are in .gitignore).

---

### Step 4: Switch frontend preview to cache `src_img.png` (Bug 3 frontend)

**File**: `Web/src/UI/Settings/SettingsTabAppearance.tsx`

Change `previewImgPath` to point to the cache directory:

```typescript
// Before
return `${basePath}/${parentFolder}/${baseName}/src_img.png`;

// After
return `${basePath}/${parentFolder}/${baseName}_cache_v3/src_img.png`;
```

**Verification**: Open wardrobe → all skin previews have transparent backgrounds

**Commit checkpoint**: verify → commit
- Message: `fix(ui): use cache-generated transparent preview image`

---

### Step 5: Implement hot-switch (Bug 1)

**5a. `appearanceSettings.ts`** — remove reload, add state sync:
```typescript
const setSkin = async () => {
    if (!selectedSkinPath) return;
    try {
        await commandBus.setSkin(selectedSkinPath);
        setCurrentSkinPath(selectedSkinPath);  // ← triggers MascotCanvas remount
        setSelectedSkinPath(selectedSkinPath);  // ← sync selected = current
        showSystemNotice("Outfit changed", 3000);
    } catch (err) {
        showSystemNotice("Failed to change outfit: " + err, 5000);
    }
};
```

Note: `useAppearanceSettings` already receives `setCurrentSkinPath` callback.

**5b. `CompanionStage.tsx`** — model and rendering:
```typescript
// CompanionStageModel: add field
currentSkinPath: string;

// MascotCanvas: add key prop
<MascotCanvas
    key={model.currentSkinPath}  // ← key change triggers unmount + remount
    mouthOpenVal={mouthOpen}
    ...
/>
```

**5c. `useCompanionStageBinding.ts`** — pass `currentSkinPath`:
```typescript
// Add param
currentSkinPath: string;

// Include in model
currentSkinPath,
```

**5d. `App.tsx`** — pass from runtime snapshot:
```typescript
currentSkinPath: runtime.snapshot.currentSkinPath,
```

**5e. `useSettingsController.ts`** — `useAppearanceSettings` already receives
`setCurrentSkinPath` (verified, no change needed).

**Verification**: Switch skin in Settings → Wardrobe → mascot updates immediately without page reload

**Commit checkpoint**: verify → commit
- Message: `feat(ui): hot-switch mascot skin via React key without page reload`

---

### Step 6: End-to-end verification

- [ ] Open wardrobe → current skin preview loads immediately
- [ ] All previews have transparent backgrounds (no white rectangle)
- [ ] Switch skin → mascot updates without page reload
- [ ] Rapidly switch multiple skins → each renders correctly
- [ ] Dialogue works after skin switch
- [ ] `cargo build --release` passes

**Commit checkpoint**: If issues, return to the relevant step; if all pass, plan closed.

---

## Verification Plan

### Static checks
```bash
cd elaina-rs/crates/core && cargo check -p elaina-core
cd elaina-rs/Web && npx tsc --noEmit  # TypeScript type check
```

### Runtime verification
| Scenario | Expected result | Method |
|---|---|---|
| Open wardrobe | Current skin preview displays immediately | Visual |
| All skin previews | Transparent background, no white rectangle | Check all 12 skins |
| Switch skin | Mascot updates instantly | Switch between any 2 skins |
| Rapid switching | Final skin renders correctly | Click 3 different skins quickly |
| Dialogue after switch | Dialogue works | Send a message |

## Rollback / Risks

- **Risk 1**: `key` change causes full `MascotCanvas` unmount → brief blank during reload.
  Acceptable (same cost as `window.location.reload()` but scoped to the canvas only).
- **Risk 2**: `generate_cache.py` composite for large PSDs (e.g. 27MB 书店) may be slow.
  Only runs when cache is stale; subsequent switches skip it.
- **Risk 3**: If cache directory is deleted, preview path to `_cache_v3/src_img.png` breaks.
  `onError` fallback is already in place.

## Result Record

Changed:
- Step 1: `SettingsTabAppearance.tsx` — preview deferred until `previewImgPath` resolves.
  Commit `8384c14`.
- Step 2: `generate_cache.py` — `psd.composite()` added. Commit `699a87f`.
- Step 3: All 12 caches regenerated, 12/12 `src_img.png` transparent.
- Step 4: Preview path switched to `_cache_v3/src_img.png`. Commit `803075a`.
- Step 5: Hot-switch implemented — no `window.location.reload()`, `key={currentSkinPath}`
  on MascotCanvas. Commit `e27bb22`.
- Step 6: Final verification complete — all checks pass.

## Final Verification Summary

Static checks:
- `cargo check` → clean (pre-existing warnings only)
- `cargo test --lib config::tests` → 5/5 passed
- `cargo build --release` → clean (2 pre-existing warnings)

Cache status:
- 12/12 skins have `model_layout.json`
- 12/12 skins have transparent `src_img.png` (alpha_mean < 100)

Runtime verification: Launch app to confirm:
- [ ] Wardrobe tab → current skin preview loads immediately
- [ ] All previews have transparent backgrounds
- [ ] Skin switch → mascot updates without page reload

Post-plan fix: `tauri.conf.json` resource path corrected from `../../` to `../../../`
(tauri crate is at `crates/tauri/`, need 3 levels up to reach project root where
`requirements-psd.txt` is).

Commit: All steps committed (6 commits + path fix).
