// Progressive 2x halving mipmap cache for Canvas 2D layer rendering.
// Keeping each drawImage downscale strictly within [1.0x, 2.0x) prevents
// Chromium/Skia Canvas 2D from dropping fine anime lineart when 2560px
// outfits are drawn at desktop sizes (~500px CSS height).

export const MAX_MIP_LEVEL = 3;
const MIN_MIP_DIMENSION = 4;

export type MipSource = HTMLImageElement | HTMLCanvasElement;

export function selectMipLevel(
  sourceWidth: number,
  sourceHeight: number,
  drawWidth: number,
  drawHeight: number,
  maxLevel = MAX_MIP_LEVEL,
): number {
  if (
    !Number.isFinite(sourceWidth) ||
    !Number.isFinite(sourceHeight) ||
    !Number.isFinite(drawWidth) ||
    !Number.isFinite(drawHeight) ||
    sourceWidth <= 0 ||
    sourceHeight <= 0 ||
    drawWidth <= 0 ||
    drawHeight <= 0
  ) {
    return 0;
  }
  const downscale = Math.max(sourceWidth / drawWidth, sourceHeight / drawHeight);
  if (downscale < 2) return 0;
  const desired = Math.floor(Math.log2(downscale));
  return Math.max(0, Math.min(maxLevel, desired));
}

function sourceSize(source: MipSource): { width: number; height: number } {
  if (source instanceof HTMLImageElement) {
    return {
      width: source.naturalWidth || source.width,
      height: source.naturalHeight || source.height,
    };
  }
  return { width: source.width, height: source.height };
}

function halveSource(source: MipSource): HTMLCanvasElement | null {
  const { width, height } = sourceSize(source);
  if (width < MIN_MIP_DIMENSION || height < MIN_MIP_DIMENSION) {
    return null;
  }
  const nextWidth = Math.max(1, Math.round(width / 2));
  const nextHeight = Math.max(1, Math.round(height / 2));
  const canvas = document.createElement("canvas");
  canvas.width = nextWidth;
  canvas.height = nextHeight;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(source, 0, 0, nextWidth, nextHeight);
  return canvas;
}

export class MipmapCache {
  private readonly chains = new Map<HTMLImageElement, MipSource[]>();

  get(image: HTMLImageElement, drawWidth: number, drawHeight: number): MipSource {
    const srcW = image.naturalWidth || image.width;
    const srcH = image.naturalHeight || image.height;
    const targetLevel = selectMipLevel(srcW, srcH, drawWidth, drawHeight);
    if (targetLevel === 0) return image;

    let chain = this.chains.get(image);
    if (!chain) {
      chain = [image];
      this.chains.set(image, chain);
    }

    while (chain.length <= targetLevel) {
      const prev = chain[chain.length - 1];
      const next = halveSource(prev);
      if (!next) break;
      chain.push(next);
    }

    return chain[Math.min(targetLevel, chain.length - 1)];
  }

  dispose(): void {
    for (const chain of this.chains.values()) {
      for (let i = 1; i < chain.length; i++) {
        const entry = chain[i];
        if (entry instanceof HTMLCanvasElement) {
          entry.width = 1;
          entry.height = 1;
        }
      }
    }
    this.chains.clear();
  }
}
