import type { OfflineTravelBridgeSnapshot } from "./commandBus";

const LONG_GAP_MS = 6 * 60 * 60 * 1000;
const STARTUP_WINDOW_MS = 5 * 60 * 1000;

export function selectStartupJourney(
  bridge: OfflineTravelBridgeSnapshot | null | undefined,
  nowMs = Date.now(),
): OfflineTravelBridgeSnapshot | null {
  if (!bridge?.story) return null;
  const start = Date.parse(bridge.last_observed_at);
  const resumed = Date.parse(bridge.resumed_at);
  if (!Number.isFinite(start) || !Number.isFinite(resumed)) return null;
  if (resumed - start < LONG_GAP_MS) return null;
  if (nowMs < resumed || nowMs - resumed > STARTUP_WINDOW_MS) return null;
  const { premise, beats, lingering_thought } = bridge.story;
  if (!premise?.trim() || !lingering_thought?.trim()) return null;
  if (!Array.isArray(beats) || beats.length === 0 || beats.some((beat) => !beat?.trim())) return null;
  return bridge;
}
