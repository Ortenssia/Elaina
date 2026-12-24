import { commandBus } from "./commandBus";
import {
  theaterApi,
  type TheaterCharacterCard,
  type TheaterPreset,
  type TheaterRegexScript,
  type TheaterSession,
  type TheaterWorldbook,
} from "./theaterApi";
import {
  SANDBOX_CHANNEL,
  type SandboxRpcMethod,
  type SandboxToHostMessage,
  type TavernHostEventName,
} from "../Sandbox/types";

export interface SandboxOriginResolution {
  origin: string;
  hostPath: string;
  vendorBasePath: string;
  proxyAvailable: boolean;
  isIsolatedOrigin: boolean;
  status: "supported" | "degraded";
}

const ALLOWED_SANDBOX_HOST_ACTIONS: Record<SandboxToHostMessage["type"], true> = {
  elaina_sandbox_ready: true,
  elaina_iframe_height: true,
  elaina_sandbox_diagnostics: true,
  elaina_sandbox_health: true,
  elaina_sandbox_custom_event: true,
  elaina_th_update_vars: true,
  elaina_th_set_message: true,
  elaina_th_create_messages: true,
  elaina_th_trigger_slash: true,
  elaina_th_notice: true,
  elaina_th_script_buttons: true,
  elaina_sandbox_rpc_request: true,
  elaina_sandbox_prompt_ready_response: true,
};

const ALLOWED_SANDBOX_RPC_METHODS: Record<SandboxRpcMethod, true> = {
  "variables.batch": true,
  "messages.batch": true,
  "lorebook.batch": true,
  "slash.exec": true,
  "generate.raw": true,
  "preset.update": true,
  "regex.update": true,
};

export function isAllowedSandboxMessageType(
  type: unknown,
): type is SandboxToHostMessage["type"] {
  return (
    typeof type === "string" &&
    Boolean(ALLOWED_SANDBOX_HOST_ACTIONS[type as SandboxToHostMessage["type"]])
  );
}

export function isAllowedSandboxRpcMethod(method: unknown): method is SandboxRpcMethod {
  return (
    typeof method === "string" &&
    Boolean(ALLOWED_SANDBOX_RPC_METHODS[method as SandboxRpcMethod])
  );
}

/**
 * Cross-OS & Android origin resolver for the isolated `elaina-sandbox` custom URI scheme.
 * - Windows WebView2 & Android WebView: `http(s)://elaina-sandbox.localhost` (aligned with app protocol level
 *   to avoid Android WebView `MIXED_CONTENT_NEVER_ALLOW` blocking).
 * - Linux WebKitGTK & macOS WKWebView: `elaina-sandbox://localhost`.
 * - Plain `vite dev` browser preview: falls back cleanly to same-origin `/sandbox/host.html` with
 *   `status: "degraded"` and `isIsolatedOrigin: false`.
 */
export function resolveSandboxOrigin(locationLike?: {
  protocol: string;
  hostname: string;
  origin: string;
}): SandboxOriginResolution {
  const loc =
    locationLike ??
    (typeof window !== "undefined"
      ? window.location
      : { protocol: "http:", hostname: "tauri.localhost", origin: "http://tauri.localhost" });

  const protocol = (loc.protocol || "").toLowerCase();
  const hostname = (loc.hostname || "").toLowerCase();

  if (protocol === "tauri:") {
    return {
      origin: "elaina-sandbox://localhost",
      hostPath: "/host.html",
      vendorBasePath: "/vendor",
      proxyAvailable: true,
      isIsolatedOrigin: true,
      status: "supported",
    };
  }

  if (hostname === "tauri.localhost" || hostname.endsWith(".tauri.localhost")) {
    const scheme = protocol === "https:" ? "https:" : "http:";
    return {
      origin: `${scheme}//elaina-sandbox.localhost`,
      hostPath: "/host.html",
      vendorBasePath: "/vendor",
      proxyAvailable: true,
      isIsolatedOrigin: true,
      status: "supported",
    };
  }

  return {
    origin: loc.origin || "",
    hostPath: "/sandbox/host.html",
    vendorBasePath: "/sandbox/vendor",
    proxyAvailable: false,
    isIsolatedOrigin: false,
    status: "degraded",
  };
}

