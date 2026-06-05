# V4 Roadmap

Target: `elaina-personal-role-os-v4.4`

Baseline: `object-architecture-v3.3.0`

Current release gate: `object-architecture-v4.4.0`

## Positioning

v3.3 closes the daily companion OS baseline: object protocol routing, proactive companionship, diagnostics, release evidence, and the v3 release gate are all present.

v4.0 should not be another broad refactor. It should promote Elaina from a mature local companion OS into a companion platform:

- Stable protocol contracts that extensions can rely on.
- Runtime-bound plugins that can add objects, capabilities, and providers.
- Structured semantic events for dialogue, memory, expression, and voice consumers.
- Explainable long-term memory and lore injection.
- Controlled autonomous action with approval, audit, and recovery.
- Install, update, backup, restore, and migration flows suitable for non-developer use.

## Current Runtime Gate

`runtime.elaina` now exposes `settings_read { scope: "v4_release_gate" }` and `settings_write { action: "write_v4_release_evidence" }`.

This gate records the v4.0 release surface and keeps the release train honest by tying each platform requirement to runtime evidence:

- Present: v4 release evidence surface, v1.0 candidate protocol documentation, sidecar plugin runtime evidence path, v3 readiness/release evidence reuse.
- Present after conversation 2: schema-gated semantic event manifest for `MessageRawReceived`, `ReplyParsed`, `WorldInfoInjected`, `ActionExtracted`, and `VoiceTextReady`.
- Present after conversation 3: runtime protocol version `elaina.backend.v1.0`, memory/lore explainability surface, autonomous approval center surface, and distribution backup/restore evidence loop.

## Version Runway

### v3.4: Clean Baseline

Goal: make v3.3 reproducible, portable, and warning-clean enough to serve as the v4 runway.

Deliverables:

- Remove low-risk compiler/test warnings.
- Remove machine-specific path fallbacks from runtime path resolution.
- Add a readiness smoke path that records `settings_read { scope: "readiness_gate" }` evidence from a running app.
- Expose `npm run smoke:readiness` as the standard local evidence command.
- Document v3.4 to v4.0 as the active roadmap.
- Keep release evidence synchronized with the current runtime version.

Acceptance:

- `cargo check --workspace`
- `cargo test --workspace`
- `npm run build`
- `npm run smoke:readiness` writes readiness evidence and reports `ready == true` on a configured environment. It writes to `Data/Runtime/release_evidence` by default and falls back to `target/readiness_evidence` when the runtime data directory is not writable.

### v3.5: Protocol Hardening

Goal: prepare `elaina.backend.v1.0` without breaking existing v0.3 clients.

Deliverables:

- Define the v1.0 candidate envelope fields for `AppCommand`, `CommandResult`, `ObjectEvent`, and `ProtocolError`.
- Add payload schema IDs and versions for feature-specific command/event payloads.
- Extend protocol checks so new frontend feature code cannot bypass the protocol bus.
- Treat legacy `dialogue-event`, `multimodal-event`, and `ui-event` channels as compatibility adapters only.
- Add lifecycle tests proving accepted async commands terminate with exactly one `finished`, `failed`, or `cancelled` event.

Acceptance:

- `Docs/reference/BACKEND_PROTOCOL.md` contains the v1.0 candidate contract.
- Protocol checks cover command routing, managed windows, and object event consumption.
- Existing v0.3 transport remains compatible while v1.0 schemas are introduced.

### v3.6: Semantic Interaction Pipeline

Goal: make dialogue output a typed pipeline instead of a loose text stream.

Deliverables:

- Add semantic events for `MessageRawReceived`, `ReplyParsed`, `WorldInfoInjected`, `ActionExtracted`, and `VoiceTextReady`.
- Keep display text, voice text, mood, action, expression, and memory signals as separate fields end to end.
- Add malformed-output tests for missing blocks, punctuation-only Japanese, mixed Chinese/Japanese voice text, narrator text, unsafe action IDs, and empty model output.
- Surface recent reply-pipeline diagnostics in the OS Console.

Acceptance:

