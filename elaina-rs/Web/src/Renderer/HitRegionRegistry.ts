import { useEffect } from "react";
import type { HitRegion } from "../Service/commandBus";

export type HitRegionProvider = () => HitRegion[];

const providers = new Map<string, HitRegionProvider>();

export const HitRegionRegistry = {
  register: (id: string, provider: HitRegionProvider) => {
    providers.set(id, provider);
  },
  unregister: (id: string) => {
    providers.delete(id);
  },
  getAll: (): HitRegion[] => {
    const regions: HitRegion[] = [];
    for (const provider of providers.values()) {
      regions.push(...provider());
    }
    return regions;
  },
};

export const useRegisterHitRegion = (id: string, active: boolean, provider: HitRegionProvider) => {
  useEffect(() => {
    if (!active) {
      HitRegionRegistry.unregister(id);
      return;
    }
    HitRegionRegistry.register(id, provider);
    return () => HitRegionRegistry.unregister(id);
  }, [id, active, provider]);
};
