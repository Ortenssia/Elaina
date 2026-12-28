import { SandboxDiagnosticsCollector } from "./diagnostics";
import {
  configureSandboxProxyRouter,
  isFontAwesomeStylesheetUrl,
  resolveRemoteUrl,
  rewriteCssUrls,
  rewriteSandboxResourceUrl,
  type SandboxProxyConfig,
} from "./proxyRouter";
import { SandboxRpcClient } from "./rpcClient";
import { installTavernBridge, type InstalledTavernBridge } from "./tavernBridge";
import {
  resolveSmartThemeTokens,
  type CardAccentPalette,
  type TheaterStageSurfaceTheme,
} from "./themeTokens";
import type {
  HostToSandboxMessage,
  SandboxHealthReport,
  SandboxOverlayRect,
  SandboxSeedContext,
  SandboxSessionHydrationCapability,
  SandboxSessionOverlayState,
} from "./types";
import {
  detectRequiredVendors,
  ensureSandboxVendorLoaded,
  ensureSandboxVendors,
} from "./vendorLoader";
import { createZodShim } from "./zodShim";

function applySandboxStageTheme(
  stageTheme?: TheaterStageSurfaceTheme,
  cardAccent?: CardAccentPalette | null,
): void {
  const spec = resolveSmartThemeTokens(stageTheme, cardAccent);
  const docEl = document.documentElement;
  docEl.dataset.theme = spec.dataTheme;
  docEl.dataset.elainaStageTheme = stageTheme ?? "parchment";
  docEl.style.colorScheme = spec.colorScheme;
  for (const [key, val] of Object.entries(spec.vars)) {
    docEl.style.setProperty(key, val);
  }
  // Keep default transparent background & SmartTheme text color in a low-specificity
  // `<style>` tag BEFORE card styles so full-page dark cards (e.g., `body { background: ... }`)
  // are never clobbered by inline `body.style.background = "transparent"`.
  if (document.head) {
    let baseStyle = document.getElementById("elaina-base-theme") as HTMLStyleElement | null;
    if (!baseStyle) {
      baseStyle = document.createElement("style");
      baseStyle.id = "elaina-base-theme";
      document.head.insertBefore(baseStyle, document.head.firstChild);
    }
    baseStyle.textContent =
      `html, body { margin: 0; padding: 0; background: transparent; color: ${spec.vars["--SmartThemeBodyColor"]}; }`;
  }
  // Notify theme-aware presets (e.g. Meowssiah CatGod Oracle) cleanly via postMessage.
  try {
    window.postMessage({ type: "catgod-oracle:theme", theme: spec.dataTheme }, "*");
  } catch {
    // ignore
  }
}