export function resolveSandboxHostUrl(params: {
  instanceId: string;
  reloadNonce: string | number;
  parentOrigin?: string;
  locationLike?: { protocol: string; hostname: string; origin: string };
}): { url: string; env: SandboxOriginResolution } {
  const env = resolveSandboxOrigin(params.locationLike);
  const parentOrigin =
    params.parentOrigin ??
    (typeof window !== "undefined" ? window.location.origin : "");
  const query = new URLSearchParams({
    id: params.instanceId,
    nonce: String(params.reloadNonce),
    parentOrigin,
  });
  return {
    url: `${env.origin}${env.hostPath}?${query.toString()}`,
    env,
  };
}

/**
 * Platform-configurable concurrent live sandbox iframe budget:
 * - Desktop: `<= 6` per Theater window so multi-widget cards (status + illustrations + options) render simultaneously.
 * - Mobile / Android / narrow viewport (`< 768px`): `<= 2`.
 */
export function resolveMaxLiveSandboxIframes(
  viewportWidth?: number,
  userAgent?: string,
): number {
  const width =
    typeof viewportWidth === "number"
      ? viewportWidth
      : typeof window !== "undefined"
        ? window.innerWidth
        : 1280;
  const ua =
    typeof userAgent === "string"
      ? userAgent
      : typeof navigator !== "undefined"
        ? navigator.userAgent
        : "";
  if (/android|mobile|iphone|ipad/i.test(ua) || width < 768) {
    return 2;
  }
  return 6;
}

/**
 * Validates incoming sandbox iframe `MessageEvent` origin, channel, instanceId, and RPC whitelist.
 */
export function validateSandboxMessageEvent(
  event: Pick<MessageEvent, "origin" | "data">,
  expectedInstanceId: string,
  env: SandboxOriginResolution,
): SandboxToHostMessage | null {
  if (env.isIsolatedOrigin && env.origin && event.origin !== env.origin) {
    return null;
  }
  if (
    !env.isIsolatedOrigin &&
    event.origin &&
    event.origin !== "null" &&
    env.origin &&
    event.origin !== env.origin
  ) {
    return null;
  }
  const data = event.data as Partial<SandboxToHostMessage> | null;
  if (!data || typeof data !== "object") return null;
  if (data.channel !== SANDBOX_CHANNEL) return null;
  if (data.instanceId !== expectedInstanceId) return null;
  if (!isAllowedSandboxMessageType(data.type)) return null;
  if (data.type === "elaina_sandbox_rpc_request" && !isAllowedSandboxRpcMethod(data.method)) {
    return null;
  }
  return data as SandboxToHostMessage;
}

export interface SandboxHostRpcSideEffects {
  session?: TheaterSession;
  worldbooks?: TheaterWorldbook[];
  globalVars?: Record<string, string>;
  preset?: TheaterPreset | null;
  card?: TheaterCharacterCard | null;
  globalRegexScripts?: TheaterRegexScript[];
  echoes?: string[];
  setInput?: string | null;
  queuedSends?: string[];
  triggerRequested?: boolean;
  variablesMutated?: boolean;
  lorebookMutated?: boolean;
}

/**
 * Routes whitelisted coarse-grained sandbox JSON-RPC calls onto `theaterApi` batch endpoints.
 */
