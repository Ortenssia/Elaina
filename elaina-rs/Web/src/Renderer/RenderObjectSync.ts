import { commandBus } from "../Service/commandBus";
import type { Bounds, HitRegion } from "../Service/commandBus";

/**
 * Syncs the frontend component's render state (visibility, z-index, bounds, and hit regions)
 * to the backend's compositing renderer.
 */
export async function syncRenderObject(
  objectId: string,
  visible: boolean,
  zIndex: number,
  bounds: Bounds | null,
  hitRegions: HitRegion[],
): Promise<void> {
  try {
    await commandBus.updateWindowClickThrough(objectId, visible, zIndex, bounds, hitRegions);
  } catch (error) {
    console.error(`Failed to sync render object ${objectId}:`, error);
  }
}
