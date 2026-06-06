export const acceptsSpeechPlayback = (
  speechId: string,
  turnId: string | undefined,
  activeSpeechId: string | null,
  activeTurnId: string | null,
): boolean =>
  Boolean(
    activeSpeechId &&
      activeTurnId &&
      speechId === activeSpeechId &&
      turnId === activeTurnId,
  );
