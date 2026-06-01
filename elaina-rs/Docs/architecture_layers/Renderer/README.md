# Renderer Layer

The Renderer layer owns visual objects, render state, render layers, and hit regions.

Current implementation:

- `crates/core/src/renderer`
- `Web/src/components/MascotCanvas.tsx`
- `Web/src/Renderer/RenderObjectSync.ts`
- `Web/src/Service/useToolbarRenderSync.ts`

Current rules:

- Backend renderer state owns hit regions and click-through relevant bounds.
- Frontend renderer hooks synchronize DOM bounds to backend `renderer.*` objects.
- Life OS expression advice can influence presentation, but renderer code must not own emotion, relationship, or LifeIntent state.

Planned migration:

- Move render hit regions into `RenderableObject` models.
- Split mascot rendering, motion, and hit testing into separate renderer objects.
