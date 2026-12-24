import type { SandboxDiagnosticsCollector } from "./diagnostics";
import type { SandboxVendorKey } from "./proxyRouter";

interface VendorAssetSpec {
  key: SandboxVendorKey;
  scripts?: string[];
  styles?: string[];
  deps?: SandboxVendorKey[];
  isLoaded: () => boolean;
}

const getWin = (): Record<string, unknown> => window as unknown as Record<string, unknown>;

const VENDOR_SPECS: Record<SandboxVendorKey, VendorAssetSpec> = {
  jquery: {
    key: "jquery",
    scripts: ["jquery.min.js"],
    isLoaded: () => typeof getWin().jQuery === "function",
  },
  vue: {
    key: "vue",
    scripts: ["vue.global.prod.js"],
    isLoaded: () => typeof getWin().Vue === "object" && getWin().Vue !== null,
  },
  lodash: {
    key: "lodash",
    scripts: ["lodash.min.js"],
    isLoaded: () => typeof getWin()._ === "function",
  },
  toastr: {
    key: "toastr",
    deps: ["jquery"],
    styles: ["toastr.min.css"],
    scripts: ["toastr.min.js"],
    isLoaded: () => Boolean((getWin().toastr as Record<string, unknown> | undefined)?.options),
  },
  jsyaml: {
    key: "jsyaml",
    scripts: ["js-yaml.min.js"],
    isLoaded: () => typeof getWin().jsyaml === "object" && getWin().jsyaml !== null,
  },
  marked: {
    key: "marked",
    scripts: ["marked.min.js"],
    isLoaded: () => typeof getWin().marked !== "undefined",
  },
  icons: {
    key: "icons",
    styles: ["icons.min.css"],
    isLoaded: () => Boolean(document.querySelector('link[data-elaina-vendor="icons"]')),
  },
};

const inFlightVendorLoads = new Map<SandboxVendorKey, Promise<boolean>>();

/**
 * Pure detector returning only the vendor runtimes referenced by a card's HTML/scripts.
 * Ensures zero unrequested vendor JS is fetched or parsed.
 */
export function detectRequiredVendors(htmlSource: string, scriptSources: string[]): SandboxVendorKey[] {
  const combinedScripts = scriptSources.join("\n");
  const combinedAll = `${htmlSource}\n${combinedScripts}`;
  const needed: SandboxVendorKey[] = [];
  const push = (k: SandboxVendorKey) => {
    if (!needed.includes(k)) needed.push(k);
  };

  if (/(?:\$\s*\(|\bjQuery\b|\$\.(?:ajax|get|getJSON|post|fn)\b)/.test(combinedScripts)) {
    push("jquery");
  }
  if (/\bVue\b|v-if=|v-for=|v-model=|@click=/.test(combinedAll)) {
    push("vue");
  }
  if (/(?:\b_\.(?:get|set|has|cloneDeep|merge|isEmpty|debounce|throttle|clamp|isEqual|pick|omit|uniq|groupBy|sortBy|map|filter|find)\b|\blodash\b)/.test(combinedScripts)) {
    push("lodash");
  }
  if (/\btoastr\b/.test(combinedScripts)) {
    push("jquery");
    push("toastr");
  }
  if (/\b(?:jsyaml|YAML)\b/.test(combinedScripts)) {
    push("jsyaml");
  }
  if (/\bmarked\b/.test(combinedScripts)) {
    push("marked");
  }
  if (/\bclass\s*=\s*["'][^"']*\bfa(?:s|r|b|-solid|-regular|-brands)?\s+fa-/i.test(htmlSource)) {
    push("icons");
  }

  return needed;
}

function loadStylesheetOnce(href: string, vendorKey: SandboxVendorKey): Promise<boolean> {
  const existing = document.querySelector(`link[data-elaina-vendor="${vendorKey}"][href="${href}"]`);
  if (existing) return Promise.resolve(true);
  return new Promise((resolve) => {
    const link = document.createElement("link");
    link.rel = "stylesheet";
    link.href = href;
    link.dataset.elainaVendor = vendorKey;
    link.onload = () => resolve(true);
    link.onerror = () => resolve(false);
    document.head.appendChild(link);
  });
}

function loadScriptOnce(src: string, vendorKey: SandboxVendorKey): Promise<boolean> {
  const existing = document.querySelector(`script[data-elaina-vendor="${vendorKey}"][src="${src}"]`);
  if (existing) return Promise.resolve(true);
  return new Promise((resolve) => {
    const script = document.createElement("script");
    script.src = src;
    script.async = false;
    script.dataset.elainaVendor = vendorKey;
    script.onload = () => resolve(true);
    script.onerror = () => resolve(false);
    document.head.appendChild(script);
  });
}

export async function ensureSandboxVendorLoaded(
  key: SandboxVendorKey,
  vendorBasePath: string,
  diagnostics: SandboxDiagnosticsCollector,
): Promise<boolean> {
  const spec = VENDOR_SPECS[key];
  if (!spec) return false;
  if (spec.isLoaded()) {
    diagnostics.recordLoadedVendor(key);
    return true;
  }

  const inflight = inFlightVendorLoads.get(key);
  if (inflight) return inflight;

  const task = (async () => {
    for (const dep of spec.deps ?? []) {
      await ensureSandboxVendorLoaded(dep, vendorBasePath, diagnostics);
    }
    const base = vendorBasePath.replace(/\/+$/, "");
    let ok = true;
    for (const css of spec.styles ?? []) {
      const url = `${base}/${css}`;
      const loaded = await loadStylesheetOnce(url, key);
      if (!loaded) {
        diagnostics.recordFailedUrl(url);
        ok = false;
      }
    }
    for (const js of spec.scripts ?? []) {
      const url = `${base}/${js}`;
      const loaded = await loadScriptOnce(url, key);
      if (!loaded) {
        diagnostics.recordFailedUrl(url);
        ok = false;
      }
    }
    if (ok) {
      if (key === "jsyaml" && getWin().jsyaml && !getWin().YAML) {
        getWin().YAML = getWin().jsyaml;
      }
      diagnostics.recordLoadedVendor(key);
    }
    return ok;
  })().finally(() => {
    inFlightVendorLoads.delete(key);
  });

  inFlightVendorLoads.set(key, task);
  return task;
}

export async function ensureSandboxVendors(
  keys: SandboxVendorKey[],
  vendorBasePath: string,
  diagnostics: SandboxDiagnosticsCollector,
): Promise<void> {
  for (const key of keys) {
    await ensureSandboxVendorLoaded(key, vendorBasePath, diagnostics);
  }
}
