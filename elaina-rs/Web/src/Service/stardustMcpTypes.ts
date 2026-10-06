/** A variable an MCP server sees, copied from Elaina's environment (`.env`) at launch. */
export interface StardustMcpEnvRef {
  name: string;
  from: string;
}
export type StardustMcpTransport =
  | { kind: "stdio"; command: string; args: string[]; cwd?: string | null; env: StardustMcpEnvRef[] }
  | { kind: "http"; url: string; bearerTokenFrom?: string | null };
export interface StardustMcpServerDraft {
  name: string;
  enabled: boolean;
  timeoutSeconds: number;
  transport: StardustMcpTransport;
}
export type StardustMcpHealth = "connecting" | "supported" | "degraded" | "unsupported" | "disabled";
export interface StardustMcpServerStatus {
  health: StardustMcpHealth;
  /** Capability ids of the registered tools. */
  tools: string[];
  skipped: { name: string; reason: string }[];
  error?: string | null;
}
export interface StardustMcpServer extends StardustMcpServerDraft {
  id: string;
  revision: number;
  createdAt: string;
  updatedAt: string;
  status: StardustMcpServerStatus;
}
export const stardustMcpHealthLabels: Record<StardustMcpHealth, string> = {
  connecting: "连接中", supported: "可用", degraded: "部分可用", unsupported: "不可用", disabled: "已停用",
};
/** The definition of a server, as a save sends it. */
export const stardustMcpDraft = (server: StardustMcpServer): StardustMcpServerDraft => ({
  name: server.name, enabled: server.enabled, timeoutSeconds: server.timeoutSeconds, transport: structuredClone(server.transport),
});
