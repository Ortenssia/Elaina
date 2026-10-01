import type { ObjectEventEnvelope } from "./objectEvents.ts";

export interface StardustAudioRoute {
  sessionId: string;
  turnId: string;
  speechId: string;
}

export interface StardustAudioSegment {
  eventId: string;
  speechId: string;
  sequence: number;
  wavPath: string;
  pauseAfterMs: number;
}

export const takeStardustAudioSegment = (
  event: ObjectEventEnvelope,
  expected: StardustAudioRoute,
  playedEventIds: Set<string>,
): StardustAudioSegment | null => {
  if (event.source !== "engine.multimodal" || event.status !== "delta") return null;
  const payload = event.payload ?? {};
  if (payload.event !== "tts_segment_synthesized") return null;
  if (
    payload.owner !== "stardust"
    || payload.subsystem !== "conversation"
    || payload.surface_mode !== "stardust"
    || payload.session_id !== expected.sessionId
    || payload.turn_id !== expected.turnId
    || payload.speech_id !== expected.speechId
    || event.correlation_id !== expected.speechId
  ) return null;

  const wavPath = typeof payload.wav_path === "string" ? payload.wav_path.trim() : "";
  const eventId = event.id.trim();
  const sequence = payload.sequence;
  const pauseAfterMs = payload.pause_after_ms;
  if (
    !wavPath
    || !eventId
    || typeof sequence !== "number"
    || !Number.isSafeInteger(sequence)
    || sequence < 1
    || typeof pauseAfterMs !== "number"
    || !Number.isSafeInteger(pauseAfterMs)
    || pauseAfterMs < 0
    || pauseAfterMs > 1500
    || playedEventIds.has(eventId)
  ) return null;

  playedEventIds.add(eventId);
  return {
    eventId,
    speechId: expected.speechId,
    sequence,
    wavPath,
    pauseAfterMs,
  };
};
