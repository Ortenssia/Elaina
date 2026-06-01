# UI Layer

The UI layer presents object state and forwards commands. It should not own business rules.

Current implementation:

- `Web/src/App.tsx`
- `Web/src/components/MascotCanvas.tsx`
- `Web/src/Service/commandBus.ts`
- `Web/src/Service/useSettingsController.ts`
- `Web/src/Service/useSettingsPanelBinding.ts`
- `Web/src/UI/SettingsPanel.tsx`
- `Web/src/UI/Settings/SettingsTabOSConsole.tsx`

## Life OS UI Boundary

The frontend displays Life OS state, but does not generate or resolve Life OS state itself.

Current OS Console surfaces:

- Life state: mood, needs, energy, time context, expression advice.
- Internal monologue: bounded private thought viewer with optional kind filtering.
- Relationship OS: phase, metrics, behavior profile, milestones, key shared memories.
- Life Intents: active intents, queued/suppressed/expired/executed history, priority, TTL, task/plan IDs, and queue policy.

Frontend ownership:

- `CommandBus` defines DTOs and reads `life_state`, `internal_monologue`, and `life_intents` through `runtime.elaina`.
- `useSettingsController` refreshes Life OS snapshots with the rest of the OS Console model.
- `SettingsTabOSConsole` renders Life OS state read-only.

UI rule:

- Do not infer LifeIntent policy or mutate intent state in React. Intent generation, priority competition, TTL expiry, and proactive-mode suppression belong to Rust runtime/service code.

Planned migration:

- Split `App.tsx` into shell, panels, view models, and bindings.
- Use frontend command/event buses instead of direct scattered Tauri calls.
