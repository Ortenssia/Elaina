import type { ObjectEventEnvelope } from "./objectEvents.ts";
import { parseCompanionLifeState, type CompanionLifeState } from "./lifeState.ts";

export interface CompanionBeat {
  schemaId: "elaina.companion-beat.v1";
  sequence: number;
  spokenZh: string;
  speech: string;
  speechLanguage: "zh" | "ja" | "en";
  emotion: "Normal" | "Happy" | "Teasing" | "Sulking" | "Angry" | "Proud";
  motion: string;
  pauseAfterMs: number;
  finalBeat: boolean;
  lifeState?: CompanionLifeState;
}

export interface ParsedCompanionBeatEvent {
  beat: CompanionBeat;
  route: { sessionId: string; turnId: string };
}

const canonicalRouteId = /^[A-Za-z0-9._:-]{1,128}$/;
const safeMotionId = /^[a-z0-9_]{1,64}$/;
const languages = new Set(["zh", "ja", "en"]);
const emotions = new Set(["Normal", "Happy", "Teasing", "Sulking", "Angry", "Proud"]);
const wireFields = new Set([
  "schemaId",
  "sequence",
  "sessionId",
  "turnId",
  "spokenZh",
  "speech",
  "speechLanguage",
  "emotion",
  "motion",
  "pauseAfterMs",
  "finalBeat",
]);

const record = (value: unknown): Record<string, unknown> | null =>
  value && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown>
    : null;

const routeId = (value: unknown): string | null =>
  typeof value === "string" && value === value.trim() && canonicalRouteId.test(value)
    ? value
    : null;

export const parseCompanionBeatEvent = (
  event: ObjectEventEnvelope,
): ParsedCompanionBeatEvent | null => {
  if (event.source !== "engine.dialogue" || event.kind !== "output_delta" || event.status !== "delta") {
    return null;
  }
  const payload = record(event.payload);
  const raw = record(payload?.beat);
  if (
    !payload
    || payload.domain !== "dialogue"
    || payload.event !== "companion_beat"
    || payload.surface_mode !== "companion"
    || !raw
    || Object.keys(raw).length !== wireFields.size + ("lifeState" in raw ? 1 : 0)
    || Object.keys(raw).some((field) => !wireFields.has(field) && field !== "lifeState")
  ) {
    return null;
  }

  const sessionId = routeId(raw.sessionId);
  const turnId = routeId(raw.turnId);
  const correlationId = routeId(event.correlation_id);
  const outerSessionId = routeId(payload.session_id);
  const sequence = raw.sequence;
  const spokenZh = raw.spokenZh;
  const speech = raw.speech;
  const speechLanguage = raw.speechLanguage;
  const emotion = raw.emotion;
  const motion = raw.motion;
  const pauseAfterMs = raw.pauseAfterMs;
  const finalBeat = raw.finalBeat;
  const lifeState = "lifeState" in raw ? parseCompanionLifeState(raw.lifeState) : undefined;
  if (
    raw.schemaId !== "elaina.companion-beat.v1"
    || !sessionId
    || !turnId
    || correlationId !== turnId
    || outerSessionId !== sessionId
    || typeof sequence !== "number"
    || !Number.isSafeInteger(sequence)
    || sequence < 1
    || sequence > 6
    || typeof spokenZh !== "string"
    || spokenZh.trim().length === 0
    || Array.from(spokenZh).length > 600
    || typeof speech !== "string"
    || Array.from(speech).length > 600
    || typeof speechLanguage !== "string"
    || !languages.has(speechLanguage)
    || typeof emotion !== "string"
    || !emotions.has(emotion)
    || typeof motion !== "string"
    || !safeMotionId.test(motion)
    || typeof pauseAfterMs !== "number"
    || !Number.isSafeInteger(pauseAfterMs)
    || pauseAfterMs < 0
    || pauseAfterMs > 1500
    || typeof finalBeat !== "boolean"
    || lifeState === null
  ) {
    return null;
  }

  return {
    beat: {
      schemaId: "elaina.companion-beat.v1",
      sequence,
      spokenZh,
      speech,
      speechLanguage: speechLanguage as CompanionBeat["speechLanguage"],
      emotion: emotion as CompanionBeat["emotion"],
      motion,
      pauseAfterMs,
      finalBeat,
      ...(lifeState ? { lifeState } : {}),
    },
    route: { sessionId, turnId },
  };
};
