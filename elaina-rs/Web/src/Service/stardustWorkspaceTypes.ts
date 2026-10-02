import type { StardustChatSettings } from "./stardustChatTypes";
import type { StardustDrawingOptions, StardustDrawingRoute } from "./stardustDrawingTypes";

export interface StardustChatDisplay {
  renderMode: "markdown" | "plain";
  fontSize: number;
  fontFamily: "system" | "serif" | "mono";
  lineHeight: number;
  contentWidth: "comfortable" | "wide" | "full";
  mathEnabled: boolean;
  codeHighlight: boolean;
  codeWrap: boolean;
  codeLineNumbers: boolean;
}
export const DEFAULT_STARDUST_CHAT_DISPLAY: StardustChatDisplay = {
  renderMode: "markdown", fontSize: 16, fontFamily: "system", lineHeight: 1.7,
  contentWidth: "comfortable", mathEnabled: true, codeHighlight: true,
  codeWrap: false, codeLineNumbers: false,
};
export interface StardustChatWorkspaceSettings {
  id: string; name: string; revision: number;
  settings: StardustChatSettings;
  display: StardustChatDisplay;
  outputDirectory: string | null;
}
export interface StardustDrawingWorkspaceSettings {
  id: string; name: string; revision: number;
  defaultModel: StardustDrawingRoute | null;
  options: StardustDrawingOptions;
  outputDirectory: string | null;
}
export interface StardustChatWorkspaceCatalog {
  revision: number; selectedId: string; workspaces: StardustChatWorkspaceSettings[];
}
export interface StardustDrawingWorkspaceCatalog {
  revision: number; selectedId: string; workspaces: StardustDrawingWorkspaceSettings[];
}
export type StardustChatExportFormat = "markdown" | "json" | "html";
export interface StardustExportData {
  filename: string; mimeType: string; base64: string;
  sourceId: string; sourceRevision: number; outputDirectory: string | null;
}
export interface StardustSaveResult {
  status: "saved" | "cancelled" | "downloaded";
  filename: string;
  path?: string;
}

export const stardustWorkspaceOwner = (workspaceId: string | undefined, ids: string[]) =>
  workspaceId && ids.includes(workspaceId) ? workspaceId : "default";
