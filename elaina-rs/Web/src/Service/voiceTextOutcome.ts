export const acceptsVoiceTextOutcome = (
  eventTurnId: string | undefined,
  activeTurnId: string | null,
) => Boolean(eventTurnId && activeTurnId && eventTurnId === activeTurnId);

export const voiceTextOutcomeNotice = (
  failed: boolean,
  reason?: string,
) => {
  if (!failed) return "本轮语音已跳过。";
  const detail = reason?.trim();
  return detail
    ? `语音准备失败，已显示文字。（${detail}）`
    : "语音准备失败，已显示文字。";
};
