# Renderer Layer

The Renderer layer owns visual objects, render state, render layers, and hit regions.

Current implementation:

- `Src/Core/renderer`
- `Src/Web/components/MascotCanvas.tsx`
- `Src/Web/App.tsx` bubble/toolbar/camera rendering sections

Planned migration:

- Move render hit regions into `RenderableObject` models.
- Split mascot rendering, motion, and hit testing into separate renderer objects.

