/**
 * Sandbox viewport-height CSS rewriter and fixed-overlay pinner.
 * Extracted from `Sandbox/host.ts` to keep viewport/modal clamping isolated from
 * sandbox boot and script execution orchestration.
 */

export const PINNED_OVERLAY_ATTR = "data-elaina-pinned-overlay";
const PINNED_OVERLAY_PROPS = ["top", "bottom", "height", "max-height", "--elaina-overlay-h"] as const;
export const OVERLAY_CANDIDATE_SELECTOR =
  "[style*='fixed'], [class*='modal'], [class*='overlay'], [class*='backdrop'], [class*='dialog'], [class*='lightbox'], [class*='popup'], [role='dialog'], dialog[open], [aria-modal='true']";
export const HYDRATE_STAGE_ATTR = "data-elaina-hydrate-stage";

export interface SandboxVisibleViewport {
  top: number;
  height: number;
}

export interface FixedOverlayPinnerOptions {
  isFixedViewportAppActive: () => boolean;
  isSessionScriptHostMode: () => boolean;
  onOverlayStateChange?: () => void;
  onPromoteImageLightbox?: (img: HTMLImageElement, overlayEl: HTMLElement) => void;
}

const IMAGE_LIGHTBOX_FORM_SELECTOR =
  "input, textarea, select, [contenteditable='true']";
const IMAGE_LIGHTBOX_CLOSE_SELECTOR =
  "[aria-label*='close' i], [aria-label*='关闭'], .close, [class*='close']";
const IMAGE_LIGHTBOX_CLOSE_TEXT_RE = /^(?:×|✕|✖|x|关闭|close)$/i;

export function isZoomableDisplayImage(img: HTMLImageElement): boolean {
  if (!img || !img.isConnected || isInsideHydrateStage(img)) return false;
  if (!img.complete || img.naturalWidth < 140 || img.naturalHeight < 100) return false;
  const cs = window.getComputedStyle(img);
  const opacity = Number.parseFloat(cs.opacity);
  if (
    cs.display === "none" ||
    cs.visibility === "hidden" ||
    (Number.isFinite(opacity) && opacity < 0.05)
  ) {
    return false;
  }
  const rect = img.getBoundingClientRect();
  return rect.width >= 64 && rect.height >= 64;
}

function isLikelyCloseButton(el: Element): boolean {
  if (el.matches(IMAGE_LIGHTBOX_CLOSE_SELECTOR)) return true;
  const text = (el.textContent || "").trim();
  return text.length > 0 && IMAGE_LIGHTBOX_CLOSE_TEXT_RE.test(text);
}

/**
 * Detects pure-image card-script `position: fixed` lightboxes (no form controls, exactly 1 large
 * visible `<img>`, minimal text, <= 2 non-close buttons) so the sandbox can promote the image to
 * Theater's top-level centered Lightbox and dismiss the cramped in-iframe overlay cleanly.
 */
export function detectPureImageLightbox(el: HTMLElement): HTMLImageElement | null {
  if (!el || !el.isConnected || isInsideHydrateStage(el)) return null;
  if (el.id === "elaina-sandbox-root") return null;
  const cs = window.getComputedStyle(el);
  if (cs.position !== "fixed") return null;
  const opacity = Number.parseFloat(cs.opacity);
  if (
    cs.display === "none" ||
    cs.visibility === "hidden" ||
    cs.pointerEvents === "none" ||
    (Number.isFinite(opacity) && opacity < 0.05)
  ) {
    return null;
  }
  if (el.querySelector(IMAGE_LIGHTBOX_FORM_SELECTOR)) return null;

  const trimmedText = (el.innerText || el.textContent || "").trim();
  if (trimmedText.length > 80) return null;

  const imgs = Array.from(el.querySelectorAll("img"));
  const largeVisibleImgs: HTMLImageElement[] = [];
  for (const img of imgs) {
    if (!img.complete || img.naturalWidth < 140 || img.naturalHeight < 100) continue;
    const ics = window.getComputedStyle(img);
    const iop = Number.parseFloat(ics.opacity);
    if (
      ics.display === "none" ||
      ics.visibility === "hidden" ||
      (Number.isFinite(iop) && iop < 0.05)
    ) {
      continue;
    }
    const r = img.getBoundingClientRect();
    if (r.width >= 120 && r.height >= 100) {
      largeVisibleImgs.push(img);
    }
  }
  if (largeVisibleImgs.length !== 1) return null;

  let nonCloseButtons = 0;
  for (const btn of Array.from(el.querySelectorAll("button, [role='button']"))) {
    const bcs = window.getComputedStyle(btn);
    if (bcs.display === "none" || bcs.visibility === "hidden") continue;
    if (!isLikelyCloseButton(btn)) {
      nonCloseButtons += 1;
      if (nonCloseButtons > 2) return null;
    }
  }

  return largeVisibleImgs[0];
}

