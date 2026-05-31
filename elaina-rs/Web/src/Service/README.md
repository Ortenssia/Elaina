# Service Layer

Frontend service adapters belong here, including Tauri, audio, camera, and object-runtime adapters.

Protocol rule:

- UI/components call `commandBus` methods.
- `commandBus` is the only frontend file allowed to call Tauri `invoke`.
- `commandBus` may only call the protocol transport command `dispatch_app_command`.
- Run `npm run check:protocol` before changing frontend service boundaries.
