export const acceptsVoiceTextOutcome = (
  eventTurnId: string | undefined,
  activeTurnId: string | null,
) => Boolean(eventTurnId && activeTurnId && eventTurnId === activeTurnId);
