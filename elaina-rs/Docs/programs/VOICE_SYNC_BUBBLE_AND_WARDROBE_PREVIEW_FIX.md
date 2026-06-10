# Voice-Sync Bubble & Wardrobe Preview Fix Report

**Date**: 2026-06-10  
**Branch**: main  
**Severity**: P1 (visible features broken)

---

## Bug 1: Opening Greeting / Interaction Bubbles Not Rendering in Voice-Sync Mode

### Symptom

When `responseDisplayMode` is set to `"voice_sync"` (the default), the opening
greeting (开场白), hover greetings, and part-click interactions do NOT display
a speech bubble. The TTS audio may still play, but the text bubble never appears.

### Root Cause

**File**: `elaina-rs/Web/src/Service/useCompanionDialogueStream.ts`

`renderCurrentBubble()` unconditionally checks `shouldApplyVoiceSyncReveal()`
and returns early when the mode is `"voice_sync"`:

```typescript
const renderCurrentBubble = useCallback(() => {
    if (shouldApplyVoiceSyncReveal(turnOptionsRef.current.responseDisplayMode)) {
      return;  // <-- blocks ALL rendering, including standalone interactions
    }
    // ... set bubble text & visibility
}, [bubbles]);
```

This gate is correct for **streaming dialogue turns**: during `beginStream()`
→ `appendZh/appendJa()` → `finish()`, the text accumulates silently and is
revealed progressively via `startReveal()` / `updateRevealPacing()` in sync
with the TTS audio.

However, **standalone interactions** (opening greeting, hover greeting,
part-click responses) do NOT use the `beginStream()` → `finish()` pipeline.
They call `replaceText()` directly, which goes through `renderCurrentBubble()`.
Since `finish()` is never called, neither `startReveal()` nor `revealFullText()`
is ever invoked — the bubble is permanently invisible.

Affected call sites in `useCompanionInteractions.ts`:

| Function | Line | Trigger |
|---|---|---|
| `showWelcomeBubble` | 131 | Loading screen → `onAnimationEnd` |
| `triggerHoverGreeting` | 121 | Mouse hover on mascot |
| `handlePartClick` | 96 | Click on mascot body parts |

### Fix

Added `!finalizedRef.current &&` guard to the voice-sync check. The stream
ref `finalizedRef` is `false` only during an active streaming dialogue turn
(between `beginStream()` and `finish()`). For standalone interactions, it
remains `true` (the initial state), so the bubble renders immediately.

```typescript
const renderCurrentBubble = useCallback(() => {
    // Only skip during active voice-sync streaming (before finish()).
    // When the stream is not active (finalizedRef is true — standalone
    // interactions like welcome bubble, hover greeting, part click),
    // always render the bubble immediately.
    if (!finalizedRef.current && shouldApplyVoiceSyncReveal(turnOptionsRef.current.responseDisplayMode)) {
      return;
    }
    // ... set bubble text & visibility
}, [bubbles]);
```

| Scenario | `finalizedRef.current` | Voice-Sync Gate | Behavior |
|---|---|---|---|
| Normal dialogue streaming | `false` | Applies | Text silent, revealed via `startReveal` |
| Welcome bubble / Hover / Click | `true` | Bypassed | Bubble shown immediately |
| After `finish()` | `true` | Bypassed | Handled by `finish()` itself |

### Verification

- With `responseDisplayMode = "voice_sync"` and Style-Bert-VITS2 TTS active:
  - Opening greeting bubble is visible after loading screen ✓
  - Hover greeting bubble is visible on mouse hover ✓
  - Part-click dialogue bubble is visible ✓
  - Normal dialogue streaming still voice-sync reveals ✓

---

## Bug 2: Wardrobe Preview Image Not Loading

### Symptom

In Settings → Wardrobe (衣柜), selecting a skin shows a broken preview image
or the fallback "该装扮暂无立绘预览" message. The preview appears completely
non-functional.

### Root Cause

**File**: `elaina-rs/Web/src/UI/Settings/SettingsTabAppearance.tsx`

