import type { RpBeat } from "./commandBus.ts";
import type { RpMode } from "./tts.ts";

export interface ObjectEventEnvelope {
  protocol_version: string;
  id: string;
  source: string;
  target?: string | null;
  kind: string | Record<string, unknown>;
  correlation_id?: string | null;
  causation_id?: string | null;
  status?: string | null;
  payload?: Record<string, unknown>;
  error?: {
    kind: string | Record<string, unknown>;
    code: string;
    message: string;
    retryable?: boolean;
    details?: unknown;
  } | null;
  timestamp: string;
}

export interface ParsedRpBeatEvent {
  beat: RpBeat;
  route: {
    sessionId: string;
    turnId: string;
    mode: RpMode;
  };
}

const recordValue = (value: unknown): Record<string, unknown> | null =>
  value && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : null;

const canonicalRouteId = /^[A-Za-z0-9._:-]{1,128}$/;
const nonEmptyString = (value: unknown) =>
  typeof value === "string"
    && value === value.trim()
    && canonicalRouteId.test(value)
    ? value
    : null;

const supportedSpeechLanguages = new Set(["zh", "ja", "en"]);
const supportedEmotions = new Set([
  "Normal",
  "Happy",
  "Teasing",
  "Sulking",
  "Angry",
  "Proud",
]);
const safeMotionId = /^[a-z0-9_]{1,64}$/;
const rpBeatWireFields = new Set([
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
]);

/**
 * Decode one validated RP beat without flattening narration into dialogue.
 * Routing identity is mandatory: unscoped beats cannot reach either the
 * companion bubble or a dedicated RP room.
 */
export const parseRpBeatEvent = (event: ObjectEventEnvelope): ParsedRpBeatEvent | null => {
  if (
    event.source !== "engine.dialogue"
    || event.kind !== "output_delta"
    || event.status !== "delta"
  ) {
    return null;
  }
  const payload = recordValue(event.payload);
  if (!payload || payload.event !== "rp_beat" || payload.domain !== "dialogue") return null;
  const rawBeat = recordValue(payload.beat);
  if (!rawBeat) return null;
  const wireFields = Object.keys(rawBeat);
  if (
    wireFields.length !== rpBeatWireFields.size
    || wireFields.some((field) => !rpBeatWireFields.has(field))
  ) {
    return null;
  }

  const schemaId = nonEmptyString(rawBeat.schemaId);
  const sequence = rawBeat.sequence;
  const sessionId = nonEmptyString(rawBeat.sessionId);
  const turnId = nonEmptyString(rawBeat.turnId);
  const correlationId = nonEmptyString(event.correlation_id);
  const outerSessionId = nonEmptyString(payload.session_id);
  const outerSurfaceMode = payload.surface_mode;
  const mode = rawBeat.mode;
  const narrationZh = rawBeat.narrationZh;
  const speechZh = rawBeat.speechZh;
  const speech = rawBeat.speech;
  const speechLanguage = rawBeat.speechLanguage;
  const emotion = rawBeat.emotion;
  const motion = rawBeat.motion;
  const pauseAfterMs = rawBeat.pauseAfterMs;
  const finalBeat = rawBeat.finalBeat;

  if (
    schemaId !== "elaina.rp-beat.v1"
    || typeof sequence !== "number"
    || !Number.isSafeInteger(sequence)
    || sequence < 1
    || sequence > 8
    || !sessionId
    || !turnId
    || !correlationId
    || correlationId !== turnId
    || !outerSessionId
    || outerSessionId !== sessionId
    || outerSurfaceMode !== mode
    || (mode !== "companion" && mode !== "roleplay")
    || typeof narrationZh !== "string"
    || Array.from(narrationZh).length > 600
    || typeof speechZh !== "string"
    || Array.from(speechZh).length > 600
    || typeof speech !== "string"
    || Array.from(speech).length > 600
    || typeof speechLanguage !== "string"
    || !supportedSpeechLanguages.has(speechLanguage)
    || typeof emotion !== "string"
    || !supportedEmotions.has(emotion)
    || typeof motion !== "string"
    || !safeMotionId.test(motion)
    || typeof pauseAfterMs !== "number"
    || !Number.isSafeInteger(pauseAfterMs)
    || pauseAfterMs < 0
    || pauseAfterMs > 1500
    || typeof finalBeat !== "boolean"
  ) {
    return null;
  }

  const narrationEmpty = narrationZh.trim().length === 0;
  const speechZhEmpty = speechZh.trim().length === 0;
  const speechEmpty = speech.trim().length === 0;
  if (
    speechZhEmpty !== speechEmpty
    || (narrationEmpty && speechZhEmpty)
    || (mode === "companion" && (!narrationEmpty || speechZhEmpty))
  ) {
    return null;
  }

  const beat: RpBeat = {
    schemaId,
    sequence,
    narrationZh,
    speechZh,
    speech,
    speechLanguage,
    emotion,
    motion,
    pauseAfterMs,
    finalBeat,
  };

  return { beat, route: { sessionId, turnId, mode } };
};

export const matchRoleplayBeatEvent = (
  event: ObjectEventEnvelope,
  expected: { sessionId: string; turnId: string },
): RpBeat | null => {
  const parsed = parseRpBeatEvent(event);
  if (!parsed || parsed.route.mode !== "roleplay") return null;
  if (event.correlation_id !== expected.turnId) return null;
  if (parsed.route.sessionId !== expected.sessionId || parsed.route.turnId !== expected.turnId) {
    return null;
  }
  return parsed.beat;
};
