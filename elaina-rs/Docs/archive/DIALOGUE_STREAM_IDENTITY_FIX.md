# Dialogue Stream And Traveler Identity Fix

Date: 2026-06-02

## Symptoms

Two user-facing issues were investigated together because they both happen in the main dialogue path:

1. In Chinese interaction mode, the assistant bubble appeared to stream Chinese very quickly near the end of a turn, then immediately changed to Japanese.
2. Updating the custom traveler identity in Settings had no visible effect on later replies.

## Root Cause

### Chinese Stream Then Japanese Replacement

The dialogue pipeline had two separate display/voice concepts, but the frontend crossed them at turn finalization.

Before the fix:

- The backend prompt required model output in `【MOOD】 -> 【ACTION】 -> 【JA】 -> 【ZH】` order.
- In Chinese UI mode, the frontend ignores `ja_sentence` events for display and waits for `zh_token`.
- Because `【ZH】` came after `【JA】`, the visible Chinese text could arrive only after the model had already generated the Japanese segment, making the Chinese stream feel unnaturally fast.
- After `stream_finished`, `finishDialogueTurn` selected the TTS text, usually Japanese, and overwrote the visible bubble with that speech text.

So the Japanese was not necessarily a second model answer. It was the voice text being pushed into the subtitle bubble.

### Traveler Identity Not Taking Effect

The Settings panel wrote `traveler.name` and `traveler.persona` to `Config/setting.yaml`, and `prompt_builder` already knew how to inject them:

- `traveler.name` is used in relationship/user labels.
- `traveler.persona` is injected as `核心人设/档案`.

The missing link was runtime freshness. `DialogueService` held a `RuntimeConfig` clone created during bootstrap. Saving settings updated the file and frontend state, but the already-running dialogue service kept using the old config until restart.

## Fix

### Display-First Bilingual Output

The current response contract is now:

```text
【MOOD】
...
【ACTION】
...
【ZH】
...
【JA】
...
```

This lets Chinese interaction mode display the Chinese answer as soon as the model generates it. Japanese remains available for TTS and Japanese/bilingual display modes.

Changed files:

- `crates/core/src/service/dialogue/prompt_builder.rs`
- `crates/core/src/infra/loader/persona.rs`

### Parser Accepts Both Orders

The final parser now accepts both legacy `JA -> ZH` and new `ZH -> JA` order. This keeps older history, fast replies, and model drift from breaking parsing.

Changed file:

- `crates/core/src/service/dialogue/bilingual_parser.rs`

### Bubble Text No Longer Uses TTS Text

The frontend no longer replaces the visible bubble with the speech text when voice playback begins. The bubble keeps the display-language text chosen by `interaction_language`; TTS text is used only for synthesis.

Changed file:

- `Web/src/App.tsx`

### Traveler Identity Reloads Per Turn

`DialogueService` now reloads `Config/setting.yaml` at the start of each dialogue turn and falls back to the boot config only if loading fails. That makes `traveler.name` and `traveler.persona` effective on the next message after saving settings.

Changed file:

- `crates/core/src/service/dialogue/service.rs`

## Verification

Automated checks run after the fix:

```text
cargo test -p elaina-core service::dialogue -- --test-threads=1
cargo check --workspace
npm run check:protocol
npm run check:release-gate
```

Targeted tests added:

- `test_parse_display_first_format`
- `prompt_injects_traveler_identity`

## Manual QA Checklist

1. Set `companion.interaction_language` to `zh`.
2. Send a normal dialogue message.
3. Expected: Chinese appears first and remains in the bubble while Japanese TTS may play.
4. Set a custom traveler name and persona in Settings, then save.
5. Send a message that asks how Elaina sees or addresses the user.
6. Expected: the next dialogue turn can use the saved name/persona without restarting the app.

## Remaining Notes

- Existing character persona files can still contain older examples, but the final prompt constraint now reinforces `ZH -> JA`.
- Provider/model changes may still require restart because provider clients are built during bootstrap. Traveler identity does not.
- If a Japanese-only interaction mode is selected, showing Japanese in the bubble is expected.
