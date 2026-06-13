export const CAPABILITY_BUBBLE_MIN_VISIBLE_MS = 4000;
export const CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS = 3000;
export const CAPABILITY_BUBBLE_MAX_ACTIVE_MS = 45000;

export const capabilityBubbleRemovalDelay = (
  spawnedAt: number,
  terminalAt: number,
) =>
  Math.max(
    CAPABILITY_BUBBLE_MIN_VISIBLE_MS - Math.max(0, terminalAt - spawnedAt),
    CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS,
  );
