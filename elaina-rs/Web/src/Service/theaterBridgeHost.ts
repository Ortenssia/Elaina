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
import { theaterAmbientAudio } from "../UI/Theater/theaterAmbientAudio";

export type ExtendedSandboxRpcMethod = SandboxRpcMethod | "preset.load";

export interface HostPromptInjectionEntry {
  id: string;
  content: string;
  position?: string;
  depth?: number;
  role?: string;
  should_scan?: boolean;
  ephemeral?: boolean;
  once?: boolean;
}

export type ExtendedSandboxToHostMessage =
  | SandboxToHostMessage
  | {
      channel: typeof SANDBOX_CHANNEL;
      instanceId: string;
      type: "elaina_prompt_injections_updated";
      sessionId?: string | null;
      widgetId?: string;
      injections?: HostPromptInjectionEntry[];
      prompts?: HostPromptInjectionEntry[];
    };

export interface SandboxOriginResolution {
  origin: string;
  hostPath: string;
  vendorBasePath: string;
  proxyAvailable: boolean;
  isIsolatedOrigin: boolean;
  status: "supported" | "degraded";
}

const ALLOWED_SANDBOX_HOST_ACTIONS: Record<ExtendedSandboxToHostMessage["type"], true> = {
  elaina_sandbox_ready: true,
  elaina_sandbox_scripts_ready: true,
  elaina_iframe_height: true,
  elaina_sandbox_diagnostics: true,
  elaina_sandbox_health: true,
  elaina_sandbox_custom_event: true,
  elaina_sandbox_peer_message: true,
  elaina_th_update_vars: true,
  elaina_th_set_message: true,
  elaina_th_create_messages: true,
  elaina_th_trigger_slash: true,
  elaina_th_notice: true,
  elaina_th_script_buttons: true,
  elaina_sandbox_contextmenu: true,
  elaina_sandbox_rpc_request: true,
  elaina_sandbox_prompt_ready_response: true,
  elaina_prompt_injections_updated: true,
  elaina_session_injected_styles: true,
  elaina_session_hydrate_response: true,
  elaina_session_hydration_capability: true,
  elaina_session_overlay_state: true,
};

const ALLOWED_SANDBOX_RPC_METHODS: Record<ExtendedSandboxRpcMethod, true> = {
  "variables.batch": true,
  "messages.batch": true,
  "lorebook.batch": true,
  "slash.exec": true,
  "generate.raw": true,
  "preset.update": true,
  "preset.load": true,
  "regex.update": true,
};

export function isAllowedSandboxMessageType(
  type: unknown,
): type is ExtendedSandboxToHostMessage["type"] {
  return (
    typeof type === "string" &&
    Boolean(ALLOWED_SANDBOX_HOST_ACTIONS[type as ExtendedSandboxToHostMessage["type"]])
  );
}

