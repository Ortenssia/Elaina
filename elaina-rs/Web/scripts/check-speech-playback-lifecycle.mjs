import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { transitionSpeechPlaybackPhase } from "../src/Service/speechPlaybackLifecycle.ts";

const run = (...events) =>
  events.reduce(transitionSpeechPlaybackPhase, "idle");

assert.equal(
  run(
    "synthesis_started",
    "audio_buffering",
    "audio_started",
    "reveal_started",
    "playback_completed",
  ),
  "completed",
);

assert.equal(
  run(
    "synthesis_started",
    "audio_buffering",
    "audio_started",
    "reveal_started",
    "stop_requested",
    "playback_stopped",
  ),
  "completed",
);

assert.equal(
  run("synthesis_started", "audio_buffering", "playback_failed", "playback_completed"),
  "failed",
);

assert.equal(
  transitionSpeechPlaybackPhase("failed", "audio_buffering"),
  "buffering",
);

const chatPanelSource = await readFile(
  new URL("../src/UI/ChatPanel.tsx", import.meta.url),
  "utf8",
);
const inputElement = chatPanelSource.match(/<input[\s\S]*?\/>/)?.[0] ?? "";
assert.ok(inputElement, "ChatPanel input element must exist");
assert.equal(
  inputElement.includes("disabled={submissionLocked}"),
  false,
  "submission lock must not disable typing",
);
assert.match(
  chatPanelSource,
  /<button[\s\S]*?disabled=\{submissionLocked\}[\s\S]*?>[\s\S]*?诉说/,
  "submission lock must continue disabling the send button",
);

console.log("speech playback lifecycle checks passed");