/**
 * Cleanly dismisses an in-iframe image overlay by clicking its close button (or falling back to
 * clicking the overlay backdrop itself) so card JS/Vue preview state resets cleanly.
 */
export function dismissInIframeImageOverlay(el: HTMLElement): void {
  if (!el || !el.isConnected) return;
  const closeCandidates = Array.from(
    el.querySelectorAll<HTMLElement>(IMAGE_LIGHTBOX_CLOSE_SELECTOR),
  );
  for (const candidate of closeCandidates) {
    if (candidate === el) continue;
    const cs = window.getComputedStyle(candidate);
    if (cs.display === "none" || cs.visibility === "hidden") continue;
    try {
      candidate.click();
      return;
    } catch {
      // fall through
    }
  }
  for (const btn of Array.from(el.querySelectorAll<HTMLElement>("button, [role='button']"))) {
    const cs = window.getComputedStyle(btn);
    if (cs.display === "none" || cs.visibility === "hidden") continue;
    if (isLikelyCloseButton(btn)) {
      try {
        btn.click();
        return;
      } catch {
        // fall through
      }
    }
  }
  try {
    el.click();
  } catch {
    // ignore
  }
}

export function isInsideHydrateStage(node: Node | null): boolean {
  if (!node) return false;
  const el = node instanceof Element ? node : node.parentElement;
  return Boolean(el && el.closest(`[${HYDRATE_STAGE_ATTR}='1']`));
}

/**
 * Rewrites `<N>vh` / `<N>dvh` / `<N>svh` / `<N>lvh` values on `height` / `min-height` /
 * `max-height`, `flex-basis`, `grid-template-rows`, and CSS custom property (`--*`) declarations
 * outside `@keyframes` to `var(--elaina-stage-vh, 620px)` (for 100vh) or
 * `calc(var(--elaina-stage-vh, 620px) * <N/100>)` so viewport-sized card containers and inner
 * scroll panels resolve deterministically against the host stage height instead of the auto-sized
 * iframe height.
 */
export function rewriteViewportHeightUnitsInCss(css: string): string {
  if (!css || !/(?:d|s|l)?vh\b/i.test(css)) return css;
  // Split around `@keyframes` blocks so keyframe animations (e.g. `translateY(100vh)`) stay intact.
  const out: string[] = [];
  let i = 0;
  const rewriteHeightValue = (val: string) =>
    val.replace(
      /(?<![.\w/-])(\d+(?:\.\d+)?|\.\d+)(?:d|s|l)?vh\b/gi,
      (match, rawNum: string) => {
        const num = Number.parseFloat(rawNum);
        if (!Number.isFinite(num) || num <= 0) return match;
        if (Math.abs(num - 100) < 1e-6) {
          return "var(--elaina-stage-vh, 620px)";
        }
        const factor = Number((num / 100).toFixed(4));
        return `calc(var(--elaina-stage-vh, 620px) * ${factor})`;
      },
    );
  const rewriteChunk = (chunk: string) =>
    chunk.replace(
      /(?<![-\w])((?:(?:min-|max-)?height|flex-basis|grid-template-rows|--[A-Za-z0-9_-]+)\s*:\s*)([^;{}]+)(?=[;}]|$)/gi,
      (full, propPrefix: string, rawVal: string) => {
        if (!/(?:d|s|l)?vh\b/i.test(rawVal)) return full;
        const nextVal = rewriteHeightValue(rawVal);
        return nextVal === rawVal ? full : `${propPrefix}${nextVal}`;
      },
    );
  while (i < css.length) {
    const rest = css.slice(i);
    const kfMatch = rest.match(/@(?:-webkit-)?keyframes\b/i);
    if (!kfMatch || kfMatch.index === undefined) {
      out.push(rewriteChunk(rest));
      break;
    }
    const kfStart = i + kfMatch.index;
    if (kfStart > i) {
      out.push(rewriteChunk(css.slice(i, kfStart)));
    }
    const braceIdx = css.indexOf("{", kfStart + kfMatch[0].length);
    if (braceIdx === -1) {
      out.push(css.slice(kfStart));
      break;
    }
    let depth = 1;
    let j = braceIdx + 1;
    while (j < css.length && depth > 0) {
      if (css[j] === "{") depth += 1;
      else if (css[j] === "}") depth -= 1;
      j += 1;
    }
    out.push(css.slice(kfStart, j));
    i = j;
  }
  return out.join("");
}