export function isAllowedSandboxRpcMethod(method: unknown): method is ExtendedSandboxRpcMethod {
  return (
    typeof method === "string" &&
    Boolean(ALLOWED_SANDBOX_RPC_METHODS[method as ExtendedSandboxRpcMethod])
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
 * - Desktop: `<= 10` per Theater window so multi-widget cards (chats + status + illustrations + options) render simultaneously.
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
  const isMobileFlag =
    typeof window !== "undefined" &&
    (window as unknown as { __ELAINA_MOBILE__?: boolean }).__ELAINA_MOBILE__ === true;
  if (isMobileFlag || /android|mobile|iphone|ipad/i.test(ua) || width <= 768) {
    return 2;
  }
  return 10;
}

/**
 * Validates incoming sandbox iframe `MessageEvent` origin, channel, instanceId, and RPC whitelist.
 */
export function validateSandboxMessageEvent(
  event: Pick<MessageEvent, "origin" | "data">,
  expectedInstanceId: string,
  env: SandboxOriginResolution,
): ExtendedSandboxToHostMessage | null {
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
  const data = event.data as Partial<ExtendedSandboxToHostMessage> | null;
  if (!data || typeof data !== "object") return null;
  if (data.channel !== SANDBOX_CHANNEL) return null;
  if (data.instanceId !== expectedInstanceId) return null;
  if (!isAllowedSandboxMessageType(data.type)) return null;
  if (data.type === "elaina_sandbox_rpc_request" && !isAllowedSandboxRpcMethod(data.method)) {
    return null;
  }
  return data as ExtendedSandboxToHostMessage;
}

export interface SandboxHostRpcSideEffects {
  session?: TheaterSession;
  worldbooks?: TheaterWorldbook[];
  globalVars?: Record<string, string>;
  charVars?: Record<string, string>;
  preset?: TheaterPreset | null;
  activePresetId?: string | null;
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
  method: ExtendedSandboxRpcMethod,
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
          charVars: res.charVars,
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
      if (Array.isArray(res.bgmDirectives) && res.bgmDirectives.length > 0) {
        for (const directive of res.bgmDirectives) {
          void theaterAmbientAudio.applySlashBgmDirective(directive);
        }
      }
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
    case "preset.load": {
      const targetName = String(params.name ?? params.presetName ?? "").trim();
      if (!targetName) {
        return {
          result: { ok: false, error: "Preset name is required" },
          effects: {},
        };
      }
      const snapshot = await theaterApi.getState({ slim: true });
      const presets = snapshot.presets ?? [];
      const lower = targetName.toLowerCase();
      const matched =
        presets.find((p) => p.id.trim().toLowerCase() === lower) ??
        presets.find((p) => p.name.trim().toLowerCase() === lower) ??
        presets.find((p) => p.name.trim().toLowerCase().includes(lower));
      if (!matched) {
        return {
          result: { ok: false, error: `Preset not found: ${targetName}` },
          effects: {},
        };
      }
      const updatedSession = await theaterApi.updateSettings(sessionId, {
        presetId: matched.id,
      });
      await theaterApi.setActivePreset(matched.id).catch(() => {});
      return {
        result: { ok: true, loadedName: matched.name, presetId: matched.id },
        effects: {
          session: updatedSession,
          preset: matched,
          activePresetId: matched.id,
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

export type HostEventListener = (
  eventName: TavernHostEventName | string,
  payload?: unknown,
  originInstanceId?: string,
  args?: unknown[],
  sessionId?: string | null,
) => void;

interface HostEventSubscription {
  listener: HostEventListener;
  sessionId: string | null;
}

const hostEventSubscriptions = new Set<HostEventSubscription>();

export interface BroadcastHostEventOptions {
  args?: unknown[];
  sessionId?: string | null;
  replayable?: boolean;
}

export type PeerMessageListener = (
  payload: unknown,
  originInstanceId: string,
  sessionId: string | null,
) => void;

interface PeerMessageSubscription {
  listener: PeerMessageListener;
  sessionId: string | null;
}

const peerMessageSubscriptions = new Set<PeerMessageSubscription>();

export interface SessionBootReplayItem {
  kind: "custom_event" | "peer_message";
  ts: number;
  originInstanceId: string;
  eventName?: string;
  payload?: unknown;
  args?: unknown[];
}

const MAX_REPLAY_SESSIONS = 16;
const MAX_REPLAY_ITEMS_PER_SESSION = 32;
const REPLAY_TTL_MS = 5_000;
const MAX_PEER_PAYLOAD_BYTES = 256 * 1024;
const PEER_RATE_LIMIT_PER_SEC = 120;

const sessionBootReplayBuffers = new Map<string, SessionBootReplayItem[]>();
const peerRateBuckets = new Map<string, { windowStart: number; count: number }>();

function normalizeSessionKey(sessionId?: string | null): string | null {
  if (typeof sessionId !== "string") return null;
  const trimmed = sessionId.trim();
  return trimmed.length > 0 ? trimmed : null;
}

function recordSessionBootReplay(
  sessionId: string | null,
  item: Omit<SessionBootReplayItem, "ts">,
): void {
  if (!sessionId) return;
  const now = Date.now();
  let list = sessionBootReplayBuffers.get(sessionId);
  if (!list) {
    if (sessionBootReplayBuffers.size >= MAX_REPLAY_SESSIONS) {
      const oldestKey = sessionBootReplayBuffers.keys().next().value;
      if (oldestKey !== undefined) sessionBootReplayBuffers.delete(oldestKey);
    }
    list = [];
    sessionBootReplayBuffers.set(sessionId, list);
  }
  // Prune expired items before appending
  const cutoff = now - REPLAY_TTL_MS;
  while (list.length > 0 && list[0].ts < cutoff) {
    list.shift();
  }
  list.push({ ...item, ts: now });
  if (list.length > MAX_REPLAY_ITEMS_PER_SESSION) {
    list.splice(0, list.length - MAX_REPLAY_ITEMS_PER_SESSION);
  }
}

export function getSessionBootReplayItems(
  sessionId: string | null | undefined,
  excludeOriginInstanceId?: string,
): SessionBootReplayItem[] {
  const key = normalizeSessionKey(sessionId);
  if (!key) return [];
  const list = sessionBootReplayBuffers.get(key);
  if (!list || list.length === 0) return [];
  const cutoff = Date.now() - REPLAY_TTL_MS;
  const active = list.filter((item) => item.ts >= cutoff);
  if (active.length !== list.length) {
    if (active.length === 0) sessionBootReplayBuffers.delete(key);
    else sessionBootReplayBuffers.set(key, active);
  }
  return excludeOriginInstanceId
    ? active.filter((item) => item.originInstanceId !== excludeOriginInstanceId)
    : active.slice();
}

export function clearSessionBootReplay(sessionId?: string | null): void {
  const key = normalizeSessionKey(sessionId);
  if (key) sessionBootReplayBuffers.delete(key);
}

function allowPeerRateLimit(originInstanceId: string): boolean {
  const now = Date.now();
  const bucket = peerRateBuckets.get(originInstanceId);
  if (!bucket || now - bucket.windowStart >= 1_000) {
    if (peerRateBuckets.size > 64) {
      peerRateBuckets.clear();
    }
    peerRateBuckets.set(originInstanceId, { windowStart: now, count: 1 });
    return true;
  }
  if (bucket.count >= PEER_RATE_LIMIT_PER_SEC) {
    return false;
  }
  bucket.count += 1;
  return true;
}

export function sanitizePeerMessagePayload(payload: unknown): { ok: true; value: unknown } | { ok: false } {
  if (payload === undefined) return { ok: false };
  // Never permit a card iframe to spoof the host control channel into a sibling iframe.
  if (
    payload &&
    typeof payload === "object" &&
    (payload as { channel?: unknown }).channel === SANDBOX_CHANNEL
  ) {
    return { ok: false };
  }
  try {
    const serialized = JSON.stringify(payload);
    if (typeof serialized !== "string") return { ok: false };
    // Fast UTF-16 worst-case byte estimate (<= 2x length for BMP, <= 3x for CJK)
    if (serialized.length * 3 > MAX_PEER_PAYLOAD_BYTES) {
      const byteLen =
        typeof TextEncoder !== "undefined"
          ? new TextEncoder().encode(serialized).byteLength
          : serialized.length * 2;
      if (byteLen > MAX_PEER_PAYLOAD_BYTES) {
        return { ok: false };
      }
    }
    return { ok: true, value: JSON.parse(serialized) };
  } catch {
    return { ok: false };
  }
}

export function subscribeTheaterHostEvents(
  listener: HostEventListener,
  sessionId?: string | null,
): () => void {
  const normalized = normalizeSessionKey(sessionId);
  if (!normalized) {
    return () => {};
  }
  const sub: HostEventSubscription = {
    listener,
    sessionId: normalized,
  };
  hostEventSubscriptions.add(sub);
  return () => {
    hostEventSubscriptions.delete(sub);
  };
}

export function broadcastTheaterHostEvent(
  eventName: TavernHostEventName | string,
  payload?: unknown,
  originInstanceId?: string,
  options?: BroadcastHostEventOptions,
): void {
  const payloadSessionId =
    payload && typeof payload === "object" && typeof (payload as { sessionId?: unknown }).sessionId === "string"
      ? normalizeSessionKey((payload as { sessionId: string }).sessionId)
      : null;
  const eventSessionId = normalizeSessionKey(options?.sessionId) ?? payloadSessionId;
  // Never allow iframe-originated events without a valid sessionId to broadcast across sessions.
  if (originInstanceId && !eventSessionId) {
    return;
  }
  const args = Array.isArray(options?.args) ? options?.args : undefined;
  if (options?.replayable && eventSessionId && originInstanceId) {
    recordSessionBootReplay(eventSessionId, {
      kind: "custom_event",
      originInstanceId,
      eventName,
      payload,
      args,
    });
  }
  for (const sub of Array.from(hostEventSubscriptions)) {
    if (!sub.sessionId) continue;
    if (eventSessionId && sub.sessionId !== eventSessionId) {
      continue;
    }
    try {
      sub.listener(eventName, payload, originInstanceId, args, eventSessionId);
    } catch {
      // ignore subscriber failures
    }
  }
}

export function subscribeTheaterPeerMessages(
  listener: PeerMessageListener,
  sessionId?: string | null,
): () => void {
  const normalized = normalizeSessionKey(sessionId);
  if (!normalized) {
    return () => {};
  }
  const sub: PeerMessageSubscription = {
    listener,
    sessionId: normalized,
  };
  peerMessageSubscriptions.add(sub);
  return () => {
    peerMessageSubscriptions.delete(sub);
  };
}

export function broadcastTheaterPeerMessage(
  payload: unknown,
  originInstanceId: string,
  sessionId?: string | null,
): boolean {
  if (!originInstanceId || !allowPeerRateLimit(originInstanceId)) return false;
  const eventSessionId = normalizeSessionKey(sessionId);
  if (!eventSessionId) return false;
  const sanitized = sanitizePeerMessagePayload(payload);
  if (!sanitized.ok) return false;
  recordSessionBootReplay(eventSessionId, {
    kind: "peer_message",
    originInstanceId,
    payload: sanitized.value,
  });
  for (const sub of Array.from(peerMessageSubscriptions)) {
    if (!sub.sessionId || sub.sessionId !== eventSessionId) {
      continue;
    }
    try {
      sub.listener(sanitized.value, originInstanceId, eventSessionId);
    } catch {
      // ignore subscriber failures
    }
  }
  return true;
}

export function purgeSandboxProxyCache(): Promise<number> {
  return commandBus.purgeSandboxProxyCache();
}

export interface WorldInfoEntriesLoadedHookPayload {
  globalLore?: Array<Record<string, unknown>>;
  characterLore?: Array<Record<string, unknown>>;
  chatLore?: Array<Record<string, unknown>>;
  personaLore?: Array<Record<string, unknown>>;
}

type PromptReadyInterceptor = (payload: {
  chat: Array<Record<string, unknown>>;
  dryRun?: boolean;
  phase?: "all" | "worldinfo_only" | "prompt_ready";
  worldInfoEntries?: WorldInfoEntriesLoadedHookPayload;
  timeoutMs?: number;
}) => Promise<Array<Record<string, unknown>>>;

interface ScopedPromptReadyInterceptor {
  interceptor: PromptReadyInterceptor;
  sessionId: string | null;
  widgetId?: string;
}

const promptReadyInterceptors = new Set<ScopedPromptReadyInterceptor>();

// Per-session map of widget-originated `injectPrompts` / `setExtensionPrompt` entries
// so prompt injections from ANY sandbox iframe reach `sendTurn` even without session scripts.
const MAX_WIDGET_INJECTION_SESSIONS = 16;
const MAX_INJECTIONS_PER_WIDGET = 32;
const widgetPromptInjectionsBySession = new Map<
  string,
  Map<string, HostPromptInjectionEntry[]>
>();

function normalizeHostPromptInjections(raw: unknown): HostPromptInjectionEntry[] {
  if (!Array.isArray(raw)) return [];
  const out: HostPromptInjectionEntry[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const rec = item as Record<string, unknown>;
    const content = typeof rec.content === "string" ? rec.content : "";
    if (!content.trim()) continue;
    const id =
      typeof rec.id === "string" && rec.id.trim()
        ? rec.id.trim()
        : `widget_inj_${out.length + 1}`;
    const depthNum = Number(rec.depth ?? 0);
    out.push({
      id,
      content,
      position: typeof rec.position === "string" ? rec.position.trim().toLowerCase() : "in_chat",
      depth: Number.isFinite(depthNum) ? Math.max(0, Math.floor(depthNum)) : 0,
      role: typeof rec.role === "string" ? rec.role.trim().toLowerCase() : "system",
      ...(typeof rec.should_scan === "boolean" ? { should_scan: rec.should_scan } : {}),
      ephemeral: Boolean(rec.ephemeral ?? rec.once ?? false),
      once: Boolean(rec.once ?? rec.ephemeral ?? false),
    });
    if (out.length >= MAX_INJECTIONS_PER_WIDGET) break;
  }
  return out;
}

export function setWidgetPromptInjections(
  sessionId: string | null | undefined,
  widgetId: string,
  injections: unknown,
): void {
  const sKey = normalizeSessionKey(sessionId);
  const wKey = String(widgetId || "").trim();
  if (!sKey || !wKey) return;
  const normalized = normalizeHostPromptInjections(injections);
  let sessionMap = widgetPromptInjectionsBySession.get(sKey);
  if (normalized.length === 0) {
    if (sessionMap) {
      sessionMap.delete(wKey);
      if (sessionMap.size === 0) {
        widgetPromptInjectionsBySession.delete(sKey);
      }
    }
    return;
  }
  if (!sessionMap) {
    if (widgetPromptInjectionsBySession.size >= MAX_WIDGET_INJECTION_SESSIONS) {
      const oldest = widgetPromptInjectionsBySession.keys().next().value;
      if (oldest !== undefined) widgetPromptInjectionsBySession.delete(oldest);
    }
    sessionMap = new Map();
    widgetPromptInjectionsBySession.set(sKey, sessionMap);
  }
  sessionMap.set(wKey, normalized);
}

export function clearWidgetPromptInjections(
  sessionId: string | null | undefined,
  widgetId?: string,
): void {
  const sKey = normalizeSessionKey(sessionId);
  if (!sKey) return;
  if (!widgetId) {
    widgetPromptInjectionsBySession.delete(sKey);
    return;
  }
  const sessionMap = widgetPromptInjectionsBySession.get(sKey);
  if (!sessionMap) return;
  sessionMap.delete(widgetId.trim());
  if (sessionMap.size === 0) {
    widgetPromptInjectionsBySession.delete(sKey);
  }
}

export function hasHostPromptInjections(sessionId?: string | null): boolean {
  const sKey = normalizeSessionKey(sessionId);
  if (!sKey) return false;
  const sessionMap = widgetPromptInjectionsBySession.get(sKey);
  if (sessionMap && sessionMap.size > 0) {
    for (const list of sessionMap.values()) {
      if (list.length > 0) return true;
    }
  }
  for (const entry of promptReadyInterceptors) {
    if (entry.sessionId === sKey) return true;
  }
  return false;
}

export function applyHostPromptInjections(
  messages: Array<Record<string, unknown>>,
  sessionId?: string | null,
  options?: { dryRun?: boolean; excludeWidgetIds?: Set<string> },
): Array<Record<string, unknown>> {
  const sKey = normalizeSessionKey(sessionId);
  if (!sKey) return messages;
  const sessionMap = widgetPromptInjectionsBySession.get(sKey);
  if (!sessionMap || sessionMap.size === 0) return messages;

  const nextMessages = messages.map((m) => ({ ...m }));
  const dryRun = Boolean(options?.dryRun);
  const excludeWidgetIds = options?.excludeWidgetIds;

  for (const [wId, list] of Array.from(sessionMap.entries())) {
    if (excludeWidgetIds?.has(wId)) continue;
    const retained: HostPromptInjectionEntry[] = [];
    for (const inj of list) {
      if (!inj.content.trim()) continue;
      const role =
        inj.role === "user" || inj.role === "assistant" || inj.role === "system"
          ? inj.role
          : "system";
      const entry = { role, content: inj.content };
      const pos = (inj.position ?? "in_chat").toLowerCase();
      if (pos === "before_prompt" || pos === "before" || pos === "top" || pos === "before_char") {
        nextMessages.unshift(entry);
      } else if (
        pos === "after_prompt" ||
        pos === "after" ||
        pos === "bottom" ||
        pos === "after_char"
      ) {
        nextMessages.push(entry);
      } else if (pos !== "none") {
        const depth = typeof inj.depth === "number" && Number.isFinite(inj.depth) ? inj.depth : 0;
        const insertIdx = Math.max(0, nextMessages.length - Math.max(0, Math.floor(depth)));
        nextMessages.splice(insertIdx, 0, entry);
      }
      if (dryRun || !(inj.ephemeral || inj.once)) {
        retained.push(inj);
      }
    }
    if (!dryRun) {
      if (retained.length === 0) {
        sessionMap.delete(wId);
      } else {
        sessionMap.set(wId, retained);
      }
    }
  }
  if (!dryRun && sessionMap.size === 0) {
    widgetPromptInjectionsBySession.delete(sKey);
  }
  return nextMessages;
}

export function registerSessionPromptReadyInterceptor(
  interceptor: PromptReadyInterceptor,
  sessionId?: string | null,
  widgetId?: string,
): () => void {
  const entry: ScopedPromptReadyInterceptor = {
    interceptor,
    sessionId: normalizeSessionKey(sessionId),
    ...(widgetId ? { widgetId } : {}),
  };
  promptReadyInterceptors.add(entry);
  return () => {
    promptReadyInterceptors.delete(entry);
  };
}

export function hasSessionPromptReadyInterceptors(sessionId?: string | null): boolean {
  const targetSessionId = normalizeSessionKey(sessionId);
  for (const entry of promptReadyInterceptors) {
    if (targetSessionId) {
      if (entry.sessionId !== null && entry.sessionId === targetSessionId) return true;
    } else if (entry.sessionId === null) {
      return true;
    }
  }
  return false;
}

/**
 * Dispatches only the `WORLDINFO_ENTRIES_LOADED` hook (`phase: "worldinfo_only"`) to active
 * session script hosts BEFORE SPreset request processing, leaving widget prompt injections
 * and `CHAT_COMPLETION_PROMPT_READY` for the post-SPreset `dispatchSessionPromptReady` pass.
 */
export async function dispatchSessionWorldInfoLoaded(
  messages: Array<Record<string, unknown>>,
  worldInfoEntries: WorldInfoEntriesLoadedHookPayload | undefined,
  timeoutMs = 2500,
  sessionId?: string | null,
): Promise<Array<Record<string, unknown>>> {
  if (!worldInfoEntries) return messages;
  const targetSessionId = normalizeSessionKey(sessionId);
  const matched = Array.from(promptReadyInterceptors).filter((entry) => {
    if (targetSessionId) {
      return entry.sessionId !== null && entry.sessionId === targetSessionId;
    }
    return entry.sessionId === null;
  });
  if (matched.length === 0) return messages;

  let current = messages;
  for (const { interceptor: fn } of matched) {
    let timerId: ReturnType<typeof setTimeout> | null = null;
    try {
      const timeoutPromise = new Promise<Array<Record<string, unknown>>>((resolve) => {
        timerId = setTimeout(() => {
          timerId = null;
          resolve(current);
        }, timeoutMs);
      });
      const next = await Promise.race([
        fn({
          chat: current,
          dryRun: false,
          phase: "worldinfo_only",
          worldInfoEntries,
          timeoutMs: Math.max(50, timeoutMs - 200),
        }),
        timeoutPromise,
      ]);
      if (Array.isArray(next) && next.length > 0) {
        current = next;
      }
    } catch {
      // keep previous messages on timeout/error
    } finally {
      if (timerId !== null) {
        clearTimeout(timerId);
        timerId = null;
      }
    }
  }
  return current;
}

/**
 * Sequentially applies host-relayed widget `injectPrompts`/`setExtensionPrompt` entries and
 * dispatches `WORLDINFO_ENTRIES_LOADED` (unless `phase === "prompt_ready"`),
 * `CHAT_COMPLETION_PROMPT_READY`, `GENERATE_AFTER_DATA`, and `CHAT_COMPLETION_SETTINGS_READY`
 * to active isolated session script hosts before `sendTurn`, allowing both inline card widgets
 * and `tavern_helper.scripts` to inspect or mutate outgoing `messages[]` within a bounded timeout.
 */
export async function dispatchSessionPromptReady(
  messages: Array<Record<string, unknown>>,
  timeoutMs = 2500,
  sessionId?: string | null,
  options?: {
    worldInfoEntries?: WorldInfoEntriesLoadedHookPayload;
    phase?: "all" | "prompt_ready";
  },
): Promise<Array<Record<string, unknown>>> {
  const targetSessionId = normalizeSessionKey(sessionId);
  const matched = Array.from(promptReadyInterceptors).filter((entry) => {
    if (targetSessionId) {
      return entry.sessionId !== null && entry.sessionId === targetSessionId;
    }
    return entry.sessionId === null;
  });

  // Widgets registered as full `promptReadyInterceptors` splice their own `injectedPromptsMap`
  // inside `runPromptReadyHook`; exclude their widgetIds here to avoid double-injection.
  const handledWidgetIds = new Set<string>();
  for (const m of matched) {
    if (m.widgetId) handledWidgetIds.add(m.widgetId);
  }

  let current = applyHostPromptInjections(messages, targetSessionId, {
    dryRun: false,
    excludeWidgetIds: handledWidgetIds,
  });

  if (matched.length === 0) return current;
  const phase = options?.phase ?? "all";
  const worldInfoEntries = phase === "prompt_ready" ? undefined : options?.worldInfoEntries;
  for (const { interceptor: fn } of matched) {
    let timerId: ReturnType<typeof setTimeout> | null = null;
    try {
      const timeoutPromise = new Promise<Array<Record<string, unknown>>>((resolve) => {
        timerId = setTimeout(() => {
          timerId = null;
          resolve(current);
        }, timeoutMs);
      });
      const next = await Promise.race([
        fn({
          chat: current,
          dryRun: false,
          phase,
          ...(worldInfoEntries ? { worldInfoEntries } : {}),
          timeoutMs: Math.max(50, timeoutMs - 200),
        }),
        timeoutPromise,
      ]);
      if (Array.isArray(next) && next.length > 0) {
        current = next;
      }
    } catch {
      // keep previous messages on timeout/error
    } finally {
      if (timerId !== null) {
        clearTimeout(timerId);
        timerId = null;
      }
    }
  }
  return current;
}