const DEFAULT_STAGE_VH_PX = 620;
const PERCENT_ROOT_HEIGHT_CSS_RE = /(?:^|[;{\s])(?:min-)?height\s*:\s*100%(?![\w.%])/i;

let activeStageVhPx = DEFAULT_STAGE_VH_PX;
let isFixedViewportAppActive = false;
let transientModalExpanded = false;
let cardDeclaresPercentRootHeight = false;
let isSessionScriptHostMode = false;
let lastReportedHeight = 0;
let lastReportedContentInsetRight = -1;
let activeExecutingScriptName = "";
let mutationObserverObserveWrapped = false;
let onCardDomObserverAttached: (() => void) | null = null;
let activeResizeObserver: ResizeObserver | null = null;
let onContentHeightVisible: ((height: number) => void) | null = null;
const elainaInternalObservers = new WeakSet<MutationObserver>();
const observedFloatingShells = new WeakSet<HTMLElement>();

function installSessionMutationObserverProbe(): void {
  if (mutationObserverObserveWrapped || typeof MutationObserver === "undefined") return;
  const proto = MutationObserver.prototype;
  if (!proto || typeof proto.observe !== "function") return;
  mutationObserverObserveWrapped = true;
  const origObserve = proto.observe;
  proto.observe = function elainaPatchedMutationObserverObserve(
    this: MutationObserver,
    target: Node,
    options?: MutationObserverInit,
  ): void {
    const winRec = window as unknown as { __elainaVirtualParentDoc?: unknown };
    const isVirtualParentDoc =
      winRec.__elainaVirtualParentDoc !== undefined && target === winRec.__elainaVirtualParentDoc;
    const actualTarget = isVirtualParentDoc ? document : target;
    if (
      isSessionScriptHostMode &&
      !elainaInternalObservers.has(this) &&
      (isVirtualParentDoc ||
        actualTarget === document ||
        actualTarget === document.documentElement ||
        actualTarget === document.body ||
        (actualTarget instanceof Element && actualTarget.id === "chat"))
    ) {
      onCardDomObserverAttached?.();
    }
    return origObserve.call(this, actualTarget, options);
  };
}

function computeStageVhPx(stageHeight: number): number {
  return Math.max(460, Math.round(stageHeight - 16));
}

function ensureAutoHeightLayoutClamp(isFixedViewportCard = false): void {
  if (!document.head) return;
  let clamp = document.getElementById("elaina-layout-clamp") as HTMLStyleElement | null;
  if (!clamp) {
    clamp = document.createElement("style");
    clamp.id = "elaina-layout-clamp";
  }
  // Keep `html, body` auto-sized so ResizeObserver never enters a 100vh feedback loop, while
  // narrowing the inline `[style*='100vh']` guard to explicit `height: 100vh` (excluding
  // `min-height` and `max-height`) so `min-height: 100vh` cards can grow naturally when content
  // is taller than one screen. When an out-of-flow `position: fixed` full-viewport root app is
  // detected, pin `html, body` deterministically to `--elaina-stage-vh` (host-driven, zero loop).
  const nextCss = isFixedViewportCard
    ? "html, body { height: var(--elaina-stage-vh, 620px) !important; min-height: 0 !important; }"
    : "html, body { height: auto !important; min-height: 0 !important; } #elaina-sandbox-root [style*='100vh']:not([data-elaina-pinned-overlay]):not([style*='min-height']):not([style*='max-height']) { height: var(--elaina-stage-vh, 620px) !important; }";
  if (clamp.textContent !== nextCss) {
    clamp.textContent = nextCss;
  }
  if (!clamp.isConnected) {
    document.head.appendChild(clamp);
  }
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

const PINNED_OVERLAY_ATTR = "data-elaina-pinned-overlay";
const PINNED_OVERLAY_PROPS = ["top", "bottom", "height", "max-height", "--elaina-overlay-h"] as const;
const OVERLAY_CANDIDATE_SELECTOR =
  "[style*='fixed'], [class*='modal'], [class*='overlay'], [class*='backdrop'], [class*='dialog'], [class*='lightbox'], [class*='popup'], [role='dialog'], dialog[open], [aria-modal='true']";
const HYDRATE_STAGE_ATTR = "data-elaina-hydrate-stage";
const EXCLUDED_SESSION_STYLE_IDS = new Set([
  "elaina-base-theme",
  "elaina-layout-clamp",
  "elaina-overlay-pin",
]);

function isInsideHydrateStage(node: Node | null): boolean {
  if (!node) return false;
  const el = node instanceof Element ? node : node.parentElement;
  return Boolean(el && el.closest(`[${HYDRATE_STAGE_ATTR}='1']`));
}

function ensureSessionHydrateChatContainer(): HTMLElement | null {
  if (!document.body) return null;
  let chat = document.getElementById("chat");
  if (!chat) {
    chat = document.createElement("div");
    chat.id = "chat";
    chat.setAttribute(HYDRATE_STAGE_ATTR, "1");
    chat.setAttribute("aria-hidden", "true");
    chat.style.cssText =
      "position:fixed;left:-99999px;top:0;width:860px;pointer-events:none;opacity:0;";
    document.body.appendChild(chat);
  }
  return chat;
}

interface SandboxVisibleViewport {
  top: number;
  height: number;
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
function createFixedOverlayPinner(onOverlayStateChange?: () => void) {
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
    if (isFixedViewportAppActive && !scrollPin && !el.matches(OVERLAY_CANDIDATE_SELECTOR)) {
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
    if (!document.body || isSessionScriptHostMode) {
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

function getLiveMountRoot(): HTMLElement | null {
  const r = document.getElementById("elaina-sandbox-root");
  return r && r.isConnected ? r : document.body;
}

const HEALTH_IGNORED_TAGS = new Set([
  "SCRIPT",
  "STYLE",
  "LINK",
  "META",
  "TEMPLATE",
  "NOSCRIPT",
  "TITLE",
  "HEAD",
]);

const HEALTH_INTERACTIVE_MEDIA_TAGS = new Set([
  "BUTTON",
  "A",
  "INPUT",
  "SELECT",
  "TEXTAREA",
  "IMG",
  "SVG",
  "CANVAS",
  "TABLE",
  "IFRAME",
  "VIDEO",
  "AUDIO",
]);

function isVisibleElementForHealth(el: Element): { visible: boolean; cs: CSSStyleDeclaration | null } {
  if (el.getAttribute("data-elaina-error-banner") === "1") return { visible: false, cs: null };
  if (isInsideHydrateStage(el)) return { visible: false, cs: null };
  if (HEALTH_IGNORED_TAGS.has(el.tagName)) return { visible: false, cs: null };
  if ((el as HTMLElement).hidden === true) return { visible: false, cs: null };
  const cs = typeof window !== "undefined" && typeof window.getComputedStyle === "function"
    ? window.getComputedStyle(el)
    : null;
  if (cs) {
    if (cs.display === "none") return { visible: false, cs };
    const opacity = Number.parseFloat(cs.opacity);
    if (cs.visibility === "hidden" || (Number.isFinite(opacity) && opacity < 0.05)) {
      return { visible: false, cs };
    }
  }
  return { visible: true, cs };
}

export function measureSandboxHealth(
  root: HTMLElement | null,
  diagnostics: Pick<SandboxDiagnosticsCollector, "getSnapshot">,
  phase: "early" | "settled",
): SandboxHealthReport {
  const snap = diagnostics.getSnapshot();
  const liveRoot = root && root.isConnected ? root : getLiveMountRoot();
  let textLen = 0;
  let visibleElements = 0;
  let rootHeight = 0;

  // Collect all candidate render roots: `#elaina-sandbox-root` plus any visible sibling portals
  // appended directly to `document.body` (e.g. `position: fixed` docks, floating islands, dialogs).
  const scanRoots: HTMLElement[] = [];
  if (liveRoot) {
    scanRoots.push(liveRoot);
  }
  if (document.body && document.body !== liveRoot) {
    for (const child of Array.from(document.body.children)) {
      if (!(child instanceof HTMLElement)) continue;
      if (child === liveRoot) continue;
      if (HEALTH_IGNORED_TAGS.has(child.tagName)) continue;
      if (child.getAttribute("data-elaina-error-banner") === "1") continue;
      if (isInsideHydrateStage(child)) continue;
      scanRoots.push(child);
    }
  }

  let visitedNodes = 0;
  const MAX_HEALTH_SCAN_NODES = 4000;

  const inspectSubtree = (container: ParentNode, skipErrorBanners: boolean): void => {
    const stack: ParentNode[] = [container];
    while (stack.length > 0 && visitedNodes < MAX_HEALTH_SCAN_NODES) {
      const curr = stack.pop()!;
      const children = curr.children ? Array.from(curr.children) : [];
      for (let i = children.length - 1; i >= 0; i -= 1) {
        const el = children[i];
        visitedNodes += 1;
        if (visitedNodes >= MAX_HEALTH_SCAN_NODES) break;
        if (skipErrorBanners && el.getAttribute("data-elaina-error-banner") === "1") continue;
        if (isInsideHydrateStage(el)) continue;
        if (HEALTH_IGNORED_TAGS.has(el.tagName)) continue;
        if ((el as HTMLElement).hidden === true) continue;

        const cs = typeof window !== "undefined" && typeof window.getComputedStyle === "function"
          ? window.getComputedStyle(el)
          : null;
        if (cs && cs.display === "none") continue;

        const opacity = cs ? Number.parseFloat(cs.opacity) : 1;
        const selfVisible =
          !cs || (cs.visibility !== "hidden" && (!Number.isFinite(opacity) || opacity >= 0.05));

        if (selfVisible) {
          const role = el.getAttribute("role");
          if (
            HEALTH_INTERACTIVE_MEDIA_TAGS.has(el.tagName) ||
            role === "button" ||
            role === "dialog"
          ) {
            visibleElements += 1;
          }
          if (cs && (cs.position === "fixed" || cs.position === "absolute")) {
            const rect = el.getBoundingClientRect();
            if (rect.width >= 20 && rect.height >= 20) {
              rootHeight = Math.max(rootHeight, Math.ceil(rect.height));
              if (visibleElements === 0 && hasMeaningfulVisibleDom(el)) {
                visibleElements += 1;
              }
            }
          }
        }

        const shadow = (el as HTMLElement).shadowRoot;
        if (shadow) {
          const shadowText = (shadow.textContent || "").trim();
          if (shadowText.length > 0) {
            textLen += shadowText.length;
          }
          const hostRect = el.getBoundingClientRect();
          if (hostRect.width >= 20 && hostRect.height >= 20) {
            rootHeight = Math.max(rootHeight, Math.ceil(hostRect.height));
          }
          stack.push(shadow);
        }

        if (el.children && el.children.length > 0) {
          stack.push(el);
        }
      }
    }
  };

  for (const scanRoot of scanRoots) {
    const hasBanner = Boolean(scanRoot.querySelector("[data-elaina-error-banner='1']"));
    const { visible } = isVisibleElementForHealth(scanRoot);
    if (!visible) continue;

    if (!hasBanner) {
      const rootText = (scanRoot.innerText || scanRoot.textContent || "").trim();
      textLen += rootText.length;
      const rect = scanRoot.getBoundingClientRect();
      rootHeight = Math.max(
        rootHeight,
        Math.ceil(Math.max(rect.height, scanRoot.scrollHeight || 0)),
      );
      if (scanRoot.shadowRoot) {
        const srText = (scanRoot.shadowRoot.textContent || "").trim();
        if (srText.length > 0) textLen += srText.length;
        inspectSubtree(scanRoot.shadowRoot, false);
      }
      inspectSubtree(scanRoot, false);
    } else {
      // Exclude our own diagnostic banner from text/height while still inspecting non-banner children.
      for (const child of Array.from(scanRoot.children)) {
        if (!(child instanceof HTMLElement)) continue;
        if (child.getAttribute("data-elaina-error-banner") === "1") continue;
        const { visible: childVisible } = isVisibleElementForHealth(child);
        if (!childVisible) continue;
        const childText = (child.innerText || child.textContent || "").trim();
        textLen += childText.length;
        const rect = child.getBoundingClientRect();
        rootHeight = Math.max(
          rootHeight,
          Math.ceil(Math.max(rect.height, child.scrollHeight || 0)),
        );
      }
      inspectSubtree(scanRoot, true);
    }
  }

  const floatingNeeded = measureFloatingFixedShellNeededHeight(liveRoot, 0);
  if (floatingNeeded > 0) {
    rootHeight = Math.max(rootHeight, floatingNeeded);
  }
  const modalNeeded = measureTransientFixedModalNeededHeight(liveRoot);
  if (modalNeeded > 0) {
    rootHeight = Math.max(rootHeight, modalNeeded);
  }

  const emptyRender = textLen === 0 && visibleElements === 0 && rootHeight < 20;
  const oversized = rootHeight > 14000;

  return {
    phase,
    textLen,
    visibleElements,
    rootHeight,
    scriptErrorCount: snap.scriptErrors.length,
    missingApiCount: snap.missingApis.length,
    failedUrlCount: snap.failedUrls.length,
    emptyRender,
    oversized,
  };
}

function syncSandboxRootHorizontalOverflow(root: HTMLElement | null): void {
  if (!root || !root.isConnected || root.id !== "elaina-sandbox-root") return;
  // Keep `#elaina-sandbox-root` at `overflow: visible` unless horizontal overflow exists,
  // preventing CSS Overflow Level 3 from coercing `overflow-y: visible` into `overflow-y: auto`.
  if (root.scrollWidth <= root.clientWidth + 2) {
    if (root.style.overflowX !== "") {
      root.style.overflowX = "";
    }
    return;
  }

  const docEl = document.documentElement;
  const bodyOx = document.body ? window.getComputedStyle(document.body).overflowX : "";
  const htmlOx = docEl ? window.getComputedStyle(docEl).overflowX : "";
  const pageHidesOverflowX =
    bodyOx === "hidden" || bodyOx === "clip" || htmlOx === "hidden" || htmlOx === "clip";
  const docOverflowX = docEl ? docEl.scrollWidth > docEl.clientWidth + 2 : false;

  // Distinguish genuine wide in-flow content (e.g. wide tables/cards on narrow screens) from
  // decorative pseudo-elements (`::before { inset: -26px -260px }`) or hidden off-canvas drawers
  // that extend outside the viewport without overflowing any visible in-flow element.
  let hasRealVisibleChildOverflow = false;
  const rootRight = root.getBoundingClientRect().right;
  const scanChildren = (parent: Element, depth: number): void => {
    if (hasRealVisibleChildOverflow || depth > 2) return;
    for (const child of Array.from(parent.children)) {
      if (!(child instanceof HTMLElement)) continue;
      const tag = child.tagName;
      if (tag === "SCRIPT" || tag === "STYLE" || tag === "LINK" || tag === "META") continue;
      const cs = window.getComputedStyle(child);
      if (
        cs.display === "none" ||
        cs.visibility === "hidden" ||
        cs.position === "fixed" ||
        cs.pointerEvents === "none" ||
        Number.parseFloat(cs.opacity) < 0.05
      ) {
        continue;
      }
      const rect = child.getBoundingClientRect();
      if (rect.width < 1 || rect.height < 1) continue;
      if (rect.right > rootRight + 8 && rect.left < rootRight - 2) {
        hasRealVisibleChildOverflow = true;
        return;
      }
      if (
        depth < 2 &&
        cs.overflowX !== "hidden" &&
        cs.overflowX !== "clip" &&
        cs.overflowX !== "auto" &&
        cs.overflowX !== "scroll"
      ) {
        scanChildren(child, depth + 1);
      }
    }
  };
  scanChildren(root, 0);

  // When `body`/`html` hides horizontal overflow and no visible in-flow child actually overflows
  // the viewport, use `overflow-x: clip` (which does NOT coerce `overflow-y: visible` to `auto`)
  // instead of `auto`, avoiding ghost horizontal scrollbars from off-canvas drawers or backdrops.
  const target =
    !hasRealVisibleChildOverflow && (pageHidesOverflowX || !docOverflowX) ? "clip" : "auto";
  if (root.style.overflowX !== target) {
    root.style.overflowX = target;
  }
}

function hasMeaningfulVisibleDom(el: Element): boolean {
  if (el.getAttribute("data-elaina-error-banner") === "1") return false;
  if (el.querySelector("canvas, svg, img, button, input, select, textarea, iframe")) return true;
  const text = (el instanceof HTMLElement ? el.innerText : el.textContent) || "";
  if (text.trim().length > 0) return true;
  const shadow = (el as HTMLElement).shadowRoot;
  if (shadow) {
    if (shadow.querySelector("canvas, svg, img, button, input, select, textarea, iframe")) {
      return true;
    }
    if ((shadow.textContent || "").trim().length > 0) return true;
    if (shadow.children.length > 0) return true;
  }
  return el.children.length > 0;
}

function isTransientModalElement(el: HTMLElement): boolean {
  if (el.tagName === "DIALOG") return true;
  if (el.getAttribute("aria-modal") === "true") return true;
  if (el.getAttribute("role") === "dialog") return true;
  return false;
}

function hasFixedFullViewportRootApp(root: HTMLElement): boolean {
  const candidates = new Set<HTMLElement>();
  const collectChildren = (parent: Element | null, depth: number) => {
    if (!parent || depth > 2) return;
    for (const child of Array.from(parent.children)) {
      if (!(child instanceof HTMLElement)) continue;
      const tag = child.tagName;
      if (tag === "SCRIPT" || tag === "STYLE" || tag === "LINK" || tag === "META") continue;
      if (child.getAttribute("data-elaina-error-banner") === "1") continue;
      candidates.add(child);
      if (depth < 2 && child.children.length > 0 && child.children.length <= 6) {
        collectChildren(child, depth + 1);
      }
    }
  };
  collectChildren(root, 0);
  if (document.body && document.body !== root) {
    collectChildren(document.body, 0);
  }
  const winW = Math.max(1, window.innerWidth);
  const winH = Math.max(1, window.innerHeight);
  for (const el of candidates) {
    if (!el.isConnected || isInsideHydrateStage(el)) continue;
    if (isTransientModalElement(el)) continue;
    const cs = window.getComputedStyle(el);
    if (cs.position !== "fixed") continue;
    const opacity = Number.parseFloat(cs.opacity);
    if (
      cs.display === "none" ||
      cs.visibility === "hidden" ||
      (Number.isFinite(opacity) && opacity < 0.05)
    ) {
      continue;
    }
    const rect = el.getBoundingClientRect();
    const spansFullFrame =
      rect.top <= 4 &&
      rect.width >= winW * 0.5 &&
      (cs.bottom === "0px" || rect.height >= Math.max(winH * 0.85, 80));
    if (spansFullFrame && hasMeaningfulVisibleDom(el)) {
      return true;
    }
  }
  return false;
}

/**
 * Measures the unclipped vertical height needed by non-fullscreen `position: fixed` floating
 * shells (such as bottom Bento docks with upward `position: absolute; bottom: 100%` flyout
 * panels or draggable floating islands) attached to `document.body` or `#elaina-sandbox-root`.
 *
 * Uses a strictly convergent, loop-free height formula that depends on the shell's true visual
 * bounding span (`maxBottom - minTop`) + bounded anchor inset rather than growing proportionally
 * with `window.innerHeight`.
 */
/**
 * Parses vertical translation (`ty`, in px) and optional pure-axis vertical scale (`scaleY`)
 * from a computed CSS `transform` matrix plus standalone CSS `translate` property.
 */
function parseComputedVerticalTransform(cs: CSSStyleDeclaration): {
  translateY: number;
  scaleY: number;
  pureAxisScale: boolean;
} {
  let translateY = 0;
  let scaleY = 1;
  let pureAxisScale = true;

  const transform = cs.transform;
  if (transform && transform !== "none") {
    const m2d =
      /^matrix\(\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^)]+)\)$/.exec(
        transform,
      );
    if (m2d) {
      const b = Number.parseFloat(m2d[2]);
      const c = Number.parseFloat(m2d[3]);
      const d = Number.parseFloat(m2d[4]);
      const ty = Number.parseFloat(m2d[6]);
      if (Number.isFinite(ty)) translateY += ty;
      if (
        Number.isFinite(b) &&
        Number.isFinite(c) &&
        Number.isFinite(d) &&
        Math.abs(b) < 1e-4 &&
        Math.abs(c) < 1e-4 &&
        d > 0.1
      ) {
        scaleY = d;
      } else {
        pureAxisScale = false;
      }
    } else {
      const m3d = /^matrix3d\(([^)]+)\)$/.exec(transform);
      if (m3d) {
        const parts = m3d[1].split(",");
        if (parts.length === 16) {
          const m12 = Number.parseFloat(parts[1]);
          const m21 = Number.parseFloat(parts[4]);
          const m22 = Number.parseFloat(parts[5]);
          const m32 = Number.parseFloat(parts[9]);
          const m42 = Number.parseFloat(parts[13]);
          if (Number.isFinite(m42)) translateY += m42;
          if (
            Number.isFinite(m12) &&
            Number.isFinite(m21) &&
            Number.isFinite(m22) &&
            Number.isFinite(m32) &&
            Math.abs(m12) < 1e-4 &&
            Math.abs(m21) < 1e-4 &&
            Math.abs(m32) < 1e-4 &&
            m22 > 0.1
          ) {
            scaleY = m22;
          } else {
            pureAxisScale = false;
          }
        }
      }
    }
  }

  const standaloneTranslate = (cs as CSSStyleDeclaration & { translate?: string }).translate;
  if (standaloneTranslate && standaloneTranslate !== "none") {
    const tokens = standaloneTranslate.trim().split(/\s+/);
    if (tokens.length >= 2 && tokens[1].endsWith("px")) {
      const ty = Number.parseFloat(tokens[1]);
      if (Number.isFinite(ty)) translateY += ty;
    }
  }

  return { translateY, scaleY, pureAxisScale };
}

function hasRunningTransformAnimation(el: HTMLElement, cs: CSSStyleDeclaration): boolean {
  if (typeof el.getAnimations === "function") {
    try {
      const anims = el.getAnimations();
      for (const anim of anims) {
        if (anim.playState !== "running") continue;
        const transitionProp = (anim as { transitionProperty?: unknown }).transitionProperty;
        if (typeof transitionProp === "string") {
          if (
            transitionProp === "transform" ||
            transitionProp === "translate" ||
            transitionProp === "scale" ||
            transitionProp === "all"
          ) {
            return true;
          }
          continue;
        }
        const effect = anim.effect as KeyframeEffect | null;
        if (effect && typeof effect.getKeyframes === "function") {
          const keyframes = effect.getKeyframes();
          for (const kf of keyframes) {
            if (
              kf.transform !== undefined ||
              kf.translate !== undefined ||
              kf.scale !== undefined
            ) {
              return true;
            }
          }
        } else {
          return true;
        }
      }
      return false;
    } catch {
      // fall back to computed-style animation check below
    }
  }
  return Boolean(cs.animationName) && cs.animationName !== "none";
}

/**
 * Computes an element's resting vertical viewport bounds (`top`/`bottom`) by removing transient
 * Y-translation (and pure-axis Y-scale) from in-flight CSS transform animations/transitions
 * (e.g. `animation: flyUp .16s ease` translating `translateY(10px -> 0px)`). Static transforms
 * such as `translateY(-100%)` popovers are preserved untouched.
 */
function resolveRestingVerticalBounds(
  el: HTMLElement,
  cs: CSSStyleDeclaration,
  rect: DOMRect,
  inheritedTranslateY = 0,
): { top: number; bottom: number; ownTranslateY: number } {
  let top = rect.top - inheritedTranslateY;
  let bottom = rect.bottom - inheritedTranslateY;
  let ownTranslateY = 0;

  if (hasRunningTransformAnimation(el, cs)) {
    const { translateY, scaleY, pureAxisScale } = parseComputedVerticalTransform(cs);
    if (Math.abs(translateY) > 0.01) {
      top -= translateY;
      bottom -= translateY;
      ownTranslateY = translateY;
    }
    if (pureAxisScale && Math.abs(scaleY - 1) > 0.001) {
      const originParts = (cs.transformOrigin || "").trim().split(/\s+/);
      const originY = originParts.length >= 2 ? Number.parseFloat(originParts[1]) : 0;
      const safeOriginY = Number.isFinite(originY) ? originY : 0;
      const restingHeight = (bottom - top) / scaleY;
      top -= safeOriginY * (1 - scaleY);
      bottom = top + restingHeight;
    }
  }

  return { top, bottom, ownTranslateY };
}

export function measureFloatingFixedShellNeededHeight(
  root: HTMLElement | null,
  baseInFlowH = 0,
  observer?: ResizeObserver | null,
): number {
  if (isSessionScriptHostMode || !document.body) return 0;

  const candidates = new Set<HTMLElement>();
  for (const child of Array.from(document.body.children)) {
    if (child instanceof HTMLElement) candidates.add(child);
  }
  if (root && root !== document.body) {
    const collectShallow = (parent: Element, depth: number) => {
      if (depth > 2) return;
      for (const child of Array.from(parent.children)) {
        if (!(child instanceof HTMLElement)) continue;
        if (HEALTH_IGNORED_TAGS.has(child.tagName)) continue;
        candidates.add(child);
        if (depth < 2 && child.children.length > 0 && child.children.length <= 8) {
          collectShallow(child, depth + 1);
        }
      }
    };
    collectShallow(root, 0);
  }

  const winW = Math.max(1, window.innerWidth);
  const winH = Math.max(1, window.innerHeight);
  const maxCap = Math.max(activeStageVhPx + 240, 2400);
  let maxNeeded = 0;

  for (const el of candidates) {
    if (!el.isConnected) continue;
    if (el.id === "elaina-sandbox-root" || isInsideHydrateStage(el)) continue;
    if (HEALTH_IGNORED_TAGS.has(el.tagName)) continue;
    if (el.getAttribute("data-elaina-error-banner") === "1") continue;
    if (el.hidden) continue;

    const cs = window.getComputedStyle(el);
    if (cs.position !== "fixed") continue;
    if (cs.display === "none" || cs.visibility === "hidden" || cs.pointerEvents === "none") {
      continue;
    }
    const opacity = Number.parseFloat(cs.opacity);
    if (Number.isFinite(opacity) && opacity < 0.05) continue;
    if (!hasMeaningfulVisibleDom(el)) continue;

    const elRect = el.getBoundingClientRect();
    if (elRect.width < 1 || elRect.height < 1) continue;
    const elBounds = resolveRestingVerticalBounds(el, cs, elRect);
    const elTop = elBounds.top;
    const elBottom = elBounds.bottom;
    const elHeight = Math.max(0, elBottom - elTop);
    let undidAnimatedTransform = elBounds.ownTranslateY !== 0 || elHeight !== elRect.height;

    // Full-frame overlays/modals are sized by `measureTransientFixedModalNeededHeight`.
    const isFullFrameOverlay =
      el.getAttribute(PINNED_OVERLAY_ATTR) === "1" ||
      isTransientModalElement(el) ||
      (elTop <= 4 &&
        elRect.width >= Math.max(120, winW * 0.6) &&
        elHeight >= Math.max(40, winH * 0.85));
    if (isFullFrameOverlay) continue;

    if (observer && !observedFloatingShells.has(el)) {
      observedFloatingShells.add(el);
      try {
        observer.observe(el);
      } catch {
        // ignore observer errors on detached elements
      }
    }

    let minTop = elTop;
    let maxBottom = elBottom;

    // Walk unclipped descendants (including `position: absolute; bottom: 100%` upward flyouts and
    // open Shadow DOM children) without crossing into clipped scroll containers.
    const collectUnclippedBounds = (
      parent: ParentNode,
      parentClipsY: boolean,
      depth: number,
      inheritedTranslateY: number,
    ) => {
      if (depth > 4) return;
      const children = parent.children ? Array.from(parent.children) : [];
      for (const child of children) {
        if (!(child instanceof HTMLElement)) continue;
        if (HEALTH_IGNORED_TAGS.has(child.tagName)) continue;
        if (child.hidden || isInsideHydrateStage(child)) continue;
        const cCs = window.getComputedStyle(child);
        if (cCs.display === "none" || cCs.visibility === "hidden") continue;
        const cOpacity = Number.parseFloat(cCs.opacity);
        const hasEntryAnimation =
          Boolean(cCs.animationName) && cCs.animationName !== "none";
        if (
          Number.isFinite(cOpacity) &&
          cOpacity < 0.05 &&
          (!hasEntryAnimation || cCs.pointerEvents === "none")
        ) {
          continue;
        }
        const isFixedDesc = cCs.position === "fixed";
        if (parentClipsY && !isFixedDesc) continue;

        const cRect = child.getBoundingClientRect();
        const cBounds = resolveRestingVerticalBounds(child, cCs, cRect, inheritedTranslateY);
        if (
          cBounds.ownTranslateY !== 0 ||
          inheritedTranslateY !== 0 ||
          cBounds.bottom - cBounds.top !== cRect.height
        ) {
          undidAnimatedTransform = true;
        }
        if (cRect.width >= 1 && cRect.height >= 1) {
          if (cBounds.top < minTop) minTop = cBounds.top;
          if (cBounds.bottom > maxBottom) maxBottom = cBounds.bottom;
        }
        if (
          observer &&
          (cCs.position === "absolute" || isFixedDesc) &&
          !observedFloatingShells.has(child)
        ) {
          observedFloatingShells.add(child);
          try {
            observer.observe(child);
          } catch {
            // ignore
          }
        }
        const childClipsY =
          cCs.overflowY === "hidden" ||
          cCs.overflowY === "auto" ||
          cCs.overflowY === "scroll" ||
          cCs.overflowY === "clip";
        const nextInheritedTranslateY = inheritedTranslateY + cBounds.ownTranslateY;
        if (child.shadowRoot) {
          collectUnclippedBounds(
            child.shadowRoot,
            childClipsY,
            depth + 1,
            nextInheritedTranslateY,
          );
        }
        if (child.children.length > 0) {
          collectUnclippedBounds(child, childClipsY, depth + 1, nextInheritedTranslateY);
        }
      }
    };

    const elClipsY =
      cs.overflowY === "hidden" ||
      cs.overflowY === "auto" ||
      cs.overflowY === "scroll" ||
      cs.overflowY === "clip";
    if (el.shadowRoot) {
      collectUnclippedBounds(el.shadowRoot, elClipsY, 1, elBounds.ownTranslateY);
    }
    collectUnclippedBounds(el, elClipsY, 1, elBounds.ownTranslateY);

    const ceilEps = undidAnimatedTransform ? 0.05 : 0;
    const unionHeight = Math.ceil(Math.max(0, maxBottom - minTop - ceilEps));
    if (unionHeight < 1) continue;

    const explicitTopOnly = Boolean(el.style.top && !el.style.bottom);
    const explicitBottomOnly = Boolean(el.style.bottom && !el.style.top);
    const elBottomGap = Math.max(0, winH - elBottom);
    const bottomGap = Math.max(0, winH - maxBottom);
    const isBottomAnchored =
      explicitBottomOnly ||
      (!explicitTopOnly && elBottomGap <= 48 && (minTop < 0 || elTop > elBottomGap));

    let needed: number;
    if (isBottomAnchored) {
      const bottomInset = Math.min(
        48,
        Math.ceil(Math.max(0, Math.min(elBottomGap, bottomGap) - ceilEps)),
      );
      const topClearance = baseInFlowH > 0 && baseInFlowH < 200 ? Math.ceil(baseInFlowH) + 12 : 16;
      needed = unionHeight + bottomInset + topClearance;
    } else {
      const topInset = Math.min(64, Math.max(0, Math.ceil(minTop - ceilEps)));
      const baseNeeded = unionHeight + topInset + 16;
      const lowBottomNeeded = maxBottom <= 280 ? Math.ceil(maxBottom - ceilEps) + 12 : 0;
      needed = Math.max(baseNeeded, lowBottomNeeded);
    }

    const bounded = Math.min(maxCap, Math.ceil(needed));
    if (bounded > maxNeeded) {
      maxNeeded = bounded;
    }
  }

  return maxNeeded;
}

function maybePromoteCollapsedPercentHeightRoot(
  root: HTMLElement,
  rootH: number,
  hasFloatingFixedShell = false,
): boolean {
  if (hasFloatingFixedShell) return false;
  if (rootH >= 48 || root.id !== "elaina-sandbox-root") return false;
  if (root.dataset.elainaPercentRootPromoted === "1") return false;
  if (root.querySelector("[data-elaina-error-banner='1']")) return false;
  let hasAppChild = false;
  for (const child of Array.from(root.children)) {
    if (!(child instanceof HTMLElement)) continue;
    const tag = child.tagName;
    if (tag === "SCRIPT" || tag === "STYLE" || tag === "LINK") continue;
    const cs = window.getComputedStyle(child);
    if (cs.display === "none" || cs.visibility === "hidden") continue;
    const hasInteractiveOrMedia = Boolean(
      child.querySelector("canvas, svg, img, button, input, select, textarea, iframe"),
    );
    const hasVisibleText = ((child.innerText || "").trim().length > 0);
    if (hasInteractiveOrMedia || hasVisibleText) {
      hasAppChild = true;
      break;
    }
  }
  if (!hasAppChild) return false;
  const hasCanvas = root.querySelector("canvas") !== null;
  if (!cardDeclaresPercentRootHeight && !hasCanvas) return false;
  // Promote `#elaina-sandbox-root` to the host-driven `--elaina-stage-vh` so `height: 100%`
  // child chains resolve deterministically without entering a ResizeObserver feedback loop.
  root.dataset.elainaPercentRootPromoted = "1";
  root.style.minHeight = "var(--elaina-stage-vh, 620px)";
  root.style.height = "var(--elaina-stage-vh, 620px)";
  return true;
}

/**
 * Measures the height needed by any currently open interactive full-frame `position: fixed`
 * modal/overlay (excluding `pointer-events: none` backdrops/toasts and hidden dialogs).
 * Accounts for inner scrollable flex bodies (e.g. `.gf-win-body { flex: 1; overflow-y: auto }`)
 * so compact status cards temporarily expand up to `activeStageVhPx` while the modal is open
 * and cleanly shrink back once closed.
 */
function measureTransientFixedModalNeededHeight(root: HTMLElement | null): number {
  if (isSessionScriptHostMode || !document.body) return 0;
  const candidates = new Set<HTMLElement>();
  for (const child of Array.from(document.body.children)) {
    if (child instanceof HTMLElement) candidates.add(child);
  }
  if (root && root !== document.body) {
    for (const child of Array.from(root.children)) {
      if (child instanceof HTMLElement) candidates.add(child);
    }
  }
  for (const el of Array.from(
    document.body.querySelectorAll<HTMLElement>(OVERLAY_CANDIDATE_SELECTOR),
  )) {
    candidates.add(el);
  }

  const winW = Math.max(1, window.innerWidth);
  const winH = Math.max(1, window.innerHeight);
  let maxNeeded = 0;

  for (const el of candidates) {
    if (!el.isConnected) continue;
    if (el.id === "elaina-sandbox-root" || isInsideHydrateStage(el)) continue;
    const tag = el.tagName;
    if (tag === "SCRIPT" || tag === "STYLE" || tag === "LINK" || tag === "META") continue;
    if (el.getAttribute("data-elaina-error-banner") === "1") continue;

    const cs = window.getComputedStyle(el);
    if (cs.position !== "fixed") continue;
    if (cs.display === "none" || cs.visibility === "hidden" || cs.pointerEvents === "none") {
      continue;
    }
    const opacity = Number.parseFloat(cs.opacity);
    if (Number.isFinite(opacity) && opacity < 0.05) continue;

    const isPinned = el.getAttribute(PINNED_OVERLAY_ATTR) === "1";
    const rect = el.getBoundingClientRect();
    const coversFrame =
      isPinned ||
      (rect.top <= 4 &&
        rect.width >= Math.max(120, winW * 0.6) &&
        rect.height >= Math.max(40, winH * 0.85));
    if (!coversFrame) continue;

    const padTop = Number.parseFloat(cs.paddingTop) || 0;
    const padBottom = Number.parseFloat(cs.paddingBottom) || 0;
    const modalPad = Math.max(24, Math.ceil(padTop + padBottom));

    const collectInnerScrollDelta = (node: HTMLElement, depth: number): number => {
      if (depth > 2) return 0;
      let sum = 0;
      for (const sub of Array.from(node.children)) {
        if (!(sub instanceof HTMLElement)) continue;
        const sCs = window.getComputedStyle(sub);
        if (sCs.display === "none" || sCs.visibility === "hidden") continue;
        const delta = sub.scrollHeight - sub.clientHeight;
        if (
          delta > 2 &&
          (sCs.overflowY === "auto" ||
            sCs.overflowY === "scroll" ||
            sCs.overflowY === "hidden" ||
            sCs.overflowY === "clip")
        ) {
          sum += delta;
        } else if (depth < 2 && sub.children.length > 0 && sub.children.length <= 12) {
          sum += collectInnerScrollDelta(sub, depth + 1);
        }
      }
      return sum;
    };

    let maxChildNeeded = 0;
    for (const child of Array.from(el.children)) {
      if (!(child instanceof HTMLElement)) continue;
      const cTag = child.tagName;
      if (cTag === "SCRIPT" || cTag === "STYLE" || cTag === "LINK" || cTag === "META") continue;
      const cCs = window.getComputedStyle(child);
      if (cCs.display === "none" || cCs.visibility === "hidden") continue;
      const cRect = child.getBoundingClientRect();
      const childH =
        Math.max(child.scrollHeight, Math.ceil(cRect.height)) +
        collectInnerScrollDelta(child, 1);
      if (childH > maxChildNeeded) maxChildNeeded = childH;
    }

    const needed =
      maxChildNeeded > 0 ? Math.max(el.scrollHeight, maxChildNeeded + modalPad) : el.scrollHeight;
    if (needed > maxNeeded) {
      maxNeeded = needed;
    }
  }

  return Math.ceil(maxNeeded);
}

/**
 * Measures the right-edge horizontal inset (px) of a centered in-flow card container inside
 * `#elaina-sandbox-root` (ignoring fixed overlays, scripts, and styles), returning `0` when the
 * card spans full width or is left-aligned.
 */
function measureCardContentInsetRight(root: HTMLElement | null): number {
  if (!root || !root.isConnected || isSessionScriptHostMode || isFixedViewportAppActive) return 0;
  const winW = window.innerWidth;
  if (!Number.isFinite(winW) || winW <= 160) return 0;

  const isTransparentFullWidthWrapper = (el: HTMLElement, rect: DOMRect): boolean => {
    if (rect.width < winW - 24) return false;
    const cs = window.getComputedStyle(el);
    const bgTransparent =
      cs.backgroundColor === "transparent" || cs.backgroundColor === "rgba(0, 0, 0, 0)";
    const noBgImg = !cs.backgroundImage || cs.backgroundImage === "none";
    const noBorders =
      (Number.parseFloat(cs.borderLeftWidth) || 0) === 0 &&
      (Number.parseFloat(cs.borderRightWidth) || 0) === 0;
    const noShadow = !cs.boxShadow || cs.boxShadow === "none";
    return bgTransparent && noBgImg && noBorders && noShadow;
  };

  let container: HTMLElement = root;
  for (let depth = 0; depth < 3; depth += 1) {
    const visibleChildren: Array<{ el: HTMLElement; rect: DOMRect }> = [];
    for (const child of Array.from(container.children)) {
      if (!(child instanceof HTMLElement)) continue;
      const tag = child.tagName;
      if (
        tag === "SCRIPT" ||
        tag === "STYLE" ||
        tag === "LINK" ||
        tag === "META" ||
        tag === "TEMPLATE" ||
        tag === "NOSCRIPT"
      ) {
        continue;
      }
      if (
        child.getAttribute("data-elaina-error-banner") === "1" ||
        child.getAttribute(HYDRATE_STAGE_ATTR) === "1"
      ) {
        continue;
      }
      const cs = window.getComputedStyle(child);
      if (
        cs.display === "none" ||
        cs.visibility === "hidden" ||
        cs.position === "fixed" ||
        cs.position === "absolute" ||
        cs.pointerEvents === "none"
      ) {
        continue;
      }
      const opacity = Number.parseFloat(cs.opacity);
      if (Number.isFinite(opacity) && opacity < 0.05) continue;
      const rect = child.getBoundingClientRect();
      if (rect.width < 1 || rect.height < 1) continue;
      visibleChildren.push({ el: child, rect });
    }

    if (visibleChildren.length === 0) return 0;

    if (
      visibleChildren.length === 1 &&
      isTransparentFullWidthWrapper(visibleChildren[0].el, visibleChildren[0].rect)
    ) {
      container = visibleChildren[0].el;
      continue;
    }

    let minLeft = Infinity;
    let maxRight = -Infinity;
    for (const item of visibleChildren) {
      if (item.rect.left < minLeft) minLeft = item.rect.left;
      if (item.rect.right > maxRight) maxRight = item.rect.right;
    }
    const width = maxRight - minLeft;
    if (width > 120 && width < winW - 24 && minLeft > 8) {
      return Math.max(0, Math.round(winW - maxRight));
    }
    return 0;
  }

  return 0;
}

function reportHeight(rpc: SandboxRpcClient): void {
  try {
    const root = getLiveMountRoot();
    syncSandboxRootHorizontalOverflow(root);
    const rootRect = root ? root.getBoundingClientRect() : null;
    let rootRectH = rootRect ? Math.ceil(Math.max(rootRect.height, rootRect.bottom)) : 0;
    let rootScrollH = root ? root.scrollHeight : 0;
    let rootH = Math.max(rootRectH, rootScrollH);
    let bodyScrollH = document.body ? document.body.scrollHeight : 0;
    let baseInFlowH = Math.max(rootH, bodyScrollH);
    let h = baseInFlowH;

    let floatingShellH = 0;
    if (!isFixedViewportAppActive) {
      floatingShellH = measureFloatingFixedShellNeededHeight(
        root,
        baseInFlowH,
        activeResizeObserver,
      );
    }

    if (baseInFlowH < 48 && root) {
      if (hasFixedFullViewportRootApp(root)) {
        isFixedViewportAppActive = true;
        transientModalExpanded = false;
        ensureAutoHeightLayoutClamp(true);
        h = Math.max(h, activeStageVhPx);
      } else if (maybePromoteCollapsedPercentHeightRoot(root, rootH, floatingShellH > 0)) {
        const promotedRect = root.getBoundingClientRect();
        rootRectH = Math.ceil(Math.max(promotedRect.height, promotedRect.bottom));
        rootScrollH = root.scrollHeight;
        rootH = Math.max(rootRectH, rootScrollH);
        bodyScrollH = document.body ? document.body.scrollHeight : 0;
        baseInFlowH = Math.max(rootH, bodyScrollH);
        h = Math.max(baseInFlowH, activeStageVhPx);
      }
    } else if (isFixedViewportAppActive) {
      h = Math.max(h, activeStageVhPx);
    }

    if (!isFixedViewportAppActive) {
      const modalNeededH = measureTransientFixedModalNeededHeight(root);
      const baseWithFloating = Math.max(baseInFlowH, floatingShellH);
      if (modalNeededH > baseWithFloating) {
        transientModalExpanded = true;
        h = Math.min(Math.max(baseWithFloating, modalNeededH), activeStageVhPx);
      } else {
        transientModalExpanded = false;
        h = baseWithFloating;
      }
    }

    const nextHeight = Math.ceil(h);
    const contentInsetRight = measureCardContentInsetRight(root);
    if (
      nextHeight > 0 &&
      (nextHeight !== lastReportedHeight || contentInsetRight !== lastReportedContentInsetRight)
    ) {
      lastReportedHeight = nextHeight;
      lastReportedContentInsetRight = contentInsetRight;
      rpc.post({
        type: "elaina_iframe_height",
        height: nextHeight,
        contentInsetRight,
      });
    }
    if (nextHeight >= 24) {
      onContentHeightVisible?.(nextHeight);
    }
  } catch {
    // Ignore measurement errors during teardown
  }
}

/**
 * Neutralizes any Tauri globals injected by WebView2's document-created script into subframes.
 * Returns `true` ONLY if a live, non-neutralized Tauri IPC `invoke` handle remains callable
 * outside an isolated `elaina-sandbox` origin.
 */
function neutralizeTauriGlobals(): boolean {
  const win = window as unknown as Record<string, unknown>;
  for (const key of ["__TAURI__", "__TAURI_IPC__", "__TAURI_METADATA__"]) {
    if (key in win && win[key] !== undefined) {
      try {
        delete win[key];
      } catch {
        // ignore
      }
      if (win[key] !== undefined) {
        try {
          Object.defineProperty(win, key, {
            value: undefined,
            writable: false,
            configurable: false,
          });
        } catch {
          // ignore
        }
      }
    }
  }

  const internals = win.__TAURI_INTERNALS__ as Record<string, unknown> | undefined;
  if (!internals) return false;

  try {
    delete win.__TAURI_INTERNALS__;
    if (win.__TAURI_INTERNALS__ === undefined) return false;
  } catch {
    // Non-configurable stub from WebView2 init script; neutralize its methods instead.
  }

  const blockedFn = () => Promise.reject(new Error("Tauri IPC is blocked inside elaina-sandbox"));
  let invokeNeutralized = false;
  if (typeof internals === "object" && internals !== null) {
    for (const fnKey of ["invoke", "transformCallback", "convertFileSrc", "postMessage"]) {
      if (fnKey in internals) {
        try {
          internals[fnKey] = blockedFn;
          if (fnKey === "invoke") invokeNeutralized = true;
        } catch {
          try {
            Object.defineProperty(internals, fnKey, {
              value: blockedFn,
              writable: false,
              configurable: false,
            });
            if (fnKey === "invoke") invokeNeutralized = true;
          } catch {
            // Protected by Tauri v2 Rust origin ACL on distinct sandbox origin
          }
        }
      }
    }
  }

  const isIsolatedOrigin =
    window.location.hostname === "elaina-sandbox.localhost" ||
    window.location.protocol === "elaina-sandbox:";
  return !invokeNeutralized && !isIsolatedOrigin && typeof internals?.invoke === "function";
}

export interface VirtualParentDomShimResult {
  virtualParentDoc: Document;
  virtualParentWindow: Record<PropertyKey, unknown>;
  consumeVirtualComposer: () => string;
}

/**
 * Builds the sandbox-local `virtualParentDoc` + `virtualParentWindow` shims over the iframe's
 * real `Document` and `Window`. Legacy SillyTavern card scripts that touch `window.parent.document`
 * / `parent.document` / `top.document` get full `Document` APIs (`createElement`, `createTextNode`,
 * `createDocumentFragment`, `createTreeWalker`, `head`, `body`, `documentElement`, `styleSheets`,
 * `addEventListener`, etc.) while keeping virtual `#send_textarea` / `#send_but` composer routing
 * and `querySelectorAll('iframe')` isolation without ever touching the cross-origin host DOM.
 */
export function createVirtualParentDomShim(
  targetDoc: Document,
  targetWin: Window,
  rpc: Pick<SandboxRpcClient, "post">,
): VirtualParentDomShimResult {
  const textarea = targetDoc.createElement("textarea");
  textarea.id = "send_textarea";
  const sendButton = targetDoc.createElement("button");
  sendButton.id = "send_but";

  let setInputTimer: number | null = null;
  let lastDraft = "";

  const clearPendingInputTimer = () => {
    if (setInputTimer !== null) {
      targetWin.clearTimeout(setInputTimer);
      setInputTimer = null;
    }
  };

  const scheduleSetInput = () => {
    lastDraft = textarea.value || "";
    clearPendingInputTimer();
    setInputTimer = targetWin.setTimeout(() => {
      setInputTimer = null;
      const text = textarea.value.trim();
      if (text) {
        rpc.post({ type: "elaina_th_trigger_slash", command: `/setinput ${text}` });
      }
    }, 100);
  };

  textarea.addEventListener("input", scheduleSetInput);
  textarea.addEventListener("change", scheduleSetInput);

  sendButton.addEventListener("click", () => {
    clearPendingInputTimer();
    const text = (textarea.value || lastDraft).trim();
    textarea.value = "";
    lastDraft = "";
    if (text) {
      rpc.post({ type: "elaina_th_trigger_slash", command: `/send ${text}` });
    } else {
      rpc.post({ type: "elaina_th_trigger_slash", command: "/trigger" });
    }
  });

  const consumeVirtualComposer = () => {
    clearPendingInputTimer();
    const text = (textarea.value || lastDraft).trim();
    textarea.value = "";
    lastDraft = "";
    return text;
  };

  const virtualParentDocOverrides = {
    getElementById(id: string) {
      if (id === "send_textarea") return textarea;
      if (id === "send_but") return sendButton;
      return targetDoc.getElementById(id);
    },
    querySelector(sel: string) {
      const trimmed = typeof sel === "string" ? sel.trim() : "";
      if (trimmed === "#send_textarea" || trimmed === "textarea#send_textarea") return textarea;
      if (
        trimmed === "#send_but" ||
        trimmed === "#send_but_sheld" ||
        trimmed === "button#send_but"
      ) {
        return sendButton;
      }
      return targetDoc.querySelector(sel);
    },
    querySelectorAll(sel: string) {
      const trimmed = typeof sel === "string" ? sel.trim() : "";
      if (trimmed === "#send_textarea" || trimmed === "textarea#send_textarea") return [textarea];
      if (
        trimmed === "#send_but" ||
        trimmed === "#send_but_sheld" ||
        trimmed === "button#send_but"
      ) {
        return [sendButton];
      }
      if (/\biframe\b/i.test(trimmed)) return [];
      try {
        return targetDoc.querySelectorAll(sel);
      } catch {
        return [];
      }
    },
  };

  const boundDocMethods = new Map<
    PropertyKey,
    { orig: (...args: unknown[]) => unknown; bound: (...args: unknown[]) => unknown }
  >();
  let virtualParentWindow!: Record<PropertyKey, unknown>;

  const virtualParentDoc = new Proxy(targetDoc, {
    get(target, prop) {
      if (prop === "defaultView") return virtualParentWindow;
      if (prop === "getElementById") return virtualParentDocOverrides.getElementById;
      if (prop === "querySelector") return virtualParentDocOverrides.querySelector;
      if (prop === "querySelectorAll") return virtualParentDocOverrides.querySelectorAll;
      const val = Reflect.get(target, prop, target);
      if (typeof val === "function") {
        const origFn = val as (...args: unknown[]) => unknown;
        const cached = boundDocMethods.get(prop);
        if (cached && cached.orig === origFn) return cached.bound;
        const bound = function (this: unknown, ...args: unknown[]) {
          const unwrapped = args.map((a) => (a === virtualParentDoc ? target : a));
          return origFn.apply(target, unwrapped);
        };
        boundDocMethods.set(prop, { orig: origFn, bound });
        return bound;
      }
      return val;
    },
    set(target, prop, value) {
      return Reflect.set(target, prop, value, target);
    },
    has(target, prop) {
      return (
        prop === "defaultView" ||
        prop === "getElementById" ||
        prop === "querySelector" ||
        prop === "querySelectorAll" ||
        Reflect.has(target, prop)
      );
    },
  });

  const dispatchEventShim = (ev: Event) => {
    const ok = targetWin.dispatchEvent(ev);
    const CustomEventCtor = (targetWin as unknown as { CustomEvent?: typeof CustomEvent })
      .CustomEvent;
    if (
      CustomEventCtor &&
      ev instanceof CustomEventCtor &&
      ev.type &&
      !(ev as unknown as { __elainaRelayed?: boolean }).__elainaRelayed
    ) {
      try {
        const detail = ev.detail !== undefined ? JSON.parse(JSON.stringify(ev.detail)) : undefined;
        rpc.post({
          type: "elaina_sandbox_custom_event",
          eventName: ev.type,
          payload: detail,
          args: detail !== undefined ? [detail] : [],
        });
      } catch {
        // ignore non-serializable CustomEvent detail
      }
    }
    return ok;
  };

  const postMessageShim = (...args: unknown[]) => {
    try {
      const target = targetWin.parent as unknown as {
        postMessage?: (...a: unknown[]) => void;
      };
      target?.postMessage?.(...args);
    } catch {
      // ignore cross-origin postMessage restrictions
    }
  };

  // Use a plain `{}` Proxy target (not `targetWin`) so overriding non-configurable `window.document`
  // never violates ES Proxy invariants while delegating all other Window globals/APIs to `targetWin`.
  const boundWinMethods = new Map<
    PropertyKey,
    { orig: (...args: unknown[]) => unknown; bound: (...args: unknown[]) => unknown }
  >();
  const winRecord = targetWin as unknown as Record<PropertyKey, unknown>;

  virtualParentWindow = new Proxy<Record<PropertyKey, unknown>>(
    {},
    {
      get(_target, prop) {
        if (prop === "document") return virtualParentDoc;
        if (
          prop === "window" ||
          prop === "self" ||
          prop === "parent" ||
          prop === "top" ||
          prop === "frames" ||
          prop === "globalThis"
        ) {
          return virtualParentWindow;
        }
        if (prop === "dispatchEvent") return dispatchEventShim;
        if (prop === "postMessage") return postMessageShim;
        if (prop === "name1") {
          const st = winRecord.SillyTavern as
            | { getContext?: () => { name1?: string } }
            | undefined;
          return st?.getContext?.()?.name1 ?? "";
        }
        const val = Reflect.get(targetWin, prop, targetWin);
        if (typeof val === "function" && !("prototype" in val)) {
          const origFn = val as (...args: unknown[]) => unknown;
          const cached = boundWinMethods.get(prop);
          if (cached && cached.orig === origFn) return cached.bound;
          const bound = origFn.bind(targetWin);
          boundWinMethods.set(prop, { orig: origFn, bound });
          return bound;
        }
        return val;
      },
      set(_target, prop, value) {
        if (prop === "name1") {
          const st = winRecord.SillyTavern as
            | { getContext?: () => { name1?: unknown } }
            | undefined;
          const ctx = st?.getContext?.();
          if (ctx) ctx.name1 = value;
          return true;
        }
        return Reflect.set(targetWin, prop, value, targetWin);
      },
      has(_target, prop) {
        if (
          prop === "document" ||
          prop === "window" ||
          prop === "self" ||
          prop === "parent" ||
          prop === "top" ||
          prop === "frames" ||
          prop === "globalThis" ||
          prop === "name1" ||
          prop === "dispatchEvent" ||
          prop === "postMessage"
        ) {
          return true;
        }
        return Reflect.has(targetWin, prop);
      },
      deleteProperty(_target, prop) {
        return Reflect.deleteProperty(targetWin, prop);
      },
    },
  );

  return {
    virtualParentDoc,
    virtualParentWindow,
    consumeVirtualComposer,
  };
}

function installVirtualParentDomShim(rpc: SandboxRpcClient): void {
  const win = window as unknown as Record<string, unknown>;
  if (win.__elainaVirtualParentDoc) return;

  const { virtualParentDoc, virtualParentWindow, consumeVirtualComposer } =
    createVirtualParentDomShim(document, window, rpc);
  win.__elainaConsumeVirtualComposer = consumeVirtualComposer;
  win.__elainaVirtualParentDoc = virtualParentDoc;
  win.__elainaVirtualParentWindow = virtualParentWindow;
}

const NON_METHOD_KEYWORDS = new Set([
  "if",
  "while",
  "for",
  "with",
  "switch",
  "return",
  "throw",
  "await",
  "yield",
  "typeof",
  "delete",
  "void",
  "new",
  "in",
  "of",
  "instanceof",
  "case",
  "else",
  "do",
  "try",
]);

function splitTopLevelCommas(src: string): string[] {
  const parts: string[] = [];
  let depthParen = 0;
  let depthBrace = 0;
  let depthBracket = 0;
  let start = 0;
  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i];
    if (ch === "(") depthParen += 1;
    else if (ch === ")" && depthParen > 0) depthParen -= 1;
    else if (ch === "{") depthBrace += 1;
    else if (ch === "}" && depthBrace > 0) depthBrace -= 1;
    else if (ch === "[") depthBracket += 1;
    else if (ch === "]" && depthBracket > 0) depthBracket -= 1;
    else if (ch === "," && depthParen === 0 && depthBrace === 0 && depthBracket === 0) {
      parts.push(src.slice(start, i));
      start = i + 1;
    }
  }
  parts.push(src.slice(start));
  return parts;
}

