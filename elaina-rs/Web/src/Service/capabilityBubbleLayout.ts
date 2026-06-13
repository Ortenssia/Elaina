export interface CapabilityLayoutBubble {
  id: string;
  spawnedAt: number;
}

export interface CapabilityBubbleSize {
  width: number;
  height: number;
}

export interface CapabilityBubblePosition {
  x: number;
  y: number;
}

interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

interface CapabilityBubbleLayoutInput {
  bubbles: CapabilityLayoutBubble[];
  bubbleSizes: Record<string, CapabilityBubbleSize>;
  mascotCenterX: number;
  mascotCenterY: number;
  scale: number;
  viewportSize: { width: number; height: number };
}

const MARGIN = 10;
const PADDING = 16;
const FALLBACK_SIZE = { width: 160, height: 42 };
const CANDIDATE_ANGLES = [
  -Math.PI / 2,
  -Math.PI / 4,
  0,
  Math.PI / 4,
  Math.PI / 2,
  3 * Math.PI / 4,
  Math.PI,
  -3 * Math.PI / 4,
];

const clamp = (value: number, minimum: number, maximum: number) =>
  Math.max(minimum, Math.min(value, Math.max(minimum, maximum)));

const overlapArea = (first: Rect, second: Rect) => {
  const width = Math.max(0, Math.min(first.right, second.right) - Math.max(first.left, second.left));
  const height = Math.max(0, Math.min(first.bottom, second.bottom) - Math.max(first.top, second.top));
  return width * height;
};

export const calculateCapabilityBubblePositions = ({
  bubbles,
  bubbleSizes,
  mascotCenterX,
  mascotCenterY,
  scale,
  viewportSize,
}: CapabilityBubbleLayoutInput): Record<string, CapabilityBubblePosition> => {
  const positions: Record<string, CapabilityBubblePosition> = {};
  const occupied: Rect[] = [];
  const baseRadius = 140 * scale;
  const sortedBubbles = [...bubbles].sort((first, second) => first.spawnedAt - second.spawnedAt);

  for (let bubbleIndex = 0; bubbleIndex < sortedBubbles.length; bubbleIndex += 1) {
    const bubble = sortedBubbles[bubbleIndex];
    const size = bubbleSizes[bubble.id] ?? FALLBACK_SIZE;
    let bestCandidate: { position: CapabilityBubblePosition; rect: Rect; overlap: number } | null = null;

    for (let distanceMultiplier = 1; distanceMultiplier <= 3; distanceMultiplier += 1) {
      const radius = baseRadius * distanceMultiplier;
      for (let candidateIndex = 0; candidateIndex < CANDIDATE_ANGLES.length; candidateIndex += 1) {
        const angle = CANDIDATE_ANGLES[(bubbleIndex + candidateIndex) % CANDIDATE_ANGLES.length];
        const centerX = mascotCenterX + Math.cos(angle) * radius;
        const centerY = mascotCenterY + Math.sin(angle) * radius;
        const left = clamp(centerX - size.width / 2, PADDING, viewportSize.width - size.width - PADDING);
        const top = clamp(centerY - size.height / 2, PADDING, viewportSize.height - size.height - PADDING);
        const rect = {
          left: left - MARGIN,
          top: top - MARGIN,
          right: left + size.width + MARGIN,
          bottom: top + size.height + MARGIN,
        };
        const overlap = occupied.reduce((total, current) => total + overlapArea(rect, current), 0);
        const candidate = { position: { x: left, y: top }, rect, overlap };

        if (overlap === 0) {
          bestCandidate = candidate;
          break;
        }
        if (!bestCandidate || overlap < bestCandidate.overlap) {
          bestCandidate = candidate;
        }
      }
      if (bestCandidate?.overlap === 0) break;
    }

    if (bestCandidate) {
      positions[bubble.id] = bestCandidate.position;
      occupied.push(bestCandidate.rect);
    }
  }

  return positions;
};
