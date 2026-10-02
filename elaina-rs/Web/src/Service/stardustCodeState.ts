import { isStardustCodeTurnActive, type StardustCodePlugin, type StardustCodeRoute, type StardustCodeSession, type StardustCodeSessionSummary, type StardustCodeTurn, type StardustCodeWorkspace } from "./stardustCodeTypes";

const canonical = (value: unknown): value is string => typeof value === "string" && !!value && value.trim() === value && !/[\u0000-\u001f\u007f]/u.test(value);
const positive = (value: number) => Number.isSafeInteger(value) && value > 0;
const bytes = (value: string) => new TextEncoder().encode(value).length;
const sessionStatuses = ["planned", "starting", "ready", "running", "waiting_permission", "stopping", "stopped", "failed", "interrupted"];
export const sameStardustCodeRoute = (left: StardustCodeRoute, right: StardustCodeRoute) => left.provider === right.provider && left.model === right.model;
export const isStardustCodeRoute = (route: StardustCodeRoute) => !!route && canonical(route.provider) && bytes(route.provider) <= 128 && canonical(route.model) && bytes(route.model) <= 512;
export const validStardustCodePrompt = (prompt: string) => typeof prompt === "string" && !!prompt.trim() && !prompt.includes("\0") && Array.from(prompt).length <= 12000;
export function isStardustCodePlugin(plugin: StardustCodePlugin): boolean {
  return !!plugin && canonical(plugin.id) && ["pi_rpc", "deepseek_acp", "custom_acp"].includes(plugin.kind) && typeof plugin.name === "string"
    && positive(plugin.revision) && typeof plugin.enabled === "boolean" && ["installing", "ready", "failed", "removing"].includes(plugin.installationStatus)
    && !!plugin.config && (plugin.config.defaultRoute == null || isStardustCodeRoute(plugin.config.defaultRoute))
    && (plugin.config.defaultReasoning == null || typeof plugin.config.defaultReasoning === "string") && typeof plugin.config.projectResources === "boolean"
    && Array.isArray(plugin.config.inheritedEnvironmentKeys) && plugin.config.inheritedEnvironmentKeys.every(canonical)
    && positive(plugin.config.turnTimeoutSeconds) && typeof plugin.createdAt === "string" && typeof plugin.updatedAt === "string";
}
export function isStardustCodeWorkspace(workspace: StardustCodeWorkspace): boolean {
  return !!workspace && canonical(workspace.id) && positive(workspace.revision) && typeof workspace.name === "string" && canonical(workspace.sourceRoot)
    && ["preparing", "ready", "failed"].includes(workspace.status) && (workspace.status !== "ready" || !!workspace.prepared && canonical(workspace.prepared.worktreePath)
      && canonical(workspace.prepared.branch) && canonical(workspace.prepared.baseRef) && workspace.prepared.sourceRoot === workspace.sourceRoot)
    && typeof workspace.createdAt === "string" && typeof workspace.updatedAt === "string";
}
export function isStardustCodeTurn(turn: StardustCodeTurn, sessionId: string): boolean {
  return !!turn && canonical(turn.id) && validStardustCodePrompt(turn.prompt) && isStardustCodeRoute(turn.route)
    && ["queued", "running", "completed", "failed", "cancelled", "interrupted"].includes(turn.status) && typeof turn.output === "string" && bytes(turn.output) <= 128 * 1024
    && Number.isSafeInteger(turn.seq) && turn.seq >= 0 && positive(turn.revision) && turn.revision === turn.seq + 1 && typeof turn.createdAt === "string" && typeof turn.updatedAt === "string"
    && Array.isArray(turn.toolRecords) && turn.toolRecords.length <= 64 && turn.toolRecords.every((record) => !!record && canonical(record.callId) && typeof record.tool === "string"
      && positive(record.sequence) && ["proposed", "running", "succeeded", "failed", "unknown_outcome", "not_executed"].includes(record.status)
      && typeof record.arguments === "string" && bytes(record.arguments) <= 16 * 1024 && typeof record.output === "string" && bytes(record.output) <= 64 * 1024)
    && new Set(turn.toolRecords.map((record) => record.callId)).size === turn.toolRecords.length && new Set(turn.toolRecords.map((record) => record.sequence)).size === turn.toolRecords.length
    && turn.toolRecords.reduce((total, record) => total + bytes(record.output), 0) <= 256 * 1024
    && Array.isArray(turn.permissions) && new Set(turn.permissions.map((ticket) => ticket?.id)).size === turn.permissions.length
    && turn.permissions.every((ticket) => !!ticket && canonical(ticket.id) && positive(ticket.revision) && ticket.sessionId === sessionId && ticket.turnId === turn.id
      && canonical(ticket.processGeneration) && canonical(ticket.callId) && typeof ticket.description === "string" && ["pending", "consumed", "delivery_failed", "cancelled"].includes(ticket.status)
      && Array.isArray(ticket.options) && ticket.options.length > 0 && new Set(ticket.options.map((option) => option?.id)).size === ticket.options.length
      && ticket.options.every((option) => !!option && canonical(option.id) && typeof option.name === "string" && typeof option.kind === "string"));
}
export function isStardustCodeSessionSummary(session: StardustCodeSessionSummary): boolean {
  return !!session && canonical(session.id) && typeof session.title === "string" && canonical(session.pluginId) && canonical(session.workspaceId)
    && isStardustCodeRoute(session.route) && sessionStatuses.includes(session.status) && positive(session.revision) && Number.isSafeInteger(session.seq) && session.seq >= 0 && session.revision === session.seq + 1
    && Number.isSafeInteger(session.turnCount) && session.turnCount >= 0 && session.turnCount <= 64 && typeof session.createdAt === "string" && typeof session.updatedAt === "string";
}
export const stardustCodeSummary = (session: StardustCodeSession): StardustCodeSessionSummary => ({
  id: session.id, title: session.title, pluginId: session.plugin.id, workspaceId: session.workspace.id, route: { ...session.route }, status: session.status,
  seq: session.seq, revision: session.revision, currentTurnId: session.currentTurnId, turnCount: session.turns.length, error: session.error, createdAt: session.createdAt, updatedAt: session.updatedAt,
});
export function isStardustCodeSession(session: StardustCodeSession): boolean {
  return !!session && isStardustCodePlugin(session.plugin) && isStardustCodeWorkspace(session.workspace) && Array.isArray(session.turns) && session.turns.length <= 64
    && isStardustCodeSessionSummary(stardustCodeSummary(session)) && session.turns.every((turn) => isStardustCodeTurn(turn, session.id))
    && new Set(session.turns.map((turn) => turn.id)).size === session.turns.length && (session.currentTurnId == null || session.turns.some((turn) => turn.id === session.currentTurnId))
    && Array.isArray(session.configOptions) && session.configOptions.every((option) => !!option && canonical(option.id) && typeof option.name === "string" && typeof option.currentValue === "string"
      && Array.isArray(option.options) && option.options.every((choice) => typeof choice.value === "string" && typeof choice.name === "string"));
}
export const sameStardustCodeIdentity = (left: StardustCodeSession, right: StardustCodeSession) => left.id === right.id && left.createdAt === right.createdAt
  && left.plugin.id === right.plugin.id && left.plugin.kind === right.plugin.kind && JSON.stringify(left.workspace) === JSON.stringify(right.workspace);
