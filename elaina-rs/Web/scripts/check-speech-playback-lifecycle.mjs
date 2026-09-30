import assert from "node:assert/strict";
import { resolveChatSubmissionPolicy } from "../src/Service/chatSubmissionPolicy.ts";
import {
  acceptsSpeechPlayback,
  acceptsSpeechPlaybackCompletion,
} from "../src/Service/speechPlaybackIdentity.ts";
import {
  createIncrementalSpeechBatchState,
  createOrderedSpeechSegmentState,
  enqueueOrderedSpeechSegment,
  incrementalSpeechVisibleStatus,
  transitionIncrementalSpeechBatch,
  transitionSpeechPlaybackPhase,
} from "../src/Service/speechPlaybackLifecycle.ts";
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
  voiceSyncRevealCounts,
} from "../src/Service/voiceSyncReveal.ts";
import {
  CAPABILITY_BUBBLE_MAX_ACTIVE_MS,
  CAPABILITY_BUBBLE_MIN_VISIBLE_MS,
  CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS,
  CAPABILITY_BUBBLE_MAX_VISIBLE,
  capabilityBubbleRemovalDelay,
  shouldAddCapabilityBubble,
} from "../src/Service/capabilityBubbleLifecycle.ts";
import { calculateCapabilityBubblePositions } from "../src/Service/capabilityBubbleLayout.ts";
import {
  acceptsVoiceTextOutcome,
  voiceTextOutcomeNotice,
} from "../src/Service/voiceTextOutcome.ts";
import {
  objectCapabilityOperationId,
  objectOperationId,
} from "../src/Service/objectEvents.ts";
import {
  isProactiveRoastFollowUp,
  TIMED_ROAST_TURN_CONTEXT,
  visionFollowUpPrompt,
} from "../src/Service/proactiveVisionRouting.ts";
import {
  hasVisibleDialogueText,
  replyDisplaySnapshotForTurn,
  selectPrimaryDisplayText,
} from "../src/Service/dialogueDisplayLanguage.ts";
import { patchProviderScopedModelRoute } from "../src/Service/settings/modelRoutePolicy.ts";
import { applyObjectRuntimeEvent, createObjectRuntimeState } from "../src/Service/objectRuntimeState.ts";
import { parseCompanionBeatEvent } from "../src/Service/companionBeatEvents.ts";
import { lifeMoodLabel, lifeEnergyLabel } from "../src/Service/lifeState.ts";
import { matchRoleplayBeatEvent, parseRpBeatEvent } from "../src/Service/rpBeatEvents.ts";
import { takeRoleplayAudioSegment } from "../src/Service/roleplayAudioEvents.ts";
import {
  canonicalRoleplayAlternatives,
  DEFAULT_ROLEPLAY_SESSION_ID,
} from "../src/Service/roleplaySession.ts";
import { parseAudioSurfaceLeaseValue } from "../src/Service/audioSurfaceLease.ts";

const run = (...events) =>
  events.reduce(transitionSpeechPlaybackPhase, "idle");

assert.equal(parseAudioSurfaceLeaseValue(null), "companion");
assert.equal(parseAudioSurfaceLeaseValue("companion:1000", 1000), "companion");
assert.equal(parseAudioSurfaceLeaseValue("roleplay:invalid"), "companion");
assert.equal(parseAudioSurfaceLeaseValue("roleplay:0123456789abcdef:1000:16000", 1000), "roleplay");
assert.equal(parseAudioSurfaceLeaseValue("roleplay:0123456789abcdef:0:15000", 15000), "companion");
assert.equal(
  parseAudioSurfaceLeaseValue("roleplay:0123456789abcdef:999999:1014999", 1000),
  "companion",
  "an implausibly far-future lease must fail closed after wall-clock rollback",
);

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

const advanceIncremental = (state, event) =>
  transitionIncrementalSpeechBatch(state, event);

