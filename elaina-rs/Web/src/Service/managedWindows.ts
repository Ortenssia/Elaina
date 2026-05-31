export const MANAGED_WINDOW_IDS = ["settings", "platform"] as const;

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
    width: 760,
    height: 650,
    transparent: true,
    decorations: false,
    resizable: true,
    always_on_top: true,
  },
  platform: {
    id: "platform",
    title: "Dialogue Platform",
    url: "index.html?window=platform",
    width: 1200,
    height: 750,
    transparent: true,
    decorations: false,
    resizable: true,
    always_on_top: true,
  },
};
