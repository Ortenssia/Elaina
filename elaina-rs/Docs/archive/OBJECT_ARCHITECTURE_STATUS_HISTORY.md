# Object Architecture Status

## Current Version

`object-architecture-v5.8.0`

v5.8.0 is the Life OS Release Candidate release. It integrates all life dimensions (needs, emotion, energy, monologue, time, relationship, intents, narrative, environment) to co-tick in harmony, adds ForceTick and ResetState debugging tools, exposes settings actions to force state updates and reset the engine, and bumps the readiness/release gates. Current validation target: `npm run build` from `Web/`, then `cargo check --workspace`, `cargo test -p elaina-core` (303 passed, 6 ignored), `npm run check:release-gate`, `npm run smoke:readiness`, and `npm run smoke:v4-release`. The workspace check expects `Web/dist` to exist because the Tauri crate embeds the frontend path during context generation.

Technical implementation notes for the current Life OS are maintained in [LIFE_OS_TECHNICAL.md](../reference/LIFE_OS_TECHNICAL.md).

## Linux Compatibility

Phases L0 through L6 of the [LINUX_COMPATIBILITY_PLAN.md](../reference/LINUX_COMPATIBILITY_PLAN.md) are fully implemented, validated, and integrated, closing the linux_compatibility readiness gate. The Linux compatibility gates and release checks are verified.

Current documentation entry point: [README.md](../README.md). Current core boundary standard: [CORE_INTERNAL_BOUNDARY_STANDARD.md](../reference/CORE_INTERNAL_BOUNDARY_STANDARD.md). The root-module cleanup tracked in [CORE_ORGANIZATION_REFACTOR_PLAN.md](./CORE_ORGANIZATION_REFACTOR_PLAN.md) is complete: runtime, domain, infra, ops, and interface ownership are explicit, compatibility re-exports have been removed, and retired Main/Shared/UI layer notes are consolidated under [architecture_layers/README.md](../reference/architecture_layers/README.md). Follow-up convergence has also moved `LumosEngine` into `engine/life`, Life persistence into `infra/life_persistence.rs`, provider clients into `infra/providers`, and repository/provider-backed memory workflows into `service/memory`. Remaining work is residual boundary maintenance, not a blocker for the root organization plan.

v5.8.0 foundation highlights:
- Co-ticking integration: integrates needs, emotion, energy, monologue, time, relationship, intents, narrative, and environment to tick in harmony.
- ForceTick debugging tool: supports settings_write `force_life_tick` action to manually trigger state ticks and process diary/intents.
- ResetState debugging tool: supports settings_write `reset_life_state` to reset the engine to default settings.
- OS Console UI includes ForceTick and ResetState buttons inside the Life OS panel.
- Readiness and release gate verified at `object-architecture-v5.8.0`.

v5.7.0 foundation highlights:
- `UserPresence` model tracks Active, Passive, Away, and Returning states based on keyboard/mouse idle time.
- `ActivityPatterns` tracks daily routine via a 24-hour hourly active ticks histogram.
- Foreground window sensing retrieves focused window titles and maps them locally to `Editor`, `Game`, `Browser`, or `Other` categories.
- Local focused window titles are strictly opt-in, permission-gated, and processed entirely locally.
- `settings_read { scope: "environment_awareness" }` and `settings_write { action: "set_environment_permission", granted }` are supported by the settings controller and Tauri command bus.
- OS Console UI includes a high-fidelity "Environmental OS" sub-panel displaying user presence, active patterns, and a 24-hour visual routine histogram.

v5.6.0 foundation highlights:
- Elaina writes a daily first-person diary at the end of her active day (default: 21:00) summarizing interactions, emotions, and thoughts as a World artifact of `diary` kind.
- A daily self-reflection task reviews recent diaries and monologues to extract growth markers and reflection summaries.
- `GrowthMarker` records persistent baseline behavior shifts and observations about the user.
- `settings_read { scope: "life_narrative" }` is exposed by the settings controller.
- OS Console displays a "Life Story" timeline and accumulated growth markers.

v5.5.0 foundation highlights:
- `LumosEngine` owns needs, emotion, energy, time context, tick count, and last interaction state.
- The Tauri scheduler loop ticks LumosEngine every 60 seconds alongside scheduler ticks.
- Successful text/audio dialogue commands record life interactions, satisfying connection/expression needs and perturbing emotion.
- Dialogue text can trigger `UserCompliment` or `UserCriticism` emotion events.
- Task completion/failure maps into `TaskCompleted` and `TaskFailed` LumosEngine events.
- `life_state.expression` provides Expression Advice: mood, expression id, motion group, voice tone, dialogue style, and trace.
- OS Console displays Life OS emotion, needs, energy, time, and expression advice.
- `InternalMonologue` stores up to 200 private typed thoughts with emotion/need/energy/time references.
- Tick thresholds and emotion events generate private `reflection`, `observation`, `desire`, `worry`, `curiosity`, and `memory_trigger` entries.
- `settings_read { scope: "internal_monologue" }` supports `limit` and `kind` filters and does not inject thoughts into dialogue.
- OS Console displays a read-only Internal Monologue viewer with recent thoughts and trigger context.
- `TimeContext` derives phase from local offset, tracks local hour, day/week, season, days since interaction, and absence level.
- `DailyRhythmProfile` defines morning/afternoon/evening/night mood baselines, energy multipliers, need weights, proactive weight, and greeting style.
- LumosEngine uses rhythm baselines for emotion decay, rhythm multipliers for energy, and rhythm-weighted need priority for expression advice.
- Dialogue prompt building injects public time context without adding private monologue to the dialogue path.
- Idle proactive greetings adapt to time phase, season, and whether the user has been away for minutes, hours, or multiple days.
- OS Console exposes rhythm, local hour, absence, days away, proactive weight, and seasonal guidance.
- `RelationshipModel` starts fresh characters at `acquaintance`, then evolves intimacy/trust through interactions, compliments, shared tasks, and dense conversations.
- Relationship phases are thresholded as `stranger` (0), `acquaintance` (5), `companion` (32), `close_friend` (58), and `intimate` (84).
- `relationship_milestone` triggers cover first compliment, first shared task, first long conversation, 7-day streak, and 30-day streak.
- Relationship milestones create private `memory_trigger` monologue entries.
- OS Console now displays Relationship OS phase, metrics, behavior profile, milestones, and key shared memories.
- `LifeIntentState` persists active intents and bounded history.
- Intent kinds cover `greet`, `ask_question`, `share_thought`, `suggest_activity`, `check_on_user`, `explore_interest`, and `rest`.
- LumosEngine generates intents from idle time, curiosity, expression, connection, low energy, time phase, and relationship state.
- Intent TTL expiry moves unexecuted intents into history so Elaina can let impulses go.
- Runtime bridges allowed pending intents into `runtime.life_intent` tasks/action plans; completed or failed tasks update intent history.
- Focus/Quiet modes suppress non-critical intents, while multi-day check-ins remain critical.
- `settings_read { scope: "life_intents" }` and OS Console expose active intents, queue state, expiry, suppression, and history.
- `settings_read { scope: "life_state" }` exposes the current internal state snapshot.
- Life state persists under `Characters/Elaina/World/Life/life_state.json`.
- `ActionPlan.world_artifacts` records which World artifacts a plan should use.
- Default action plans insert `world_artifact_context` before capability/dialogue steps when artifact references are present.
- `settings_read { scope: "world_artifacts" }` returns structured artifact context from explicit paths, search query, or list mode.
- `clip_web_page_to_world` reads a public `http` or `https` page through the lightweight page reader and persists it as a `web_clip` artifact.
- `search_world_artifacts` searches bounded markdown artifacts by keyword and optional kind filter.
- `write_world_artifact`, `list_world_artifacts`, and `read_world_artifact` provide a bounded agent surface for Elaina's action-created files.
- World artifact kinds are `note`, `web_clip`, `drawing`, `observation`, and `draft`.
- Artifact reads are restricted to `Characters/Elaina/World/Artifacts` and capped so the agent cannot use the tool as an arbitrary filesystem reader.
- Memora remains the memory home; `World` stores external action artifacts, not long-term memory.
- `web_search` is now complemented by `read_web_page`, `extract_web_links`, `open_elaina_browser`, `close_elaina_browser`, and `clear_browser_page_cache`.
- `browser.elaina` accepts only `http` and `https` external URLs and stores its WebView profile under `Characters/Elaina/World/Browser/elaina_profile`.
- Lightweight page-reader cache writes to `Characters/Elaina/World/Browser/page_cache`.
- Elaina's self-managed TODO board writes to `Characters/Elaina/World/TODO.md`.
- Scheduler state persists under `Characters/Elaina/World/Runtime/scheduler_state.json`, with legacy `Data/Runtime/scheduler_state.json` migration when needed.
- coding-agent orchestration backend (all 9 capabilities, Slices A–E, Closure Loops 1–6) is complete: worktree-first session start with PID persistence, `CodingToolAdapter` trait with fake/Codex/Claude/MCP implementations, `collect_diff` covering staged+unstaged+untracked changes, `approve_step` executing typed actions (commit/merge/push/reset/delete+dep/danger command execution through `spawn_logged_command` when approval context carries a concrete command string), durable control daemon for same-runtime follow-up delivery with daemon→CLI follow-up→recorded-only fallback chain, restart recovery module producing `lost_process` terminal cause for dead-PID sessions, `settings_read { scope: "coding_agent_recovery_status" }`, MCP bridge with retry and standard error codes (`mcp_contract::error_codes`), mobile `dispatch_mobile_command` Tauri entrypoint plus optional localhost HTTP relay with shared-token auth, dialogue coding-intent planned-session approval flow, and OS Console coding-agent panel with full session/message/approval/diff/artifact/recovery/PlanCardPreview control surface. Remaining product-maturity work (dedicated mobile app, LAN/remote pairing and device registry, event streaming, real QQ/message-channel external smoke, MCP JSON-RPC server extraction, WSL/Sandbox isolation) is documented in [CODING_AGENT_ORCHESTRATION_PLAN.md](../programs/CODING_AGENT_ORCHESTRATION_PLAN.md), [MOBILE_APP_CONTROL_PLANE_PLAN.md](../programs/MOBILE_APP_CONTROL_PLANE_PLAN.md), and [SOCIAL_ACCOUNT_AGENT_PLAN.md](../programs/SOCIAL_ACCOUNT_AGENT_PLAN.md).
- social-account agent local foundation is complete: Rust DTO/storage/settings scopes, Web social-account settings surface, TypeScript `social-connector` sidecar, QQ sandbox webhook receiver, env secret loading, allowlist/rate/replay policy, health reporting, and mobile-compatible coding-agent command dispatch are implemented and documented in [SOCIAL_ACCOUNT_AGENT_PLAN.md](../programs/SOCIAL_ACCOUNT_AGENT_PLAN.md). The remaining gap is external productization: real QQ sandbox credentials/webhook smoke, outbound status reply polish, production Ed25519 webhook verification, paired mobile-device identity, and mobile app control-plane rollout.

