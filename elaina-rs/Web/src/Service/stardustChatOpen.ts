import type { StardustChatPurpose } from "./stardustChatTypes";

/** A topic, and optionally one of its messages, to show in its chat or translation view. */
export interface StardustChatOpenRequest {
  /** Native mailbox receipt; acknowledge only after this topic is adopted. */
  requestId?: string;
  purpose: StardustChatPurpose;
  assistantId: string;
  topicId: string;
  exchangeId?: string;
  /** Set to show that answer of the exchange. */
  responseId?: string;
}

let pending: StardustChatOpenRequest | null = null;
const listeners = new Set<() => void>();
const completed = new Set<string>();
export const isStardustChatOpenComplete = (id: string) => completed.has(id);
export const completeStardustChatOpen = (id: string) => {
  completed.add(id);
  if (completed.size > 128) completed.delete(completed.values().next().value!);
  if (pending?.requestId === id) pending = null;
};

/** Hands a request to the view of its purpose, which may not be mounted yet; the latest request wins. */
export const requestStardustChatOpen = (request: StardustChatOpenRequest) => {
  if (request.requestId && completed.has(request.requestId)) return;
  pending = request;
  listeners.forEach((listener) => listener());
};

/** Takes the pending request for `purpose`, if there is one. */
export const takeStardustChatOpen = (purpose: StardustChatPurpose) => {
  if (pending?.purpose !== purpose) return null;
  const request = pending;
  pending = null;
  return request;
};

export const subscribeStardustChatOpen = (listener: () => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};
