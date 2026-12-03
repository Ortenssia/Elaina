import type { MouthVowel } from "../../Service/mouthSignal";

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
}

function clamp01(value: number): number {
  return Math.max(0, Math.min(1, value));
}

function clampRange(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = clamp01((x - edge0) / Math.max(edge1 - edge0, 0.0001));
  return t * t * (3 - 2 * t);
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
 * Render a delicate cel-shaded anime mouth anchored to the authored PSD mouth bounds.
 * Designed to blend seamlessly with soft pastel anime illustrations at any DPI.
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
  const faceUnit = Math.max(params.faceHeightScaled, params.w * 5.2, 24);

  const cx = params.x + params.w * 0.5;
  const anchorY = params.y + params.h * 0.52;

  // Width narrows for rounded vowels (u/o) and widens for spread vowels (i/e)
  const formWidthScale = form < 0
    ? 1 + form * 0.42 // -1 -> 0.58x
    : 1 + form * 0.24; // +1 -> 1.24x
  const baseWidth = Math.max(params.w * 1.18, faceUnit * 0.116);
  const openWidthScale = 0.80 + 0.24 * Math.sqrt(open);
  const rx = clampRange(
    baseWidth * formWidthScale * openWidthScale * 0.5,
    Math.max(2.0, params.w * 0.28),
    faceUnit * 0.095,
  );

  // Height opens gently downward while upper lip stays anchored near the philtrum
  const formHeightScale = form < 0
    ? 1 + Math.abs(form) * 0.18
    : 1 - form * 0.22;
  const ry = Math.max(
    1.1,
    faceUnit * (0.008 + 0.045 * Math.pow(open, 0.88)) * formHeightScale,
  );
  const cy = anchorY + ry * 0.44;

  // Mood-aware corner curve: lifted on happy/smug, gently downturned on sad/angry
  const cornerLift = clampRange(
    -smile * ry * 0.40 - Math.max(0, form) * ry * 0.12,
    -ry * 0.55,
    ry * 0.55,
  );
  const leftX = cx - rx;
  const rightX = cx + rx;
  const cornerY = cy - ry * 0.16 + cornerLift;

  // Upper lip stays flatter on a happy D-smile and arches higher on rounded o/u
  const upperApexY = cy - ry * (0.78 - smile * 0.18 + Math.max(0, -form) * 0.14);
  const lowerApexY = cy + ry * (1.06 + Math.max(0, -form) * 0.12 - Math.max(0, smile) * 0.06);

  const buildMouthPath = () => {
    ctx.beginPath();
    ctx.moveTo(leftX, cornerY);
    ctx.bezierCurveTo(
      cx - rx * 0.52,
      upperApexY,
      cx + rx * 0.52,
      upperApexY,
      rightX,
      cornerY,
    );
    ctx.bezierCurveTo(
      cx + rx * 0.62,
      lowerApexY,
      cx - rx * 0.62,
      lowerApexY,
      leftX,
      cornerY,
    );
    ctx.closePath();
  };

  ctx.save();
  ctx.globalCompositeOperation = "source-over";
  ctx.globalAlpha = alpha;

  // 1. Clipped oral cavity: muted plum-rose depth gradient + subtle teeth + soft tongue
  ctx.save();
  buildMouthPath();
  ctx.clip();

  const cavityGrad = ctx.createLinearGradient(cx, upperApexY, cx, lowerApexY);
  cavityGrad.addColorStop(0, "#753c49");
  cavityGrad.addColorStop(0.55, "#ae5e6c");
  cavityGrad.addColorStop(1, "#cf808a");
  ctx.fillStyle = cavityGrad;
  ctx.fillRect(leftX - 2, upperApexY - 2, rx * 2 + 4, (lowerApexY - upperApexY) + 4);

  // Subtle pearlescent upper tooth rim on open / wide vowels (suppressed on pursed u/o)
  const teethAlpha = smoothstep(0.20, 0.48, open) * smoothstep(-0.48, -0.05, form) * 0.88;
  if (teethAlpha > 0.02) {
    ctx.save();
    ctx.globalAlpha = alpha * teethAlpha;
    ctx.fillStyle = "#fff9f7";
    ctx.beginPath();
    const teethBottomY = upperApexY + (lowerApexY - upperApexY) * 0.30;
    ctx.moveTo(leftX - rx * 0.05, upperApexY - ry * 0.25);
    ctx.lineTo(rightX + rx * 0.05, upperApexY - ry * 0.25);
    ctx.lineTo(rightX + rx * 0.05, teethBottomY);
    ctx.quadraticCurveTo(cx, teethBottomY + ry * 0.14, leftX - rx * 0.05, teethBottomY);
    ctx.closePath();
    ctx.fill();
    ctx.restore();
  }

  // Soft pastel tongue dome inside lower cavity when opening further
  const tongueAlpha = smoothstep(0.26, 0.56, open) * 0.82;
  if (tongueAlpha > 0.02) {
    ctx.save();
    ctx.globalAlpha = alpha * tongueAlpha;
    const tongueY = lowerApexY + ry * 0.12;
    const tongueGrad = ctx.createRadialGradient(
      cx,
      tongueY - ry * 0.38,
      ry * 0.08,
      cx,
      tongueY,
      Math.max(rx * 0.9, ry * 0.9),
    );
    tongueGrad.addColorStop(0, "#f2b5ba");
    tongueGrad.addColorStop(1, "#dc8b93");
    ctx.fillStyle = tongueGrad;
    ctx.beginPath();
    ctx.ellipse(cx, tongueY, rx * 0.72, ry * 0.62, 0, Math.PI, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  ctx.restore();

  // 2. Crisp anime upper lip line (warm muted dark mauve-brown matching pastel lineart)
  const upperLineWidth = Math.max(1.0, faceUnit * 0.0108);
  ctx.strokeStyle = "#5b3b44";
  ctx.lineWidth = upperLineWidth;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.beginPath();
  ctx.moveTo(leftX, cornerY);
  ctx.bezierCurveTo(
    cx - rx * 0.52,
    upperApexY,
    cx + rx * 0.52,
    upperApexY,
    rightX,
    cornerY,
  );
  ctx.stroke();

  // 3. Lighter, slightly inset lower lip contour (delicate anime line break at corners)
  ctx.strokeStyle = "rgba(116, 73, 84, 0.62)";
  ctx.lineWidth = Math.max(0.7, faceUnit * 0.0072);
  ctx.beginPath();
  ctx.moveTo(cx - rx * 0.80, cornerY + ry * 0.32);
  ctx.bezierCurveTo(
    cx - rx * 0.42,
    lowerApexY,
    cx + rx * 0.42,
    lowerApexY,
    cx + rx * 0.80,
    cornerY + ry * 0.32,
  );
  ctx.stroke();

  // 4. Whisper-light lower lip shadow underneath when mouth is noticeably open
  const shadowAlpha = smoothstep(0.20, 0.55, open) * 0.24;
  if (shadowAlpha > 0.01) {
    ctx.strokeStyle = `rgba(170, 114, 122, ${shadowAlpha.toFixed(3)})`;
    ctx.lineWidth = Math.max(0.8, faceUnit * 0.008);
    ctx.beginPath();
    const shadowY = lowerApexY + Math.max(1.0, faceUnit * 0.011);
    ctx.moveTo(cx - rx * 0.34, shadowY);
    ctx.quadraticCurveTo(cx, shadowY + ry * 0.14, cx + rx * 0.34, shadowY);
    ctx.stroke();
  }

  ctx.restore();
}
