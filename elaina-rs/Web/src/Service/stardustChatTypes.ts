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
  /** Built-in tools answers may call; absent means none. */
  tools?: string[];
  /** The official DeepSeek route web search runs through. */
  searchRoute?: StardustChatModelRoute | null;
  /** Tool calls one answer may make; absent means 8. */
  maxToolCalls?: number;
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
  /** The selected continuation; a response with continuations always has one. */
  selectedExchangeId?: string | null;
  /** Tokens the provider reported, if it reported any. */
  usage?: StardustChatTokenUsage | null;
  /** The tools this answer called, in call order. */
  toolCalls?: StardustChatToolCall[];
}
/** One tool chat answers may call. */
export interface StardustChatToolInfo {
  id: string;
  name: string;
  description: string;
  source: "builtin" | "hub" | "plugin" | "mcp";
  /** The MCP server's name, for an MCP tool. */
  serverName?: string;
  /** A call waits for the user unless a grant covers it. */
  requiresApproval: boolean;
}
export type StardustChatToolDecision = "once" | "always" | "deny";
/** A starting point for a new assistant; models and display come from the current one. */
export interface StardustAssistantPreset {
  id: string;
  name: string;
  description: string;
  systemPrompt: string;
  tools: string[];
  maxToolCalls: number;
}
/** A tool an assistant's answers may always call. */
export interface StardustAssistantToolGrant {
  tool: string;
  grantedAt: string;
}
export type StardustChatToolStatus = "running" | "pending_approval" | "completed" | "failed" | "denied" | "cancelled" | "interrupted";
export interface StardustChatToolCall {
  id: string;
  /** The provider's id for the call. */
  callId: string;
  /** The capability the call named. */
  name: string;
  /** The arguments as the model sent them (JSON text). */
  arguments: string;
  status: StardustChatToolStatus;
  result: string;
  error?: string | null;
  seq: number;
  createdAt: string;
}
interface StardustChatTokenUsage {
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
}
export interface StardustChatExchange {
  id: string;
  input: string;
  parentResponseId?: string | null;
  contextSnapshot: StardustResourceContextSnapshot;
  languages?: StardustChatLanguages | null;
  /** The tools this turn's answers may call, when the user narrowed them. */
  tools?: string[] | null;
  responses: StardustChatResponse[];
  selectedResponseId?: string | null;
  createdAt: string;
}
export interface StardustChatTopic {
  id: string;
  assistantId?: string;
  purpose: StardustChatPurpose;
  title: string;
  settings: StardustChatSettings;
  revision: number;
  createdAt: string;
  updatedAt: string;
  /** Position among the assistant's pinned topics; absent when not pinned. */
  pinnedPosition?: number | null;
  openedAt?: string | null;
  /** Unsent composer text; sending clears it. */
  draft?: string;
  /** The first exchange of the active path; set whenever the topic has one. */
  selectedRootId?: string | null;
  /** Every exchange of every branch, oldest first. */
  exchanges: StardustChatExchange[];
}
export interface StardustChatTopicSummary {
  id: string;
  assistantId?: string;
  purpose: StardustChatPurpose;
  title: string;
  revision: number;
  createdAt: string;
  updatedAt: string;
  pinnedPosition?: number | null;
  openedAt?: string | null;
  exchangeCount: number;
  activeResponses: number;
}
/** A message containing every term of a search. */
export interface StardustChatSearchHit {
  topicId: string;
  topicTitle: string;
  purpose: StardustChatPurpose;
  assistantId: string;
  exchangeId: string;
  /** Set when the hit is an answer rather than an input. */
  responseId?: string | null;
  snippet: string;
  createdAt: string;
}
export interface StardustChatSendRequest {
  topicId: string;
  input: string;
  models: StardustChatModelRoute[];
  parentResponseId?: string;
  /** Sends the input as a new sibling of this exchange; excludes `parentResponseId`. */
  editExchangeId?: string;
  languages?: StardustChatLanguages;
  attachmentRefs?: StardustResourceRef[];
  noteRefs?: StardustResourceRef[];
  knowledgeBaseRefs?: StardustKnowledgeRef[];
  /** Narrows this turn to some of the topic's tools; empty offers none. */
  tools?: string[];
}
export interface StardustChatAccepted {
  topicId: string;
  exchangeId: string;
  responseIds: string[];
  revision: number;
  topic: StardustChatTopic;
}

