import type { MouthVowel } from "../../Service/mouthSignal";

export type RigBoneKind =
  | "root"
  | "torso"
  | "waist"
  | "neck"
  | "head"
  | "arm_left"
  | "arm_right"
  | "forearm_left"
  | "forearm_right"
  | "prop"
  | "accessory"
  | "custom";

export interface RigBone {
  id: string;
  parent: string | null;
  pivot: [number, number];
  kind: RigBoneKind;
}

export type LayerRole =
  | "face"
  | "eyebrow"
  | "eyelash"
  | "eyewhite"
  | "iris"
  | "iris_highlight"
  | "nose"
  | "mouth"
  | "blush"
  | "ear"
  | "front_hair"
  | "back_hair"
  | "headwear"
  | "neck"
  | "torso"
  | "topwear"
  | "cloak"
  | "sleeve"
  | "arm"
  | "skirt"
  | "leg"
  | "footwear"
  | "prop"
  | "accessory";

export type LayerDeformer =
  | { type: "none" }
  | {
      type: "soft_strip";
      channel: "hair_front" | "hair_back" | "skirt" | "cloak" | "sleeve" | "ribbon" | "headwear";
      pin_top_v: number;
      sway_gain: number;
      flutter_gain: number;
    }
  | {
      type: "cage_mesh";
      grid_cols: number;
      grid_rows: number;
      control_weights: number[];
    };

