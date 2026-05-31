# UI Layer

The UI layer presents object state and forwards commands. It should not own business rules.

Current implementation:

- `Src/Web/App.tsx`
- `Src/Web/components/MascotCanvas.tsx`
- `Src/Core/ui`

Planned migration:

- Split `App.tsx` into shell, panels, view models, and bindings.
- Use frontend command/event buses instead of direct scattered Tauri calls.