- TTS never receives action text, narrator text, inner voice, Chinese fallback, malformed Japanese, or punctuation-only content.
- Renderer, TTS, memory, and expression systems consume structured fields rather than parsing display text.

### v3.7: Memory OS Explainability

Goal: make memory and world-book behavior inspectable, maintainable, and reversible.

Deliverables:

- Add long-term dialogue summarization and stale-context condensation.
- Add fact deduplication and conflict marking for user/profile memory.
- Add a lore injection inspector showing matched keys, scope, priority, budget, insertion position, and pruning reasons.
- Route memory maintenance through scheduler policy with audit output.
- Add user-visible memory audit and rollback affordances.

Acceptance:

- A dialogue turn can explain which memory and lore entries influenced the prompt.
- Long sessions do not grow prompt context without bound.
- Incorrect memories can be reviewed and repaired without editing SQLite manually.

### v3.8: Plugin Runtime Preview

Goal: move plugins from descriptors to executable runtime extensions.

Chosen preview path: sidecar process. WASM remains a possible future runtime, but v3.8 intentionally does not implement both paths.

Deliverables:

- Choose one runtime implementation path for the preview: sidecar process or WASM. Do not implement both in the same milestone. Status: sidecar selected.
- Load runtime-bound plugin capabilities/providers from plugin directories. Status: capability descriptors with `runtime_impl` are bound to an isolated one-shot sidecar invocation.
- Preserve plugin source identity through `plugin_invoke`, authorization, command dispatch, and audit.
- Add plugin failure isolation so a broken plugin cannot crash core runtime. Status: sidecars run out-of-process with timeout, exit-status, stderr, UTF-8, and JSON parse failures mapped to runtime errors.
- Extend grant scopes for files, devices, network, model calls, and selected capabilities.
- Ship one minimal plugin example. Status: `npm run smoke:plugin-runtime` generates and invokes an echo sidecar plugin as release evidence.

Acceptance:

- A new plugin can be discovered, authorized, invoked, and audited without changing core engine code.
- OS Console shows plugin status, permissions, and recent failures.

### v3.9: Distribution Release Candidate

Goal: make v4.0 releasable on a clean machine.

Deliverables:

- Define install/portable bundle layout and runtime data directories.
- Verify first-run setup on a clean environment.
- Turn backup/restore smoke metadata into an executable backup/restore flow.
- Add database migration verification and rollback guidance.
- Split soak evidence into required local, optional hardware, and optional live-provider tiers.

Acceptance:

- A clean install can reach `readiness_gate.ready == true` through guided setup.
- Backup and restore preserve readiness, runtime config, scheduler state, memory ledgers, and plugin grants.
- Release evidence includes compile, tests, frontend build, protocol checks, readiness, backup/restore, and plugin smoke.

### v4.0: Companion Platform

Goal: ship the first stable platform release.

Deliverables:

- Backend Protocol v1.0.
- Plugin runtime MVP.
- Structured semantic event bus.
- Memory OS inspector and long-term maintenance.
- Autonomous task approval center with plan, permission, execution, audit, and recovery views.
- Install, update, migration, backup, and restore loop.
- v4 release evidence.

Acceptance:

- Non-developers can install, configure, diagnose, backup, restore, and update Elaina.
- Third-party capabilities can be added through plugins.
- Proactive behavior is explainable, pausable, permissioned, and audited.
- At least one plugin and one proactive task complete the full command/event/audit path in release evidence.

## Four-Turn Push Plan

Turn 1: land this roadmap, clean baseline warnings, remove machine-specific path fallback, and make v3.4 concrete.

Turn 2: start v3.4 evidence automation and protocol v1.0 candidate documentation.

Turn 3: implement the first semantic event additions and malformed-output tests.

Turn 4: choose the v3.8 plugin runtime preview path and add the smallest executable plugin smoke target. Status: sidecar preview and `npm run smoke:plugin-runtime` are implemented.

## Three-Conversation v4 Push

Conversation 1: add the v4 runtime release gate and candidate evidence writer so every remaining v4 requirement is queryable from the running object runtime. Status: `v4_release_gate` and `write_v4_release_evidence` were implemented as candidate.1.