export async function dispatchSandboxHostRpc(
  sessionId: string,
  method: SandboxRpcMethod,
  params: Record<string, unknown>,
): Promise<{ result: unknown; effects: SandboxHostRpcSideEffects }> {
  if (!sessionId) {
    throw new Error("No active Theater session bound to sandbox host");
  }
  switch (method) {
    case "variables.batch": {
      const ops = Array.isArray(params.ops) ? (params.ops as Array<Record<string, unknown>>) : [];
      const res = await theaterApi.bridgeVariablesBatch(sessionId, ops);
      return {
        result: res,
        effects: {
          session: res.session,
          globalVars: res.globalVars,
          variablesMutated: res.mutated,
        },
      };
    }
    case "messages.batch": {
      const ops = Array.isArray(params.ops) ? (params.ops as Array<Record<string, unknown>>) : [];
      const res = await theaterApi.bridgeMessagesBatch(sessionId, ops);
      return {
        result: res,
        effects: {
          session: res.session,
        },
      };
    }
    case "lorebook.batch": {
      const ops = Array.isArray(params.ops) ? (params.ops as Array<Record<string, unknown>>) : [];
      const res = await theaterApi.bridgeLorebookBatch(sessionId, ops);
      return {
        result: res,
        effects: {
          session: res.session,
          worldbooks: res.worldbooks,
          lorebookMutated: res.mutated,
        },
      };
    }
    case "slash.exec": {
      const command = typeof params.command === "string" ? params.command : "";
      const res = await theaterApi.executeSlash(sessionId, command, false);
      return {
        result: res,
        effects: {
          session: res.session,
          echoes: res.echoes,
          setInput: res.setInput ?? null,
          queuedSends: res.queuedSends,
          triggerRequested: res.triggerRequested,
          variablesMutated: res.variablesMutated,
        },
      };
    }
    case "generate.raw": {
      const res = await theaterApi.bridgeGenerateRaw(sessionId, params);
      return {
        result: res,
        effects: {},
      };
    }
    case "preset.update": {
      const presetName =
        typeof params.preset_name === "string" ? params.preset_name : undefined;
      const presetPayload =
        params.preset && typeof params.preset === "object"
          ? (params.preset as Record<string, unknown>)
          : {};
      const res = await theaterApi.bridgeUpdatePreset(sessionId, presetName, presetPayload);
      return {
        result: res,
        effects: {
          preset: res.preset,
        },
      };
    }
    case "regex.update": {
      const regexes = Array.isArray(params.regexes)
        ? (params.regexes as Array<Record<string, unknown>>)
        : [];
      const res = await theaterApi.bridgeUpdateRegexes(sessionId, regexes);
      return {
        result: res,
        effects: {
          card: res.card,
          preset: res.preset,
          globalRegexScripts: res.globalRegexScripts,
        },
      };
    }
  }
}

type HostEventListener = (
  eventName: TavernHostEventName | string,
  payload?: unknown,
  originInstanceId?: string,
) => void;
const hostEventListeners = new Set<HostEventListener>();

export function subscribeTheaterHostEvents(listener: HostEventListener): () => void {
  hostEventListeners.add(listener);
  return () => {
    hostEventListeners.delete(listener);
  };
}

export function broadcastTheaterHostEvent(
  eventName: TavernHostEventName | string,
  payload?: unknown,
  originInstanceId?: string,
): void {
  for (const listener of Array.from(hostEventListeners)) {
    try {
      listener(eventName, payload, originInstanceId);
    } catch {
      // ignore subscriber failures
    }
  }
}

export function purgeSandboxProxyCache(): Promise<number> {
  return commandBus.purgeSandboxProxyCache();
}

type PromptReadyInterceptor = (payload: {
  chat: Array<Record<string, unknown>>;
  dryRun?: boolean;
}) => Promise<Array<Record<string, unknown>>>;

const promptReadyInterceptors = new Set<PromptReadyInterceptor>();

export function registerSessionPromptReadyInterceptor(
  interceptor: PromptReadyInterceptor,
): () => void {
  promptReadyInterceptors.add(interceptor);
  return () => {
    promptReadyInterceptors.delete(interceptor);
  };
}

/**
 * Sequentially dispatches `CHAT_COMPLETION_PROMPT_READY` to active isolated session
 * script hosts before `sendTurn`, allowing `tavern_helper.scripts` (e.g. TRANS-AM kernel)
 * to inspect or mutate outgoing `messages[]` within a bounded timeout.
 */
export async function dispatchSessionPromptReady(
  messages: Array<Record<string, unknown>>,
  timeoutMs = 2500,
): Promise<Array<Record<string, unknown>>> {
  if (promptReadyInterceptors.size === 0) return messages;
  let current = messages;
  for (const fn of Array.from(promptReadyInterceptors)) {
    let timerId: number | null = null;
    try {
      const timeoutPromise = new Promise<Array<Record<string, unknown>>>((resolve) => {
        timerId = window.setTimeout(() => {
          timerId = null;
          resolve(current);
        }, timeoutMs);
      });
      const next = await Promise.race([
        fn({ chat: current, dryRun: false }),
        timeoutPromise,
      ]);
      if (Array.isArray(next) && next.length > 0) {
        current = next;
      }
    } catch {
      // keep previous messages on timeout/error
    } finally {
      if (timerId !== null) {
        window.clearTimeout(timerId);
        timerId = null;
      }
    }
  }
  return current;
}
