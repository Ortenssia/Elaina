# Theater Architecture Reference

Stable subsystem contract for Surface B (Multimodal Visual Novel RP Theater) across desktop (`elaina-tauri`), Android (`elaina-theater-android`), Rust core (`elaina-core`), and the Web frontend (`elaina-rs/Web`).

Read [ENGINEERING_GUIDE.md](../ENGINEERING_GUIDE.md) first. Use this document when working across Theater storage, prompt assembly, card/preset compatibility, sandbox execution, consciousness, world systems, or sync boundaries.

## Layer Ownership

Theater follows the crate boundary rules in [CORE_INTERNAL_BOUNDARY_STANDARD.md](./CORE_INTERNAL_BOUNDARY_STANDARD.md):

| Layer | Location | Owned responsibilities |
|---|---|---|
| Domain (pure, zero IO) | `crates/core/src/domain/stage/` | `beat.rs`, `budget.rs` (`TheaterPlayMode`, `TheaterBudgetTier`, token budgets), `character.rs` (V2/V3 cards, lorebook entries, voice bindings), `codex.rs` (presets, worldbooks, regex scripts, `SPreset`, `TavernHelperScript`, metrics, trace), `lorebook.rs` (recursive/selective/temporal matching), `memory_firewall.rs`, `persona_analyzer.rs`, `living_mind.rs` (four-part `MindJournal` replay & projection), `offstage_agenda.rs`, `universal_state.rs`, `world_inference.rs`, `world_laws.rs`, `resource_ledger.rs`, `scene_cache.rs`. |
| Performance services | `crates/core/src/service/performance/` | `chara_card.rs` (PNG/JSON/CHARX decode), `card_workshop.rs` (V2/V3 encode, BPE linter, Copilot diff protocol, workspace dir sync), `preset_importer.rs`, `prompt_assembler.rs` (multi-turn `messages[]`, `@D` injection, BPE token budgeting, direct narrative & thinking parsing), `cbs_macros.rs`, `ejs_template.rs`, `regex_engine.rs`, `slash_engine.rs`, `mvu_engine.rs`, `memory_table.rs`, `lorebook_retriever.rs`, `history_rag.rs`, `output_sanitizer.rs`, `scene_compiler.rs`, `scene_visual.rs`, `chatu8_preset.rs`, `asset_updater.rs`, `beat_stream.rs`, `voice_prefetch.rs`. |
| Infrastructure | `crates/core/src/infra/` | `sandbox_protocol.rs` (shared desktop & Android `elaina-sandbox` protocol engine, SSRF/proxy handling, MIME/CSP/CORP headers), `media_disk_cache.rs` (SQLite-indexed bounded blob cache), `providers/openai_compat_client/` (raw multi-turn streaming, sampling overrides, tool-call deltas, usage/cache metrics). |
| Runtime orchestration | `crates/core/src/runtime/theater/` | `mod.rs` (`TheaterManager`, catalog/session lifecycle, dirty flush), `models.rs` (disk vs slim IPC views, `O(n)` zero-clone `path_node_refs`), `dispatch.rs` (`theater_*` command routing), `turn_engine.rs` (prepare/send/continue/regenerate, cancellation, streaming), `helpers.rs` (scene visibility scope, branch state resolution), `memory_ops.rs` (sidecar memory tables, chronicles, summaries), `visual_ops.rs` (backdrops, ComfyUI/CG, visual DNA), `persona_analyzer.rs` (RUBY, ontology, and `living_mind_four` sidecar execution), `universal_state.rs`, `world_laws_ops.rs`, `workshop_ops.rs`, `archive_io.rs` (JSONL import/export), `index_store.rs` (SQLite card/session index & LRU), `sync.rs` (CRDT story-tree merge, LAN/WebDAV sync), `colab_comfy.rs` (desktop-only Colab ComfyUI bridge); sibling `runtime/theater_bridge.rs` (coarse-grained batch RPCs & slash execution) and `runtime/theater_updater.rs`. |
| Platform hosts | `crates/tauri/src/`, `crates/theater-android/src/` | Thin `sandbox_protocol.rs` adapters (desktop `2 GiB` cache vs Android `512 MiB` cache and Android `CORP: cross-origin`), `sync_server.rs` (PC LAN/Tailscale HTTP sync server), `completion_bubble.rs` (desktop turn ready/failure notifications), and standalone Android Tauri v2 shell (`elaina-core` with `default-features = false`). |
| Frontend & sandbox | `Web/src/UI/Theater/`, `Web/src/Sandbox/`, `Web/src/Service/` | `TheaterWindow.tsx` shell, `stores/` external stores, `hooks/` (`useTheaterTurnRunner`, shortcuts), `renderers/` (`GrimoirePageRenderer`, `TavernCompatRenderer`, `TheaterLightShadowWidget`, `theaterDisplayRegex`, `theaterTurnPipeline`), `Codex/` (8 lazy-loaded tabs), `overlays/` (catalog, notes, consciousness, branch tree, sync modal, tuning), `TheaterCardWorkshop.tsx`, `TheaterSessionScriptHost.tsx`, `Service/{theaterApi,theaterBridgeHost,theaterPresetRuntimeHost}.ts`, and multi-entry Vite `Sandbox/` (`host.ts`, `tavernBridge.ts`, `presetRuntime.ts`, `rpcClient.ts`, `proxyRouter.ts`, `vendorLoader.ts`). |

## Rendering & Isolation Boundary

Theater uses a dual-pipeline renderer persisted per card (`Auto | Grimoire | TavernCompat`):

