# Dialogue Thinking Latency Repair Plan

Status: complete

## Objective

Reduce time to first visible reply without removing governed tools, keyword
world-book recall, streaming, memory persistence, or Japanese speech synthesis.
Make the generic thinking label truthful instead of implying that every delay is
world-book retrieval.

## Evidence and diagnosis

- The header label `翻阅魔导书` is only the generic Web `thinking` state set
  before the dialogue command is sent. It spans memory collection, embeddings,
  tool planning, final generation, and does not prove that
  `capability.world_book_search` executed.
- The active database has 982 dialogue rows, 650 user facts, and 145 active
  global world-book entries (about 107,690 lore characters).
- Both embedding cache tables contain zero rows. Nevertheless every non-empty
  turn implicitly uses the `reason_primary` DeepSeek client with the default
  `text-embedding-3-small` model and awaits a query-plus-lore batch embedding
  request before falling back to keyword retrieval.
- Default direct dialogue exposes a non-empty governed tool set, so it performs
  a non-streaming planning model request before the final streaming request.
  When no tool is selected, the planning draft is discarded.
- The active `deepseek-v4-flash` route does not send DeepSeek's `thinking`
  control. The official V4 API defaults thinking to `enabled` with `high`
  effort, so both the discarded planner pass and the final pass can spend a
  long hidden reasoning interval before any visible content.
- TTS began about one second after the latest reply was persisted, so synthesis
  is not the dominant pre-first-token delay in the captured incident.
- The local `response_display_mode: voice_sync` suppresses every streamed bubble
  update until the full final response has completed and speech playback starts.
  This makes backend streaming invisible and adds the TTS handoff to perceived
  response latency.

## Scope

1. Add an optional, explicit memory `embeddingProvider` configuration. Semantic
   lore retrieval is enabled only when both provider and model resolve; it must
   never silently reuse `reason_primary`.
2. Preserve keyword, scan-depth, scope, and budgeted lore selection when semantic
   retrieval is disabled or misconfigured.
3. Add a planning-only instruction so the non-streaming tool pass emits tool
   calls or the existing `##FINAL##` sentinel instead of drafting a full reply
   that will be discarded. Keep the same governed tools and dispatch path.
4. Add an optional per-model-route `thinking_mode` control and configure the
   companion reasoning routes for DeepSeek non-thinking mode. Send the
   provider-specific request field only when a route explicitly opts in, so
   other OpenAI-compatible providers are unchanged. Apply the same explicit
   route mode to non-streaming replies, per-turn background consolidation, and
   bounded voice-text rewrites so no companion path silently re-enables hidden
   high-thinking work.
5. Rename the generic `thinking` header label to a truthful Chinese status;
   actual capability bubbles continue to identify real world-book or web work.
6. Synchronize the TypeScript runtime config type and the embedded/user config
   documentation with explicit embedding opt-in.
7. Change this installation's ignored runtime setting to `instant`, allowing
   Chinese tokens to appear as they stream while Japanese audio starts later.
8. Treat provider HTTP error statuses as request failures before JSON/SSE
   parsing so the configured backup path can run instead of accepting an empty
   error body as a successful reply.
9. Replace discontinued DeepSeek legacy aliases in new-install defaults and Web
   model presets with the supported V4 flash/pro routes.
10. Make the Windows launcher and its `--check` path consume the synchronized
    Startup debug executable; it must not request or implicitly depend on a
    release build.

## Affected surfaces

- `Config/setting.yaml`
- `elaina-rs/crates/core/src/infra/loader/config.rs`
- `elaina-rs/crates/core/src/infra/providers/openai_compat_client.rs`
- `elaina-rs/crates/core/src/service/agent/runtime.rs`
- `elaina-rs/crates/core/src/service/memory/mod.rs`
- `elaina-rs/crates/core/src/service/memory/consolidator.rs`
- `elaina-rs/crates/core/src/service/dialogue/chat_runner.rs`
- `elaina-rs/crates/core/src/service/dialogue/service.rs`
- `elaina-rs/crates/core/src/service/dialogue/stream_runner.rs`
- `elaina-rs/Web/src/Service/tts.ts`
- `elaina-rs/Web/src/Service/settings/modelSettings.ts`
- `elaina-rs/Web/src/Service/settings/modelRoutePolicy.ts`
- `elaina-rs/Web/src/UI/HeaderBadges.tsx`
- `elaina-rs/start_elaina.bat`
- focused tests in the touched Rust/Web modules
- this planning record

## Compatibility and safety

- Existing keyword-triggered lore remains active. This installation already
  operates keyword-only after failed embedding calls, so the effective recall is
  preserved while the failed network wait is removed.
- Installations that intentionally used an embedding-capable primary provider
  must explicitly set `embeddingProvider`; URL allowlists and provider-name
  guessing are intentionally avoided.
- Tool schemas, active AgentProfile admission, runtime authorization, tool-call
  budgets, and final streaming remain unchanged.
- Thinking mode remains configurable per route. It is not inferred from a
  provider name or URL, and no proprietary field is sent for routes without an
  explicit value.
- Required-first-tool turns retain their forced-tool and degraded-result
  semantics.
- No release build is authorized.
- The local display-mode change intentionally trades sentence-by-sentence audio
  reveal synchronization for immediate readable feedback; users can restore
  `voice_sync` if synchronization is more important than perceived latency.

