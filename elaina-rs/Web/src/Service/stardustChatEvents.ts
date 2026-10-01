import type { ObjectEventEnvelope } from "./objectEvents";
import type { StardustChatPurpose, StardustChatResponseStatus, StardustChatThread } from "./stardustChatTypes";

export interface StardustChatResponseEvent {
  workspace: StardustChatPurpose;
  threadId: string;
  exchangeId: string;
  responseId: string;
  provider: string;
  model: string;
  status: StardustChatResponseStatus;
  text: string;
  error?: string;
  seq: number;
  revision: number;
}

const statuses = new Set(["queued", "running", "completed", "failed", "cancelled", "interrupted"]);
const events: Record<string, StardustChatResponseStatus> = {
  chat_response_started: "running", chat_response_delta: "running",
  chat_response_finished: "completed", chat_response_failed: "failed",
  chat_response_cancelled: "cancelled",
};
const phases: Record<string, string> = {
  chat_response_started: "started", chat_response_delta: "delta", chat_response_finished: "finished",
  chat_response_failed: "failed", chat_response_cancelled: "cancelled",
};
const canonicalString = (value: unknown): value is string => typeof value === "string" && value.length > 0 && value.trim() === value;

export function parseStardustChatEvent(event: ObjectEventEnvelope): StardustChatResponseEvent | null {
  const value = event.payload;
  if (event.source !== "service.stardust.chat" || event.target !== "ui.frontend" || !value || value.owner !== "stardust"
    || (value.workspace !== "chat" && value.workspace !== "translation")
    || typeof value.event !== "string" || events[value.event] !== value.status || phases[value.event] !== event.status
    || !statuses.has(String(value.status)) || !canonicalString(value.thread_id)
    || !canonicalString(value.exchange_id) || event.correlation_id !== value.exchange_id || !canonicalString(value.response_id)
    || !canonicalString(value.provider) || !canonicalString(value.model)
    || typeof value.text !== "string" || !Number.isSafeInteger(value.seq) || Number(value.seq) < 1
    || !Number.isSafeInteger(value.revision) || Number(value.revision) < 1) return null;
  return {
    workspace: value.workspace, threadId: value.thread_id, exchangeId: value.exchange_id,
    responseId: value.response_id, provider: value.provider, model: value.model,
    status: value.status as StardustChatResponseStatus, text: value.text,
    ...(typeof value.error === "string" ? { error: value.error } : {}),
    seq: Number(value.seq), revision: Number(value.revision),
  };
}

// Each model owns a sequence. A later event for another model cannot suppress
// this model's unseen text; a terminal response never returns to running.
export function applyStardustChatEvent(thread: StardustChatThread, event: StardustChatResponseEvent): StardustChatThread {
  if (thread.id !== event.threadId || thread.purpose !== event.workspace) return thread;
  const exchange = thread.exchanges.find((candidate) => candidate.id === event.exchangeId);
  const response = exchange?.responses.find((candidate) => candidate.id === event.responseId);
  if (!exchange || !response || response.route.provider !== event.provider || response.route.model !== event.model
    || response.seq >= event.seq || (response.status !== "queued" && response.status !== "running")) return thread;
  return {
    ...thread, revision: Math.max(thread.revision, event.revision),
    exchanges: thread.exchanges.map((candidate) => candidate.id !== exchange.id ? candidate : {
      ...candidate, responses: candidate.responses.map((answer) => answer.id !== response.id ? answer : {
        ...answer, status: event.status, text: event.text, seq: event.seq,
        ...(event.error === undefined ? {} : { error: event.error }),
      }),
    }),
  };
}
