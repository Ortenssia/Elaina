import assert from "node:assert/strict";
import { resolveChatSubmissionPolicy } from "../src/Service/chatSubmissionPolicy.ts";
import {
  acceptsSpeechPlayback,
  acceptsSpeechPlaybackCompletion,
} from "../src/Service/speechPlaybackIdentity.ts";
import { transitionSpeechPlaybackPhase } from "../src/Service/speechPlaybackLifecycle.ts";
import { applyVisibleInterruptionOutcome } from "../src/Service/interruptionOutcome.ts";
import { shouldApplyVoiceSyncReveal } from "../src/Service/responseDisplayMode.ts";
import { followLatestBubbleText } from "../src/Service/bubbleScroll.ts";
import { shouldArmLongHoverGreeting } from "../src/Service/hoverGreetingPolicy.ts";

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
assert.equal(
  acceptsSpeechPlayback("speech-standalone", undefined, "speech-standalone", "turn-completed"),
  true,
);
for (const staleIdentity of [
  ["speech-old", "turn-1", "speech-1", "turn-1"],
  ["speech-1", "turn-old", "speech-1", "turn-1"],
  ["speech-1", "turn-1", null, "turn-1"],
  ["speech-1", "turn-1", "speech-1", null],
  ["speech-old", undefined, "speech-1", null],
  ["speech-old", undefined, "speech-1", "turn-completed"],
]) {
  assert.equal(acceptsSpeechPlayback(...staleIdentity), false);
}

assert.equal(
  acceptsSpeechPlaybackCompletion("speech-1", "turn-1", null, "turn-1"),
  true,
);
assert.equal(
  acceptsSpeechPlaybackCompletion("speech-1", "turn-old", "speech-1", "turn-new"),
  false,
);
assert.equal(
  acceptsSpeechPlaybackCompletion("speech-standalone", undefined, "speech-standalone", null),
  true,
);
assert.equal(
  acceptsSpeechPlaybackCompletion("speech-old", undefined, "speech-new", null),
  false,
);
assert.equal(shouldArmLongHoverGreeting(true, false, false), true);
assert.equal(shouldArmLongHoverGreeting(true, false, true), false);
assert.equal(shouldArmLongHoverGreeting(false, false, false), false);
assert.equal(shouldArmLongHoverGreeting(true, true, false), false);

const visibleIntimacyUpdates = [];
const applyVisibleIntimacy = (value) => visibleIntimacyUpdates.push(value);
applyVisibleInterruptionOutcome(
  {
    interruption_kind: "direct_send",
    relationship_impact: { intimacy_loss: 0.2, trust_loss: 0.05, cue_required: true },
    visible_intimacy: 99.8,
  },
  applyVisibleIntimacy,
);
for (const interruption_kind of ["polite_stop", "synthesis_replaced"]) {
  applyVisibleInterruptionOutcome(
    {
      interruption_kind,
      relationship_impact: { intimacy_loss: 0, trust_loss: 0, cue_required: false },
      visible_intimacy: 1,
    },
    applyVisibleIntimacy,
  );
}
assert.deepEqual(visibleIntimacyUpdates, [99.8]);
assert.equal(shouldApplyVoiceSyncReveal("voice_sync"), true);
assert.equal(shouldApplyVoiceSyncReveal("instant"), false);
assert.equal(shouldApplyVoiceSyncReveal(undefined), false);

const bubbleScroll = { scrollTop: 0, scrollHeight: 480 };
followLatestBubbleText(bubbleScroll);
assert.equal(bubbleScroll.scrollTop, 480);

console.log("speech playback lifecycle checks passed");
