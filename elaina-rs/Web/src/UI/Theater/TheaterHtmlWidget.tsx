import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  theaterApi,
  type TheaterCharacterCard,
  type TheaterMemoryTable,
  type TheaterPreset,
  type TheaterRegexScript,
  type TheaterSession,
  type TheaterStoryNode,
  type TheaterWorldbook,
} from "../../Service/theaterApi";
import {
  broadcastTheaterHostEvent,
  broadcastTheaterPeerMessage,
  clearWidgetPromptInjections,
  dispatchSandboxHostRpc,
  getSessionBootReplayItems,
  registerSessionPromptReadyInterceptor,
  resolveSandboxHostUrl,
  setWidgetPromptInjections,
  subscribeTheaterHostEvents,
  subscribeTheaterPeerMessages,
  validateSandboxMessageEvent,
} from "../../Service/theaterBridgeHost";
import type { QuickReplySet } from "./TheaterQuickReplyBar";
import {
  SANDBOX_CHANNEL,
  type HostToSandboxMessage,
  type SandboxDiagnosticsSnapshot,
  type SandboxHealthReport,
  type SandboxLocalGalleryMap,
  type SandboxSeedContext,
  type SandboxSessionHydrationCapability,
  type SandboxSessionOverlayState,
} from "../../Sandbox/types";
import {
  resolveSmartThemeTokens,
  type CardAccentPalette,
  type TheaterStageSurfaceTheme,
} from "../../Sandbox/themeTokens";
import { isTheaterProxyUrl, stripInternalRetryParams } from "../../Service/theaterMediaProxy";
import { dispatchOpenTheaterLightbox, resolveLocalGalleryOverride } from "./cardGallery";
import { expandStatDataMacroStrings } from "./renderers/theaterDisplayRegex";
import { theaterSessionStore } from "./stores/theaterSessionStore";
export { isMvuVariableUpdateDebugScript as isMvuVariableUpdateDebugRegex } from "./renderers/theaterDisplayRegex";

const expandedStatMacroCache = new WeakMap<
  object,
  { charName: string; userName: string; result: Record<string, unknown> }
>();
const normalizedSeedObjects = new WeakSet<object>();

function expandStatDataCached(
  raw: Record<string, unknown>,
  charName: string,
  userName: string,
): Record<string, unknown> {
  if (!charName.trim() && !userName.trim()) return raw;
  const hit = expandedStatMacroCache.get(raw);
  if (hit && hit.charName === charName && hit.userName === userName) {
    return hit.result;
  }
  const expanded =
    (expandStatDataMacroStrings(raw, charName, userName) as
      | Record<string, unknown>
      | undefined) ?? raw;
  expandedStatMacroCache.set(raw, { charName, userName, result: expanded });
  return expanded;
}

function normalizeSeedStatMacros(seed: SandboxSeedContext): SandboxSeedContext {
  // Fast-path: seeds built via `buildWidgetSeedContext` are already macro-normalized with WeakMap caching.
  if (normalizedSeedObjects.has(seed)) return seed;
  const charName = seed.charData?.name ?? "";
  const userName = seed.personaName ?? "";
  if (!charName.trim() && !userName.trim()) return seed;

  const nextStat =
    seed.statData && typeof seed.statData === "object"
      ? expandStatDataCached(seed.statData, charName, userName)
      : seed.statData;
  const nextPrevStat =
    seed.previousStatData && typeof seed.previousStatData === "object"
      ? expandStatDataCached(seed.previousStatData, charName, userName)
      : seed.previousStatData;

  let chatChanged = false;
  let nextChatMessages = seed.chatMessages;
  if (Array.isArray(seed.chatMessages) && seed.chatMessages.length > 0) {
    let copied: typeof seed.chatMessages | null = null;
    for (let i = 0; i < seed.chatMessages.length; i++) {
      const msg = seed.chatMessages[i];
      const msgStat = msg?.data?.stat_data;
      if (msgStat && typeof msgStat === "object" && !Array.isArray(msgStat)) {
        const expanded = expandStatDataCached(
          msgStat as Record<string, unknown>,
          charName,
          userName,
        );
        if (expanded !== msgStat) {
          if (!copied) {
            copied = seed.chatMessages.slice(0, i);
            chatChanged = true;
          }
          copied.push({
            ...msg,
            data: {
              ...msg.data,
              stat_data: expanded,
            },
          });
          continue;
        }
      }
      if (copied) copied.push(msg);
    }
    if (copied) nextChatMessages = copied;
  }

  if (
    nextStat === seed.statData &&
    nextPrevStat === seed.previousStatData &&
    !chatChanged
  ) {
    normalizedSeedObjects.add(seed);
    return seed;
  }

  const normalized: SandboxSeedContext = {
    ...seed,
    statData: nextStat,
    ...(seed.previousStatData !== undefined ? { previousStatData: nextPrevStat } : {}),
    chatMessages: nextChatMessages,
  };
  normalizedSeedObjects.add(normalized);
  return normalized;
}

function unwrapSandboxProxyImageUrl(raw: string): string {
  const trimmed = (raw || "").trim();
  if (!trimmed) return "";
  if (isTheaterProxyUrl(trimmed) || /^\/proxy\?/i.test(trimmed)) {
    try {
      const parsed = new URL(trimmed, "https://elaina-sandbox.localhost");
      const upstream = parsed.searchParams.get("url");
      if (upstream && upstream.trim()) {
        return stripInternalRetryParams(upstream.trim());
      }
    } catch {
      const m = trimmed.match(/[?&]url=([^&]+)/i);
      if (m?.[1]) {
        try {
          return stripInternalRetryParams(decodeURIComponent(m[1]).trim());
        } catch {
          return stripInternalRetryParams(m[1].trim());
        }
      }
    }
  }
  return stripInternalRetryParams(trimmed);
}

export interface ExtractedCardHtmlWidget {
  id: string;
  name: string;
  html: string;
  isStatusWidget: boolean;
}

export type TheaterHtmlWidgetSeedContext = SandboxSeedContext;

export const THEATER_SANDBOX_CONTEXTMENU_EVENT = "elaina:theater-sandbox-contextmenu";

export interface TheaterSandboxContextMenuDetail {
  x: number;
  y: number;
  widgetName: string;
  editable: boolean;
  readOnly: boolean;
  hasSelection: boolean;
  selectedText: string;
  imageSrc?: string;
  imageAlt?: string;
  linkHref?: string;
  onEditAction: (
    action: "undo" | "redo" | "cut" | "copy" | "paste" | "selectAll",
    text?: string,
  ) => void;
  onReload: () => void;
  onExpand?: () => void;
  onFallbackToGrimoire?: () => void;
}

