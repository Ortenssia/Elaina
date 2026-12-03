import type { MouthVowel } from "../../Service/mouthSignal";

interface Layer {
  name: string;
  filename: string;
  width: number;
  height: number;
  x: number;
  y: number;
  z_index: number;
  depth?: number;
  shift_depth?: number;
  visible?: boolean;
  opacity?: number;
  blend_mode?: string;
}

export interface MouthVariantMap {
  closed?: string;
  a?: string;
  i?: string;
  u?: string;
  e?: string;
  o?: string;
  smile?: string;
  pout?: string;
}

export interface MascotLayout {
  model_name: string;
  canvas_width: number;
  canvas_height: number;
  layers: Layer[];
  cache_dir: string;
  effects?: MascotEffects | null;
  mouth_variants?: MouthVariantMap | null;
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

export interface AnimeMouthParams {
  x: number;
  y: number;
  w: number;
  h: number;
  faceHeightScaled: number;
  open: number;
  form: number;
  smile: number;
  alpha: number;
  roll?: number;
}

function clamp01(value: number): number {
  return Math.max(0, Math.min(1, value));
}

function clampRange(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

export function resolveMouthVariantKey(
  vowel: MouthVowel,
  open: number,
  smile: number,
): keyof MouthVariantMap {
  if (open < 0.05) {
    if (smile >= 0.55) return "smile";
    if (smile <= -0.45) return "pout";
    return "closed";
  }
  return vowel;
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

/**
 * Render a delicate pastel-anime kuchi-paku mouth calibrated to Elaina's
 * soft porcelain skin (#FDECE6) and warm taupe-rose lineart (#B7A39E).
 * No stark white teeth bars or heavy dark borders.
 */
export function drawAnimeMouth(
  ctx: CanvasRenderingContext2D,
  params: AnimeMouthParams,
): void {
  const open = clamp01(params.open);
  const alpha = clamp01(params.alpha);
  if (open <= 0.02 || alpha <= 0.005) return;

  const form = clampRange(params.form, -1, 1);
  const smile = clampRange(params.smile, -1, 1);
  const roll = clampRange(params.roll ?? 0, -0.26, 0.26);
  const faceUnit = Math.max(params.faceHeightScaled, params.w * 5.2, 24);

  const cx = params.x + params.w * 0.5;
  const anchorY = params.y + params.h * 0.48;

  // Dainty anime proportions: slightly narrower than the closed mouth on open a/o,
  // gently wider on spread i/e, never oversized or grinning.
  const formWidthScale = form < 0
    ? 1 + form * 0.34 // -1 -> 0.66x (cute tiny o/u bud)
    : 1 + form * 0.22; // +1 -> 1.22x (delicate e/i)
  const baseWidth = faceUnit * 0.072;
  const openWidthScale = 0.86 + 0.14 * Math.sqrt(open);
  const rx = clampRange(
    baseWidth * formWidthScale * openWidthScale * 0.5,
    Math.max(1.8, faceUnit * 0.016),
    faceUnit * 0.052,
  );

  // Subtle downward jaw drop while upper lip stays anchored cleanly near philtrum
  const formHeightScale = form < 0
    ? 1 + Math.abs(form) * 0.15
    : 1 - form * 0.22;
  const ry = Math.max(
    0.85,
    faceUnit * (0.006 + 0.025 * Math.pow(open, 0.90)) * formHeightScale,
  );
  const localCy = ry * 0.54;

  // Gentle mood corner inflection (subtle, never exaggerated)
  const cornerLift = clampRange(-smile * ry * 0.18, -ry * 0.26, ry * 0.26);
  const cornerY = localCy - ry * 0.12 + cornerLift;
  const upperApexY = localCy - ry * (0.86 - smile * 0.10 + Math.max(0, -form) * 0.08);
  const lowerApexY = localCy + ry * (1.05 + Math.max(0, -form) * 0.08);

  const buildLocalMouthPath = () => {
    ctx.beginPath();
    ctx.moveTo(-rx, cornerY);
    ctx.bezierCurveTo(
      -rx * 0.48,
      upperApexY,
      rx * 0.48,
      upperApexY,
      rx,
      cornerY,
    );
    ctx.bezierCurveTo(
      rx * 0.56,
      lowerApexY,
      -rx * 0.56,
      lowerApexY,
      -rx,
      cornerY,
    );
    ctx.closePath();
  };

  ctx.save();
  ctx.translate(cx, anchorY);
  if (Math.abs(roll) > 0.002) {
    ctx.rotate(roll);
  }
  ctx.globalCompositeOperation = "source-over";
  ctx.globalAlpha = alpha;

  // 1. Soft pastel coral-rose cavity fill (matches warm watercolor face palette)
  ctx.save();
  buildLocalMouthPath();
  ctx.clip();

  const cavityGrad = ctx.createLinearGradient(0, upperApexY, 0, lowerApexY);
  cavityGrad.addColorStop(0, "rgba(198, 126, 130, 0.92)");
  cavityGrad.addColorStop(0.58, "rgba(229, 162, 165, 0.93)");
  cavityGrad.addColorStop(1, "rgba(241, 184, 186, 0.94)");
  ctx.fillStyle = cavityGrad;
  ctx.fillRect(-rx - 2, upperApexY - 2, rx * 2 + 4, (lowerApexY - upperApexY) + 4);

  // Luminous soft-pink tongue glow near bottom of cavity
  if (open > 0.18) {
    ctx.fillStyle = "rgba(249, 206, 206, 0.58)";
    ctx.beginPath();
    ctx.ellipse(0, localCy + ry * 0.68, rx * 0.64, ry * 0.52, 0, 0, Math.PI * 2);
    ctx.fill();
  }

  ctx.restore();

  // 2. Ultra-delicate warm taupe-rose upper lip line (matching #B7A39E lineart)
  ctx.strokeStyle = "rgba(162, 118, 118, 0.82)";
  ctx.lineWidth = Math.max(0.75, faceUnit * 0.0068);
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.beginPath();
  ctx.moveTo(-rx * 0.92, cornerY + ry * 0.04);
  ctx.bezierCurveTo(
    -rx * 0.45,
    upperApexY,
    rx * 0.45,
    upperApexY,
    rx * 0.92,
    cornerY + ry * 0.04,
  );
  ctx.stroke();

  // 3. Whisper-soft lower lip edge tint (NO dark lower outline)
  ctx.strokeStyle = "rgba(196, 138, 140, 0.36)";
  ctx.lineWidth = Math.max(0.55, faceUnit * 0.0052);
  ctx.beginPath();
  ctx.moveTo(-rx * 0.65, localCy + ry * 0.46);
  ctx.bezierCurveTo(
    -rx * 0.32,
    lowerApexY,
    rx * 0.32,
    lowerApexY,
    rx * 0.65,
    localCy + ry * 0.46,
  );
  ctx.stroke();

  ctx.restore();
}
