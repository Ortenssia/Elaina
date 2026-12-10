export type SandboxVendorKey =
  | "jquery"
  | "vue"
  | "lodash"
  | "toastr"
  | "jsyaml"
  | "marked"
  | "icons";

export interface SandboxProxyConfig {
  proxyAvailable: boolean;
  vendorBasePath: string;
}

const VENDOR_URL_MATCHERS: Array<{ key: SandboxVendorKey; file: string; re: RegExp }> = [
  { key: "vue", file: "vue.global.prod.js", re: /\bvue(?:\.global|\.runtime)?(?:\.prod)?(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "jquery", file: "jquery.min.js", re: /\bjquery(?:[-@.\d]+)?(?:\.slim)?(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "lodash", file: "lodash.min.js", re: /\blodash(?:\.core)?(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "toastr", file: "toastr.min.js", re: /\btoastr(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "toastr", file: "toastr.min.css", re: /\btoastr(?:\.min)?\.css(?:[?#]|$)/i },
  { key: "jsyaml", file: "js-yaml.min.js", re: /\bjs-yaml(?:\.min)?\.js(?:[?#]|$)/i },
  { key: "marked", file: "marked.min.js", re: /\bmarked(?:\.umd)?(?:\.min)?\.js(?:[?#]|$)/i },
  {
    key: "icons",
    file: "icons.min.css",
    re: /(?:font-?awesome|fontawesome)[^?#]*\.css(?:[?#]|$)/i,
  },
];

function joinVendorPath(vendorBasePath: string, file: string): string {
  const base = vendorBasePath.replace(/\/+$/, "");
  return `${base}/${file}`;
}

export function resolveRemoteUrl(raw: string | null | undefined, base?: string): string {
  if (!raw) return "";
  const s = String(raw).trim();
  if (!s || /^(?:https?:|data:|blob:|mailto:|javascript:|#)/i.test(s)) return s;
  if (!base) return s;
  try {
    return new URL(s, base).href;
  } catch {
    return s;
  }
}

/**
 * Matches external CDN script/stylesheet URLs to pinned local sandbox vendor files so common
 * libraries never depend on public CDN reachability.
 */
export function matchLocalVendorForUrl(
  rawUrl: string,
  vendorBasePath: string,
): { key: SandboxVendorKey; localUrl: string } | null {
  const clean = String(rawUrl || "").trim();
  if (!clean || clean.startsWith("data:") || clean.startsWith("blob:")) return null;
  for (const matcher of VENDOR_URL_MATCHERS) {
    if (matcher.re.test(clean)) {
      return {
        key: matcher.key,
        localUrl: joinVendorPath(vendorBasePath, matcher.file),
      };
    }
  }
  return null;
}

/**
 * Routes external HTTP(S) static URLs through the `elaina-sandbox` `GET /proxy?url=...` endpoint
 * (or local pinned `/vendor/*` when matching a bundled vendor library).
 */
export function rewriteSandboxResourceUrl(
  rawUrl: string,
  config: SandboxProxyConfig,
  baseUrl?: string,
): { url: string; matchedVendor?: SandboxVendorKey; proxied: boolean } {
  const resolved = resolveRemoteUrl(rawUrl, baseUrl);
  if (!resolved) return { url: "", proxied: false };

  const localVendor = matchLocalVendorForUrl(resolved, config.vendorBasePath);
  if (localVendor) {
    return { url: localVendor.localUrl, matchedVendor: localVendor.key, proxied: false };
  }

  if (!/^https?:\/\//i.test(resolved)) {
    return { url: resolved, proxied: false };
  }

  // Never double-proxy already-proxied or same-origin sandbox URLs.
  if (typeof window !== "undefined") {
    try {
      const parsed = new URL(resolved);
      if (parsed.origin === window.location.origin) {
        return { url: resolved, proxied: false };
      }
    } catch {
      // fall through
    }
  }

  if (!config.proxyAvailable) {
    return { url: resolved, proxied: false };
  }

  return {
    url: `/proxy?url=${encodeURIComponent(resolved)}`,
    proxied: true,
  };
}

let proxyPatchInstalled = false;
let activeProxyConfig: SandboxProxyConfig = {
  proxyAvailable: false,
  vendorBasePath: "/vendor",
};

export function configureSandboxProxyRouter(config: SandboxProxyConfig): void {
  activeProxyConfig = { ...config };
  if (proxyPatchInstalled || typeof window === "undefined") return;
  proxyPatchInstalled = true;

  // Intercept `window.fetch` GET requests to external HTTP(S) URLs and route through `/proxy`.
  const nativeFetch = window.fetch.bind(window);
  window.fetch = (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const method = (
      init?.method ??
      (input instanceof Request ? input.method : "GET")
    ).toUpperCase();
    const rawUrl =
      typeof input === "string"
        ? input
        : input instanceof URL
          ? input.href
          : input instanceof Request
            ? input.url
            : String(input);

    if (method === "GET") {
      const rewritten = rewriteSandboxResourceUrl(rawUrl, activeProxyConfig);
      if (rewritten.proxied || rewritten.matchedVendor) {
        return nativeFetch(rewritten.url, {
          ...init,
          method: "GET",
          credentials: "same-origin",
        });
      }
    }
    return nativeFetch(input, init);
  };

  // Intercept `XMLHttpRequest.prototype.open` for GET requests (covering jQuery `$.ajax`/`$.get`).
  const nativeOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function patchedOpen(
    this: XMLHttpRequest,
    method: string,
    url: string | URL,
    async?: boolean,
    username?: string | null,
    password?: string | null,
  ): void {
    const upper = String(method || "GET").toUpperCase();
    const rawUrl = typeof url === "string" ? url : url.href;
    let finalUrl = rawUrl;
    if (upper === "GET") {
      const rewritten = rewriteSandboxResourceUrl(rawUrl, activeProxyConfig);
      if (rewritten.proxied || rewritten.matchedVendor) {
        finalUrl = rewritten.url;
      }
    }
    if (arguments.length <= 2) {
      nativeOpen.call(this, method, finalUrl, true);
    } else {
      nativeOpen.call(this, method, finalUrl, async ?? true, username ?? null, password ?? null);
    }
  };
}