let commitBeforeSettle = createIncrementalSpeechBatchState();
assert.equal(incrementalSpeechVisibleStatus(commitBeforeSettle), "synthesizing");
commitBeforeSettle = advanceIncremental(commitBeforeSettle, "segment_queued");
commitBeforeSettle = advanceIncremental(commitBeforeSettle, "playback_started");
assert.equal(incrementalSpeechVisibleStatus(commitBeforeSettle), "speaking");
commitBeforeSettle = advanceIncremental(commitBeforeSettle, "committed");
assert.equal(incrementalSpeechVisibleStatus(commitBeforeSettle), "speaking");
commitBeforeSettle = advanceIncremental(commitBeforeSettle, "segment_settled");
assert.equal(incrementalSpeechVisibleStatus(commitBeforeSettle), "ready");

let settleBeforeCommit = createIncrementalSpeechBatchState();
settleBeforeCommit = advanceIncremental(settleBeforeCommit, "segment_queued");
settleBeforeCommit = advanceIncremental(settleBeforeCommit, "playback_started");
settleBeforeCommit = advanceIncremental(settleBeforeCommit, "segment_settled");
assert.equal(incrementalSpeechVisibleStatus(settleBeforeCommit), "synthesizing");
settleBeforeCommit = advanceIncremental(settleBeforeCommit, "committed");
assert.equal(incrementalSpeechVisibleStatus(settleBeforeCommit), "ready");

let disabledBeforePlayback = createIncrementalSpeechBatchState();
disabledBeforePlayback = advanceIncremental(disabledBeforePlayback, "committed");
assert.equal(incrementalSpeechVisibleStatus(disabledBeforePlayback), "ready");

let disabledWithQueuedSegments = createIncrementalSpeechBatchState();
disabledWithQueuedSegments = advanceIncremental(disabledWithQueuedSegments, "segment_queued");
disabledWithQueuedSegments = advanceIncremental(disabledWithQueuedSegments, "segment_queued");
disabledWithQueuedSegments = advanceIncremental(disabledWithQueuedSegments, "playback_started");
disabledWithQueuedSegments = advanceIncremental(disabledWithQueuedSegments, "committed");
disabledWithQueuedSegments = advanceIncremental(disabledWithQueuedSegments, "segment_settled");
assert.equal(incrementalSpeechVisibleStatus(disabledWithQueuedSegments), "synthesizing");
disabledWithQueuedSegments = advanceIncremental(disabledWithQueuedSegments, "segment_settled");
assert.equal(incrementalSpeechVisibleStatus(disabledWithQueuedSegments), "ready");

const orderedSegments = createOrderedSpeechSegmentState();
assert.deepEqual(enqueueOrderedSpeechSegment(orderedSegments, 2, "second"), []);
assert.deepEqual(enqueueOrderedSpeechSegment(orderedSegments, 1, "first"), ["first", "second"]);
assert.deepEqual(enqueueOrderedSpeechSegment(orderedSegments, 2, "duplicate"), []);
assert.deepEqual(enqueueOrderedSpeechSegment(orderedSegments, 3, "third"), ["third"]);

const rpSpeechRoute = {
  sessionId: "roleplay.default",
  turnId: "turn-rp-audio",
  speechId: "speech-rp-audio",
};
const rpSegmentEvent = (sequence, id = `evt-rp-audio-${sequence}`) => ({
  id,
  source: "engine.multimodal",
  status: "delta",
  correlation_id: rpSpeechRoute.speechId,
  payload: {
    event: "tts_segment_synthesized",
    session_id: rpSpeechRoute.sessionId,
    surface_mode: "roleplay",
    turn_id: rpSpeechRoute.turnId,
    speech_id: rpSpeechRoute.speechId,
    sequence,
    pause_after_ms: 120,
    wav_path: `segment-${sequence}.wav`,
  },
});
const rpPlayedEventIds = new Set();
const rpOrderedSegments = createOrderedSpeechSegmentState();
const secondRpSegment = takeRoleplayAudioSegment(
  rpSegmentEvent(2),
  rpSpeechRoute,
  rpPlayedEventIds,
);
assert.ok(secondRpSegment);
assert.deepEqual(
  enqueueOrderedSpeechSegment(rpOrderedSegments, secondRpSegment.sequence, secondRpSegment),
  [],
);
const firstRpSegment = takeRoleplayAudioSegment(
  rpSegmentEvent(1),
  rpSpeechRoute,
  rpPlayedEventIds,
);
assert.ok(firstRpSegment);
assert.deepEqual(
  enqueueOrderedSpeechSegment(rpOrderedSegments, firstRpSegment.sequence, firstRpSegment)
    .map((segment) => segment.wavPath),
  ["segment-1.wav", "segment-2.wav"],
);
assert.equal(takeRoleplayAudioSegment(rpSegmentEvent(1), rpSpeechRoute, rpPlayedEventIds), null);
assert.equal(takeRoleplayAudioSegment(rpSegmentEvent(0), rpSpeechRoute, new Set()), null);
assert.equal(
  takeRoleplayAudioSegment(
    { ...rpSegmentEvent(3), correlation_id: "speech-other" },
    rpSpeechRoute,
    new Set(),
  ),
  null,
);