## V3 Transition

Historical v3 transition notes are archived in [V3_TRANSITION_FRAMEWORK.md](./V3_TRANSITION_FRAMEWORK.md). The original four implementation turns were treated as one transition program:
- `turn_1`: framework and protocol closure.
- `turn_2`: proactive OS and permission center.
- `turn_3`: reliability recovery and diagnostics.
- `turn_4`: installer profiles and v3 release gate.

`runtime.elaina` exposes `settings_read { scope: "v3_transition_framework" }`, and the readiness gate includes a `v3_transition_framework` check so the v3 route is visible from runtime, frontend, and release-gate scripts.

`turn_2` is now active in code: `runtime.elaina` exposes `settings_read { scope: "proactive_os" }`, supports `settings_write { action: "set_proactive_mode" }`, and scheduler auto-execution is constrained by focus, quiet, companion, and maintenance policies. The OS console surfaces proactive mode controls, safe-auto-execute counts, task/action timeline, and permission-center summary.

`turn_3` is now active in code: `runtime.elaina` exposes `settings_read { scope: "diagnostics_bundle" }`, supports `settings_write { action: "write_diagnostics_bundle" }`, scheduler state corruption is preserved to a `.corrupt.*` copy while defaults are restored, and supervisor/TTS status reports restart attempts, restart limits, and restart-limited state. The OS console surfaces degraded-state, diagnostics export, scheduler recovery, and backup/restore smoke metadata.

`turn_4` is now active in code: `runtime.elaina` exposes `settings_read { scope: "v3_release_gate" }`, supports `settings_write { action: "write_v3_release_evidence" }`, readiness reports `object-architecture-v3.0.0`, and the OS console surfaces profile catalog, installer/update manifest, stable backup/restore flow, release commands, soak targets, and evidence output path.

`object-architecture-v3.0.0` closes the transition program:
- `v3_release_gate` returns profile catalog, installer/update manifest, backup/restore flow, release evidence requirements, and final checks.
- `write_v3_release_evidence` writes a timestamped JSON evidence report under `Data/Runtime/release_evidence`.
- Readiness gate includes `v3_release_gate` and reports `object-architecture-v3.0.0`.
- Release gate script verifies the v3 runtime scopes, diagnostics/recovery, scheduler corruption recovery, supervisor restart limits, and release evidence surface.

`object-architecture-v2.3.0` introduces the stability and correctness hardening pass:
- **Mutex poisoning recovery**: `SQLiteMemoryRepository` now uses a `lock_conn()` helper that recovers from poisoned Mutex state instead of panicking on all 26 lock sites. SQLite WAL mode ensures the connection remains usable after recovery.
- **Stream error propagation**: `OpenAiCompatClient::chat_agent_stream` no longer silently discards network errors mid-stream. Chunk-level errors now propagate as `Err(AppError)` to the stream consumer so callers can detect truncated replies.
- **Dialogue cancellation**: The `// TODO: set cancellation token` in `DialogueEngine::Interrupt` is replaced with a working `Arc<AtomicBool>` cancel flag on `DialogueService`. `reply_bilingual_stream` checks the flag at yield points, and `cancel_current_stream()` is called from the Interrupt handler. Cancelled operations emit canonical terminal events with preserved correlation IDs.
- **Bilingual parser index fix**: `BilingualStreamParser::add_chunk` no longer resets `last_ja_idx` to `ja_chars.len()` each call. Instead it tracks the absolute end position of the last emitted speakable sentence, so un-sentenced fragments between chunks are preserved and matched when the next chunk provides sentence-ending punctuation.
- **SQL LIKE injection fix**: `clear_memory_by_keyword` now escapes `%`, `_`, and `\` metacharacters via `escape_like_pattern()`, and all LIKE clauses use `ESCAPE '\'` to prevent accidental wildcard expansion.
- **Hardcoded path removal**: `F:/Elaina/` paths in `service.rs` (fast_replies), `tts.rs` (cache_dir), and `tts_providers.rs` (resolve_ref_audio) replaced with `get_project_root().join(...)`, making the project relocatable.
- **TTS cache determinism**: Replaced `DefaultHasher` (random per-process seed) with FNV-1a 64-bit hash for TTS cache keys, so cached audio survives process restarts.
- **Provider consistency**: `stream_agent_chat` now returns `Err` when the primary provider is absent from the client map, matching `chat_runner.rs` behavior instead of silently falling through to backup.
- **Tool keyword precision**: Removed single-character `"换"` from `tool_keywords`; replaced with compound forms (`"换衣服"`, `"换皮肤"`, etc.) to eliminate false-positive agent-tool activation.
- **Typo fix**: `"Sumg"` → `"Smug"` in `tts_providers.rs::resolve_ref_audio` mood folder mapping.
- Readiness gate now reports `object-architecture-v2.3.0`.
- Bootstrap test asserts readiness gate reports `object-architecture-v2.3.0`.

`object-architecture-v2.2.0` introduces the reply pipeline and plugin runtime:
- **Reply pipeline deduplication**: Removed duplicate `is_speakable_text` and `sanitize_action_text` from `bilingual_parser.rs`; now imports from `reply_pipeline/validate_japanese` and `reply_pipeline/sanitize_action` respectively.
- **Expression resolver wiring**: `emit_semantic_events()` now accepts `character: Option<&dyn CharacterObject>` and `intimacy: f64`, calls `ExpressionResolver::resolve()` to compute the actual `expression_id` and `motion_group`, and emits them in the `ExpressionChanged` semantic event with resolved metadata written back into the reply.
- **Deterministic lore injection**: `get_lore_by_position()` in `prompt_builder.rs` now sorts entries by priority descending then key ascending within each position group, ensuring deterministic prompt ordering across runs.
- **Plugin runtime discovery**: Added `PluginManifest.runtime_impl` field for specifying implementation files. Added `plugin/runtime.rs` with `discover_plugin_impls()` and `scan_plugins()` that discover runtime implementation files (`.wasm`, `.dll`, `.so`, `.dylib`) alongside manifests. Bootstrap now uses `scan_plugins()` for manifest loading with implementation path tracking.
- Added 2 unit tests for plugin runtime discovery.
- Readiness gate now includes `plugin_runtime` check and reports `object-architecture-v2.2.0`.

`object-architecture-v2.1.0` introduces the daily OS polish pass:
- Added `OutfitDescriptor.keywords` field to `character.rs`: outfits can now declare keyword lists that auto-activate matching world book lore entries regardless of user query content.
- `context_builder.rs` now supports `build_memory_context_with_keywords()` which accepts outfit keywords and checks them against lore entry keys via `is_lore_triggered_by_keywords()`.
- Added 5 unit tests for keyword auto-activation covering substring, case-insensitive, no-match, empty-keywords, and multi-key scenarios.
- Added `useCompanionExpressionController` hook: mascot mood and motion group state are now owned by a dedicated expression controller instead of `useCompanionPresentation`.
- `useCompanionPresentation` no longer exposes `mascotMood`, `setMascotMood`, `motionGroup`, or `setMotionGroup`.
- `App.tsx` now composes the expression controller alongside other controllers, keeping presentation focused on UI chrome state.
- Added first-run setup wizard: `runtime.elaina` supports `settings_read { scope: "first_run_state" }` and `settings_write { action: "complete_first_run" }`, persisted to `Data/Runtime/first_run_state.json`.
- Frontend `CommandBus` exposes `getFirstRunState()` and `completeFirstRun(wizardData)`.
- Added `useFirstRunWizard` hook managing wizard step navigation, data collection, and completion persistence.
- Added `SetupWizard` component with 6 steps: Welcome, Models, Voice, Character, Scheduler, Complete.
- `App.tsx` shows the setup wizard on first run before the main companion stage.
- Added `service/soak_tests.rs` with 8 ignored integration tests covering TTS synthesis loops, service lifecycle, camera capture, desktop capture, dialogue roundtrips, scheduler ticks, readiness gate stability, and live provider API calls.
- Readiness gate now includes `first_run_wizard` check and reports `object-architecture-v2.1.0`.
- Bootstrap test asserts readiness gate reports `object-architecture-v2.1.0`.

`object-architecture-v2.0.0` closes the Rust personal role OS v2.0 line: the system is observable, recoverable, permissioned, task-driven, action-driven, automatically scheduled, and durable enough for daily operation experiments.

`object-architecture-v0.9.0` standardizes character authoring:
- Added `Characters/_template/` as the installable-character scaffold.
- `CharacterCatalog` now skips underscore-prefixed template/internal directories.
- Character loading now auto-discovers `Persona/*.md`, `Persona/*.yaml`, and `Persona/*.yml`, merges prompt fragments into the character system prompt, and ignores generated analysis dumps such as `*_generated.md`.
- Character summaries now include health status, issue count, issue details, and discovered persona files.
- `persona.rs` no longer assumes the active character is Elaina when resolving skin persona context; it resolves the character from the active skin path/catalog and falls back to the first discovered character.

`object-architecture-v0.10.0` promotes Python-backed speech services into managed runtime services:
- `ExternalProcessSupervisor` now tracks service kind, label, restart policy, PID, last error, and lifecycle status (`stopped`, `starting`, `healthy`, `degraded`, `failed`, `stopping`).
- TTS service manifests now register as managed `tts` services with labels and restart policy metadata.
- TTS service status now reports supervisor status and managed PID in addition to port reachability.

