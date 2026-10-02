# Companion Emotion Decoration Repair Plan

## Status

Completed implementation and verification — 2026-10-02.

## Scope and diagnosis

Restore practical Emoji and kaomoji output for Lumos while preserving plain
speech and the restrained/natural/lively preferences. The default natural prompt
discourages decorations without giving concrete usage examples. Persona and
Spoken Beat wording also equate visible text with literal spoken words. In
streaming dialogue, the lively fallback runs only after CompanionBeat events
have already reached the frontend; the visible beat and final stored reply can
therefore disagree. The existing fallback is one fixed, mood-independent face,
and its detector mistakes ordinary parenthetical text for decoration.

## Affected surfaces and implementation

1. Clarify the shared prompt catalog, Lumos output contract, and persona boundary:
   Emoji/kaomoji decorate display text, with examples and situational guidance;
   `speech` remains plain, semantically equivalent spoken text. Respect serious
   contexts and restrained mode; retain the current default style.
2. Apply the existing style preference in the Companion parser before emitting
   or storing beats. Lively mode fills a missing decoration once per turn using
   a deterministic, mood-aware choice of Emoji or kaomoji. Natural mode preserves
   model choices. Keep decoration handling idempotent in the final pipeline.
3. Improve complete-decoration recognition/removal without treating ordinary
   parenthetical prose as a face or leaving emoji sequence fragments.
4. Add production parser/emitter/pipeline regressions and a headless actual
   speech-bubble check for decorated display versus plain speech.

## Compatibility and ownership

No new wire fields, settings keys, schemas, dependencies, or platform-specific
production paths. Use the current effective style resolution and project-root
prompt reload. Preserve existing explicit restrained settings. Changes to the
shared wording can guide Stardust generation, while Lumos streaming decoration
remains in the Lumos parser. Preserve all unrelated Stardust, package, and `V6_ROADMAP.md` work. Verify a
Git HEAD snapshot with only this task overlaid because concurrent incomplete
Stardust edits currently make the shared checkout fail compilation.

## Verification and real run

- Focused `cargo test -p elaina-core` for decoration, Companion parser/emitter,
  prompt construction, and TTS cleaning. Exercise fragmented/multi-beat streams,
  existing Emoji/kaomoji, mood-aware fallback, bounds, normal parentheses,
  restrained removal, and matching emitted/final text with unchanged speech.
- Build the touched layers; run `cargo check --workspace` and the complete Web
  build/gates if frontend verification or production code is changed.
- Run a background loopback production dialogue/provider integration and actual
  headless SpeechBubble rendering with isolated state. If a bounded live model
  probe is available, record its observed display/speech separately from fixture
  guarantees; do not infer model behavior from prompt string assertions.
- Build/deploy Debug through `scripts/deploy-debug.ps1 -NoRestart`, verify
  exact-artifact assets/behavior with a dedicated background route, and record
  limitations. The previous broad reliability smoke's unrelated managed Code
  initialization timeout must not be reported as passing.
- `git diff --check`, task-only commit, `git push`.

## Startup sync and rollback

Sync only the verified Debug executable to repository-root Startup using the
versioned deployment script. Revert and rebuild to roll back. Natural-mode
decoration frequency remains model-dependent; lively fallback guarantees a
display decoration without altering speech. Serious-context quality and
foreground font/audio appearance require separate evidence.

## Results

Implemented the prompt/persona/contract corrections, mood-aware fallback, and
style handling before CompanionBeat emission/storage. The production frontend
already preserves decorations in natural/lively mode; no production UI change
was necessary. Added a reusable headless browser/private Tauri fixture script.

Verification (Windows native tools; isolated Git `2ed69c1` plus task overlay):

- Isolated Windows `cargo test -p elaina-core emotion_decoration --lib`:
  9 passed, including configured-style resolution and prompt contracts.
- `node Web/scripts/check-emotion-decoration.mjs`: 24 passed using the actual
  event parser, dialogue hook, and SpeechBubble; Chinese display retains full
  Emoji/kaomoji while Japanese speech remains plain. Restrained fixture events
  use the backend parser's already-cleaned contract, not an assertion that the
  legacy frontend sanitizer preserves ordinary parenthetical prose.
- Complete isolated `npm --prefix Web run build`: passed all configured gates
  and Vite. Existing dynamic-import/chunk-size warnings remain.
- Shared-checkout compilation failed on unfinished unrelated Stardust modules;
  those changes were preserved. Task source hashes match the isolated overlay.
- A real configured external-model probe was rejected by automatic approval
  review because the destination/trust and authorization to send prompt/input
  were not explicit. No external model request was made. A loopback provider
  probe uses only default configuration, public persona and synthetic input.

- `cargo test -p elaina-core service::dialogue::companion_stream --lib`:
  6 passed; fragmented/multi-beat streams, early model decoration, one late
  fallback, restrained cleaning, and emitted/stored equality.
- `cargo test -p elaina-core companion_decoration_reaches_live_events --lib`:
  1 passed; actual EventBus/CompanionBeat emission matches final Chinese display
  for all three styles and leaves Japanese speech unchanged.
- `cargo test -p elaina-core service::dialogue::prompt_builder --lib`:
  10 passed. `cargo test -p elaina-core service::speech::tts_preflight::text
  --lib`: 3 passed. These filters overlap with earlier prompt tests; counts are
  per command, not a unique-test total.
- `cargo check --workspace`: passed.
- Offline native Rust probe with a listener bound to `127.0.0.1` used the
  production persona/prompt builder, provider factory, HTTP SSE decoder and
  Companion parser. Three styles passed with deliberately fragmented SSE bytes:
  natural retained `ヽ(・∀・)ﾉ`, lively added `😊` before emission, restrained
  removed a complete joined emoji plus `QAQ`; live and stored beats matched and
  Japanese speech remained `お帰りなさい。`. No real provider/config/memory was used.
- Versioned `scripts/deploy-debug.ps1 -NoRestart -SkipWeb`: passed after the
  complete Web build; current embedded UI verified and Startup SHA-256 matched.
  No running Startup copy was stopped and no foreground relaunch occurred.
- `node Web/scripts/check-emotion-decoration.mjs --native-fixture <output>` plus
  `scripts/check-native-companion-layout.py <Startup exe> <output>`: exact newly
  deployed Startup artifact passed all 24 bubble/event/speech cases on a private
  Windows desktop, exit 0. The existing Debug-only fixture route loads a
  synthetic event/display harness rather than user state or a live provider.
  A WebView2 unregister-class diagnostic appeared during successful teardown.
- Task-only `git diff --check`: passed. All seven implementation/fixture source
  hashes matched the isolated overlay before finalization. Task-only commit and
  push use the repository's configured branch and remote.

Startup sync: `Startup/elaina-tauri-debug.exe` SHA-256
`4CEEED5426BD8C624503D7023F1F33C7F20FE7441387BC35486F3AFBDB6E1816`.
Evidence is retained under ignored `Data/Runtime/emotion-decoration-20261002/`,
including `snapshot-*.log`, the native fixture and `loopback-results.json`.

Limits: natural-mode frequency remains a model choice; actual configured
external-model generation, perceived font rendering and audible playback were
not verified. Serious-context quality needs live/user feedback. Lively fallback
respects the 600-character beat limit and can be omitted at that limit. Legacy
frontend restrained prose sanitization was not changed. The previous broad
reliability smoke's unrelated managed Code initialization timeout remains
unresolved and is not included as passing evidence.

## Commit

Commit message: `fix(lumos): restore streamed emoji and kaomoji expression`.