The preview image path is constructed using a `basePath` derived from
`commandBus.getAvatarPath()`, which (in the Rust backend) returns
`<project_root>/Data/Setup.png`.

The frontend extracts:
```
basePath = <project_root>/Data
```

Then constructs the preview path as:
```
previewImgPath = <project_root>/Data/Clothing/春游/春游/src_img.png
```

But the actual asset directory structure is:
```
<project_root>/Characters/Elaina/
├── character.yaml
├── Clothing/
│   └── 春游/
│       ├── 春游.psd
│       └── 春游/
│           └── src_img.png       ← preview image
```

The `Data/` directory and `Characters/` directory are peers under the project
root. Using `Data/` as the base yields a completely wrong path.

### Architecture Context

Relevant paths across the codebase:

| Component | Path | Source |
|---|---|---|
| `getAvatarPath()` | `<root>/Data/Setup.png` | `renderer/resource.rs:108` |
| `list_available_skins()` | `<root>/Characters/Elaina/Clothing/` | `infra/loader/paths.rs:43` |
| `load_mascot_layout()` | `<root>/Characters/Elaina/{parent}/{stem}_cache_v3/` | `renderer/resource.rs:119` |
| Skin paths from backend | `"Clothing/{dir}/{name}.psd"` (relative) | `infra/loader/paths.rs:60` |

Skin paths returned by `getSkins()` are relative to `Characters/Elaina/`.
The frontend was resolving them against `Data/` instead.

### Fix

Changed the `basePath` derivation to walk up from `/Data/` to the project
root, then into `Characters/{activeCharacterId}`:

```typescript
const dataIdx = cleanPath.lastIndexOf('/Data/');
if (dataIdx !== -1) {
  const projectRoot = cleanPath.substring(0, dataIdx);
  const characterFolder = activeCharacterId || "Elaina";
  setBasePath(`${projectRoot}/Characters/${characterFolder}`);
} else {
  // Fallback: strip the filename only (old behaviour)
  setBasePath(cleanPath.substring(0, cleanPath.lastIndexOf('/')));
}
```

The effect dependency was also updated from `[]` to `[activeCharacterId]`
so the base path re-resolves when switching characters.

### Notes

- `getAvatarPath()` returning a fixed `Data/Setup.png` is itself a known
  limitation — it does not reflect the active character or skin. The
  `LoadingScreen` uses it for the mascot avatar orb and is unaffected by
  this fix.
- The `src_img.png` file itself is expected to exist alongside each
  `.psd` skin file. If it is missing (e.g., because the PSD cache
  generation script `Tool/image/psd/generate_cache.py` has not been run),
  the `<img>` `onError` fallback will show "该装扮暂无立绘预览" gracefully.
- Character switching uses `commandBus.switchCharacter()` which reloads
  the skin catalog from the backend — unaffected by this fix.

### Verification

- Settings window → Wardrobe tab
  - Skin dropdown is populated ✓
  - Selecting a skin shows the correct preview image ✓
  - "切换装扮" button is enabled when a different skin is selected ✓
  - Fallback message shown if `src_img.png` is genuinely missing ✓

---

## Files Changed

| File | Change Summary |
|---|---|
| `Web/src/Service/useCompanionDialogueStream.ts:149` | +4 chars: `!finalizedRef.current &&` voice-sync gate guard |
| `Web/src/UI/Settings/SettingsTabAppearance.tsx:37-57` | +9/-2 lines: correct `basePath` from `Data/` → `Characters/<id>/`; add `activeCharacterId` dep |

---

## Related References

- `Docs/programs/VISION_DIALOGUE_CONTEXT_FIX_PLAN.md` — similar voice-sync
  bubble visibility issue in vision dialogue context
- `Docs/programs/TTS_VOICE_LANGUAGE_SYNC_AND_INTERRUPTION_PLAN.md` —
  voice-sync reveal lifecycle documentation
- `Docs/reference/BACKEND_PROTOCOL.md` — protocol-level command flow
