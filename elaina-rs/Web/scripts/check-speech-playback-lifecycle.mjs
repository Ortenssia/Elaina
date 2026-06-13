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
import {
  fetchedModelsForProvider,
  LOCAL_TTS_PROVIDERS,
  normalizeEmotionDecorationStyle,
  preferredModelForProvider,
} from "../src/Service/tts.ts";
import {
  splitVoiceSyncSegments,
  voiceSyncRevealCount,
} from "../src/Service/voiceSyncReveal.ts";
import {
  CAPABILITY_BUBBLE_MAX_ACTIVE_MS,
  CAPABILITY_BUBBLE_MIN_VISIBLE_MS,
  CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS,
  capabilityBubbleRemovalDelay,
} from "../src/Service/capabilityBubbleLifecycle.ts";
import { acceptsVoiceTextOutcome } from "../src/Service/voiceTextOutcome.ts";
import { objectCapabilityOperationId } from "../src/Service/objectEvents.ts";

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
assert.equal(normalizeEmotionDecorationStyle(undefined, true), "natural");
assert.equal(normalizeEmotionDecorationStyle(undefined, false), "restrained");
assert.equal(normalizeEmotionDecorationStyle("lively", false), "lively");

const scannedTtsModels = {
  "style-bert-vits2-jpextra": ["Elaina/Elaina_e100_s41000", "default"],
  "gpt-sovits-v2proplus": ["v2-gpt.ckpt | v2-sovits.pth"],
};
assert.deepEqual(LOCAL_TTS_PROVIDERS, [
  "GPT-SoVITS-V2ProPlus",
  "Style-Bert-VITS2-JPEXTRA",
]);
assert.equal(LOCAL_TTS_PROVIDERS.some((provider) => provider.includes("V4")), false);
assert.deepEqual(
  fetchedModelsForProvider(scannedTtsModels, "GPT-SoVITS-V2ProPlus"),
  ["v2-gpt.ckpt | v2-sovits.pth"],
);
assert.deepEqual(
  fetchedModelsForProvider(scannedTtsModels, "Style-Bert-VITS2-JPEXTRA"),
  ["Elaina/Elaina_e100_s41000", "default"],
);
assert.equal(
  preferredModelForProvider("GPT-SoVITS-V2ProPlus", ["default", "v2-gpt.ckpt | v2-sovits.pth"]),
  "v2-gpt.ckpt | v2-sovits.pth",
);

const revealSegments = splitVoiceSyncSegments("第一句。第二句！第三句？");
assert.deepEqual(revealSegments, ["第一句。", "第二句！", "第三句？"]);
assert.equal(voiceSyncRevealCount(revealSegments.length, 0, 9), 1);
assert.equal(voiceSyncRevealCount(revealSegments.length, 1.7, 9), 2);
assert.equal(voiceSyncRevealCount(revealSegments.length, 3, 9), 2);
assert.equal(voiceSyncRevealCount(revealSegments.length, 6, 9), 3);
assert.equal(voiceSyncRevealCount(revealSegments.length, 9, 9), 3);

assert.equal(
  capabilityBubbleRemovalDelay(1000, 1100),
  CAPABILITY_BUBBLE_MIN_VISIBLE_MS - 100,
);
assert.equal(
  capabilityBubbleRemovalDelay(1000, 5000),
  CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS,
);
assert.equal(CAPABILITY_BUBBLE_MAX_ACTIVE_MS, 45000);

assert.equal(acceptsVoiceTextOutcome("turn-1", "turn-1"), true);
assert.equal(acceptsVoiceTextOutcome("turn-old", "turn-new"), false);
assert.equal(acceptsVoiceTextOutcome("turn-late", null), false);
assert.equal(acceptsVoiceTextOutcome(undefined, "turn-1"), true);
assert.equal(
  objectCapabilityOperationId({
    id: "evt-1",
    causation_id: "cmd-capability-1",
  }),
  "cmd-capability-1",
);

const bubbleScroll = { scrollTop: 0, scrollHeight: 480 };
followLatestBubbleText(bubbleScroll);
assert.equal(bubbleScroll.scrollTop, 480);

console.log("speech playback lifecycle checks passed");