`object-architecture-v0.11.0` introduces the minimum personal task kernel:
- Added `service.task` with `TaskRecord`, `TaskStatus`, `TaskPatch`, and an in-runtime `TaskStore`.
- `runtime.elaina` now supports `settings_read { scope: "tasks" }`.
- `runtime.elaina` now supports `settings_write` actions `create_task`, `update_task`, and `cancel_task`.
- Task changes emit canonical `ObjectEvent` state changes from `runtime.task` with task payload, task ID, and lifecycle status.
- Frontend `CommandBus` exposes `listTasks()`, `createTask()`, `updateTask()`, and `cancelTask()`.

`object-architecture-v0.12.0` introduces a memory OS profile and audit slice:
- Added `service.memory.profile` to project existing repository data into explicit memory layers: episodic, semantic, preference, procedural, relationship, and lore.
- `runtime.elaina` now supports `settings_read { scope: "memory_profile" }`.
- `runtime.elaina` now supports `settings_write { action: "record_memory_audit" }`, persisted as an episodic milestone and mirrored as a canonical `ObjectEvent` from `service.memory`.
- Frontend `CommandBus` exposes `getMemoryProfile()` and `recordMemoryAudit()`.

`object-architecture-v0.13.0` introduces task-driven multimodal action plans:
- Added `ActionPlan`, `ActionStep`, `ActionPlanStore`, and per-step statuses under `service.task`.
- `runtime.elaina` now supports `settings_read { scope: "action_plans" }`.
- `runtime.elaina` now supports `settings_write` actions `create_action_plan`, `start_action_plan`, `complete_action_step`, and `fail_action_step`.
- Default action plans project task capabilities into explicit memory, vision, speech, dialogue, tool, and memory-writeback steps.
- Frontend `CommandBus` exposes `listActionPlans()`, `createActionPlan()`, `startActionPlan()`, `completeActionStep()`, and `failActionStep()`.

`object-architecture-v0.14.0` closes the first multimodal action loop:
- Starting an action plan marks its task running and emits canonical `ObjectEvent` updates from `runtime.action_loop`.
- Completing action steps advances the plan cursor and starts the next step.
- Completing the final step marks the plan completed, marks the task completed, records an `action_loop` episodic milestone, and emits a memory audit event from `service.memory`.
- Added an integration-style runtime test proving a task with vision, speech, world-book, dialogue, and memory writeback steps closes into a completed task and persisted action-loop audit.

`object-architecture-v0.15.0` adds the first action executor:
- `runtime.elaina` now supports `settings_write { action: "execute_action_plan" }`.
- The executor dispatches each `ActionStep` as a protocol command from `runtime.action_loop` to its declared target object.
- Step results are written back into the `ActionPlan`, the cursor advances automatically, and terminal plan status is reflected into the owning task.
- `runtime.action_loop` is now an authorized caller for protected `settings_write` actions needed by memory writeback.
- Frontend `CommandBus` exposes `executeActionPlan(id)`.

`object-architecture-v0.16.0` adds a durable task/action-plan ledger:
- Migration `0012_task_action_plan_ledger` creates `task_records` and `action_plans` tables.
- `MemoryRepo` now exposes task/action-plan upsert, list, and get operations.
- `AppRuntime` restores tasks and action plans from the repository at startup.
- Task and action-plan mutations are persisted as they occur.
- Added tests proving executor-dispatched plans persist and a fresh runtime can restore task/plan state from the repository.

`object-architecture-v0.17.0` hardens managed Python-backed services:
- `ExternalProcessSupervisor` now tracks per-service log paths and redirects managed process stdout/stderr into append-only service logs.
- The supervisor exposes restart, failed-service recovery, and bounded log-tail reads in addition to start/stop/status.
- TTS service manifests now write logs under `Data/Logs/services/<service>.log`.
- `service.tts` now supports protocol commands `speech_service_stop`, `speech_service_restart`, `speech_service_logs`, and `speech_service_recover`.
- Frontend `CommandBus` exposes `stopTtsService()`, `restartTtsService()`, `getTtsServiceLogs()`, and `recoverFailedTtsServices()`.
- Added a supervisor test proving registered services surface log paths and bounded log tails.

`object-architecture-v0.18.0` introduces a controlled plugin runtime invocation slice:
- Added protocol command `plugin_invoke` handled by `runtime.elaina`.
- Plugin invocation requires the requested nested source to use the `plugin.*` namespace.
- The runtime dispatches nested plugin commands with the plugin source preserved, so protected capabilities still pass through `SecurityGuard`, persistent security grants, and audit events.
- `SecurityGuard` protects `plugin_invoke` itself, allowing only `ui.frontend` and `system.plugin_manager` to initiate plugin runtime calls.
- Frontend `CommandBus` exposes `invokePlugin()` for grant-aware plugin calls.
- Added runtime tests proving plugin camera access is denied without a grant and succeeds with a scoped persistent grant while preserving `plugin.weather` as the capability caller.

`object-architecture-v0.19.0` hardens the action executor around async terminal events:
- `execute_action_plan` no longer treats `CommandResult::accepted` as step completion.
- Accepted async commands are tracked by `correlation_id` and the accepted command ID as `causation_id`.
- The executor waits for a terminal `ObjectEvent` with matching correlation/causation before completing or failing the step.
- Terminal `finished` events complete the step with event payload metadata; terminal `failed`, `cancelled`, closed subscriptions, and timeouts fail the step.
- `settings_write { action: "execute_action_plan", async_step_timeout_ms }` can tune the wait timeout.
- Added a runtime test with an async test engine that returns `accepted`, emits a delayed terminal event, and proves the plan is not completed until the terminal event is observed.

`object-architecture-v1.0.0` adds the release readiness gate:
- `runtime.elaina` now supports `settings_read { scope: "readiness_gate" }`.
- The readiness gate reports required object registration, required capability registration, TTS service management command surface, plugin invocation surface, memory profile layers, security ledger access, task/action ledger access, and active character catalog health.
- Frontend `CommandBus` exposes `getReadinessGate()`.
- Bootstrap tests assert the assembled runtime reports the current object-architecture version and `ready: true`.
- The v1.0 validation gate is: `cargo check --workspace`, `cargo test --workspace`, `npm run check:protocol`, and `npm run build`.

`object-architecture-v1.1.0` introduces the OS Console cockpit:
- Added an `OS 控制台` settings tab as the default settings entry point.
- The console aggregates readiness gate status, task/action-plan queues, memory profile layers, TTS service supervisor status, service logs, security audit, plugin grants, and active character state.
- `useSettingsController` now loads and refreshes readiness, tasks, action plans, memory profile, TTS services, security audit, and grants as one OS-level snapshot.
- The console can start, stop, restart, recover, refresh, and inspect logs for managed TTS/Python services through existing protocol commands.
- `SettingsPanel` now routes OS cockpit model/actions explicitly instead of hiding system state inside separate tabs.
- This is the first step from v1.0 kernel toward v2.0 daily OS: observable, recoverable, and operator-friendly.

`object-architecture-v1.2.0` introduces the runtime scheduler:
- Added `service.scheduler` with default OS jobs for startup self-check, daily memory consolidation, idle proactive greeting, and manual vision follow-up.
- `runtime.elaina` now owns a `SchedulerStore` and exposes `settings_read { scope: "scheduler_jobs" }`.
- `runtime.elaina` now supports `settings_write` actions `run_scheduler_job`, `enable_scheduler_job`, and `disable_scheduler_job`.
- Running a scheduler job creates a durable `TaskRecord`, creates a matching `ActionPlan`, emits canonical task/action/scheduler events, and records the scheduler job's last task/plan/run timestamp.
- The readiness gate now includes `runtime_scheduler` and reports `object-architecture-v1.2.0`.
- Frontend `CommandBus`, `useSettingsController`, `SettingsPanel`, and `SettingsTabOSConsole` expose scheduler jobs as first-class OS cockpit controls.
- The system now has a minimum path from passive kernel to daily OS behavior: scheduled intent -> task ledger -> action plan -> optional executor.

`object-architecture-v1.3.0` introduces automatic scheduler ticks:
- `SchedulerJob` now distinguishes `auto_execute` safe jobs from queue-only jobs.
- `SchedulerStore` can compute due jobs for startup, interval, idle, and all-purpose ticks.
- `runtime.elaina` now supports `settings_write { action: "tick_scheduler" }` and returns triggered/failed job results.
- `AppRuntime::tick_scheduler_from_system()` lets trusted runtime code tick the scheduler without routing through frontend transport.
- The Tauri bootstrap now starts a background scheduler loop after the object graph is assembled: startup tick runs once, interval/idle ticks run every 60 seconds.
- The existing cursor hit-test loop now updates last user activity, giving idle jobs a real local signal instead of a UI-only approximation.
- OS Console exposes a manual `Tick` control and displays whether each scheduler job auto-executes or only queues an action plan.

`object-architecture-v2.0.0` persists scheduler policy and closes the daily OS milestone:
- `SchedulerStore` can restore and persist scheduler state from `Characters/Elaina/World/Runtime/scheduler_state.json`, migrating the legacy `Data/Runtime/scheduler_state.json` copy when needed.
- Runtime startup initializes the scheduler state file when it is missing and merges persisted state with built-in default OS jobs.
- Job enable/disable changes, last task ID, last plan ID, and last run timestamp now survive process restart.
- Startup jobs use an in-process fired set, so they run once per process start while still preserving last-run timestamps for audit.
- `runtime.elaina` exposes `settings_read { scope: "scheduler_state" }` with the state path and persisted jobs.
- The readiness gate now checks scheduler persistence and reports `object-architecture-v2.0.0`.
- OS Console displays the scheduler state path so the operator can see whether policy durability is active.
- v2.0 represents a practical Rust personal role OS baseline: object protocol, capability registry, character/memory layers, security ledger, task/action loop, async executor, service supervisor, OS cockpit, automatic scheduler, and durable scheduler policy.