## Verification plan

- Config tests for absent, explicit, blank, unknown, and round-tripped
  `embeddingProvider` values.
- Memory resolver tests proving only an explicitly registered provider enables
  semantic retrieval and that keyword-only context remains intact.
- Chat-runner tests proving both runtime implementations receive the
  decision-only planning instruction without changing the final prompt.
- Request-body unit tests proving explicit disabled/enabled thinking fields are
  serialized and an absent route option emits no provider-specific field.
- Web build and existing speech/runtime checks.
- Focused Rust tests and a debug-only Tauri build.
- Compare and synchronize `Startup/elaina-tauri-debug.exe` only after success.
- `git diff --check` and final clean-worktree check.

## Real-run plan

Use a background-silent debug smoke if available and capture console phase
timings/status transitions. External provider timing is inherently variable, so
deterministic acceptance is zero implicit embedding HTTP calls plus unchanged
keyword lore and tool governance.

## Startup sync plan

Sync only `Startup/elaina-tauri-debug.exe` after the final debug build. Do not
build or modify `Startup/elaina-tauri-release.exe`.

## Results

- `cargo test -p elaina-core --lib -- --test-threads=1`: passed, 955
  passed / 7 ignored, including real request-body capture, HTTP-status,
  embedding-route, keyword-lore, model-default, planner, and consolidation
  coverage.
- `npm --prefix Web run build`: passed all Web checks and Vite production
  compilation. The existing single-chunk warning remains non-blocking.
- `cargo build -p elaina-tauri`: passed in debug; no release command was run.
- The ignored live setting was verified without exposing credentials:
  `response_display_mode: instant`, `embeddingProvider: null`, and both reason
  routes use `thinking_mode: disabled`.
- Synchronized the debug executable to Startup with matching SHA-256
  `7FDA707F088E25CC4F5248961D906C14FC3CB2D4844F46FDF97E8FC8412253AD`
  (42,217,984 bytes). `Startup/elaina-tauri-release.exe` was absent before and
  after the work.
- Updated `start_elaina.bat` to consume only the synchronized debug executable;
  `cmd /d /c call ... start_elaina.bat --check` passed.
- No paid live-provider timing run was performed. The captured incident already
  established the failed embedding/cache state; deterministic acceptance proves
  zero implicit embedding client resolution and explicit thinking request
  bodies. A future observability slice should measure stage percentiles.

## Changed

- Made semantic lore embeddings explicitly opt-in through
  `runtime.memory.embeddingProvider`; absent, blank, unknown, or model-less
  routes now stay on the existing keyword retrieval path without an HTTP wait.
- Added per-model-route `thinking_mode` and propagated it through governed tool
  planning, final streaming, non-streaming replies, bounded voice rewrites, and
  background memory consolidation. The local DeepSeek primary and backup
  routes now explicitly use non-thinking mode.
- Added a decision-only planner suffix so a no-tool planning pass returns the
  existing `##FINAL##` sentinel instead of drafting a discarded bilingual
  answer.
- Renamed the generic header state from `翻阅魔导书` to `思考中`; actual
  capability bubbles still name real world-book work.
- Switched the ignored local response display mode from `voice_sync` to
  `instant` so Chinese streaming output is visible before Japanese audio starts.
- Added config, request-body, embedding-route, keyword-lore, and planner prompt
  regression coverage, and synchronized the Web runtime config types.
- Made chat and streaming clients reject HTTP 4xx/5xx before parsing, allowing
  normal fallback/error handling, and replaced discontinued new-install model
  aliases with V4 flash/pro defaults.
- Treat `thinking_mode` as provider-specific route state: changing the reason
  provider clears an inherited mode unless the same update explicitly supplies
  a replacement, so DeepSeek settings cannot leak to another API dialect.
- Point the Windows launcher at `Startup/elaina-tauri-debug.exe` and make all
  diagnostics/instructions debug-only, matching the user's build policy.

## Problems encountered

- Final review found that the settings page's generic object spread retained a
  DeepSeek `thinking_mode` when switching to another reason provider. Extract a
  pure route-patch policy, clear provider-specific state on provider changes,
  and add a deterministic Web regression before rebuilding.
- The first TypeScript build of that policy over-constrained routes with an
  index signature that `ModelRoute` does not declare. Remove the unnecessary
  index signature and rerun the complete Web gate.
- After a successful debug sync, `start_elaina.bat --check` still failed because
  the old launcher demanded `target/release/elaina-tauri.exe`. Update it to the
  synchronized Startup debug artifact and rerun the Windows command check.

## Remaining risks

- The extra planner request remains until provider-capability-gated streaming
  tool calls are implemented; this slice reduces its discarded output but does
  not fuse it with the final stream.
- Character/history ranking CPU work remains a later optimization after the
  network wait is removed and measured again.
- Installations that previously relied on a primary provider's implicit
  embedding endpoint must add `embeddingProvider` explicitly. The current
  installation had zero successful cached embeddings, so its effective recall
  remains keyword-only.
- The generic SSE decoder still deserves a separate byte-boundary hardening
  slice before streamed tool calls are attempted.

## Commit

`fix(dialogue): restore fast language-safe replies`