const routedRpBeatEvent = (beat = {}, envelope = {}) => {
  const routedBeat = {
      schemaId: "elaina.rp-beat.v1",
      sequence: 1,
      sessionId: "roleplay.default",
      turnId: "turn-rp-1",
      mode: "roleplay",
      narrationZh: "她抬起眼。",
      speechZh: "你终于来了。",
      speech: "やっと来ましたね。",
      speechLanguage: "ja",
      emotion: "Teasing",
      motion: "smile_proud",
      pauseAfterMs: 180,
      finalBeat: false,
      ...beat,
  };
  return {
    id: "evt-rp-1",
    source: "engine.dialogue",
    kind: "output_delta",
    status: "delta",
    correlation_id: "turn-rp-1",
    payload: {
      domain: "dialogue",
      event: "rp_beat",
      session_id: routedBeat.sessionId,
      surface_mode: routedBeat.mode,
      beat: routedBeat,
    },
    ...envelope,
  };
};

const companionBeatEvent = (beat = {}, envelope = {}) => ({
  id: "evt-companion-1",
  source: "engine.dialogue",
  kind: "output_delta",
  status: "delta",
  correlation_id: "turn-companion-1",
  payload: {
    domain: "dialogue",
    event: "companion_beat",
    session_id: "default",
    surface_mode: "companion",
    beat: {
      schemaId: "elaina.companion-beat.v1",
      sequence: 1,
      sessionId: "default",
      turnId: "turn-companion-1",
      spokenZh: "你终于来了。",
      speech: "やっと来ましたね。",
      speechLanguage: "ja",
      emotion: "Teasing",
      motion: "smile_proud",
      pauseAfterMs: 180,
      finalBeat: true,
      ...beat,
    },
  },
  ...envelope,
});
const companionBeatEffect = applyObjectRuntimeEvent(
  createObjectRuntimeState(),
  companionBeatEvent(),
  "default",
);
assert.equal(companionBeatEffect.zhText, "你终于来了。");
assert.equal(companionBeatEffect.jaText, "やっと来ましたね。");
assert.equal(companionBeatEffect.mood, "Teasing");
assert.equal(companionBeatEffect.action, "smile_proud");
const tiredLifeState = {
  schema_id: "elaina.companion-state.v1", snapshot_id: "state-tired", as_of: "2026-09-30T07:33:00Z",
  mood: "Excited", energy_level: 0, energy_label: "Exhausted", rest_need: 0.8,
  voice_tone: "gentle", max_motions_per_turn: 0,
};
assert.equal(parseCompanionBeatEvent(companionBeatEvent({ lifeState: tiredLifeState }))?.beat.lifeState?.energy_level, 0);
assert.equal(parseCompanionBeatEvent(companionBeatEvent({ lifeState: { ...tiredLifeState, energy_level: 2 } })), null);
assert.equal(lifeMoodLabel("Excited"), "兴奋");
assert.equal(lifeMoodLabel("Withdrawn"), "沉静");
assert.equal(lifeEnergyLabel("Exhausted"), "筋疲力尽");
assert.deepEqual(companionBeatEffect.companionBeat?.route, {
  sessionId: "default",
  turnId: "turn-companion-1",
});
assert.equal(parseCompanionBeatEvent(routedRpBeatEvent()), null);
assert.equal(parseRpBeatEvent(companionBeatEvent()), null);
assert.equal(
  applyObjectRuntimeEvent(
    createObjectRuntimeState(),
    companionBeatEvent(),
    "companion.other",
  ).phase,
  "ignored",
  "another companion session must not claim this dialogue beat",
);