const isPinned = (topic: StardustChatTopicSummary) => typeof topic.pinnedPosition === "number";

/** Pinned topics by position, then the rest by latest activity, as the backend lists them. */
export const orderStardustChatTopics = (topics: StardustChatTopicSummary[]) => [...topics].sort((a, b) =>
  isPinned(a) !== isPinned(b) ? (isPinned(a) ? -1 : 1)
    : isPinned(a) && a.pinnedPosition !== b.pinnedPosition ? a.pinnedPosition! - b.pinnedPosition!
      : b.updatedAt.localeCompare(a.updatedAt) || a.id.localeCompare(b.id));

/** The topic to reopen: the last one opened, else the latest updated. */
export const reopenStardustChatTopic = (topics: StardustChatTopicSummary[]) =>
  topics.reduce<StardustChatTopicSummary | undefined>((best, topic) => {
    if (!best) return topic;
    const [left, right] = [topic.openedAt ?? "", best.openedAt ?? ""];
    return left !== right ? (left > right ? topic : best) : topic.updatedAt > best.updatedAt ? topic : best;
  }, undefined);

/**
 * The pinned order after moving `id` one place up (-1) or down (1) among the
 * topics pinned in `assistantId`, or null when it cannot move. Topics shown
 * under the default assistant after their own was removed keep their own
 * pinned group, so they never join the default one.
 */
export const movePinnedStardustChatTopic = (topics: StardustChatTopicSummary[], assistantId: string, id: string, offset: -1 | 1) => {
  const pinned = orderStardustChatTopics(topics).filter((topic) => isPinned(topic) && (topic.assistantId ?? "default") === assistantId).map((topic) => topic.id);
  const from = pinned.indexOf(id), to = from + offset;
  if (from < 0 || to < 0 || to >= pinned.length) return null;
  [pinned[from], pinned[to]] = [pinned[to], pinned[from]];
  return pinned;
};

/** The active path: the selected first exchange, then each selected answer's selected continuation. */
export const activeStardustChatPath = (topic: StardustChatTopic) => {
  const byId = new Map(topic.exchanges.map((exchange) => [exchange.id, exchange]));
  const path: StardustChatExchange[] = [];
  let next = topic.selectedRootId ? byId.get(topic.selectedRootId) : undefined;
  // Stored pointers only reach later exchanges; the bound guards a corrupt cycle.
  while (next && path.length < topic.exchanges.length) {
    path.push(next);
    const step: StardustChatExchange = next;
    const answer = step.responses.find((response) => response.id === step.selectedResponseId);
    next = answer?.selectedExchangeId ? byId.get(answer.selectedExchangeId) : undefined;
  }
  return path;
};

/** The exchanges continuing the same answer as `exchange` (or all first exchanges), oldest first. */
export const stardustChatSiblings = (topic: StardustChatTopic, exchange: StardustChatExchange) =>
  topic.exchanges.filter((candidate) => (candidate.parentResponseId ?? null) === (exchange.parentResponseId ?? null));

/**
 * Where the next input goes, as the server decides it: after the chosen
 * completed answer at the end of the path; beside that last step again when
 * none of its answers completed; nowhere while completed answers wait for a choice.
 */
export const stardustChatContinuation = (path: StardustChatExchange[]): { parentResponseId?: string; choiceRequired: boolean } => {
  const end = path[path.length - 1];
  if (!end) return { choiceRequired: false };
  const chosen = end.responses.find((response) => response.id === end.selectedResponseId);
  if (chosen?.status === "completed") return { parentResponseId: chosen.id, choiceRequired: false };
  if (end.responses.some((response) => response.status === "completed")) return { choiceRequired: true };
  return { parentResponseId: end.parentResponseId ?? undefined, choiceRequired: false };
};

export const isStardustChatResponseActive = (response: StardustChatResponse) => response.status === "queued" || response.status === "running";

export const stardustChatModelRoute = (route: ModelRoute): StardustChatModelRoute => ({
  provider: route.provider, model: route.model,
  ...(route.thinking_mode === undefined ? {} : { thinking_mode: route.thinking_mode }),
});
