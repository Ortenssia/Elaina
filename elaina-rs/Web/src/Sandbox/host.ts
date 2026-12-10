import { SandboxDiagnosticsCollector } from "./diagnostics";
import {
  configureSandboxProxyRouter,
  resolveRemoteUrl,
  rewriteSandboxResourceUrl,
  type SandboxProxyConfig,
} from "./proxyRouter";
import { SandboxRpcClient } from "./rpcClient";
import { installTavernBridge, type InstalledTavernBridge } from "./tavernBridge";
import type { HostToSandboxMessage, SandboxSeedContext } from "./types";
import {
  detectRequiredVendors,
  ensureSandboxVendorLoaded,
  ensureSandboxVendors,
} from "./vendorLoader";

function reportHeight(rpc: SandboxRpcClient): void {
  try {
    const root = document.getElementById("elaina-sandbox-root");
    const rootRectH = root ? Math.ceil(root.getBoundingClientRect().height) : 0;
    const rootScrollH = root ? root.scrollHeight : 0;
    const bodyScrollH = document.body ? document.body.scrollHeight : 0;
    const h = Math.max(rootRectH, rootScrollH, bodyScrollH);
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
      st.textContent = node.textContent || "";
      document.head.appendChild(st);
    }
  }

  const container = doc.body || doc.documentElement;
  // Rewrite relative asset URLs before mounting.
  for (const el of Array.from(container.querySelectorAll("[src], [href]"))) {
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
      const body = orig.textContent || "";
      if (/\bVue\b/.test(body)) {
        await ensureSandboxVendorLoaded("vue", proxyConfig.vendorBasePath, diagnostics);
      }
      const el = document.createElement("script");
      for (const attr of Array.from(orig.attributes)) {
        el.setAttribute(attr.name, attr.value);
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

  reportHeight(rpc);
  window.setTimeout(() => reportHeight(rpc), 150);
  window.setTimeout(() => reportHeight(rpc), 550);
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
      const snap = diagnostics.getSnapshot();
      const esc = (s: string) => s.replace(/</g, "&lt;").replace(/>/g, "&gt;");
      const failedHint =
        snap.failedUrls.length > 0
          ? `<div style="margin-top:4px;font-size:11px;opacity:0.82;word-break:break-all;">未成功加载的资源：${esc(snap.failedUrls.join(", "))}</div>`
          : "";
      root.innerHTML =
        '<div style="margin:10px;padding:10px 12px;border:1px solid rgba(180,120,76,0.5);border-radius:8px;background:#FBF4E7;color:#6E3822;font-size:12px;">' +
        `▲ 卡内前端脚本异常：${esc(msg)}${failedHint}` +
        "</div>";
      reportHeight(rpc);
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
    activeProxyConfig = { proxyAvailable, vendorBasePath };
    configureSandboxProxyRouter(activeProxyConfig);

    if (!bridge) {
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
      mutationObserver = new MutationObserver(scheduleReportHeight);
      mutationObserver.observe(root, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["style", "class", "open", "hidden"],
      });
    }
    rpc.post({ type: "elaina_sandbox_diagnostics", diagnostics: diagnostics.getSnapshot() });
  };

  rpc.listen((msg: HostToSandboxMessage) => {
    if (msg.type === "elaina_sandbox_mount") {
      void handleMount(msg.html, msg.seed, msg.proxyAvailable, msg.vendorBasePath);
    } else if (msg.type === "elaina_sandbox_patch_state") {
      bridge?.patchSeed(msg.seed);
    } else if (msg.type === "elaina_sandbox_host_event") {
      bridge?.emitEvent(msg.eventName, msg.payload);
    }
  });

  rpc.post({
    type: "elaina_sandbox_ready",
    tauriLeakDetected: tauriLeak,
  });
}