function stripTopLevelDefaultInitializer(segment: string): string {
  let depthParen = 0;
  let depthBrace = 0;
  let depthBracket = 0;
  for (let i = 0; i < segment.length; i += 1) {
    const ch = segment[i];
    if (ch === "(") depthParen += 1;
    else if (ch === ")" && depthParen > 0) depthParen -= 1;
    else if (ch === "{") depthBrace += 1;
    else if (ch === "}" && depthBrace > 0) depthBrace -= 1;
    else if (ch === "[") depthBracket += 1;
    else if (ch === "]" && depthBracket > 0) depthBracket -= 1;
    else if (
      ch === "=" &&
      depthParen === 0 &&
      depthBrace === 0 &&
      depthBracket === 0 &&
      segment[i + 1] !== "=" &&
      segment[i + 1] !== ">" &&
      segment[i - 1] !== "=" &&
      segment[i - 1] !== "!" &&
      segment[i - 1] !== "<" &&
      segment[i - 1] !== ">"
    ) {
      return segment.slice(0, i);
    }
  }
  return segment;
}

function findTopLevelColon(segment: string): number {
  let depthParen = 0;
  let depthBrace = 0;
  let depthBracket = 0;
  for (let i = 0; i < segment.length; i += 1) {
    const ch = segment[i];
    if (ch === "(") depthParen += 1;
    else if (ch === ")" && depthParen > 0) depthParen -= 1;
    else if (ch === "{") depthBrace += 1;
    else if (ch === "}" && depthBrace > 0) depthBrace -= 1;
    else if (ch === "[") depthBracket += 1;
    else if (ch === "]" && depthBracket > 0) depthBracket -= 1;
    else if (ch === ":" && depthParen === 0 && depthBrace === 0 && depthBracket === 0) {
      return i;
    }
  }
  return -1;
}

/**
 * Checks whether a JS binding pattern (identifier, rest, default, object/array destructuring)
 * declares `ident` as a local variable/parameter binding.
 */
function bindingPatternDeclaresIdent(pattern: string, ident: string): boolean {
  let trimmed = stripTopLevelDefaultInitializer(pattern).trim();
  if (!trimmed) return false;
  if (trimmed.startsWith("...")) {
    trimmed = trimmed.slice(3).trim();
  }
  if (trimmed === ident) return true;
  if (trimmed.startsWith("{") && trimmed.endsWith("}")) {
    const inner = trimmed.slice(1, -1);
    for (const entry of splitTopLevelCommas(inner)) {
      const cleaned = entry.trim();
      if (!cleaned) continue;
      if (cleaned.startsWith("...")) {
        if (bindingPatternDeclaresIdent(cleaned.slice(3), ident)) return true;
        continue;
      }
      const colonIdx = findTopLevelColon(cleaned);
      if (colonIdx !== -1) {
        if (bindingPatternDeclaresIdent(cleaned.slice(colonIdx + 1), ident)) return true;
      } else if (bindingPatternDeclaresIdent(cleaned, ident)) {
        return true;
      }
    }
    return false;
  }
  if (trimmed.startsWith("[") && trimmed.endsWith("]")) {
    const inner = trimmed.slice(1, -1);
    for (const elem of splitTopLevelCommas(inner)) {
      if (bindingPatternDeclaresIdent(elem, ident)) return true;
    }
    return false;
  }
  return false;
}

function findMatchingDelimiter(src: string, openIdx: number, openCh: string, closeCh: string): number {
  let depth = 0;
  for (let i = openIdx; i < src.length; i += 1) {
    const ch = src[i];
    if (ch === openCh) depth += 1;
    else if (ch === closeCh) {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

/**
 * Detects whether `ident` (`parent` or `top`) is locally bound anywhere in masked JS source
 * (declarations, destructuring, function/method/arrow parameters, or `catch` clauses).
 */
function hasLocalIdentifierBinding(maskedWithoutComments: string, ident: string): boolean {
  if (!new RegExp(`(?<![.\\w$])${ident}\\b`).test(maskedWithoutComments)) return false;

  // 1. Direct variable / function / class declarations.
  if (new RegExp(`\\b(?:const|let|var|function(?:\\s*\\*)?|class)\\s+${ident}\\b`).test(maskedWithoutComments)) {
    return true;
  }

  // 2. Single-argument arrow function parameter: `parent => ...`
  if (new RegExp(`(?<![.\\w$])${ident}\\s*=>`).test(maskedWithoutComments)) {
    return true;
  }

  // 3. Variable declarator lists (handles destructuring `const { parent } = ...`, `let [parent] = ...`,
  //    and multi-declarator `var a = 1, parent = el;`).
  const declRe = /\b(?:const|let|var)\b/g;
  let declMatch: RegExpExecArray | null;
  while ((declMatch = declRe.exec(maskedWithoutComments)) !== null) {
    let i = declMatch.index + declMatch[0].length;
    const len = maskedWithoutComments.length;
    while (i < len) {
      while (i < len && /\s/.test(maskedWithoutComments[i])) i += 1;
      if (i >= len || maskedWithoutComments[i] === ";" || maskedWithoutComments[i] === "}") break;

      const start = i;
      const ch = maskedWithoutComments[i];
      if (ch === "{" || ch === "[") {
        const closeIdx = findMatchingDelimiter(maskedWithoutComments, i, ch, ch === "{" ? "}" : "]");
        if (closeIdx === -1) break;
        const lhs = maskedWithoutComments.slice(start, closeIdx + 1);
        if (bindingPatternDeclaresIdent(lhs, ident)) return true;
        i = closeIdx + 1;
      } else if (/[A-Za-z_$]/.test(ch)) {
        let j = i + 1;
        while (j < len && /[\w$]/.test(maskedWithoutComments[j])) j += 1;
        const name = maskedWithoutComments.slice(i, j);
        if (name === ident) return true;
        i = j;
      } else {
        break;
      }

      // Advance past optional `= initializer` (or `in`/`of` in for-loops) to next `,` or statement end.
      let dp = 0;
      let db = 0;
      let dk = 0;
      let foundComma = false;
      while (i < len) {
        const c = maskedWithoutComments[i];
        if (c === "(") dp += 1;
        else if (c === ")") {
          if (dp === 0) break;
          dp -= 1;
        } else if (c === "{") db += 1;
        else if (c === "}") {
          if (db === 0) break;
          db -= 1;
        } else if (c === "[") dk += 1;
        else if (c === "]") {
          if (dk === 0) break;
          dk -= 1;
        } else if (dp === 0 && db === 0 && dk === 0) {
          if (c === ",") {
            i += 1;
            foundComma = true;
            break;
          }
          if (c === ";" || c === "\n" || c === "\r") {
            break;
          }
        }
        i += 1;
      }
      if (!foundComma) break;
    }
  }

  // 4. Function / method / arrow / catch parameter lists `(...)`.
  const len = maskedWithoutComments.length;
  for (let i = 0; i < len; i += 1) {
    if (maskedWithoutComments[i] !== "(") continue;
    const closeIdx = findMatchingDelimiter(maskedWithoutComments, i, "(", ")");
    if (closeIdx === -1) continue;
    const paramsStr = maskedWithoutComments.slice(i + 1, closeIdx);
    if (!paramsStr.includes(ident)) continue;

    // Inspect token immediately after `)`.
    let after = closeIdx + 1;
    while (after < len && /\s/.test(maskedWithoutComments[after])) after += 1;
    const followedByArrow = maskedWithoutComments.slice(after, after + 2) === "=>";
    const followedByBrace = maskedWithoutComments[after] === "{";

    if (!followedByArrow && !followedByBrace) continue;

    let isParamList = followedByArrow;
    if (!isParamList && followedByBrace) {
      // Inspect token immediately before `(` to distinguish `function/method/catch(...) {`
      // from control statements like `if (parent) {` or `while (parent) {`.
      let beforeEnd = i - 1;
      while (beforeEnd >= 0 && /\s/.test(maskedWithoutComments[beforeEnd])) beforeEnd -= 1;
      if (beforeEnd >= 0 && maskedWithoutComments[beforeEnd] === "*") {
        // Generator function `function*(...) {` or generator method `*m(...) {`
        isParamList = true;
      } else if (beforeEnd >= 0 && /[\w$]/.test(maskedWithoutComments[beforeEnd])) {
        let beforeStart = beforeEnd;
        while (beforeStart > 0 && /[\w$]/.test(maskedWithoutComments[beforeStart - 1])) {
          beforeStart -= 1;
        }
        const prevIdent = maskedWithoutComments.slice(beforeStart, beforeEnd + 1);
        isParamList = prevIdent === "catch" || prevIdent === "function" || !NON_METHOD_KEYWORDS.has(prevIdent);
      }
    }

    if (!isParamList) continue;
    for (const param of splitTopLevelCommas(paramsStr)) {
      if (bindingPatternDeclaresIdent(param, ident)) return true;
    }
  }

  return false;
}

const VIRTUAL_PARENT_WINDOW_PROP_ALLOWLIST =
  "(?:document|window|self|parent|top|SillyTavern|TavernHelper|Mvu|jQuery|\\$|_|z|toastr|EjsTemplate|triggerSlash|getAllVariables|getVariables|localStorage|sessionStorage|innerWidth|innerHeight|outerWidth|outerHeight|devicePixelRatio|scrollX|scrollY|visualViewport|getComputedStyle|matchMedia|addEventListener|removeEventListener|dispatchEvent|requestAnimationFrame|cancelAnimationFrame|setTimeout|clearTimeout|setInterval|clearInterval|confirm|location|navigator|screen|name1|HTMLTextAreaElement|HTMLInputElement|HTMLDialogElement|Event|MouseEvent|KeyboardEvent|CustomEvent|MutationObserver|ResizeObserver|BroadcastChannel|indexedDB|URL|crypto|Audio|Node|Element|HTMLElement|Document)";

const BARE_PARENT_ALLOWLIST_RE = new RegExp(
  `(?<![.\\w$])parent(?=\\s*\\??\\.\\s*${VIRTUAL_PARENT_WINDOW_PROP_ALLOWLIST}\\b)`,
  "g",
);

const BARE_TOP_ALLOWLIST_RE = new RegExp(
  `(?<![.\\w$])top(?=\\s*\\??\\.\\s*${VIRTUAL_PARENT_WINDOW_PROP_ALLOWLIST}\\b)`,
  "g",
);

export function rewriteLegacyParentDomScript(source: string): string {
  if (!source) return source;
  // Fast path: skip lexing when neither `parent` nor `top` appears anywhere in the script.
  if (!/(?<![\w$])(?:parent|top)\b/.test(source)) return source;

  // Mask strings, template text chunks, regex literals, and comments so literals & comments
  // are restored verbatim and never mutated.
  const { masked, commentPlaceholderRe, restore } = maskJsLiteralsAndComments(source);
  const codeForBindingCheck = masked.replace(commentPlaceholderRe, " ");
  if (!/(?<![\w$])(?:parent|top)\b/.test(codeForBindingCheck)) return source;

  // Always rewrite explicit `window.parent` / `window.top` / `self.parent` / `self.top` /
  // `globalThis.parent` / `globalThis.top` (except `.postMessage`) outside literals/comments.
  let out = masked
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\??\.document\b/g,
      "window.__elainaVirtualParentDoc",
    )
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\??\.SillyTavern\b/g,
      "window.SillyTavern",
    )
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\??\.HTMLTextAreaElement\b/g,
      "window.HTMLTextAreaElement",
    )
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\??\.Event\b/g,
      "window.Event",
    )
    .replace(
      /(?<![.\w$])(?:window|self|globalThis)\??\.(?:parent|top)\b(?!\s*\??\.\s*postMessage\b)/g,
      "window.__elainaVirtualParentWindow",
    );

  // For bare `parent` (only when NOT locally bound as a var/let/const/param/catch/destructuring):
  // rewrite ONLY `parent.<allowlistedWindowProp>` and non-parameter boolean/comparison checks
  // like `(parent && parent.window)` or `parent !== window` — never DOM methods (`parent.appendChild`)
  // and never parameter lists (`, parent)`).
  if (!hasLocalIdentifierBinding(codeForBindingCheck, "parent")) {
    out = out
      .replace(/(?<![.\w$])parent\??\.document\b/g, "window.__elainaVirtualParentDoc")
      .replace(/(?<![.\w$])parent\??\.SillyTavern\b/g, "window.SillyTavern")
      .replace(/(?<![.\w$])parent\??\.HTMLTextAreaElement\b/g, "window.HTMLTextAreaElement")
      .replace(/(?<![.\w$])parent\??\.Event\b/g, "window.Event")
      .replace(BARE_PARENT_ALLOWLIST_RE, "window.__elainaVirtualParentWindow")
      .replace(
        /(?<![.\w$])parent\b(?=\s*(?:&&|\|\||===|!==|==|!=|\?(?!\.)))/g,
        "window.__elainaVirtualParentWindow",
      )
      .replace(
        /((?:===|!==|==|!=)\s*)parent\b(?!\s*(?:\??\.|:))/g,
        "$1window.__elainaVirtualParentWindow",
      );
  }

  if (!hasLocalIdentifierBinding(codeForBindingCheck, "top")) {
    out = out
      .replace(/(?<![.\w$])top\??\.document\b/g, "window.__elainaVirtualParentDoc")
      .replace(/(?<![.\w$])top\??\.SillyTavern\b/g, "window.SillyTavern")
      .replace(/(?<![.\w$])top\??\.HTMLTextAreaElement\b/g, "window.HTMLTextAreaElement")
      .replace(/(?<![.\w$])top\??\.Event\b/g, "window.Event")
      .replace(BARE_TOP_ALLOWLIST_RE, "window.__elainaVirtualParentWindow");
  }

  return restore(out);
}

function renderLoadError(
  targetEl: Element,
  url: string,
  detail: string,
  rpc: SandboxRpcClient,
): void {
  const esc = (s: string) => s.replace(/</g, "&lt;").replace(/>/g, "&gt;");
  targetEl.innerHTML =
    '<div style="margin:10px;padding:12px 14px;border:1px solid rgba(180,120,76,0.55);border-radius:8px;background:#FBF4E7;color:#6E3822;font-size:12.5px;line-height:1.6;">' +
    '<div style="font-weight:600;margin-bottom:4px;">▲ 远程卡内前端未能加载</div>' +
    `<div style="font-size:11.5px;opacity:0.88;word-break:break-all;">来源：${esc(url)}</div>` +
    `<div style="font-size:11.5px;opacity:0.82;margin-top:4px;">原因：${esc(detail || "网络受限或远端资源不可达")}</div>` +
    "</div>";
  reportHeight(rpc);
}

const EXECUTABLE_JS_SCRIPT_TYPES = new Set([
  "text/javascript",
  "application/javascript",
  "application/ecmascript",
  "text/ecmascript",
  "application/x-javascript",
  "text/x-javascript",
  "text/x-ecmascript",
  "text/jscript",
  "text/livescript",
  "text/javascript1.0",
  "text/javascript1.1",
  "text/javascript1.2",
  "text/javascript1.3",
  "text/javascript1.4",
  "text/javascript1.5",
  "module",
]);

function isExecutableScriptElement(scriptEl: HTMLScriptElement): boolean {
  const rawType = (scriptEl.getAttribute("type") || "").trim().toLowerCase();
  if (!rawType) return true;
  const mime = rawType.split(";")[0].trim();
  return EXECUTABLE_JS_SCRIPT_TYPES.has(mime);
}

const HOST_REGEX_PREFIX_KEYWORDS = new Set([
  "return",
  "case",
  "throw",
  "delete",
  "void",
  "typeof",
  "yield",
  "await",
  "in",
  "instanceof",
  "of",
  "new",
  "else",
  "do",
  "export",
  "default",
]);
const HOST_CONTROL_PAREN_KEYWORDS = new Set(["if", "while", "for", "with"]);

interface MaskedJsResult {
  masked: string;
  tokens: string[];
  prefix: string;
  commentPlaceholderRe: RegExp;
  restore: (text: string) => string;
}