export interface TheaterHtmlWidgetProps {
  sessionId?: string | null;
  widget: ExtractedCardHtmlWidget;
  seed: TheaterHtmlWidgetSeedContext;
  /** Optional page-scoped CSS stylesheets hoisted from shared-stylesheet preset regexes (e.g. Hemini). */
  sharedStyles?: string[];
  minHeight?: number;
  maxHeight?: number;
  className?: string;
  reloadVersion?: number;
  lazyMount?: boolean;
  enablePromptReadyHook?: boolean;
  isSessionScriptHost?: boolean;
  /** Fill parent container at 100% width & height (used by floating viewport session script overlays). */
  viewportOverlayMode?: boolean;
  onDiagnosticsChange?: (diagnostics: SandboxDiagnosticsSnapshot) => void;
  onUpdateStatData?: (statData: Record<string, unknown>, merge: boolean) => void;
  onSetMessage?: (messageId: number, message: string, swipeId?: number) => void;
  onCreateMessages?: (messages: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText?: (text: string) => void;
  onSetInput?: (text: string) => void;
  onNotice?: (message: string) => void;
  onFallbackToGrimoire?: () => void;
  onRequestReload?: () => void;
  onRequestExpand?: () => void;
  onSessionUpdated?: (session: TheaterSession) => void;
  onWorldbooksUpdated?: (worldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated?: (globalVars: Record<string, string>) => void;
  onPresetUpdated?: (preset: TheaterPreset) => void;
  onCardUpdated?: (card: TheaterCharacterCard) => void;
  onGlobalRegexUpdated?: (regexes: TheaterRegexScript[]) => void;
  onTriggerContinue?: (overrideSession?: TheaterSession) => void;
  onContentBoundsChange?: (bounds: { contentInsetRight: number }) => void;
  onSessionInjectedStylesChange?: (styles: string[]) => void;
  onSessionHydrationCapabilityChange?: (cap: SandboxSessionHydrationCapability) => void;
  onSessionOverlayStateChange?: (overlay: SandboxSessionOverlayState) => void;
  onSessionFragmentHydratorReady?: (
    hydrator:
      | ((fragments: Record<string, string>, messageId?: number) => Promise<Record<string, string>>)
      | null,
  ) => void;
}

function hashQuick(input: string): string {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(36);
}

function mixFnv(h: number, text: string): number {
  let acc = h ^ 0x9e3779b9;
  for (let i = 0; i < text.length; i++) {
    acc ^= text.charCodeAt(i);
    acc = Math.imul(acc, 16777619);
  }
  return acc;
}

/**
 * Computes a lightweight content hash across heavy seed fields (`lorebookEntries`, `activePreset`,
 * `tavernRegexes`, `localGallery`, worldbook/preset name lists) so in-place edits or enabled-flag
 * toggles trigger a full `patch_state` even when array lengths do not change.
 */
function computeHeavySeedSignature(seed: SandboxSeedContext): string {
  let h = 2166136261;

  const lore = seed.lorebookEntries ?? [];
  h = mixFnv(h, `L:${lore.length}`);
  for (let i = 0; i < lore.length; i++) {
    const e = lore[i];
    h = mixFnv(h, e.book || "");
    h = mixFnv(h, e.name || "");
    h = mixFnv(h, e.content || "");
  }

  const preset = seed.activePreset;
  h = mixFnv(h, `P:${preset?.id ?? ""}:${preset?.name ?? ""}:${preset?.prompts?.length ?? 0}`);
  if (preset?.prompts) {
    for (let i = 0; i < preset.prompts.length; i++) {
      const p = preset.prompts[i];
      h = mixFnv(
        h,
        `${p.id}|${p.identifier}|${p.name}|${p.role}|${p.enabled ? 1 : 0}|${p.marker ? 1 : 0}|${p.injection_position ?? ""}|${p.injection_depth ?? ""}|${p.injection_order ?? ""}`,
      );
      h = mixFnv(h, p.content || "");
    }
  }

  const regexes = seed.tavernRegexes ?? [];
  h = mixFnv(h, `R:${regexes.length}`);
  for (let i = 0; i < regexes.length; i++) {
    const r = regexes[i];
    h = mixFnv(
      h,
      `${r.id}|${r.script_name}|${r.enabled ? 1 : 0}|${r.markdown_only ? 1 : 0}|${r.prompt_only ? 1 : 0}`,
    );
    h = mixFnv(h, r.find_regex || "");
    h = mixFnv(h, r.replace_string || "");
  }

  const galleryEntries = Object.entries(seed.localGallery?.byRelPath ?? {});
  h = mixFnv(h, `G:${galleryEntries.length > 0 ? (seed.localGallery?.cardId ?? "") : ""}:${galleryEntries.length}`);
  for (let i = 0; i < galleryEntries.length; i++) {
    h = mixFnv(h, galleryEntries[i][0]);
    h = mixFnv(h, galleryEntries[i][1]);
  }

  if (seed.worldbookNames?.length) {
    h = mixFnv(h, `W:${seed.worldbookNames.join(",")}`);
  }
  if (seed.globalWorldbookNames?.length) {
    h = mixFnv(h, `GW:${seed.globalWorldbookNames.join(",")}`);
  }
  if (seed.charWorldbookNames) {
    h = mixFnv(
      h,
      `CW:${seed.charWorldbookNames.primary ?? ""}:${(seed.charWorldbookNames.additional ?? []).join(",")}`,
    );
  }
  if (seed.presetNames?.length) {
    h = mixFnv(h, `PN:${seed.presetNames.join(",")}`);
  }
  const memTables = Array.isArray(seed.memoryTables) ? seed.memoryTables : [];
  if (memTables.length > 0) {
    h = mixFnv(h, `MT:${JSON.stringify(memTables)}`);
  }
  const qrSets = seed.quickReplySets ?? [];
  if (qrSets.length > 0) {
    h = mixFnv(h, `QR:${JSON.stringify(qrSets)}`);
  }

  return `${lore.length}:${preset?.prompts?.length ?? 0}:${regexes.length}:${galleryEntries.length}:${memTables.length}:${qrSets.length}:${(h >>> 0).toString(36)}`;
}

/**
 * Privileged / internal host event names that untrusted card widgets MUST NOT spoof via
 * `elaina_sandbox_custom_event`.
 */
const RESERVED_HOST_CUSTOM_EVENTS = new Set([
  "elaina_script_buttons_updated",
  "variables_updated",
  "mvu_variable_update_ended",
  "mag_variable_update_ended",
  "lorebook_updated",
  "worldinfo_updated",
  "generation_started",
  "generation_ended",
  "generation_stopped",
  "message_received",
  "message_sent",
  "chat_changed",
  "chat_created",
  "chat_completion_prompt_ready",
  "chat_completion_settings_ready",
]);

function resolveScrollableStageBounds(containerEl: HTMLElement | null): {
  clipTop: number;
  clipBottom: number;
  stageHeight: number;
} {
  let clipTop = 0;
  let clipBottom = typeof window !== "undefined" ? window.innerHeight : 760;
  let stageHeight = clipBottom;
  let foundScrollAncestor = false;

  // Walk strictly ABOVE `containerEl` (`containerRef.current`, which has `overflow-y: hidden`
  // and tightly hugs the iframe height). Including `containerEl` would intersect with the
  // iframe's own height and create a downward feedback ratchet when `--elaina-stage-vh` updates.
  for (
    let node = containerEl?.parentElement ?? null;
    node && node !== document.body && node !== document.documentElement;
    node = node.parentElement
  ) {
    const cs = window.getComputedStyle(node);
    const oy = cs.overflowY;
    if (oy === "visible") continue;
    const r = node.getBoundingClientRect();
    clipTop = Math.max(clipTop, r.top);
    clipBottom = Math.min(clipBottom, r.bottom);
    if (!foundScrollAncestor && (oy === "auto" || oy === "scroll" || oy === "overlay")) {
      let candidateH = node.clientHeight > 0 ? node.clientHeight : r.height;
      // Inside content-hugging modals with `max-height` (e.g. `max-h-[94vh]` without fixed `height`),
      // `node.clientHeight` shrinks to fit the iframe; derive the modal's true viewport budget from
      // computed `maxHeight` minus sibling header chrome so `--elaina-stage-vh` never ratchets down.
      const maxH = Number.parseFloat(cs.maxHeight);
      if (Number.isFinite(maxH) && maxH > candidateH) {
        candidateH = maxH;
      } else if (node.parentElement) {
        const pCs = window.getComputedStyle(node.parentElement);
        const pMaxH = Number.parseFloat(pCs.maxHeight);
        if (Number.isFinite(pMaxH) && pMaxH > 0) {
          const nonScrollChrome = Math.max(0, node.parentElement.clientHeight - node.clientHeight);
          const modalBudget = pMaxH - nonScrollChrome;
          if (modalBudget > candidateH) {
            candidateH = modalBudget;
          }
        }
      }
      if (candidateH > 0) {
        stageHeight = candidateH;
        foundScrollAncestor = true;
      }
    }
  }

  if (!foundScrollAncestor) {
    const clippedH = clipBottom - clipTop;
    stageHeight =
      clippedH > 0 ? clippedH : typeof window !== "undefined" ? window.innerHeight : 760;
  }

  return {
    clipTop,
    clipBottom,
    stageHeight: Math.max(240, Math.round(stageHeight)),
  };
}

function computeVisibleViewportSlice(
  iframeEl: HTMLIFrameElement | null,
  containerEl: HTMLElement | null,
): { top: number; height: number; stageHeight: number } {
  const { clipTop, clipBottom, stageHeight } = resolveScrollableStageBounds(containerEl);
  if (!iframeEl) {
    return { top: 0, height: stageHeight, stageHeight };
  }
  const rect = iframeEl.getBoundingClientRect();
  let top = Math.max(0, clipTop - rect.top);
  let bottom = Math.max(top, Math.min(rect.height, clipBottom - rect.top));
  // Keep a usable minimum slice when only a sliver of the iframe is on screen.
  const minSlice = Math.min(rect.height, 240);
  if (bottom - top < minSlice) {
    if (top + minSlice <= rect.height) {
      bottom = top + minSlice;
    } else {
      bottom = rect.height;
      top = Math.max(0, bottom - minSlice);
    }
  }
  const height = Math.max(1, bottom - top);
  return {
    top: Math.round(top),
    height: Math.round(height),
    stageHeight,
  };
}

/**
 * Isolated `elaina-sandbox` iframe host component with origin-pinned JSON-RPC routing,
 * real-time host event broadcasting, deterministic reload teardown, and diagnostics UI.
 */
export const TheaterHtmlWidget: React.FC<TheaterHtmlWidgetProps> = ({
  sessionId,
  widget,
  seed,
  sharedStyles,
  minHeight = 84,
  maxHeight = 16000,
  className = "",
  reloadVersion = 0,
  lazyMount = false,
  enablePromptReadyHook = false,
  isSessionScriptHost = false,
  viewportOverlayMode = false,
  onDiagnosticsChange,
  onUpdateStatData,
  onSetMessage,
  onCreateMessages,
  onSendText,
  onSetInput,
  onNotice,
  onFallbackToGrimoire,
  onRequestReload,
  onRequestExpand,
  onSessionUpdated,
  onWorldbooksUpdated,
  onGlobalVarsUpdated,
  onPresetUpdated,
  onCardUpdated,
  onGlobalRegexUpdated,
  onTriggerContinue,
  onContentBoundsChange,
  onSessionInjectedStylesChange,
  onSessionHydrationCapabilityChange,
  onSessionOverlayStateChange,
  onSessionFragmentHydratorReady,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const [isVisibleToMount, setIsVisibleToMount] = useState<boolean>(!lazyMount);
  const [frameHeight, setFrameHeight] = useState<number>(
    Math.min(maxHeight, Math.max(minHeight, 160)),
  );
  const lastCommittedFrameHeightRef = useRef<number>(frameHeight);
  const [diagnostics, setDiagnostics] = useState<SandboxDiagnosticsSnapshot | null>(null);
  const [health, setHealth] = useState<SandboxHealthReport | null>(null);
  const [bypassCircuitBreaker, setBypassCircuitBreaker] = useState(false);
  const [emptyFuseProbeExpired, setEmptyFuseProbeExpired] = useState(false);
  const [localRetryNonce, setLocalRetryNonce] = useState(0);
  const [diagExpanded, setDiagExpanded] = useState(false);
  // Chromium paints an opaque canvas behind an iframe whose document color-scheme differs from the
  // owner element's. The sandbox document stays `normal` (light) until the mount handshake applies
  // the stage theme, so the owner only adopts the stage scheme after that handshake.
  const [themeHandshakeDone, setThemeHandshakeDone] = useState(false);
  const [scriptsReady, setScriptsReady] = useState(false);

  useEffect(() => {
    if (!lazyMount || isVisibleToMount) return;
    const el = containerRef.current;
    if (!el || typeof IntersectionObserver === "undefined") {
      setIsVisibleToMount(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          setIsVisibleToMount(true);
          observer.disconnect();
        }
      },
      { rootMargin: "240px 0px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [lazyMount, isVisibleToMount]);

  const effectiveHtml = useMemo(() => {
    const raw = widget.html;
    if (!sharedStyles || sharedStyles.length === 0) return raw;
    const styleBlock = sharedStyles
      .map((css) => `<style data-elaina-shared-style="1">${css.replace(/<\/style/gi, "<\\/style")}</style>`)
      .join("\n");
    if (/<\/head>/i.test(raw)) {
      return raw.replace(/<\/head>/i, `${styleBlock}\n</head>`);
    }
    return `${styleBlock}\n${raw}`;
  }, [widget.html, sharedStyles]);

  const likelyFullViewportWidget = useMemo(() => {
    if (isSessionScriptHost) return false;
    const h = effectiveHtml;
    if (!h) return false;
    if (widget.isStatusWidget) {
      if (/<canvas\b/i.test(h)) return true;
      return (
        /(?:^|[}\s,])(?:html|body)(?:\s*,\s*(?:html|body))*\s*\{[^}]*?(?:^|[;\s])(?:min-)?height\s*:\s*(?:100(?:d|s|l)?vh\b|100%(?![\w.%]))/im.test(
          h,
        ) ||
        /<body\b[^>]*\bstyle\s*=\s*["'][^"']*(?:min-)?height\s*:\s*(?:100(?:d|s|l)?vh\b|100%(?![\w.%]))/i.test(
          h,
        )
      );
    }
    return (
      /(?:100|[7-9]\d)(?:d|s|l)?vh\b/i.test(h) ||
      /(?:^|[;{\s])(?:min-)?height\s*:\s*100%(?![\w.%])/i.test(h) ||
      /position\s*:\s*fixed\b/i.test(h) ||
      /<canvas\b/i.test(h)
    );
  }, [effectiveHtml, isSessionScriptHost, widget.isStatusWidget]);

  const htmlHash = useMemo(() => hashQuick(effectiveHtml), [effectiveHtml]);
  const instanceId = useMemo(
    () =>
      `${widget.id}_${htmlHash}_r${reloadVersion}_${localRetryNonce}_${Math.random().toString(36).slice(2, 7)}`,
    [widget.id, htmlHash, reloadVersion, localRetryNonce],
  );
  const { url: hostUrl, env: sandboxEnv } = useMemo(
    () =>
      resolveSandboxHostUrl({
        instanceId,
        reloadNonce: `${htmlHash}_${reloadVersion}_${localRetryNonce}`,
      }),
    [instanceId, htmlHash, reloadVersion, localRetryNonce],
  );

  const normalizedSeed = useMemo(() => normalizeSeedStatMacros(seed), [seed]);
  const seedRef = useRef(normalizedSeed);
  seedRef.current = normalizedSeed;
  const htmlRef = useRef(effectiveHtml);
  htmlRef.current = effectiveHtml;
  const sessionIdRef = useRef(sessionId);
  sessionIdRef.current = sessionId;
  const isSessionScriptHostRef = useRef(isSessionScriptHost);
  isSessionScriptHostRef.current = isSessionScriptHost;
  const heightBoundsRef = useRef({ minHeight, maxHeight });
  heightBoundsRef.current = { minHeight, maxHeight };
  const mountedRef = useRef(false);
  const lastHeavySeedSigRef = useRef<string>("");

  // Pre-size full-viewport / canvas / fixed-app iframes to the true scrollable stage height
  // before sandbox boot so scripts reading `window.innerHeight` on `DOMContentLoaded` never see 160px.
  useLayoutEffect(() => {
    if (!isVisibleToMount || !likelyFullViewportWidget || mountedRef.current) return;
    const { stageHeight } = resolveScrollableStageBounds(containerRef.current);
    const { minHeight: minH, maxHeight: maxH } = heightBoundsRef.current;
    const initialTarget = Math.min(
      maxH,
      Math.max(minH, Math.max(460, Math.round(stageHeight - 16))),
    );
    setFrameHeight((prev) => (prev < initialTarget ? initialTarget : prev));
  }, [isVisibleToMount, likelyFullViewportWidget, instanceId]);
  useLayoutEffect(() => {
    const prevHeight = lastCommittedFrameHeightRef.current;
    if (frameHeight === prevHeight) return;
    lastCommittedFrameHeightRef.current = frameHeight;
    if (viewportOverlayMode || isSessionScriptHost) return;
    window.dispatchEvent(
      new CustomEvent("elaina:theater-iframe-resized", {
        detail: {
          delta: frameHeight - prevHeight,
          height: frameHeight,
          iframeEl: iframeRef.current,
        },
      }),
    );
  }, [frameHeight, viewportOverlayMode, isSessionScriptHost]);

  const pendingPromptReadyRef = useRef(
    new Map<string, { resolve: (chat: Array<Record<string, unknown>>) => void; timerId: number }>(),
  );
  const pendingHydrateRef = useRef(
    new Map<
      string,
      {
        resolve: (fragments: Record<string, string>) => void;
        timerId: number;
        fallback: Record<string, string>;
      }
    >(),
  );
  const lastContentInsetRightRef = useRef<number | null>(null);
  const lastSessionStylesSigRef = useRef<string>("");
  const lastHydrationCapSigRef = useRef<string>("");
  const lastOverlayStateSigRef = useRef<string>("");
  const callbacksRef = useRef({
    onDiagnosticsChange,
    onUpdateStatData,
    onSetMessage,
    onCreateMessages,
    onSendText,
    onSetInput,
    onNotice,
    onFallbackToGrimoire,
    onRequestReload,
    onRequestExpand,
    onSessionUpdated,
    onWorldbooksUpdated,
    onGlobalVarsUpdated,
    onPresetUpdated,
    onCardUpdated,
    onGlobalRegexUpdated,
    onTriggerContinue,
    onContentBoundsChange,
    onSessionInjectedStylesChange,
    onSessionHydrationCapabilityChange,
    onSessionOverlayStateChange,
    onSessionFragmentHydratorReady,
  });
  callbacksRef.current = {
    onDiagnosticsChange,
    onUpdateStatData,
    onSetMessage,
    onCreateMessages,
    onSendText,
    onSetInput,
    onNotice,
    onFallbackToGrimoire,
    onRequestReload,
    onRequestExpand,
    onSessionUpdated,
    onWorldbooksUpdated,
    onGlobalVarsUpdated,
    onPresetUpdated,
    onCardUpdated,
    onGlobalRegexUpdated,
    onTriggerContinue,
    onContentBoundsChange,
    onSessionInjectedStylesChange,
    onSessionHydrationCapabilityChange,
    onSessionOverlayStateChange,
    onSessionFragmentHydratorReady,
  };

  const postToSandbox = (payload: HostToSandboxMessage) => {
    const win = iframeRef.current?.contentWindow;
    if (!win) return;
    const targetOrigin =
      sandboxEnv.isIsolatedOrigin && sandboxEnv.origin ? sandboxEnv.origin : "*";
    try {
      win.postMessage(payload, targetOrigin);
    } catch {
      // ignore if frame unloaded
    }
  };
  const postToSandboxRef = useRef(postToSandbox);
  postToSandboxRef.current = postToSandbox;

  // Report the iframe-local slice visible inside the Theater scroll containers so the sandbox can
  // pin full-screen `position: fixed` overlays (card modals/lightboxes) to what the user can see
  // and resolve `--elaina-stage-vh` against the real scrollable stage/modal height.
  useEffect(() => {
    if (!themeHandshakeDone) return;
    const frame = iframeRef.current;
    if (!frame) return;
    let rafId = 0;
    let last = "";
    const measure = () => {
      rafId = 0;
      const el = iframeRef.current;
      if (!el) return;
      const { top, height, stageHeight } = computeVisibleViewportSlice(el, containerRef.current);
      const key = `${top}:${height}:${stageHeight}`;
      if (key === last) return;
      last = key;
      postToSandboxRef.current({
        channel: SANDBOX_CHANNEL,
        instanceId,
        type: "elaina_sandbox_visible_viewport",
        top,
        height,
        stageHeight,
      });
    };
    const schedule = () => {
      if (!rafId) rafId = window.requestAnimationFrame(measure);
    };
    schedule();
    // Attach scroll & resize listeners ONLY to actual scrollable ancestors above `containerRef`
    // (plus `window`), so composer collapse / Zen mode / modal resize update `stageHeight` immediately.
    const scrollTargets: Array<Window | HTMLElement> = [window];
    const scrollElements: HTMLElement[] = [];
    for (
      let node = containerRef.current?.parentElement ?? frame.parentElement;
      node && node !== document.body && node !== document.documentElement;
      node = node.parentElement
    ) {
      const oy = window.getComputedStyle(node).overflowY;
      if (oy === "auto" || oy === "scroll" || oy === "overlay") {
        scrollTargets.push(node);
        scrollElements.push(node);
      }
    }
    for (const target of scrollTargets) {
      target.addEventListener("scroll", schedule, { passive: true });
    }
    window.addEventListener("resize", schedule);
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(schedule) : null;
    ro?.observe(frame);
    for (const scrollEl of scrollElements) {
      ro?.observe(scrollEl);
    }
    return () => {
      if (rafId) window.cancelAnimationFrame(rafId);
      for (const target of scrollTargets) {
        target.removeEventListener("scroll", schedule);
      }
      window.removeEventListener("resize", schedule);
      ro?.disconnect();
    };
  }, [themeHandshakeDone, instanceId]);

  useLayoutEffect(() => {
    mountedRef.current = false;
    lastContentInsetRightRef.current = null;
    lastSessionStylesSigRef.current = "";
    lastHydrationCapSigRef.current = "";
    setDiagnostics(null);
    setHealth(null);
    setEmptyFuseProbeExpired(false);
    setDiagExpanded(false);
    setThemeHandshakeDone(false);
    setScriptsReady(false);
    // StrictMode / remount safety: restore `hostUrl` if a prior cleanup reset `src` to `about:blank`
    // on the same reused iframe element.
    const existingFrame = iframeRef.current;
    if (existingFrame && existingFrame.getAttribute("src") === "about:blank" && hostUrl) {
      try {
        existingFrame.src = hostUrl;
      } catch {
        // ignore
      }
    }

    const reportHydrationCapability = (cap: SandboxSessionHydrationCapability | undefined) => {
      if (!isSessionScriptHostRef.current || !cap || typeof cap !== "object") return;
      const normalized: SandboxSessionHydrationCapability = {
        hasDomObserver: Boolean(cap.hasDomObserver),
        hasRenderListener: Boolean(cap.hasRenderListener),
        injectedStyleCount:
          typeof cap.injectedStyleCount === "number" && Number.isFinite(cap.injectedStyleCount)
            ? Math.max(0, Math.floor(cap.injectedStyleCount))
            : 0,
      };
      const sig = `${normalized.hasDomObserver ? 1 : 0}:${normalized.hasRenderListener ? 1 : 0}:${normalized.injectedStyleCount}`;
      if (sig !== lastHydrationCapSigRef.current) {
        lastHydrationCapSigRef.current = sig;
        callbacksRef.current.onSessionHydrationCapabilityChange?.(normalized);
      }
    };

    const onMessage = (event: MessageEvent) => {
      if (event.source !== iframeRef.current?.contentWindow) return;
      const originMatches = sandboxEnv.isIsolatedOrigin
        ? !sandboxEnv.origin || event.origin === sandboxEnv.origin
        : !event.origin ||
          event.origin === "null" ||
          !sandboxEnv.origin ||
          event.origin === sandboxEnv.origin;
      if (!originMatches) return;

      // Accept legacy SillyTavern `{ type: 'resizeIframe', height }` messages strictly from this pinned iframe.
      const rawData = event.data as { channel?: unknown; type?: unknown; height?: unknown } | null;
      if (
        rawData &&
        typeof rawData === "object" &&
        rawData.type === "resizeIframe" &&
        typeof rawData.height === "number" &&
        Number.isFinite(rawData.height) &&
        rawData.height > 0
      ) {
        const { minHeight: minH, maxHeight: maxH } = heightBoundsRef.current;
        const clamped = Math.max(minH, Math.min(maxH, Math.ceil(rawData.height)));
        setFrameHeight((prev) => (Math.abs(clamped - prev) < 2 ? prev : clamped));
        return;
      }

      // Handle raw (non-channel-wrapped) prompt injection sync messages from any sandbox iframe.
      if (
        rawData &&
        typeof rawData === "object" &&
        rawData.type === "elaina_prompt_injections_updated" &&
        rawData.channel !== SANDBOX_CHANNEL
      ) {
        const injData = rawData as {
          sessionId?: string | null;
          widgetId?: string;
          injections?: unknown;
          prompts?: unknown;
        };
        const targetSid = injData.sessionId ?? sessionIdRef.current;
        const widgetKey =
          typeof injData.widgetId === "string" && injData.widgetId.trim()
            ? injData.widgetId.trim()
            : instanceId;
        setWidgetPromptInjections(targetSid, widgetKey, injData.injections ?? injData.prompts ?? []);
        return;
      }

      // Relay card-defined `window.parent.postMessage(...)` payloads strictly between sibling
      // iframes in the same Theater session without ever exposing the host DOM.
      if (
        !(rawData && typeof rawData === "object" && rawData.channel === SANDBOX_CHANNEL)
      ) {
        broadcastTheaterPeerMessage(event.data, instanceId, sessionIdRef.current);
        return;
      }

      // Handle correlated `/ruby` slash RPC messages from this origin-pinned sandbox iframe.
      if (
        rawData.type === "elaina_th_ruby_command" &&
        (rawData as { instanceId?: unknown }).instanceId === instanceId
      ) {
        const rubyMsg = rawData as {
          reqId?: unknown;
          mode?: unknown;
          key?: unknown;
          task?: unknown;
          json?: unknown;
        };
        const reqId = typeof rubyMsg.reqId === "string" ? rubyMsg.reqId : "";
        if (!reqId) return;
        const postRubyResult = (payload: {
          ok: boolean;
          key?: string;
          content?: string;
          error?: string;
        }) => {
          const win = iframeRef.current?.contentWindow;
          if (!win) return;
          const targetOrigin =
            sandboxEnv.isIsolatedOrigin && sandboxEnv.origin ? sandboxEnv.origin : "*";
          try {
            win.postMessage(
              {
                channel: SANDBOX_CHANNEL,
                instanceId,
                type: "elaina_th_ruby_result",
                reqId,
                ok: payload.ok,
                ...(payload.key !== undefined ? { key: payload.key } : {}),
                ...(payload.content !== undefined ? { content: payload.content } : {}),
                ...(payload.error ? { error: payload.error } : {}),
              },
              targetOrigin,
            );
          } catch {
            // ignore if frame unloaded
          }
        };

        const mode =
          rubyMsg.mode === "run" ? "run" : rubyMsg.mode === "read" ? "read" : null;
        const keyStr = typeof rubyMsg.key === "string" ? rubyMsg.key.trim() : "";
        const taskStr = typeof rubyMsg.task === "string" ? rubyMsg.task.trim() : "";
        const fallbackKey = keyStr || taskStr;
        const activeSessionId = sessionIdRef.current;

        if (!mode) {
          postRubyResult({
            ok: false,
            key: fallbackKey,
            content: "",
            error: "Unsupported /ruby mode",
          });
          return;
        }
        if (!activeSessionId) {
          postRubyResult({
            ok: false,
            key: fallbackKey,
            content: "",
            error: "No active Theater session bound",
          });
          return;
        }

        const activeNodeId = theaterSessionStore.getState().currentStoryNode?.id ?? null;
        if (mode === "read") {
          const lookupKey = keyStr || taskStr;
          if (!lookupKey) {
            postRubyResult({
              ok: false,
              key: "",
              content: "",
              error: "RUBY read requires key",
            });
            return;
          }
          void theaterApi
            .rubyRead(activeSessionId, lookupKey, activeNodeId)
            .then((res) => {
              postRubyResult({
                ok: Boolean(res?.found),
                key: typeof res?.key === "string" && res.key ? res.key : lookupKey,
                content: typeof res?.content === "string" ? res.content : "",
              });
            })
            .catch((err) => {
              postRubyResult({
                ok: false,
                key: lookupKey,
                content: "",
                error: err instanceof Error ? err.message : String(err),
              });
            });
          return;
        }

        const runTask = taskStr || keyStr;
        if (!runTask) {
          postRubyResult({
            ok: false,
            key: "",
            content: "",
            error: "RUBY run requires task",
          });
          return;
        }
        void theaterApi
          .rubyRun(activeSessionId, runTask, activeNodeId)
          .then((res) => {
            if (res?.session) {
              if (callbacksRef.current.onSessionUpdated) {
                callbacksRef.current.onSessionUpdated(res.session);
              } else {
                theaterSessionStore.getHandlers().onSessionUpdated(res.session);
              }
            }
            postRubyResult({
              ok: Boolean(res?.ok),
              key: typeof res?.key === "string" && res.key ? res.key : runTask,
              content: typeof res?.content === "string" ? res.content : "",
              ...(res?.error ? { error: res.error } : {}),
            });
          })
          .catch((err) => {
            postRubyResult({
              ok: false,
              key: runTask,
              content: "",
              error: err instanceof Error ? err.message : String(err),
            });
          });
        return;
      }

      const msg = validateSandboxMessageEvent(event, instanceId, sandboxEnv);
      if (!msg) return;

      switch (msg.type) {
        case "elaina_sandbox_ready": {
          if (mountedRef.current) break;
          mountedRef.current = true;
          lastHeavySeedSigRef.current = computeHeavySeedSignature(seedRef.current);
          if (msg.tauriLeakDetected) {
            setDiagnostics((prev) => ({
              missingApis: prev?.missingApis ?? [],
              failedUrls: prev?.failedUrls ?? [],
              scriptErrors: prev?.scriptErrors ?? [],
              loadedVendors: prev?.loadedVendors ?? [],
              tauriLeakDetected: true,
            }));
          }
          // Send real scrollable stage height strictly BEFORE `elaina_sandbox_mount` (FIFO postMessage)
          // so `--elaina-stage-vh` is already accurate before card HTML/CSS/DOMContentLoaded runs.
          const initialViewport = computeVisibleViewportSlice(
            iframeRef.current,
            containerRef.current,
          );
          postToSandbox({
            channel: SANDBOX_CHANNEL,
            instanceId,
            type: "elaina_sandbox_visible_viewport",
            top: initialViewport.top,
            height: initialViewport.height,
            stageHeight: initialViewport.stageHeight,
          });
          postToSandbox({
            channel: SANDBOX_CHANNEL,
            instanceId,
            type: "elaina_sandbox_mount",
            html: htmlRef.current,
            seed: { ...seedRef.current, sessionId: sessionIdRef.current ?? seedRef.current.sessionId ?? null },
            proxyAvailable: sandboxEnv.proxyAvailable,
            vendorBasePath: sandboxEnv.vendorBasePath,
          });
          setThemeHandshakeDone(true);
          break;
        }
        case "elaina_sandbox_scripts_ready": {
          setScriptsReady(true);
          if (isSessionScriptHostRef.current) {
            reportHydrationCapability(msg.sessionHydrationCapability);
            if (sessionIdRef.current) {
              const missed = getSessionBootReplayItems(sessionIdRef.current, instanceId);
              for (const item of missed) {
                if (item.kind === "peer_message") {
                  postToSandbox({
                    channel: SANDBOX_CHANNEL,
                    instanceId,
                    type: "elaina_sandbox_peer_message",
                    payload: item.payload,
                  });
                } else if (item.kind === "custom_event" && item.eventName) {
                  postToSandbox({
                    channel: SANDBOX_CHANNEL,
                    instanceId,
                    type: "elaina_sandbox_host_event",
                    eventName: item.eventName,
                    payload: item.payload,
                    args: item.args,
                  });
                }
              }
            }
            const hydrateFragments = (
              fragments: Record<string, string>,
              messageId?: number,
            ): Promise<Record<string, string>> => {
              if (!mountedRef.current || !fragments || typeof fragments !== "object") {
                return Promise.resolve(fragments ?? {});
              }
              const entries = Object.entries(fragments);
              if (entries.length === 0) {
                return Promise.resolve({});
              }
              const reqId = `hyd_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
              return new Promise<Record<string, string>>((resolve) => {
                const timerId = window.setTimeout(() => {
                  const entry = pendingHydrateRef.current.get(reqId);
                  if (entry) {
                    pendingHydrateRef.current.delete(reqId);
                    entry.resolve(entry.fallback);
                  }
                }, 1800);
                pendingHydrateRef.current.set(reqId, {
                  resolve,
                  timerId,
                  fallback: fragments,
                });
                postToSandboxRef.current({
                  channel: SANDBOX_CHANNEL,
                  instanceId,
                  type: "elaina_session_hydrate_request",
                  requestId: reqId,
                  fragments,
                  ...(typeof messageId === "number" && Number.isFinite(messageId)
                    ? { messageId }
                    : {}),
                });
              });
            };
            callbacksRef.current.onSessionFragmentHydratorReady?.(hydrateFragments);
          }
          break;
        }
        case "elaina_session_hydration_capability": {
          reportHydrationCapability(msg.capability);
          break;
        }
        case "elaina_session_injected_styles": {
          if (isSessionScriptHostRef.current && Array.isArray(msg.styles)) {
            const normalized = msg.styles.filter(
              (s): s is string => typeof s === "string" && s.trim().length > 0,
            );
            const sig = normalized.join("\u0000");
            if (sig !== lastSessionStylesSigRef.current) {
              lastSessionStylesSigRef.current = sig;
              callbacksRef.current.onSessionInjectedStylesChange?.(normalized);
            }
          }
          break;
        }
        case "elaina_session_hydrate_response": {
          const pending = pendingHydrateRef.current.get(msg.requestId);
          if (pending) {
            window.clearTimeout(pending.timerId);
            pendingHydrateRef.current.delete(msg.requestId);
            const resolved =
              msg.fragments && typeof msg.fragments === "object"
                ? msg.fragments
                : pending.fallback;
            pending.resolve(resolved);
          }
          break;
        }
        case "elaina_iframe_height": {
          if (typeof msg.height === "number" && Number.isFinite(msg.height) && msg.height > 0) {
            const rawReportedH = Math.ceil(msg.height);
            const { minHeight: minH, maxHeight: maxH } = heightBoundsRef.current;
            const clamped = Math.max(minH, Math.min(maxH, rawReportedH));
            setFrameHeight((prev) => (Math.abs(clamped - prev) < 2 ? prev : clamped));
            // Auto-recover from a soft empty-render fuse if genuine content height arrives later.
            if (rawReportedH >= 48) {
              setHealth((prev) =>
                prev && prev.emptyRender && prev.scriptErrorCount === 0
                  ? {
                      ...prev,
                      emptyRender: false,
                      rootHeight: Math.max(prev.rootHeight, rawReportedH),
                    }
                  : prev,
              );
            }
          }
          if (
            typeof msg.contentInsetRight === "number" &&
            Number.isFinite(msg.contentInsetRight) &&
            msg.contentInsetRight >= 0
          ) {
            const nextInset = Math.max(0, Math.round(msg.contentInsetRight));
            if (lastContentInsetRightRef.current !== nextInset) {
              lastContentInsetRightRef.current = nextInset;
              callbacksRef.current.onContentBoundsChange?.({ contentInsetRight: nextInset });
            }
          }
          break;
        }
        case "elaina_prompt_injections_updated": {
          const targetSid = msg.sessionId ?? sessionIdRef.current;
          const widgetKey =
            typeof msg.widgetId === "string" && msg.widgetId.trim()
              ? msg.widgetId.trim()
              : instanceId;
          const fallbackPrompts =
            "prompts" in msg ? (msg as { prompts?: unknown }).prompts : undefined;
          setWidgetPromptInjections(targetSid, widgetKey, msg.injections ?? fallbackPrompts ?? []);
          break;
        }
        case "elaina_session_overlay_state": {
          if (isSessionScriptHostRef.current && msg.overlay) {
            const ov = msg.overlay;
            const rects = Array.isArray(ov.rects) ? ov.rects : [];
            const sig = `${ov.hasVisibleUi ? 1 : 0}:${ov.fullViewport ? 1 : 0}:${ov.dragging ? 1 : 0}:${rects
              .map((r) => `${r.left},${r.top},${r.right},${r.bottom}`)
              .join(";")}`;
            if (sig !== lastOverlayStateSigRef.current) {
              lastOverlayStateSigRef.current = sig;
              callbacksRef.current.onSessionOverlayStateChange?.({
                hasVisibleUi: Boolean(ov.hasVisibleUi),
                fullViewport: Boolean(ov.fullViewport),
                dragging: Boolean(ov.dragging),
                rects,
              });
            }
          }
          break;
        }
        case "elaina_sandbox_custom_event": {
          if (msg.eventName === "__elaina_sandbox_pointerdown") {
            window.dispatchEvent(new CustomEvent("elaina:theater-dismiss-contextmenu"));
            break;
          }
          const rawEventName = typeof msg.eventName === "string" ? msg.eventName.trim() : "";
          const lowerEventName = rawEventName.toLowerCase();
          if (lowerEventName === "elaina_prompt_injections_updated") {
            const payloadObj =
              msg.payload && typeof msg.payload === "object"
                ? (msg.payload as {
                    sessionId?: string | null;
                    widgetId?: string;
                    injections?: unknown;
                    prompts?: unknown;
                  })
                : null;
            const targetSid = payloadObj?.sessionId ?? sessionIdRef.current;
            const widgetKey =
              typeof payloadObj?.widgetId === "string" && payloadObj.widgetId.trim()
                ? payloadObj.widgetId.trim()
                : instanceId;
            setWidgetPromptInjections(
              targetSid,
              widgetKey,
              payloadObj?.injections ?? payloadObj?.prompts ?? [],
            );
            break;
          }
          if (
            rawEventName &&
            sessionIdRef.current &&
            !lowerEventName.startsWith("elaina_") &&
            !lowerEventName.startsWith("__elaina_") &&
            !RESERVED_HOST_CUSTOM_EVENTS.has(lowerEventName)
          ) {
            broadcastTheaterHostEvent(rawEventName, msg.payload, instanceId, {
              args: msg.args,
              sessionId: sessionIdRef.current,
              replayable: true,
            });
          }
          break;
        }
        case "elaina_sandbox_peer_message": {
          broadcastTheaterPeerMessage(msg.payload, instanceId, sessionIdRef.current);
          break;
        }
        case "elaina_sandbox_diagnostics": {
          setDiagnostics(msg.diagnostics);
          callbacksRef.current.onDiagnosticsChange?.(msg.diagnostics);
          break;
        }
        case "elaina_sandbox_health": {
          setScriptsReady(true);
          setHealth(msg.health);
          break;
        }
        case "elaina_th_update_vars": {
          if (msg.statData && typeof msg.statData === "object") {
            callbacksRef.current.onUpdateStatData?.(msg.statData, Boolean(msg.merge));
          }
          break;
        }
        case "elaina_th_set_message": {
          callbacksRef.current.onSetMessage?.(msg.messageId, msg.message ?? "", msg.swipeId);
          break;
        }
        case "elaina_th_create_messages": {
          if (Array.isArray(msg.messages) && msg.messages.length > 0) {
            callbacksRef.current.onCreateMessages?.(msg.messages);
          }
          break;
        }
        case "elaina_th_notice": {
          if (msg.message) callbacksRef.current.onNotice?.(msg.message);
          break;
        }
        case "elaina_th_script_buttons": {
          if (!sessionIdRef.current) break;
          broadcastTheaterHostEvent(
            "elaina_script_buttons_updated",
            {
              scriptId: msg.scriptId,
              scriptName: msg.scriptName,
              buttons: msg.buttons,
            },
            instanceId,
            { sessionId: sessionIdRef.current },
          );
          break;
        }
        case "elaina_th_trigger_slash": {
          const rawCmd = msg.command.trim();
          const sendMatch = rawCmd.match(/^\/(?:send|sendas|sys)\s+([\s\S]+)$/i);
          if (sendMatch) {
            callbacksRef.current.onSendText?.(sendMatch[1].trim());
            break;
          }
          const setInputMatch = rawCmd.match(/^\/setinput\s+([\s\S]+)$/i);
          if (setInputMatch) {
            callbacksRef.current.onSetInput?.(setInputMatch[1].trim());
            break;
          }
          const echoMatch = rawCmd.match(/^\/echo\s+([\s\S]+)$/i);
          if (echoMatch) {
            callbacksRef.current.onNotice?.(echoMatch[1].trim());
            break;
          }
          if (/^\/trigger\b/i.test(rawCmd)) {
            callbacksRef.current.onTriggerContinue?.();
            break;
          }
          const chainedSend = rawCmd.match(/\/send\s+([^|]+)/i);
          if (chainedSend) {
            callbacksRef.current.onSendText?.(chainedSend[1].trim());
          } else if (!rawCmd.startsWith("/")) {
            callbacksRef.current.onSendText?.(rawCmd);
          }
          break;
        }
        case "elaina_sandbox_contextmenu": {
          const rect = iframeRef.current?.getBoundingClientRect();
          const x = Math.round((rect?.left ?? 0) + (Number.isFinite(msg.clientX) ? msg.clientX : 0));
          const y = Math.round((rect?.top ?? 0) + (Number.isFinite(msg.clientY) ? msg.clientY : 0));
          const detail: TheaterSandboxContextMenuDetail = {
            x,
            y,
            widgetName: widget.name || "卡内组件",
            editable: Boolean(msg.editable),
            readOnly: Boolean(msg.readOnly),
            hasSelection: Boolean(msg.hasSelection),
            selectedText: typeof msg.selectedText === "string" ? msg.selectedText : "",
            imageSrc: msg.imageSrc,
            imageAlt: msg.imageAlt,
            linkHref: msg.linkHref,
            onEditAction: (action, text) =>
              postToSandbox({
                channel: SANDBOX_CHANNEL,
                instanceId,
                type: "elaina_sandbox_edit_action",
                action,
                text,
              }),
            onReload: () => {
              if (callbacksRef.current.onRequestReload) {
                callbacksRef.current.onRequestReload();
              } else {
                setLocalRetryNonce((n) => n + 1);
              }
            },
            onExpand: callbacksRef.current.onRequestExpand,
            onFallbackToGrimoire: callbacksRef.current.onFallbackToGrimoire,
          };
          window.dispatchEvent(new CustomEvent(THEATER_SANDBOX_CONTEXTMENU_EVENT, { detail }));
          break;
        }
        case "elaina_sandbox_open_lightbox": {
          const rawUrl = unwrapSandboxProxyImageUrl(msg.url);
          if (!rawUrl) break;
          const resolvedSrc = resolveLocalGalleryOverride(rawUrl) || rawUrl;
          const gallery = Array.isArray(msg.gallery)
            ? msg.gallery
                .map((entry) => {
                  const gRaw = unwrapSandboxProxyImageUrl(entry?.url ?? "");
                  if (!gRaw) return null;
                  return {
                    src: resolveLocalGalleryOverride(gRaw) || gRaw,
                    rawUrl: gRaw,
                    title: entry?.alt?.trim() || widget.name || "卡内插图",
                  };
                })
                .filter(
                  (entry): entry is { src: string; rawUrl: string; title: string } =>
                    entry !== null,
                )
            : undefined;
          dispatchOpenTheaterLightbox({
            src: resolvedSrc,
            rawUrl,
            title: msg.alt?.trim() || widget.name || "卡内插图",
            ...(gallery && gallery.length > 0 ? { gallery } : {}),
          });
          break;
        }
        case "elaina_sandbox_prompt_ready_response": {
          const pending = pendingPromptReadyRef.current.get(msg.requestId);
          if (pending) {
            window.clearTimeout(pending.timerId);
            pendingPromptReadyRef.current.delete(msg.requestId);
            pending.resolve(Array.isArray(msg.chat) ? msg.chat : []);
          }
          break;
        }
        case "elaina_sandbox_rpc_request": {
          const reqId = msg.requestId;
          const activeSessionId = sessionIdRef.current;
          if (!activeSessionId) {
            postToSandbox({
              channel: SANDBOX_CHANNEL,
              instanceId,
              type: "elaina_sandbox_rpc_response",
              requestId: reqId,
              ok: false,
              error: "No active Theater session bound",
            });
            break;
          }
          void dispatchSandboxHostRpc(activeSessionId, msg.method, msg.params)
            .then(({ result, effects }) => {
              const cbs = callbacksRef.current;
              if (effects.session) cbs.onSessionUpdated?.(effects.session);
              if (effects.worldbooks) cbs.onWorldbooksUpdated?.(effects.worldbooks);
              if (effects.globalVars) cbs.onGlobalVarsUpdated?.(effects.globalVars);
              if (effects.charVars) {
                broadcastTheaterHostEvent(
                  "elaina_char_vars_updated",
                  { charVars: effects.charVars, cardId: effects.session?.cardId },
                  instanceId,
                  { sessionId: activeSessionId },
                );
              }
              if (effects.preset) cbs.onPresetUpdated?.(effects.preset);
              if (effects.card) cbs.onCardUpdated?.(effects.card);
              if (effects.globalRegexScripts) {
                cbs.onGlobalRegexUpdated?.(effects.globalRegexScripts);
              }
              if (effects.variablesMutated) {
                const prevStatData = seedRef.current.statData ?? {};
                const resObj =
                  result && typeof result === "object"
                    ? (result as { activeStatData?: Record<string, unknown> })
                    : null;
                const rawNextStatData =
                  resObj?.activeStatData && typeof resObj.activeStatData === "object"
                    ? resObj.activeStatData
                    : prevStatData;
                const nextStatData =
                  (expandStatDataMacroStrings(
                    rawNextStatData,
                    seedRef.current.charData?.name,
                    seedRef.current.personaName,
                  ) as Record<string, unknown> | undefined) ?? rawNextStatData;
                const unifiedVars = {
                  ...(effects.session?.variables ?? {}),
                  stat_data: nextStatData,
                };
                broadcastTheaterHostEvent("variables_updated", unifiedVars, instanceId, {
                  sessionId: activeSessionId,
                });
                const statMutated =
                  Boolean(resObj?.activeStatData) &&
                  JSON.stringify(nextStatData) !== JSON.stringify(prevStatData);
                if (statMutated) {
                  const afterEnv = {
                    stat_data: nextStatData,
                    display_data: nextStatData,
                    delta_data: {},
                  };
                  const beforeEnv = { stat_data: prevStatData };
                  broadcastTheaterHostEvent("mvu_variable_update_ended", afterEnv, instanceId, {
                    args: [afterEnv, beforeEnv],
                    sessionId: activeSessionId,
                  });
                  broadcastTheaterHostEvent("mag_variable_update_ended", afterEnv, instanceId, {
                    args: [afterEnv, beforeEnv],
                    sessionId: activeSessionId,
                  });
                }
              }
              if (effects.lorebookMutated) {
                broadcastTheaterHostEvent(
                  "lorebook_updated",
                  { count: effects.worldbooks?.length ?? 0 },
                  instanceId,
                  { sessionId: activeSessionId },
                );
              }
              for (const echo of effects.echoes ?? []) {
                if (echo) cbs.onNotice?.(echo);
              }
              if (effects.setInput) {
                cbs.onSetInput?.(effects.setInput);
              }
              if (effects.queuedSends && effects.queuedSends.length > 0) {
                cbs.onSendText?.(effects.queuedSends.join("\n\n"));
              } else if (effects.triggerRequested) {
                cbs.onTriggerContinue?.(effects.session);
              }
              postToSandbox({
                channel: SANDBOX_CHANNEL,
                instanceId,
                type: "elaina_sandbox_rpc_response",
                requestId: reqId,
                ok: true,
                result,
              });
            })
            .catch((err) => {
              postToSandbox({
                channel: SANDBOX_CHANNEL,
                instanceId,
                type: "elaina_sandbox_rpc_response",
                requestId: reqId,
                ok: false,
                error: err instanceof Error ? err.message : String(err),
              });
            });
          break;
        }
      }
    };

    window.addEventListener("message", onMessage);
    return () => {
      window.removeEventListener("message", onMessage);
      // Clean teardown: signal sandbox observers/audio to dispose and reset iframe to `about:blank`
      // so WebView2/Chromium releases decoded media/WebGL buffers promptly on unmount or reload.
      const teardownFrame = iframeRef.current;
      if (teardownFrame) {
        const targetOrigin =
          sandboxEnv.isIsolatedOrigin && sandboxEnv.origin ? sandboxEnv.origin : "*";
        try {
          teardownFrame.contentWindow?.postMessage(
            {
              channel: SANDBOX_CHANNEL,
              instanceId,
              type: "elaina_sandbox_teardown",
            },
            targetOrigin,
          );
        } catch {
          // ignore if frame already unloaded
        }
        try {
          teardownFrame.src = "about:blank";
        } catch {
          // ignore
        }
      }
      for (const pending of pendingPromptReadyRef.current.values()) {
        window.clearTimeout(pending.timerId);
        pending.resolve([]);
      }
      pendingPromptReadyRef.current.clear();
      for (const pending of pendingHydrateRef.current.values()) {
        window.clearTimeout(pending.timerId);
        pending.resolve(pending.fallback);
      }
      pendingHydrateRef.current.clear();
      if (isSessionScriptHostRef.current) {
        callbacksRef.current.onSessionFragmentHydratorReady?.(null);
        if (lastSessionStylesSigRef.current !== "") {
          lastSessionStylesSigRef.current = "";
          callbacksRef.current.onSessionInjectedStylesChange?.([]);
        }
        if (lastHydrationCapSigRef.current !== "") {
          lastHydrationCapSigRef.current = "";
          callbacksRef.current.onSessionHydrationCapabilityChange?.({
            hasDomObserver: false,
            hasRenderListener: false,
            injectedStyleCount: 0,
          });
        }
        if (lastOverlayStateSigRef.current !== "") {
          lastOverlayStateSigRef.current = "";
          callbacksRef.current.onSessionOverlayStateChange?.({
            hasVisibleUi: false,
            fullViewport: false,
            dragging: false,
            rects: [],
          });
        }
      }
    };
  }, [
    instanceId,
    sandboxEnv,
  ]);

  // Clean up widget-scoped prompt injections on unmount or session switch.
  useEffect(() => {
    const sid = sessionId;
    const wid = instanceId;
    return () => {
      clearWidgetPromptInjections(sid, wid);
    };
  }, [sessionId, instanceId]);

  // Session-scoped `CHAT_COMPLETION_PROMPT_READY` interceptor registration.
  useEffect(() => {
    if (!enablePromptReadyHook || !sessionId) return;
    return registerSessionPromptReadyInterceptor((payload) => {
      if (!mountedRef.current) {
        return Promise.resolve(payload.chat);
      }
      const reqId = `pr_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
      return new Promise<Array<Record<string, unknown>>>((resolve) => {
        const timerId = window.setTimeout(() => {
          if (pendingPromptReadyRef.current.delete(reqId)) {
            resolve(payload.chat);
          }
        }, 3000);
        pendingPromptReadyRef.current.set(reqId, { resolve, timerId });
        postToSandboxRef.current({
          channel: SANDBOX_CHANNEL,
          instanceId,
          type: "elaina_sandbox_prompt_ready_request",
          requestId: reqId,
          payload,
        });
      });
    }, sessionId, instanceId);
  }, [enablePromptReadyHook, instanceId, sessionId]);

  // Session-scoped host event & cross-iframe peer message relay subscriptions.
  useEffect(() => {
    const unsubscribeHostEvents = subscribeTheaterHostEvents(
      (eventName, payload, originId, args) => {
        if (!mountedRef.current) return;
        if (originId && originId === instanceId) return;
        postToSandboxRef.current({
          channel: SANDBOX_CHANNEL,
          instanceId,
          type: "elaina_sandbox_host_event",
          eventName,
          payload,
          args,
        });
      },
      sessionId,
    );
    const unsubscribePeerMessages = subscribeTheaterPeerMessages(
      (payload, originId) => {
        if (!mountedRef.current) return;
        if (originId === instanceId) return;
        postToSandboxRef.current({
          channel: SANDBOX_CHANNEL,
          instanceId,
          type: "elaina_sandbox_peer_message",
          payload,
        });
      },
      sessionId,
    );
    return () => {
      unsubscribeHostEvents();
      unsubscribePeerMessages();
    };
  }, [sessionId, instanceId]);

  useEffect(() => {
    if (!mountedRef.current) return;
    const heavySig = computeHeavySeedSignature(normalizedSeed);
    if (heavySig !== lastHeavySeedSigRef.current) {
      lastHeavySeedSigRef.current = heavySig;
      postToSandbox({
        channel: SANDBOX_CHANNEL,
        instanceId,
        type: "elaina_sandbox_patch_state",
        seed: { ...normalizedSeed, sessionId: sessionId ?? normalizedSeed.sessionId ?? null },
        partial: false,
      });
    } else {
      // Incremental light patch: skip cloning multi-MB `lorebookEntries` / `activePreset` / `tavernRegexes`
      // across all mounted iframes on routine variable or turn updates.
      postToSandbox({
        channel: SANDBOX_CHANNEL,
        instanceId,
        type: "elaina_sandbox_patch_state",
        seed: {
          sessionId: sessionId ?? normalizedSeed.sessionId ?? null,
          statData: normalizedSeed.statData,
          ...(normalizedSeed.previousStatData !== undefined
            ? { previousStatData: normalizedSeed.previousStatData }
            : {}),
          variables: normalizedSeed.variables,
          globalVars: normalizedSeed.globalVars,
          charVars: normalizedSeed.charVars,
          chatMessages: normalizedSeed.chatMessages,
          currentMessageId: normalizedSeed.currentMessageId,
          lastMessageId: normalizedSeed.lastMessageId,
          personaName: normalizedSeed.personaName,
          ...(normalizedSeed.personaAvatarPath
            ? { personaAvatarPath: normalizedSeed.personaAvatarPath }
            : {}),
          ...(normalizedSeed.charAvatarPath
            ? { charAvatarPath: normalizedSeed.charAvatarPath }
            : {}),
          stageTheme: normalizedSeed.stageTheme,
          cardAccent: normalizedSeed.cardAccent,
          charData: normalizedSeed.charData,
        } as Partial<SandboxSeedContext>,
        partial: true,
      });
    }
  }, [normalizedSeed, sessionId, instanceId]);

  const diagSummary = useMemo(() => {
    const failedUrls = diagnostics?.failedUrls ?? [];
    const imageUrlRe =
      /\.(?:png|jpe?g|gif|webp|avif|svg|bmp|ico)(?:$|[?#&%])|image|img|avatar|cg|sprite|catbox/i;
    let failedImageCount = 0;
    let failedOtherUrlCount = 0;
    for (const u of failedUrls) {
      if (imageUrlRe.test(u)) failedImageCount += 1;
      else failedOtherUrlCount += 1;
    }
    const scriptCompatCount =
      (diagnostics?.scriptErrors.length ?? 0) +
      (diagnostics?.missingApis.length ?? 0) +
      (diagnostics?.tauriLeakDetected ? 1 : 0);
    const parts: string[] = [];
    if (failedImageCount > 0) parts.push(`${failedImageCount} 张图片加载失败`);
    if (failedOtherUrlCount > 0) parts.push(`${failedOtherUrlCount} 项资源加载失败`);
    if (scriptCompatCount > 0) parts.push(`${scriptCompatCount} 项脚本兼容提示`);
    return {
      total: failedUrls.length + scriptCompatCount,
      failedImageCount,
      failedOtherUrlCount,
      scriptCompatCount,
      text: parts.join(" · "),
    };
  }, [diagnostics]);

  const diagIssueCount = diagSummary.total;
  const isModernDiagSurface = seed.stageTheme !== undefined && seed.stageTheme !== "parchment";
  const isDarkDiagSurface =
    seed.stageTheme === "nocturne" ||
    (seed.stageTheme === "adaptive" && Boolean(seed.cardAccent?.isDarkCard));

  const hasUsableUi = Boolean(
    health && (health.textLen >= 20 || health.visibleElements > 0 || health.rootHeight >= 48),
  );

  // Automatic circuit-breaker: only trips on fatal empty/crashed renders after probe confirms
  // zero usable UI (never trips on healthy cards or clean zero-error conditional empty renders).
  const circuitBreakerReason: string | null = useMemo(() => {
    if (bypassCircuitBreaker || !health || hasUsableUi) return null;
    // Wait for `settled` probe before tripping so slow async remote cards can finish mounting.
    if (health.phase !== "settled") return null;
    if (health.scriptErrorCount > 0) {
      const firstErr = diagnostics?.scriptErrors?.[0] ?? "卡内脚本抛出未捕获异常";
      return `脚本运行异常导致界面未能渲染（${firstErr}）`;
    }
    if (health.emptyRender) {
      if (health.missingApiCount > 0) {
        return `依赖未实现的酒馆扩展接口（${(diagnostics?.missingApis ?? []).slice(0, 3).join(", ")}），界面为空白`;
      }
      if (health.failedUrlCount > 0) {
        return "远程界面脚本或样式未能加载，页面为空白";
      }
    }
    return null;
  }, [bypassCircuitBreaker, health, hasUsableUi, diagnostics]);

  // Clean zero-error conditional empty render (e.g. a card's status/CG widget intentionally renders
  // empty on the current turn when no matching block/data exists yet). Show a quiet, compact
  // 1-line bar instead of the alarmist circuit-breaker banner, while preserving the 15s grace
  // probe so delayed async mounts auto-recover seamlessly if visible content arrives later.
  const isCleanEmptyRender = Boolean(
    !bypassCircuitBreaker &&
      !isSessionScriptHost &&
      !circuitBreakerReason &&
      health &&
      !hasUsableUi &&
      health.phase === "settled" &&
      health.emptyRender &&
      health.scriptErrorCount === 0 &&
      health.missingApiCount === 0 &&
      health.failedUrlCount === 0,
  );

  const isSoftEmptyFuse = Boolean(
    (circuitBreakerReason || isCleanEmptyRender) &&
      health &&
      health.emptyRender &&
      health.scriptErrorCount === 0,
  );

  // Keep a soft empty-render fuse's iframe alive off-visual for a bounded 15s window so slow
  // async CDN / delayed DOM mounts auto-recover seamlessly if visible content arrives late.
  useEffect(() => {
    if (!isSoftEmptyFuse) {
      setEmptyFuseProbeExpired(false);
      return;
    }
    const timerId = window.setTimeout(() => {
      setEmptyFuseProbeExpired(true);
    }, 15000);
    return () => window.clearTimeout(timerId);
  }, [isSoftEmptyFuse, instanceId]);

  const effectiveCircuitBreakerReason = isSessionScriptHost ? null : circuitBreakerReason;
  const isSuppressedEmptySurface = Boolean(effectiveCircuitBreakerReason || isCleanEmptyRender);
  const shouldRenderLiveIframe =
    isVisibleToMount &&
    (!isSuppressedEmptySurface || (isSoftEmptyFuse && !emptyFuseProbeExpired));

  return (
    <div
      ref={containerRef}
      className={
        viewportOverlayMode
          ? "relative h-full w-full overflow-hidden"
          : "relative w-full max-w-full overflow-x-auto overflow-y-hidden"
      }
    >
      {effectiveCircuitBreakerReason && (
        <div
          onClick={(e) => e.stopPropagation()}
          className="rounded-[10px] border border-[#C69A6B]/75 bg-[#FAF2E4]/95 px-3.5 py-3 text-[12px] leading-relaxed text-[#523922] shadow-[0_2px_10px_rgba(72,54,34,0.07)]"
        >
          <div className="flex items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-1.5 font-semibold text-[#7A3520]">
              <span>▲</span>
              <span className="truncate">
                「{widget.name}」已自动保护熔断（避免白屏/卡死）
              </span>
            </div>
            <span className="shrink-0 rounded border border-[#C89D72]/60 bg-[#F5E6D0] px-1.5 py-0.5 text-[10px] text-[#7D4B24]">
              自动降级
            </span>
          </div>
          <p className="mt-1 text-[11.5px] text-[#6D5137] break-words">
            {circuitBreakerReason}
          </p>
          <div className="mt-2.5 flex flex-wrap items-center gap-2">
            {onFallbackToGrimoire && (
              <button
                type="button"
                onClick={onFallbackToGrimoire}
                className="rounded-md bg-[#9E3B49] px-2.5 py-1 text-[11px] font-medium text-[#FDF8EE] hover:bg-[#842D39] cursor-pointer"
              >
                切至书卷原生视图
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                setBypassCircuitBreaker(true);
                setHealth(null);
                setLocalRetryNonce((n) => n + 1);
              }}
              className="rounded-md border border-[#C4A574]/75 bg-[#FFFBF2] px-2.5 py-1 text-[11px] font-medium text-[#5E452A] hover:border-[#8E6A3A] cursor-pointer"
            >
              仍尝试原版（忽略熔断）
            </button>
            {diagIssueCount > 0 && (
              <button
                type="button"
                onClick={() => setDiagExpanded((v) => !v)}
                className="text-[11px] text-[#7D6448] hover:underline cursor-pointer"
              >
                {diagExpanded ? "收起诊断 ▴" : "查看诊断详情 ▾"}
              </button>
            )}
          </div>
        </div>
      )}
      {isCleanEmptyRender && (
        <div
          data-testid="theater-widget-clean-empty"
          onClick={(e) => e.stopPropagation()}
          className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--th-radius-control,7px)] border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-3 py-1.5 text-[11.5px] text-[var(--th-ink-muted)]"
        >
          <span className="min-w-0 truncate">
            「{widget.name}」当前幕无匹配展示内容
          </span>
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                setBypassCircuitBreaker(true);
                setHealth(null);
                setLocalRetryNonce((n) => n + 1);
              }}
              className="rounded border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[11px] text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] cursor-pointer"
            >
              重新挂载
            </button>
            {onRequestExpand && (
              <button
                type="button"
                onClick={onRequestExpand}
                className="rounded border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[11px] text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] cursor-pointer"
              >
                展开查看
              </button>
            )}
          </div>
        </div>
      )}
      {shouldRenderLiveIframe ? (
        <div
          className={
            isSuppressedEmptySurface
              ? "pointer-events-none absolute inset-x-0 top-0 -z-10 overflow-hidden opacity-0"
              : viewportOverlayMode
                ? "relative h-full w-full"
                : "relative w-full"
          }
          aria-hidden={isSuppressedEmptySurface ? true : undefined}
        >
          <iframe
            key={instanceId}
            ref={iframeRef}
            title={widget.name}
            scrolling="no"
            allow="autoplay"
            sandbox={sandboxEnv.isIsolatedOrigin ? "allow-scripts allow-same-origin" : "allow-scripts"}
            src={hostUrl}
            style={{
              height: viewportOverlayMode ? "100%" : `${frameHeight}px`,
              colorScheme: themeHandshakeDone
                ? resolveSmartThemeTokens(seed.stageTheme, seed.cardAccent).colorScheme
                : "light",
            }}
            data-sandbox-theme-ready={themeHandshakeDone ? "1" : "0"}
            className={`block w-full border-0 bg-transparent overflow-hidden ${viewportOverlayMode ? "h-full" : ""} ${className}`}
          />
          {!isSuppressedEmptySurface && !scriptsReady && !isSessionScriptHost && (
            <div
              aria-hidden="true"
              data-elaina-sandbox-loading="1"
              className={`pointer-events-none absolute inset-0 flex flex-col justify-center gap-2 rounded-lg px-4 py-3 ${
                isDarkDiagSurface
                  ? "bg-[#1A1D24]/70"
                  : isModernDiagSurface
                    ? "bg-[#F8FAFC]/75"
                    : "bg-[#FAF3E4]/75"
              }`}
            >
              <div
                className={`h-3 w-1/3 animate-pulse rounded ${
                  isDarkDiagSurface ? "bg-white/12" : "bg-[#C8AE82]/35"
                }`}
              />
              <div
                className={`h-2.5 w-3/4 animate-pulse rounded ${
                  isDarkDiagSurface ? "bg-white/8" : "bg-[#C8AE82]/25"
                }`}
              />
              <div
                className={`h-2.5 w-1/2 animate-pulse rounded ${
                  isDarkDiagSurface ? "bg-white/8" : "bg-[#C8AE82]/20"
                }`}
              />
            </div>
          )}
        </div>
      ) : !isSuppressedEmptySurface ? (
        <div
          style={{ height: `${Math.max(minHeight, 120)}px` }}
          className="flex items-center justify-center rounded-lg border border-dashed border-[#C5A265]/45 bg-[#FBF6EB]/75 text-[11.5px] text-[#7D684A]"
        >
          <span>滚动至此处自动挂载「{widget.name}」……</span>
        </div>
      ) : null}
      {!isSessionScriptHost &&
        ((!effectiveCircuitBreakerReason && (diagIssueCount > 0 || sandboxEnv.status === "degraded")) ||
          (effectiveCircuitBreakerReason && diagExpanded && diagnostics)) && (
        <div
          className={`mt-1 rounded-md border px-2.5 py-1 text-[11px] font-sans ${
            isModernDiagSurface
              ? isDarkDiagSurface
                ? "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[#1F2229]/95 text-[#D1D5DB]"
                : "border-[var(--card-border,rgba(148,163,184,0.34))] bg-[#F9FAFB] text-[#374151]"
              : "border-[#D4B68C]/75 bg-[#FAF2E2]/95 text-[#5C3D1E]"
          }`}
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-2">
              <span aria-hidden="true">{diagIssueCount > 0 ? "▲" : "ℹ"}</span>
              <span className="truncate">
                {diagIssueCount > 0
                  ? diagSummary.text
                  : "沙盒处于开发降级模式（未挂载独立协议）"}
              </span>
              {diagIssueCount > 0 && !circuitBreakerReason && (
                <button
                  type="button"
                  onClick={() => {
                    setDiagnostics(null);
                    setHealth(null);
                    setLocalRetryNonce((n) => n + 1);
                  }}
                  className={`shrink-0 font-medium hover:underline cursor-pointer ${
                    isDarkDiagSurface
                      ? "text-[#93C5FD]"
                      : isModernDiagSurface
                        ? "text-[var(--card-accent-ink,#1F2937)]"
                        : "text-[#7A2A34]"
                  }`}
                >
                  重试
                </button>
              )}
              <button
                type="button"
                aria-expanded={diagExpanded}
                onClick={() => setDiagExpanded((v) => !v)}
                className="shrink-0 hover:underline cursor-pointer"
              >
                {diagExpanded ? "收起 ▴" : "详情 ▾"}
              </button>
            </div>
            {onFallbackToGrimoire && (
              <button
                type="button"
                onClick={onFallbackToGrimoire}
                className={`shrink-0 font-medium hover:underline cursor-pointer ${
                  isDarkDiagSurface
                    ? "text-[#FCA5A5]"
                    : isModernDiagSurface
                      ? "text-[var(--card-accent-ink,#1F2937)]"
                      : "text-[#7A2A34]"
                }`}
              >
                切书卷视图
              </button>
            )}
          </div>
          {diagExpanded && diagnostics && (
            <div
              className={`mt-1.5 space-y-1 border-t pt-1.5 font-mono text-[10px] leading-[1.5] break-all select-text ${
                isDarkDiagSurface
                  ? "border-white/10 text-[#CBD5E1]"
                  : isModernDiagSurface
                    ? "border-black/10 text-[#374151]"
                    : "border-[#E4D1B1]/80 text-[#5C3D1E]"
              }`}
            >
              {diagnostics.tauriLeakDetected && (
                <div className={isDarkDiagSurface ? "text-[#FCA5A5]" : "text-[#9E2A2B]"}>
                  [SECURITY] __TAURI_INTERNALS__ detected in sandbox
                </div>
              )}
              {diagnostics.missingApis.length > 0 && (
                <div>未实现 API：{diagnostics.missingApis.join(", ")}</div>
              )}
              {diagnostics.failedUrls.length > 0 && (
                <div>资源加载失败：{diagnostics.failedUrls.join(", ")}</div>
              )}
              {diagnostics.scriptErrors.length > 0 && (
                <div>脚本异常：{diagnostics.scriptErrors.join(" | ")}</div>
              )}
              {diagnostics.loadedVendors.length > 0 && (
                <div>已懒加载运行库：{diagnostics.loadedVendors.join(", ")}</div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
};

export interface WidgetSeedTurnLike {
  id?: string;
  role: string;
  userInput?: string | null;
  rawOutput?: string | null;
  beats: Array<{ speakerId: string; displayText: string }>;
  statData?: Record<string, unknown> | null;
}

/**
 * Builds the `chatMessages` array for `SandboxSeedContext` with WeakMap-memoized `stat_data`
 * macro expansion. Decoupled from `activePageIndex` and `variables` so callers can memoize
 * `chatMessages` across simple page flips and variable writes without rebuilding 100+ turn envelopes.
 */
export function buildWidgetSeedChatMessages(params: {
  turns: WidgetSeedTurnLike[];
  storyNodes?: TheaterStoryNode[];
  personaName: string;
  card?: TheaterCharacterCard | null;
  fallbackStatData?: Record<string, unknown> | null;
}): SandboxSeedContext["chatMessages"] {
  const personaName = params.personaName || "旅人";
  const charName = params.card?.name ?? "";
  const rawFallback =
    params.fallbackStatData && typeof params.fallbackStatData === "object"
      ? params.fallbackStatData
      : {};
  const safeFallbackStat = expandStatDataCached(rawFallback, charName, personaName);

  const expandBasicMacros = (raw: string) =>
    raw
      .replace(/\{\{user\}\}/gi, personaName)
      .replace(/\{\{char\}\}/gi, charName);
  const openingSwipes: string[] = [];
  if (params.card?.firstMes) {
    openingSwipes.push(expandBasicMacros(params.card.firstMes));
  }
  for (const alt of params.card?.alternateGreetings ?? []) {
    if (alt && alt.trim()) {
      openingSwipes.push(expandBasicMacros(alt));
    }
  }

  // Group non-root storyNodes by parentId so assistant turns with sibling branches expose real `swipes` & `swipe_id`.
  const storyNodes = params.storyNodes ?? [];
  const nodeById = new Map<string, TheaterStoryNode>();
  const siblingsByParent = new Map<string, TheaterStoryNode[]>();
  for (const node of storyNodes) {
    nodeById.set(node.id, node);
    const parentKey = node.parentId ?? "__root__";
    const list = siblingsByParent.get(parentKey);
    if (list) list.push(node);
    else siblingsByParent.set(parentKey, [node]);
  }
  const extractNodeText = (node: TheaterStoryNode): string =>
    node.stageTurn.rawOutput ??
    node.stageTurn.beats
      .map((b) => b.displayText)
      .filter(Boolean)
      .join("\n\n");

  return params.turns.map((turn, idx) => {
    const isUser = turn.role === "user";
    const text = isUser
      ? turn.userInput ?? ""
      : turn.rawOutput ??
        turn.beats
          .map((b) => b.displayText)
          .filter(Boolean)
          .join("\n\n");
    const rawTurnStat =
      turn.statData && typeof turn.statData === "object" ? turn.statData : rawFallback;
    const turnStat =
      rawTurnStat === rawFallback
        ? safeFallbackStat
        : expandStatDataCached(rawTurnStat, charName, personaName);
    const isOpeningStage = idx === 0 && !isUser && openingSwipes.length > 0;
    let swipeId: number | undefined;
    let swipes: string[] | undefined;
    if (isOpeningStage) {
      swipeId = Math.max(
        0,
        openingSwipes.findIndex((s) => s.trim() === text.trim()),
      );
      swipes = openingSwipes;
    } else if (!isUser && turn.id) {
      const node = nodeById.get(turn.id);
      if (node) {
        const siblings = siblingsByParent.get(node.parentId ?? "__root__") ?? [];
        if (siblings.length > 1) {
          swipes = siblings.map(extractNodeText);
          swipeId = Math.max(
            0,
            siblings.findIndex((s) => s.id === node.id),
          );
        }
      }
    }
    return {
      message_id: idx,
      name: isUser ? personaName : charName || "角色",
      role: (isUser ? "user" : "assistant") as "user" | "assistant",
      is_user: isUser,
      message: text,
      ...(swipes ? { swipe_id: swipeId ?? 0, swipes } : {}),
      data: { stat_data: turnStat },
    };
  });
}

export function buildWidgetSeedContext(params: {
  statData: Record<string, unknown> | null | undefined;
  previousStatData?: Record<string, unknown> | null;
  variables?: Record<string, string>;
  globalVars?: Record<string, string>;
  charVars?: Record<string, string>;
  turns: WidgetSeedTurnLike[];
  storyNodes?: TheaterStoryNode[];
  /** Optional pre-memoized `chatMessages` from `buildWidgetSeedChatMessages` to avoid O(N) rebuilds on page flip. */
  precomputedChatMessages?: SandboxSeedContext["chatMessages"];
  currentPageIndex: number;
  personaName: string;
  personaAvatarPath?: string;
  stageTheme?: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  card?: TheaterCharacterCard | null;
  worldbooks?: TheaterWorldbook[];
  activePreset?: TheaterPreset | null;
  presets?: TheaterPreset[];
  regexScripts?: TheaterRegexScript[];
  localGallery?: SandboxLocalGalleryMap | null;
  memoryTables?: TheaterMemoryTable[];
  quickReplySets?: QuickReplySet[];
}): TheaterHtmlWidgetSeedContext {
  const personaName = params.personaName || "旅人";
  const charName = params.card?.name ?? "";
  const rawSafeStat =
    params.statData && typeof params.statData === "object" ? params.statData : {};
  const safeStat = expandStatDataCached(rawSafeStat, charName, personaName);
  const expandedPreviousStat =
    params.previousStatData && typeof params.previousStatData === "object"
      ? expandStatDataCached(params.previousStatData, charName, personaName)
      : undefined;

  const chatMessages =
    params.precomputedChatMessages ??
    buildWidgetSeedChatMessages({
      turns: params.turns,
      storyNodes: params.storyNodes,
      personaName,
      card: params.card,
      fallbackStatData: rawSafeStat,
    });

  const lastMessageId = Math.max(0, chatMessages.length - 1);
  let currentMessageId = lastMessageId;
  let seenStage = -1;
  for (let i = 0; i < params.turns.length; i++) {
    if (params.turns[i].role === "stage" && params.turns[i].beats.length > 0) {
      seenStage += 1;
      if (seenStage === params.currentPageIndex) {
        currentMessageId = i;
        break;
      }
    }
  }

  const linkedNames: string[] = [];
  const pushUniqueWb = (name?: string | null) => {
    const trimmed = (name ?? "").trim();
    if (!trimmed) return;
    if (!linkedNames.some((n) => n.toLowerCase() === trimmed.toLowerCase())) {
      linkedNames.push(trimmed);
    }
  };
  for (const link of params.card?.linkedWorldbooks ?? []) {
    pushUniqueWb(link);
  }
  if (linkedNames.length === 0 && (params.card?.lorebook?.length ?? 0) > 0) {
    pushUniqueWb(params.card?.name);
  }
  const allWbNames: string[] = [];
  const globalWorldbookNames: string[] = [];
  for (const wb of params.worldbooks ?? []) {
    const trimmed = wb.name?.trim();
    if (!trimmed) continue;
    if (!allWbNames.some((n) => n.toLowerCase() === trimmed.toLowerCase())) {
      allWbNames.push(trimmed);
    }
    if (
      wb.enabledGlobally &&
      !globalWorldbookNames.some((n) => n.toLowerCase() === trimmed.toLowerCase())
    ) {
      globalWorldbookNames.push(trimmed);
    }
  }
  for (const name of linkedNames) {
    if (!allWbNames.some((n) => n.toLowerCase() === name.toLowerCase())) {
      allWbNames.push(name);
    }
  }

  const lorebookEntries: Array<{ book: string; name: string; content: string }> = [];
  if (params.card?.lorebook && params.card.lorebook.length > 0) {
    const embeddedBookName = linkedNames[0] || params.card.name || "";
    if (
      embeddedBookName &&
      !allWbNames.some((n) => n.toLowerCase() === embeddedBookName.toLowerCase())
    ) {
      allWbNames.push(embeddedBookName);
    }
    for (const entry of params.card.lorebook) {
      lorebookEntries.push({
        book: embeddedBookName,
        name: entry.name || "",
        content: entry.content || "",
      });
    }
  }
  for (const wb of params.worldbooks ?? []) {
    for (const entry of wb.entries ?? []) {
      lorebookEntries.push({
        book: wb.name || "",
        name: entry.name || "",
        content: entry.content || "",
      });
    }
  }

  const result: TheaterHtmlWidgetSeedContext = {
    statData: safeStat,
    ...(expandedPreviousStat ? { previousStatData: expandedPreviousStat } : {}),
    variables: params.variables ?? {},
    globalVars: params.globalVars ?? {},
    charVars: params.charVars ?? {},
    chatMessages,
    currentMessageId,
    lastMessageId,
    personaName,
    stageTheme: params.stageTheme ?? "parchment",
    ...(params.personaAvatarPath ? { personaAvatarPath: params.personaAvatarPath } : {}),
    ...(params.card?.avatarPath && /^(?:https?:|data:|\/gallery\?|\/proxy\?)/i.test(params.card.avatarPath)
      ? { charAvatarPath: params.card.avatarPath }
      : {}),
    cardAccent: params.cardAccent ?? null,
    charWorldbookNames: {
      primary: linkedNames[0] ?? null,
      additional: linkedNames.slice(1),
    },
    worldbookNames: allWbNames,
    globalWorldbookNames,
    lorebookEntries,
    localGallery: params.localGallery ?? null,
    ...(params.memoryTables ? { memoryTables: params.memoryTables } : {}),
    ...(params.quickReplySets ? { quickReplySets: params.quickReplySets } : {}),
    charData: {
      name: params.card?.name ?? "",
      description: params.card?.description ?? "",
      personality: params.card?.personality ?? "",
      scenario: params.card?.scenario ?? "",
      first_mes: params.card?.firstMes ?? "",
      alternate_greetings: params.card?.alternateGreetings ?? [],
    },
    ...(params.activePreset
      ? {
          activePreset: {
            id: params.activePreset.id,
            name: params.activePreset.name,
            prompts: (params.activePreset.prompts ?? []).map((p) => ({
              id: p.id,
              identifier: p.identifier,
              name: p.name,
              role: p.role,
              content: p.content,
              enabled: p.enabled,
              marker: p.marker,
              injection_position: p.injectionPosition === "in_chat" ? 1 : 0,
              injection_depth: p.injectionDepth,
              injection_order: p.injectionOrder,
            })),
          },
        }
      : {}),
    ...(params.presets && params.presets.length > 0
      ? { presetNames: params.presets.map((p) => p.name) }
      : {}),
    ...(params.regexScripts && params.regexScripts.length > 0
      ? {
          tavernRegexes: params.regexScripts.map((r) => ({
            id: r.id,
            script_name: r.name,
            find_regex: r.findRegex,
            replace_string: r.replaceString,
            enabled: r.enabled,
            disabled: !r.enabled,
            markdown_only: r.markdownOnly,
            prompt_only: r.promptOnly,
            ...(r.placement ? { placement: r.placement } : {}),
            ...(r.minDepth !== undefined ? { min_depth: r.minDepth } : {}),
            ...(r.maxDepth !== undefined ? { max_depth: r.maxDepth } : {}),
            ...(r.trimStrings ? { trim_strings: r.trimStrings } : {}),
            ...(r.substituteRegex !== undefined ? { substitute_regex: r.substituteRegex } : {}),
          })),
        }
      : {}),
  };
  normalizedSeedObjects.add(result);
  return result;
}
