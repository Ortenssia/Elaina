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
  const { isFixedViewportAppActive, isSessionScriptHostMode, onOverlayStateChange } = options;
  let viewport: SandboxVisibleViewport | null = null;
  let scheduled = false;
  let lastRunAt = 0;
  let fullScanNeeded = true;
  const saved = new WeakMap<HTMLElement, Map<string, [string, string]>>();
  const pinned = new Set<HTMLElement>();
  const dirtyCandidates = new Set<HTMLElement>();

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
    const orig = saved.get(el);
    if (orig) {
      for (const [prop, [value, priority]] of orig) {
        if (value) el.style.setProperty(prop, value, priority);
        else el.style.removeProperty(prop);
      }
    }
    saved.delete(el);
    el.removeAttribute(PINNED_OVERLAY_ATTR);
    return wasPinned;
  };

  const apply = (
    el: HTMLElement,
    vp: SandboxVisibleViewport | null,
    docH: number,
    scrollPin: boolean,
  ): boolean => {
    const wasPinned = pinned.has(el);
    if (!saved.has(el)) {
      const orig = new Map<string, [string, string]>();
      for (const prop of PINNED_OVERLAY_PROPS) {
        orig.set(prop, [el.style.getPropertyValue(prop), el.style.getPropertyPriority(prop)]);
      }
      saved.set(el, orig);
    }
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
    if (!el.isConnected || isInsideHydrateStage(el)) {
      return pinned.has(el) ? unpin(el) : false;
    }
    const isPinned = pinned.has(el);
    const cs = window.getComputedStyle(el);
    if (cs.position !== "fixed") {
      return isPinned ? unpin(el) : false;
    }
    const opacity = Number.parseFloat(cs.opacity);
    if (
      cs.display === "none" ||
      cs.visibility === "hidden" ||
      cs.pointerEvents === "none" ||
      (Number.isFinite(opacity) && opacity < 0.05)
    ) {
      return isPinned ? unpin(el) : false;
    }
    if (isFixedViewportAppActive() && !scrollPin && !el.matches(OVERLAY_CANDIDATE_SELECTOR)) {
      return isPinned ? unpin(el) : false;
    }
    if (!isPinned) {
      const rect = el.getBoundingClientRect();
      const coversViewport =
        rect.top <= 4 &&
        rect.height >= Math.max(40, docH * 0.85) &&
        rect.width >= Math.max(120, docW * 0.6);
      if (!coversViewport) return false;
    }
    return apply(el, vp, docH, scrollPin);
  };

  const run = () => {
    lastRunAt = Date.now();
    if (!document.body || isSessionScriptHostMode()) {
      dirtyCandidates.clear();
      let changed = false;
      for (const el of Array.from(pinned)) {
        if (unpin(el)) changed = true;
      }
      if (changed) onOverlayStateChange?.();
      return;
    }
    const docH = Math.max(1, window.innerHeight);
    const docW = Math.max(1, window.innerWidth);
    const vp = viewport;
    const scrollPin = Boolean(vp) && docH - (vp?.height ?? docH) > 48;

    const toCheck = new Set<HTMLElement>(pinned);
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
    window.setTimeout(() => {
      window.requestAnimationFrame(() => {
        scheduled = false;
        run();
      });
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
      schedule(undefined, pinned.size === 0);
    },
    handleWindowResize() {
      if (pinned.size === 0) return;
      const docH = Math.max(1, window.innerHeight);
      const vp = viewport;
      const scrollPin = Boolean(vp) && docH - (vp?.height ?? docH) > 48;
      for (const el of Array.from(pinned)) apply(el, vp, docH, scrollPin);
    },
    hasPinned(): boolean {
      return pinned.size > 0;
    },
    schedule,
  };
}
