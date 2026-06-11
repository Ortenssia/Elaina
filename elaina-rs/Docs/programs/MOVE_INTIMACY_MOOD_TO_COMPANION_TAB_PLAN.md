# Move Intimacy & Mood Controls to Companion Tab Plan

## Purpose

Move the intimacy force-set buttons and mood selector from the "Status" tab into the
"Companion" (随心互动) tab. The intimacy/mood controls are interaction-tuning tools,
not system diagnostics — they belong alongside the proactive companion settings.

## Architecture Context

Documents read:
- `Web/src/UI/StatusTab.tsx` — current location of intimacy + mood controls + TTS status
- `Web/src/UI/Settings/SettingsTabCompanion.tsx` — proactive companion tab (target)
- `Web/src/UI/SettingsPanel.tsx` — tab routing and prop wiring
- `Web/src/UI/Settings/settingsNavigation.ts` — tab definitions and chapters

## Current State

**Status tab** contains three sections:
1. Relationship level display (read-only)
2. Current mood display (read-only)
3. TTS service status (diagnostic)
4. Intimacy force-set buttons (4 presets: 10/35/65/90)
5. Mood selector buttons (Normal/Happy/Teasing/Sulking/Proud)

**Companion tab** contains:
1. Proactive companion toggle
2. Roast frequency / style / length (conditionally visible when toggle is on)

## Scope

In scope:
- Move intimacy buttons (section 4) and mood selector (section 5) from StatusTab to
  SettingsTabCompanion
- Keep read-only level/mood display (sections 1-2) and TTS status (section 3) in StatusTab
- Update SettingsPanel wiring
- Update tab subtitle in navigation config

Out of scope:
- Redesigning the Companion tab layout beyond adding the new sections
- Removing or renaming the Status tab
- Changing the TTS status section

## Affected Surfaces

| File | Change |
|---|---|
| `Web/src/UI/StatusTab.tsx` | Remove intimacy buttons and mood selector sections |
| `Web/src/UI/Settings/SettingsTabCompanion.tsx` | Add intimacy + mood controls; accept new props |
| `Web/src/UI/SettingsPanel.tsx` | Pass `levelDesc`, `currentMood`, `intimacy`, `onForceState` to Companion |
| `Web/src/UI/Settings/settingsNavigation.ts` | Update tab subtitles |

## Constraints

- **Layer boundaries**: Pure UI move — no Rust or protocol changes
- **Props contract**: `SettingsTabCompanionProps` adds 4 fields; `StatusTabProps` removes none
  (TTS status still uses levelDesc/intimacy/currentMood for display)
- **Build**: Frontend-only change; `npm run build` after edits

## Implementation Direction

### Step 1: Update SettingsTabCompanion to accept and render intimacy/mood controls

**File**: `Web/src/UI/Settings/SettingsTabCompanion.tsx`

Add new props and render the intimacy/mood sections. Insert them between the proactive
toggle section and the roast config section (after the toggle, before roast details).

New props to add:
```typescript
interface SettingsTabCompanionProps {
  // ... existing props
  levelDesc: string;
  currentMood: string;
  intimacy: number;
  onForceState: (newIntimacy: number | null, newMood: string | null) => void;
}
```

Add two new sections after the proactive toggle (always visible, not gated by toggle):
- Intimacy preset buttons (4 buttons: 10/35/65/90)
- Mood selector (Normal/Happy/Teasing/Sulking/Proud)

Copy the JSX verbatim from StatusTab.tsx sections 4 and 5.

**Verification**: Visual — Companion tab shows intimacy + mood controls.

**Commit checkpoint**: verify → commit
- Message: `feat(ui): add intimacy and mood controls to companion tab`

---

### Step 2: Remove intimacy/mood controls from StatusTab

**File**: `Web/src/UI/StatusTab.tsx`

Remove the two sections (lines 91-126): intimacy buttons and mood selector.
Keep the read-only level/mood/TTS displays intact.

Props unchanged — StatusTab still receives `onForceState` and display fields,
but no longer renders the force-set UI.

**Verification**: Visual — Status tab shows only read-only info + TTS status.

**Commit checkpoint**: verify → commit
- Message: `refactor(ui): remove intimacy and mood controls from status tab`

---

### Step 3: Update SettingsPanel wiring

**File**: `Web/src/UI/SettingsPanel.tsx`

In the `case "companion"` block, pass the new props:
```tsx
case "companion":
  return runtimeConfig ? (
    <SettingsTabCompanion
      settingsTab={settingsTab}
      runtimeConfig={runtimeConfig}
      onUpdateCompanion={actions.onUpdateCompanion}
      onUpdateRoast={actions.onUpdateRoast}
      levelDesc={levelDesc}
      currentMood={currentMood}
      intimacy={intimacy}
      onForceState={actions.onForceState}
    />
  ) : null;
```

**Verification**: Compile check — TypeScript should pass.

**Commit checkpoint**: verify → commit
- Message: `feat(ui): wire intimacy and mood props to companion tab`

---

### Step 4: Update navigation tab subtitles

**File**: `Web/src/UI/Settings/settingsNavigation.ts`

Update the subtitles to reflect the new organization:

```typescript
// Status tab — remove intimacy/mood mention
status: {
  subtitle: "查看语音合成服务运行状态与诊断信息。",
}

// Companion tab — add intimacy/mood mention
companion: {
  subtitle: "调整亲密度、心情，控制她主动感知和吐槽的意愿与频率。",
}
```

**Verification**: Visual — tab subtitles in sidebar reflect the changes.

**Commit checkpoint**: verify → commit
- Message: `docs(ui): update tab subtitles for intimacy/mood relocation`

---

### Step 5: Rebuild frontend and verify

```bash
cd elaina-rs/Web && npm run build
```

Launch app and verify:
- [ ] Companion tab shows intimacy buttons + mood selector
- [ ] Status tab no longer shows intimacy/mood controls
- [ ] Proactive toggle still works
- [ ] Roast settings still appear when toggle is on

**Commit checkpoint**: If issues, return to relevant step; if all pass, plan closed.

---

## Verification Plan

### Static checks
```bash
cd elaina-rs/Web && npx tsc --noEmit  # TypeScript type check
cd elaina-rs/Web && npm run build      # full frontend build with protocol gates
```

### Runtime verification
| Scenario | Expected |
|---|---|
| Open Companion tab | Intimacy buttons + mood selector visible |
| Click intimacy preset | Intimacy updates, mascot mood may change |
| Click mood button | Mood changes, mascot expression updates |
| Open Status tab | Only read-only info + TTS status |
| Toggle proactive companion | Roast settings appear/disappear below intimacy/mood |

## Rollback / Risks

- **Risk**: `StatusTab` still receives `onForceState` prop but no longer renders UI for it.
  Low risk — the prop is still used elsewhere (SettingsPanelAction), just no longer consumed
  by StatusTab's JSX.
- **Rollback**: `git revert` the commits in reverse order.

## Result Record

Changed: Pending implementation.
Verified: Pending implementation.
Problems encountered: Pending implementation.
Remaining risks: Pending implementation.
Commit: Pending implementation.