const roleplayRpBeatEvent = routedRpBeatEvent();
const roleplayRpBeatEffect = applyObjectRuntimeEvent(
  createObjectRuntimeState(),
  roleplayRpBeatEvent,
  "roleplay.default",
);
assert.equal(roleplayRpBeatEffect.phase, "ignored");
assert.equal(roleplayRpBeatEffect.zhText, undefined);
assert.equal(roleplayRpBeatEffect.companionBeat, undefined);

const narrationOnlyRpBeatEvent = routedRpBeatEvent({
  narrationZh: "夜风吹过空旷的街道。",
  speechZh: "",
  speech: "",
  motion: "look_away",
});
const narrationOnlyRpBeat = parseRpBeatEvent(narrationOnlyRpBeatEvent);
assert.equal(narrationOnlyRpBeat?.beat.narrationZh, "夜风吹过空旷的街道。");
assert.equal(narrationOnlyRpBeat?.beat.speechZh, "");
assert.equal(narrationOnlyRpBeat?.beat.speech, "");
assert.equal(
  applyObjectRuntimeEvent(
    createObjectRuntimeState(),
    narrationOnlyRpBeatEvent,
    "roleplay.default",
  ).phase,
  "ignored",
);

const withoutBeatField = (field) => {
  const event = routedRpBeatEvent();
  delete event.payload.beat[field];
  return event;
};
for (const requiredBeatField of [
  "schemaId",
  "sequence",
  "sessionId",
  "turnId",
  "mode",
  "narrationZh",
  "speechZh",
  "speech",
  "speechLanguage",
  "emotion",
  "motion",
  "pauseAfterMs",
  "finalBeat",
]) {
  assert.equal(parseRpBeatEvent(withoutBeatField(requiredBeatField)), null);
}

for (const malformedEnvelope of [
  routedRpBeatEvent({}, { source: "engine.other" }),
  routedRpBeatEvent({}, { kind: "output_completed" }),
  routedRpBeatEvent({}, { kind: { output_delta: {} } }),
  routedRpBeatEvent({}, { status: "completed" }),
  routedRpBeatEvent({}, { correlation_id: undefined }),
  routedRpBeatEvent({}, { correlation_id: null }),
  routedRpBeatEvent({}, { correlation_id: "" }),
  routedRpBeatEvent({}, { correlation_id: "   " }),
  routedRpBeatEvent({}, { correlation_id: "turn-other" }),
  routedRpBeatEvent({}, { payload: { ...routedRpBeatEvent().payload, domain: "other" } }),
  routedRpBeatEvent({}, { payload: { ...routedRpBeatEvent().payload, session_id: "roleplay.other" } }),
  routedRpBeatEvent({}, { payload: { ...routedRpBeatEvent().payload, surface_mode: "companion" } }),
]) {
  assert.equal(parseRpBeatEvent(malformedEnvelope), null);
}