`object-architecture-v0.5.0` introduces the Character OS foundation: multi-character discovery, character catalog registration, active character switching, and a unified character directory structure.

`object-architecture-v0.6.0` introduces the Outfit extension, ExpressionResolver, and frontend character switcher:

`object-architecture-v0.7.0` introduces the LorebookEngine:

`object-architecture-v0.8.0` integrates ExpressionResolver, hit_zones, skin_lore, and view binding:
- `useCompanionEventBridge` now subscribes to `semantic-event` `ExpressionChanged`, routing `mood` → `setMascotMood` and `expression`/`action` → `setMascotMotionGroup`.
- `MotionController` extended with 5 new motion groups: `action_wave` (side swing), `action_nod` (head nod), `action_shake` (head shake), generic `action_*`/`expr_*` (gentle bounce), `mood_*` (idle-level pulse).
- `AppRuntime` added `"hit_zones"` settings_read scope returning current outfit hit_zones.
- Frontend `commandBus.getHitZones()` fetches hit_zones, `MascotCanvas` loads them and routes clicks by `reaction_type`: `dialogue` → `sendDialogueText`.
- `persona.rs` rewritten to use `CharacterCatalog` for active character lookup, and merges `wardrobe.yaml` outfit skin_lore with per-directory `skin_lore.yaml` from `Clothing/*/skin_lore.yaml`.
- Created sample `Clothing/泳装/skin_lore.yaml`.
- `LoreEntry` extended with `match_mode` (substring/word/regex/exact) and `case_sensitive` fields.
- DB migration 0006 adds `match_mode` and `case_sensitive` columns to `world_book`.
- `context_builder.rs` rewritten: `is_scope_active()` cross-filters `LoreEntry.scope` against `OutfitDescriptor.lore_scope` tags and active skin path.
- Enhanced trigger matching: word boundary (`\b`), regex, exact match, case-sensitive substring.
- `LoreBudget` struct controls max chars (default 2000) and max entries (default 10) to prevent context overflow.
- `MemoryService::get_memory_context_with_scope()` passes outfit lore_scope to context builder.
- Consolidator now auto-persists `new_lore` from LLM extraction to DB with `source: "consolidation"` and priority 50.
- Frontend `LoreEntry` type updated with all 11 fields.
- `SettingsTabMemory` UI now exposes match_mode, insertion_position, scan_depth, scope, and case_sensitive editors.
- 8 new unit tests for context_builder covering all match modes, scope filtering, and budget control.
- Extended `OutfitDescriptor` with `hit_zones`, `voice_groups`, `lore_scope`, and `expression_overrides`.
- Added `HitZone`, `HitRect`, `OutfitVoiceGroups` structs for data-driven click regions and voice routing.
- `CharacterObject` trait now exposes `hit_zones()`, `voice_groups()`, `lore_scope()` default methods.
- `resolve_from_voice_groups()` in `interactive_voice.rs` checks outfit voice groups before falling back to directory scan.
- New `ExpressionResolver` module: resolves mood + action + intimacy → expression_id + motion_group + bubble_tone.
- `SemanticEvent::ExpressionChanged` now carries `action` field and is emitted in `emit_semantic_events`.
- `expressions.yaml` expanded to 15 mood mappings.
- `wardrobe.yaml` expanded to 12 outfits with hit_zones and voice_groups.
- Frontend `SettingsTabAppearance` now shows a character selector grid when multiple characters exist.
- `useSettingsController` fetches `listCharacters()` and exposes `switchCharacter()`.
- `eventBus.ts` handles `CharacterChanged` UI event by reloading the page.

`object-architecture-v0.3.1` was the first runnable rs refactor checkpoint after the frontend controller split: the app builds, the protocol boundary is guarded, the Rust workspace checks and tests pass, and the rs project has its own CodeGraph index.

`object-architecture-v0.4.0` begins the renderer/window protocol loop: frontend render-region synchronization now updates backend `RenderableObject` state, returns the updated render state, emits canonical `render_region_updated` object events, and folds those events into frontend object runtime state.

`object-architecture-v0.4.1` makes frontend dialogue, speech, ASR, and vision presentation effects object-event driven: the object runtime reducer now interprets canonical payloads for dialogue tokens, mood/action changes, stream completion, TTS wav output, ASR text, vision summaries, and memory consolidation. Legacy dialogue/multimodal listeners remain available only as optional compatibility adapters.

`object-architecture-v0.4.2` moves the remaining top-level companion presentation state out of `App.tsx`: status text, system notices, floating-control visibility, keyboard/settings/voice toggles, chat input disabled state, hover delay, mascot mood, and mascot motion now live in `useCompanionPresentation`, leaving the app shell closer to a controller composition layer.

`object-architecture-v0.4.3` moves the chat-send workflow and floating-control toggle behavior out of `App.tsx`: `useCompanionChatController` now owns user prompt submission, dialogue stream startup, audio interruption, command dispatch, idle completion scheduling, and error recovery, while `useCompanionPresentation` exposes controller-level toggle methods for keyboard, settings, and voice state.

`object-architecture-v0.4.4` introduces `CompanionStage` as the dedicated visible companion stage: header badges, assistant/user bubbles, transient notices, mascot canvas, chat panel, camera preview, and control bar now compose under `Web/src/UI/CompanionStage.tsx` instead of being laid out directly in `App.tsx`.

`object-architecture-v0.4.5` tightens the stage boundary into three explicit contracts: `CompanionStageModel` for visible state, `CompanionStageRefs` for render/hit-test DOM references, and `CompanionStageActions` for user interaction callbacks. `App.tsx` now passes the stage as `{ model, refs, actions }` instead of a long list of individual props.

`object-architecture-v0.4.6` moves stage binding out of `App.tsx`: `useCompanionStageBinding` now owns stage model/action/ref assembly and toolbar render-object synchronization, including the DOM references needed by `renderer.toolbar` hit-region updates.

`object-architecture-v0.4.7` moves settings panel binding out of `App.tsx`: `SettingsPanel` now accepts typed `SettingsPanelModel` and `SettingsPanelActions`, while `useSettingsPanelBinding` assembles runtime snapshot state, settings controller state, and panel actions into that stable settings object boundary.

`object-architecture-v0.4.8` moves shell-level panel binding out of `App.tsx`: `LoadingScreen` and `DialoguePlatform` now accept typed model/action contracts, while `useShellPanelsBinding` assembles loading-screen state, platform visibility, close actions, and post-loading welcome behavior.

`object-architecture-v0.5.0` introduces the Character OS foundation:
- Unified directory structure: `Models/` renamed to `Characters/`, yaml descriptors co-located with character assets.
- `CharacterCatalog` scans `Characters/` to discover all characters with `character.yaml`.
- Bootstrap now registers all discovered characters via catalog instead of hardcoding `Elaina`.
- `AppRuntime` tracks `active_character_id` with getter/setter.
- `SettingsRead` scope `"characters"` returns character summaries and active character ID.
- `SettingsWrite` action `"switch_character"` validates and switches the active character, emits `CharacterChanged` UI event.
- Frontend `commandBus.listCharacters()` and `commandBus.switchCharacter(id)` methods.
- `UiEvent::CharacterChanged` variant with mirror support.

## Completed

- Added the formal roadmap:
  - `Docs/archive/OBJECT_ARCHITECTURE_ROADMAP.md`
- Added the core interface module:
  - `Src/Core/interface/mod.rs`
  - `Src/Core/interface/object.rs`
  - `Src/Core/interface/lifecycle.rs`
  - `Src/Core/interface/capability.rs`
  - `Src/Core/interface/provider.rs`
  - `Src/Core/interface/renderer.rs`
  - `Src/Core/interface/repository.rs`
  - `Src/Core/interface/command.rs`
  - `Src/Core/interface/event.rs`
  - `Src/Core/interface/registry.rs`
- Added `ObjectRegistry`.
- Added `DescriptorObject` as a compatibility adapter for existing services.
- Registered current bootstrap objects:
  - `runtime.elaina`
  - `database.memory`
  - `service.dialogue`
  - `service.memory`
  - `service.tts`
  - `service.asr`
  - `service.vision`
  - `engine.dialogue`
  - `engine.multimodal`
- Registered medium-term capabilities:
  - `capability.speech_synthesis`
  - `capability.speech_recognition`
  - `capability.vision_analysis`
  - `capability.desktop_capture`
  - `capability.camera_capture`
  - `capability.world_book_search`
- Registered runtime-configured providers from `RuntimeConfig.providers`.
- Added plugin manifest descriptor registration for objects, capabilities, and providers.
- Added plugin manifest security metadata (`source_id`, `trusted`, `permissions`) and surfaced declared/missing plugin capability permissions in the Security settings tab.
- Added runtime `SecurityGuard` authorization/audit events, persistent `security_audit_log` review data, and persistent scoped/expiring plugin `security_grants` with Security-tab grant/revoke controls.
- Added backend protocol v0.3:
  - `Docs/reference/BACKEND_PROTOCOL.md`
  - versioned command/result/event envelopes
  - structured protocol errors
  - operation lifecycle statuses
  - migration rules for legacy event channels
