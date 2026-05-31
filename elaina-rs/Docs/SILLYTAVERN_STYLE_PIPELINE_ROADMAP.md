# SillyTavern-Style Interaction Pipeline Roadmap

## Goal

Turn the companion response flow from a loose text blob into a structured pipeline:

```text
LLM raw output
  -> structured block parser
  -> lore/context post-processors
  -> display text
  -> TTS text
  -> action/expression metadata
  -> renderer/audio/event consumers
```

This follows the useful parts of SillyTavern's architecture: character card fields, World Info/lore injection, Regex-style post-processing, expression mapping, and extension-like event hooks.

## Principles

- Dialogue text, voice text, action metadata, mood, and lore are separate channels.
- TTS must never read action, narrator text, inner thoughts, or punctuation-only content.
- The JP-Extra Style-Bert model receives only valid Japanese text.
- The UI bubble shows simplified Chinese dialogue, while action labels are secondary metadata.
- Outfit, scene, and body-part interactions are data-driven instead of hard-coded.

## Phase 1: Structured Reply Contract

- Extend model output contract to include `MOOD`, `ACTION`, `JA`, and `ZH`.
- Parse `ACTION` into a dedicated field.
- Emit action changes through the Rust event bus.
- Display action metadata separately from dialogue.
- Prevent Style-Bert JP-Extra from using Chinese fallback text.

Status: First implementation complete.

Implemented:
- Prompt contract now requires `MOOD`, `ACTION`, `JA`, and `ZH`.
- `ACTION` is parsed as metadata instead of dialogue.
- Rust event bus emits action changes.
- Frontend bubble displays action labels separately from dialogue text.
- Style-Bert JP-Extra no longer falls back to Chinese text when Japanese is invalid.

Verified:
- `cargo test -p elaina-core dialogue::bilingual_parser`
- `cargo check`
- `npm run build`

## Phase 2: Post-Processing Pipeline

- Add a Rust `reply_pipeline` module with processors:
  - strip inner voice and bracketed narrator text
  - normalize simplified Chinese
  - validate Japanese speakability
  - sanitize action identifiers
  - split display text from voice text
- Make parser output a clean `ParsedReply` object.
- Add focused unit tests for malformed model output.

Status: Implementation landed; integration and validation still open.

Implemented:

- `service::dialogue::reply_pipeline` exists as a Rust module.
- The module is split into focused processors for inner-voice stripping, Chinese normalization, Japanese validation, action sanitization, and parsed-reply shape.
- Compatibility fields are still synchronized for current callers.

Remaining:

- Confirm all dialogue paths use `ParsedReply` as the canonical object, not a side path.
- Add malformed-output tests that cover missing blocks, mixed Chinese/Japanese voice text, narrator text, punctuation-only `JA`, unsafe action IDs, and empty model output.
- Update frontend event consumers so display text, voice text, mood, action, and expression are treated as separate channels end-to-end.

## Phase 3: Lorebook / World Info Upgrade

- Evolve lore entries toward SillyTavern World Info semantics:
  - primary keys
  - secondary keys
  - priority
  - insertion position
  - scan depth
  - enabled state
  - outfit/scene scope
- Keep database truth visible in settings instead of showing placeholder counts.
- Add deterministic prompt injection order.

Status: Partially implemented; deterministic injection hardening still open.

Implemented:

- Lore entries support priority, insertion position, scan depth, scope, enabled state, match mode, and case sensitivity in the Rust memory/context path.
- Settings exposes more of the lore entry shape instead of only placeholder counts.
- Outfit/skin scope can filter lore through descriptor tags.

Remaining:

- Add primary/secondary-key semantics explicitly.
- Document and test deterministic prompt injection order.
- Add budget and ordering diagnostics so the OS Console can explain why a lore entry was or was not injected.

## Phase 4: Outfit Character Card Extensions

- Add outfit profile files with:
  - outfit id
  - voice profile
  - background lore keys
  - hit zones
  - expression map
  - interaction voice groups
- Route body clicks through outfit data first, fallback to global defaults.

Status: Mostly implemented; authoring polish still open.

Implemented:

- Outfit descriptors include hit zones, voice groups, lore scope, and expression overrides.
- Body/click interactions can route through outfit hit-zone data.
- Outfit-specific voice routing and skin lore files are integrated.

Remaining:

- Add a first-class outfit authoring guide and validation report.
- Add `SkinConfigFile.keywords` so outfit keywords can auto-activate scoped lore.
- Surface outfit health in the OS Console or character settings.

## Phase 5: Expression And Motion Resolver

- Add `ExpressionResolver`:
  - input: mood, action, outfit, intimacy
  - output: expression id, motion group, bubble tone, optional voice group
- Keep expressions separate from dialogue text.
- Make special outfit expressions override global expressions.

Status: Implemented as a backend resolver; frontend controller separation still open.

Implemented:

- `ExpressionResolver` exists and maps mood/action/intimacy into expression and motion metadata.
- Semantic expression-change events can drive frontend mascot mood and motion.
- Outfit expression overrides are represented in descriptors.

Remaining:

- Add `useCompanionExpressionController` so expression state is not folded into generic presentation state.
- Ensure expression/motion updates consume structured reply fields rather than parsing display text.
- Add tests for outfit override precedence and fallback behavior.

## Phase 6: Extension-Like Event Bus

- Add semantic events:
  - `MessageRawReceived`
  - `ReplyParsed`
  - `WorldInfoInjected`
  - `ActionExtracted`
  - `VoiceTextReady`
  - `ExpressionChanged`
- Allow camera, timed roast, click interaction, world book, and expression systems to subscribe without directly depending on each other.

Status: Implemented for the first semantic-event slice; extension contracts still need hardening.

Implemented:

- Canonical `ObjectEvent` is the main backend event envelope.
- Semantic expression events exist for expression/motion propagation.
- Dialogue completion now emits semantic events for `MessageRawReceived`, `ReplyParsed`, `WorldInfoInjected`, `ActionExtracted`, `VoiceTextReady`, and `ExpressionChanged` with correlation IDs.
- Malformed-output tests cover missing JA blocks, Chinese text in the JA channel, punctuation-only Japanese, and unsafe action IDs.
- Legacy dialogue, multimodal, and UI events are mirrored into object events for compatibility.

Remaining:

- Define subscriber contracts so camera, timed prompts, world book, expression, and scheduler logic can react without direct module coupling.
- Keep legacy channels as compatibility adapters only.

## First Acceptance Criteria

- A reply with Chinese-only or punctuation-only `JA` no longer sends Chinese to JP-Extra TTS.
- `ACTION` appears as a small secondary label in the bubble, not inside spoken text.
- Prompt explicitly asks for simplified Chinese `ZH` and valid Japanese `JA`.
- `cargo test -p elaina-core dialogue::bilingual_parser`, `cargo check`, and `npm run build` pass.