for (const malformedBeat of [
  { schemaId: "elaina.rp-beat.v2" },
  { sequence: 0 },
  { sequence: -1 },
  { sequence: 1.5 },
  { sequence: Number.MAX_SAFE_INTEGER + 1 },
  { sequence: Number.NaN },
  { sequence: 9 },
  { sessionId: 1 },
  { sessionId: "" },
  { sessionId: " roleplay.default " },
  { turnId: 1 },
  { turnId: "" },
  { turnId: "turn-other" },
  { turnId: " turn-rp-1 " },
  { mode: "director" },
  { narrationZh: null },
  { narrationZh: "叙".repeat(601) },
  { speechZh: null },
  { speechZh: "说".repeat(601), speech: "話".repeat(601) },
  { speech: null },
  { speech: "話".repeat(601) },
  { speechLanguage: null },
  { speechLanguage: "" },
  { speechLanguage: "jp" },
  { emotion: null },
  { emotion: "Excited" },
  { motion: null },
  { motion: "" },
  { motion: "Tilt-Head" },
  { motion: "a".repeat(65) },
  { pauseAfterMs: "180" },
  { pauseAfterMs: -1 },
  { pauseAfterMs: 1.5 },
  { pauseAfterMs: Number.POSITIVE_INFINITY },
  { pauseAfterMs: 1501 },
  { finalBeat: 0 },
  { speechZh: "", speech: "やっと来ましたね。" },
  { narrationZh: "", speechZh: "", speech: "" },
  { mode: "companion", narrationZh: "她抬起眼。" },
  { mode: "companion", narrationZh: "", speechZh: "", speech: "" },
  { unexpectedField: "must fail closed" },
]) {
  assert.equal(parseRpBeatEvent(routedRpBeatEvent(malformedBeat)), null);
}

for (const invalidRoute of [
  { sessionId: undefined },
  { sessionId: "   " },
  { turnId: undefined },
  { turnId: "" },
  { mode: undefined },
  { mode: "director" },
]) {
  const event = routedRpBeatEvent(invalidRoute);
  assert.equal(parseRpBeatEvent(event), null);
  const effect = applyObjectRuntimeEvent(
    createObjectRuntimeState(),
    event,
    "roleplay.default",
  );
  assert.equal(effect.phase, "ignored");
  assert.equal(effect.zhText, undefined);
}

assert.equal(
  matchRoleplayBeatEvent(roleplayRpBeatEvent, {
    sessionId: "roleplay.default",
    turnId: "turn-rp-1",
  })?.speechZh,
  "你终于来了。",
);
for (const event of [
  routedRpBeatEvent({}, { correlation_id: "turn-other" }),
  routedRpBeatEvent({ sessionId: "roleplay.other" }),
  routedRpBeatEvent({ turnId: "turn-other" }),
  routedRpBeatEvent({ mode: "companion" }),
]) {
  assert.equal(
    matchRoleplayBeatEvent(event, {
      sessionId: "roleplay.default",
      turnId: "turn-rp-1",
    }),
    null,
  );
}

