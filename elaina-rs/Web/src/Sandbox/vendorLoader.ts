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

const MAX_ATOB_BASE64_CHARS = 7 * 1024 * 1024;
const MAX_ATOB_DECODED_BYTES_PER_PAYLOAD = 5 * 1024 * 1024;
const MAX_ATOB_TOTAL_DECODED_BYTES = 12 * 1024 * 1024;

/**
 * Safely decodes base64-encoded UTF-8 HTML/JS payloads embedded inside `atob('...')` calls
 * (e.g. `侠名成相（暂名）` statusbar widgets that inflate their real DOM + Vue/jQuery scripts
 * via `atob` + `TextDecoder` + `DOMParser`). Bounded in size and skips binary payloads.
 */
function extractDecodedAtobPayloads(scriptSource: string): string[] {
  if (!scriptSource || !scriptSource.includes("atob")) return [];
  if (typeof globalThis.atob !== "function" || typeof TextDecoder === "undefined") return [];

  const decodedPayloads: string[] = [];
  const decoder = new TextDecoder("utf-8", { fatal: false });
  const atobRe = /atob\(\s*(['"`])([A-Za-z0-9+/=\s]{80,})\1\s*\)/g;
  let totalDecodedBytes = 0;
  let match: RegExpExecArray | null;

  while ((match = atobRe.exec(scriptSource)) !== null) {
    const cleaned = match[2].replace(/\s+/g, "");
    if (cleaned.length < 80 || cleaned.length > MAX_ATOB_BASE64_CHARS) continue;
    try {
      const binary = globalThis.atob(cleaned);
      if (
        binary.length === 0 ||
        binary.length > MAX_ATOB_DECODED_BYTES_PER_PAYLOAD ||
        totalDecodedBytes + binary.length > MAX_ATOB_TOTAL_DECODED_BYTES
      ) {
        continue;
      }
      // Skip obvious binary payloads (PNG/ZIP/audio/etc. contain NUL bytes in header).
      if (binary.slice(0, 512).includes("\0")) continue;
      const bytes = new Uint8Array(binary.length);
      for (let i = 0; i < binary.length; i += 1) {
        bytes[i] = binary.charCodeAt(i);
      }
      totalDecodedBytes += binary.length;
      decodedPayloads.push(decoder.decode(bytes));
    } catch {
      // Ignore malformed base64 literals
    }
  }

  return decodedPayloads;
}

/**
 * Pure detector returning only the vendor runtimes referenced by a card's HTML/scripts
 * (including base64 HTML/JS payloads decoded from `atob(...)` wrappers).
 * Ensures zero unrequested vendor JS is fetched or parsed.
 */
export function detectRequiredVendors(htmlSource: string, scriptSources: string[]): SandboxVendorKey[] {
  const rawCombinedScripts = scriptSources.join("\n");
  const decodedPayloads = extractDecodedAtobPayloads(rawCombinedScripts);
  const decodedBlock = decodedPayloads.length > 0 ? `\n${decodedPayloads.join("\n")}` : "";
  const combinedScripts = `${rawCombinedScripts}${decodedBlock}`;
  const combinedHtml = `${htmlSource}${decodedBlock}`;
  const combinedAll = `${combinedHtml}\n${combinedScripts}`;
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
  if (/(?:\b_\.[A-Za-z_$][\w$]*\s*\(|\blodash\b)/.test(combinedScripts)) {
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
  if (
    /\b(?:fa(?:s|r|b|l|d|t|-solid|-regular|-brands|-light|-duotone|-thin)?)\b[^"'`<>\n]{0,60}\bfa-[a-z0-9-]+/i.test(
      combinedAll,
    ) ||
    /\bfa-[a-z0-9-]+\b[^"'`<>\n]{0,60}\b(?:fa(?:s|r|b|l|d|t|-solid|-regular|-brands|-light|-duotone|-thin)?)\b/i.test(
      combinedAll,
    )
  ) {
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
    // Insert local `icons.min.css` at the start of `<head>` so an online FontAwesome stylesheet
    // appended later cleanly overrides the compact offline glyph fallbacks via normal CSS cascade.
    if (vendorKey === "icons" && document.head.firstChild) {
      document.head.insertBefore(link, document.head.firstChild);
    } else {
      document.head.appendChild(link);
    }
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
