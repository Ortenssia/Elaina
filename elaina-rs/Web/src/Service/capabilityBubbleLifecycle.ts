export const CAPABILITY_BUBBLE_MIN_VISIBLE_MS = 1500;
export const CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS = 1200;
export const CAPABILITY_BUBBLE_MAX_ACTIVE_MS = 15000;

export const capabilityBubbleRemovalDelay = (
  spawnedAt: number,
  terminalAt: number,
) =>
  Math.max(
    CAPABILITY_BUBBLE_MIN_VISIBLE_MS - Math.max(0, terminalAt - spawnedAt),
    CAPABILITY_BUBBLE_TERMINAL_VISIBLE_MS,
  );
