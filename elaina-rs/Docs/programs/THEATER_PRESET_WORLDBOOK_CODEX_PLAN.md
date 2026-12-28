# Theater Preset, Worldbook, Regex & Codex Plan

**Status**: Core Phases 1–47 Implemented & Deployed; execution log archived (2026-12-29). Durable contract consolidated in [THEATER_ARCHITECTURE.md](../reference/THEATER_ARCHITECTURE.md).

## Scope

Implement a full SillyTavern-compatible Theater prompt orchestration stack, sampling parameter overrides, standalone + card-bound Worldbook (Lorebook) management, stateful CBS variable macros, regex script pipeline, branch-isolated memory/RAG/chronicles, native asset updater, and the Grimoire Codex UI (`TheaterCodexView` + `Codex/*`).

## Affected Surfaces

- **Rust core domain & services**:
  - `elaina-rs/crates/core/src/domain/stage/{character.rs,codex.rs,lorebook.rs,mod.rs}`
  - `elaina-rs/crates/core/src/service/performance/{cbs_macros.rs,chara_card.rs,lorebook_retriever.rs,regex_engine.rs,preset_importer.rs,prompt_assembler.rs,history_rag.rs,memory_table.rs,asset_updater.rs,mod.rs}`
  - `elaina-rs/crates/core/src/infra/providers/openai_compat_client.rs`
  - `elaina-rs/crates/core/src/runtime/theater/**` and `elaina-rs/crates/core/src/runtime/theater_updater.rs`
- **Web frontend**:
  - `elaina-rs/Web/src/Service/{commandBus.ts,theaterApi.ts}`
  - `elaina-rs/Web/src/UI/Theater/{TheaterCodexView.tsx,Codex/*,TheaterWindow.tsx,TheaterFolio.css,TheaterMemoryLedgerPanel.tsx,TheaterUpdatesPanel.tsx}`

## Path/OS Compatibility Check

- All catalog, preset, worldbook, regex, backup, and storage files resolve inside runtime-discovered `Data/Theater/` roots via portable path helpers.
- Imported SillyTavern preset/worldbook payloads travel as UTF-8 text or bounded byte arrays through the command bus; regex execution enforces bounded memory/size limits (`fancy_regex` / `regex`).

## Delivered Capabilities Summary (Phases 1–47)

1. **Domain Model & Macro Stack**: Extended `LorebookEntry`, `Worldbook`, `RegexScript`, `PromptBlock`, `SamplingParams`, `OutputProtocolMode` (`direct_narrative | director_ndjson`), `RoleMergeStrategy`, `TheaterPreset`, `PromptAssemblyTrace`, `TheaterTurnMetrics`, and stateful local/global CBS macros (`cbs_macros.rs`).
2. **Engines & Importers**: Built `regex_engine.rs`, `preset_importer.rs` (ST Chat Completion Preset & V2/V3 World Info import/export), recursive/selective/temporal `lorebook.rs` + `LorebookEmbeddingCache`, real-BPE (`tiktoken_rs`) `prompt_assembler.rs` with `@D` injection and optional prefill, and multi-provider streaming usage/cache extraction (`openai_compat_client.rs`).
3. **Long-Form Memory & Branch Isolation**: Added branch-isolated `memory_tables`, `variables`, and `lorebook_state` snapshots on `TheaterStoryNode`, sidecar memory-table synchronization (`Sidecar | Inline | Manual`), active-branch `HistoryEmbeddingCache` + `HybridHistoryRetriever` RAG, and automatic small-to-grand chronicle consolidation.
4. **Codex UI & Native Updates Center**: Built modular 8-tab lazy `Codex/` (`PresetsTab`, `WorldbooksTab`, `RegexTab`, `ModelsTab`, `PersonasTab`, `TypographyTab`, `UpdatesTab`, `InspectorTab`), semantic ink typography + Worldbook inline glossing, and `asset_updater.rs` (4 update source kinds, ID-preserving merge, timestamped rollback backups under `Data/Theater/Backups/`).

## Rollback & Follow-Up Risks

- All added serde fields use `#[serde(default)]` for backward compatibility with older `Data/Theater/` files.
- Provider support for trailing `assistant` prefill varies across third-party proxies; presets expose configurable `RoleMergeStrategy` and `PrefillMode`.
- Follow-up SSRF unification (`asset_updater.rs` -> `infra/net_ssrf.rs`) and audit fixes are tracked in [THEATER_AUDIT_REMEDIATION_PLAN.md](./THEATER_AUDIT_REMEDIATION_PLAN.md).

## Execution History

- Full verbatim execution record for Phases 1–47 and the 2026-12-10 README sync: [archive/THEATER_PRESET_WORLDBOOK_CODEX_HISTORY.md](../archive/THEATER_PRESET_WORLDBOOK_CODEX_HISTORY.md).
