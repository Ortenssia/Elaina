# Provider-Gated Streaming Tool Loop Plan

Status: complete

## Objective

Replace the ordinary dialogue `planner request -> final stream` pair with one
tool-capable streaming request when the selected model route explicitly opts in.
Preserve the full AgentRuntime governance contract and real-time bilingual
output. A content-only direct turn should make exactly one foreground LLM
request; a turn that executes one tool should make exactly two requests because
the tool result must be returned before final generation.

## Evidence and diagnosis

- Direct dialogue currently exposes the governed default profile's non-empty
  tool set, so it always performs a non-streaming AgentRuntime planning request
  before opening the final content stream.
- When no tool is selected, the planner returns the decision sentinel and its
  response is discarded. The second request repeats the full system prompt,
  memory context, history, and tool schema input.
- The active route already disables DeepSeek V4 thinking and failed implicit
  embeddings, leaving this duplicated foreground request as the largest known
  avoidable network wait.
- The SSE transport is now stateful and byte-boundary safe, but its public event
  surface exposes only `delta.content`; tool-call fragments and finish reasons
  are not represented.
- DeepSeek's current official API documents both streaming Chat Completions and
  tool calls. The integration must still verify the actual delta ordering and
  fragments before enabling the route because the published streaming schema
  does not fully spell out fragmented `delta.tool_calls` fields.

## Scope

1. Add a typed OpenAI-compatible stream event surface for content, reasoning,
   tool-call deltas, finish reasons, and usage.
2. Move SSE/event parsing into a focused provider module and keep the existing
   content-only stream API as a compatibility adapter.
3. Add strict indexed tool-call assembly for fragmented IDs, names, and JSON
   arguments; reject missing IDs/names, duplicate final IDs, ambiguous built-in
   ordering, malformed finish states, and content/tool mixing before dispatch.
4. Add `streaming_tools` to `ModelRoute`, default false. Only an explicitly
   opted-in selected route may use the fused loop; provider-name and URL guessing
   are forbidden.
5. Add an AgentRuntime streaming loop that reuses the existing tool policy,
   required budget, single-use, dispatch accounting, and message shapes.
6. Use the fused loop for direct turns with no required-first-tool contract.
   Required-first proactive turns retain the existing planner/final path until
   their degraded-result prompt can be injected before a fused final request.
7. Preserve immediate bilingual token emission for content turns. Once content
   is visible or any tool side effect starts, no transparent provider fallback
   is allowed.
8. Add deterministic request-count and policy regressions using local HTTP SSE
   servers.
9. Run a bounded live DeepSeek probe without logging credentials. Enable
   `streaming_tools: true` in this installation only if content-only and tool-call
   streams satisfy the tested exclusive-disposition contract.

## Affected surfaces

- `crates/core/src/infra/providers/mod.rs`
- `crates/core/src/infra/providers/openai_stream.rs`
- `crates/core/src/infra/providers/openai_compat_client.rs`
- `crates/core/src/infra/loader/config.rs`
- `crates/core/src/service/agent/runtime.rs`
- `crates/core/src/service/agent/runtime/streaming.rs`
- `crates/core/src/service/dialogue/chat_runner.rs`
- `crates/core/src/service/dialogue/service.rs`
- `Web/src/Service/tts.ts`
- `Web/src/Service/settings/modelRoutePolicy.ts`
- ignored local `Config/setting.yaml` route opt-in after live acceptance
- focused tests in the owning modules
- this planning record

## Compatibility and safety

- `streaming_tools` is absent/false by default. All unverified providers keep
  the current planner plus final stream behavior.
- Existing `chat_agent_stream*` callers keep their content-only stream signature
  and token order.
- Capability schemas, AgentProfile admission, runtime authorization and audit,
  per-turn budgets, iteration ceilings, single-use rules, and tool-result
  success accounting remain unchanged.
- The fused path rejects a tool delta after visible content and rejects visible
  content after a tool disposition. It never dispatches ambiguous mixed output.
- Transport/provider fallback is allowed only before any content is emitted and
  before dispatch starts. The first implementation does not add a new fallback
  after commitment.
- Tool arguments remain strings in the assistant message and pass through the
  existing governed dispatch adapter; incomplete assembled calls fail before
  dispatch.
- No release build is authorized.

## Path/OS compatibility check

- The implementation is pure Rust/HTTP and contains no platform path or process
  behavior.
- Mock servers bind loopback ephemeral ports and run on Windows/Linux/macOS.
- The local config update changes only route metadata and does not expose or
  relocate credentials.

## Implementation steps

1. Introduce typed stream events and strict SSE payload parsing.
2. Extend the HTTP client request body with optional tools/tool choice while
   preserving the old adapter.
3. Extract shared AgentRuntime tool-batch execution and add the fused loop.
4. Select the fused path only for an opted-in route and eligible direct turn.
5. Add config/Web contract coverage and deterministic local request-count tests.
6. Probe the configured DeepSeek route with one content-only and one harmless
   forced local function schema, then opt in only on acceptance.

