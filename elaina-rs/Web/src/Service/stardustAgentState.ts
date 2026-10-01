import { isStardustAgentActive, type StardustAgentAssistant, type StardustAgentAssistantDraft, type StardustAgentModelRoute, type StardustAgentTask } from "./stardustAgentTypes";

const canonical = (value: unknown): value is string => typeof value === "string" && !!value && value === value.trim() && !/[\u0000-\u001f\u007f]/u.test(value);
const routeValid = (route: StardustAgentModelRoute) => !!route && canonical(route.provider) && new TextEncoder().encode(route.provider).length <= 128
  && canonical(route.model) && new TextEncoder().encode(route.model).length <= 512 && (route.thinkingMode == null || ["enabled", "disabled"].includes(route.thinkingMode));
export const sameStardustAgentRoute = (left: StardustAgentModelRoute, right: StardustAgentModelRoute) => left.provider === right.provider && left.model === right.model && (left.thinkingMode ?? null) === (right.thinkingMode ?? null);
export const sameStardustAgentTools = (left: string[], right: string[]) => left.length === right.length && left.every((tool, index) => tool === right[index]);
const toolsValid = (tools: string[]) => Array.isArray(tools) && tools.length <= 6 && new Set(tools).size === tools.length && tools.every((tool) => canonical(tool) && tool.startsWith("capability.stardust_"));
export const stardustAgentAssistantDraft = (assistant: StardustAgentAssistant): StardustAgentAssistantDraft => ({
  name: assistant.name, systemPrompt: assistant.systemPrompt, route: { ...assistant.route }, searchRoute: assistant.searchRoute ? { ...assistant.searchRoute } : null,
  tools: [...assistant.tools], maxIterations: assistant.maxIterations, maxContextMessages: assistant.maxContextMessages,
});
export const sameStardustAgentDraft = (left: StardustAgentAssistantDraft, right: StardustAgentAssistantDraft) => left.name === right.name && left.systemPrompt === right.systemPrompt
  && sameStardustAgentRoute(left.route, right.route) && (left.searchRoute == null || right.searchRoute == null ? left.searchRoute == right.searchRoute : sameStardustAgentRoute(left.searchRoute, right.searchRoute))
  && sameStardustAgentTools(left.tools, right.tools) && left.maxIterations === right.maxIterations && left.maxContextMessages === right.maxContextMessages;
export function isStardustAgentAssistant(assistant: StardustAgentAssistant): boolean {
  return !!assistant && canonical(assistant.id) && Number.isSafeInteger(assistant.revision) && assistant.revision > 0
    && typeof assistant.createdAt === "string" && typeof assistant.updatedAt === "string" && typeof assistant.name === "string" && !!assistant.name.trim() && Array.from(assistant.name).length <= 80
    && typeof assistant.systemPrompt === "string" && Array.from(assistant.systemPrompt).length <= 12000 && !assistant.systemPrompt.includes("\0")
    && routeValid(assistant.route) && (assistant.searchRoute == null || routeValid(assistant.searchRoute)) && toolsValid(assistant.tools)
    && Number.isInteger(assistant.maxIterations) && assistant.maxIterations >= 1 && assistant.maxIterations <= 32
    && Number.isInteger(assistant.maxContextMessages) && assistant.maxContextMessages >= 2 && assistant.maxContextMessages <= 200;
}
export function isStardustAgentTask(task: StardustAgentTask): boolean {
  return !!task && canonical(task.id) && isStardustAgentAssistant(task.assistant) && task.assistantId === task.assistant.id && task.assistantRevision === task.assistant.revision
    && routeValid(task.route) && toolsValid(task.tools) && task.tools.every((tool) => task.assistant.tools.includes(tool))
    && (task.parentId == null || canonical(task.parentId)) && typeof task.prompt === "string" && !!task.prompt.trim() && !task.prompt.includes("\0") && Array.from(task.prompt).length <= 12000
    && ["queued", "running", "completed", "failed", "cancelled", "interrupted", "needs_input", "pending_approval", "unknown_outcome", "budget_exhausted"].includes(task.status)
    && Number.isSafeInteger(task.seq) && task.seq >= 0 && task.revision === task.seq + 1 && typeof task.output === "string" && new TextEncoder().encode(task.output).length <= 64 * 1024 && (task.error == null || typeof task.error === "string")
    && typeof task.createdAt === "string" && typeof task.updatedAt === "string" && Array.isArray(task.toolRecords) && task.toolRecords.length <= 48 && task.toolRecords.every((record) => !!record && typeof record === "object")
    && new Set(task.toolRecords.map((record) => record.callId)).size === task.toolRecords.length && new Set(task.toolRecords.map((record) => record.sequence)).size === task.toolRecords.length
    && task.toolRecords.reduce((total, record) => total + new TextEncoder().encode(record.arguments).length, 0) <= 256 * 1024
    && task.toolRecords.reduce((total, record) => total + new TextEncoder().encode(record.output).length, 0) <= 256 * 1024
    && task.toolRecords.every((record) => canonical(record.callId) && typeof record.tool === "string" && typeof record.arguments === "string" && typeof record.output === "string"
      && new TextEncoder().encode(record.arguments).length <= 16 * 1024 && new TextEncoder().encode(record.output).length <= 64 * 1024
      && Number.isSafeInteger(record.sequence) && record.sequence >= 1 && ["proposed", "running", "succeeded", "failed", "needs_input", "pending_approval", "unknown_outcome", "not_executed"].includes(record.status));
}
export const sameStardustAgentIdentity = (left: StardustAgentTask, right: StardustAgentTask) => left.id === right.id && left.assistantId === right.assistantId
  && left.assistantRevision === right.assistantRevision && sameStardustAgentDraft(left.assistant, right.assistant) && left.assistant.createdAt === right.assistant.createdAt && left.assistant.updatedAt === right.assistant.updatedAt && left.prompt === right.prompt && left.createdAt === right.createdAt
  && (left.parentId ?? null) === (right.parentId ?? null) && sameStardustAgentRoute(left.route, right.route) && sameStardustAgentTools(left.tools, right.tools);
export function mergeStardustAgentTask(current: StardustAgentTask | undefined, incoming: StardustAgentTask): StardustAgentTask | undefined {
  if (!isStardustAgentTask(incoming)) return current;
  if (!current) return incoming;
  if (!sameStardustAgentIdentity(current, incoming) || incoming.seq <= current.seq || incoming.revision <= current.revision || !isStardustAgentActive(current)) return current;
  if (current.toolRecords.some((record) => {
    const next = incoming.toolRecords.find((item) => item.callId === record.callId);
    if (!next || next.sequence !== record.sequence || next.tool !== record.tool || next.arguments !== record.arguments) return true;
    if (record.status === "proposed") return false;
    if (record.status === "running") return next.status === "proposed";
    return next.status !== record.status || next.output !== record.output;
  })) return current;
  return incoming;
}
