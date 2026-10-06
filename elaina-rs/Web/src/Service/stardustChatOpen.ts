import type { StardustChatPurpose } from "./stardustChatTypes";

/** A topic, and optionally one of its messages, to show in its chat or translation view. */
export interface StardustChatOpenRequest {
  purpose: StardustChatPurpose;
  assistantId: string;
  topicId: string;
  exchangeId?: string;
  /** Set to show that answer of the exchange. */
  responseId?: string;
}

let pending: StardustChatOpenRequest | null = null;
const listeners = new Set<() => void>();

/** Hands a request to the view of its purpose, which may not be mounted yet; the latest request wins. */
export const requestStardustChatOpen = (request: StardustChatOpenRequest) => {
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
