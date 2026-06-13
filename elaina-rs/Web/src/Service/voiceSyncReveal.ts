export const splitVoiceSyncSegments = (text: string): string[] => {
  const matches = text.match(/[^。！？!?\n\r]+[。！？!?\n\r]*/g);
  if (!matches) return text ? [text] : [];
  return matches.map((segment) => segment.trim()).filter(Boolean);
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