assert.equal(DEFAULT_ROLEPLAY_SESSION_ID, "roleplay.default");
assert.deepEqual(
  canonicalRoleplayAlternatives({
    activeBranchId: "branch-main",
    branches: [{ id: "branch-main", selectedAlternativeIds: ["alt-b", "alt-a"] }],
    alternatives: [
      { id: "alt-a", selected: true },
      { id: "alt-unselected-legacy", selected: true },
      { id: "alt-b", selected: false },
    ],
  }).map((alternative) => alternative.id),
  ["alt-b", "alt-a"],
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
  acceptsSpeechPlaybackCompletion("speech-1", "turn-1", "speech-1", "turn-1"),
  true,
);
assert.equal(
  acceptsSpeechPlaybackCompletion("speech-old", "turn-1", "speech-new", "turn-1"),
  false,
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
for (const interruption_kind of ["polite_stop", "synthesis_replaced", "turn_timeout"]) {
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

assert.equal(
  selectPrimaryDisplayText(
    "zh",
    "你好，旅行者。",
    "こんにちは、旅人さん。",
    "Hello, traveler.",
  ),
  "你好，旅行者。",
);
assert.equal(
  selectPrimaryDisplayText(
    "zh",
    "",
    "こんにちは、旅人さん。",
    "Hello, traveler.",
  ),
  "",
);
assert.equal(
  selectPrimaryDisplayText(
    "ja",
    "你好，旅行者。",
    "こんにちは、旅人さん。",
    "Hello, traveler.",
  ),
  "こんにちは、旅人さん。",
);
assert.equal(
  selectPrimaryDisplayText("ja", "你好，旅行者。", "", "Hello, traveler."),
  "",
);
assert.equal(
  selectPrimaryDisplayText("en", "你好，旅行者。", "こんにちは。", ""),
  "",
);

assert.deepEqual(
  replyDisplaySnapshotForTurn(
    {
      correlation_id: "turn-current",
      reply: { display_zh: "你好。", display_ja: "こんにちは。", display_en: "Hello." },
    },
    "turn-current",
  ),
  { zh: "你好。", ja: "こんにちは。", en: "Hello." },
);
assert.equal(
  replyDisplaySnapshotForTurn(
    { correlation_id: "turn-old", reply: { display_zh: "旧回复" } },
    "turn-current",
  ),
  null,
);
assert.equal(
  replyDisplaySnapshotForTurn({ reply: { display_zh: "旧回复" } }, "turn-current"),
  null,
);
assert.deepEqual(
  replyDisplaySnapshotForTurn(
    {
      correlation_id: "turn-current",
      reply: { display_zh: "", display_ja: "", display_en: "" },
    },
    "turn-current",
  ),
  { zh: "", ja: "", en: "" },
);
assert.equal(hasVisibleDialogueText("", ""), false);
assert.equal(hasVisibleDialogueText("你好。", ""), true);
assert.equal(hasVisibleDialogueText("", "こんにちは。"), true);

assert.deepEqual(
  patchProviderScopedModelRoute(
    {
      provider: "MainmodelAPI",
      model: "deepseek-v4-flash",
      thinking_mode: "disabled",
      streaming_tools: true,
    },
    { provider: "OpenAI" },
  ),
  { provider: "OpenAI", model: "deepseek-v4-flash" },
);
assert.deepEqual(
  patchProviderScopedModelRoute(
    {
      provider: "MainmodelAPI",
      model: "deepseek-v4-flash",
      thinking_mode: "disabled",
      streaming_tools: true,
    },
    { provider: "DeepSeek", thinking_mode: "enabled", streaming_tools: true },
  ),
  {
    provider: "DeepSeek",
    model: "deepseek-v4-flash",
    thinking_mode: "enabled",
    streaming_tools: true,
  },
);
assert.deepEqual(
  patchProviderScopedModelRoute(
    {
      provider: "MainmodelAPI",
      model: "deepseek-v4-flash",
      thinking_mode: "disabled",
      streaming_tools: true,
    },
    { model: "deepseek-v4-pro" },
  ),
  {
    provider: "MainmodelAPI",
    model: "deepseek-v4-pro",
    thinking_mode: "disabled",
  },
);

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
assert.deepEqual(voiceSyncRevealCounts(3, 5, 4.5, 9), {
  primary: 2,
  subtitle: 3,
});
assert.deepEqual(voiceSyncRevealCounts(3, 0, 4.5, 9), {
  primary: 2,
  subtitle: 0,
});
assert.deepEqual(voiceSyncRevealCounts(3, 5, 4.5, 0), {
  primary: 0,
  subtitle: 0,
});

assert.equal(
  capabilityBubbleRemovalDelay(1000, 1100),
  CAPABILITY_BUBBLE_MIN_VISIBLE_MS - 100,
);
assert.equal(
  capabilityBubbleRemovalDelay(1000, 5000),
  CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS,
);
assert.equal(CAPABILITY_BUBBLE_MAX_ACTIVE_MS, 45000);
assert.equal(CAPABILITY_BUBBLE_MAX_VISIBLE, 6);
assert.equal(shouldAddCapabilityBubble(5, false), true);
assert.equal(shouldAddCapabilityBubble(6, false), false);
assert.equal(shouldAddCapabilityBubble(6, true), true);

const layoutBubbles = Array.from({ length: CAPABILITY_BUBBLE_MAX_VISIBLE }, (_, index) => ({
  id: `bubble-${index}`,
  spawnedAt: index,
}));
const layoutSizes = Object.fromEntries(
  layoutBubbles.map(({ id }) => [id, { width: 160, height: 42 }]),
);
const layoutPositions = calculateCapabilityBubblePositions({
  bubbles: layoutBubbles,
  bubbleSizes: layoutSizes,
  mascotCenterX: 640,
  mascotCenterY: 360,
  scale: 1,
  viewportSize: { width: 1280, height: 720 },
});
assert.equal(Object.keys(layoutPositions).length, CAPABILITY_BUBBLE_MAX_VISIBLE);
for (const bubble of layoutBubbles) {
  const position = layoutPositions[bubble.id];
  assert.ok(position.x >= 16);
  assert.ok(position.y >= 16);
  assert.ok(position.x + layoutSizes[bubble.id].width <= 1280 - 16);
  assert.ok(position.y + layoutSizes[bubble.id].height <= 720 - 16);
}
const positionKeys = new Set(
  Object.values(layoutPositions).map(({ x, y }) => `${x.toFixed(2)},${y.toFixed(2)}`),
);
assert.equal(positionKeys.size, CAPABILITY_BUBBLE_MAX_VISIBLE);
for (let firstIndex = 0; firstIndex < layoutBubbles.length; firstIndex += 1) {
  for (let secondIndex = firstIndex + 1; secondIndex < layoutBubbles.length; secondIndex += 1) {
    const first = layoutPositions[layoutBubbles[firstIndex].id];
    const second = layoutPositions[layoutBubbles[secondIndex].id];
    const firstSize = layoutSizes[layoutBubbles[firstIndex].id];
    const secondSize = layoutSizes[layoutBubbles[secondIndex].id];
    const overlaps =
      first.x < second.x + secondSize.width &&
      first.x + firstSize.width > second.x &&
      first.y < second.y + secondSize.height &&
      first.y + firstSize.height > second.y;
    assert.equal(overlaps, false);
  }
}

assert.equal(acceptsVoiceTextOutcome("turn-1", "turn-1"), true);
assert.equal(acceptsVoiceTextOutcome("turn-old", "turn-new"), false);
assert.equal(acceptsVoiceTextOutcome("turn-late", null), false);
assert.equal(acceptsVoiceTextOutcome(undefined, "turn-1"), false);
assert.equal(acceptsVoiceTextOutcome("turn-1", null), false);
assert.equal(voiceTextOutcomeNotice(false, "tts.voice_text.empty"), "本轮语音已跳过。");
assert.equal(voiceTextOutcomeNotice(true), "语音准备失败，已显示文字。");
assert.equal(
  voiceTextOutcomeNotice(true, "tts.voice_text.rewrite_timeout"),
  "语音准备失败，已显示文字。（tts.voice_text.rewrite_timeout）",
);
assert.equal(
  objectCapabilityOperationId({
    id: "evt-1",
    causation_id: "cmd-capability-1",
  }),
  "cmd-capability-1",
);
const incrementalSpeechEvents = [
  {
    id: "evt-start",
    correlation_id: "speech-live",
    payload: { capability_id: "capability.speech_synthesis" },
  },
  {
    id: "evt-incremental-start",
    payload: {
      capability_id: "capability.speech_synthesis",
      event: "tts_incremental_started",
      speech_id: "speech-live",
    },
  },
  {
    id: "evt-segment",
    correlation_id: "legacy-wrong-correlation",
    payload: {
      capability_id: "capability.speech_synthesis",
      event: "tts_segment_synthesized",
      speech_id: "speech-live",
    },
  },
  {
    id: "evt-commit",
    payload: {
      capability_id: "capability.speech_synthesis",
      event: "tts_incremental_committed",
      speech_id: "speech-live",
    },
  },
];
assert.deepEqual(
  incrementalSpeechEvents.map(objectOperationId),
  ["speech-live", "speech-live", "speech-live", "speech-live"],
);
assert.equal(
  objectOperationId({ id: "evt-fallback", correlation_id: "speech-fallback", payload: { speech_id: "   " } }),
  "speech-fallback",
);

const companionSpeechEvent = ({
  id,
  status,
  event,
  speechId = "speech-routed",
  turnId = "turn-routed",
  standalone,
}) => ({
  id,
  source: "engine.multimodal",
  kind: status === "started" ? "capability_started" : status === "delta" ? "output_delta" : "capability_failed",
  status,
  correlation_id: speechId,
  payload: {
    capability_id: "capability.speech_synthesis",
    session_id: "default",
    surface_mode: "companion",
    ...(standalone !== undefined ? { standalone } : {}),
    ...(turnId ? { turn_id: turnId } : {}),
    ...(event ? { event, speech_id: speechId } : {}),
  },
});

const routedSpeechState = createObjectRuntimeState();
const foreignSpeechState = createObjectRuntimeState();
assert.equal(
  applyObjectRuntimeEvent(foreignSpeechState, companionSpeechEvent({
    id: "evt-speech-foreign-session",
    status: "started",
    standalone: false,
  }), "companion.other").phase,
  "ignored",
);
assert.equal(foreignSpeechState.activeSpeechRoutes.size, 0);
assert.equal(
  applyObjectRuntimeEvent(routedSpeechState, companionSpeechEvent({
    id: "evt-speech-start",
    status: "started",
    standalone: false,
  }), "default").phase,
  "started",
);
assert.equal(routedSpeechState.activeSpeechRoutes.has("speech-routed"), true);
// Dialogue completion must not retire the independent speech route.
routedSpeechState.activeDialogueOperationIds.delete("turn-routed");
assert.notEqual(
  applyObjectRuntimeEvent(routedSpeechState, companionSpeechEvent({
    id: "evt-speech-late-segment",
    status: "delta",
    event: "tts_segment_synthesized",
  }), "default").phase,
  "ignored",
);
// Delta cancellation stops playback, while the single object terminal owns cleanup.
assert.equal(
  applyObjectRuntimeEvent(routedSpeechState, companionSpeechEvent({
    id: "evt-speech-cancel-delta",
    status: "delta",
    event: "tts_cancelled",
  }), "default").phase,
  "cancelled",
);
assert.equal(routedSpeechState.activeSpeechRoutes.has("speech-routed"), true);
assert.equal(
  applyObjectRuntimeEvent(routedSpeechState, companionSpeechEvent({
    id: "evt-speech-cancel-terminal",
    status: "cancelled",
    standalone: false,
  }), "default").phase,
  "cancelled",
);
assert.equal(routedSpeechState.activeSpeechRoutes.size, 0);
assert.equal(routedSpeechState.activeSpeechOperationIds.size, 0);
assert.equal(
  applyObjectRuntimeEvent(routedSpeechState, companionSpeechEvent({
    id: "evt-speech-after-terminal",
    status: "delta",
    event: "tts_segment_synthesized",
  }), "default").phase,
  "ignored",
);

const standaloneSpeechState = createObjectRuntimeState();
assert.equal(
  applyObjectRuntimeEvent(standaloneSpeechState, companionSpeechEvent({
    id: "evt-standalone-start",
    status: "started",
    speechId: "speech-standalone-routed",
    turnId: "",
    standalone: true,
  }), "default").phase,
  "started",
);
for (const invalidSpeechStart of [
  companionSpeechEvent({ id: "evt-unscoped", status: "started", standalone: undefined }),
  companionSpeechEvent({ id: "evt-standalone-with-turn", status: "started", standalone: true }),
  {
    ...companionSpeechEvent({ id: "evt-roleplay-on-main", status: "started", standalone: false }),
    payload: {
      ...companionSpeechEvent({ id: "evt-roleplay-on-main", status: "started", standalone: false }).payload,
      surface_mode: "roleplay",
    },
  },
]) {
  assert.equal(
    applyObjectRuntimeEvent(createObjectRuntimeState(), invalidSpeechStart, "default").phase,
    "ignored",
  );
}
assert.equal(isProactiveRoastFollowUp("proactive_roast"), true);
assert.equal(isProactiveRoastFollowUp("manual_vision"), false);
assert.match(visionFollowUpPrompt("proactive_roast"), /定时围观吐槽/);
assert.equal(visionFollowUpPrompt("manual_vision"), "回应你刚才看到的画面。");
assert.deepEqual(TIMED_ROAST_TURN_CONTEXT.tool_policy, {
  allowed_capabilities: [],
  max_tool_calls: 0,
});

const bubbleScroll = { scrollTop: 0, scrollHeight: 480 };
followLatestBubbleText(bubbleScroll);
assert.equal(bubbleScroll.scrollTop, 480);

console.log("speech playback lifecycle checks passed");
