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

export type ObjectOperationRole = "dialogue" | "media" | "speech" | "memory" | "renderer" | "agent" | "other";

export const objectEventStatus = (event: ObjectEventEnvelope) => {
  return typeof event.status === "string" ? event.status : "";
};

export const isObjectOperationStarted = (event: ObjectEventEnvelope) => {
  return objectEventStatus(event) === "started";
};

export const isObjectOperationTerminal = (event: ObjectEventEnvelope) => {
  const status = objectEventStatus(event);
  return status === "finished" || status === "failed" || status === "cancelled";
};

export const objectEventMessage = (event: ObjectEventEnvelope) => {
  if (event.error?.message) return event.error.message;
  const payload = event.payload ?? {};
  for (const key of ["message", "text", "summary"]) {
    const value = payload[key];
    if (typeof value === "string" && value.trim()) return value;
  }
  return "";
};

export const objectOperationRole = (event: ObjectEventEnvelope): ObjectOperationRole => {
  const payload = event.payload ?? {};
  const domain = typeof payload.domain === "string" ? payload.domain : "";
  const capabilityId = typeof payload.capability_id === "string" ? payload.capability_id : "";
  const kind = typeof event.kind === "string" ? event.kind : "";

  if (event.source === "engine.dialogue" || domain === "dialogue") return "dialogue";
  if (capabilityId === "capability.vision_analysis") return "media";
  if (capabilityId === "capability.speech_synthesis") return "speech";
  if (capabilityId === "capability.speech_recognition") return "dialogue";
  if (capabilityId === "capability.interactive_voice") return "speech";
  if (domain === "memory" || event.source === "service.memory") return "memory";
  if (event.source === "engine.multimodal" && domain === "multimodal") return "media";
  if (event.source.startsWith("renderer.") || kind.startsWith("render_")) return "renderer";

  // Agent capabilities: any registered capability with capability_id that
  // wasn't matched by the internal runtime handlers above.
  if (capabilityId.startsWith("capability.")) return "agent";

  return "other";
};

export const objectOperationId = (event: ObjectEventEnvelope) => {
  const speechId = event.payload?.speech_id;
  if (typeof speechId === "string" && speechId.trim()) return speechId;
  return event.correlation_id || event.id;
};

export const objectCapabilityOperationId = (event: ObjectEventEnvelope) => {
  return event.causation_id || event.id;
};