/**
 * Lexes JS comments, string literals, template literal static chunks, and regex literals.
 * In `mask` mode, replaces each literal/comment with a collision-free placeholder and returns
 * a verbatim `restore` function; in `strip` mode, replaces them with neutral tokens (`""`/spaces)
 * for syntax inspection such as `hasTopLevelEsmSyntax`.
 */
function scanJsCommentsStringsAndRegex(source: string, mode: "strip"): string;
function scanJsCommentsStringsAndRegex(source: string, mode: "mask"): MaskedJsResult;
function scanJsCommentsStringsAndRegex(
  source: string,
  mode: "strip" | "mask",
): string | MaskedJsResult {
  const out: string[] = [];
  const tokens: string[] = [];
  let prefix = "__ELAINA_MSK_";
  if (mode === "mask") {
    while (source.includes(prefix)) {
      prefix += "_";
    }
  }
  const pushMaskedLiteral = (raw: string) => {
    const id = tokens.length;
    tokens.push(raw);
    out.push(`${prefix}${id}__`);
  };
  const pushMaskedComment = (raw: string) => {
    const id = tokens.length;
    tokens.push(raw);
    out.push(`/*${prefix}${id}__*/`);
  };

  const len = source.length;
  let i = 0;
  const templateBraceStack: number[] = [];
  const parenIsControlStack: boolean[] = [];
  let canStartRegex = true;
  let lastIdentWasControl = false;

  const scanTemplateChunk = (scanFrom: number, chunkStart: number): number => {
    let j = scanFrom;
    while (j < len) {
      const ch = source[j];
      if (ch === "\\") {
        j += 2;
        continue;
      }
      if (ch === "`") {
        if (mode === "mask") {
          pushMaskedLiteral(source.slice(chunkStart, j + 1));
        } else {
          out.push('""');
        }
        canStartRegex = false;
        lastIdentWasControl = false;
        return j + 1;
      }
      if (ch === "$" && j + 1 < len && source[j + 1] === "{") {
        if (mode === "mask") {
          pushMaskedLiteral(source.slice(chunkStart, j));
        }
        out.push("${");
        templateBraceStack.push(0);
        canStartRegex = true;
        lastIdentWasControl = false;
        return j + 2;
      }
      j += 1;
    }
    if (mode === "mask") {
      pushMaskedLiteral(source.slice(chunkStart, len));
    } else {
      out.push('""');
    }
    canStartRegex = false;
    lastIdentWasControl = false;
    return len;
  };

  while (i < len) {
    const ch = source[i];
    const next = i + 1 < len ? source[i + 1] : "";

    if (ch === "/" && next === "/") {
      let j = i + 2;
      while (j < len && source[j] !== "\n" && source[j] !== "\r") j += 1;
      if (mode === "mask") {
        pushMaskedComment(source.slice(i, j));
      } else {
        out.push(" ");
      }
      i = j;
      continue;
    }
    if (ch === "/" && next === "*") {
      let j = i + 2;
      let hadNewline = false;
      while (j + 1 < len && !(source[j] === "*" && source[j + 1] === "/")) {
        if (source[j] === "\n") hadNewline = true;
        j += 1;
      }
      j = j + 1 < len ? j + 2 : len;
      if (mode === "mask") {
        pushMaskedComment(source.slice(i, j));
      } else {
        out.push(hadNewline ? "\n" : " ");
      }
      i = j;
      continue;
    }
    if (ch === "/" && canStartRegex) {
      let j = i + 1;
      let inCharClass = false;
      let closed = false;
      while (j < len) {
        const c = source[j];
        if (c === "\\") {
          if (j + 1 >= len || source[j + 1] === "\n" || source[j + 1] === "\r") break;
          j += 2;
          continue;
        }
        if (c === "\n" || c === "\r") break;
        if (c === "[") {
          inCharClass = true;
          j += 1;
          continue;
        }
        if (c === "]") {
          inCharClass = false;
          j += 1;
          continue;
        }
        if (c === "/" && !inCharClass) {
          j += 1;
          while (j < len && /[A-Za-z]/.test(source[j])) j += 1;
          closed = true;
          break;
        }
        j += 1;
      }
      if (closed) {
        if (mode === "mask") {
          pushMaskedLiteral(source.slice(i, j));
        } else {
          out.push('""');
        }
        canStartRegex = false;
        lastIdentWasControl = false;
        i = j;
        continue;
      }
    }
    if (ch === "'" || ch === '"') {
      const quote = ch;
      let j = i + 1;
      while (j < len) {
        if (source[j] === "\\") {
          if (source[j + 1] === "\r" && source[j + 2] === "\n") {
            j += 3;
          } else {
            j += 2;
          }
          continue;
        }
        if (source[j] === quote || source[j] === "\n") {
          if (source[j] === quote) j += 1;
          break;
        }
        j += 1;
      }
      if (mode === "mask") {
        pushMaskedLiteral(source.slice(i, j));
      } else {
        out.push('""');
      }
      canStartRegex = false;
      lastIdentWasControl = false;
      i = j;
      continue;
    }
    if (ch === "`") {
      i = scanTemplateChunk(i + 1, i);
      continue;
    }
    if (templateBraceStack.length > 0) {
      if (ch === "{") {
        templateBraceStack[templateBraceStack.length - 1] += 1;
        out.push(ch);
        canStartRegex = true;
        lastIdentWasControl = false;
        i += 1;
        continue;
      }
      if (ch === "}") {
        const depth = templateBraceStack[templateBraceStack.length - 1];
        if (depth === 0) {
          templateBraceStack.pop();
          out.push("}");
          i = scanTemplateChunk(i + 1, i + 1);
          continue;
        }
        templateBraceStack[templateBraceStack.length - 1] = depth - 1;
        out.push(ch);
        canStartRegex = true;
        lastIdentWasControl = false;
        i += 1;
        continue;
      }
    }

    if (/[A-Za-z_$]/.test(ch)) {
      let j = i + 1;
      while (j < len && /[\w$]/.test(source[j])) j += 1;
      const ident = source.slice(i, j);
      out.push(ident);
      lastIdentWasControl = HOST_CONTROL_PAREN_KEYWORDS.has(ident);
      canStartRegex = HOST_REGEX_PREFIX_KEYWORDS.has(ident);
      i = j;
      continue;
    }
    if (/[0-9]/.test(ch)) {
      let j = i + 1;
      while (j < len && /[\w.]/.test(source[j])) j += 1;
      out.push(source.slice(i, j));
      canStartRegex = false;
      lastIdentWasControl = false;
      i = j;
      continue;
    }
    if (ch === "(") {
      parenIsControlStack.push(lastIdentWasControl);
      lastIdentWasControl = false;
      canStartRegex = true;
    } else if (ch === ")") {
      canStartRegex = parenIsControlStack.pop() ?? false;
      lastIdentWasControl = false;
    } else if (ch === "]") {
      canStartRegex = false;
      lastIdentWasControl = false;
    } else if (ch === "+" && next === "+") {
      out.push("++");
      lastIdentWasControl = false;
      i += 2;
      continue;
    } else if (ch === "-" && next === "-") {
      out.push("--");
      lastIdentWasControl = false;
      i += 2;
      continue;
    } else if (!/\s/.test(ch)) {
      canStartRegex = true;
      lastIdentWasControl = false;
    }

    out.push(ch);
    i += 1;
  }

  const joined = out.join("");
  if (mode === "strip") return joined;
  const commentPlaceholderRe = new RegExp(`/\\*${prefix}(\\d+)__\\*/`, "g");
  const restoreRe = new RegExp(`/\\*${prefix}(\\d+)__\\*/|${prefix}(\\d+)__`, "g");
  return {
    masked: joined,
    tokens,
    prefix,
    commentPlaceholderRe,
    restore: (text: string) =>
      text.replace(restoreRe, (_m, cmtIdx?: string, litIdx?: string) => {
        const idx = Number(cmtIdx ?? litIdx);
        return tokens[idx] ?? "";
      }),
  };
}

function maskJsLiteralsAndComments(source: string): MaskedJsResult {
  return scanJsCommentsStringsAndRegex(source, "mask");
}

function stripJsCommentsStringsAndRegex(source: string): string {
  return scanJsCommentsStringsAndRegex(source, "strip");
}