function ensurePinnedOverlayStyle(): void {
  if (!document.head || document.getElementById("elaina-overlay-pin")) return;
  const style = document.createElement("style");
  style.id = "elaina-overlay-pin";
  style.textContent =
    `[${PINNED_OVERLAY_ATTR}] { box-sizing: border-box !important; overflow-y: auto !important; align-items: safe center !important; padding-top: 12px !important; padding-bottom: 12px !important; }` +
    `[${PINNED_OVERLAY_ATTR}] > * { max-height: calc(var(--elaina-overlay-h, 100%) - 24px) !important; box-sizing: border-box !important; }` +
    `[${PINNED_OVERLAY_ATTR}] img, [${PINNED_OVERLAY_ATTR}] video, [${PINNED_OVERLAY_ATTR}] canvas {` +
    ` max-height: calc(var(--elaina-overlay-h, 100vh) * 0.8) !important; }`;
  document.head.appendChild(style);
}

/**
 * Creates the pass that keeps full-screen `position: fixed` overlays safely clamped to the
 * visible bounds in ALL iframes, and additionally pins overlays to the scrolled visible slice
 * in tall iframes (`docH - vp.height > 48`) so modal content never centers off-screen or clips
 * its header/close button above `y = 0`.
 */
export function createFixedOverlayPinner(options: FixedOverlayPinnerOptions) {
  const {
    isFixedViewportAppActive,
    isSessionScriptHostMode,
    onOverlayStateChange,
    onPromoteImageLightbox,
  } = options;
  let viewport: SandboxVisibleViewport | null = null;
  let scheduled = false;
  let disposed = false;
  let scheduleDelayTimer = 0;
  let scheduleRafId = 0;
  let scheduleFallbackTimer = 0;
  let lastRunAt = 0;
  let lastPromotedAt = 0;
  let lastPromotedSrc = "";
  let fullScanNeeded = true;
  const saved = new WeakMap<HTMLElement, Map<string, [string, string]>>();
  const pinned = new Set<HTMLElement>();
  const centeredPopups = new Set<HTMLElement>();
  const dirtyCandidates = new Set<HTMLElement>();

  const saveOriginalStyles = (el: HTMLElement) => {
    if (saved.has(el)) return;
    const orig = new Map<string, [string, string]>();
    for (const prop of PINNED_OVERLAY_PROPS) {
      orig.set(prop, [el.style.getPropertyValue(prop), el.style.getPropertyPriority(prop)]);
    }
    saved.set(el, orig);
  };

  const restoreScrollPinProps = (el: HTMLElement) => {
    const orig = saved.get(el);
    if (!orig) return;
    for (const prop of ["top", "bottom", "height", "max-height"] as const) {
      const savedEntry = orig.get(prop);
      const targetVal = savedEntry ? savedEntry[0] : "";
      const targetPrio = savedEntry ? savedEntry[1] : "";
      if (
        el.style.getPropertyValue(prop) !== targetVal ||
        el.style.getPropertyPriority(prop) !== targetPrio
      ) {
        if (targetVal) el.style.setProperty(prop, targetVal, targetPrio);
        else el.style.removeProperty(prop);
      }
    }
  };

  const unpin = (el: HTMLElement): boolean => {
    const wasPinned = pinned.delete(el);
    const wasCentered = centeredPopups.delete(el);
    const orig = saved.get(el);
    if (orig) {
      for (const [prop, [value, priority]] of orig) {
        if (value) el.style.setProperty(prop, value, priority);
        else el.style.removeProperty(prop);
      }
    }
    saved.delete(el);
    el.removeAttribute(PINNED_OVERLAY_ATTR);
    return wasPinned || wasCentered;
  };

  const applyCenteredPopup = (
    el: HTMLElement,
    vp: SandboxVisibleViewport,
    cs: CSSStyleDeclaration,
  ): boolean => {
    const wasTracked = centeredPopups.has(el);
    pinned.delete(el);
    saveOriginalStyles(el);
    centeredPopups.add(el);

    const maxH = Math.max(120, Math.round(vp.height - 24));
    const maxHPx = `${maxH}px`;
    const rect = el.getBoundingClientRect();
    const usesCenterTransform =
      typeof cs.transform === "string" &&
      cs.transform !== "none" &&
      /matrix\([^,]+,\s*[^,]+,\s*[^,]+,\s*[^,]+,\s*[^,]+,\s*-/.test(cs.transform);
    const targetTop = usesCenterTransform
      ? Math.round(vp.top + vp.height / 2)
      : Math.max(
          Math.round(vp.top + 12),
          Math.round(vp.top + (vp.height - Math.min(rect.height || maxH, maxH)) / 2),
        );
    const topPx = `${targetTop}px`;

    if (
      el.style.getPropertyValue("top") !== topPx ||
      el.style.getPropertyPriority("top") !== "important"
    ) {
      el.style.setProperty("top", topPx, "important");
    }
    if (
      el.style.getPropertyValue("bottom") !== "auto" ||
      el.style.getPropertyPriority("bottom") !== "important"
    ) {
      el.style.setProperty("bottom", "auto", "important");
    }
    if (
      el.style.getPropertyValue("max-height") !== maxHPx ||
      el.style.getPropertyPriority("max-height") !== "important"
    ) {
      el.style.setProperty("max-height", maxHPx, "important");
    }
    return !wasTracked;
  };

  const apply = (
    el: HTMLElement,
    vp: SandboxVisibleViewport | null,
    docH: number,
    scrollPin: boolean,
  ): boolean => {
    const wasPinned = pinned.has(el);
    centeredPopups.delete(el);
    saveOriginalStyles(el);
    if (el.getAttribute(PINNED_OVERLAY_ATTR) !== "1") {
      el.setAttribute(PINNED_OVERLAY_ATTR, "1");
    }
    pinned.add(el);

    const effectiveOverlayH = Math.max(
      1,
      Math.round(vp && vp.height > 0 ? Math.min(docH, vp.height) : docH),
    );
    const overlayHPx = `${effectiveOverlayH}px`;

    if (scrollPin && vp) {
      const topPx = `${vp.top}px`;
      const heightPx = `${vp.height}px`;
      // Skip identical writes so our own style mutations never re-trigger the observer loop.
      if (
        el.style.getPropertyValue("top") !== topPx ||
        el.style.getPropertyPriority("top") !== "important"
      ) {
        el.style.setProperty("top", topPx, "important");
      }
      if (
        el.style.getPropertyValue("bottom") !== "auto" ||
        el.style.getPropertyPriority("bottom") !== "important"
      ) {
        el.style.setProperty("bottom", "auto", "important");
      }
      if (
        el.style.getPropertyValue("height") !== heightPx ||
        el.style.getPropertyPriority("height") !== "important"
      ) {
        el.style.setProperty("height", heightPx, "important");
      }
      if (
        el.style.getPropertyValue("max-height") !== heightPx ||
        el.style.getPropertyPriority("max-height") !== "important"
      ) {
        el.style.setProperty("max-height", heightPx, "important");
      }
      if (el.style.getPropertyValue("--elaina-overlay-h") !== heightPx) {
        el.style.setProperty("--elaina-overlay-h", heightPx);
      }
    } else {
      // Short iframe: keep safe-bounds clamping active without overriding top/bottom/height.
      restoreScrollPinProps(el);
      if (el.style.getPropertyValue("--elaina-overlay-h") !== overlayHPx) {
        el.style.setProperty("--elaina-overlay-h", overlayHPx);
      }
    }
    return !wasPinned;
  };

  const inspectElement = (
    el: HTMLElement,
    vp: SandboxVisibleViewport | null,
    docW: number,
    docH: number,
    scrollPin: boolean,
  ): boolean => {
    const isTracked = pinned.has(el) || centeredPopups.has(el);
    if (!el.isConnected || isInsideHydrateStage(el)) {
      return isTracked ? unpin(el) : false;
    }
    const isPinned = pinned.has(el);
    const cs = window.getComputedStyle(el);
    if (cs.position !== "fixed") {
      return isTracked ? unpin(el) : false;
    }
    const opacity = Number.parseFloat(cs.opacity);
    if (
      cs.display === "none" ||
      cs.visibility === "hidden" ||
      cs.pointerEvents === "none" ||
      (Number.isFinite(opacity) && opacity < 0.05)
    ) {
      return isTracked ? unpin(el) : false;
    }

    // Pure-image card-script Lightbox promotion: lift image out of cramped iframe into host Lightbox.
    if (!isSessionScriptHostMode() && onPromoteImageLightbox) {
      const pureImg = detectPureImageLightbox(el);
      if (pureImg) {
        const src = (pureImg.currentSrc || pureImg.getAttribute("src") || "").trim();
        const now = Date.now();
        if (src && (now - lastPromotedAt >= 400 || src !== lastPromotedSrc)) {
          lastPromotedAt = now;
          lastPromotedSrc = src;
          if (isTracked) unpin(el);
          onPromoteImageLightbox(pureImg, el);
        }
        return false;
      }
    }

    if (isFixedViewportAppActive() && !scrollPin && !el.matches(OVERLAY_CANDIDATE_SELECTOR)) {
      return isTracked ? unpin(el) : false;
    }
    const rect = el.getBoundingClientRect();
    const coversViewport =
      rect.top <= 4 &&
      rect.height >= Math.max(40, docH * 0.85) &&
      rect.width >= Math.max(120, docW * 0.6);
    if (isPinned || coversViewport) {
      return apply(el, vp, docH, scrollPin);
    }

    // Non-fullscreen centered `position: fixed` modal/dialog popup in tall iframes:
    // keep vertically centered inside the visible viewport slice `vp`.
    if (
      scrollPin &&
      vp &&
      el.matches(OVERLAY_CANDIDATE_SELECTOR) &&
      rect.width >= 120 &&
      rect.height >= 60
    ) {
      return applyCenteredPopup(el, vp, cs);
    }

    return centeredPopups.has(el) ? unpin(el) : false;
  };

  const run = () => {
    lastRunAt = Date.now();
    if (!document.body || isSessionScriptHostMode()) {
      dirtyCandidates.clear();
      let changed = false;
      for (const el of Array.from(pinned)) {
        if (unpin(el)) changed = true;
      }
      for (const el of Array.from(centeredPopups)) {
        if (unpin(el)) changed = true;
      }
      if (changed) onOverlayStateChange?.();
      return;
    }
    const docH = Math.max(1, window.innerHeight);
    const docW = Math.max(1, window.innerWidth);
    const vp = viewport;
    const scrollPin = Boolean(vp) && docH - (vp?.height ?? docH) > 48;

    const toCheck = new Set<HTMLElement>([...pinned, ...centeredPopups]);
    if (fullScanNeeded) {
      fullScanNeeded = false;
      for (const child of Array.from(document.body.children)) {
        if (child instanceof HTMLElement && !isInsideHydrateStage(child)) toCheck.add(child);
      }
      const rootEl = document.getElementById("elaina-sandbox-root");
      if (rootEl) {
        for (const child of Array.from(rootEl.children)) {
          if (child instanceof HTMLElement && !isInsideHydrateStage(child)) toCheck.add(child);
        }
      }
      for (const el of Array.from(
        document.body.querySelectorAll<HTMLElement>(OVERLAY_CANDIDATE_SELECTOR),
      )) {
        if (!isInsideHydrateStage(el)) toCheck.add(el);
      }
    } else {
      for (const el of dirtyCandidates) {
        toCheck.add(el);
      }
    }
    dirtyCandidates.clear();

    if (toCheck.size > 0) {
      ensurePinnedOverlayStyle();
    }

    let stateChanged = false;
    for (const el of toCheck) {
      if (inspectElement(el, vp, docW, docH, scrollPin)) {
        stateChanged = true;
      }
    }
    if (stateChanged) {
      onOverlayStateChange?.();
    }
  };

  const schedule = (candidates?: Iterable<HTMLElement>, forceFullScan = false) => {
    if (disposed) return;
    if (forceFullScan) {
      fullScanNeeded = true;
    } else if (candidates) {
      for (const el of candidates) {
        if (!isInsideHydrateStage(el)) dirtyCandidates.add(el);
      }
    }
    if (scheduled) return;
    scheduled = true;
    const wait = Math.max(0, 120 - (Date.now() - lastRunAt));
    scheduleDelayTimer = window.setTimeout(() => {
      scheduleDelayTimer = 0;
      if (disposed) {
        scheduled = false;
        return;
      }
      const flush = () => {
        if (!scheduled) return;
        scheduled = false;
        if (scheduleRafId) {
          window.cancelAnimationFrame(scheduleRafId);
          scheduleRafId = 0;
        }
        if (scheduleFallbackTimer) {
          window.clearTimeout(scheduleFallbackTimer);
          scheduleFallbackTimer = 0;
        }
        if (!disposed) {
          run();
        }
      };
      scheduleRafId = window.requestAnimationFrame(flush);
      // Guarantee flush even when cross-origin subframe rAF is throttled while hidden/clipped.
      scheduleFallbackTimer = window.setTimeout(flush, 32);
    }, wait);
  };

  return {
    setViewport(next: SandboxVisibleViewport) {
      const top = Math.max(0, Math.round(next.top));
      const height = Math.max(1, Math.round(next.height));
      if (viewport && viewport.top === top && viewport.height === height) return;
      viewport = { top, height };
      const docH = Math.max(1, window.innerHeight);
      const scrollPin = docH - height > 48;
      // Re-pin / re-clamp already tracked overlays immediately so open modals follow host scrolling/resize.
      for (const el of Array.from(pinned)) apply(el, viewport, docH, scrollPin);
      for (const el of Array.from(centeredPopups)) {
        if (scrollPin) {
          applyCenteredPopup(el, viewport, window.getComputedStyle(el));
        } else {
          unpin(el);
        }
      }
      schedule(undefined, pinned.size === 0 && centeredPopups.size === 0);
    },
    handleWindowResize() {
      if (pinned.size === 0 && centeredPopups.size === 0) return;
      const docH = Math.max(1, window.innerHeight);
      const vp = viewport;
      const scrollPin = Boolean(vp) && docH - (vp?.height ?? docH) > 48;
      for (const el of Array.from(pinned)) apply(el, vp, docH, scrollPin);
      for (const el of Array.from(centeredPopups)) {
        if (scrollPin && vp) {
          applyCenteredPopup(el, vp, window.getComputedStyle(el));
        } else {
          unpin(el);
        }
      }
    },
    hasPinned(): boolean {
      return pinned.size > 0 || centeredPopups.size > 0;
    },
    getLastPromotedAt(): number {
      return lastPromotedAt;
    },
    schedule,
    dispose() {
      disposed = true;
      scheduled = false;
      if (scheduleDelayTimer) {
        window.clearTimeout(scheduleDelayTimer);
        scheduleDelayTimer = 0;
      }
      if (scheduleRafId) {
        window.cancelAnimationFrame(scheduleRafId);
        scheduleRafId = 0;
      }
      if (scheduleFallbackTimer) {
        window.clearTimeout(scheduleFallbackTimer);
        scheduleFallbackTimer = 0;
      }
    },
  };
}