- Began executing protocol adoption:
  - Tauri dialogue, audio, TTS, and vision commands now generate protocol command IDs and correlation IDs.
  - `DialogueEngine` emits `ObjectEvent` lifecycle events for text/audio dialogue operations.
  - `MultimodalEngine` emits `ObjectEvent` lifecycle events for speech synthesis, speech recognition, and vision analysis.
  - `EventBus` mirrors legacy dialogue, multimodal, and UI events into canonical `ObjectEvent` delta/state payloads.
  - Actor-provided event contexts attach source, target, correlation ID, and causation ID to mirrored legacy events.
  - Frontend event bus can subscribe to canonical `object-event` envelopes while keeping legacy handlers.
  - Frontend operation state now tracks `ObjectEvent` lifecycle statuses by correlation ID for dialogue and media busy/error state.
  - Frontend `CommandBus` now centralizes Tauri command access for the App shell, settings/status, memory, world book, custom agent chat, speech synthesis, dialogue history, mascot layout, cursor polling, desktop capture, camera capture, and vision analysis.
  - Direct frontend `invoke(...)` usage is now isolated to `Web/src/Service/commandBus.ts`, while UI/components call named command methods.
  - Added `dispatch_app_command` as a compatibility protocol transport endpoint.
  - Frontend `CommandBus` now sends `AppCommand` envelopes through `dispatch_app_command` for dialogue text, dialogue audio, speech synthesis, and vision analysis.
  - `runtime.elaina` now implements `CommandHandler` for short synchronous runtime commands:
    - status/config/skin/memory/dialogue-history reads
    - character state updates
    - memory clearing
    - world-book read/upsert/delete
  - Frontend `CommandBus` now uses protocol envelopes for those runtime commands instead of named legacy invokes.
  - `AppRuntime::dispatch` now executes registered `capability.*` targets.
  - Frontend desktop capture and camera frame persistence now use `AppCommand` envelopes targeting `capability.desktop_capture` and `capability.camera_capture`.
  - `engine.dialogue` now handles synchronous custom-agent chat through `dialogue_custom_agent`.
  - Frontend custom agent calls now use protocol envelopes instead of the legacy `send_custom_agent_message` invoke.
  - Added `capability.interactive_voice` for pre-recorded mascot interaction voice lookup.
  - Frontend interactive voice lookup now uses a protocol envelope targeting `capability.interactive_voice`.
  - Added `capability.renderer_resource` for renderer avatar and mascot layout resource loading.
  - Frontend avatar path and mascot layout reads now use protocol envelopes targeting `capability.renderer_resource`.
  - `service.tts` now handles TTS service status/start/start-all commands through `CommandHandler`.
  - Frontend TTS service management now uses protocol envelopes targeting `service.tts`.
  - `runtime.elaina` now handles settings writes for runtime config persistence and skin switching.
  - Frontend runtime config save and skin switching now use protocol envelopes targeting `runtime.elaina`.
  - Registered `window.main` as the main Tauri shell/window object descriptor.
  - Frontend app quit, launch mode detection, and global cursor polling now use protocol envelopes targeting `window.main`.
  - Added a frontend object runtime state reducer that folds `ObjectEvent` lifecycle envelopes into UI operation effects.
  - Added a frontend runtime snapshot reducer for `runtime.elaina`-owned UI state such as character status, runtime config, skins, memory counts, world-book entries, and TTS service snapshots.
  - Added `useRuntimeSnapshot` so `App.tsx` consumes a runtime snapshot controller instead of owning the reducer wiring directly.
  - Added `useRuntimeBootstrap` so backend readiness, runtime config loading, TTS service probing, and launch-mode detection are handled by a frontend bootstrap controller instead of the top-level shell component.
  - Added `useCompanionAudio` so character audio playback, active audio cleanup, and lip-sync mouth openness are owned by a companion audio controller instead of scattered refs in `App.tsx`.
  - Added `useCompanionSpeechBubbles` so assistant/user bubble state and hide timers are owned by a companion UI controller instead of the top-level shell component.
  - Added `useCompanionDialogueStream` so bilingual streaming text buffers, action labels, dialogue finalization, and idle-finish timers are owned by a reusable companion dialogue controller.
  - Added `useCompanionEventBridge` so legacy/object event subscription, dialogue stream event handling, TTS playback events, ASR/vision feedback, and object operation tracking are owned by a companion event controller instead of `App.tsx`.
  - Added `useCompanionInputMedia` so microphone recording, camera stream/frame capture, desktop vision capture, and input media busy state are owned by a companion input controller instead of `App.tsx`.
  - Added `useCompanionInteractions` so welcome lines, hover/long-hover behavior, part-click reactions, timed roast prompts, and pre-recorded interaction voice playback are owned by a companion behavior controller instead of `App.tsx`.
  - Added `useCompanionVoice` so TTS synthesis, provider readiness checks, and legacy TTS fallback are owned by a companion voice controller instead of `App.tsx`.
  - Added `useSettingsController` so runtime config edits, settings modal data loading, TTS service management, skin switching, memory clearing, and world-book CRUD are owned by a settings/runtime controller instead of `App.tsx`.
  - Added `useWindowShell` so platform visibility, app quit, drag handling, Escape-key exit, window sizing, and always-on-top behavior are owned by a window shell controller instead of `App.tsx`.
  - Added `useToolbarRenderSync` so toolbar, chat panel, camera preview, and settings modal hit regions are synchronized as `renderer.toolbar` state instead of being calculated directly in `App.tsx`.
  - Initialized a dedicated CodeGraph index for the rs refactor workspace so structural exploration targets `F:\Elaina\elaina-rs` instead of the older Python-root index.
  - `window.main` now emits canonical `render_region_updated` object events after `window_click_through_update` successfully updates a backend `RenderableObject`.
  - Frontend object runtime state now recognizes renderer object events and caches the latest `render_state` per `renderer.*` object.
  - Added a Rust unit test proving render-region update events preserve command context and render-state payloads.
  - Frontend object runtime state now interprets canonical dialogue, speech, ASR, vision, and memory payload events into presentation effects.
  - `useCompanionEventBridge` now drives dialogue stream updates, TTS playback, ASR bubbles, vision follow-up prompts, and memory/mood updates from `ObjectEvent` effects instead of primary legacy dialogue/multimodal callbacks.
  - Legacy dialogue and multimodal channel handlers are now optional compatibility adapters in the frontend event bus.
  - Added `useCompanionPresentation` so companion status text, system notices, control visibility, chat input state, mascot mood, and mascot motion are owned by a presentation controller instead of `App.tsx`.
  - `App.tsx` now composes controllers without declaring local React state directly.
  - Added `useCompanionChatController` so prompt submission and dialogue-start orchestration are owned by a chat controller instead of `App.tsx`.
  - `useCompanionPresentation` now exposes keyboard/settings/voice toggle methods, including voice-disable audio cleanup, so `ControlBar` actions no longer require inline shell logic.
  - `App.tsx` no longer imports `commandBus` directly.
  - Added `CompanionStage` so the main companion scene is a dedicated UI composition boundary instead of inline `App.tsx` JSX.
  - `App.tsx` no longer imports the individual companion stage widgets (`HeaderBadges`, `SpeechBubble`, `UserSpeechBubble`, `MascotCanvas`, `ChatPanel`, `CameraPreview`, `ControlBar`) directly.
  - `CompanionStage` now exposes typed `model`, `refs`, and `actions` contracts so the visible stage behaves like a single frontend object boundary.
  - Added `useCompanionStageBinding` so stage binding, stage DOM refs, and toolbar render synchronization are owned by one controller instead of `App.tsx`.
  - `SettingsPanel` now exposes typed `model` and `actions` contracts instead of a long list of loose props.
  - Added `useSettingsPanelBinding` so settings panel state/action assembly is owned by a binding controller instead of `App.tsx`.
  - `LoadingScreen` now exposes typed `LoadingScreenModel` and `LoadingScreenActions`.
  - `DialoguePlatform` now exposes typed `DialoguePlatformModel` and `DialoguePlatformActions`.
  - Added `useShellPanelsBinding` so loading and dialogue-platform shell panel assembly is owned by a binding controller instead of inline `App.tsx` JSX callbacks.
  - Added `npm run check:protocol` to guard the frontend boundary: `CommandBus` is the only frontend Tauri invoke caller, and it may only invoke `dispatch_app_command`.
  - Legacy `dialogue-event`, `multimodal-event`, and `ui-event` remain available for current frontend compatibility.
- Added Tauri registry inspection commands:
  - `get_registered_capabilities`
  - `get_registered_providers`
- Routed desktop capture and camera frame persistence through capability objects.
- Added Tauri command:
  - `get_registered_objects`
- Added workspace-level architecture folders:
  - `Interface`
  - `Main`
  - `Engine`
  - `Service`
  - `Loader`
  - `Renderer`
  - `UI`
  - `Database`
  - `Plugin`
  - `Shared`
- Added first crate-level layer landing zones:
- `Src/Core/mainlayer`
- `Src/Core/plugin`
- `Src/Core/shared`
- `Src/Tauri/bridge`
- `Src/Tauri/command`
- `Src/Tauri/event`
- `Src/Tauri/window`
- `Src/Tauri/tray`
- `Src/Web/Interface`
- `Src/Web/Main`
- `Src/Web/Engine`
- `Src/Web/Service`
- `Src/Web/Renderer`
- `Src/Web/UI`
- `Src/Web/Shared`
- Moved the temporary workspace-level architecture folders under `Src`.
- Moved all former source roots into the unified source root:
  - `core/src` -> `Src/Core`
  - `tauri/src` -> `Src/Tauri`
  - `web/src` -> `Src/Web`
- Updated Cargo and Vite/TypeScript/Tailwind entry points to use the unified source root.
- Consolidated workspace structure by moving Cargo workspace manifests (`Core/Cargo.toml`, `Tauri/Cargo.toml`) directly into `Src/Core/` and `Src/Tauri/` directories, removing root-level configuration folders.
- Normalized project directory casing to PascalCase (`Core`, `Tauri`, `Web`, `Docs`, `Src`), while preserving standard casing for configuration files (like `tauri.conf.json`, `Cargo.toml`).
- Cleaned up obsolete duplicate source files at the root of `Web/` to avoid development confusion.


## Validation

The v2.3.0 pass was source-validated: `cargo check --workspace`, `cargo test -p elaina-core`, and `npm run check:protocol` all pass. `npm run build` still needs verification for the frontend Web bundle.

`cargo fmt --check` parses the Rust sources far enough to produce formatting diffs, but the repository has pre-existing rustfmt drift in unrelated files, so it is not currently a clean formatting gate.

The expected current runtime gate is: `settings_read { scope: "readiness_gate" }` reports `object-architecture-v3.0.0` and includes all v3 transition checks.

Soak tests in `service/soak_tests.rs` are all `#[ignore]` and require real services/hardware. Run with `cargo test --workspace -- --ignored`.

CodeGraph for `F:\Elaina\elaina-rs` may be temporarily unavailable if its SQLite database is locked by the watcher.

Live provider tests are marked ignored because they require network/API access.

## Why This Matters

