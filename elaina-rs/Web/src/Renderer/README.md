# Renderer Layer

Frontend renderers belong here, including mascot, bubble, camera preview, and hit-region renderers.


## Interactive companion surfaces

New DOM controls in the transparent companion window must render through
`InteractiveSurface`. It owns CSS pointer behavior, live native hit rectangles,
visibility/active-state filtering, viewport clipping and unmount cleanup. Use a
stable unique `regionId`. Use `regionSelector` for separated child surfaces so
transparent gaps remain passthrough; descendants need `pointer-events: auto`.
The stage's draggable wrapper already uses this entry. Ordinary opaque managed
windows do not need native-region registration.

`HitRegionRegistry` remains the low-level provider mechanism for specialized
renderers. A raw `pointer-events-auto` class only affects the DOM and does not
make a transparent native window receive clicks. Verify new controls through
the outgoing `window_click_through_update` regions as well as their DOM events.

The background browser check `node scripts/check-offline-journey-ui.mjs` covers
the shared surface and journey controls. Supply Playwright on `NODE_PATH` when
using a bundled dependency runtime. Its Tauri IPC receiver is mocked; it proves
DOM behavior and emitted hit-region payloads, not physical OS pointer delivery.
