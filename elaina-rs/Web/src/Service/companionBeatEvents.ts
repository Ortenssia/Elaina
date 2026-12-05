import type { ObjectEventEnvelope } from "./objectEvents.ts";
import { parseCompanionLifeState, type CompanionLifeState } from "./lifeState.ts";

export type CompanionEmotion =
  | "Normal"
  | "Happy"
  | "Teasing"
  | "Sulking"
  | "Angry"
  | "Proud"
  | "Smug"
  | "Deadpan"
  | "Annoyed"
  | "Sad"
  | "Embarrassed"
  | "Curious"
  | "Gentle"
  | "Surprised"
  | "Sigh"
  | "Excited";

export interface CompanionBeat {
  schemaId: "elaina.companion-beat.v1";
  sequence: number;
  spokenZh: string;
  speech: string;
  speechLanguage: "zh" | "ja" | "en";
  emotion: CompanionEmotion;
  motion: string;
  pauseAfterMs: number;
  assistText?: string;
  prosodyAnchor?: string;
  styleWeight?: number;
  camera?: "center" | "focus_speaker" | "close_up" | "wide" | "shake";
  finalBeat: boolean;
  lifeState?: CompanionLifeState;
}

export interface ParsedCompanionBeatEvent {
  beat: CompanionBeat;
  route: { sessionId: string; turnId: string };
}

const canonicalRouteId = /^[A-Za-z0-9._:-]{1,128}$/;
const safeMotionId = /^[a-z0-9_]{1,64}$/;
const safeAnchorId = /^[a-z0-9_-]{1,48}$/;
const languages = new Set(["zh", "ja", "en"]);
const emotions = new Set([
  "Normal",
  "Happy",
  "Teasing",
  "Sulking",
  "Angry",
  "Proud",
  "Smug",
  "Deadpan",
  "Annoyed",
  "Sad",
  "Embarrassed",
  "Curious",
  "Gentle",
  "Surprised",
  "Sigh",
  "Excited",
]);
const cameras = new Set(["center", "focus_speaker", "close_up", "wide", "shake"]);
const requiredWireFields = new Set([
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
const optionalWireFields = new Set([
  "lifeState",
  "assistText",
  "prosodyAnchor",
  "styleWeight",
  "camera",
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
  ) {
    return null;
  }
  const rawKeys = Object.keys(raw);
  for (const required of requiredWireFields) {
    if (!(required in raw)) return null;
  }
  for (const field of rawKeys) {
    if (!requiredWireFields.has(field) && !optionalWireFields.has(field)) {
      return null;
    }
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

  const assistText = raw.assistText;
  const prosodyAnchor = raw.prosodyAnchor;
  const styleWeight = raw.styleWeight;
  const camera = raw.camera;
  if (
    (assistText !== undefined && (typeof assistText !== "string" || Array.from(assistText).length > 120))
    || (prosodyAnchor !== undefined && (typeof prosodyAnchor !== "string" || !safeAnchorId.test(prosodyAnchor)))
    || (styleWeight !== undefined && (typeof styleWeight !== "number" || !Number.isFinite(styleWeight) || styleWeight < 0 || styleWeight > 2))
    || (camera !== undefined && (typeof camera !== "string" || !cameras.has(camera)))
  ) {
    return null;
  }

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
      ...(typeof assistText === "string" && assistText.trim() ? { assistText: assistText.trim() } : {}),
      ...(typeof prosodyAnchor === "string" ? { prosodyAnchor } : {}),
      ...(typeof styleWeight === "number" ? { styleWeight } : {}),
      ...(typeof camera === "string" ? { camera: camera as CompanionBeat["camera"] } : {}),
      finalBeat,
      ...(lifeState ? { lifeState } : {}),
    },
    route: { sessionId, turnId },
  };
};