This version creates the stable vocabulary for future refactors:

- `AppObject`
- `Lifecycle`
- `Capability`
- `Provider`
- `RenderableObject`
- `Repository`
- `AppCommand`
- `ObjectEvent`
- `ObjectRegistry`

Future features should attach to this object layer instead of being added directly into large UI, command, or database files.

## Next Version Target

`object-architecture-v5.5.0` (Life OS)

The v4 companion platform push is closed at `object-architecture-v4.4.0`. Elaina has a body and tools: object protocol, task/action loop, scheduler, proactive modes, World artifacts, browser, memory explainability, and semantic event pipeline.

The next line of work was tracked in [V5_ROADMAP.md](./V5_ROADMAP.md): v5.x gives Elaina a **mind and life** — internal state that evolves independently of user input, emotions with inertia, private thoughts, time awareness, relationship evolution, autonomous intentions, life narrative, and environmental awareness.

The active v4 push is closed:
- `settings_read { scope: "readiness_gate" }` now returns `object-architecture-v5.5.0` and includes Lumos engine, internal monologue, daily rhythm, relationship model, and LifeIntent checks.
- `settings_read { scope: "v4_release_gate" }` returns `object-architecture-v4.4.0` with `ready == true`.
- `settings_write { action: "write_v4_release_evidence" }` writes a final v4 evidence report.
- `npm run smoke:v4-release` writes v4 release evidence and fails if the gate is not ready.
- The semantic event surface is now schema-gated through `semantic_event_schema_manifest()` and covers the required v4 events: `MessageRawReceived`, `ReplyParsed`, `WorldInfoInjected`, `ActionExtracted`, and `VoiceTextReady`.

### v5.0 Lumos Engine Foundation

The V5 line begins. The Lumos Engine adds a persistent internal state model that ticks alongside the scheduler:

- **LifeState**: needs (curiosity, expression, connection, rest), emotion vector (valence/arousal), energy level, time context, relationship snapshot.
- **LumosEngine tick**: runs every 60s from the Tauri scheduler loop, evolves internal state, persists to `Characters/Elaina/World/Life/life_state.json`.
- **Dialogue interaction feedback**: successful text/audio dialogue commands call `record_life_interaction()`.

### v5.1.0 Emotion & Drive Maturity

- **Emotion event trace**: LifeState records the latest event that perturbed emotion.
- **Expression Advice**: `life_state.expression` exposes mood, expression id, motion group, voice tone, dialogue style, and trace metadata.
- **Event wiring**: dialogue compliments/criticism and task completion/failure perturb LumosEngine.
- **OS Console dashboard**: needs, emotion, energy, time, and expression advice are visible in the Life OS panel.
- **No new privilege**: the Lumos engine produces intentions; the existing scheduler, task system, and security model execute them.
- **Release hygiene**: all existing v4.4 gates must stay green. New gates cover life state persistence, emotion decay, need cycles, and energy model.

### v5.2 Internal Monologue

- **Private ring buffer**: `InternalMonologue` persists up to 200 local entries inside LifeState.
- **Typed thoughts**: entries are `reflection`, `observation`, `desire`, `worry`, `curiosity`, or `memory_trigger`.
- **Trigger references**: every entry records mood, valence/arousal, dominant need, need values, energy, time phase, idle minutes, and tick count.
- **Event generation**: compliments create positive reflection entries; criticism/task failure creates worry; long idle and threshold shifts create observations/desires.
- **Explicit read scope**: `settings_read { scope: "internal_monologue" }` supports `limit` and `kind` filters and reports `promoted_to_dialogue: false`.
- **OS Console viewer**: recent private thoughts are visible as a read-only diagnostic surface.

### v5.3 Time Awareness & Daily Rhythm

- **Local phase detection**: `TimeContext` derives morning/afternoon/evening/night from local offset instead of raw UTC.
- **Daily rhythm profiles**: morning is gentle/curious, afternoon focused/quiet, evening warm/reflective, and night soft/minimal.
- **Behavioral influence**: rhythm profile adjusts emotion decay baselines, energy recharge/drain multipliers, weighted dominant needs, dialogue style, and proactive weight.
- **Absence awareness**: `AbsenceLevel` distinguishes just-seen, short idle, long idle, day absence, and multi-day absence; a 3-day absence produces a different greeting context than 30 minutes.
- **Prompt contract**: dialogue prompt builder injects only public time context and keeps private thoughts out of dialogue/TTS.
- **Scheduler adaptation**: `idle_proactive_greeting` adds rhythm, season, and absence guidance before creating the dialogue action step.
- **OS Console dashboard**: Life OS now shows local hour, absence, days away, rhythm profile, greeting style, and seasonal hint.

### v5.4 Relationship Evolution Engine

- **Relationship state**: `LifeState.relationship` persists intimacy, trust, shared experience count, daily interaction density, streaks, key shared memories, and milestones.
- **Phase thresholds**: relationship score maps to `stranger` (0), `acquaintance` (5), `companion` (32), `close_friend` (58), and `intimate` (84).
- **Behavior profile**: phase changes dialogue warmth, proactive multiplier, self-disclosure level, teasing permission, physical distance, and expression bias.
- **Milestones**: first compliment, first shared task, first long conversation, 7-day streak, and 30-day streak are tracked as `relationship_milestone` events.
- **Private continuity**: milestones push `memory_trigger` monologue entries without being injected into dialogue by default.
- **OS Console dashboard**: Relationship OS shows phase, metrics, behavior profile, key shared memories, and milestone timeline.

### v5.5 Autonomous Intention Engine

- **Intent state**: `LifeState.intents` persists active `LifeIntent` records and bounded history.
- **Intent kinds**: `greet`, `ask_question`, `share_thought`, `suggest_activity`, `check_on_user`, `explore_interest`, and `rest`.
- **Deterministic generation**: given the same LifeState and timestamp, idle time, curiosity, expression, connection, energy, time phase, and relationship state produce the same ranked intent set.
- **TTL lifecycle**: pending and queued intents expire into history if not executed in time.
- **Scheduler bridge**: runtime ticks convert allowed pending intents into `runtime.life_intent` tasks and action plans without bypassing the existing queue.
- **Mode policy**: Focus/Quiet suppress non-critical intents; critical check-ins can still be queued, and rest suppresses competing impulses.
- **OS Console dashboard**: Life Intents shows active queue, priority, task/plan ids, expiry, suppression, and recent history.

### v5.6 Coding-Agent Orchestration (Backend Complete; Mobile Productization Next)

- **Coding-tool adapter trait**: `CodingToolAdapter` in `interface/coding_adapter.rs` is the stable boundary between Elaina core and external tools (Codex, Claude Code, and MCP bridge/server adapters). Implemented by `infra/coding_agent`, consumed by `service/coding_agent`.
- **Session data model**: `CodingAgentSession` (17 fields, 9 lifecycle statuses), file-backed store reading from `.elaina/coding_sessions/*/session.json`, and settings-read recovery are implemented.
- **Adapter registry**: `AdapterRegistry` stores `Arc<dyn CodingToolAdapter>` instances injected by bootstrap. Three adapters are registered: fake (always installed), codex, claude_code (detect via `which`/`where`).
- **Registered coding-agent capabilities**: nine descriptors are registered: read status, read log tail, start session, send message, cancel session, collect diff, collect artifacts, approve step, and discard session. Write capabilities use the dual-role `Capability` + `CommandHandler` pattern.
- **Session process foundation**: `SessionProcess` can spawn and monitor local CLI subprocesses with append-mode logs and Windows process-tree cancellation. Codex and Claude Code both call `SessionProcess::spawn()` and persist PID metadata in `session.json`; follow-up messages can also spawn logged local CLI follow-up commands in the session worktree.
- **Git worktree and diff helpers**: worktree creation/removal, bounded diff collection, changed-file listing, and shortstat helpers are wired into session start and review capabilities. Session ID is generated once before worktree creation and passed into adapters.
- **Approval model foundation**: 8 approval kinds (`StartSession`, `MergeToBase`, `Commit`, `Push`, `Reset`, `Delete`, `DependencyInstall`, `DangerousCommand`) are modeled and tested. `capability.coding_agent_approve_step` is registered; start-session, commit, merge, delete, push, reset, dependency-install, and dangerous-command have concrete paths. Dependency-install/dangerous-command execute through `spawn_logged_command` when the pending approval context carries a concrete command string; otherwise the decision is recorded without blocking the session.
- **Pending approval persistence**: `capability.coding_agent_collect_diff` writes a commit pending approval into `session.json` when a session worktree has changed files, and `approve_step` removes it after approve/reject while preserving adapter-owned JSON fields such as PID metadata.
- **Dialogue intent detector**: `coding_intent.rs` keyword gating and adapter preference detection are implemented and called by `DialogueService`. High-confidence coding requests create a persisted planned session and start-session pending approval; approving that request starts the adapter through the runtime-guarded `coding_agent_approve_step` path.
- **Settings read surface**: `coding_agent_sessions` and `coding_agent_session` scopes with `limit` and `include_archived` filters are implemented.
- **Frontend command surface**: `Web/src/Service/commandBus.ts` exposes typed coding-agent methods for session list/read, status/log, start, send-message, cancel, diff/artifacts collection, approval, and discard through the backend protocol, including `control_result` for message delivery status.
- **Frontend operator surface**: `useSettingsController`, `useSettingsPanelBinding`, `SettingsPanel`, and `SettingsTabOSConsole` expose an OS Console Coding Agents panel with session counts/list/detail, log tail, diff/artifacts/control-result, diagnostics, start confirmation for non-fake adapters, inspect, message, cancel, structured PlanCardPreview pending approval approve/reject, and discard controls.
- **Read-only capabilities**: `capability.coding_agent_read_status` + `capability.coding_agent_read_log_tail` are registered with `agent_usable: false`, `dialogue_routable: true`, and `mobile_requestable: true`.
- **Protocol route**: `BACKEND_PROTOCOL.md` now records the coding-agent command targets, session settings scopes, event payload expectations, PC/mobile command parity, mobile command-envelope normalization, Tauri mobile dispatch entrypoint, approval rules, and MCP extraction boundary.
- **Current gap**: the coding-agent backend is executable and verified. The QQ/message-channel connector now has a local TypeScript sidecar foundation, so productization moves to real QQ sandbox smoke, dedicated mobile app, LAN/remote pairing and device registry, WebSocket/SSE event streaming, MCP JSON-RPC/server extraction, and WSL/Sandbox isolation. The mobile product route is tracked in [MOBILE_APP_CONTROL_PLANE_PLAN.md](../programs/MOBILE_APP_CONTROL_PLANE_PLAN.md), and the social connector route is tracked in [SOCIAL_ACCOUNT_AGENT_PLAN.md](../programs/SOCIAL_ACCOUNT_AGENT_PLAN.md).

