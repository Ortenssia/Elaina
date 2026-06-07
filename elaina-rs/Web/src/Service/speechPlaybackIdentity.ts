export const acceptsSpeechPlayback = (
  speechId: string,
  turnId: string | undefined,
  activeSpeechId: string | null,
  activeTurnId: string | null,
): boolean =>
  Boolean(
    activeSpeechId &&
      speechId === activeSpeechId &&
      (turnId === undefined || (Boolean(activeTurnId) && turnId === activeTurnId)),
  );
