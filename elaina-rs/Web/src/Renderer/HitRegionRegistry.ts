import { useEffect } from "react";
import type { HitRegion } from "../Service/commandBus";

export type HitRegionProvider = () => HitRegion[];

const providers = new Map<string, HitRegionProvider>();
const listeners = new Set<() => void>();

const notify = () => {
  for (const listener of Array.from(listeners)) {
    listener();
  }
};

export const HitRegionRegistry = {
  register: (id: string, provider: HitRegionProvider) => {
    providers.set(id, provider);
    notify();
  },
  unregister: (id: string) => {
    if (providers.delete(id)) {
      notify();
    }
  },
  subscribe: (listener: () => void) => {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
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
