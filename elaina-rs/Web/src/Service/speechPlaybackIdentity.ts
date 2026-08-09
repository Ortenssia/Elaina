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

export const acceptsSpeechPlaybackCompletion = (
  speechId: string,
  turnId: string | undefined,
  activeSpeechId: string | null,
  activeTurnId: string | null,
): boolean =>
  turnId !== undefined
    ? Boolean(
        activeSpeechId
          && speechId === activeSpeechId
          && activeTurnId
          && turnId === activeTurnId,
      )
    : Boolean(activeSpeechId && speechId === activeSpeechId);