export function mergeStardustCodeSession(current: StardustCodeSession | null, incoming: StardustCodeSession): StardustCodeSession | null {
  if (!isStardustCodeSession(incoming)) return current;
  if (!current) return incoming;
  if (!sameStardustCodeIdentity(current, incoming) || incoming.revision <= current.revision || incoming.seq < current.seq) return current;
  if (current.turns.some((turn) => {
    const next = incoming.turns.find((item) => item.id === turn.id);
    if (!next || turn.prompt !== next.prompt || !sameStardustCodeRoute(turn.route, next.route) || turn.reasoning !== next.reasoning || turn.createdAt !== next.createdAt || next.revision < turn.revision || next.seq < turn.seq) return true;
    if (!isStardustCodeTurnActive(turn)) return JSON.stringify(next) !== JSON.stringify(turn);
    return turn.toolRecords.some((record) => {
      const receipt = next.toolRecords.find((item) => item.callId === record.callId);
      return !receipt || receipt.tool !== record.tool || receipt.arguments !== record.arguments || receipt.sequence !== record.sequence
        || (record.status === "running" && receipt.status === "proposed") || (!["proposed", "running"].includes(record.status) && (receipt.status !== record.status || receipt.output !== record.output));
    }) || turn.permissions.some((ticket) => {
      const permission = next.permissions.find((item) => item.id === ticket.id);
      return !permission || permission.revision < ticket.revision || permission.sessionId !== ticket.sessionId || permission.turnId !== ticket.turnId || permission.processGeneration !== ticket.processGeneration
        || permission.requestId !== ticket.requestId || permission.callId !== ticket.callId || permission.description !== ticket.description || JSON.stringify(permission.options) !== JSON.stringify(ticket.options)
        || (ticket.status !== "pending" && (permission.selectedOption !== ticket.selectedOption || (permission.status !== ticket.status && !(ticket.status === "consumed" && permission.status === "delivery_failed"))));
    });
  })) return current;
  return incoming;
}