Conversation 2: promote protocol and semantic-event evidence toward v4 by wiring schema/version checks and structured semantic event requirements into runtime/test gates. Status: semantic event schemas are registered through `semantic_event_schema_manifest()` and reflected in `v4_release_gate`.

Conversation 3: close the remaining platform graduation checks, bump the runtime readiness version to `object-architecture-v4.0.0`, and produce final v4 release evidence. Status: complete.

## v4.1.0 Personal Role OS Foundation

v4.1.0 is the first foundation hardening release after the v4.0 platform gate. It shifts the line of work from broad platform graduation toward a reliable personal role OS that can later support cyber-life experiments.

Deliverables:

- Bump readiness and v4 release gate reporting to `object-architecture-v4.1.0`.
- Synchronize README, roadmap, and architecture status with the current release gate.
- Add the two-layer Elaina browser design: lightweight HTTP page reading plus a dedicated visual browser window.
- Keep browser/page-reader artifacts in `Characters/Elaina/World` while leaving memory in Memora / the configured memory repository.
- Give `browser.elaina` an isolated WebView profile and restrict external URLs to `http` and `https`.
- Move Elaina-created TODO and scheduler artifacts into World.
- Refresh the settings shell into clearer OS/model/provider surfaces.
- Preserve the evidence loop: `cargo check --workspace`, `cargo test -p elaina-core`, `npm run check:release-gate`, `npm run build`, `npm run smoke:readiness`, and `npm run smoke:v4-release`.

## v4.2.0 World Artifact Library

v4.2.0 turns `Characters/Elaina/World` from a passive directory into a bounded artifact library for Elaina's actions. This is the next foundation step before more ambitious cyber-life behavior: she needs a place to leave durable traces of what she saw, made, and wrote without confusing those traces with Memora memory.

Deliverables:

- Bump readiness and v4 release gate reporting to `object-architecture-v4.2.0`.
- Add `write_world_artifact`, `list_world_artifacts`, and `read_world_artifact` agent tools.
- Store artifacts under `Characters/Elaina/World/Artifacts/<kind>/`.
- Support `note`, `web_clip`, `drawing`, `observation`, and `draft` artifact kinds.
- Keep reads bounded to the World artifact root and cap file size for safe agent access.
- Preserve the Memora boundary: long-term memory remains in Memora / the configured memory repository; World stores action-created files such as web clips, notes, drawing records, observations, and drafts.
- Extend release-gate checks so World artifact tools, docs, and runtime version cannot drift.

## v4.3.0 World Capture And Retrieval

v4.3.0 connects Elaina's observation path to the World artifact library. This makes the personal role OS less ephemeral: a page she reads can become a durable `web_clip`, and notes, drafts, observations, drawings, and clips can be found again by keyword without touching Memora.

Deliverables:

- Bump readiness and v4 release gate reporting to `object-architecture-v4.3.0`.
- Add `clip_web_page_to_world` for direct lightweight-page-reader to World `web_clip` capture.
- Add `search_world_artifacts` for bounded keyword retrieval across World artifacts.
- Keep all artifact retrieval restricted to `Characters/Elaina/World/Artifacts`.
- Preserve the Memora boundary: artifact search is not memory search and does not read long-term memory databases.
- Extend release-gate checks so World capture/retrieval tools, docs, and runtime version cannot drift.

## v4.4.0 World Artifact Planning Context

v4.4.0 connects saved World artifacts to the action-plan loop. This is the missing bridge between "Elaina captured something" and "Elaina can use that captured thing as an explicit input for a later task."

Deliverables:

- Bump readiness and v4 release gate reporting to `object-architecture-v4.4.0`.
- Add `ActionPlan.world_artifacts` and `WorldArtifactReference` so plans persist artifact inputs.
- Insert a default `world_artifact_context` action step when a task or plan references World artifacts.
- Add `settings_read { scope: "world_artifacts" }` for structured context by explicit paths, query, kind, or list mode.
- Keep the scope restricted to `Characters/Elaina/World/Artifacts` and keep artifact context separate from Memora memory.
- Extend release-gate checks so World planning context, docs, and runtime version cannot drift.
