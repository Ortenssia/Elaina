import {
  PRESET_RUNTIME_CHANNEL,
  type PresetRuntimeContext,
  type SPresetConfigPayload,
} from "../Sandbox/presetRuntime";
import { resolveSandboxOrigin } from "./theaterBridgeHost";

export interface SPresetPrepareResult {
  request: Record<string, unknown>;
  storageMutations: Record<string, string | null>;
  chatMetadata?: Record<string, unknown>;
  telemetry: unknown;
  warnings: string[];
}

export interface SPresetFormatOutputResult {
  output: string;
  consumedToolCalls: boolean;
  warnings: string[];
}

interface PendingRpc {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
  timer: number;
}

/**
 * Lazy singleton host for the hidden cross-origin `elaina-sandbox` V8 SPreset runtime iframe.
 * - Zero footprint until a preset with active `SPreset` scripts actually runs.
 * - Disposed cleanly when `TheaterWindow` unmounts.
 */
class TheaterPresetRuntimeHost {
  private iframe: HTMLIFrameElement | null = null;
  private readyPromise: Promise<void> | null = null;
  private resolveReady: (() => void) | null = null;
  private seq = 0;
  private pending = new Map<string, PendingRpc>();
  private expectedOrigin: string | null = null;

  private readonly onMessage = (event: MessageEvent) => {
    if (!this.iframe || event.source !== this.iframe.contentWindow) return;
    if (this.expectedOrigin) {
      if (this.expectedOrigin === "null") {
        if (event.origin !== "null" && event.origin !== "") return;
      } else if (event.origin !== this.expectedOrigin) {
        return;
      }
    }
    const data = event.data;
    if (!data || typeof data !== "object" || data.channel !== PRESET_RUNTIME_CHANNEL) {
      return;
    }
    if (data.type === "ready") {
      this.resolveReady?.();
      this.resolveReady = null;
      return;
    }
    if (data.type === "response" && typeof data.id === "string") {
      const entry = this.pending.get(data.id);
      if (!entry) return;
      this.pending.delete(data.id);
      window.clearTimeout(entry.timer);
      if (data.ok) {
        entry.resolve(data.result);
      } else {
        entry.reject(new Error(typeof data.error === "string" ? data.error : "SPreset sandbox error"));
      }
    }
  };

  private ensureMounted(): Promise<void> {
    if (this.readyPromise && this.iframe?.isConnected) {
      return this.readyPromise;
    }
    this.dispose();

    const resolved = resolveSandboxOrigin();
    const baseUrl = resolved.hostPath.startsWith("http") || resolved.hostPath.startsWith("elaina-sandbox:")
      ? resolved.hostPath
      : `${resolved.origin}${resolved.hostPath}`;
    const sep = baseUrl.includes("?") ? "&" : "?";
    const query = new URLSearchParams({ mode: "preset" });
    const hostOrigin = typeof window !== "undefined" ? window.location.origin : "";
    if (hostOrigin && hostOrigin !== "null") {
      query.set("parentOrigin", hostOrigin);
    }
    const src = `${baseUrl}${sep}${query.toString()}`;
    // When running under the cross-origin `elaina-sandbox` protocol, `allow-same-origin` keeps the
    // iframe on its own isolated `elaina-sandbox` origin (separate from `tauri.localhost`) so ES
    // module scripts (`bridge.js` + `presetRuntime-*.js`) satisfy `CORP: same-origin` and postMessage
    // carries `resolved.origin` instead of an opaque `"null"` origin.
    this.expectedOrigin = resolved.isIsolatedOrigin ? resolved.origin : "null";

    window.addEventListener("message", this.onMessage);

    this.readyPromise = new Promise<void>((resolve, reject) => {
      const bootTimer = window.setTimeout(() => {
        this.resolveReady = null;
        this.dispose();
        reject(new Error("SPreset 隔离运行时启动超时"));
      }, 6000);
      this.resolveReady = () => {
        window.clearTimeout(bootTimer);
        resolve();
      };

      const iframe = document.createElement("iframe");
      iframe.setAttribute(
        "sandbox",
        resolved.isIsolatedOrigin ? "allow-scripts allow-same-origin" : "allow-scripts",
      );
      iframe.setAttribute("aria-hidden", "true");
      iframe.tabIndex = -1;
      iframe.style.cssText =
        "position:fixed;width:0;height:0;border:0;opacity:0;pointer-events:none;left:-9999px;top:-9999px;";
      iframe.src = src;
      this.iframe = iframe;
      document.body.appendChild(iframe);
    });

    return this.readyPromise;
  }

  private async call<T>(action: string, payload: unknown, timeoutMs: number): Promise<T> {
    await this.ensureMounted();
    const win = this.iframe?.contentWindow;
    if (!win) {
      throw new Error("SPreset 隔离运行时未就绪");
    }
    const id = `spr_${++this.seq}_${Date.now()}`;
    return new Promise<T>((resolve, reject) => {
      const timer = window.setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`SPreset 动作 ${action} 执行超时 (${timeoutMs}ms)`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: resolve as (value: unknown) => void,
        reject,
        timer,
      });
      const targetOrigin =
        this.expectedOrigin && this.expectedOrigin !== "null" ? this.expectedOrigin : "*";
      win.postMessage(
        {
          channel: PRESET_RUNTIME_CHANNEL,
          id,
          action,
          payload,
        },
        targetOrigin,
      );
    });
  }

  async prepareRequest(params: {
    spreset: SPresetConfigPayload;
    request: Record<string, unknown>;
    storage: Record<string, string>;
    context: PresetRuntimeContext;
  }): Promise<SPresetPrepareResult> {
    return this.call<SPresetPrepareResult>("spreset_prepare_request", params, 8000);
  }

  async formatOutput(params: {
    spreset: SPresetConfigPayload;
    calls: Array<Record<string, unknown>>;
    buffer: string;
    final: boolean;
    resetState?: boolean;
  }): Promise<SPresetFormatOutputResult> {
    return this.call<SPresetFormatOutputResult>("spreset_format_output", params, 2000);
  }

  async resetState(): Promise<void> {
    if (!this.iframe?.isConnected) return;
    await this.call("spreset_reset_state", {}, 1000).catch(() => {});
  }

  dispose(): void {
    window.removeEventListener("message", this.onMessage);
    for (const [, entry] of this.pending) {
      window.clearTimeout(entry.timer);
      entry.reject(new Error("SPreset 隔离运行时已销毁"));
    }
    this.pending.clear();
    if (this.iframe) {
      this.iframe.remove();
      this.iframe = null;
    }
    this.readyPromise = null;
    this.resolveReady = null;
    this.expectedOrigin = null;
  }
}

export const theaterPresetRuntimeHost = new TheaterPresetRuntimeHost();
