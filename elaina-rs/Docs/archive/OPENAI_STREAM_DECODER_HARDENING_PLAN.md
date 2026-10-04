# OpenAI Stream Decoder Hardening Plan

Status: complete

## Objective

Make OpenAI-compatible streaming lossless across arbitrary HTTP chunk and UTF-8
boundaries before adding provider-gated streamed tool calls. This slice must not
change tool admission, dispatch, final-response semantics, or enable the
experimental single-request tool loop.

## Evidence and diagnosis

- `OpenAiCompatClient::chat_agent_stream_with_thinking` currently converts each
  `reqwest` byte chunk to text independently and parses complete `data:` lines
  only inside that chunk.
- HTTP chunk boundaries are unrelated to SSE line, JSON, or UTF-8 boundaries.
  A split inside `data:`, JSON, or a multibyte Chinese character is therefore
  silently ignored or replaced, dropping reply tokens.
- The current parser silently ignores malformed JSON payloads, which can turn a
  damaged stream into an apparently successful but incomplete assistant reply.
- Streamed tool calls would carry fragmented names and JSON arguments through
  the same transport. Enabling them on this decoder would risk truncated tool
  arguments and incorrect dispatch.

## Scope

1. Replace per-chunk text parsing with a stateful SSE decoder that retains
   incomplete bytes and frames across network chunks.
2. Support LF and CRLF framing, comments/unknown SSE fields, multiple events per
   chunk, multiple `data:` lines, `[DONE]`, and a final event at EOF.
3. Decode UTF-8 only after a complete line is available and fail closed on
   invalid UTF-8 or malformed JSON data.
4. Apply a fixed buffer ceiling so a peer that never terminates a line/event
   cannot grow memory without bound.
5. Stop reading after `[DONE]` and propagate transport/decoder failures once.
6. Add deterministic pure decoder tests for every byte split point plus an HTTP
   chunked-transfer regression that exercises the production stream path.

## Out of scope

- Sending tool schemas in streaming requests.
- Parsing or dispatching tool-call deltas.
- Inferring provider stream capabilities from model names or URLs.
- Removing the existing non-streaming planner request.
- Legacy chat-runner preservation or new legacy compatibility work.

## Affected surfaces

- `crates/core/src/infra/providers/openai_compat_client.rs`
- focused tests in the same module
- this planning record

## Compatibility and safety

- The public stream method continues returning `Stream<Item = Result<String>>`
  and emits only `delta.content`; dialogue callers remain unchanged.
- Valid OpenAI-compatible SSE produces the same content tokens in the same
  order. Comments and non-`data` fields remain ignored.
- Malformed JSON/UTF-8 now returns an explicit stream error instead of silently
  losing content. This is intentional fail-closed behavior.
- The decoder will not expose reasoning text or tool deltas in this slice.
- No release build is authorized.

## Verification plan

- Pure tests over every possible byte split point for ASCII and Chinese content.
- Tests for CRLF, multiple events, multiline `data`, `[DONE]`, EOF flush,
  malformed JSON, invalid UTF-8, and buffer overflow.
- A local chunked HTTP mock proving the production `reqwest` stream survives
  deliberately split SSE/JSON/UTF-8 bytes.
- Focused provider tests, full core library tests, and a debug-only Tauri build.
- Synchronize only `Startup/elaina-tauri-debug.exe`; verify the Windows launcher
  check and confirm no release artifact was created or modified.
- `git diff --check`, targeted rustfmt, and final clean-worktree check.

## Real-run plan

No paid provider request is required. The local chunked HTTP server reproduces
the transport boundary deterministically and is stronger than relying on an
uncontrolled provider packetization pattern.

## Startup sync plan

After all tests pass, sync only the debug executable to
`Startup/elaina-tauri-debug.exe`. Do not build or modify a release executable.

## Results

- `cargo test -p elaina-core infra::providers::openai_compat_client::tests
  --lib -- --test-threads=1`: passed, 12 passed / 0 failed. The production
  request path consumed a response delivered as one-byte HTTP chunks and
  reconstructed the Chinese content exactly.
- `cargo test -p elaina-core --lib -- --test-threads=1`: passed, 960 passed /
  7 ignored / 0 failed.
- `cargo build -p elaina-tauri`: passed in the debug profile. No release command
  was run.
- Synchronized `Startup/elaina-tauri-debug.exe`: SHA-256
  `BFC0D1A6709F81F4500D153C5333BC50F1319D1CAE3486EF7A43FC09E54788EE`,
  42,231,808 bytes.
- `cmd /d /c call E:\Elaina\elaina-rs\start_elaina.bat --check`: passed.
- `Startup/elaina-tauri-release.exe` was absent before and after verification.
- `cargo clean` removed 4,045 debug-build files / 3.6 GiB. The workspace
  `target` directory is absent while the synchronized Startup debug executable
  and its hash remain intact.
- No paid or uncontrolled provider request was used; deterministic local HTTP
  chunking covered the real `reqwest` stream path.

## Changed

- Added a stateful, byte-preserving SSE decoder that carries incomplete lines,
  JSON, and UTF-8 across arbitrary network chunks.
- Added LF/CRLF framing, multiline `data:` support, EOF flush, `[DONE]`
  termination, comment/field handling, and a one-MiB retained-buffer ceiling.
- Changed malformed JSON and invalid UTF-8 from silent token loss to an explicit
  terminal stream error.
- Rewired the existing public content stream through a bounded queue and
  stateful decoder without changing its signature or enabling streamed tools.
- Added deterministic split-boundary and local chunked-transfer regressions.

## Problems encountered

- The first focused test started from an intentionally cleaned `target`, so the
  initial one-second command wrapper expired while dependencies were compiling.
  Rerun it with a bounded yielding command; the test itself completed normally.
- Review identified repeated front-draining of the byte buffer as avoidable
  quadratic work when one network chunk contains many lines. Switch to a cursor
  and drain once per push before full verification.

## Remaining risks

- The planner and final response remain separate requests until typed tool-call
  deltas and explicit provider capability gating are implemented.
- Provider-specific SSE dialect differences beyond the OpenAI-compatible
  `data:` contract remain unsupported unless explicitly added and tested.
- This decoder intentionally exposes only `delta.content`. The next performance
  slice still needs typed tool-call deltas, explicit provider capabilities, and
  no-fallback-after-output/side-effect rules before planner/final fusion is safe.

## Commit

`fix(stream): preserve SSE data across network chunks`