## Verification

- Every-byte-boundary typed SSE tests, multi-index fragmented tool-call tests,
  malformed/mixed-output rejection, and request-body capture.
- Content-only fused turn: one HTTP request, zero dispatches, streamed content.
- One-tool fused turn: two HTTP requests, one governed dispatch, tool result
  preserved, final content streamed.
- Budget/single-use and non-opted route fallback regressions.
- Focused provider/AgentRuntime/dialogue tests, full core library tests, complete
  Web build, and debug-only Tauri build.
- Background live provider probe with redacted output and bounded token/tool
  schemas; record request count, finish reason, ordering, and elapsed time.
- Startup debug sync, launcher check, `git diff --check`, and target cleanup.

## Real-run plan

Use the configured official DeepSeek-compatible endpoint without printing the
API key or full config. Send a short content-only prompt and a harmless forced
`get_probe_value` function definition whose result is supplied locally. Record
only model, event kinds/order, finish reasons, request count, elapsed time, and a
short redacted final-content length. Do not execute any external capability.

Then run one normal background-silent dialogue through the synchronized debug
artifact if an existing app-native harness can exercise it without foreground
desktop automation. Otherwise record the live provider probe plus deterministic
service tests as the strongest executable evidence.

## Startup sync plan

After all gates pass, synchronize only `Startup/elaina-tauri-debug.exe`. Do not
build or modify a release executable. Clean regenerated `target` artifacts after
the Startup hash is recorded.

## Rollback and follow-up risks

- Set `streaming_tools: false` or remove the field to return immediately to the
  existing planner/final implementation without changing tool permissions.
- Provider dialects may emit content before tool calls or omit indexed fragments;
  those routes remain disabled until separately accepted.
- Required-first proactive turns remain on the proven path in this update; their
  fusion is a later additive optimization, not a compatibility shim.

## Results

- Added `ChatStreamEvent` and a stateful typed SSE decoder that preserves
  content, reasoning, indexed tool-call fragments, finish reasons, and usage
  across arbitrary HTTP byte boundaries. The existing content-only API now
  adapts this typed stream, so its caller contract did not change.
- Added strict streamed tool-call assembly. It rejects non-zero choices,
  missing/non-contiguous indexes, missing or duplicate IDs, missing names,
  malformed/non-object arguments, mixed visible content/tool dispositions,
  duplicate finish states, and unsupported finish reasons before dispatch.
- Extracted the established AgentRuntime tool-batch executor and reused it from
  both paths. Tool budgets, iteration ceilings, required-first enforcement,
  single-use checks, success accounting, AppRuntime dispatch, grants, and audit
  therefore remain on the same implementation.
- Added a provider-gated streaming loop. A content-only tool-capable turn emits
  its first stream directly as the final answer; a tool turn appends the
  assistant tool-call message and governed tool result before opening its next
  stream.
- Added `ModelRoute.streaming_tools`, default false, to Rust and Web contracts.
  Changing either provider or model clears a previously inherited opt-in unless
  the caller explicitly supplies it. Embedded defaults remain false.
- Enabled `streaming_tools: true` only for this installation's ignored local
  `reason_primary` (`deepseek-v4-flash`) after the live acceptance probe. No
  credential or response body was logged.

## Verified

- `cargo test -p elaina-core openai_stream --lib -- --nocapture`: 4 passed.
- `cargo test -p elaina-core service::agent::runtime::streaming::tests --lib -- --nocapture`:
  6 passed. The local HTTP tests assert exactly one foreground request and zero
  dispatches for direct content, and exactly two requests plus one governed
  dispatch for a one-tool turn.
- `cargo test -p elaina-core chat_runner::tests --lib -- --nocapture`: 16 passed.
- `cargo test -p elaina-core openai_compat_client::tests --lib -- --nocapture`:
  8 passed.
- `cargo test -p elaina-core model_route_ --lib -- --nocapture`: 5 passed.
- `cargo test -p elaina-core --lib`: 967 passed, 8 deliberately ignored, 0
  failed.
- `npm run build` in `Web`: TypeScript, all protocol/window/render/speech/mouth,
  release-gate, Linux, architecture-boundary gates, and Vite build passed.
  The boundary gate reported only its 28 recorded debts and no new violation.
- `cargo build -p elaina-tauri`: debug build passed. No release command ran.
- `cmd /d /c call start_elaina.bat --check`: launcher resolved the project root,
  synchronized debug executable, relay configuration, and social environment.
- `git diff --check`: passed; only Git's existing LF-to-CRLF notices were
  printed.

## Real-run result

- Windows 11, configured `deepseek-v4-flash`, explicit ignored live test
  `live_primary_provider_streams_ordered_tool_call_deltas`.
- The first request forced a harmless local probe function and produced one
  indexed `tool_calls` disposition with no visible content. The second request
  accepted the assembled assistant call plus local tool result and completed as
  streamed text. A separate content-only request kept tools present, emitted no
  tool call, and completed directly as visible content.