export function hasTopLevelEsmSyntax(source: string): boolean {
  if (!source) return false;
  const stripped = stripJsCommentsStringsAndRegex(source);
  return (
    /(?:^|[\r\n;}])[ \t]*import(?:\s*(?:\{|\*|['"])|\s+[A-Za-z_$])/.test(stripped) ||
    /(?:^|[\r\n;}])[ \t]*export(?:\s*(?:\{|\*)|\s+(?:default|const|let|var|async\s+function|function|class)\b)/.test(
      stripped,
    )
  );
}

// ── Offline ESM Module Shims & Static Module Rewriter ──

const RE_ST_EXTENSIONS_JS = /(?:^|\/)scripts\/extensions\.js(?:[?#]|$)/i;
const RE_ST_SCRIPT_JS = /(?:^|\/)script\.js(?:[?#]|$)/i;
const RE_MVU_MODULE = /(?:MagVarUpdate|mvu[_-]?zod|MVU-offline|mvu[_-]?bundle)/i;
const RE_PINIA_MODULE = /(?:^|\/)pinia(?:@[^/]+)?(?:\/|$|\+|#|\?)/i;
const RE_ASYNC_WAIT_UNTIL_MODULE = /(?:^|\/)async-wait-until(?:@[^/]+)?(?:\/|$|\+|#|\?)/i;
const RE_VUE_MODULE =
  /(?:^|\/)vue(?:@[^/]+)?(?:\/\+esm|\/index\.js|\/dist\/[^/?#]+)?(?:[?#]|$)/i;
const RE_ZOD_V4_CORE_MODULE = /(?:^|\/)zod(?:@[^/]+)?\/v4\/core(?:\/|$|\+|#|\?)/i;
const RE_ZOD_MODULE = /(?:^|\/)zod(?:@[^/]+)?(?:\/v4)?(?:\/\+esm)?(?:\/|$|\+|#|\?)/i;
const RE_KLONA_MODULE = /(?:^|\/)klona(?:@[^/]+)?(?:\/(?:full|lite|json))?(?:\/|$|\+|#|\?)/i;
const RE_BIRPC_MODULE = /(?:^|\/)birpc(?:@[^/]+)?(?:\/|$|\+|#|\?)/i;

export function isOfflineShimmableModuleSpecifier(rawSpecifier: string): boolean {
  const raw = String(rawSpecifier || "").trim();
  if (!raw) return false;
  return (
    RE_ST_EXTENSIONS_JS.test(raw) ||
    RE_ST_SCRIPT_JS.test(raw) ||
    RE_MVU_MODULE.test(raw) ||
    RE_PINIA_MODULE.test(raw) ||
    RE_ASYNC_WAIT_UNTIL_MODULE.test(raw) ||
    RE_VUE_MODULE.test(raw) ||
    RE_ZOD_V4_CORE_MODULE.test(raw) ||
    RE_ZOD_MODULE.test(raw) ||
    RE_KLONA_MODULE.test(raw) ||
    RE_BIRPC_MODULE.test(raw)
  );
}

function unquoteJsStringLiteral(lit: string): string {
  const trimmed = lit.trim();
  if (
    trimmed.length >= 2 &&
    ((trimmed[0] === "'" && trimmed[trimmed.length - 1] === "'") ||
      (trimmed[0] === '"' && trimmed[trimmed.length - 1] === '"') ||
      (trimmed[0] === "`" && trimmed[trimmed.length - 1] === "`"))
  ) {
    return trimmed.slice(1, -1);
  }
  return trimmed;
}

function convertModuleNamedSpecifiers(specBlock: string): string {
  return specBlock.replace(
    /([A-Za-z_$][\w$]*)\s+as\s+([A-Za-z_$][\w$]*)/g,
    "$1: $2",
  );
}

function escapeRegExpChars(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * Rewrites offline-shimmable static ES module `import` statements (and dynamic `import(...)`
 * expressions) inside inline or dynamically appended `<script type="module">` widgets into
 * `await window.__elainaSafeDynamicImport(...)` wrapped in an async IIFE so Vue/Pinia/Zod/
 * async-wait-until/klona and SillyTavern `/scripts/extensions.js` + `/script.js` widgets
 * execute cleanly offline without failing on jsDelivr `/+esm` root-relative re-exports.
 */
export function rewriteOfflineEsmModuleScript(source: string): {
  code: string;
  rewritten: boolean;
  wrappedInAsyncIife: boolean;
  needsVue: boolean;
} {
  if (!source || !source.includes("import")) {
    return { code: source, rewritten: false, wrappedInAsyncIife: false, needsVue: false };
  }

  const { masked, tokens, prefix, restore } = maskJsLiteralsAndComments(source);
  const escapedPrefix = escapeRegExpChars(prefix);
  const tokenIndexFromPlaceholder = (ph: string): number => {
    const m = ph.match(new RegExp(`^${escapedPrefix}(\\d+)__$`));
    return m ? Number(m[1]) : -1;
  };
  const specFromPlaceholder = (ph: string): string => {
    const idx = tokenIndexFromPlaceholder(ph);
    return idx >= 0 && idx < tokens.length ? unquoteJsStringLiteral(tokens[idx]) : "";
  };

  let hasShimmableStaticImport = false;
  let hasShimmableDynamicImport = false;
  let needsVue = false;

  const checkSpec = (rawSpec: string, isDynamic: boolean) => {
    if (!isOfflineShimmableModuleSpecifier(rawSpec)) return;
    if (isDynamic) hasShimmableDynamicImport = true;
    else hasShimmableStaticImport = true;
    if (RE_VUE_MODULE.test(rawSpec) || RE_PINIA_MODULE.test(rawSpec)) {
      needsVue = true;
    }
  };

  const SPEC_PH = `(${escapedPrefix}\\d+__)`;
  const CMT_PH = `/\\*${escapedPrefix}\\d+__\\*/`;
  const STMT_LEAD = `(?<=^|[\\r\\n;{}])((?:[ \\t]|${CMT_PH})*)`;

  // Detect static imports referencing offline-shimmable specifiers.
  const staticImportProbeRe = new RegExp(
    `${STMT_LEAD}import(?:\\s*${SPEC_PH}|[\\s\\S]*?from\\s*${SPEC_PH})`,
    "g",
  );
  let probe: RegExpExecArray | null;
  while ((probe = staticImportProbeRe.exec(masked)) !== null) {
    const ph = probe[2] || probe[3];
    if (ph) checkSpec(specFromPlaceholder(ph), false);
  }

  // Detect dynamic `import('...')` referencing offline-shimmable specifiers.
  const dynImportProbeRe = new RegExp(
    `(?<![.\\w$])import\\s*\\(\\s*${SPEC_PH}\\s*\\)`,
    "g",
  );
  while ((probe = dynImportProbeRe.exec(masked)) !== null) {
    if (probe[1]) checkSpec(specFromPlaceholder(probe[1]), true);
  }

  if (!hasShimmableStaticImport && !hasShimmableDynamicImport) {
    return { code: source, rewritten: false, wrappedInAsyncIife: false, needsVue: false };
  }

  // Dynamic-only offline import inside a classic script (no top-level static `import`/`export`):
  // rewrite `import(...)` in place so top-level declarations stay in their original scope.
  if (!hasShimmableStaticImport && !hasTopLevelEsmSyntax(source)) {
    const dynRewritten = masked.replace(
      /(?<![.\w$])import\s*\(/g,
      "window.__elainaSafeDynamicImport(",
    );
    return {
      code: restore(dynRewritten),
      rewritten: true,
      wrappedInAsyncIife: false,
      needsVue,
    };
  }

  let transformed = masked;
  let impSeq = 0;

  // 1. Default + named: `import def, { a, b as c } from 'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s+([A-Za-z_$][\\w$]*)\\s*,\\s*\\{([\\s\\S]*?)\\}\\s*from\\s*${SPEC_PH}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, defId: string, named: string, spec: string) => {
      const tmp = `__elainaMod_${impSeq++}`;
      const destruct = convertModuleNamedSpecifiers(named);
      return `${lead}const ${tmp} = await window.__elainaSafeDynamicImport(${spec}); const ${defId} = (${tmp} && "default" in ${tmp}) ? ${tmp}.default : ${tmp}; const {${destruct}} = ${tmp} || {};`;
    },
  );

  // 2. Default + namespace: `import def, * as ns from 'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s+([A-Za-z_$][\\w$]*)\\s*,\\s*\\*\\s*as\\s+([A-Za-z_$][\\w$]*)\\s+from\\s*${SPEC_PH}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, defId: string, nsId: string, spec: string) =>
      `${lead}const ${nsId} = await window.__elainaSafeDynamicImport(${spec}); const ${defId} = (${nsId} && "default" in ${nsId}) ? ${nsId}.default : ${nsId};`,
  );

  // 3. Namespace: `import * as ns from 'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s*\\*\\s*as\\s+([A-Za-z_$][\\w$]*)\\s+from\\s*${SPEC_PH}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, nsId: string, spec: string) =>
      `${lead}const ${nsId} = await window.__elainaSafeDynamicImport(${spec});`,
  );

  // 4. Named (handles multiline & minified `import{a as b}from'url';`)
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s*\\{([\\s\\S]*?)\\}\\s*from\\s*${SPEC_PH}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, named: string, spec: string) => {
      const destruct = convertModuleNamedSpecifiers(named);
      return `${lead}const {${destruct}} = (await window.__elainaSafeDynamicImport(${spec})) || {};`;
    },
  );

  // 5. Default only: `import Foo from 'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s+([A-Za-z_$][\\w$]*)\\s+from\\s*${SPEC_PH}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, defId: string, spec: string) => {
      const tmp = `__elainaMod_${impSeq++}`;
      return `${lead}const ${tmp} = await window.__elainaSafeDynamicImport(${spec}); const ${defId} = (${tmp} && "default" in ${tmp}) ? ${tmp}.default : ${tmp};`;
    },
  );

  // 6. Side-effect only: `import 'url';`
  transformed = transformed.replace(
    new RegExp(`${STMT_LEAD}import\\s*${SPEC_PH}[ \\t]*;?`, "g"),
    (_m, lead: string, spec: string) =>
      `${lead}await window.__elainaSafeDynamicImport(${spec});`,
  );

  // 7. Dynamic `import(...)` and `import.meta`
  transformed = transformed
    .replace(/(?<![.\w$])import\s*\.\s*meta\b/g, "({ url: window.location.href, env: {} })")
    .replace(/(?<![.\w$])import\s*\(/g, "window.__elainaSafeDynamicImport(");

  // 8. Strip top-level ESM `export` keywords so the rewritten async IIFE parses as classic JS
  transformed = transformed
    .replace(
      new RegExp(`${STMT_LEAD}export\\s*\\{[\\s\\S]*?\\}\\s*from\\s*${SPEC_PH}[ \\t]*;?`, "g"),
      (_m, lead: string, spec: string) =>
        `${lead}await window.__elainaSafeDynamicImport(${spec});`,
    )
    .replace(
      new RegExp(
        `${STMT_LEAD}export\\s*\\*(?:\\s*as\\s+[A-Za-z_$][\\w$]*\\s+|\\s*)from\\s*${SPEC_PH}[ \\t]*;?`,
        "g",
      ),
      (_m, lead: string, spec: string) =>
        `${lead}await window.__elainaSafeDynamicImport(${spec});`,
    )
    .replace(
      new RegExp(
        `${STMT_LEAD}export\\s+default(?:\\s+|(?=[{\\[('"\\+\\-!~\`]|${escapedPrefix}\\d+__))`,
        "g",
      ),
      (_m, lead: string) => `${lead}const __elainaDefaultExport_${impSeq++} = `,
    )
    .replace(
      new RegExp(
        `${STMT_LEAD}export\\s+(?=(?:async\\s+function|function|class|const|let|var)\\b)`,
        "g",
      ),
      "$1",
    )
    .replace(new RegExp(`${STMT_LEAD}export\\s*\\{[\\s\\S]*?\\}[ \\t]*;?`, "g"), "$1");

  const restoredBody = restore(transformed);
  const wrapped = `(async function () {\n"use strict";\n${restoredBody}\n})().catch(function (err) {\n  console.error("[elaina-sandbox module]", err);\n  if (typeof window.__elainaReportScriptError === "function") {\n    window.__elainaReportScriptError("inline-module", err);\n  }\n});`;
  return { code: wrapped, rewritten: true, wrappedInAsyncIife: true, needsVue };
}

class OfflineWaitUntilTimeoutError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "TimeoutError";
  }
}

const OFFLINE_WAIT_FOREVER = Number.POSITIVE_INFINITY;

function createOfflineAsyncWaitUntilModule(): Record<string, unknown> {
  const waitUntil = async <T = unknown>(
    predicate: () => T | Promise<T>,
    optionsOrTimeout?:
      | number
      | { timeout?: number; intervalBetweenAttempts?: number; interval?: number },
    intervalArg?: number,
  ): Promise<T> => {
    let timeout = 5000;
    let interval = 50;
    if (typeof optionsOrTimeout === "number") {
      timeout = optionsOrTimeout;
      if (typeof intervalArg === "number") interval = intervalArg;
    } else if (optionsOrTimeout && typeof optionsOrTimeout === "object") {
      if (typeof optionsOrTimeout.timeout === "number") timeout = optionsOrTimeout.timeout;
      if (typeof optionsOrTimeout.intervalBetweenAttempts === "number") {
        interval = optionsOrTimeout.intervalBetweenAttempts;
      } else if (typeof optionsOrTimeout.interval === "number") {
        interval = optionsOrTimeout.interval;
      }
    }
    const safeInterval = Number.isFinite(interval) && interval > 0 ? Math.max(5, interval) : 50;
    const unlimited = !Number.isFinite(timeout) || timeout <= 0;
    const deadline = unlimited ? Number.POSITIVE_INFINITY : Date.now() + timeout;

    while (true) {
      const result = await predicate();
      if (result) return result;
      if (!unlimited && Date.now() >= deadline) {
        throw new OfflineWaitUntilTimeoutError(
          `Timed out after waiting for ${timeout} ms`,
        );
      }
      const remaining = unlimited ? safeInterval : Math.max(1, deadline - Date.now());
      await new Promise<void>((resolve) =>
        setTimeout(resolve, Math.min(safeInterval, remaining)),
      );
    }
  };

  return {
    default: waitUntil,
    waitUntil,
    TimeoutError: OfflineWaitUntilTimeoutError,
    WAIT_FOREVER: OFFLINE_WAIT_FOREVER,
  };
}

function createOfflinePiniaModule(): Record<string, unknown> {
  type VueLike = {
    reactive?: <T extends object>(obj: T) => T;
    ref?: <T>(v: T) => { value: T };
    computed?: <T>(fn: () => T) => { value: T };
    effectScope?: (detached?: boolean) => { run: <T>(fn: () => T) => T; stop: () => void };
    toRaw?: <T>(v: T) => T;
    isRef?: (v: unknown) => boolean;
    isReactive?: (v: unknown) => boolean;
    toRef?: (obj: Record<string, unknown>, key: string) => { value: unknown };
    watch?: (src: unknown, cb: (...args: unknown[]) => void, opts?: unknown) => () => void;
  };
  type PiniaLike = {
    _s: Map<string, Record<string, unknown>>;
    _p: Array<(ctx: { pinia: PiniaLike; store: Record<string, unknown>; options: unknown }) => void>;
    state: { value: Record<string, unknown> };
    use: (plugin: (ctx: { pinia: PiniaLike; store: Record<string, unknown>; options: unknown }) => void) => PiniaLike;
    install: (app: { provide?: (k: unknown, v: unknown) => void; config?: { globalProperties?: Record<string, unknown> } }) => void;
  };

  const getVue = (): VueLike | null => {
    const v = (globalThis as unknown as { Vue?: VueLike }).Vue;
    return v && typeof v === "object" ? v : null;
  };

  let activePinia: PiniaLike | null = null;
  const setActivePinia = (pinia: PiniaLike | null) => {
    activePinia = pinia;
    return pinia;
  };
  const getActivePinia = () => activePinia;

  const createPinia = (): PiniaLike => {
    const vue = getVue();
    const stateRef = vue?.ref ? vue.ref<Record<string, unknown>>({}) : { value: {} };
    const pinia: PiniaLike = {
      _s: new Map(),
      _p: [],
      state: stateRef,
      use(plugin) {
        if (typeof plugin === "function") pinia._p.push(plugin);
        return pinia;
      },
      install(app) {
        setActivePinia(pinia);
        if (app && typeof app.provide === "function") {
          app.provide("pinia", pinia);
        }
        if (app?.config?.globalProperties) {
          app.config.globalProperties.$pinia = pinia;
        }
      },
    };
    setActivePinia(pinia);
    return pinia;
  };

  const defineStore = (
    idOrOptions: string | Record<string, unknown>,
    setupOrOptions?: unknown,
    maybeSetupOptions?: Record<string, unknown>,
  ) => {
    const id =
      typeof idOrOptions === "string"
        ? idOrOptions
        : String((idOrOptions as { id?: unknown })?.id ?? "default");
    const isSetup = typeof setupOrOptions === "function";
    const options =
      typeof idOrOptions === "string"
        ? isSetup
          ? maybeSetupOptions ?? {}
          : ((setupOrOptions ?? {}) as Record<string, unknown>)
        : idOrOptions;

    const useStore = (pinia?: PiniaLike) => {
      const targetPinia = pinia || activePinia || createPinia();
      if (targetPinia._s.has(id)) {
        return targetPinia._s.get(id)!;
      }

      const vue = getVue();
      const scope = vue?.effectScope ? vue.effectScope(true) : null;
      const subscribers = new Set<(mutation: Record<string, unknown>, state: Record<string, unknown>) => void>();
      const actionListeners = new Set<(ctx: Record<string, unknown>) => void>();
      let storeObj: Record<string, unknown>;

      const buildRawStore = (): Record<string, unknown> => {
        if (isSetup) {
          const setupFn = setupOrOptions as () => Record<string, unknown>;
          const result = (setupFn() ?? {}) as Record<string, unknown>;
          return vue?.reactive ? vue.reactive(result) : result;
        }
        const initialState =
          typeof options.state === "function"
            ? ((options.state as () => Record<string, unknown>)() ?? {})
            : {};
        const reactiveState = vue?.reactive ? vue.reactive(initialState) : initialState;
        const getters = (options.getters ?? {}) as Record<string, (s: Record<string, unknown>) => unknown>;
        for (const [gName, gFn] of Object.entries(getters)) {
          if (typeof gFn !== "function") continue;
          if (vue?.computed) {
            const comp = vue.computed(() => gFn.call(reactiveState, reactiveState));
            Object.defineProperty(reactiveState, gName, {
              enumerable: true,
              configurable: true,
              get: () => comp.value,
            });
          } else {
            Object.defineProperty(reactiveState, gName, {
              enumerable: true,
              configurable: true,
              get: () => gFn.call(reactiveState, reactiveState),
            });
          }
        }
        const actions = (options.actions ?? {}) as Record<string, (...a: unknown[]) => unknown>;
        for (const [aName, aFn] of Object.entries(actions)) {
          if (typeof aFn !== "function") continue;
          reactiveState[aName] = (...args: unknown[]) => aFn.apply(reactiveState, args);
        }
        return reactiveState;
      };

      storeObj = scope ? scope.run(buildRawStore) : buildRawStore();

      const notifySubscribers = (type: string) => {
        const mutation = { storeId: id, type };
        for (const cb of subscribers) {
          try {
            cb(mutation, storeObj);
          } catch {
            // ignore subscriber error
          }
        }
      };

      const defineMeta = (key: string, descriptor: PropertyDescriptor) => {
        try {
          Object.defineProperty(storeObj, key, {
            enumerable: false,
            configurable: true,
            ...descriptor,
          });
        } catch {
          // ignore non-configurable target
        }
      };

      defineMeta("$id", { value: id, writable: false });
      defineMeta("$patch", {
        value: (partialOrMutator: unknown) => {
          if (typeof partialOrMutator === "function") {
            (partialOrMutator as (s: Record<string, unknown>) => void)(storeObj);
            notifySubscribers("patch function");
          } else if (partialOrMutator && typeof partialOrMutator === "object") {
            Object.assign(storeObj, partialOrMutator);
            notifySubscribers("patch object");
          }
        },
      });
      defineMeta("$reset", {
        value: () => {
          if (!isSetup && typeof options.state === "function") {
            const fresh = (options.state as () => Record<string, unknown>)() ?? {};
            Object.assign(storeObj, fresh);
            notifySubscribers("direct");
          }
        },
      });
      defineMeta("$subscribe", {
        value: (cb: (mutation: Record<string, unknown>, state: Record<string, unknown>) => void) => {
          if (typeof cb !== "function") return () => {};
          subscribers.add(cb);
          const stopWatch = vue?.watch
            ? vue.watch(
                () => storeObj,
                () => cb({ storeId: id, type: "direct" }, storeObj),
                { deep: true },
              )
            : null;
          return () => {
            subscribers.delete(cb);
            stopWatch?.();
          };
        },
      });
      defineMeta("$onAction", {
        value: (cb: (ctx: Record<string, unknown>) => void) => {
          if (typeof cb === "function") actionListeners.add(cb);
          return () => actionListeners.delete(cb);
        },
      });
      defineMeta("$dispose", {
        value: () => {
          subscribers.clear();
          actionListeners.clear();
          scope?.stop();
          targetPinia._s.delete(id);
        },
      });
      defineMeta("$state", {
        get: () => storeObj,
        set: (nextState: Record<string, unknown>) => {
          if (nextState && typeof nextState === "object") {
            Object.assign(storeObj, nextState);
            notifySubscribers("patch object");
          }
        },
      });

      targetPinia._s.set(id, storeObj);
      if (targetPinia.state?.value && typeof targetPinia.state.value === "object") {
        targetPinia.state.value[id] = storeObj;
      }
      for (const plugin of targetPinia._p) {
        try {
          plugin({ pinia: targetPinia, store: storeObj, options });
        } catch {
          // ignore plugin error
        }
      }
      return storeObj;
    };

    (useStore as unknown as { $id: string }).$id = id;
    return useStore;
  };

  const storeToRefs = (store: Record<string, unknown>): Record<string, unknown> => {
    const vue = getVue();
    const out: Record<string, unknown> = {};
    if (!store || typeof store !== "object") return out;
    const raw = vue?.toRaw ? vue.toRaw(store) : store;
    for (const key of Object.keys(raw)) {
      if (key.startsWith("$")) continue;
      const val = raw[key];
      if (typeof val === "function") continue;
      if (vue?.toRef) {
        out[key] = vue.toRef(store, key);
      } else {
        out[key] = {
          get value() {
            return store[key];
          },
          set value(next: unknown) {
            store[key] = next;
          },
        };
      }
    }
    return out;
  };

  const piniaExports: Record<string, unknown> = {
    createPinia,
    defineStore,
    storeToRefs,
    setActivePinia,
    getActivePinia,
    acceptHMRUpdate: () => () => {},
  };
  piniaExports.default = piniaExports;
  return piniaExports;
}

function buildSillyTavernExtensionsModule(): Record<string, unknown> {
  const getCtx = (): Record<string, unknown> => {
    const st = (globalThis as unknown as {
      SillyTavern?: { getContext?: () => Record<string, unknown> };
    }).SillyTavern;
    if (st && typeof st.getContext === "function") {
      return st.getContext() ?? {};
    }
    return (st as unknown as Record<string, unknown>) ?? {};
  };
  const mod: Record<string, unknown> = {
    getContext: getCtx,
    saveMetadata: (...args: unknown[]) => {
      const fn = getCtx().saveMetadata as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : Promise.resolve(true);
    },
    saveMetadataDebounced: (...args: unknown[]) => {
      const fn = getCtx().saveMetadataDebounced as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : undefined;
    },
    saveSettingsDebounced: (...args: unknown[]) => {
      const fn = getCtx().saveSettingsDebounced as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : undefined;
    },
    renderExtensionTemplateAsync: async () => "",
    doExtrasFetch: async () => new Response("{}"),
    modules: [],
  };
  Object.defineProperties(mod, {
    extension_settings: {
      enumerable: true,
      get: () => getCtx().extensionSettings ?? {},
    },
    extensionSettings: {
      enumerable: true,
      get: () => getCtx().extensionSettings ?? {},
    },
  });
  mod.default = mod;
  return mod;
}

function buildSillyTavernScriptModule(): Record<string, unknown> {
  const getCtx = (): Record<string, unknown> => {
    const st = (globalThis as unknown as {
      SillyTavern?: { getContext?: () => Record<string, unknown> };
    }).SillyTavern;
    if (st && typeof st.getContext === "function") {
      return st.getContext() ?? {};
    }
    return (st as unknown as Record<string, unknown>) ?? {};
  };
  const mod: Record<string, unknown> = {
    saveSettingsDebounced: (...args: unknown[]) => {
      const fn = getCtx().saveSettingsDebounced as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : undefined;
    },
    saveSettings: (...args: unknown[]) => {
      const fn = getCtx().saveSettings as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : Promise.resolve(true);
    },
    saveMetadata: (...args: unknown[]) => {
      const fn = getCtx().saveMetadata as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : Promise.resolve(true);
    },
    saveMetadataDebounced: (...args: unknown[]) => {
      const fn = getCtx().saveMetadataDebounced as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : undefined;
    },
    saveChat: (...args: unknown[]) => {
      const fn = getCtx().saveChat as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : Promise.resolve(true);
    },
    saveChatConditional: (...args: unknown[]) => {
      const fn = getCtx().saveChat as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : Promise.resolve(true);
    },
    substituteParams: (...args: unknown[]) => {
      const fn = getCtx().substituteParams as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : String(args[0] ?? "");
    },
    substituteParamsExtended: (...args: unknown[]) => {
      const fn = getCtx().substituteParams as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : String(args[0] ?? "");
    },
    generateQuietPrompt: async (opts: unknown) => {
      const th = (globalThis as unknown as {
        TavernHelper?: { generateRaw?: (o: unknown) => Promise<string> };
      }).TavernHelper;
      if (th && typeof th.generateRaw === "function") {
        return th.generateRaw(typeof opts === "string" ? { user_input: opts } : opts);
      }
      return "";
    },
    generateRaw: async (opts: unknown) => {
      const th = (globalThis as unknown as {
        TavernHelper?: { generateRaw?: (o: unknown) => Promise<string> };
      }).TavernHelper;
      return th && typeof th.generateRaw === "function" ? th.generateRaw(opts) : "";
    },
    stopGeneration: (...args: unknown[]) => {
      const fn = getCtx().stopGeneration as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : Promise.resolve(false);
    },
    reloadCurrentChat: (...args: unknown[]) => {
      const fn = getCtx().reloadCurrentChat as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : Promise.resolve(true);
    },
    getRequestHeaders: (...args: unknown[]) => {
      const fn = getCtx().getRequestHeaders as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : { "Content-Type": "application/json" };
    },
    getCurrentChatId: (...args: unknown[]) => {
      const fn = getCtx().getCurrentChatId as ((...a: unknown[]) => unknown) | undefined;
      return typeof fn === "function" ? fn(...args) : "";
    },
    getContext: getCtx,
  };
  Object.defineProperties(mod, {
    extension_settings: { enumerable: true, get: () => getCtx().extensionSettings ?? {} },
    extensionSettings: { enumerable: true, get: () => getCtx().extensionSettings ?? {} },
    chat: { enumerable: true, get: () => getCtx().chat ?? [] },
    characters: { enumerable: true, get: () => getCtx().characters ?? [] },
    this_chid: { enumerable: true, get: () => getCtx().this_chid ?? 0 },
    name1: { enumerable: true, get: () => getCtx().name1 ?? "" },
    name2: { enumerable: true, get: () => getCtx().name2 ?? "" },
    chat_metadata: { enumerable: true, get: () => getCtx().chatMetadata ?? {} },
    chatMetadata: { enumerable: true, get: () => getCtx().chatMetadata ?? {} },
    power_user: { enumerable: true, get: () => getCtx().powerUserSettings ?? {} },
    eventSource: { enumerable: true, get: () => getCtx().eventSource },
    event_types: { enumerable: true, get: () => getCtx().event_types ?? {} },
    online_status: { enumerable: true, get: () => getCtx().onlineStatus ?? "online" },
  });
  mod.default = mod;
  return mod;
}

function createOfflineKlonaModule(): Record<string, unknown> {
  const fallbackClone = (val: unknown, seen?: WeakMap<object, unknown>): unknown => {
    if (val === null || typeof val !== "object") return val;
    if (val instanceof Date) return new Date(val.getTime());
    if (val instanceof RegExp) return new RegExp(val.source, val.flags);
    const map = seen ?? new WeakMap<object, unknown>();
    if (map.has(val as object)) return map.get(val as object);
    if (Array.isArray(val)) {
      const arr = new Array(val.length);
      map.set(val, arr);
      for (let i = 0; i < val.length; i++) arr[i] = fallbackClone(val[i], map);
      return arr;
    }
    if (val instanceof Map) {
      const copyMap = new Map();
      map.set(val, copyMap);
      val.forEach((v, k) => copyMap.set(fallbackClone(k, map), fallbackClone(v, map)));
      return copyMap;
    }
    if (val instanceof Set) {
      const copySet = new Set();
      map.set(val, copySet);
      val.forEach((v) => copySet.add(fallbackClone(v, map)));
      return copySet;
    }
    const copy: Record<string, unknown> = {};
    map.set(val as object, copy);
    for (const k of Object.keys(val as Record<string, unknown>)) {
      copy[k] = fallbackClone((val as Record<string, unknown>)[k], map);
    }
    return copy;
  };
  const klona = <T>(val: T): T => {
    if (val === null || typeof val !== "object") return val;
    if (typeof structuredClone === "function") {
      try {
        return structuredClone(val);
      } catch {
        // Fall through for non-structuredCloneable objects (proxies/functions)
      }
    }
    return fallbackClone(val) as T;
  };
  return { default: klona, klona };
}

function createOfflineZodCoreModule(): Record<string, unknown> {
  const toDotPath = (path: unknown): string => {
    if (!Array.isArray(path) || path.length === 0) return "";
    let out = "";
    for (let i = 0; i < path.length; i++) {
      const seg = path[i];
      const key =
        seg && typeof seg === "object" && "key" in (seg as Record<string, unknown>)
          ? (seg as { key: unknown }).key
          : seg;
      if (typeof key === "number") {
        out += `[${key}]`;
      } else {
        const s = String(key);
        if (/^[A-Za-z_$][\w$]*$/.test(s)) {
          out += `${out ? "." : ""}${s}`;
        } else {
          out += `[${JSON.stringify(s)}]`;
        }
      }
    }
    return out;
  };
  return { default: { toDotPath }, toDotPath };
}

export interface SafeDynamicImportOptions {
  ensureVueVendor?: () => Promise<boolean>;
  resolveUrl?: (raw: string) => string;
  onError?: (specifier: string, err: unknown) => void;
}

/**
 * Creates the offline-first `window.__elainaSafeDynamicImport` resolver used across BOTH
 * `TheaterSessionScriptHost` and regular `<script type="module">` card widgets.
 */
export function createSafeDynamicImport(
  options?: SafeDynamicImportOptions,
): (specifier: string) => Promise<Record<string, unknown>> {
  let cachedPinia: Record<string, unknown> | null = null;
  let cachedWaitUntil: Record<string, unknown> | null = null;
  let cachedKlona: Record<string, unknown> | null = null;
  let cachedZodCore: Record<string, unknown> | null = null;

  return async function elainaSafeDynamicImport(
    specifier: string,
  ): Promise<Record<string, unknown>> {
    const raw = String(specifier || "").trim();
    if (!raw) return {};

    // 1. SillyTavern internal core modules (`/scripts/extensions.js`, `/script.js`)
    if (RE_ST_EXTENSIONS_JS.test(raw)) {
      return buildSillyTavernExtensionsModule();
    }
    if (RE_ST_SCRIPT_JS.test(raw)) {
      return buildSillyTavernScriptModule();
    }

    // 2. MVU / mvu_zod / NLKASHEI MVU-offline shim
    if (RE_MVU_MODULE.test(raw)) {
      const g = globalThis as unknown as Record<string, unknown>;
      const regFn =
        typeof g.__elainaRegisterMvuSchema === "function"
          ? g.__elainaRegisterMvuSchema
          : typeof g.registerMvuSchema === "function"
            ? g.registerMvuSchema
            : () => true;
      return {
        default: (g.Mvu as Record<string, unknown>) || {},
        Mvu: (g.Mvu as Record<string, unknown>) || {},
        registerMvuSchema: regFn,
      };
    }

    // 3. `async-wait-until`
    if (RE_ASYNC_WAIT_UNTIL_MODULE.test(raw)) {
      if (!cachedWaitUntil) cachedWaitUntil = createOfflineAsyncWaitUntilModule();
      return cachedWaitUntil;
    }

    // 4. `pinia` (ensure local Vue vendor first so Pinia stores are reactive)
    if (RE_PINIA_MODULE.test(raw)) {
      const g = globalThis as unknown as { Vue?: unknown };
      if (!g.Vue && options?.ensureVueVendor) {
        try {
          await options.ensureVueVendor();
        } catch {
          // continue with plain-object fallback
        }
      }
      if (!cachedPinia) cachedPinia = createOfflinePiniaModule();
      return cachedPinia;
    }

    // 5. `vue` ESM re-export over local `window.Vue`
    if (RE_VUE_MODULE.test(raw)) {
      const g = globalThis as unknown as { Vue?: Record<string, unknown> };
      if (!g.Vue && options?.ensureVueVendor) {
        try {
          await options.ensureVueVendor();
        } catch {
          // ignore
        }
      }
      const vueObj = g.Vue && typeof g.Vue === "object" ? g.Vue : {};
      return { default: vueObj, ...vueObj };
    }

    // 6. `zod/v4/core` (`toDotPath`)
    if (RE_ZOD_V4_CORE_MODULE.test(raw)) {
      if (!cachedZodCore) cachedZodCore = createOfflineZodCoreModule();
      return cachedZodCore;
    }

    // 7. `zod` / `zod/v4`
    if (RE_ZOD_MODULE.test(raw)) {
      const g = globalThis as unknown as { z?: Record<string, unknown> };
      const zObj = g.z && typeof g.z === "object" ? g.z : createZodShim();
      return { default: zObj, z: zObj, zod: zObj, ...zObj };
    }

    // 8. `klona`
    if (RE_KLONA_MODULE.test(raw)) {
      if (!cachedKlona) cachedKlona = createOfflineKlonaModule();
      return cachedKlona;
    }

    // 9. `birpc` (Vue DevTools RPC side-effect/helper import — offline no-op shim)
    if (RE_BIRPC_MODULE.test(raw)) {
      const noop = () => ({});
      return {
        default: { createBirpc: noop, createBirpcGroup: noop },
        createBirpc: noop,
        createBirpcGroup: noop,
      };
    }

    try {
      const resolveUrl =
        options?.resolveUrl ??
        (globalThis as unknown as { __elainaResolveSandboxUrl?: (u: string) => string })
          .__elainaResolveSandboxUrl;
      const target =
        typeof resolveUrl === "function" && /^https?:\/\//i.test(raw)
          ? resolveUrl(raw)
          : raw;
      return (await import(/* @vite-ignore */ target)) as Record<string, unknown>;
    } catch (err) {
      console.warn("[elaina-sandbox] remote import fallback:", raw, err);
      if (options?.onError) {
        options.onError(raw, err);
      } else {
        const g = globalThis as unknown as {
          __elainaReportScriptError?: (name: string, e: unknown) => void;
        };
        if (typeof g.__elainaReportScriptError === "function") {
          g.__elainaReportScriptError(`dynamicImport:${raw}`, err);
        }
      }
      return {};
    }
  };
}

let dynamicModuleHookInstalled = false;

const HOST_HTML_ENCODED_JS_OP_RE = /&(?:amp;(?=&amp;|=)|lt;=|gt;=)/;

function decodeHtmlEncodedJsScriptInSandbox(source: string): string {
  if (!source || !HOST_HTML_ENCODED_JS_OP_RE.test(source)) return source;
  if (!HOST_HTML_ENCODED_JS_OP_RE.test(stripJsCommentsStringsAndRegex(source))) return source;
  return source
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#0*39;|&apos;/g, "'")
    .replace(/&amp;/g, "&");
}

function maybeRewriteDynamicModuleNode(node: unknown): void {
  if (typeof HTMLScriptElement === "undefined") return;
  if (node instanceof DocumentFragment) {
    for (const child of Array.from(node.querySelectorAll("script"))) {
      maybeRewriteDynamicModuleNode(child);
    }
    return;
  }
  if (!(node instanceof HTMLScriptElement)) return;
  if (node.getAttribute("src")) return;
  if (node.dataset.elainaEsmRewritten === "1") return;
  const rawType = (node.type || node.getAttribute("type") || "").trim().toLowerCase();
  const rawBody = decodeHtmlEncodedJsScriptInSandbox(node.textContent || "");
  if (!rawBody) return;
  if (rawType !== "module" && !rawBody.includes("import")) return;
  const legacyFixed = rewriteLegacyParentDomScript(rawBody);
  const res = rewriteOfflineEsmModuleScript(legacyFixed);
  if (!res.rewritten) return;
  node.dataset.elainaEsmRewritten = "1";
  if (res.wrappedInAsyncIife) {
    node.removeAttribute("type");
    node.type = "";
  }
  node.textContent = res.code;
}

/**
 * Installs a lightweight DOM insertion hook so cards that decode base64 HTML via `atob` and
 * dynamically append `<script type="module">` (e.g. `侠名成相` via `document.head.append(script)`)
 * have their offline-shimmable ESM imports transparently rewritten to `window.__elainaSafeDynamicImport`.
 */
function installDynamicModuleScriptHook(): void {
  if (dynamicModuleHookInstalled || typeof Node === "undefined") return;
  dynamicModuleHookInstalled = true;

  const origAppendChild = Node.prototype.appendChild;
  Node.prototype.appendChild = function patchedAppendChild<T extends Node>(this: Node, child: T): T {
    maybeRewriteDynamicModuleNode(child);
    return origAppendChild.call(this, child) as T;
  };

  const origInsertBefore = Node.prototype.insertBefore;
  Node.prototype.insertBefore = function patchedInsertBefore<T extends Node>(
    this: Node,
    newNode: T,
    refNode: Node | null,
  ): T {
    maybeRewriteDynamicModuleNode(newNode);
    return origInsertBefore.call(this, newNode, refNode) as T;
  };

  if (typeof Element !== "undefined" && typeof Element.prototype.append === "function") {
    const origAppend = Element.prototype.append;
    Element.prototype.append = function patchedAppend(
      this: Element,
      ...nodes: Array<Node | string>
    ): void {
      for (const n of nodes) {
        if (typeof n !== "string") maybeRewriteDynamicModuleNode(n);
      }
      origAppend.apply(this, nodes);
    };
  }
}

async function mountHtmlFragmentInto(
  targetEl: HTMLElement,
  htmlText: string,
  baseUrl: string | undefined,
  proxyConfig: SandboxProxyConfig,
  diagnostics: SandboxDiagnosticsCollector,
  rpc: SandboxRpcClient,
  patchJqueryLoad: () => void,
): Promise<void> {
  const parser = new DOMParser();
  const doc = parser.parseFromString(htmlText, "text/html");
  const isScriptHostHtml = Boolean(doc.body?.querySelector("#elaina-script-host-slot"));

  // Carry over styles and stylesheet links with local-vendor or /proxy rewriting.
  const headNodes = doc.head
    ? Array.from(doc.head.querySelectorAll("style, link[rel='stylesheet']"))
    : [];
  for (const node of headNodes) {
    if (node.tagName === "LINK") {
      const rawHref = node.getAttribute("href");
      if (!rawHref) continue;
      const rewritten = rewriteSandboxResourceUrl(rawHref, proxyConfig, baseUrl);
      if (rewritten.matchedVendor) {
        await ensureSandboxVendorLoaded(
          rewritten.matchedVendor,
          proxyConfig.vendorBasePath,
          diagnostics,
        );
      } else if (rewritten.url) {
        const isFaLink = isFontAwesomeStylesheetUrl(rawHref);
        if (isFaLink) {
          // Pre-load local `icons.min.css` at head start as an instant offline/error fallback;
          // if the proxied FontAwesome stylesheet loads online below, it overrides via cascade.
          await ensureSandboxVendorLoaded("icons", proxyConfig.vendorBasePath, diagnostics);
        }
        const link = document.createElement("link");
        link.rel = "stylesheet";
        link.href = rewritten.url;
        link.onerror = () => {
          diagnostics.recordFailedUrl(resolveRemoteUrl(rawHref, baseUrl));
          if (isFaLink) {
            void ensureSandboxVendorLoaded("icons", proxyConfig.vendorBasePath, diagnostics);
          }
        };
        document.head.appendChild(link);
      }
    } else {
      const rawCss = node.textContent || "";
      if (PERCENT_ROOT_HEIGHT_CSS_RE.test(rawCss)) {
        cardDeclaresPercentRootHeight = true;
      }
      const st = document.createElement("style");
      if (isScriptHostHtml) {
        st.dataset.elainaScriptHostStatic = "1";
      }
      st.textContent = rewriteViewportHeightUnitsInCss(
        rewriteCssUrls(rawCss, proxyConfig, baseUrl),
      );
      document.head.appendChild(st);
    }
  }
  ensureAutoHeightLayoutClamp(isFixedViewportAppActive);

  const container = doc.body || doc.documentElement;
  // Rewrite relative asset URLs, inline styles, and local gallery overrides before mounting.
  for (const el of Array.from(container.querySelectorAll("[src], [href], [style]"))) {
    if (el.tagName === "SCRIPT") continue;
    if (el.hasAttribute("src")) {
      const rawSrc = el.getAttribute("src");
      if (rawSrc) {
        const rewritten = rewriteSandboxResourceUrl(rawSrc, proxyConfig, baseUrl);
        if (rewritten.url) el.setAttribute("src", rewritten.url);
      }
    }
    if (el.hasAttribute("href") && el.tagName !== "A") {
      const rawHref = el.getAttribute("href");
      if (rawHref) {
        const rewritten = rewriteSandboxResourceUrl(rawHref, proxyConfig, baseUrl);
        if (rewritten.url) el.setAttribute("href", rewritten.url);
      }
    }
    if (el.hasAttribute("style")) {
      const rawStyle = el.getAttribute("style");
      if (rawStyle) {
        if (PERCENT_ROOT_HEIGHT_CSS_RE.test(rawStyle)) {
          cardDeclaresPercentRootHeight = true;
        }
        let rewrittenStyle = rawStyle;
        if (rewrittenStyle.includes("url(")) {
          rewrittenStyle = rewriteCssUrls(rewrittenStyle, proxyConfig, baseUrl);
        }
        if (/(?:d|s|l)?vh\b/i.test(rewrittenStyle)) {
          rewrittenStyle = rewriteViewportHeightUnitsInCss(rewrittenStyle);
        }
        if (rewrittenStyle !== rawStyle) el.setAttribute("style", rewrittenStyle);
      }
    }
  }
  for (const st of Array.from(container.querySelectorAll("style"))) {
    if (PERCENT_ROOT_HEIGHT_CSS_RE.test(st.textContent || "")) {
      cardDeclaresPercentRootHeight = true;
    }
  }

  // Collect ONLY executable JS scripts in document order (head + body) so they execute after DOM mount.
  // Non-executable data blocks (`<script type="application/json">`, `type="text/template"`, etc.)
  // stay untouched in the DOM so card scripts can read them verbatim.
  const scripts: HTMLScriptElement[] = [];
  if (doc.head) {
    for (const s of Array.from(doc.head.querySelectorAll("script"))) {
      if (isExecutableScriptElement(s)) {
        scripts.push(s);
      } else {
        document.head.appendChild(document.importNode(s, true));
      }
    }
  }
  for (const s of Array.from(container.querySelectorAll("script"))) {
    if (!isExecutableScriptElement(s)) continue;
    scripts.push(s);
    s.parentNode?.removeChild(s);
  }

  // Lazily load ONLY the local vendor runtimes referenced by this card before executing inline scripts.
  const inlineBodies = scripts
    .filter((s) => !s.getAttribute("src"))
    .map((s) => s.textContent || "");
  const requiredVendors = detectRequiredVendors(container.innerHTML, inlineBodies);
  await ensureSandboxVendors(requiredVendors, proxyConfig.vendorBasePath, diagnostics);
  patchJqueryLoad();

  targetEl.innerHTML = container.innerHTML;
  if (isScriptHostHtml || document.getElementById("elaina-script-host-slot")) {
    isSessionScriptHostMode = true;
    // Wrap MutationObserver.prototype.observe BEFORE session scripts run so card observers
    // targeting document/body/#chat/virtualParentDoc are detected cleanly.
    installSessionMutationObserverProbe();
    // Ensure hidden off-screen `#chat` exists BEFORE session scripts run so card scripts
    // attaching a MutationObserver directly to `#chat` bind successfully at boot.
    ensureSessionHydrateChatContainer();
  }
  scanSandboxMediaSubtree(targetEl, proxyConfig, baseUrl, diagnostics, rpc);
  reportHeight(rpc);

  // Execute scripts sequentially in original document order.
  for (const orig of scripts) {
    if (!isExecutableScriptElement(orig)) continue;
    const scriptName =
      orig.getAttribute("data-script-name")?.trim() ||
      orig.getAttribute("data-elaina-script-name")?.trim() ||
      orig.getAttribute("data-script-id")?.trim() ||
      orig.getAttribute("data-elaina-session-script")?.trim() ||
      "";
    const rawSrc = orig.getAttribute("src");
    if (rawSrc) {
      const rewritten = rewriteSandboxResourceUrl(rawSrc, proxyConfig, baseUrl);
      if (rewritten.matchedVendor) {
        await ensureSandboxVendorLoaded(
          rewritten.matchedVendor,
          proxyConfig.vendorBasePath,
          diagnostics,
        );
        patchJqueryLoad();
        continue;
      }
      const EXTERNAL_SCRIPT_TIMEOUT_MS = 8000;
      await new Promise<void>((resolve) => {
        let settled = false;
        let timeoutId = 0;
        const el = document.createElement("script");
        const finish = (failed: boolean) => {
          if (settled) return;
          settled = true;
          if (timeoutId) {
            window.clearTimeout(timeoutId);
            timeoutId = 0;
          }
          el.onload = null;
          el.onerror = null;
          if (failed) {
            diagnostics.recordFailedUrl(resolveRemoteUrl(rawSrc, baseUrl));
            // Prevent uncaught `ReferenceError: tailwind is not defined` on cards that run
            // `tailwind.config = {...}` immediately after an offline/blocked Tailwind Play CDN tag.
            if (/tailwindcss/i.test(rawSrc)) {
              const w = window as unknown as Record<string, unknown>;
              if (typeof w.tailwind === "undefined") {
                w.tailwind = { config: {} };
              }
            }
          } else {
            patchJqueryLoad();
            scanDocumentHeadStyles(proxyConfig, baseUrl);
            reportHeight(rpc);
          }
          resolve();
        };
        for (const attr of Array.from(orig.attributes)) {
          const lname = attr.name.toLowerCase();
          if (lname === "defer" || lname === "async" || lname === "src") continue;
          el.setAttribute(attr.name, attr.value);
        }
        if (scriptName && !el.hasAttribute("data-script-name")) {
          el.setAttribute("data-script-name", scriptName);
        }
        el.src = rewritten.url;
        el.async = false;
        el.onload = () => finish(false);
        el.onerror = () => finish(true);
        timeoutId = window.setTimeout(() => finish(true), EXTERNAL_SCRIPT_TIMEOUT_MS);
        document.body.appendChild(el);
      });
    } else {
      const rawBody = decodeHtmlEncodedJsScriptInSandbox(orig.textContent || "");
      const legacyFixed = rewriteLegacyParentDomScript(rawBody);
      const origType = (orig.getAttribute("type") || "").trim().toLowerCase();
      const esmRewrite =
        origType === "module" || legacyFixed.includes("import")
          ? rewriteOfflineEsmModuleScript(legacyFixed)
          : { code: legacyFixed, rewritten: false, wrappedInAsyncIife: false, needsVue: false };
      const body = esmRewrite.code;
      if (/\bVue\b/.test(body) || esmRewrite.needsVue) {
        await ensureSandboxVendorLoaded("vue", proxyConfig.vendorBasePath, diagnostics);
      }
      const el = document.createElement("script");
      for (const attr of Array.from(orig.attributes)) {
        if (esmRewrite.wrappedInAsyncIife && attr.name.toLowerCase() === "type") continue;
        el.setAttribute(attr.name, attr.value);
      }
      if (scriptName && !el.hasAttribute("data-script-name")) {
        el.setAttribute("data-script-name", scriptName);
      }
      if (esmRewrite.rewritten) {
        el.dataset.elainaEsmRewritten = "1";
      }
      if (esmRewrite.wrappedInAsyncIife) {
        el.removeAttribute("type");
        el.type = "";
      } else {
        const normalizedType = (el.type || "").trim().toLowerCase();
        if (
          (!normalizedType ||
            normalizedType === "text/javascript" ||
            normalizedType === "application/javascript") &&
          hasTopLevelEsmSyntax(body)
        ) {
          el.type = "module";
        }
      }
      el.textContent = body;
      const prevScriptName = activeExecutingScriptName;
      activeExecutingScriptName = scriptName;
      try {
        document.body.appendChild(el);
      } catch (err) {
        if (scriptName) {
          diagnostics.reportError(scriptName, err);
        } else {
          diagnostics.recordScriptError(err instanceof Error ? err.message : String(err));
        }
      } finally {
        activeExecutingScriptName = prevScriptName;
      }
      scanDocumentHeadStyles(proxyConfig, baseUrl);
      reportHeight(rpc);
    }
  }

  // Replay DOMContentLoaded (bubbles document -> window) and load so dynamically mounted
  // SillyTavern widgets that bootstrap inside `DOMContentLoaded` listeners actually initialize.
  try {
    document.dispatchEvent(new Event("DOMContentLoaded", { bubbles: true, cancelable: true }));
    window.dispatchEvent(new Event("load"));
  } catch (err) {
    diagnostics.recordScriptError(err instanceof Error ? err.message : String(err));
  }

  scanDocumentHeadStyles(proxyConfig, baseUrl);
  reportHeight(rpc);
  window.setTimeout(() => {
    scanDocumentHeadStyles(proxyConfig, baseUrl);
    reportHeight(rpc);
  }, 150);
  window.setTimeout(() => {
    scanDocumentHeadStyles(proxyConfig, baseUrl);
    reportHeight(rpc);
  }, 550);
}

function isCompactImageBox(img: HTMLImageElement): boolean {
  const rect = img.getBoundingClientRect();
  const cs = window.getComputedStyle(img);
  const maxW = parseFloat(cs.maxWidth);
  const maxH = parseFloat(cs.maxHeight);
  const inlineW = parseFloat(img.style.width);
  const inlineH = parseFloat(img.style.height);
  const attrW = Number(img.getAttribute("width"));
  const attrH = Number(img.getAttribute("height"));

  if (
    (Number.isFinite(attrW) && attrW > 0 && attrW <= 64) ||
    (Number.isFinite(attrH) && attrH > 0 && attrH <= 64) ||
    (Number.isFinite(inlineW) && inlineW > 0 && inlineW <= 64) ||
    (Number.isFinite(inlineH) && inlineH > 0 && inlineH <= 64) ||
    (Number.isFinite(maxW) && maxW > 0 && maxW <= 64) ||
    (Number.isFinite(maxH) && maxH > 0 && maxH <= 64)
  ) {
    return true;
  }

  // Chromium's unstyled broken-image icon is <= 24px; explicit CSS sizing in (24, 64] indicates a small avatar/icon.
  if (
    (rect.width > 24 && rect.width <= 64) ||
    (rect.height > 24 && rect.height <= 64)
  ) {
    return true;
  }

  const parent = img.parentElement;
  if (parent) {
    const pRect = parent.getBoundingClientRect();
    const pCs = window.getComputedStyle(parent);
    const pMaxW = parseFloat(pCs.maxWidth);
    const pMaxH = parseFloat(pCs.maxHeight);
    if (
      (pRect.width > 0 && pRect.width <= 64) ||
      (Number.isFinite(pMaxW) && pMaxW > 0 && pMaxW <= 64) ||
      (Number.isFinite(pMaxH) && pMaxH > 0 && pMaxH <= 64)
    ) {
      return true;
    }
    const pBorderRadius = pCs.borderRadius || "";
    const pLooksCircular =
      /(?:4\d|50|100)%|999/.test(pBorderRadius) ||
      /avatar|icon|badge|thumb|emoji/i.test(`${parent.className} ${img.className}`);
    if (pLooksCircular && pRect.height > 0 && pRect.height <= 64) {
      return true;
    }
  }

  return false;
}

function hasAuthorHidingOnErrorAttr(img: HTMLImageElement): boolean {
  const attr = img.getAttribute("onerror");
  if (!attr) return false;
  return /(?:style\s*\.\s*display\s*=\s*['"]none['"]|\.\s*remove\s*\(\s*\)|\.hidden\s*=\s*true\b)/i.test(
    attr,
  );
}

function bindSandboxImageElement(
  img: HTMLImageElement,
  proxyConfig: SandboxProxyConfig,
  baseUrl: string | undefined,
  diagnostics: SandboxDiagnosticsCollector,
  rpc: SandboxRpcClient,
): void {
  img.referrerPolicy = "no-referrer";
  const currentSrc = img.getAttribute("src") || "";
  if (currentSrc && img.dataset.elainaRewrittenSrc !== currentSrc) {
    const rewritten = rewriteSandboxResourceUrl(currentSrc, proxyConfig, baseUrl);
    if (rewritten.url && rewritten.url !== currentSrc) {
      img.dataset.elainaRewrittenSrc = rewritten.url;
      img.setAttribute("src", rewritten.url);
    } else {
      img.dataset.elainaRewrittenSrc = currentSrc;
    }
  }

  if (img.dataset.elainaRetryBound === "1") return;
  img.dataset.elainaRetryBound = "1";
  let retryAttempt = 0;

  img.addEventListener("load", () => {
    img.style.display = "";
    const nextEl = img.nextElementSibling;
    if (nextEl?.getAttribute("data-elaina-sandbox-img-retry") === "1") {
      nextEl.remove();
    }
  });

  img.addEventListener("error", () => {
    const activeSrc = img.getAttribute("src") || "";
    if (hasAuthorHidingOnErrorAttr(img)) {
      reportHeight(rpc);
      return;
    }
    queueMicrotask(() => {
      if (!img.isConnected) {
        reportHeight(rpc);
        return;
      }
      // If author's error handler swapped `src` to a fallback image, do not suppress/chip it.
      if ((img.getAttribute("src") || "") !== activeSrc) {
        reportHeight(rpc);
        return;
      }
      const imgHidden =
        img.hidden ||
        img.style.display === "none" ||
        window.getComputedStyle(img).display === "none";
      const parent = img.parentElement;
      const parentHidden =
        !parent ||
        !parent.isConnected ||
        parent.hidden ||
        parent.style.display === "none" ||
        window.getComputedStyle(parent).display === "none";
      if (imgHidden || parentHidden) {
        reportHeight(rpc);
        return;
      }

      if (activeSrc) diagnostics.recordFailedUrl(resolveRemoteUrl(activeSrc, baseUrl));
      const compact = isCompactImageBox(img);
      img.style.display = "none";
      if (img.nextElementSibling?.getAttribute("data-elaina-sandbox-img-retry") === "1") return;
      const chip = document.createElement("button");
      chip.type = "button";
      chip.setAttribute("data-elaina-sandbox-img-retry", "1");
      if (compact) {
        chip.setAttribute("data-elaina-sandbox-img-retry-compact", "1");
        chip.title = "加载失败，点击重试";
        chip.setAttribute("aria-label", "加载失败，点击重试");
        chip.textContent = "↻";
        chip.style.cssText =
          "display:inline-flex;align-items:center;justify-content:center;width:100%;height:100%;min-width:20px;min-height:20px;max-width:64px;max-height:64px;margin:0;padding:0;border-radius:9999px;border:1px solid rgba(197,162,101,0.52);background:rgba(250,243,228,0.88);color:#7A542E;font-size:14px;line-height:1;cursor:pointer;box-sizing:border-box;";
      } else {
        chip.title = "加载失败，点击重试";
        chip.textContent = `▲ 立绘加载超时${img.alt ? `（${img.alt}）` : ""} · 点击重试`;
        chip.style.cssText =
          "display:inline-flex;align-items:center;gap:4px;margin:4px;padding:4px 8px;border-radius:6px;border:1px solid rgba(197,162,101,0.55);background:rgba(250,243,228,0.92);color:#7A542E;font-size:11px;cursor:pointer;";
      }
      chip.addEventListener("click", (ev) => {
        ev.stopPropagation();
        retryAttempt += 1;
        chip.remove();
        img.style.display = "";
        const rawRetrySrc = img.getAttribute("src") || activeSrc;
        if (rawRetrySrc) {
          let nextUrl: string;
          if (/(?:^|\/)proxy\?/i.test(rawRetrySrc)) {
            let cleaned = rawRetrySrc.replace(/[?&](?:bypass_cache=1|_r=[^&]+)/gi, "");
            if (!cleaned.includes("?") && cleaned.includes("&")) {
              cleaned = cleaned.replace("&", "?");
            }
            const sep = cleaned.includes("?") ? "&" : "?";
            nextUrl = `${cleaned}${sep}bypass_cache=1&_r=${Date.now()}_${retryAttempt}`;
          } else {
            let cleaned = rawRetrySrc.replace(/[?&]_r=[^&]+/gi, "");
            if (!cleaned.includes("?") && cleaned.includes("&")) {
              cleaned = cleaned.replace("&", "?");
            }
            const sep = cleaned.includes("?") ? "&" : "?";
            nextUrl = `${cleaned}${sep}_r=${Date.now()}_${retryAttempt}`;
          }
          img.dataset.elainaRewrittenSrc = nextUrl;
          img.setAttribute("src", nextUrl);
        }
      });
      img.parentElement?.insertBefore(chip, img.nextSibling);
      reportHeight(rpc);
    });
  });
}

function rewriteElementInlineStyleAttr(
  el: HTMLElement,
  proxyConfig: SandboxProxyConfig,
  baseUrl: string | undefined,
): void {
  const rawStyle = el.getAttribute("style");
  if (!rawStyle) return;
  if (PERCENT_ROOT_HEIGHT_CSS_RE.test(rawStyle)) {
    cardDeclaresPercentRootHeight = true;
  }
  const hasUrl = rawStyle.includes("url(");
  const hasVh = /(?:d|s|l)?vh\b/i.test(rawStyle);
  if (!hasUrl && !hasVh) return;
  if (el.dataset.elainaRewrittenStyle === rawStyle) return;
  let rewritten = rawStyle;
  if (hasUrl) {
    rewritten = rewriteCssUrls(rewritten, proxyConfig, baseUrl);
  }
  if (hasVh) {
    rewritten = rewriteViewportHeightUnitsInCss(rewritten);
  }
  if (rewritten !== rawStyle) {
    el.dataset.elainaRewrittenStyle = rewritten;
    el.setAttribute("style", rewritten);
  } else {
    el.dataset.elainaRewrittenStyle = rawStyle;
  }
}

function rewriteStyleElementContent(
  st: HTMLStyleElement,
  proxyConfig: SandboxProxyConfig,
  baseUrl: string | undefined,
): void {
  const rawCss = st.textContent || "";
  if (!rawCss) return;
  if (PERCENT_ROOT_HEIGHT_CSS_RE.test(rawCss)) {
    cardDeclaresPercentRootHeight = true;
  }
  const hasUrl = rawCss.includes("url(");
  const hasVh = /(?:d|s|l)?vh\b/i.test(rawCss);
  if (!hasUrl && !hasVh) return;
  if (st.dataset.elainaRewrittenCss === rawCss) return;
  let nextCss = rawCss;
  if (hasUrl) {
    nextCss = rewriteCssUrls(nextCss, proxyConfig, baseUrl);
  }
  if (hasVh) {
    nextCss = rewriteViewportHeightUnitsInCss(nextCss);
  }
  st.dataset.elainaRewrittenCss = nextCss;
  if (nextCss !== rawCss) st.textContent = nextCss;
}

function scanDocumentHeadStyles(
  proxyConfig: SandboxProxyConfig,
  baseUrl: string | undefined,
): boolean {
  if (isSessionScriptHostMode || !document.head) return false;
  let changed = false;
  for (const st of Array.from(document.head.querySelectorAll<HTMLStyleElement>("style"))) {
    if (EXCLUDED_SESSION_STYLE_IDS.has(st.id)) continue;
    const before = st.textContent || "";
    rewriteStyleElementContent(st, proxyConfig, baseUrl);
    if ((st.textContent || "") !== before) {
      changed = true;
    }
  }
  return changed;
}

function scanSandboxMediaSubtree(
  container: ParentNode | Element,
  proxyConfig: SandboxProxyConfig,
  baseUrl: string | undefined,
  diagnostics: SandboxDiagnosticsCollector,
  rpc: SandboxRpcClient,
  allowHydrateStage = false,
): void {
  if (!allowHydrateStage && container instanceof Node && isInsideHydrateStage(container)) return;
  if (container instanceof HTMLImageElement) {
    bindSandboxImageElement(container, proxyConfig, baseUrl, diagnostics, rpc);
  } else if (container instanceof HTMLStyleElement) {
    if (!isSessionScriptHostMode) {
      rewriteStyleElementContent(container, proxyConfig, baseUrl);
    }
  } else if (container instanceof HTMLElement && container.hasAttribute("style")) {
    rewriteElementInlineStyleAttr(container, proxyConfig, baseUrl);
  }
  if ("querySelectorAll" in container) {
    for (const img of Array.from(container.querySelectorAll("img"))) {
      if (allowHydrateStage || !isInsideHydrateStage(img)) {
        bindSandboxImageElement(img as HTMLImageElement, proxyConfig, baseUrl, diagnostics, rpc);
      }
    }
    for (const el of Array.from(container.querySelectorAll("[style]"))) {
      if (el instanceof HTMLElement && (allowHydrateStage || !isInsideHydrateStage(el))) {
        rewriteElementInlineStyleAttr(el, proxyConfig, baseUrl);
      }
    }
    if (!isSessionScriptHostMode) {
      for (const st of Array.from(container.querySelectorAll("style"))) {
        if (st instanceof HTMLStyleElement && (allowHydrateStage || !isInsideHydrateStage(st))) {
          rewriteStyleElementContent(st, proxyConfig, baseUrl);
        }
      }
    }
  }
}

function qualifyHydratedSandboxAssetUrls(container: HTMLElement, proxyConfig: SandboxProxyConfig): void {
  if (!proxyConfig.proxyAvailable) return;
  const origin = window.location.origin;
  if (!origin || origin === "null") return;
  for (const img of Array.from(container.querySelectorAll("img[src]"))) {
    const src = img.getAttribute("src") || "";
    if (src.startsWith("/proxy?") || src.startsWith("/gallery?")) {
      img.setAttribute("src", `${origin}${src}`);
    }
  }
  for (const el of Array.from(container.querySelectorAll("[style]"))) {
    const rawStyle = el.getAttribute("style") || "";
    if (!rawStyle || (!rawStyle.includes("/proxy?") && !rawStyle.includes("/gallery?"))) continue;
    const nextStyle = rawStyle.replace(
      /url\(\s*(["']?)(\/(?:proxy|gallery)\?[^)"'\s]+)\1\s*\)/gi,
      (_m, q: string, rel: string) => `url(${q}${origin}${rel}${q})`,
    );
    if (nextStyle !== rawStyle) {
      el.setAttribute("style", nextStyle);
    }
  }
}

export function bootSandboxHost(): void {
  const params = new URLSearchParams(window.location.search);
  const instanceId = params.get("id") || "sandbox_default";
  const parentOrigin = params.get("parentOrigin") || "";

  const rpc = new SandboxRpcClient(instanceId, parentOrigin);
  const diagnostics = new SandboxDiagnosticsCollector((snapshot) => {
    rpc.post({ type: "elaina_sandbox_diagnostics", diagnostics: snapshot });
  });
  // Security hardening: strip/neutralize any Tauri globals injected into WebView2 subframes
  // before any card markup or script ever executes.
  const win = window as unknown as Record<string, unknown>;
  win.__elainaReportScriptError = (scriptName: string, err: unknown) => {
    diagnostics.reportError(String(scriptName || "script"), err);
  };
  const tauriLeak = neutralizeTauriGlobals();
  diagnostics.markTauriLeak(tauriLeak);

  let bridge: InstalledTavernBridge | null = null;
  let scriptsReady = false;
  const pendingBusMessages: Array<
    Extract<HostToSandboxMessage, { type: "elaina_sandbox_host_event" | "elaina_sandbox_peer_message" }>
  > = [];
  let activeStageTheme: TheaterStageSurfaceTheme | undefined;
  let activeCardAccent: CardAccentPalette | null | undefined;
  let activeProxyConfig: SandboxProxyConfig = {
    proxyAvailable: false,
    vendorBasePath: "/vendor",
  };

  // Expose offline-first ESM module shim resolver (`pinia`, `async-wait-until`, `vue`,
  // `zod`/`zod/v4`/`zod/v4/core`, `klona`, `/scripts/extensions.js`, `/script.js`)
  // and hook dynamic `<script type="module">` appends across ALL sandbox widgets.
  win.__elainaSafeDynamicImport = createSafeDynamicImport({
    ensureVueVendor: () =>
      ensureSandboxVendorLoaded("vue", activeProxyConfig.vendorBasePath, diagnostics),
    resolveUrl: (rawUrl) => rewriteSandboxResourceUrl(rawUrl, activeProxyConfig).url || rawUrl,
    onError: (spec, err) => diagnostics.reportError(`dynamicImport:${spec}`, err),
  });
  installDynamicModuleScriptHook();
  let resizeObserver: ResizeObserver | null = null;
  let mutationObserver: MutationObserver | null = null;
  let headStyleObserver: MutationObserver | null = null;
  let overlayObserver: MutationObserver | null = null;
  let sessionStyleObserver: MutationObserver | null = null;
  let sessionStyleDebounceTimer = 0;
  let earlyHealthTimer = 0;
  let settledHealthTimer = 0;
  let lastDomActivityAt = 0;
  let lastHealthWasEmpty = false;
  let settledHealthEmitted = false;
  let settledGraceUsed = false;
  let teardownDone = false;
  let lastEmittedSessionStylesSig = "";
  let sessionHasDomObserver = false;
  let sessionInjectedStyleCount = 0;
  let lastEmittedCapabilitySig = "";
  let lastEmittedOverlaySig = "";
  let sessionOverlayRafPending = false;
  let sessionOverlayBootTimers: number[] = [];
  let sessionOverlayPointerDown = false;
  let sessionOverlayDragging = false;
  let sessionOverlayPointerStart: { x: number; y: number } | null = null;
  const initialHostStyles = new WeakSet<HTMLStyleElement>();
  for (const st of Array.from(document.querySelectorAll<HTMLStyleElement>("style"))) {
    initialHostStyles.add(st);
  }

  const getSessionHydrationCapability = (): SandboxSessionHydrationCapability => ({
    hasDomObserver: sessionHasDomObserver,
    hasRenderListener: bridge?.hasRenderEventListeners() ?? false,
    injectedStyleCount: sessionInjectedStyleCount,
  });

  const formatCapabilitySig = (cap: SandboxSessionHydrationCapability): string =>
    `${cap.hasDomObserver ? 1 : 0}:${cap.hasRenderListener ? 1 : 0}:${cap.injectedStyleCount}`;

  const emitSessionHydrationCapabilityIfChanged = (force = false) => {
    if (!isSessionScriptHostMode || !scriptsReady) return;
    const capability = getSessionHydrationCapability();
    const sig = formatCapabilitySig(capability);
    if (!force && sig === lastEmittedCapabilitySig) return;
    lastEmittedCapabilitySig = sig;
    rpc.post({
      type: "elaina_session_hydration_capability",
      capability,
    });
  };

  onCardDomObserverAttached = () => {
    if (!sessionHasDomObserver) {
      sessionHasDomObserver = true;
      emitSessionHydrationCapabilityIfChanged();
    }
  };
  let heightRafPending = false;
  const scheduleReportHeight = () => {
    if (heightRafPending) return;
    heightRafPending = true;
    window.requestAnimationFrame(() => {
      heightRafPending = false;
      reportHeight(rpc);
    });
  };
  const overlayPinner = createFixedOverlayPinner(() => {
    scheduleReportHeight();
  });
  const onAnimOrTransitionEnd = (ev: Event) => {
    if (teardownDone) return;
    if (ev.target instanceof Node && isInsideHydrateStage(ev.target)) return;
    if (isSessionScriptHostMode) {
      scheduleSessionOverlayScan();
      return;
    }
    scheduleReportHeight();
  };
  document.addEventListener("animationend", onAnimOrTransitionEnd, true);
  document.addEventListener("transitionend", onAnimOrTransitionEnd, true);
  const onHostWindowResize = () => {
    if (teardownDone) return;
    if (isSessionScriptHostMode) {
      scheduleSessionOverlayScan();
      return;
    }
    overlayPinner.handleWindowResize();
    scheduleReportHeight();
  };
  window.addEventListener("resize", onHostWindowResize);

  const OVERLAY_SKIP_TAGS = new Set([
    "SCRIPT",
    "STYLE",
    "LINK",
    "META",
    "NOSCRIPT",
    "TEMPLATE",
    "AUDIO",
    "BR",
    "HR",
  ]);
  const OVERLAY_SKIP_IDS = new Set([
    "send_textarea",
    "send_but",
    "elaina-session-hydrate-stage",
  ]);

  const hasVisualSurface = (cs: CSSStyleDeclaration): boolean => {
    if (cs.backgroundImage && cs.backgroundImage !== "none") return true;
    const bf =
      cs.backdropFilter ||
      (cs as unknown as { webkitBackdropFilter?: string }).webkitBackdropFilter ||
      "";
    if (bf && bf !== "none") return true;
    const bg = (cs.backgroundColor || "").trim().toLowerCase();
    if (bg && bg !== "transparent") {
      const rgbaMatch = bg.match(/^rgba\(\s*\d+\s*,\s*\d+\s*,\s*\d+\s*,\s*([0-9.]+)\s*\)$/);
      if (rgbaMatch) {
        if (Number(rgbaMatch[1]) > 0.02) return true;
      } else {
        return true;
      }
    }
    return false;
  };

  const mergeOverlayRects = (raw: SandboxOverlayRect[], maxCount = 12): SandboxOverlayRect[] => {
    if (raw.length <= 1) return raw;
    const rects = raw.map((r) => ({ ...r }));
    let mergedAny = true;
    while (mergedAny && rects.length > 1) {
      mergedAny = false;
      for (let i = 0; i < rects.length; i += 1) {
        for (let j = i + 1; j < rects.length; j += 1) {
          const a = rects[i];
          const b = rects[j];
          const overlaps =
            a.left <= b.right + 4 &&
            a.right >= b.left - 4 &&
            a.top <= b.bottom + 4 &&
            a.bottom >= b.top - 4;
          if (overlaps) {
            a.left = Math.min(a.left, b.left);
            a.top = Math.min(a.top, b.top);
            a.right = Math.max(a.right, b.right);
            a.bottom = Math.max(a.bottom, b.bottom);
            rects.splice(j, 1);
            mergedAny = true;
            break;
          }
        }
        if (mergedAny) break;
      }
    }
    if (rects.length > maxCount) {
      let left = rects[0].left;
      let top = rects[0].top;
      let right = rects[0].right;
      let bottom = rects[0].bottom;
      for (let i = 1; i < rects.length; i += 1) {
        left = Math.min(left, rects[i].left);
        top = Math.min(top, rects[i].top);
        right = Math.max(right, rects[i].right);
        bottom = Math.max(bottom, rects[i].bottom);
      }
      return [{ left, top, right, bottom }];
    }
    return rects;
  };

  const collectSessionOverlayState = (): SandboxSessionOverlayState => {
    const empty: SandboxSessionOverlayState = {
      hasVisibleUi: false,
      fullViewport: false,
      dragging: false,
      rects: [],
    };
    if (!isSessionScriptHostMode || !document.body) return empty;
    const vw = Math.max(0, window.innerWidth || document.documentElement?.clientWidth || 0);
    const vh = Math.max(0, window.innerHeight || document.documentElement?.clientHeight || 0);
    if (vw < 32 || vh < 32) return empty;

    const rawRects: SandboxOverlayRect[] = [];
    let fullViewport = false;
    const viewportArea = vw * vh;
    const PAD = 8;

    const scanNode = (el: Element, depth: number, insidePositionedOverlay: boolean) => {
      if (depth > 14 || fullViewport) return;
      if (OVERLAY_SKIP_TAGS.has(el.tagName)) return;
      if (el.id && OVERLAY_SKIP_IDS.has(el.id)) return;
      if (isInsideHydrateStage(el)) return;
      const cs = window.getComputedStyle(el);
      if (cs.display === "none" || cs.visibility === "hidden") return;
      const opacity = Number.parseFloat(cs.opacity || "1");
      if (Number.isFinite(opacity) && opacity <= 0.01) return;

      const isPositionedOverlay = cs.position === "fixed" || cs.position === "absolute";
      const inOverlayLayer = insidePositionedOverlay || isPositionedOverlay;
      let capturedOwnRect = false;
      if (inOverlayLayer && cs.pointerEvents !== "none") {
        const rect = el.getBoundingClientRect();
        const clLeft = Math.max(0, Math.min(vw, rect.left));
        const clTop = Math.max(0, Math.min(vh, rect.top));
        const clRight = Math.max(0, Math.min(vw, rect.right));
        const clBottom = Math.max(0, Math.min(vh, rect.bottom));
        const w = clRight - clLeft;
        const h = clBottom - clTop;
        if (w >= 8 && h >= 8) {
          const areaRatio = (w * h) / viewportArea;
          if (areaRatio >= 0.65) {
            if (hasVisualSurface(cs) || el.tagName === "DIALOG") {
              fullViewport = true;
              return;
            }
            // Transparent full-viewport wrapper (`inset: 0`) — inspect interactive children inside.
          } else if (
            isPositionedOverlay ||
            hasVisualSurface(cs) ||
            el.tagName === "BUTTON" ||
            el.tagName === "A" ||
            el.tagName === "INPUT" ||
            el.tagName === "SELECT" ||
            el.tagName === "TEXTAREA" ||
            el.tagName === "IFRAME" ||
            el.tagName === "CANVAS" ||
            el.getAttribute("role") === "button" ||
            el.getAttribute("role") === "dialog"
          ) {
            rawRects.push({
              left: Math.max(0, Math.floor(clLeft - PAD)),
              top: Math.max(0, Math.floor(clTop - PAD)),
              right: Math.min(vw, Math.ceil(clRight + PAD)),
              bottom: Math.min(vh, Math.ceil(clBottom + PAD)),
            });
            capturedOwnRect = true;
          }
        }
      }

      // If this node was already captured as an interactive overlay surface, still scan children
      // only for out-of-flow fixed/absolute popovers that may extend beyond its bounds.
      const nextInsideOverlay = capturedOwnRect ? false : inOverlayLayer;
      const children = el.children;
      for (let i = 0; i < children.length; i += 1) {
        scanNode(children[i], depth + 1, nextInsideOverlay);
        if (fullViewport) return;
      }
    };

    const bodyChildren = document.body.children;
    for (let i = 0; i < bodyChildren.length; i += 1) {
      scanNode(bodyChildren[i], 0, false);
      if (fullViewport) break;
    }
    // Some session scripts (e.g. `HD.documentElement.appendChild(fab)`) attach floating FABs
    // and overlays directly onto `<html>` (`document.documentElement`) rather than `<body>`.
    if (!fullViewport && document.documentElement) {
      const rootChildren = document.documentElement.children;
      for (let i = 0; i < rootChildren.length; i += 1) {
        const child = rootChildren[i];
        if (child === document.head || child === document.body) continue;
        scanNode(child, 0, false);
        if (fullViewport) break;
      }
    }

    const merged = fullViewport ? [] : mergeOverlayRects(rawRects, 12);
    const hasVisibleUi = fullViewport || merged.length > 0;
    return {
      hasVisibleUi,
      fullViewport: fullViewport || (hasVisibleUi && sessionOverlayDragging),
      dragging: hasVisibleUi && sessionOverlayDragging,
      rects: merged,
    };
  };

  const emitSessionOverlayStateNow = () => {
    if (!isSessionScriptHostMode || teardownDone) return;
    const overlay = collectSessionOverlayState();
    const sig = `${overlay.hasVisibleUi ? 1 : 0}:${overlay.fullViewport ? 1 : 0}:${overlay.dragging ? 1 : 0}:${overlay.rects
      .map((r) => `${r.left},${r.top},${r.right},${r.bottom}`)
      .join(";")}`;
    if (sig === lastEmittedOverlaySig) return;
    lastEmittedOverlaySig = sig;
    rpc.post({
      type: "elaina_session_overlay_state",
      overlay,
    });
  };

  const scheduleSessionOverlayScan = () => {
    if (!isSessionScriptHostMode || teardownDone) return;
    if (sessionOverlayRafPending) return;
    sessionOverlayRafPending = true;
    window.requestAnimationFrame(() => {
      sessionOverlayRafPending = false;
      emitSessionOverlayStateNow();
    });
  };

  const onSessionOverlayPointerDown = (ev: PointerEvent) => {
    if (!isSessionScriptHostMode || teardownDone) return;
    sessionOverlayPointerDown = true;
    sessionOverlayPointerStart = { x: ev.clientX, y: ev.clientY };
    sessionOverlayDragging = true;
    emitSessionOverlayStateNow();
  };
  const onSessionOverlayPointerMove = (ev: PointerEvent) => {
    if (!isSessionScriptHostMode || teardownDone || !sessionOverlayPointerDown) return;
    if (
      !sessionOverlayDragging &&
      sessionOverlayPointerStart &&
      (Math.abs(ev.clientX - sessionOverlayPointerStart.x) > 3 ||
        Math.abs(ev.clientY - sessionOverlayPointerStart.y) > 3)
    ) {
      sessionOverlayDragging = true;
      emitSessionOverlayStateNow();
    }
  };
  const endSessionOverlayPointer = () => {
    if (!isSessionScriptHostMode || teardownDone) return;
    const wasActive = sessionOverlayPointerDown || sessionOverlayDragging;
    sessionOverlayPointerDown = false;
    sessionOverlayDragging = false;
    sessionOverlayPointerStart = null;
    if (wasActive) {
      // Wait one frame + snap-transition window before tightening clip-path.
      scheduleSessionOverlayScan();
      window.setTimeout(() => scheduleSessionOverlayScan(), 260);
    }
  };
  const onSessionOverlayClick = () => {
    if (!isSessionScriptHostMode || teardownDone) return;
    scheduleSessionOverlayScan();
    window.setTimeout(() => scheduleSessionOverlayScan(), 80);
  };
  window.addEventListener("pointerdown", onSessionOverlayPointerDown, true);
  window.addEventListener("pointermove", onSessionOverlayPointerMove, true);
  window.addEventListener("pointerup", endSessionOverlayPointer, true);
  window.addEventListener("pointercancel", endSessionOverlayPointer, true);
  window.addEventListener("blur", endSessionOverlayPointer);
  document.addEventListener("click", onSessionOverlayClick, true);

  const collectAndEmitSessionStyles = () => {
    if (!isSessionScriptHostMode) return;
    const styles: string[] = [];
    const collectFrom = (container: Element | null) => {
      if (!container) return;
      for (const st of Array.from(container.querySelectorAll<HTMLStyleElement>("style"))) {
        if (EXCLUDED_SESSION_STYLE_IDS.has(st.id)) continue;
        if (initialHostStyles.has(st)) continue;
        if (st.dataset.elainaScriptHostStatic === "1") continue;
        if (isInsideHydrateStage(st)) continue;
        const css = (st.textContent || "").trim();
        if (css.length > 0) styles.push(css);
      }
    };
    collectFrom(document.head);
    collectFrom(document.body);
    const nextCount = styles.length;
    const countChanged = nextCount !== sessionInjectedStyleCount;
    sessionInjectedStyleCount = nextCount;
    const sig = styles.join("\u0000");
    if (sig !== lastEmittedSessionStylesSig) {
      lastEmittedSessionStylesSig = sig;
      rpc.post({
        type: "elaina_session_injected_styles",
        styles,
      });
    }
    if (countChanged) {
      emitSessionHydrationCapabilityIfChanged();
    }
  };

  const scheduleSessionStyleHarvest = () => {
    if (!isSessionScriptHostMode) return;
    if (sessionStyleDebounceTimer) {
      window.clearTimeout(sessionStyleDebounceTimer);
    }
    sessionStyleDebounceTimer = window.setTimeout(() => {
      sessionStyleDebounceTimer = 0;
      collectAndEmitSessionStyles();
    }, 40);
  };

  const handleSessionHydrateRequest = async (
    requestId: string,
    fragments: Record<string, string>,
    messageId?: number,
  ): Promise<void> => {
    const safeInput =
      fragments && typeof fragments === "object" ? fragments : ({} as Record<string, string>);
    const createdNodes: Array<{ fragKey: string; mes: HTMLElement; mesText: HTMLElement }> = [];
    try {
      const chatEl = ensureSessionHydrateChatContainer();
      const entries = Object.entries(safeInput);
      if (!chatEl || entries.length === 0) {
        rpc.post({
          type: "elaina_session_hydrate_response",
          requestId,
          fragments: { ...safeInput },
        });
        return;
      }
      const mesId =
        typeof messageId === "number" && Number.isFinite(messageId)
          ? Math.max(0, Math.floor(messageId))
          : 0;
      for (const [fragKey, html] of entries) {
        const mes = document.createElement("div");
        mes.className = "mes";
        mes.setAttribute("mesid", String(mesId));
        mes.setAttribute("is_user", "false");
        mes.setAttribute("is_system", "false");
        mes.dataset.elainaHydrateReq = requestId;
        const mesText = document.createElement("div");
        mesText.className = "mes_text";
        mesText.dataset.elainaFragKey = fragKey;
        mesText.innerHTML = typeof html === "string" ? html : "";
        mes.appendChild(mesText);
        chatEl.appendChild(mes);
        createdNodes.push({ fragKey, mes, mesText });
      }

      // Adaptive MutationObserver quiet-window settle (min 75ms, reset 30ms on stage mutation,
      // hard cap 220ms) paired with render-event dispatch so both MutationObserver hydrators
      // and MO=false render-event hydrators finish mutating `.mes_text` cleanly.
      const MIN_SETTLE_MS = 75;
      const QUIET_RESET_MS = 30;
      const MAX_SETTLE_MS = 220;
      const startTime = Date.now();
      const minDeadline = startTime + MIN_SETTLE_MS;
      const hardDeadline = startTime + MAX_SETTLE_MS;

      let stageObserver: MutationObserver | null = null;
      let settleTimer = 0;
      let hardCapTimer = 0;
      const settlePromise = new Promise<void>((resolve) => {
        let settled = false;
        const finish = () => {
          if (settled) return;
          settled = true;
          if (settleTimer) window.clearTimeout(settleTimer);
          if (hardCapTimer) window.clearTimeout(hardCapTimer);
          stageObserver?.disconnect();
          stageObserver = null;
          resolve();
        };
        const scheduleAt = (targetTs: number) => {
          if (settled) return;
          if (settleTimer) window.clearTimeout(settleTimer);
          const delay = Math.max(0, targetTs - Date.now());
          settleTimer = window.setTimeout(finish, delay);
        };
        if (typeof MutationObserver !== "undefined") {
          stageObserver = new MutationObserver(() => {
            const now = Date.now();
            const nextTarget = Math.min(hardDeadline, Math.max(minDeadline, now + QUIET_RESET_MS));
            scheduleAt(nextTarget);
          });
          elainaInternalObservers.add(stageObserver);
          stageObserver.observe(chatEl, {
            childList: true,
            subtree: true,
            attributes: true,
            characterData: true,
          });
        }
        hardCapTimer = window.setTimeout(finish, MAX_SETTLE_MS);
        scheduleAt(minDeadline);
      });

      bridge?.emitEvent("character_message_rendered", mesId, [mesId]);
      bridge?.emitEvent("message_rendered", mesId, [mesId]);

      await settlePromise;

      const hydrated: Record<string, string> = {};
      for (const item of createdNodes) {
        scanSandboxMediaSubtree(item.mesText, activeProxyConfig, undefined, diagnostics, rpc, true);
        qualifyHydratedSandboxAssetUrls(item.mesText, activeProxyConfig);
        hydrated[item.fragKey] = item.mesText.innerHTML;
      }
      rpc.post({
        type: "elaina_session_hydrate_response",
        requestId,
        fragments: hydrated,
      });
    } catch {
      rpc.post({
        type: "elaina_session_hydrate_response",
        requestId,
        fragments: { ...safeInput },
      });
    } finally {
      for (const item of createdNodes) {
        try {
          item.mes.remove();
        } catch {
          // ignore cleanup errors
        }
      }
    }
  };

  // Unified right-click bridge: suppress Chromium's default web context menu inside every sandbox
  // iframe and delegate to Theater's themed context menu (while preserving Shift+Right-Click for
  // dev tools and any card script that explicitly handles contextmenu with preventDefault).
  const SANDBOX_TEXT_INPUT_TYPES = new Set([
    "",
    "text",
    "search",
    "url",
    "tel",
    "email",
    "password",
    "number",
  ]);
  type SandboxTextControl = HTMLInputElement | HTMLTextAreaElement;
  let lastContextEdit: {
    el: HTMLElement;
    control: SandboxTextControl | null;
    range: [number, number] | null;
    savedRange: Range | null;
  } | null = null;

  const resolveSandboxEditable = (target: EventTarget | null): HTMLElement | null => {
    if (!(target instanceof Element)) return null;
    const el = target.closest<HTMLElement>("input, textarea, [contenteditable]");
    if (!el) return null;
    if (el instanceof HTMLInputElement) {
      return SANDBOX_TEXT_INPUT_TYPES.has(el.type.toLowerCase()) ? el : null;
    }
    if (el instanceof HTMLTextAreaElement) return el;
    return el.isContentEditable ? el : null;
  };

  window.addEventListener("contextmenu", (event: MouseEvent) => {
    if (event.shiftKey || event.defaultPrevented) return;
    event.preventDefault();

    const el = resolveSandboxEditable(event.target);
    const control =
      el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement ? el : null;
    let range: [number, number] | null = null;
    if (control) {
      try {
        if (control.selectionStart !== null && control.selectionEnd !== null) {
          range = [control.selectionStart, control.selectionEnd];
        }
      } catch {
        range = null;
      }
    }
    const sel = window.getSelection();
    const savedRange =
      !control && sel && sel.rangeCount > 0 ? sel.getRangeAt(0).cloneRange() : null;
    const selectedText = control
      ? range
        ? control.value.slice(range[0], range[1])
        : ""
      : sel && !sel.isCollapsed
        ? sel.toString().trim()
        : "";
    const readOnly = control ? control.readOnly || control.disabled : false;

    lastContextEdit = el ? { el, control, range, savedRange } : null;

    const targetEl = event.target instanceof Element ? event.target : null;
    const imgEl = targetEl ? targetEl.closest("img") : null;
    const linkEl = targetEl ? targetEl.closest("a[href]") : null;
    let rawImgSrc = imgEl ? imgEl.currentSrc || imgEl.src || "" : "";
    if (rawImgSrc && rawImgSrc.includes("/proxy?")) {
      try {
        const parsed = new URL(rawImgSrc, window.location.href);
        const orig = parsed.searchParams.get("url");
        if (orig) rawImgSrc = orig;
      } catch {
        // keep rawImgSrc
      }
    }
    const imageSrc = rawImgSrc.trim() || undefined;
    const imageAlt = imgEl?.alt?.trim() || undefined;
    const linkHref = linkEl?.getAttribute("href")?.trim() || undefined;

    rpc.post({
      type: "elaina_sandbox_contextmenu",
      clientX: Math.round(event.clientX),
      clientY: Math.round(event.clientY),
      editable: Boolean(el),
      readOnly,
      hasSelection: selectedText.length > 0,
      selectedText: selectedText.slice(0, 4000),
      imageSrc,
      imageAlt,
      linkHref,
    });
  });

  // Notify parent when user clicks/taps inside the iframe so any open host context menu
  // dismisses immediately instead of sticking open when focus stays in the sandbox.
  const notifyParentPointerDown = () => {
    rpc.post({
      type: "elaina_sandbox_custom_event",
      eventName: "__elaina_sandbox_pointerdown",
      payload: null,
    });
  };
  window.addEventListener("pointerdown", notifyParentPointerDown, true);
  window.addEventListener("mousedown", notifyParentPointerDown, true);

  if (typeof MutationObserver !== "undefined") {
    // Document-level: cards may append overlays to <body> outside the mount root.
    // Feed ONLY newly added (including nested modal descendants) or style/class-mutated elements
    // to `overlayPinner` so animated Vue/React cards never trigger O(N) `querySelectorAll("*")` forced reflows.
    overlayObserver = new MutationObserver((mutations) => {
      const candidates: HTMLElement[] = [];
      let hadRemovalWhilePinned = false;
      for (const m of mutations) {
        if (m.type === "attributes" && m.target instanceof HTMLElement) {
          if (!isInsideHydrateStage(m.target)) {
            candidates.push(m.target);
          }
        } else if (m.type === "childList") {
          for (const added of Array.from(m.addedNodes)) {
            if (added instanceof HTMLElement && !isInsideHydrateStage(added)) {
              candidates.push(added);
              for (const desc of Array.from(
                added.querySelectorAll<HTMLElement>(OVERLAY_CANDIDATE_SELECTOR),
              )) {
                if (!isInsideHydrateStage(desc)) {
                  candidates.push(desc);
                }
              }
            }
          }
          if (m.removedNodes.length > 0 && overlayPinner.hasPinned()) {
            hadRemovalWhilePinned = true;
          }
        }
      }
      if (candidates.length > 0 || hadRemovalWhilePinned) {
        overlayPinner.schedule(candidates.length > 0 ? candidates : undefined, false);
        if (transientModalExpanded || overlayPinner.hasPinned()) {
          scheduleReportHeight();
        }
      }
    });
    elainaInternalObservers.add(overlayObserver);
    overlayObserver.observe(document.documentElement, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["style", "class", "open", "hidden"],
    });
  }

  const handleRenderFallbackError = (msg: string) => {
    const liveRoot = getLiveMountRoot();
    if (
      liveRoot &&
      !liveRoot.innerText.trim() &&
      !liveRoot.querySelector("img, svg, canvas")
    ) {
      // Non-destructively append diagnostic banner (preserving `#app` for async mounts) and report health.
      if (!liveRoot.querySelector("[data-elaina-error-banner='1']")) {
        const snap = diagnostics.getSnapshot();
        const banner = document.createElement("div");
        banner.setAttribute("data-elaina-error-banner", "1");
        banner.style.cssText =
          "margin:10px;padding:10px 12px;border:1px solid rgba(180,120,76,0.5);border-radius:8px;background:#FBF4E7;color:#6E3822;font-size:12px;";
        banner.textContent = `▲ 卡内前端脚本异常：${msg}${
          snap.failedUrls.length > 0 ? `（未加载资源：${snap.failedUrls.join(", ")}）` : ""
        }`;
        liveRoot.appendChild(banner);
      }
      reportHeight(rpc);
      rpc.post({
        type: "elaina_sandbox_health",
        health: measureSandboxHealth(liveRoot, diagnostics, "early"),
      });
    }
  };

  window.addEventListener("error", (ev) => {
    const currentEl = document.currentScript;
    const attrName =
      currentEl instanceof Element
        ? currentEl.getAttribute("data-script-name")?.trim() ||
          currentEl.getAttribute("data-elaina-script-name")?.trim() ||
          currentEl.getAttribute("data-script-id")?.trim() ||
          currentEl.getAttribute("data-elaina-session-script")?.trim() ||
          ""
        : "";
    const resolvedName = attrName || activeExecutingScriptName;
    if (!resolvedName) return;
    ev.stopImmediatePropagation();
    const errObj = ev?.error;
    const baseMsg =
      errObj instanceof Error
        ? errObj.message
          ? `${errObj.name}: ${errObj.message}`
          : errObj.name || "Error"
        : String(ev?.message ?? "Script execution error");
    const loc =
      ev?.filename || (typeof ev?.lineno === "number" && ev.lineno > 0)
        ? ` @ ${ev?.filename || "inline"}:${ev?.lineno ?? 0}${
            typeof ev?.colno === "number" && ev.colno > 0 ? `:${ev.colno}` : ""
          }`
        : "";
    const formatted = `[${resolvedName}] ${baseMsg}${loc}`.slice(0, 480);
    diagnostics.recordScriptError(formatted);
    handleRenderFallbackError(formatted);
  });

  diagnostics.installGlobalTraps(handleRenderFallbackError);

  const patchJqueryLoad = () => {
    const jq = win.jQuery as
      | { fn?: { load?: unknown; __elainaPatchedLoad?: boolean } }
      | undefined;
    if (!jq?.fn || jq.fn.__elainaPatchedLoad) return;
    jq.fn.__elainaPatchedLoad = true;
    jq.fn.load = function elainaPatchedLoad(
      this: ArrayLike<HTMLElement>,
      rawUrl: string,
      cb?: (text: string, status: string) => void,
    ) {
      if (typeof rawUrl !== "string" || !rawUrl.trim()) return this;
      const absUrl = resolveRemoteUrl(rawUrl.trim());
      const targets = Array.from(this);
      for (const target of targets) {
        target.innerHTML =
          '<div style="padding:16px 12px;text-align:center;color:#7B644D;font-size:12px;">正在加载远程卡内界面……</div>';
        reportHeight(rpc);
        const rewritten = rewriteSandboxResourceUrl(absUrl, activeProxyConfig);
        fetch(rewritten.url, { credentials: "same-origin" })
          .then((res) => {
            if (!res.ok) throw new Error(`HTTP ${res.status} ${res.statusText || ""}`);
            return res.text();
          })
          .then(async (htmlText) => {
            await mountHtmlFragmentInto(
              target,
              htmlText,
              absUrl,
              activeProxyConfig,
              diagnostics,
              rpc,
              patchJqueryLoad,
            );
            if (typeof cb === "function") {
              try {
                cb.call(target, htmlText, "success");
              } catch (err) {
                diagnostics.recordScriptError(err instanceof Error ? err.message : String(err));
              }
            }
          })
          .catch((err) => {
            const detail = err instanceof Error ? err.message : String(err);
            diagnostics.recordFailedUrl(absUrl);
            renderLoadError(target, absUrl, detail, rpc);
            if (typeof cb === "function") {
              try {
                cb.call(target, "", "error");
              } catch {
                // ignore callback error
              }
            }
          });
      }
      return this;
    };
  };

  const deliverBusMessage = (
    msg: Extract<
      HostToSandboxMessage,
      { type: "elaina_sandbox_host_event" | "elaina_sandbox_peer_message" }
    >,
  ) => {
    if (msg.type === "elaina_sandbox_host_event") {
      bridge?.emitEvent(msg.eventName, msg.payload, msg.args);
      if (msg.eventName && !msg.eventName.startsWith("__elaina_")) {
        try {
          const ev = new CustomEvent(msg.eventName, { detail: msg.payload });
          (ev as unknown as { __elainaRelayed?: boolean }).__elainaRelayed = true;
          window.dispatchEvent(ev);
        } catch {
          // ignore invalid custom event names
        }
      }
    } else if (msg.type === "elaina_sandbox_peer_message") {
      try {
        window.dispatchEvent(
          new MessageEvent("message", {
            data: msg.payload,
            origin: window.location.origin,
          }),
        );
      } catch (err) {
        diagnostics.reportError("peer_message", err);
      }
    }
  };

  const handleMount = async (
    html: string,
    seed: SandboxSeedContext,
    proxyAvailable: boolean,
    vendorBasePath: string,
  ) => {
    scriptsReady = false;
    isFixedViewportAppActive = false;
    transientModalExpanded = false;
    cardDeclaresPercentRootHeight = false;
    isSessionScriptHostMode = false;
    lastReportedHeight = 0;
    lastReportedContentInsetRight = -1;
    lastEmittedSessionStylesSig = "";
    sessionHasDomObserver = false;
    sessionInjectedStyleCount = 0;
    lastEmittedCapabilitySig = "";
    if (sessionStyleDebounceTimer) {
      window.clearTimeout(sessionStyleDebounceTimer);
      sessionStyleDebounceTimer = 0;
    }
    if (sessionStyleObserver) {
      sessionStyleObserver.disconnect();
      sessionStyleObserver = null;
    }
    const resetRoot = document.getElementById("elaina-sandbox-root");
    if (resetRoot) {
      delete resetRoot.dataset.elainaPercentRootPromoted;
      resetRoot.style.minHeight = "";
      resetRoot.style.height = "";
      resetRoot.style.overflowX = "";
    }
    activeProxyConfig = {
      proxyAvailable,
      vendorBasePath,
      localGallery: seed.localGallery ?? null,
    };
    configureSandboxProxyRouter(activeProxyConfig);
    activeStageTheme = seed.stageTheme;
    activeCardAccent = seed.cardAccent;
    applySandboxStageTheme(activeStageTheme, activeCardAccent);

    if (!bridge) {
      installVirtualParentDomShim(rpc);
      bridge = installTavernBridge(seed, rpc, diagnostics, {
        onRenderListenerRegistered: () => emitSessionHydrationCapabilityIfChanged(),
        onRenderListenerChanged: () => emitSessionHydrationCapabilityIfChanged(),
      });
    } else {
      bridge.patchSeed(seed);
    }

    const initialMountTarget = getLiveMountRoot();
    if (initialMountTarget) {
      await mountHtmlFragmentInto(
        initialMountTarget,
        html,
        undefined,
        activeProxyConfig,
        diagnostics,
        rpc,
        patchJqueryLoad,
      );
    }

    // Flush one microtask turn so async IIFEs inside mounted scripts finish registering listeners.
    await Promise.resolve();
    const postMountRoot = getLiveMountRoot();
    if (postMountRoot && postMountRoot !== initialMountTarget) {
      // A widget script replaced `document.body.innerHTML` (detaching `#elaina-sandbox-root`);
      // rescan the new live subtree so media proxy and vh rewrites apply to the replaced DOM.
      scanSandboxMediaSubtree(postMountRoot, activeProxyConfig, undefined, diagnostics, rpc);
      reportHeight(rpc);
    }
    isSessionScriptHostMode = Boolean(document.getElementById("elaina-script-host-slot"));
    if (isSessionScriptHostMode) {
      ensureSessionHydrateChatContainer();
      collectAndEmitSessionStyles();
      if (typeof MutationObserver !== "undefined" && !sessionStyleObserver) {
        sessionStyleObserver = new MutationObserver((mutations) => {
          let styleTouched = false;
          for (const m of mutations) {
            if (m.type === "characterData") {
              if (m.target.parentElement instanceof HTMLStyleElement) {
                styleTouched = true;
                break;
              }
            } else if (m.type === "childList") {
              if (m.target instanceof HTMLStyleElement) {
                styleTouched = true;
                break;
              }
              for (const node of [...Array.from(m.addedNodes), ...Array.from(m.removedNodes)]) {
                if (
                  node instanceof HTMLStyleElement ||
                  (node instanceof Element &&
                    !isInsideHydrateStage(node) &&
                    node.querySelector("style") !== null)
                ) {
                  styleTouched = true;
                  break;
                }
              }
              if (styleTouched) break;
            }
          }
          if (styleTouched) {
            scheduleSessionStyleHarvest();
          }
        });
        elainaInternalObservers.add(sessionStyleObserver);
        if (document.head) {
          sessionStyleObserver.observe(document.head, {
            childList: true,
            subtree: true,
            characterData: true,
          });
        }
        if (document.body) {
          sessionStyleObserver.observe(document.body, {
            childList: true,
            subtree: true,
            characterData: true,
          });
        }
      }
    }
    while (pendingBusMessages.length > 0) {
      const queued = pendingBusMessages.shift();
      if (queued) deliverBusMessage(queued);
    }
    const initialCapability = isSessionScriptHostMode
      ? getSessionHydrationCapability()
      : undefined;
    if (initialCapability) {
      lastEmittedCapabilitySig = formatCapabilitySig(initialCapability);
    }
    scriptsReady = true;
    rpc.post(
      initialCapability
        ? {
            type: "elaina_sandbox_scripts_ready",
            sessionHydrationCapability: initialCapability,
          }
        : { type: "elaina_sandbox_scripts_ready" },
    );
    if (!isSessionScriptHostMode) {
      overlayPinner.schedule(undefined, true);
    } else {
      scheduleSessionOverlayScan();
      for (const timer of sessionOverlayBootTimers) {
        window.clearTimeout(timer);
      }
      sessionOverlayBootTimers = [150, 600, 1500].map((delay) =>
        window.setTimeout(() => scheduleSessionOverlayScan(), delay),
      );
    }

    if (typeof ResizeObserver !== "undefined" && !resizeObserver) {
      resizeObserver = new ResizeObserver(() => {
        if (isSessionScriptHostMode) {
          scheduleSessionOverlayScan();
        } else {
          scheduleReportHeight();
        }
      });
      activeResizeObserver = resizeObserver;
      if (postMountRoot) {
        resizeObserver.observe(postMountRoot);
      }
      if (document.body && document.body !== postMountRoot) {
        resizeObserver.observe(document.body);
      }
    }
    if (
      !isSessionScriptHostMode &&
      typeof MutationObserver !== "undefined" &&
      !headStyleObserver &&
      document.head
    ) {
      headStyleObserver = new MutationObserver((mutations) => {
        let styleUpdated = false;
        for (const m of mutations) {
          if (m.type === "characterData" && m.target.parentElement instanceof HTMLStyleElement) {
            const st = m.target.parentElement;
            if (!EXCLUDED_SESSION_STYLE_IDS.has(st.id)) {
              const before = st.textContent || "";
              rewriteStyleElementContent(st, activeProxyConfig, undefined);
              if ((st.textContent || "") !== before) styleUpdated = true;
            }
          } else if (m.type === "childList") {
            if (m.target instanceof HTMLStyleElement && !EXCLUDED_SESSION_STYLE_IDS.has(m.target.id)) {
              const before = m.target.textContent || "";
              rewriteStyleElementContent(m.target, activeProxyConfig, undefined);
              if ((m.target.textContent || "") !== before) styleUpdated = true;
            }
            for (const added of Array.from(m.addedNodes)) {
              if (added instanceof HTMLStyleElement && !EXCLUDED_SESSION_STYLE_IDS.has(added.id)) {
                const before = added.textContent || "";
                rewriteStyleElementContent(added, activeProxyConfig, undefined);
                if ((added.textContent || "") !== before) styleUpdated = true;
              }
            }
          }
        }
        if (styleUpdated) {
          scheduleReportHeight();
        }
      });
      elainaInternalObservers.add(headStyleObserver);
      headStyleObserver.observe(document.head, {
        childList: true,
        subtree: true,
        characterData: true,
      });
    }
    const maybeRecoverHealthOnLateContent = () => {
      if (teardownDone || !lastHealthWasEmpty) return;
      const nextHealth = measureSandboxHealth(
        getLiveMountRoot(),
        diagnostics,
        settledHealthEmitted ? "settled" : "early",
      );
      if (!nextHealth.emptyRender) {
        lastHealthWasEmpty = false;
        rpc.post({ type: "elaina_sandbox_health", health: nextHealth });
      }
    };
    onContentHeightVisible = () => {
      maybeRecoverHealthOnLateContent();
    };
    const mutationObserveTarget = isSessionScriptHostMode
      ? (document.documentElement ?? document.body ?? postMountRoot)
      : (document.body ?? postMountRoot);
    if (typeof MutationObserver !== "undefined" && !mutationObserver && mutationObserveTarget) {
      mutationObserver = new MutationObserver((mutations) => {
        let shouldReportHeight = false;
        for (const m of mutations) {
          if (m.type === "attributes" && m.target instanceof HTMLElement) {
            if (isInsideHydrateStage(m.target)) continue;
            shouldReportHeight = true;
            if (m.attributeName === "src" && m.target instanceof HTMLImageElement) {
              bindSandboxImageElement(m.target, activeProxyConfig, undefined, diagnostics, rpc);
            } else if (m.attributeName === "style") {
              rewriteElementInlineStyleAttr(m.target, activeProxyConfig, undefined);
            }
          } else if (m.type === "childList") {
            if (isInsideHydrateStage(m.target)) continue;
            shouldReportHeight = true;
            for (const added of Array.from(m.addedNodes)) {
              if (added instanceof Element && !isInsideHydrateStage(added)) {
                scanSandboxMediaSubtree(added, activeProxyConfig, undefined, diagnostics, rpc);
              }
            }
          }
        }
        if (shouldReportHeight) {
          lastDomActivityAt = Date.now();
          if (isSessionScriptHostMode) {
            scheduleSessionOverlayScan();
          } else {
            scheduleReportHeight();
          }
          if (lastHealthWasEmpty) {
            window.requestAnimationFrame(maybeRecoverHealthOnLateContent);
          }
        }
      });
      elainaInternalObservers.add(mutationObserver);
      mutationObserver.observe(mutationObserveTarget, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["style", "class", "open", "hidden", "src"],
      });
    }
    rpc.post({ type: "elaina_sandbox_diagnostics", diagnostics: diagnostics.getSnapshot() });
    lastHealthWasEmpty = false;
    settledHealthEmitted = false;
    settledGraceUsed = false;
    lastDomActivityAt = Date.now();
    const hasPendingAsyncMount = (): boolean => {
      if (document.readyState !== "complete") return true;
      if (Date.now() - lastDomActivityAt < 1200) return true;
      const pendingLinks = document.head
        ? Array.from(document.head.querySelectorAll<HTMLLinkElement>("link[rel='stylesheet']")).some(
            (lnk) => !lnk.sheet,
          )
        : false;
      if (pendingLinks) return true;
      return false;
    };
    const emitSettledHealth = () => {
      settledHealthTimer = 0;
      if (teardownDone) return;
      const report = measureSandboxHealth(getLiveMountRoot(), diagnostics, "settled");
      if (
        report.emptyRender &&
        report.scriptErrorCount === 0 &&
        !settledGraceUsed &&
        hasPendingAsyncMount()
      ) {
        settledGraceUsed = true;
        settledHealthTimer = window.setTimeout(emitSettledHealth, 2500);
        return;
      }
      settledHealthEmitted = true;
      lastHealthWasEmpty = report.emptyRender;
      rpc.post({
        type: "elaina_sandbox_health",
        health: report,
      });
    };
    if (earlyHealthTimer) window.clearTimeout(earlyHealthTimer);
    if (settledHealthTimer) window.clearTimeout(settledHealthTimer);
    earlyHealthTimer = window.setTimeout(() => {
      earlyHealthTimer = 0;
      if (teardownDone) return;
      const report = measureSandboxHealth(getLiveMountRoot(), diagnostics, "early");
      lastHealthWasEmpty = report.emptyRender;
      rpc.post({
        type: "elaina_sandbox_health",
        health: report,
      });
    }, 900);
    settledHealthTimer = window.setTimeout(emitSettledHealth, 4500);
  };

  let hasReceivedMount = false;
  let readyRetryTimer = 0;
  let rpcUnsubscribe: (() => void) | null = null;

  const performTeardown = () => {
    if (teardownDone) return;
    teardownDone = true;
    scriptsReady = false;
    pendingBusMessages.length = 0;
    if (readyRetryTimer) {
      window.clearInterval(readyRetryTimer);
      readyRetryTimer = 0;
    }
    if (sessionStyleDebounceTimer) {
      window.clearTimeout(sessionStyleDebounceTimer);
      sessionStyleDebounceTimer = 0;
    }
    if (earlyHealthTimer) {
      window.clearTimeout(earlyHealthTimer);
      earlyHealthTimer = 0;
    }
    if (settledHealthTimer) {
      window.clearTimeout(settledHealthTimer);
      settledHealthTimer = 0;
    }
    try {
      resizeObserver?.disconnect();
    } catch {
      // ignore
    }
    resizeObserver = null;
    activeResizeObserver = null;
    onContentHeightVisible = null;
    try {
      mutationObserver?.disconnect();
    } catch {
      // ignore
    }
    mutationObserver = null;
    for (const timer of sessionOverlayBootTimers) {
      window.clearTimeout(timer);
    }
    sessionOverlayBootTimers = [];
    sessionOverlayPointerDown = false;
    sessionOverlayDragging = false;
    sessionOverlayPointerStart = null;
    try {
      document.removeEventListener("animationend", onAnimOrTransitionEnd, true);
      document.removeEventListener("transitionend", onAnimOrTransitionEnd, true);
      document.removeEventListener("click", onSessionOverlayClick, true);
      window.removeEventListener("resize", onHostWindowResize);
      window.removeEventListener("pointerdown", onSessionOverlayPointerDown, true);
      window.removeEventListener("pointermove", onSessionOverlayPointerMove, true);
      window.removeEventListener("pointerup", endSessionOverlayPointer, true);
      window.removeEventListener("pointercancel", endSessionOverlayPointer, true);
      window.removeEventListener("blur", endSessionOverlayPointer);
    } catch {
      // ignore
    }
    try {
      headStyleObserver?.disconnect();
    } catch {
      // ignore
    }
    headStyleObserver = null;
    try {
      overlayObserver?.disconnect();
    } catch {
      // ignore
    }
    overlayObserver = null;
    try {
      sessionStyleObserver?.disconnect();
    } catch {
      // ignore
    }
    sessionStyleObserver = null;
    try {
      bridge?.dispose?.();
    } catch {
      // ignore
    }
    try {
      for (const media of Array.from(document.querySelectorAll<HTMLMediaElement>("audio, video"))) {
        try {
          media.pause();
          media.removeAttribute("src");
          media.load();
        } catch {
          // ignore
        }
      }
    } catch {
      // ignore
    }
    try {
      rpcUnsubscribe?.();
    } catch {
      // ignore
    }
    rpcUnsubscribe = null;
  };
  window.addEventListener("pagehide", performTeardown, { once: true });

  rpcUnsubscribe = rpc.listen((msg: HostToSandboxMessage) => {
    if ((msg as { type?: string }).type === "elaina_sandbox_teardown") {
      performTeardown();
      return;
    }
    if (msg.type === "elaina_sandbox_mount") {
      hasReceivedMount = true;
      if (readyRetryTimer) {
        window.clearInterval(readyRetryTimer);
        readyRetryTimer = 0;
      }
      void handleMount(msg.html, msg.seed, msg.proxyAvailable, msg.vendorBasePath);
    } else if (msg.type === "elaina_sandbox_patch_state") {
      if (msg.seed.stageTheme !== undefined || "cardAccent" in msg.seed) {
        if (msg.seed.stageTheme !== undefined) activeStageTheme = msg.seed.stageTheme;
        if ("cardAccent" in msg.seed) activeCardAccent = msg.seed.cardAccent;
        applySandboxStageTheme(activeStageTheme, activeCardAccent);
      }
      if ("localGallery" in msg.seed) {
        const prevGalleryKey = JSON.stringify(activeProxyConfig.localGallery ?? null);
        const nextGalleryKey = JSON.stringify(msg.seed.localGallery ?? null);
        if (prevGalleryKey !== nextGalleryKey) {
          activeProxyConfig = {
            ...activeProxyConfig,
            localGallery: msg.seed.localGallery ?? null,
          };
          configureSandboxProxyRouter(activeProxyConfig);
          const liveRoot = getLiveMountRoot();
          if (liveRoot) {
            scanSandboxMediaSubtree(liveRoot, activeProxyConfig, undefined, diagnostics, rpc);
          }
        }
      }
      bridge?.patchSeed(msg.seed, Boolean(msg.partial));
    } else if (
      msg.type === "elaina_sandbox_host_event" ||
      msg.type === "elaina_sandbox_peer_message"
    ) {
      if (!scriptsReady) {
        if (pendingBusMessages.length < 64) {
          pendingBusMessages.push(msg);
        }
      } else {
        deliverBusMessage(msg);
      }
    } else if (msg.type === "elaina_sandbox_visible_viewport") {
      if (Number.isFinite(msg.top) && Number.isFinite(msg.height)) {
        overlayPinner.setViewport({ top: msg.top, height: msg.height });
      }
      if (typeof msg.stageHeight === "number" && Number.isFinite(msg.stageHeight) && msg.stageHeight > 0) {
        const nextStageVh = computeStageVhPx(msg.stageHeight);
        activeStageVhPx = nextStageVh;
        const nextVal = `${nextStageVh}px`;
        if (document.documentElement.style.getPropertyValue("--elaina-stage-vh") !== nextVal) {
          document.documentElement.style.setProperty("--elaina-stage-vh", nextVal);
          scheduleReportHeight();
        }
      }
    } else if (msg.type === "elaina_sandbox_edit_action") {
      const ctx = lastContextEdit;
      if (!ctx || !ctx.el.isConnected) return;
      const restoreEditSelection = () => {
        ctx.el.focus({ preventScroll: true });
        if (ctx.control && ctx.range) {
          try {
            ctx.control.setSelectionRange(ctx.range[0], ctx.range[1]);
          } catch {
            // ignore inputs without selection API
          }
        } else if (ctx.savedRange) {
          const sel = window.getSelection();
          sel?.removeAllRanges();
          sel?.addRange(ctx.savedRange);
        }
      };
      const exec = (cmd: string, val?: string) => {
        try {
          return document.execCommand(cmd, false, val);
        } catch {
          return false;
        }
      };
      if (msg.action === "selectAll") {
        ctx.el.focus({ preventScroll: true });
        if (ctx.control) ctx.control.select();
        else window.getSelection()?.selectAllChildren(ctx.el);
      } else if (msg.action === "paste") {
        restoreEditSelection();
        if (typeof msg.text === "string" && msg.text.length > 0) {
          if (!exec("insertText", msg.text) && ctx.control) {
            const s = ctx.control.selectionStart ?? ctx.control.value.length;
            const e = ctx.control.selectionEnd ?? ctx.control.value.length;
            ctx.control.setRangeText(msg.text, s, e, "end");
            ctx.control.dispatchEvent(new Event("input", { bubbles: true }));
          }
        }
      } else if (msg.action === "cut") {
        restoreEditSelection();
        if (!exec("cut")) exec("delete");
      } else if (msg.action === "copy") {
        restoreEditSelection();
        exec("copy");
      } else if (msg.action === "undo" || msg.action === "redo") {
        restoreEditSelection();
        exec(msg.action);
      }
    } else if (msg.type === "elaina_session_hydrate_request") {
      void handleSessionHydrateRequest(msg.requestId, msg.fragments, msg.messageId);
    } else if (msg.type === "elaina_sandbox_prompt_ready_request") {
      const reqId = msg.requestId;
      const fallbackChat = Array.isArray(msg.payload?.chat) ? msg.payload.chat : [];
      if (!bridge?.runPromptReadyHook) {
        rpc.post({
          type: "elaina_sandbox_prompt_ready_response",
          requestId: reqId,
          chat: fallbackChat,
        });
        return;
      }
      void bridge
        .runPromptReadyHook(msg.payload)
        .then((mutatedChat) => {
          rpc.post({
            type: "elaina_sandbox_prompt_ready_response",
            requestId: reqId,
            chat: Array.isArray(mutatedChat) ? mutatedChat : fallbackChat,
          });
        })
        .catch(() => {
          rpc.post({
            type: "elaina_sandbox_prompt_ready_response",
            requestId: reqId,
            chat: fallbackChat,
          });
        });
    }
  });

  rpc.post({
    type: "elaina_sandbox_ready",
    tauriLeakDetected: tauriLeak,
  });

  // Bounded handshake retry in case a fast-cached local iframe emits `ready`
  // before the parent finishes attaching its message listener.
  let readyRetries = 0;
  readyRetryTimer = window.setInterval(() => {
    if (hasReceivedMount || readyRetries >= 4) {
      window.clearInterval(readyRetryTimer);
      readyRetryTimer = 0;
      return;
    }
    readyRetries += 1;
    rpc.post({
      type: "elaina_sandbox_ready",
      tauriLeakDetected: tauriLeak,
    });
  }, 150);
}
