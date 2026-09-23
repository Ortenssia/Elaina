interface Layer {
  name: string;
  filename: string;
  width: number;
  height: number;
  x: number;
  y: number;
  z_index: number;
  depth: number;
  shift_depth?: number;
  visible?: boolean;
  opacity?: number;
  blend_mode?: string;
}

export interface MascotLayout {
  model_name: string;
  canvas_width: number;
  canvas_height: number;
  layers: Layer[];
  cache_dir: string;
  effects?: MascotEffects | null;
}

export interface MascotEffects {
  mood_overlays?: Record<string, MoodOverlayConfig>;
}

interface MoodOverlayConfig {
  blush?: BlushConfig;
}

interface BlushConfig {
  enabled?: boolean;
  anchor?: "face" | "mouth";
  centers?: [number, number][];
  radius?: [number, number];
  color?: string;
  alpha?: number;
}

export function authoredMouthBounds(
  bounds: [number, number, number, number],
  sourceHeight: number,
  faceHeight: number,
  amplitude: number,
): [number, number, number, number] {
  const [x, y, width, height] = bounds;
  const stretch = Math.min(0.42, 0.10 * faceHeight / Math.max(sourceHeight, 1));
  const speech = Math.max(0, Math.min(1, amplitude));
  const nextHeight = height * (1 + stretch * speech);
  return [x, y - (nextHeight - height) / 2, width, nextHeight];
}