- All strict assertions passed. The final three-request acceptance scenario
  completed in 3.30 seconds; the earlier two-request tool-continuation scenario
  completed in 2.42 seconds. The test prints neither credentials nor response
  text and executes no external capability.
- Foreground desktop interaction and perceived UI latency were not claimed;
  deterministic request-count tests plus the real provider protocol probe are
  the background-silent executable evidence.

## Startup sync result

- Synchronized only `E:\Elaina\Startup\elaina-tauri-debug.exe` from the final
  debug build.
- Size: 42,338,304 bytes.
- SHA-256:
  `332724EF55CB02704B6B874931E44FEC75BE5215FF6E0C7A7F507829D6EEF5AF`.
- Source and Startup hashes matched. `Startup/elaina-tauri-release.exe` remained
  absent and no release build was run.
- After verification, `cargo clean` removed 4,047 files / 3.6 GiB; `target` is
  absent while the synchronized Startup debug executable remains available.

## Problems encountered

- The first live probe failed inside the restricted sandbox before reaching the
  provider. Re-running the same bounded test with approved network access
  passed; this was an execution-environment restriction, not a protocol failure.
- The first Tauri build could not populate the user Cargo registry from the
  restricted sandbox. The approved debug-only build completed normally.
- Existing Rust warnings and Vite's already-recorded single-chunk warnings
  remain outside this focused change.

## Remaining risks

- The route opt-in is capability metadata, not provider-name inference. A model
  or provider change deliberately clears it and returns to the planner/final
  path until separately probed.
- Required-first proactive turns still use the established planner/final path
  so their degraded-truthfulness system message remains ordered before final
  generation.
- Once a fused request emits visible content or dispatches a tool, it is never
  transparently replayed through another provider. The current first version
  also reports a pre-content primary setup failure instead of introducing a new
  cross-provider replay policy; removing local `streaming_tools` restores the
  previous primary/backup flow immediately.
- Background memory consolidation remains a separate post-reply model request.
  It does not gate first token but still contributes provider cost/concurrency.
- The generic `thinking` badge still uses the product wording “翻阅魔导书”; this
  update reduces the work behind it but does not rename that status.

## Commit

`perf(dialogue): fuse tool planning into response stream`

## 2026-09-23: restore the verified local fast route

The current installation's primary reasoning model changed to
`MainmodelAPI/deepseek-flash`. The settings route policy correctly cleared the
old model-specific `streaming_tools` opt-in, so ordinary tool-capable turns
again take a planning request followed by a final streaming request. The
ignored local configuration is the only intended functional change in this
follow-up; the existing provider-gated loop and UI route policy stay intact.

Before editing the route, rerun the explicit live compatibility test against
the current configured model, including an indexed tool-call response, tool
continuation, and content-only response. Compare two short ordinary requests
through the planner/final sequence and the fused sequence, recording time to
first visible content without logging credentials or response text. If the
test passes, set `streaming_tools: true` only on the current primary route.

Verify that YAML reload retains the option and the route-selection tests still
pass. Since no binary code changes are planned, leave Startup artifacts
untouched; record the final verification, remaining risks, and commit name
here. The field can be removed to restore the previous request path.

### Follow-up verification and result

- On Windows 11, `cargo test -p elaina-core
  live_primary_provider_streams_ordered_tool_call_deltas --lib -- --ignored`
  passed against the current `MainmodelAPI/deepseek-flash` route both before
  and after the configuration edit. It covered ordered streamed tool deltas,
  a tool-result continuation, and a content-only tool-capable request.
- A bounded, two-pair live comparison with the same short Chinese request and
  irrelevant tool measured first content at 1.878–2.421 seconds for the
  planner-plus-final path and 0.627–1.656 seconds for the fused path. These
  are four network observations, not a stable percentile or a desktop UI
  measurement; no credentials or response text were printed.
- Set `streaming_tools: true` on the ignored local `reason_primary` route for
  the current model. YAML reload confirmed it alongside `thinking_mode:
  disabled`. The backup route remains unmodified.
- The streaming-runtime tests passed (6 passed, 1 intentionally ignored);
  chat-runner tests passed (16 passed). `cargo build -p elaina-tauri` passed
  in debug and `elaina-rs/start_elaina.bat --check` passed.
- Source and Startup debug executable hashes both remained
  `DB877B2B4F8A30675A49EF5D5ED25747D7D5522262CB34DAFC587CE2200A63B8`;
  the 44,412,416-byte artifact required no replacement. No release build was
  made. `git diff --check` passed with only the existing LF-to-CRLF notice.
- The execution policy rejected a hidden desktop process launch, so foreground
  UI timing and spoken-audio latency remain unverified. The live protocol
  test and launcher check provide executable evidence for the request route.
  Required-first-tool turns still intentionally use the two-request path.
  Changing the selected model or provider clears this model-specific opt-in
  until the new route passes its own compatibility probe.

### Follow-up commit

`perf(dialogue): restore verified streaming route for current model`
