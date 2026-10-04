# DeepSeek search and optional image generation

## Scope and user decisions

Reuse the saved official DeepSeek provider/model/key for native server-side web
search. Add a generic OpenAI-compatible Images API route selected in Magic
Circuit, grouped by provider, with an explicit disabled choice. User chose the
generic image endpoint; do not invent a provider/key/model or select a paid
image model automatically.

## Ownership and design

- Preserve the existing governed web_search capability and tool-call loop.
  Snapshot live provider configuration per request; use the DeepSeek Anthropic
  Messages search tool, bounded requests, structured sources and honest errors.
  Retain explicit legacy Brave backend configuration. No raw secrets in logs.
- Put new network adapters under infra/providers, with service capabilities
  handling configuration snapshots, artifact persistence and runtime admission.
- Add optional image_primary route across native settings decode/encode,
  frontend types, provider rebinding, model catalog hints and grouped selection.
  Older settings default to disabled. Register a governed generate_image tool;
  disabled/unconfigured generation must return a useful error and make no call.
- Generate one image per request through /images/generations. Accept bounded
  base64 or downloaded image responses, validate supported raster signatures,
  store images and a searchable drawing record in the existing Elaina World artifacts.
  Never forward provider credentials when downloading an image URL.
- Present completed drawings through the shared InteractiveSurface and runtime
  capability-completion event. Keep the character visible; expose expand/close
  interactions and preserve the files after dismissing the reminder.

## Compatibility

Derive all production paths from the existing project/character helpers.
Derive endpoints from saved provider configuration and keep supported protocol
checks explicit. HTTP behavior and persisted config work across desktop OSes;
use existing Tauri asset access and UI interaction ownership. Preserve unrelated
workspace changes and existing user's credentials and model selections.

## Implementation and verification

1. Add and test the DeepSeek adapter, capability wiring and hot config updates.
2. Add optional drawing route, image adapter and governed artifact capability.
3. Connect grouped model selection and the resulting image presentation.
4. Run focused executable loopback network tests for wire format, structured
   results, missing results/errors, timeouts, malformed/oversize image data,
   output persistence and changed provider configuration. Run real React UI
   tests with mocked Tauri receiving endpoints for model choice and images.
5. Run TypeScript, affected repository gates, native cargo check/tests and
   build. Verify the exact artifact silently using the existing native smoke.
   A narrow real public-query DeepSeek check is authorized by this integration;
   do not expose keys or transmit local files/history for it. Real image output
   remains unverified until a usable image route is configured.
6. Sync successful Windows debug output into repository Startup and compare
   SHA-256. Record observed results, remaining limits and commit name below.

## Risks and rollback

DeepSeek search adds one model call and can fail independently of conversation;
no automatic retry storms or fabricated sources. Images API variations require
clear errors for unsupported providers. Bound network payloads and downloads;
reject unsafe or non-image responses. Revert the feature commit to roll back;
existing conversation and memory state remain owned by their current stores.

## Results

Implemented the production DeepSeek Messages/search adapter and optional generic
Images API route, capability, persisted artifacts and interactive drawing card.
The request snapshots the current shared settings. Existing settings decode with
image generation disabled; provider rename/delete follows the common route list.
Image model request timeout overrides are exposed with existing model parameters.

Verified on Windows on 2026-09-26:

- Six loopback HTTP tests passed for search wire format, saved-route/key changes,
  same model IDs on changed image endpoints, base64 and URL image responses,
  download credential isolation, failed/empty/non-image responses, no automatic
  retry, and bounded Content-Length/chunked response reads.
- Five additional focused cases passed: structured search results versus prose
  or search errors; old/new route decode and round trip; image-output versus
  vision-input catalog classification; download address/type rejection; disabled
  capability makes no completion event and drawing/image persistence succeeds.
- Production React/DOM headless test passed using mocked receiving Tauri IPC:
  provider-grouped optional model selection, validated completion events,
  duplicate-event dedupe, collapsed reminder, native hit-region payloads,
  image preview, paging, scoped Esc, dismissal, local references and cleanup.
  No foreground UI, perceived illustration quality or audio claims are made.
- TypeScript, model catalog, media routing, settings ownership/autosave checks
  passed. Vite production build passed. The full npm build reaches the existing
  core-boundary gate and fails on three unrelated infra/providers/local_tts/tests.rs
  references to service speech/dialogue at lines 315, 335 and 459. They were not
  changed or suppressed by this work.
- cargo build -p elaina-tauri --offline --locked succeeded. Existing unrelated
  unused imports/test helper warnings remain. Shared-checkout coding-agent work
  was preserved and excluded from this feature's staged patch.
- Exact target/debug/elaina-tauri.exe passed hidden --shortcut-smoke and
  --reliability-smoke. The latter used an isolated PostgreSQL schema, loopback
  model fixture (12 HTTP requests), governed settings read and 8 embedded assets.
- The exact verified executable was copied to repository Startup, not OS login
  Startup. Source/destination SHA-256 both equal
  2bbeca8850612f44c712df9a1eae5da2220b003b8ee8b9c4c2c78e9f83787d3f.
- Live public-query verification: the saved DeepSeek account returned 10 real
  search results in 3.78 s in the initial connectivity probe. A separate opt-in
  deepseek_search_smoke executable uses the production native HTTP adapter;
  returned ok=true with 5 structured sources in 3441 ms. Neither probe sends
  conversation/history.

Limits: no real image provider/model was selected, so real image generation and
provider-specific output quality are unverified. Loopback image responses prove
adapter behavior only. PNG/JPEG/WebP signatures are checked; the WebView owns
raster decoding and reports preview errors. Network deadlines are bounded but
long upstream stalls were not deliberately induced. API keys are never emitted
into tool output or forwarded to image-download hosts.

Commit name: feat(agent): connect DeepSeek search and optional image generation.
