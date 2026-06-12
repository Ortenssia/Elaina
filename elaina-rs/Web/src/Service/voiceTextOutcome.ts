export const acceptsVoiceTextOutcome = (
  eventTurnId: string | undefined,
  activeTurnId: string | null,
) => !eventTurnId || eventTurnId === activeTurnId;
