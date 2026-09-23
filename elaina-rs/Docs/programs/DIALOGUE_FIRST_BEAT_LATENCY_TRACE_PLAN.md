# Dialogue First-Beat Latency Trace Plan

Status: complete

## Objective

Explain intermittent 10–30 second waits before the first visible Companion beat and make the next occurrence attributable to a specific stage without logging prompt text, credentials, or response content.

## Evidence

- In the 2026-09-23 screenshot, memory context completes in 27 ms (37 ms total), the first valid beat appears at 28,488 ms, and the model stream completes at 29,771 ms. The wait precedes TTS.
- The local primary route uses `deepseek-flash`, explicit `thinking_mode: disabled`, and `streaming_tools: true`; a no-tool reply therefore uses one tool-capable streaming model request. The active profile has governed tools, but the screenshot shows zero executed tool calls.
- A controlled, minimal live request to the configured endpoint returned HTTP headers at 406 ms, first content at 578 ms, and completed at 672 ms. The intermittent 28-second wait is not a fixed network setup cost, but this short probe does not reproduce the production prompt.
- The existing `memory_context`, `first_valid_beat`, and `model_stream_complete` logs cannot separate HTTP header wait, provider reasoning/events, first visible content, and complete-beat parsing.

## Change

1. Add privacy-safe per-turn timings for model request start, HTTP headers, first streamed event, first reasoning event, first content delta, first valid beat, and stream completion. Include route and bounded size/count metrics, never text or keys.
2. Preserve tool governance, the streaming protocol, the route's explicit thinking mode, fallback behavior, and beat validation.
3. Add focused tests for timing state transitions and run the relevant Rust/debug build checks.

## Verification and delivery

- Run focused Rust tests and `cargo check`/debug build as appropriate.
- Run a background-silent debug smoke, synchronize `Startup/elaina-tauri-debug.exe` after the successful build, compare checksums, and update this record with results, risks, and commit name.
- Do not build Release or change the ignored live model settings.

## Results

- Added per-turn `model_request_start`, `tool_planning_complete` (legacy non-streaming route), `model_http_headers`, and `first_model_content` timing. The fused streaming route now records each HTTP request, first SSE event, first hidden reasoning event, first tool-call event, first visible content, and event-stream completion under a turn-ID tracing span. Existing `first_valid_beat` and `model_stream_complete` complete the timeline.
- The logs record only elapsed times, route/model names, tool and message counts, prompt byte length, and event presence. They do not record prompt or response text, credentials, or reasoning content.
- `cargo check -p elaina-core`: passed.
- `cargo test -p elaina-core --lib service::agent::runtime::streaming -- --test-threads=1`: 6 passed, 1 live-provider test ignored by default.
- `cargo test -p elaina-core --lib service::dialogue::service -- --test-threads=1`: 29 passed.
- Full `cargo test -p elaina-core --lib`: 994 passed, 26 failed, 12 ignored because `ELAINA_DATABASE_URL` is unset for PostgreSQL repository tests. The affected tests are unrelated to the changed stream/diagnostic path.
- `cargo build -p elaina-tauri`: passed (Debug only). `start_elaina.bat --check`: passed. A background-silent `--low-memory-sleep` startup reached `Bootstrap complete` and remained running until deliberately stopped after 15 seconds; stderr was empty. It logged a low-memory-session TTS prewarm warning, unrelated to this dialogue instrumentation.
- Synchronized `Startup/elaina-tauri-debug.exe`; SHA-256 of source and copy is `5699988F6288B9CB02B5B6FA32806AA2A3593EC066F58029345E7F3D3E11BB7F`.
- `cargo fmt --all -- --check` reports pre-existing formatting differences in unrelated files; the touched Rust files are already rustfmt-compliant. `git diff --check` passed.

## Remaining risk

The short live provider probe did not reproduce the 28-second wait. This change establishes the exact stage on the next occurrence but does not claim a provider latency reduction. Route settings, tool availability, and first-beat validation remain unchanged.

## Commit

`fix(dialogue): trace first-beat latency stages`
