const MANAGED_WINDOW_IDS = ["settings", "provider_setup", "theater"] as const;

export type ManagedWindowId = (typeof MANAGED_WINDOW_IDS)[number];
export type AppWindowTarget = ManagedWindowId | "main" | "unknown";

export const isManagedWindowId = (value: string): value is ManagedWindowId =>
  (MANAGED_WINDOW_IDS as readonly string[]).includes(value);

export interface ManagedWindowDescriptor {
  id: ManagedWindowId;
  title: string;
  url: `index.html?window=${ManagedWindowId}`;
  width: number;
  height: number;
  min_width?: number;
  min_height?: number;
  resizable?: boolean;
  transparent?: boolean;
  decorations?: boolean;
  always_on_top?: boolean;
}

export const MANAGED_WINDOWS: Record<ManagedWindowId, ManagedWindowDescriptor> = {
  settings: {
    id: "settings",
    title: "Settings",
    url: "index.html?window=settings",
    width: 1120,
    height: 780,
    min_width: 960,
    min_height: 680,
    transparent: true,
    decorations: false,
    resizable: true,
    always_on_top: false,
  },
  provider_setup: {
    id: "provider_setup",
    title: "Elaina · 新增供应商",
    url: "index.html?window=provider_setup",
    width: 560,
    height: 730,
    min_width: 480,
    min_height: 560,
    transparent: true,
    decorations: false,
    resizable: true,
    always_on_top: false,
  },
  theater: {
    id: "theater",
    title: "Elaina · 视觉小说剧场",
    url: "index.html?window=theater",
    width: 1280,
    height: 760,
    min_width: 960,
    min_height: 620,
    transparent: false,
    decorations: false,
    resizable: true,
    always_on_top: false,
  },
};
