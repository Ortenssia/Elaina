import { commandBus } from "../Service/commandBus";
import type { Bounds, HitRegion } from "../Service/commandBus";
import { LatestOnlySync } from "./RenderObjectSyncCoordinator";

const RENDER_STATE_HEARTBEAT_MS = 5_000;
const RENDER_STATE_RETRY_DELAYS_MS = [100, 500, 1_500] as const;

interface RenderObjectSnapshot {
  visible: boolean;
  zIndex: number;
  bounds: Bounds | null;
  hitRegions: HitRegion[];
  pixelRatio: number;
}

const coordinators = new Map<
  string,
  LatestOnlySync<RenderObjectSnapshot>
>();

const monotonicNow = () => globalThis.performance?.now?.() ?? Date.now();

const snapshotKey = (snapshot: RenderObjectSnapshot) =>
  JSON.stringify([
    snapshot.visible,
    snapshot.zIndex,
    snapshot.bounds,
    snapshot.hitRegions,
    snapshot.pixelRatio,
  ]);

const coordinatorFor = (objectId: string) => {
  const existing = coordinators.get(objectId);
  if (existing) return existing;

  const coordinator = new LatestOnlySync<RenderObjectSnapshot>({
    keyOf: snapshotKey,
    heartbeatMs: RENDER_STATE_HEARTBEAT_MS,
    retryDelaysMs: RENDER_STATE_RETRY_DELAYS_MS,
    now: monotonicNow,
    dispatch: (snapshot) =>
      commandBus.updateWindowClickThrough(
        objectId,
        snapshot.visible,
        snapshot.zIndex,
        snapshot.bounds,
        snapshot.hitRegions,
        snapshot.pixelRatio,
      ),
    onError: (error) => {
      console.error(`Failed to sync render object ${objectId}:`, error);
    },
  });
  coordinators.set(objectId, coordinator);
  return coordinator;
};

/**
 * Syncs the frontend component's render state (visibility, z-index, bounds, and hit regions)
 * to the backend's compositing renderer.
 */
export function syncRenderObject(
  objectId: string,
  visible: boolean,
  zIndex: number,
  bounds: Bounds | null,
  hitRegions: HitRegion[],
): void {
  try {
    void coordinatorFor(objectId).submit({
      visible,
      zIndex,
      bounds,
      hitRegions,
      pixelRatio: globalThis.devicePixelRatio || 1,
    });
  } catch (error) {
    console.error(`Failed to sync render object ${objectId}:`, error);
  }
}
