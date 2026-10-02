import type { ModelRoute } from "./tts";
import type { StardustKnowledgeRef, StardustResourceContextSnapshot, StardustResourceRef } from "./stardustResourceTypes";

export type StardustChatPurpose = "chat" | "translation";
export type StardustChatResponseStatus = "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted";
export type StardustChatModelRoute = Pick<ModelRoute, "provider" | "model" | "thinking_mode">;

export interface StardustChatSettings {
  models: StardustChatModelRoute[];
  systemPrompt: string;
  maxContextMessages: number;
  sourceLanguage: string;
  targetLanguage: string;
}
export interface StardustChatLanguages {
  sourceLanguage: string;
  targetLanguage: string;
}
export interface StardustChatResponse {
  id: string;
  route: StardustChatModelRoute;
  status: StardustChatResponseStatus;
  text: string;
  error?: string | null;
  seq: number;
}
export interface StardustChatExchange {
  id: string;
  input: string;
  parentResponseId?: string | null;
  contextSnapshot: StardustResourceContextSnapshot;
  languages?: StardustChatLanguages | null;
  responses: StardustChatResponse[];
  selectedResponseId?: string | null;
  createdAt: string;
}
export interface StardustChatThread {
  id: string;
  workspaceId?: string;
  purpose: StardustChatPurpose;
  title: string;
  settings: StardustChatSettings;
  revision: number;
  createdAt: string;
  updatedAt: string;
  exchanges: StardustChatExchange[];
}
export interface StardustChatThreadSummary {
  id: string;
  workspaceId?: string;
  purpose: StardustChatPurpose;
  title: string;
  revision: number;
  createdAt: string;
  updatedAt: string;
  exchangeCount: number;
  activeResponses: number;
}
export interface StardustChatSendRequest {
  threadId: string;
  input: string;
  models: StardustChatModelRoute[];
  parentResponseId?: string;
  languages?: StardustChatLanguages;
  attachmentRefs?: StardustResourceRef[];
  noteRefs?: StardustResourceRef[];
  knowledgeBaseRefs?: StardustKnowledgeRef[];
}
export interface StardustChatAccepted {
  threadId: string;
  exchangeId: string;
  responseIds: string[];
  revision: number;
  thread: StardustChatThread;
}

export const isStardustChatResponseActive = (response: StardustChatResponse) => response.status === "queued" || response.status === "running";

export const stardustChatModelRoute = (route: ModelRoute): StardustChatModelRoute => ({
  provider: route.provider, model: route.model,
  ...(route.thinking_mode === undefined ? {} : { thinking_mode: route.thinking_mode }),
});
