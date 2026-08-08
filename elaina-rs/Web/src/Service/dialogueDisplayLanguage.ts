export const selectPrimaryDisplayText = (
  primaryLanguage: string,
  zh: string,
  ja: string,
  en: string,
): string => {
  if (primaryLanguage === "ja") return ja;
  if (primaryLanguage === "en") return en;
  return zh;
};

export const hasVisibleDialogueText = (text: string, subtitle?: string): boolean =>
  Boolean(text || subtitle);

export interface ReplyDisplaySnapshot {
  zh: string;
  ja: string;
  en: string;
}

export const replyDisplaySnapshotForTurn = (
  payload: unknown,
  activeTurnId: string | null,
): ReplyDisplaySnapshot | null => {
  if (!payload || typeof payload !== "object") return null;
  const semanticPayload = payload as Record<string, unknown>;
  const snapshotTurnId = typeof semanticPayload.correlation_id === "string"
    ? semanticPayload.correlation_id
    : "";
  if (!snapshotTurnId || !activeTurnId || snapshotTurnId !== activeTurnId) {
    return null;
  }

  const reply = semanticPayload.reply;
  if (!reply || typeof reply !== "object") return null;
  const fields = reply as Record<string, unknown>;
  return {
    zh: typeof fields.display_zh === "string"
      ? fields.display_zh
      : (typeof fields.zh_text === "string" ? fields.zh_text : ""),
    ja: typeof fields.display_ja === "string"
      ? fields.display_ja
      : (typeof fields.ja_text === "string" ? fields.ja_text : ""),
    en: typeof fields.display_en === "string" ? fields.display_en : "",
  };
};
