export interface StardustCodeRoute { provider: string; model: string }
export type StardustCodeHarnessKind = "pi_rpc" | "deepseek_acp" | "custom_acp";
export interface StardustCodeCatalogEntry { kind: StardustCodeHarnessKind; id: string; name: string; package: string; version: string; minimumNodeVersion: string }
export interface StardustCodeRuntimeSelection { nodeExecutable: string | null; npmExecutable: string | null }
export interface StardustCodeRuntimeDiscovery extends StardustCodeRuntimeSelection { ready: boolean; nodeVersion: string | null; npmVersion: string | null; diagnostic: string | null }
export interface StardustCodeCustomLaunch { executable: string; args: string[]; credentialEnvironmentKey: string | null; endpointEnvironmentKey: string | null; modelOptionValue: string | null }
export interface StardustCodePluginConfig { defaultRoute: StardustCodeRoute | null; defaultReasoning: string | null; projectResources: boolean; inheritedEnvironmentKeys: string[]; turnTimeoutSeconds: number }
export interface StardustCodeInstalledRuntime { nodeExecutable: string; npmExecutable: string; entrypoint: string; installationRoot: string; packageVersion: string }
export interface StardustCodeProbe { ready: boolean; nodeVersion: string | null; packageVersion: string | null; protocol: string; capabilities: string[]; permissionMode: string; diagnostic: string | null }
export interface StardustCodePlugin {
  id: string; kind: StardustCodeHarnessKind; name: string; enabled: boolean; installationStatus: "installing" | "ready" | "failed" | "removing";
  revision: number; config: StardustCodePluginConfig; installation: StardustCodeInstalledRuntime | null; customLaunch: StardustCodeCustomLaunch | null;
  probe: StardustCodeProbe | null; error: string | null; createdAt: string; updatedAt: string;
}
export interface StardustCodeInstallRequest { kind: StardustCodeHarnessKind; expectedRevision: number | null; runtime: StardustCodeRuntimeSelection }
export interface StardustCodePluginSaveRequest { pluginId: string; expectedRevision: number; enabled: boolean; config: StardustCodePluginConfig }
export interface StardustCodeCustomRegisterRequest { id: string; name: string; expectedRevision: number | null; launch: StardustCodeCustomLaunch; config: StardustCodePluginConfig }
export interface StardustCodeWorkspaceRequest { name: string; sourceRoot: string; baseRef: string | null }
export interface StardustCodePreparedWorkspace { sourceRoot: string; worktreePath: string; branch: string; baseRef: string }
export interface StardustCodeWorkspace {
  id: string; revision: number; name: string; sourceRoot: string; baseRef: string | null; status: "preparing" | "ready" | "failed";
  prepared: StardustCodePreparedWorkspace | null; error: string | null; createdAt: string; updatedAt: string;
}
export type StardustCodeSessionStatus = "planned" | "starting" | "ready" | "running" | "waiting_permission" | "stopping" | "stopped" | "failed" | "interrupted";
export type StardustCodeTurnStatus = "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted";
export type StardustCodeToolStatus = "proposed" | "running" | "succeeded" | "failed" | "unknown_outcome" | "not_executed";
export interface StardustCodeToolRecord { callId: string; tool: string; arguments: string; sequence: number; status: StardustCodeToolStatus; output: string }
export interface StardustCodePermissionOption { id: string; name: string; kind: string }
export interface StardustCodePermission {
  id: string; revision: number; sessionId: string; turnId: string; processGeneration: string; requestId: string | number;
  callId: string; description: string; options: StardustCodePermissionOption[];
  status: "pending" | "consumed" | "delivery_failed" | "cancelled"; selectedOption: string | null; createdAt: string;
}
export interface StardustCodeTurn {
  id: string; prompt: string; route: StardustCodeRoute; reasoning: string | null; status: StardustCodeTurnStatus;
  output: string; toolRecords: StardustCodeToolRecord[]; permissions: StardustCodePermission[]; stopReason: string | null; error: string | null;
  seq: number; revision: number; createdAt: string; updatedAt: string;
}
export interface StardustCodeConfigChoice { value: string; name: string; group: string | null }
export interface StardustCodeConfigOption { id: string; name: string; category: string | null; currentValue: string; options: StardustCodeConfigChoice[] }
export interface StardustCodeSession {
  id: string; title: string; plugin: StardustCodePlugin; workspace: StardustCodeWorkspace; route: StardustCodeRoute; reasoning: string | null;
  status: StardustCodeSessionStatus; seq: number; revision: number; nativeSessionId: string | null; processGeneration: string | null;
  currentTurnId: string | null; configOptions: StardustCodeConfigOption[]; turns: StardustCodeTurn[]; error: string | null; createdAt: string; updatedAt: string;
}
export interface StardustCodeSessionSummary {
  id: string; title: string; pluginId: string; workspaceId: string; route: StardustCodeRoute; status: StardustCodeSessionStatus;
  seq: number; revision: number; currentTurnId: string | null; turnCount: number; error: string | null; createdAt: string; updatedAt: string;
}
export interface StardustCodeStartRequest { pluginId: string; expectedPluginRevision: number; workspaceId: string; expectedWorkspaceRevision: number; route: StardustCodeRoute; reasoning: string | null; prompt: string }
export interface StardustCodeSendRequest { sessionId: string; expectedRevision: number; route: StardustCodeRoute; reasoning: string | null; prompt: string }
export interface StardustCodePermissionAnswer { sessionId: string; permissionId: string; expectedRevision: number; optionId: string }
export interface StardustCodeHistoryEntry { seq: number; turnId: string | null; kind: string; payload: unknown; timestamp: string }
export interface StardustCodeHistoryPage { entries: StardustCodeHistoryEntry[]; nextSeq: number | null }
export const isStardustCodeTurnActive = (turn: StardustCodeTurn) => turn.status === "queued" || turn.status === "running";
export const isStardustCodeSessionLive = (session: Pick<StardustCodeSession, "status">) => ["starting", "ready", "running", "waiting_permission", "stopping"].includes(session.status);
