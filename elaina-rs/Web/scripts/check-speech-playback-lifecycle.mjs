import assert from "node:assert/strict";
import { resolveChatSubmissionPolicy } from "../src/Service/chatSubmissionPolicy.ts";
import { acceptsSpeechPlayback } from "../src/Service/speechPlaybackIdentity.ts";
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

assert.deepEqual(resolveChatSubmissionPolicy(true), {
  inputEditable: true,
  submitEnabled: false,
});
assert.deepEqual(resolveChatSubmissionPolicy(false), {
  inputEditable: true,
  submitEnabled: true,
});

assert.equal(
  acceptsSpeechPlayback("speech-1", "turn-1", "speech-1", "turn-1"),
  true,
);
assert.equal(
  acceptsSpeechPlayback("speech-standalone", undefined, "speech-standalone", null),
  true,
);
for (const staleIdentity of [
  ["speech-old", "turn-1", "speech-1", "turn-1"],
  ["speech-1", "turn-old", "speech-1", "turn-1"],
  ["speech-1", undefined, "speech-1", "turn-1"],
  ["speech-1", "turn-1", null, "turn-1"],
  ["speech-1", "turn-1", "speech-1", null],
  ["speech-old", undefined, "speech-1", null],
]) {
  assert.equal(acceptsSpeechPlayback(...staleIdentity), false);
}

console.log("speech playback lifecycle checks passed");
