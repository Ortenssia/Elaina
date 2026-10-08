import type { StardustQuickAskConfig } from "./tts";
import type { StardustChatOpenRequest } from "./stardustChatOpen";

export function quickAskConfigError(config: StardustQuickAskConfig): string {
  if (!config.shortcut || config.shortcut.trim() !== config.shortcut || /[\u0000-\u001f\u007f-\u009f]/.test(config.shortcut)
    || new TextEncoder().encode(config.shortcut).length > 128) return "快速提问快捷键不能为空，也不能含首尾空格或控制字符，长度最多为 128 字节。";
  if (!/^[A-Za-z0-9_-]{0,128}$/.test(config.assistantId)) return "快速提问助手标识无效，请重新选择。";
  return "";
}

export function parseStardustChatHandoff(value: unknown): StardustChatOpenRequest | null {
  if (!value || typeof value !== "object") return null;
  const request = value as Record<string, unknown>;
  const canonical = (field: unknown): field is string => typeof field === "string" && !!field && field.trim() === field;
  if (request.purpose !== "chat" || !canonical(request.requestId) || !canonical(request.assistantId) || !canonical(request.topicId)) return null;
  return { requestId: request.requestId, purpose: "chat", assistantId: request.assistantId, topicId: request.topicId };
}
