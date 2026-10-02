export const splitVoiceSyncSegments = (text: string): string[] => {
  const pieces = text.match(/[^。！？!?\n\r]+[。！？!?\n\r]*|[。！？!?\n\r]+/g) || [];
  const segments: string[] = [];
  let leadingWhitespace = "";
  for (const piece of pieces) {
    if (piece.trim()) {
      segments.push(leadingWhitespace + piece);
      leadingWhitespace = "";
    } else if (segments.length) {
      segments[segments.length - 1] += piece;
    } else {
      leadingWhitespace += piece;
    }
  }
  return segments;
};

export const voiceSyncRevealCount = (
  segmentCount: number,
  currentTime: number,
  duration: number,
): number => {
  if (segmentCount <= 0 || duration <= 0) return 0;
  const ratio = Math.max(0, Math.min(1, currentTime / duration));
  // Lead the estimated spoken segment by just under half a segment so the
  // readable sentence never has to chase words that are already audible.
  return Math.min(segmentCount, Math.floor(ratio * segmentCount + 0.45) + 1);
};

export const voiceSyncRevealCounts = (
  primarySegmentCount: number,
  subtitleSegmentCount: number,
  currentTime: number,
  duration: number,
) => ({
  primary: voiceSyncRevealCount(primarySegmentCount, currentTime, duration),
  subtitle: voiceSyncRevealCount(subtitleSegmentCount, currentTime, duration),
});
