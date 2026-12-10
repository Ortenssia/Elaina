import type { SandboxDiagnosticsSnapshot } from "./types";

const IGNORED_PROXY_KEYS: Record<string, boolean> = {
  then: true,
  catch: true,
  finally: true,
  toJSON: true,
  valueOf: true,
  toString: true,
  constructor: true,
  prototype: true,
  $$typeof: true,
  __esModule: true,
  __v_isRef: true,
  __v_isReactive: true,
  __v_isReadonly: true,
  __v_raw: true,
  __v_skip: true,
  nodeType: true,
  length: true,
};

export class SandboxDiagnosticsCollector {
  private missingApis = new Set<string>();
  private failedUrls = new Set<string>();
  private scriptErrors = new Set<string>();
  private loadedVendors = new Set<string>();
  private tauriLeakDetected = false;
  private onChange: (snapshot: SandboxDiagnosticsSnapshot) => void;
  private emitTimer: number | null = null;

  constructor(onChange: (snapshot: SandboxDiagnosticsSnapshot) => void) {
    this.onChange = onChange;
  }

  markTauriLeak(detected: boolean): void {
    if (detected && !this.tauriLeakDetected) {
      this.tauriLeakDetected = true;
      this.scheduleEmit();
    }
  }

  recordMissingApi(path: string): void {
    if (!path || this.missingApis.has(path)) return;
    if (this.missingApis.size >= 32) return;
    this.missingApis.add(path);
    this.scheduleEmit();
  }

  recordFailedUrl(url: string): void {
    const clean = String(url || "").trim();
    if (!clean || this.failedUrls.has(clean)) return;
    if (this.failedUrls.size >= 32) return;
    this.failedUrls.add(clean);
    this.scheduleEmit();
  }

  recordScriptError(message: string): void {
    const clean = String(message || "").trim();
    if (!clean || this.scriptErrors.has(clean)) return;
    if (this.scriptErrors.size >= 32) return;
    this.scriptErrors.add(clean);
    this.scheduleEmit();
  }

  recordLoadedVendor(vendorName: string): void {
    if (!vendorName || this.loadedVendors.has(vendorName)) return;
    this.loadedVendors.add(vendorName);
    this.scheduleEmit();
  }

  getSnapshot(): SandboxDiagnosticsSnapshot {
    return {
      missingApis: Array.from(this.missingApis),
      failedUrls: Array.from(this.failedUrls),
      scriptErrors: Array.from(this.scriptErrors),
      loadedVendors: Array.from(this.loadedVendors),
      tauriLeakDetected: this.tauriLeakDetected,
    };
  }

  private scheduleEmit(): void {
    if (this.emitTimer !== null) return;
    this.emitTimer = window.setTimeout(() => {
      this.emitTimer = null;
      this.onChange(this.getSnapshot());
    }, 30);
  }

  installGlobalTraps(onRenderFallbackError?: (summary: string) => void): void {
    window.addEventListener("error", (ev) => {
      const msg = ev?.message || "Script execution error";
      this.recordScriptError(msg);
      onRenderFallbackError?.(msg);
    });
    window.addEventListener("unhandledrejection", (ev) => {
      const reason = ev?.reason;
      const msg =
        reason instanceof Error ? reason.message : String(reason ?? "Unhandled promise rejection");
      this.recordScriptError(`UnhandledRejection: ${msg}`);
    });
  }
}

/**
 * Wraps compatibility globals (`TavernHelper`, `SillyTavern`, `Mvu`) in a `Proxy` so missing
 * SillyTavern extension methods are collected as actionable diagnostics instead of failing silently.
 */
export function wrapApiWithDiagnostics<T extends Record<string, unknown>>(
  target: T,
  apiName: string,
  collector: SandboxDiagnosticsCollector,
): T {
  return new Proxy(target, {
    get(obj, prop, receiver) {
      if (typeof prop === "symbol") {
        return Reflect.get(obj, prop, receiver);
      }
      if (prop in obj || IGNORED_PROXY_KEYS[prop]) {
        return Reflect.get(obj, prop, receiver);
      }
      const qualified = `${apiName}.${prop}`;
      collector.recordMissingApi(qualified);
      return (..._args: unknown[]) => undefined;
    },
  });
}
