import { SandboxDiagnosticsCollector } from "./diagnostics";
import {
  configureSandboxProxyRouter,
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
  SandboxSeedContext,
} from "./types";
import {
  detectRequiredVendors,
  ensureSandboxVendorLoaded,
  ensureSandboxVendors,
} from "./vendorLoader";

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

function ensureAutoHeightLayoutClamp(isFixedViewportCard = false): void {
  if (!document.head) return;
  let clamp = document.getElementById("elaina-layout-clamp") as HTMLStyleElement | null;
  if (!clamp) {
    clamp = document.createElement("style");
    clamp.id = "elaina-layout-clamp";
  }
  // Distinguish explicit full-viewport centered app cards from flowing document cards:
  // - Flow cards clamp `html, body` AND common inner `100vh` wrappers so iframe growth cannot loop.
  // - Fixed-viewport cards keep a clean bounded viewport stage without collapsing centered flex cards.
  clamp.textContent = isFixedViewportCard
    ? "html, body { min-height: 0 !important; }"
    : "html, body { height: auto !important; min-height: 0 !important; } #elaina-sandbox-root > *, #app, #root, .app-container, .container { min-height: 0 !important; }";
  document.head.appendChild(clamp);
}

function measureSandboxHealth(
  root: HTMLElement | null,
  diagnostics: SandboxDiagnosticsCollector,
  phase: "early" | "settled",
): SandboxHealthReport {
  const snap = diagnostics.getSnapshot();
  let textLen = 0;
  let visibleElements = 0;
  let rootHeight = 0;

  if (root) {
    const isSelfErrorBanner = Boolean(root.querySelector("[data-elaina-error-banner='1']"));
    if (!isSelfErrorBanner) {
      textLen = (root.innerText || "").trim().length;
      const interactiveOrMedia = root.querySelectorAll(
        "button, a, input, select, textarea, img, svg, canvas, table, iframe",
      );
      for (const el of Array.from(interactiveOrMedia)) {
        const style = window.getComputedStyle(el);
        if (style.display !== "none" && style.visibility !== "hidden" && style.opacity !== "0") {
          visibleElements += 1;
        }
      }
      rootHeight = Math.ceil(
        Math.max(root.getBoundingClientRect().height, root.scrollHeight),
      );
    }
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

function reportHeight(rpc: SandboxRpcClient): void {
  try {
    const root = document.getElementById("elaina-sandbox-root");
    const rootRectH = root ? Math.ceil(root.getBoundingClientRect().height) : 0;
    const rootScrollH = root ? root.scrollHeight : 0;
    const rootH = Math.max(rootRectH, rootScrollH);
    const bodyScrollH = document.body ? document.body.scrollHeight : 0;
    const h = rootH > 0 ? rootH : bodyScrollH;
    if (h > 0) {
      rpc.post({ type: "elaina_iframe_height", height: Math.ceil(h) });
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

/**
 * Installs a strictly sandbox-local virtual `#send_textarea` + `#send_but` shim so legacy
 * SillyTavern card scripts that attempt `window.parent.document.getElementById('send_textarea')`
 * or `send_but.click()` route safely through whitelisted `/setinput` & `/send` RPC messages
 * without ever touching the cross-origin host DOM.
 */
function installVirtualParentDomShim(rpc: SandboxRpcClient): void {
  const win = window as unknown as Record<string, unknown>;
  if (win.__elainaVirtualParentDoc) return;

  const textarea = document.createElement("textarea");
  textarea.id = "send_textarea";
  const sendButton = document.createElement("button");
  sendButton.id = "send_but";

  let setInputTimer: number | null = null;
  let lastDraft = "";

  const clearPendingInputTimer = () => {
    if (setInputTimer !== null) {
      window.clearTimeout(setInputTimer);
      setInputTimer = null;
    }
  };

  const scheduleSetInput = () => {
    lastDraft = textarea.value || "";
    clearPendingInputTimer();
    setInputTimer = window.setTimeout(() => {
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

  win.__elainaConsumeVirtualComposer = () => {
    clearPendingInputTimer();
    const text = (textarea.value || lastDraft).trim();
    textarea.value = "";
    lastDraft = "";
    return text;
  };

  const virtualParentDoc = {
    getElementById(id: string) {
      if (id === "send_textarea") return textarea;
      if (id === "send_but") return sendButton;
      return document.getElementById(id);
    },
    querySelector(sel: string) {
      if (sel === "#send_textarea" || sel === "textarea#send_textarea") return textarea;
      if (sel === "#send_but" || sel === "#send_but_sheld" || sel === "button#send_but") return sendButton;
      return document.querySelector(sel);
    },
    querySelectorAll(sel: string) {
      if (sel === "#send_textarea" || sel === "textarea#send_textarea") return [textarea];
      if (sel === "#send_but" || sel === "#send_but_sheld" || sel === "button#send_but") return [sendButton];
      if (/\biframe\b/i.test(sel)) return [];
      try {
        return Array.from(document.querySelectorAll(sel));
      } catch {
        return [];
      }
    },
  };

  win.__elainaVirtualParentDoc = virtualParentDoc;
  win.__elainaVirtualParentWindow = {
    document: virtualParentDoc,
    get SillyTavern() {
      return (window as unknown as Record<string, unknown>).SillyTavern;
    },
    get TavernHelper() {
      return (window as unknown as Record<string, unknown>).TavernHelper;
    },
    HTMLTextAreaElement: window.HTMLTextAreaElement,
    HTMLInputElement: window.HTMLInputElement,
    Event: window.Event,
    MouseEvent: window.MouseEvent,
    KeyboardEvent: window.KeyboardEvent,
    CustomEvent: window.CustomEvent,
    get jQuery() {
      return (window as unknown as Record<string, unknown>).jQuery;
    },
    get $() {
      return (window as unknown as Record<string, unknown>).$;
    },
    postMessage: (...args: unknown[]) => {
      try {
        const target = window.parent as unknown as {
          postMessage?: (...a: unknown[]) => void;
        };
        target?.postMessage?.(...args);
      } catch {
        // ignore cross-origin postMessage restrictions
      }
    },
  };
}

function rewriteLegacyParentDomScript(source: string): string {
  if (!source) return source;
  const touchesLegacyComposer =
    /send_textarea|send_but|SillyTavern/.test(source) &&
    /(?<![.\w$])(?:window\.)?(?:parent|top)\b/.test(source);
  if (!touchesLegacyComposer) return source;
  let out = source
    .replace(/\bwindow\.(?:parent|top)\??\.document\b/g, "window.__elainaVirtualParentDoc")
    .replace(/(?<![.\w$])(?:parent|top)\??\.document\b/g, "window.__elainaVirtualParentDoc")
    .replace(/\bwindow\.(?:parent|top)\??\.SillyTavern\b/g, "window.SillyTavern")
    .replace(/(?<![.\w$])(?:parent|top)\??\.SillyTavern\b/g, "window.SillyTavern")
    .replace(/\bwindow\.(?:parent|top)\??\.HTMLTextAreaElement\b/g, "window.HTMLTextAreaElement")
    .replace(/\bwindow\.(?:parent|top)\??\.Event\b/g, "window.Event")
    .replace(
      /\bwindow\.(?:parent|top)\b(?!\s*\??\.\s*postMessage\b)/g,
      "window.__elainaVirtualParentWindow",
    );
  if (!/\b(?:const|let|var|function)\s+parent\b/.test(source)) {
    out = out.replace(
      /([=(:,?&|]\s*|return\s+)parent\b(?!\s*(?::(?!\/)|\??\.\s*postMessage\b))/g,
      "$1window.__elainaVirtualParentWindow",
    );
  }
  return out;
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

function hasTopLevelEsmSyntax(source: string): boolean {
  if (!source) return false;
  return (
    /(?:^|[\r\n;])[ \t]*import[ \t]+(?:['"]|[*{\w$])/.test(source) ||
    /(?:^|[\r\n;])[ \t]*export[ \t]+(?:default|const|let|var|async[ \t]+function|function|class|\{)/.test(
      source,
    )
  );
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
        const link = document.createElement("link");
        link.rel = "stylesheet";
        link.href = rewritten.url;
        link.onerror = () => diagnostics.recordFailedUrl(resolveRemoteUrl(rawHref, baseUrl));
        document.head.appendChild(link);
      }
    } else {
      const st = document.createElement("style");
      st.textContent = rewriteCssUrls(node.textContent || "", proxyConfig, baseUrl);
      document.head.appendChild(st);
    }
  }
  ensureAutoHeightLayoutClamp();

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
      if (rawStyle && rawStyle.includes("url(")) {
        const rewrittenStyle = rewriteCssUrls(rawStyle, proxyConfig, baseUrl);
        if (rewrittenStyle !== rawStyle) el.setAttribute("style", rewrittenStyle);
      }
    }
  }

  // Collect all scripts in document order (head + body) so they execute after DOM mount.
  const scripts: HTMLScriptElement[] = [];
  if (doc.head) {
    for (const s of Array.from(doc.head.querySelectorAll("script"))) {
      scripts.push(s);
    }
  }
  for (const s of Array.from(container.querySelectorAll("script"))) {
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
  scanSandboxMediaSubtree(targetEl, proxyConfig, baseUrl, diagnostics, rpc);
  reportHeight(rpc);

  // Execute scripts sequentially in original document order.
  for (const orig of scripts) {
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
      await new Promise<void>((resolve) => {
        const el = document.createElement("script");
        for (const attr of Array.from(orig.attributes)) {
          const lname = attr.name.toLowerCase();
          if (lname === "defer" || lname === "async" || lname === "src") continue;
          el.setAttribute(attr.name, attr.value);
        }
        el.src = rewritten.url;
        el.async = false;
        el.onload = () => {
          patchJqueryLoad();
          reportHeight(rpc);
          resolve();
        };
        el.onerror = () => {
          diagnostics.recordFailedUrl(resolveRemoteUrl(rawSrc, baseUrl));
          resolve();
        };
        document.body.appendChild(el);
      });
    } else {
      const rawBody = orig.textContent || "";
      const body = rewriteLegacyParentDomScript(rawBody);
      if (/\bVue\b/.test(body)) {
        await ensureSandboxVendorLoaded("vue", proxyConfig.vendorBasePath, diagnostics);
      }
      const el = document.createElement("script");
      for (const attr of Array.from(orig.attributes)) {
        el.setAttribute(attr.name, attr.value);
      }
      const normalizedType = (el.type || "").trim().toLowerCase();
      if (
        (!normalizedType ||
          normalizedType === "text/javascript" ||
          normalizedType === "application/javascript") &&
        hasTopLevelEsmSyntax(body)
      ) {
        el.type = "module";
      }
      el.textContent = body;
      try {
        document.body.appendChild(el);
      } catch (err) {
        diagnostics.recordScriptError(err instanceof Error ? err.message : String(err));
      }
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

  reportHeight(rpc);
  window.setTimeout(() => reportHeight(rpc), 150);
  window.setTimeout(() => reportHeight(rpc), 550);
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
      const retryBase = (img.getAttribute("src") || activeSrc).replace(/[?&]_r=\d+_\d+$/i, "");
      if (retryBase) {
        const sep = retryBase.includes("?") ? "&" : "?";
        const nextUrl = `${retryBase}${sep}_r=${Date.now()}_${retryAttempt}`;
        img.dataset.elainaRewrittenSrc = nextUrl;
        img.setAttribute("src", nextUrl);
      }
    });
    img.parentElement?.insertBefore(chip, img.nextSibling);
    reportHeight(rpc);
  });
}

function rewriteElementInlineStyleAttr(
  el: HTMLElement,
  proxyConfig: SandboxProxyConfig,
  baseUrl: string | undefined,
): void {
  const rawStyle = el.getAttribute("style");
  if (!rawStyle || !rawStyle.includes("url(")) return;
  if (el.dataset.elainaRewrittenStyle === rawStyle) return;
  const rewritten = rewriteCssUrls(rawStyle, proxyConfig, baseUrl);
  if (rewritten !== rawStyle) {
    el.dataset.elainaRewrittenStyle = rewritten;
    el.setAttribute("style", rewritten);
  } else {
    el.dataset.elainaRewrittenStyle = rawStyle;
  }
}

function scanSandboxMediaSubtree(
  container: ParentNode | Element,
  proxyConfig: SandboxProxyConfig,
  baseUrl: string | undefined,
  diagnostics: SandboxDiagnosticsCollector,
  rpc: SandboxRpcClient,
): void {
  if (container instanceof HTMLImageElement) {
    bindSandboxImageElement(container, proxyConfig, baseUrl, diagnostics, rpc);
  } else if (container instanceof HTMLStyleElement) {
    const rawCss = container.textContent || "";
    if (rawCss.includes("url(") && container.dataset.elainaRewrittenCss !== rawCss) {
      const nextCss = rewriteCssUrls(rawCss, proxyConfig, baseUrl);
      container.dataset.elainaRewrittenCss = nextCss;
      if (nextCss !== rawCss) container.textContent = nextCss;
    }
  } else if (container instanceof HTMLElement && container.hasAttribute("style")) {
    rewriteElementInlineStyleAttr(container, proxyConfig, baseUrl);
  }
  if ("querySelectorAll" in container) {
    for (const img of Array.from(container.querySelectorAll("img"))) {
      bindSandboxImageElement(img as HTMLImageElement, proxyConfig, baseUrl, diagnostics, rpc);
    }
    for (const el of Array.from(container.querySelectorAll("[style]"))) {
      if (el instanceof HTMLElement) {
        rewriteElementInlineStyleAttr(el, proxyConfig, baseUrl);
      }
    }
    for (const st of Array.from(container.querySelectorAll("style"))) {
      if (st instanceof HTMLStyleElement) {
        const rawCss = st.textContent || "";
        if (rawCss.includes("url(") && st.dataset.elainaRewrittenCss !== rawCss) {
          const nextCss = rewriteCssUrls(rawCss, proxyConfig, baseUrl);
          st.dataset.elainaRewrittenCss = nextCss;
          if (nextCss !== rawCss) st.textContent = nextCss;
        }
      }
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
  const tauriLeak = neutralizeTauriGlobals();
  diagnostics.markTauriLeak(tauriLeak);

  let bridge: InstalledTavernBridge | null = null;
  let activeStageTheme: TheaterStageSurfaceTheme | undefined;
  let activeCardAccent: CardAccentPalette | null | undefined;
  let activeProxyConfig: SandboxProxyConfig = {
    proxyAvailable: false,
    vendorBasePath: "/vendor",
  };
  let resizeObserver: ResizeObserver | null = null;
  let mutationObserver: MutationObserver | null = null;
  let heightRafPending = false;
  const scheduleReportHeight = () => {
    if (heightRafPending) return;
    heightRafPending = true;
    window.requestAnimationFrame(() => {
      heightRafPending = false;
      reportHeight(rpc);
    });
  };
  const root = document.getElementById("elaina-sandbox-root") ?? document.body;

  diagnostics.installGlobalTraps((msg) => {
    if (
      root &&
      !root.innerText.trim() &&
      !root.querySelector("img, svg, canvas")
    ) {
      // Non-destructively append diagnostic banner (preserving `#app` for async mounts) and report health.
      if (!root.querySelector("[data-elaina-error-banner='1']")) {
        const snap = diagnostics.getSnapshot();
        const banner = document.createElement("div");
        banner.setAttribute("data-elaina-error-banner", "1");
        banner.style.cssText =
          "margin:10px;padding:10px 12px;border:1px solid rgba(180,120,76,0.5);border-radius:8px;background:#FBF4E7;color:#6E3822;font-size:12px;";
        banner.textContent = `▲ 卡内前端脚本异常：${msg}${
          snap.failedUrls.length > 0 ? `（未加载资源：${snap.failedUrls.join(", ")}）` : ""
        }`;
        root.appendChild(banner);
      }
      reportHeight(rpc);
      rpc.post({
        type: "elaina_sandbox_health",
        health: measureSandboxHealth(root, diagnostics, "early"),
      });
    }
  });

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

  const handleMount = async (
    html: string,
    seed: SandboxSeedContext,
    proxyAvailable: boolean,
    vendorBasePath: string,
  ) => {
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
      bridge = installTavernBridge(seed, rpc, diagnostics);
    } else {
      bridge.patchSeed(seed);
    }

    await mountHtmlFragmentInto(
      root,
      html,
      undefined,
      activeProxyConfig,
      diagnostics,
      rpc,
      patchJqueryLoad,
    );

    if (typeof ResizeObserver !== "undefined" && !resizeObserver && root) {
      resizeObserver = new ResizeObserver(scheduleReportHeight);
      resizeObserver.observe(root);
      if (document.body && document.body !== root) {
        resizeObserver.observe(document.body);
      }
    }
    if (typeof MutationObserver !== "undefined" && !mutationObserver && root) {
      mutationObserver = new MutationObserver((mutations) => {
        for (const m of mutations) {
          if (m.type === "attributes" && m.target instanceof HTMLElement) {
            if (m.attributeName === "src" && m.target instanceof HTMLImageElement) {
              bindSandboxImageElement(m.target, activeProxyConfig, undefined, diagnostics, rpc);
            } else if (m.attributeName === "style") {
              rewriteElementInlineStyleAttr(m.target, activeProxyConfig, undefined);
            }
          } else if (m.type === "childList") {
            for (const added of Array.from(m.addedNodes)) {
              if (added instanceof Element) {
                scanSandboxMediaSubtree(added, activeProxyConfig, undefined, diagnostics, rpc);
              }
            }
          }
        }
        scheduleReportHeight();
      });
      mutationObserver.observe(root, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["style", "class", "open", "hidden", "src"],
      });
    }
    rpc.post({ type: "elaina_sandbox_diagnostics", diagnostics: diagnostics.getSnapshot() });
    window.setTimeout(() => {
      rpc.post({
        type: "elaina_sandbox_health",
        health: measureSandboxHealth(root, diagnostics, "early"),
      });
    }, 900);
    window.setTimeout(() => {
      rpc.post({
        type: "elaina_sandbox_health",
        health: measureSandboxHealth(root, diagnostics, "settled"),
      });
    }, 4500);
  };

  rpc.listen((msg: HostToSandboxMessage) => {
    if (msg.type === "elaina_sandbox_mount") {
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
          if (root) {
            scanSandboxMediaSubtree(root, activeProxyConfig, undefined, diagnostics, rpc);
          }
        }
      }
      bridge?.patchSeed(msg.seed, Boolean(msg.partial));
    } else if (msg.type === "elaina_sandbox_host_event") {
      bridge?.emitEvent(msg.eventName, msg.payload);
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
}