export interface Layer {
  id?: string;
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
  role: LayerRole;
  side: "left" | "right" | "center";
  bone: string;
  hit_zone: string;
  deformer?: LayerDeformer;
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

export type EyeVariantKey = "normal" | "jitome" | "starry" | "avert" | "closed_smug";

export type EyeVariantMap = Partial<Record<EyeVariantKey, { left: string; right: string }>>;

export type ManpuKind = "none" | "sparkle" | "sweat_drop" | "dark_lines" | "anger_vein";

export type StageCameraCue = "center" | "focus_speaker" | "close_up" | "wide" | "shake";

export interface BlushLayerConfig {
  layer_id: string;
  max_opacity?: number;
}

export interface MascotLayout {
  avatar_id?: string;
  model_name: string;
  canvas_width: number;
  canvas_height: number;
  preview?: string;
  bones?: RigBone[];
  layers: Layer[];
  cache_dir: string;
  effects?: MascotEffects | null;
  mouth_variants?: MouthVariantMap | null;
  eye_variant_mode?: "composite" | "iris_only";
  eye_variants?: EyeVariantMap | null;
  blush_layer?: BlushLayerConfig | null;
  pose_groups?: Record<string, string[]> | null;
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

export function drawCheekBlush(
  ctx: CanvasRenderingContext2D,
  faceX: number,
  faceY: number,
  faceW: number,
  faceH: number,
  intensity: number,
  roll: number,
  effects?: MascotEffects | null,
): void {
  const alpha = clamp01(intensity);
  if (alpha <= 0.01 || faceW <= 1 || faceH <= 1) return;

  const blushCfg = effects?.mood_overlays?.Embarrassed?.blush ?? effects?.mood_overlays?.Happy?.blush;
  if (blushCfg?.enabled === false) return;

  const centers = blushCfg?.centers && blushCfg.centers.length >= 2
    ? blushCfg.centers
    : [
        [faceX + faceW * 0.28, faceY + faceH * 0.62],
        [faceX + faceW * 0.72, faceY + faceH * 0.62],
      ];
  const rx = blushCfg?.radius?.[0] ?? Math.max(4, faceW * 0.11);
  const ry = blushCfg?.radius?.[1] ?? Math.max(2.5, faceH * 0.048);

  ctx.save();
  ctx.globalCompositeOperation = "source-over";
  const faceCx = faceX + faceW * 0.5;
  const faceCy = faceY + faceH * 0.5;
  if (Math.abs(roll) > 0.002) {
    ctx.translate(faceCx, faceCy);
    ctx.rotate(roll);
    ctx.translate(-faceCx, -faceCy);
  }
  for (const [cx, cy] of centers) {
    const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, Math.max(rx, ry));
    grad.addColorStop(0, `rgba(244, 134, 152, ${(0.42 * alpha).toFixed(3)})`);
    grad.addColorStop(0.65, `rgba(244, 146, 162, ${(0.18 * alpha).toFixed(3)})`);
    grad.addColorStop(1, "rgba(244, 146, 162, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
}

export function drawProceduralEyeAccent(
  ctx: CanvasRenderingContext2D,
  variant: EyeVariantKey,
  x: number,
  y: number,
  w: number,
  h: number,
  alpha: number,
  timeSec: number,
): void {
  const a = clamp01(alpha);
  if (a <= 0.01 || variant === "normal" || variant === "avert" || variant === "closed_smug") return;
  ctx.save();
  ctx.globalCompositeOperation = "source-over";
  if (variant === "starry") {
    const pulse = 0.85 + 0.15 * Math.sin(timeSec * 5.2);
    const sx = x + w * 0.52;
    const sy = y + h * 0.54;
    const r = Math.max(1.8, Math.min(w, h) * 0.19) * pulse;
    ctx.fillStyle = `rgba(255, 250, 210, ${(0.88 * a).toFixed(3)})`;
    ctx.beginPath();
    for (let i = 0; i < 8; i++) {
      const ang = (i * Math.PI) / 4;
      const rad = i % 2 === 0 ? r : r * 0.34;
      const px = sx + Math.cos(ang) * rad;
      const py = sy + Math.sin(ang) * rad;
      if (i === 0) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    }
    ctx.closePath();
    ctx.fill();
  } else if (variant === "jitome") {
    // Cool half-lid shadow band across upper eye
    ctx.fillStyle = `rgba(74, 62, 92, ${(0.24 * a).toFixed(3)})`;
    ctx.beginPath();
    ctx.roundRect(x + w * 0.06, y + h * 0.04, w * 0.88, h * 0.34, Math.max(2, h * 0.08));
    ctx.fill();
    ctx.strokeStyle = `rgba(58, 46, 56, ${(0.72 * a).toFixed(3)})`;
    ctx.lineWidth = Math.max(1.2, h * 0.045);
    ctx.lineCap = "round";
    ctx.beginPath();
    ctx.moveTo(x + w * 0.08, y + h * 0.36);
    ctx.lineTo(x + w * 0.92, y + h * 0.38);
    ctx.stroke();
  }
  ctx.restore();
}

export function drawManpuEffect(
  ctx: CanvasRenderingContext2D,
  kind: ManpuKind,
  anchorX: number,
  anchorY: number,
  faceUnit: number,
  progress: number,
  timeSec: number,
  alpha: number,
): void {
  const a = clamp01(alpha);
  if (kind === "none" || a <= 0.01) return;

  ctx.save();
  ctx.globalCompositeOperation = "source-over";
  ctx.globalAlpha = a;

  if (kind === "sparkle") {
    const spots = [
      { dx: -faceUnit * 0.54, dy: -faceUnit * 0.42, r: faceUnit * 0.09, phase: 0 },
      { dx: faceUnit * 0.56, dy: -faceUnit * 0.34, r: faceUnit * 0.075, phase: 1.4 },
      { dx: faceUnit * 0.44, dy: -faceUnit * 0.56, r: faceUnit * 0.055, phase: 2.6 },
    ];
    for (const spot of spots) {
      const tw = 0.68 + 0.32 * Math.sin(timeSec * 5.0 + spot.phase);
      const r = spot.r * tw;
      const cx = anchorX + spot.dx;
      const cy = anchorY + spot.dy - progress * faceUnit * 0.06;
      ctx.fillStyle = "rgba(255, 224, 130, 0.95)";
      ctx.beginPath();
      for (let i = 0; i < 8; i++) {
        const ang = (i * Math.PI) / 4;
        const rad = i % 2 === 0 ? r : r * 0.24;
        const px = cx + Math.cos(ang) * rad;
        const py = cy + Math.sin(ang) * rad;
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      }
      ctx.closePath();
      ctx.fill();
    }
  } else if (kind === "sweat_drop") {
    const cx = anchorX + faceUnit * 0.44;
    const cy = anchorY - faceUnit * 0.28 + Math.min(1, progress) * faceUnit * 0.16;
    const w = faceUnit * 0.075;
    const h = faceUnit * 0.14;
    ctx.fillStyle = "rgba(147, 197, 253, 0.88)";
    ctx.strokeStyle = "rgba(59, 130, 246, 0.82)";
    ctx.lineWidth = Math.max(1.2, faceUnit * 0.012);
    ctx.beginPath();
    ctx.moveTo(cx, cy - h * 0.55);
    ctx.quadraticCurveTo(cx + w * 0.85, cy + h * 0.1, cx, cy + h * 0.48);
    ctx.quadraticCurveTo(cx - w * 0.85, cy + h * 0.1, cx, cy - h * 0.55);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  } else if (kind === "dark_lines") {
    const startX = anchorX - faceUnit * 0.38;
    const topY = anchorY - faceUnit * 0.44;
    ctx.strokeStyle = "rgba(51, 65, 85, 0.72)";
    ctx.lineWidth = Math.max(1.2, faceUnit * 0.014);
    ctx.lineCap = "round";
    for (let i = 0; i < 4; i++) {
      const lx = startX + i * faceUnit * 0.075;
      const len = faceUnit * (0.18 + (i % 2) * 0.05);
      ctx.beginPath();
      ctx.moveTo(lx, topY);
      ctx.lineTo(lx, topY + len);
      ctx.stroke();
    }
  } else if (kind === "anger_vein") {
    const cx = anchorX + faceUnit * 0.38;
    const cy = anchorY - faceUnit * 0.42;
    const r = faceUnit * 0.075 * (0.94 + 0.08 * Math.sin(timeSec * 8.0));
    ctx.strokeStyle = "rgba(239, 68, 68, 0.90)";
    ctx.lineWidth = Math.max(1.6, faceUnit * 0.016);
    ctx.lineCap = "round";
    for (let q = 0; q < 4; q++) {
      const ang = (q * Math.PI) / 2 + Math.PI / 4;
      const bx = cx + Math.cos(ang) * r * 0.45;
      const by = cy + Math.sin(ang) * r * 0.45;
      const p1x = bx + Math.cos(ang - 0.5) * r * 0.55;
      const p1y = by + Math.sin(ang - 0.5) * r * 0.55;
      const p2x = bx + Math.cos(ang + 0.5) * r * 0.55;
      const p2y = by + Math.sin(ang + 0.5) * r * 0.55;
      ctx.beginPath();
      ctx.moveTo(p1x, p1y);
      ctx.quadraticCurveTo(bx, by, p2x, p2y);
      ctx.stroke();
    }
  }

  ctx.restore();
}