- **`Grimoire` pipeline**: Renders parchment prose, worldbook inline glosses, and structured MVU/universal state dossiers with zero iframe mount.
- **`TavernCompat` pipeline**: Routes card-authored HTML/CSS/JS widgets through `elaina-sandbox`, an asynchronous `GET`-only custom URI scheme backed by Tauri `AssetResolver` and pinned local vendor bundles (`jquery`, `vue`, `lodash`, `toastr`, `js-yaml`, `marked`).
- **Isolation invariants**:
  - Sandbox frames run on a cross-origin scheme (`elaina-sandbox`), never receive `__TAURI__` / `__TAURI_INTERNALS__`, and communicate strictly through an origin-pinned `postMessage` JSON-RPC whitelist.
  - Coarse-grained host batch RPCs (`variables.batch`, `messages.batch`, `lorebook.batch`, `slash.exec`) sit behind `TheaterBridge`; SillyTavern `JS-Slash-Runner` / `TavernHelper` method aliases stay inside `Web/src/Sandbox/`.
  - `extensions.SPreset` scripts (`FinalRequestProcessing`, `ToolBindings`, `OutputPreprocessing`) run in a dedicated hidden `elaina-sandbox` worker iframe with isolated per-preset storage (`Data/Theater/preset_storage/<preset_id>.json`); remote loader URLs are never executed.
  - Concurrent live iframes are bounded (desktop `<= 2`, mobile `<= 1`); live streaming uses a lightweight prose preview and mounts sandbox frames only after turn completion.

## Prompt Assembly, Play Modes & Sidecar Isolation

- **Branch-isolated state**: Story nodes form an explicit tree (`TheaterStoryNode`). Branch resolvers walk `path_node_refs` in `O(n)` without cloning full node histories; variables, memory tables, lorebook temporal timers (`sticky`/`cooldown`/`delay`), persona dossiers, universal state, and `MindJournal` deltas all resolve strictly along the active ancestor path.
- **Play modes & token budgets**: `TheaterPlayMode` (`original | immersive | deep_sim`) and `TheaterBudgetTier` (`light | standard | deep` -> 64K / 256K / 512K–1M main context) govern main prompt assembly, world-laws distillation, and consciousness sidecar budgets without silently dropping unanalyzed turns or mutating card-native RUBY tasks.
- **Visibility & privacy boundaries**: `TheaterSceneVisibilityScope` filters dossiers, universal state, memory tables, chronicles, recall, and world inference before prompt injection; `WorldInference` cues (`@D2`) are shed first before history eviction and excluded from lorebook activation and private exports.

## Data Storage & Sync Layout

All Theater data resolves relative to the runtime user data root under `Data/Theater/` (never hard-coded absolute paths):

- `catalog_meta.json`: Slim catalog metadata, ordering, per-card preferences, worldbooks, global regexes, personas, and subscriptions.
- `theater_index.db`: SQLite metadata index supporting on-demand card/session loading and LRU caching.
- `cards/<card_id>.json`, `sessions/<session_id>.json`, `presets/<preset_id>.json`, `preset_storage/<preset_id>.json`: Split per-entity disk persistence with debounced coalesced writes (`400ms` idle + pre-generation + background pause + shutdown flush).
- `Avatars/`, `Assets/<card_id>/`, `Chatu8Presets/`, `Backups/`, `proxy_cache/` (bounded disk cache), `sync_config.json`.
- **IPC slimming**: `snapshot_with_options(slim=true)` summarizes inactive presets and standalone worldbooks (`theater_preset` / `theater_worldbook` hydrate on demand); session IPC omits redundant `turns` when `storyNodes` is present (`deriveTurnsFromStoryNodes` reconstructs identical turns on the frontend).
- **PC/Android sync**: `runtime/theater/sync.rs` merges diverging offline story trees by `node.id` CRDT set-union across LAN/Tailscale (`crates/tauri/src/sync_server.rs`) or WebDAV, stripping embedded card `tEXt` chunks from transferred avatars.

## Related Active Plans

- [THEATER_AUDIT_REMEDIATION_PLAN.md](../programs/THEATER_AUDIT_REMEDIATION_PLAN.md): Active Waves 1–3 audit remediation across Docs, Rust, Web, and CI/Android.
- [THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md](../programs/THEATER_GOVERNANCE_AND_LIGHTWEIGHT_PLAN.md): Performance baselines and lightweighting targets.
- [THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md](../programs/THEATER_TAVERN_COMPAT_RUNTIME_PLAN.md): Dual-pipeline rendering, `elaina-sandbox`, and `TavernBridge` contract.
- [THEATER_SPRESET_AND_TAVERN_HELPER_RUNTIME_PLAN.md](../programs/THEATER_SPRESET_AND_TAVERN_HELPER_RUNTIME_PLAN.md): `SPreset` Phase 1 contract and deferred Phase 2 `tavern_helper.scripts`.
- [THEATER_CONSCIOUSNESS_PLAN.md](../programs/THEATER_CONSCIOUSNESS_PLAN.md): Four-part `living_mind_four` consciousness, `MindJournal`, and offstage agendas.
- [THEATER_WORLD_SYSTEM_PLAN.md](../programs/THEATER_WORLD_SYSTEM_PLAN.md): Bounded world inference (W0–W2d) and Phase 5 branch-aware settlement design.
- [THEATER_ANDROID_AND_SYNC_PLAN.md](../programs/THEATER_ANDROID_AND_SYNC_PLAN.md): Standalone Android Tauri v2 client and PC/Android story-tree sync.
