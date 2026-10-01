export interface StardustAgentModelRoute { provider: string; model: string; thinkingMode?: string | null }
export interface StardustAgentAssistantDraft {
  name: string;
  systemPrompt: string;
  route: StardustAgentModelRoute;
  searchRoute?: StardustAgentModelRoute | null;
  tools: string[];
  maxIterations: number;
  maxContextMessages: number;
}
export interface StardustAgentAssistant extends StardustAgentAssistantDraft { id: string; revision: number; createdAt: string; updatedAt: string }
export interface StardustAgentStartRequest {
  assistantId: string;
  expectedRevision: number;
  prompt: string;
  route: StardustAgentModelRoute;
  tools: string[];
  parentId?: string | null;
}
export type StardustAgentToolStatus = "proposed" | "running" | "succeeded" | "failed" | "needs_input" | "pending_approval" | "unknown_outcome" | "not_executed";
export interface StardustAgentToolRecord { callId: string; tool: string; arguments: string; sequence: number; status: StardustAgentToolStatus; output: string }
export type StardustAgentTaskStatus = "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted" | "needs_input" | "pending_approval" | "unknown_outcome" | "budget_exhausted";
export interface StardustAgentTask {
  id: string;
  assistantId: string;
  assistantRevision: number;
  assistant: StardustAgentAssistant;
  route: StardustAgentModelRoute;
  tools: string[];
  parentId: string | null;
  prompt: string;
  status: StardustAgentTaskStatus;
  seq: number;
  revision: number;
  output: string;
  error?: string | null;
  toolRecords: StardustAgentToolRecord[];
  createdAt: string;
  updatedAt: string;
}
export interface StardustAgentToolInfo { id: string; name: string; description: string; requiresSearchRoute: boolean }
export const isStardustAgentActive = (task: StardustAgentTask) => task.status === "queued" || task.status === "running";
