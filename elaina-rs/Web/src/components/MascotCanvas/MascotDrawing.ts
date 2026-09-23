import type { ExpressionPose } from "./MotionController";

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

// Draw procedural vector mood overlays
export function drawMoodOverlays(
  ctx: CanvasRenderingContext2D,
  fx: number,
  fy: number,
  fw: number,
  fh: number,
  mouth: [number, number, number, number] | null,
  activeMood: string,
  effects: MascotEffects | null
) {
  if (["Happy", "Teasing", "Proud"].includes(activeMood)) {
    const config = effects?.mood_overlays?.[activeMood]?.blush ?? effects?.mood_overlays?.default?.blush;
    if (config?.enabled === false) return;

    const centers = config?.centers ?? [[0.30, 0.60], [0.70, 0.60]];
    const radius = config?.radius ?? [0.12, 0.05];
    const alpha = config?.alpha ?? 0.42;
    const color = config?.color ?? "255, 125, 145";
    const anchor = config?.anchor ?? "face";
    const anchorBounds = anchor === "mouth" && mouth ? mouth : [fx, fy, fw, fh] as [number, number, number, number];
    const [ax, ay, aw, ah] = anchorBounds;
    const rx = fw * radius[0];
    const ry = fh * radius[1];

    ctx.save();
    for (const [nx, ny] of centers) {
      const cx = ax + aw * nx;
      const cy = ay + ah * ny;
      const grad = ctx.createRadialGradient(cx, cy, 0, cx, cy, rx);
      grad.addColorStop(0.0, `rgba(${color}, ${alpha})`);
      grad.addColorStop(1.0, `rgba(${color}, 0.0)`);
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();
  } else if (activeMood === "Angry") {
    const ax = fx + fw * 0.8;
    const ay = fy + fh * 0.35;
    const r = fw * 0.07;

    ctx.save();
    ctx.strokeStyle = "rgba(230, 40, 70, 0.86)";
    ctx.lineWidth = 2.5;
    ctx.lineCap = "round";

    ctx.beginPath();
    ctx.arc(ax - r / 2, ay - r / 2, r / 2, 0, Math.PI / 2);
    ctx.stroke();

    ctx.beginPath();
    ctx.arc(ax + r / 2, ay - r / 2, r / 2, Math.PI / 2, Math.PI);
    ctx.stroke();

    ctx.beginPath();
    ctx.arc(ax - r / 2, ay + r / 2, r / 2, Math.PI * 1.5, Math.PI * 2);
    ctx.stroke();

    ctx.beginPath();
    ctx.arc(ax + r / 2, ay + r / 2, r / 2, Math.PI, Math.PI * 1.5);
    ctx.stroke();

    ctx.beginPath();
    ctx.moveTo(ax - r, ay - r / 4);
    ctx.lineTo(ax - r / 2, ay - r / 4);
    ctx.moveTo(ax - r / 4, ay - r);
    ctx.lineTo(ax - r / 4, ay - r / 2);

    ctx.moveTo(ax + r, ay - r / 4);
    ctx.lineTo(ax + r / 2, ay - r / 4);
    ctx.moveTo(ax + r / 4, ay - r);
    ctx.lineTo(ax + r / 4, ay - r / 2);

    ctx.moveTo(ax - r, ay + r / 4);
    ctx.lineTo(ax - r / 2, ay + r / 4);
    ctx.moveTo(ax - r / 4, ay + r);
    ctx.lineTo(ax - r / 4, ay + r / 2);

    ctx.moveTo(ax + r, ay + r / 4);
    ctx.lineTo(ax + r / 2, ay + r / 4);
    ctx.moveTo(ax + r / 4, ay + r);
    ctx.lineTo(ax + r / 4, ay + r / 2);
    ctx.stroke();

    ctx.restore();
  } else if (["Sulking", "Sad", "Depressed"].includes(activeMood)) {
    const sx = fx + fw * 0.2;
    const sy = fy + fh * 0.35;
    const sw = fw * 0.08;
    const sh = fh * 0.15;

    ctx.save();
    ctx.beginPath();
    ctx.moveTo(sx, sy - sh / 2);
    ctx.bezierCurveTo(sx - sw / 2, sy + sh / 4, sx - sw / 2, sy + sh / 2, sx, sy + sh / 2);
    ctx.bezierCurveTo(sx + sw / 2, sy + sh / 2, sx + sw / 2, sy + sh / 4, sx, sy - sh / 2);
    ctx.closePath();

    ctx.strokeStyle = "rgba(100, 180, 255, 0.86)";
    ctx.lineWidth = 1.5;
    ctx.fillStyle = "rgba(150, 220, 255, 0.6)";
    ctx.fill();
    ctx.stroke();

    ctx.strokeStyle = "rgba(30, 50, 100, 0.55)";
    ctx.lineWidth = 1.5;
    const lineSpacing = fw * 0.04;
    ctx.beginPath();
    ctx.moveTo(sx - lineSpacing, sy - sh / 2);
    ctx.lineTo(sx - lineSpacing, sy + sh);
    ctx.moveTo(sx, sy - sh / 2);
    ctx.lineTo(sx, sy + sh * 1.2);
    ctx.moveTo(sx + lineSpacing, sy - sh / 2);
    ctx.lineTo(sx + lineSpacing, sy + sh);
    ctx.stroke();

    ctx.restore();
  }
}

export function drawRestingMouth(
  ctx: CanvasRenderingContext2D,
  mouthBounds: [number, number, number, number],
  faceBounds: [number, number, number, number] | null,
  pose: ExpressionPose,
) {
  const [mx, my, mw, mh] = mouthBounds;
  const faceWidth = faceBounds?.[2] ?? mw * 5;
  const faceHeight = faceBounds?.[3] ?? mh * 11;
  const cx = mx + mw / 2;
  const cy = my + mh / 2;
  const width = Math.min(Math.max(faceWidth * 0.17, mw * 0.65), faceWidth * 0.23) * pose.mouthWidth;
  const curve = pose.mouthCurve * faceHeight * 0.035;
  const round = Math.max(0, Math.min(1, pose.mouthRound));

  ctx.save();
  ctx.strokeStyle = "rgba(104, 54, 73, 0.95)";
  ctx.lineWidth = Math.max(1, faceWidth * 0.012);
  ctx.lineCap = "round";
  ctx.globalAlpha *= 1 - round;
  ctx.beginPath();
  ctx.moveTo(cx - width / 2, cy);
  ctx.quadraticCurveTo(cx, cy + curve, cx + width / 2, cy);
  ctx.stroke();
  ctx.restore();

  if (round > 0.01) {
    ctx.save();
    ctx.globalAlpha *= round;
    ctx.fillStyle = "rgba(122, 58, 79, 0.92)";
    ctx.beginPath();
    ctx.ellipse(cx, cy, Math.max(1.2, width * 0.16), Math.max(1.6, faceHeight * 0.023), 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
}

// Draw procedural mouth cavity
export function drawProceduralMouth(
  ctx: CanvasRenderingContext2D,
  mouthBounds: [number, number, number, number],
  faceBounds: [number, number, number, number] | null,
  openAmount: number,
  mood: string
) {
  if (openAmount <= 0.05) return;

  const [mx, my, mw, mh] = mouthBounds;
  let min_w = mw;
  let min_h = mh;

  let isSmile = ["Happy", "Teasing", "Proud"].includes(mood);
  let width = 0;
  let height = 0;

  if (faceBounds) {
    const [_fx, _fy, fw, fh] = faceBounds;
    min_w = fw * 0.035;
    min_h = fh * 0.010;
    
    // Calculate mouth width stably based on face width (9%) rather than cropped layer bounds
    width = fw * 0.09 * (1.0 - openAmount * 0.08);
    if (openAmount <= 0.16) {
      width *= isSmile ? 0.82 : 0.70;
    }
    height = width * 0.55 * openAmount;
  } else {
    width = Math.max(mw * (1.0 - openAmount * 0.08), min_w);
    height = Math.max(width * 0.42 * openAmount, min_h);
  }

  const cx = mx + mw / 2.0;
  const cy = my + mh / 2.0;

  const isSad = ["Sad", "Depressed", "Sulking"].includes(mood);
  const isAngry = mood === "Angry";

  // Left and right corners of the mouth
  const leftX = cx - width * 0.5;
  const rightX = cx + width * 0.5;

  // Center y offsets based on expression
  let cornerY = cy;
  let upperControlY = cy;
  let lowerControlY = cy;

  if (isSmile) {
    cornerY = cy - height * 0.15;
    upperControlY = cy - height * 0.35; // Curves upwards (happy smile)
    lowerControlY = cy + height * 0.85; // Curves downwards (open mouth cavity)
  } else if (isSad) {
    cornerY = cy + height * 0.15;
    upperControlY = cy - height * 0.05;
    lowerControlY = cy + height * 0.75;
  } else if (isAngry) {
    cornerY = cy;
    upperControlY = cy - height * 0.15;
    lowerControlY = cy + height * 0.80;
  } else {
    cornerY = cy - height * 0.05;
    upperControlY = cy - height * 0.25;
    lowerControlY = cy + height * 0.80;
  }

  ctx.save();
  
  // Draw the mouth cavity shape
  ctx.beginPath();
  ctx.moveTo(leftX, cornerY);
  ctx.bezierCurveTo(cx - width * 0.25, upperControlY, cx + width * 0.25, upperControlY, rightX, cornerY);
  ctx.bezierCurveTo(cx + width * 0.25, lowerControlY, cx - width * 0.25, lowerControlY, leftX, cornerY);
  ctx.closePath();

  // Use a soft rose/coral red fill for cute anime mouth cavity
  ctx.fillStyle = `rgba(235, 108, 127, ${(180 + 75 * Math.min(1.0, openAmount)) / 255})`;
  ctx.fill();

  if (openAmount > 0.12) {
    ctx.save();
    ctx.clip();

    // Upper teeth following upper lip curve
    ctx.beginPath();
    ctx.moveTo(leftX + width * 0.08, cornerY);
    ctx.bezierCurveTo(
      cx - width * 0.2, upperControlY + height * 0.15, 
      cx + width * 0.2, upperControlY + height * 0.15, 
      rightX - width * 0.08, cornerY
    );
    ctx.lineTo(rightX - width * 0.08, upperControlY - height * 0.2);
    ctx.lineTo(leftX + width * 0.08, upperControlY - height * 0.2);
    ctx.closePath();
    ctx.fillStyle = "rgba(255, 255, 255, 0.98)";
    ctx.fill();

    // Soft pink tongue at bottom of cavity
    const tongueCx = cx;
    const tongueCy = lowerControlY - height * 0.08;
    const tongueRx = width * 0.26;
    const tongueRy = height * 0.24;
    ctx.beginPath();
    ctx.ellipse(tongueCx, tongueCy, tongueRx, tongueRy, 0, 0, Math.PI * 2);
    ctx.fillStyle = "rgba(255, 160, 178, 0.95)";
    ctx.fill();

    ctx.restore();
  }

  const penColor = `rgba(90, 48, 62, ${(190 + 65 * Math.min(1.0, openAmount)) / 255})`;
  const penWidth = Math.max(1.5, width * 0.038);
  ctx.strokeStyle = penColor;
  ctx.lineWidth = penWidth;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  // Draw upper lip line
  ctx.beginPath();
  ctx.moveTo(leftX, cornerY);
  ctx.bezierCurveTo(cx - width * 0.25, upperControlY, cx + width * 0.25, upperControlY, rightX, cornerY);
  ctx.stroke();

  // Draw lower lip line
  if (openAmount > 0.09) {
    ctx.lineWidth = penWidth * 0.85;
    ctx.beginPath();
    ctx.moveTo(rightX - width * 0.02, cornerY);
    ctx.bezierCurveTo(cx + width * 0.25, lowerControlY, cx - width * 0.25, lowerControlY, leftX + width * 0.02, cornerY);
    ctx.stroke();
  }

  ctx.restore();
}