### v5 runway

- **v5.0 Lumos Engine Foundation**: core tick loop, LifeState schema, emotion/need/energy models, persistence.
- **v5.1 Emotion & Drive Maturity**: emotion blending, trigger rules, expression mapping, need priority resolution.
- **v5.2 Internal Monologue**: private thought stream, threshold-triggered generation, ring buffer persistence.
- **v5.3 Time Awareness & Daily Rhythm**: time phase detection, rhythm profiles, seasonal awareness, time-since-interaction.
- **v5.4 Relationship Evolution Engine**: relationship phases, intimacy/trust metrics, milestones, behavior adaptation.
- **v5.5 Autonomous Intention Engine**: LifeIntent generation from internal state, intent competition, scheduler integration.
- **v5.6 Coding-Agent Orchestration**: external tool coordination, session lifecycle, worktree isolation, diff review, approval gates.
- **v5.7 Life Narrative & Self-Reflection**: daily diary (World artifacts), growth markers, self-reflection cycle.
- **v5.8 Environmental Awareness**: user presence tracking, activity pattern learning, screen context (permission-gated).
- **v5.9 Life OS Release Candidate**: integration, 30-day soak simulation, life state migration, release evidence.

### v5.0 acceptance gates

- `cargo check --workspace`
- `cargo test -p elaina-core`
- `npm run build`
- `npm run smoke:readiness` reports `ready == true` with Lumos engine check.
- Life state persists across restarts and evolves with idle time.
- All v4.4 gates still pass.

## File Organization Guidelines

The decision to split a file is driven by three questions, in descending order of importance:

1. **Mixed responsibilities?** — Does the file serve more than one distinct concern? (A "concern" means: if someone describes what this file does, would they need the word "and"?)
2. **Bug-prone boundaries?** — Are there implicit ordering dependencies, duplicated logic, or cross-cutting state that would benefit from an explicit interface?
3. **Hard to read/maintain?** — Does a developer need to scroll past 300 lines of unrelated code to find what they're editing?

Line count is **not** a primary criterion. It is a trailing indicator — a file with mixed concerns *tends* to be long, but length alone doesn't make a file bad. Rust files carry more lines than equivalent logic in other languages due to type annotations, derive macros, trait impls, and `#[cfg(test)]` modules; these add line count without adding cognitive load.

| Signal | Lines | What it means |
|--------|-------|---------------|
| ✅ Clean | < 500 | Unlikely to be hiding mixed concerns |
| 🟡 Check | 500–800 | Worth asking the three questions above on each touch, but do not split solely for line count |
| 🔴 Investigate | > 800 | High probability of mixed concerns — investigate, but the fix may be *design change* (extracting an interface, registering handlers) rather than *file cutting* (splitting one large coherent module into many small ones) |

The correct outcome of an 🔴 investigation might be: "this file is 900 lines of a single well-scoped abstraction; leave it alone." The wrong outcome is always: mechanical line-cutting that replaces one large coherent module with several small files that expose intricate cross-module contracts. A 600-line file with one responsibility is better than five 120-line files whose relationships you have to reconstruct.

Current red investigate candidates (not automatic split targets):
- `Web/src/Service/commandBus.ts` — protocol facade; split only if command families can be separated without weakening the single frontend command boundary.
- `crates/core/src/service/coding_agent/capabilities.rs` — coding-agent capability handlers; split only along stable handler/action families.
- `crates/core/src/service/agent/capabilities.rs` — agent capability registration/execution surface; split only if descriptor registration and execution responsibilities can be separated cleanly.
- `Web/src/Service/useSettingsController.ts` — settings controller facade; split only if settings sections already have independent state/control ownership.
- `crates/core/src/service/dialogue/service.rs` and `crates/core/src/engine/life/mod.rs` — investigate on touch; preserve cohesive orchestration if no mixed responsibility is found.

Previously investigated and resolved:
- `database/sqlite_memory` (was 865 lines, one file) — split by design: `MemoryRepo` trait decomposed into `MemoryRepo` + `SecurityLedger` + `TaskLedger`, implemented in `sqlite_memory/mod.rs` (594), `security.rs` (223), `task.rs` (107). The three domains shared no tables and no cross-calls.
- `interface/runtime` (was 2763 lines) — split by responsibility into 7 submodules.
- `interface/runtime/settings.rs` (708 lines) — 🟡, not 🔴. Single responsibility. Kept as-is.

## Maturity Roadmap

### v2.1: Daily-Use Entry And Diagnostics

Goal: make the existing OS kernel understandable and recoverable for a normal operator.

Deliverables:

- First-run setup wizard for model provider, TTS provider, active character, voice service policy, and scheduler policy.
- OS Console diagnostics export.
- Readiness gate details mapped to concrete repair actions.
- Explicit display of scheduler persistence, service logs, active character health, plugin grants, and failed task/action plans.

Acceptance:

- A fresh machine can reach `readiness_gate.ready = true` through guided setup.
- A failed TTS service can be diagnosed and restarted without reading logs manually.
- A user can tell why the system is not ready from the OS Console alone.

### v2.2: Protocol Closure

Goal: remove the remaining bypasses so the object protocol is the only feature boundary.

Deliverables:

- Managed window open/close routed through `window.*` protocol commands instead of raw frontend `invoke`.
- Legacy event channels kept only as compatibility adapters.
- Every started operation emits exactly one terminal `ObjectEvent`.
- Dialogue, TTS, ASR, vision, scheduler, and plugin calls share consistent cancellation, timeout, and error semantics.

Acceptance:

- `npm run check:protocol` also guards window/managed-window paths.
- No new feature directly calls Tauri invoke outside the protocol bus.
- User interruption maps to `cancelled` with correlation IDs preserved.

### v2.3: Interaction Pipeline Maturity

Goal: make role output deterministic, speakable, and extensible.

Deliverables:

- Reply pipeline status synchronized with implementation.
- Structured parsing for display text, voice text, mood, action, expression, and lore signals.
- Deterministic world-info/lore injection order.
- Expression/motion controller separated from generic presentation state.
- Outfit/skin keywords activate scoped lore and expression overrides.

Acceptance:

- Chinese-only or malformed Japanese never reaches JP-Extra TTS.
- Action/narration/inner voice never enters spoken text.
- Renderer, TTS, memory, and expression systems consume separate event fields rather than parsing display text.

### v2.4: Proactive Personal OS

Goal: move from passive companion to controlled proactive assistant.

Deliverables:

- Scheduler policies for startup self-check, memory consolidation, idle greeting, visual follow-up, and user-defined recurring tasks.
- Safe auto-execution only for trusted, low-risk jobs; sensitive jobs remain queue-only until approved.
- Modes such as focus, quiet, companion, and maintenance.
- Task/action-plan history surfaced as a timeline.

Acceptance:

- The system can create, execute, audit, and persist a useful daily task without frontend hand-holding.
- Idle and scheduled behavior respects mode, permissions, and user activity.

### v2.5: Reliability And Recovery

Goal: survive long-running daily use.

Deliverables:

- Soak tests for TTS services, camera capture, desktop capture, dialogue provider, scheduler loop, and database persistence.
- Service supervisor policies for restart limits, log rotation, degraded state, and recovery attempts.
- SQLite backup/restore and migration verification.
- Corrupt scheduler-state recovery.
- Diagnostics bundle suitable for bug reports.

Acceptance:

- Overnight idle run does not leak tasks, lock UI state, or accumulate unbounded logs.
- Service failure becomes visible, recoverable, and audited.

### v3.0: Mature Daily Role OS

Goal: a non-developer can install, configure, use, update, diagnose, and trust the system.

Deliverables:

- Installer/update path.
- Permission center for plugins and sensitive capabilities.
- Multi-character and multi-profile management.
- Stable backup, restore, and migration flow.
- Release gate covering compile, tests, frontend build, protocol boundary, runtime readiness, and at least one soak suite.

Acceptance:

- A clean install can become usable without editing config files.
- Routine failures are repairable from the UI.
- The system can run as a daily companion OS rather than a development build.

## Status Page Before 0.2.0 (2026-10-05)

The last `OBJECT_ARCHITECTURE_STATUS.md`, kept verbatim with demoted headings
when `STATUS.md` replaced it during the 0.2.0 cleanup.

### Object Architecture Status

#### Current Version

`object-architecture-v5.8.0`

This page records current release-relevant truth. Historical version-by-version
notes are preserved in
[OBJECT_ARCHITECTURE_STATUS_HISTORY.md](./OBJECT_ARCHITECTURE_STATUS_HISTORY.md).

#### Verification Records

The full-project snapshots below are historical, beginning on 2026-06-15; their
counts and artifact hashes do not describe the current checkout. Recent scoped
configuration, provider and settings verification is recorded in
[Structure and Configuration Refactoring](../reference/CORE_INTERNAL_BOUNDARY_STANDARD.md#structure-and-configuration-refactoring-2026-09-24).
Documentation/configuration retirement is recorded in
[Documentation Governance](./DOCUMENTATION_GOVERNANCE_HISTORY.md#update-record-retired-documentation-and-configuration-2026-09-24).

##### Historical Full-Project Baselines (2026-06-15 and V6.1)

- `npm run build`: passed, including protocol, window-shell, speech lifecycle,
  release, Linux compatibility, and core-boundary gates.
- `cargo fmt --check`: passed.
- `cargo check --workspace`: passed.
- `cargo test -p elaina-core`: 417 passed, 7 ignored.
- `cargo test --workspace`: passed, including 2 Tauri tests.
- Debug and release Tauri builds: passed.
- Exact release executable remained alive through a 60-second process sample
  at approximately 34.6 MB working set; production LifeState stayed unchanged.
- Startup release artifact matched source SHA-256
  `47DA42BE159E2537221CBD472AD327F12626F509A85A55A4DFB198D9F972C75F`.
- Native settings clicking was not executed because the user explicitly
  prohibited Computer Use. The same flows passed through the governed
  protocol acceptance smoke.
- V6.1 Authoritative Werewolf verification passed the frontend release build,
  workspace check, 11 focused Werewolf tests, 163 Activity tests, deterministic
  restart/migration runtime coverage, debug/release builds, and Startup hash
  synchronization. Full workspace tests remain at 788 passed, 1 pre-existing
  unrelated TTS `Instant` overflow failure, and 7 ignored.

#### Current Architecture

##### Object Runtime

- `AppRuntime::dispatch` is the governed command boundary.
- Object events carry correlation, operation status, and terminal outcomes.
- Capability execution remains registration-, policy-, and audit-driven.
- Runtime, domain, engine, service, interface, infra, renderer, and plugin
  ownership follow
  [CORE_INTERNAL_BOUNDARY_STANDARD.md](../reference/CORE_INTERNAL_BOUNDARY_STANDARD.md).

##### Life OS

- `v5.1.0` introduced emotion and drive maturity with **Expression Advice** for
  mood, expression, motion, voice tone, and dialogue style.
- **v5.4 Relationship Evolution Engine** persists intimacy, trust, shared
  experience, milestones, and phases through `close_friend` and `intimate`.
- **v5.5 Autonomous Intention Engine** generates bounded LifeIntents and applies
  proactive-mode policy; **Focus/Quiet** suppress non-critical intentions.
- Daily rhythm, internal monologue, narrative, environment awareness, and
  relationship state co-tick under the Lumos engine.
- Deterministic 30-day evidence passed all 11 invariants with stable hash
  `0471A88E8B7EB78D`.
- Protocol acceptance passed environment permission, truthful/idempotent
  ForceTick, diary retry visibility, LifeIntent terminal history, restart
  persistence, and confirmed ResetState.
- Lumos v5 is complete and preserved in
  [V5_ROADMAP.md](./V5_ROADMAP.md).
- The active product route is
  [V6_ROADMAP.md](./V6_ROADMAP.md): V6.0 Activity Runtime Foundation
  and V6.1 Authoritative Werewolf Cartridge are complete. V6.2 Authoritative
  TRPG And Content Runtime is the next milestone. Stardust Activity adds a
  discrete-event LLM game framework, governed Activity runtime, native
  prompt/packaging, and game cartridge system without replacing Lumos.
- Lumos and Stardust now have separate backend ownership, execution, model/persona
  settings and cancellation lifecycles. Lumos owns daily Life/relationship/memory
  effects; the single Stardust platform owns Conversation and Activity.
- Active RP business modules, modes, contracts and loaders are retired. Saved
  conversation content/settings migrate offline into Stardust with verified
  backups; the runtime reads only the Stardust format. Windows debug Startup
  synchronization and exact-artifact background acceptance passed; see the
  [V6 ownership result](./V6_ROADMAP.md#implementation-result-record--2026-10-01).

##### Coding Agents And Control Surfaces

- Coding-agent sessions use adapter boundaries, isolated worktrees, persisted
  session state, approval records, and governed runtime capabilities.
- PC-side orchestration is implemented.
- Remaining work is MCP server extraction, stronger isolation, mobile
  productization, pairing/event transport, and external social-channel smoke.
- **[V7 Agent Runtime](./V7_AGENT_RUNTIME_PLAN.md)** — parallel platform
  track for unified agent loop, new capabilities (execute_command, execute_code,
  write_file, agent_memory), task planning, and sub-agent delegation. The shared
  agent runtime is active; the plan records implementation and follow-on work.

##### Speech And Multimodal

- The active TTS contract uses explicit provider/model identity, activation
  probes, synthesis validation, turn correlation, and late-result rejection.
- Current supported product engines are tracked by their formal IDs:
  `Style-Bert-VITS2-JPEXTRA` and `GPT-SoVITS-V2ProPlus`.
- TTS desktop acceptance remains open where native UI interaction or live
  provider availability was blocked.
- ASR uses explicit transcript fields and routes completed transcription
  through the normal user-prompt path.

##### Platform Compatibility

- The `linux_compatibility` phase is integrated into the release gate.
- Production paths derive from project-root discovery, platform directories, or
  persisted configuration rather than drive-specific defaults.
- Windows is the currently verified desktop runtime.
- Linux packaging and packaged launch acceptance remain release-checklist work.

#### Active Programs

| Program | Remaining purpose |
|---|---|
| [ARCHITECTURE_RELIABILITY_EXECUTION_PLAN.md](./ARCHITECTURE_RELIABILITY_EXECUTION_PLAN.md) | Configuration protection, typed tool outcomes, persistence recovery, memory consistency and delivery verification. |
| [AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md](./AGENT_CAPABILITY_HINT_OVER_CHARACTER_PLAN.md) | Runtime event-shape and visual acceptance for capability hints. |
| [AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md](./AGENT_CAPABILITY_RUNTIME_FIX_PLAN.md) | Close capability execution and dialogue/TTS runtime acceptance. |
| [ASR_VOICE_INPUT_FIX_PLAN.md](./ASR_VOICE_INPUT_FIX_PLAN.md) | Complete real microphone acceptance. |
| [BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md](../programs/BROWSING_SEARCH_WEATHER_INTEGRATION_PLAN.md) | Implement config-backed search and weather routing. |
| [CODING_AGENT_ORCHESTRATION_PLAN.md](./CODING_AGENT_ORCHESTRATION_PLAN.md) | MCP extraction and stronger session isolation. |
| [DOCUMENTATION_GOVERNANCE_PLAN.md](../programs/DOCUMENTATION_GOVERNANCE_PLAN.md) | Own documentation lifecycle and enforcement. |
| [GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md](./GPT_SOVITS_SPEECH_GENERATION_PIPELINE_REPAIR_PLAN.md) | Complete remaining multilingual GPT-SoVITS phases. |
| [MOBILE_APP_CONTROL_PLANE_PLAN.md](./MOBILE_APP_CONTROL_PLANE_PLAN.md) | Build pairing, event transport, and a dedicated mobile client. |
| [MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md](./MOVE_INTIMACY_MOOD_TO_COMPANION_TAB_PLAN.md) | Pending UI relocation. |
| [MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md](./MEMORY_FOOTPRINT_AND_PERFORMANCE_PLAN.md) | Reduce the default resident footprint and finish measured resource/cost controls; unused legacy degradation configuration has been removed. |
| [MODEL_CATALOG_SYNC_PLAN.md](../programs/MODEL_CATALOG_SYNC_PLAN.md) | One persisted provider model catalog shared by the Providers and Models surfaces. |
| [PSD_EXPRESSION_ANIMATION_PLAN.md](./PSD_EXPRESSION_ANIMATION_PLAN.md) | Improve expression and idle animation for the active PSD-based Web Canvas renderer. |
| [SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md](./SETTINGS_PRODUCTIZATION_EXECUTION_PLAN.md) | Continue settings information architecture and product polish. |
| [SOCIAL_ACCOUNT_AGENT_PLAN.md](./SOCIAL_ACCOUNT_AGENT_PLAN.md) | Complete external QQ/social credential smoke and productization. |
| [STARDUST_WORKBENCH_ROADMAP.md](../programs/STARDUST_WORKBENCH_ROADMAP.md) | Main product route (2026-10-05) from 0.2.0 to 1.0.0: PostgreSQL Workbench storage, conversation core, MCP tools, Coding Hub, knowledge retrieval, daily-use acceptance. |
| [TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md](./TTS_PIPELINE_REPAIR_AND_ACCEPTANCE_PLAN.md) | Own the still-open end-to-end TTS acceptance matrix. |
| [V6_ROADMAP.md](./V6_ROADMAP.md) | Activities paused 2026-10-05 after V6.2 slice 2; Workbench work continues in STARDUST_WORKBENCH_ROADMAP.md. Archived during the 0.2.0 cleanup. |

#### Known Release Risks

- V6.1 exact native process launch and manual renderer clicking remain
  unverified because the environment rejected GUI-process escalation after its
  approval usage limit was reached.
- The frontend main JavaScript chunk remains approximately 778 KB.
- CodeGraph structural reads were healthy during V6.1 implementation.
- Windows incremental compilation falls back from hard links to copies.
- Linux packaged artifact and launch verification remain incomplete.

#### Historical Records

- [Native renderer experiment](./NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md)
  and [generation retirement](./OBSOLETE_GENERATION_RETIREMENT_PLAN.md)
  preserve the shelved work and its removal; Web Canvas is the sole renderer.

- [OBJECT_ARCHITECTURE_STATUS_HISTORY.md](./OBJECT_ARCHITECTURE_STATUS_HISTORY.md)
  preserves the previous long-form status chronology.
- [V3_TRANSITION_FRAMEWORK.md](./V3_TRANSITION_FRAMEWORK.md) and
  [V3_RELEASE_EVIDENCE.md](./V3_RELEASE_EVIDENCE.md) preserve the v3
  transition.
- [V4_ROADMAP.md](./V4_ROADMAP.md) preserves the closed v4 route.
- [V5_ROADMAP.md](./V5_ROADMAP.md) preserves the completed Lumos release
  route and evidence.
- [LUMOS_RELIABILITY_AND_V58_COMPLETION_PLAN.md](./LUMOS_RELIABILITY_AND_V58_COMPLETION_PLAN.md)
  preserves the V5 reliability and release execution record.
- Completed one-off fixes and superseded plans are indexed by
  [archive/README.md](./README.md).

#### File Organization Guidelines

Split files by responsibility, dependency direction, and testability rather
than line count alone. Files over 800 lines require investigation, not automatic
splitting. Preserve cohesive orchestration when extraction would create a more
fragile cross-module contract.
