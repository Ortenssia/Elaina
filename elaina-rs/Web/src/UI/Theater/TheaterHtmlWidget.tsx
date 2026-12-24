import React, { useEffect, useMemo, useRef, useState } from "react";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterRegexScript,
  TheaterSession,
  TheaterWorldbook,
} from "../../Service/theaterApi";
import {
  broadcastTheaterHostEvent,
  dispatchSandboxHostRpc,
  registerSessionPromptReadyInterceptor,
  resolveSandboxHostUrl,
  subscribeTheaterHostEvents,
  validateSandboxMessageEvent,
} from "../../Service/theaterBridgeHost";
import {
  SANDBOX_CHANNEL,
  type HostToSandboxMessage,
  type SandboxDiagnosticsSnapshot,
  type SandboxHealthReport,
  type SandboxLocalGalleryMap,
  type SandboxSeedContext,
} from "../../Sandbox/types";
import type { CardAccentPalette, TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";

export interface ExtractedCardHtmlWidget {
  id: string;
  name: string;
  html: string;
  isStatusWidget: boolean;
}

export interface ExtractedCardHtmlWidgetsResult {
  statusWidgets: ExtractedCardHtmlWidget[];
  inlineWidgets: ExtractedCardHtmlWidget[];
}

export type TheaterHtmlWidgetSeedContext = SandboxSeedContext;

export function isHtmlUiReplaceString(replaceString: string): boolean {
  const lower = (replaceString ?? "").toLowerCase();
  return (
    lower.includes("<!doctype") ||
    lower.includes("<html") ||
    lower.includes("<style") ||
    lower.includes("<script") ||
    lower.includes("<div") ||
    lower.includes("<iframe") ||
    lower.includes("<table") ||
    lower.includes("<svg")
  );
}

/**
 * Distinguishes full HTML/CSS/JS interactive widgets (sandboxed iframe candidates)
 * from lightweight prose-level `<details>` foldables or single-line `<div>` badges.
 */
export function isFullHtmlWidgetReplaceString(replaceString: string): boolean {
  const lower = (replaceString ?? "").toLowerCase();
  return (
    lower.includes("<!doctype") ||
    lower.includes("<html") ||
    lower.includes("<script") ||
    lower.includes("<style") ||
    lower.includes("<iframe") ||
    lower.includes("```html") ||
    lower.includes("```htm")
  );
}

function parseJsRegex(raw: string): RegExp | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  try {
    if (trimmed.startsWith("/")) {
      const lastSlash = trimmed.lastIndexOf("/");
      if (lastSlash > 0) {
        const pattern = trimmed.slice(1, lastSlash);
        const rawFlags = trimmed.slice(lastSlash + 1);
        const validFlags = rawFlags.replace(/[^gimsuyd]/g, "");
        return new RegExp(pattern, validFlags || "g");
      }
    }
    return new RegExp(trimmed, "g");
  } catch {
    return null;
  }
}

function unwrapHtmlCodeFence(raw: string): string {
  const trimmed = raw.trim();
  const fenceMatch = trimmed.match(/^```(?:html|htm|xml)?[ \t]*\r?\n([\s\S]*?)\r?\n?```$/i);
  if (fenceMatch) {
    return fenceMatch[1].trim();
  }
  return trimmed;
}

function looksLikeStatusRegexScript(script: TheaterRegexScript): boolean {
  const combined = `${script.name} ${script.findRegex}`.toLowerCase();
  return (
    combined.includes("statusplaceholderimpl") ||
    combined.includes("状态栏") ||
    combined.includes("状态面板") ||
    combined.includes("statusbar") ||
    combined.includes("status_bar")
  );
}

/**
 * Detect card regex scripts that solely prettify raw MVU `<UpdateVariable>` / `<JSONPatch>`
 * diff blocks (e.g. `[美化]完整变量更新` / `[美化]变量更新中`).
 */
function isMvuVariableUpdateDebugRegex(script: TheaterRegexScript): boolean {
  const nameLower = (script.name ?? "").toLowerCase();
  const findLower = (script.findRegex ?? "").toLowerCase();
  if (findLower.includes("statusplaceholderimpl")) return false;
  const targetsUpdateTag =
    /<\s*\(?\s*(?:global)?update(?:\(\?:)?variable|<jsonpatch\b/i.test(findLower) ||
    findLower.includes("update(?:variable)?") ||
    findLower.includes("updatevariable");
  if (!targetsUpdateTag) return false;
  return (
    nameLower.includes("变量更新") ||
    nameLower.includes("updatevariable") ||
    !looksLikeStatusRegexScript(script)
  );
}

/**
 * Evaluate card-provided `markdownOnly` HTML/CSS/JS regex scripts against a turn's raw output
 * without mutating stored plain-text prose. Separates status dashboard widgets from inline widgets.
 */
export function extractCardHtmlWidgets(
  rawOutput: string | null | undefined,
  scripts: TheaterRegexScript[] | undefined,
  statData?: Record<string, unknown> | null,
): ExtractedCardHtmlWidgetsResult {
  const statusWidgets: ExtractedCardHtmlWidget[] = [];
  const inlineWidgets: ExtractedCardHtmlWidget[] = [];
  if (!scripts || scripts.length === 0) {
    return { statusWidgets, inlineWidgets };
  }

  const baseRaw = rawOutput ?? "";
  const hasStatData = Boolean(statData && Object.keys(statData).length > 0);

  for (let idx = 0; idx < scripts.length; idx++) {
    const script = scripts[idx];
    if (!script.enabled || !script.markdownOnly) continue;
    if (isMvuVariableUpdateDebugRegex(script)) continue;
    const isStatus = looksLikeStatusRegexScript(script);
    if (
      !script.findRegex?.trim() ||
      !(
        isFullHtmlWidgetReplaceString(script.replaceString) ||
        (isStatus && isHtmlUiReplaceString(script.replaceString))
      )
    ) {
      continue;
    }
    if (
      script.placement &&
      script.placement.length > 0 &&
      !script.placement.includes("ai_output")
    ) {
      continue;
    }

    const re = parseJsRegex(script.findRegex);
    if (!re) continue;

    let sourceText = baseRaw;
    let match = re.exec(sourceText);

    if (
      !match &&
      isStatus &&
      hasStatData &&
      script.findRegex.toLowerCase().includes("statusplaceholderimpl")
    ) {
      sourceText = "<StatusPlaceHolderImpl/>";
      re.lastIndex = 0;
      match = re.exec(sourceText);
    }

    if (!match) continue;

    const singleRe = new RegExp(re.source, re.flags.replace("g", ""));
    const normalizedReplace = (script.replaceString ?? "").replace(/\{\{match\}\}/gi, "$$&");
    const replacedFragment = match[0].replace(singleRe, normalizedReplace);
    const cleanedHtml = unwrapHtmlCodeFence(replacedFragment);
    if (!cleanedHtml) continue;

    const widget: ExtractedCardHtmlWidget = {
      id: `${script.id || idx}_${isStatus ? "status" : "inline"}`,
      name: script.name?.trim() || (isStatus ? "卡内状态面板" : "卡内交互组件"),
      html: cleanedHtml,
      isStatusWidget: isStatus,
    };

    if (isStatus) {
      statusWidgets.push(widget);
    } else {
      inlineWidgets.push(widget);
    }
  }

  return { statusWidgets, inlineWidgets };
}

export interface TheaterHtmlWidgetProps {
  sessionId?: string | null;
  widget: ExtractedCardHtmlWidget;
  seed: TheaterHtmlWidgetSeedContext;
  minHeight?: number;
  maxHeight?: number;
  className?: string;
  reloadVersion?: number;
  lazyMount?: boolean;
  enablePromptReadyHook?: boolean;
  onUpdateStatData?: (statData: Record<string, unknown>, merge: boolean) => void;
  onSetMessage?: (messageId: number, message: string, swipeId?: number) => void;
  onCreateMessages?: (messages: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText?: (text: string) => void;
  onSetInput?: (text: string) => void;
  onNotice?: (message: string) => void;
  onFallbackToGrimoire?: () => void;
  onSessionUpdated?: (session: TheaterSession) => void;
  onWorldbooksUpdated?: (worldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated?: (globalVars: Record<string, string>) => void;
  onPresetUpdated?: (preset: TheaterPreset) => void;
  onCardUpdated?: (card: TheaterCharacterCard) => void;
  onGlobalRegexUpdated?: (regexes: TheaterRegexScript[]) => void;
  onTriggerContinue?: () => void;
}

function hashQuick(input: string): string {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(36);
}

/**
 * Isolated `elaina-sandbox` iframe host component with origin-pinned JSON-RPC routing,
 * real-time host event broadcasting, deterministic reload teardown, and diagnostics UI.
 */
export const TheaterHtmlWidget: React.FC<TheaterHtmlWidgetProps> = ({
  sessionId,
  widget,
  seed,
  minHeight = 84,
  maxHeight = 16000,
  className = "",
  reloadVersion = 0,
  lazyMount = false,
  enablePromptReadyHook = false,
  onUpdateStatData,
  onSetMessage,
  onCreateMessages,
  onSendText,
  onSetInput,
  onNotice,
  onFallbackToGrimoire,
  onSessionUpdated,
  onWorldbooksUpdated,
  onGlobalVarsUpdated,
  onPresetUpdated,
  onCardUpdated,
  onGlobalRegexUpdated,
  onTriggerContinue,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const [isVisibleToMount, setIsVisibleToMount] = useState<boolean>(!lazyMount);
  const [frameHeight, setFrameHeight] = useState<number>(Math.max(minHeight, 160));
  const [diagnostics, setDiagnostics] = useState<SandboxDiagnosticsSnapshot | null>(null);
  const [health, setHealth] = useState<SandboxHealthReport | null>(null);
  const [bypassCircuitBreaker, setBypassCircuitBreaker] = useState(false);
  const [localRetryNonce, setLocalRetryNonce] = useState(0);
  const [diagExpanded, setDiagExpanded] = useState(false);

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

  const htmlHash = useMemo(() => hashQuick(widget.html), [widget.html]);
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

  const seedRef = useRef(seed);
  seedRef.current = seed;
  const htmlRef = useRef(widget.html);
  htmlRef.current = widget.html;
  const mountedRef = useRef(false);
  const lastHeavySeedSigRef = useRef<string>("");
  const pendingPromptReadyRef = useRef(
    new Map<string, { resolve: (chat: Array<Record<string, unknown>>) => void; timerId: number }>(),
  );
  const callbacksRef = useRef({
    onUpdateStatData,
    onSetMessage,
    onCreateMessages,
    onSendText,
    onSetInput,
    onNotice,
    onSessionUpdated,
    onWorldbooksUpdated,
    onGlobalVarsUpdated,
    onPresetUpdated,
    onCardUpdated,
    onGlobalRegexUpdated,
    onTriggerContinue,
  });
  callbacksRef.current = {
    onUpdateStatData,
    onSetMessage,
    onCreateMessages,
    onSendText,
    onSetInput,
    onNotice,
    onSessionUpdated,
    onWorldbooksUpdated,
    onGlobalVarsUpdated,
    onPresetUpdated,
    onCardUpdated,
    onGlobalRegexUpdated,
    onTriggerContinue,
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

  useEffect(() => {
    mountedRef.current = false;
    setDiagnostics(null);
    setHealth(null);
    setDiagExpanded(false);

    const onMessage = (event: MessageEvent) => {
      if (event.source !== iframeRef.current?.contentWindow) return;
      // Accept legacy SillyTavern `{ type: 'resizeIframe', height }` messages strictly from this pinned iframe.
      const rawData = event.data as { type?: unknown; height?: unknown } | null;
      if (
        rawData &&
        typeof rawData === "object" &&
        rawData.type === "resizeIframe" &&
        typeof rawData.height === "number" &&
        Number.isFinite(rawData.height) &&
        rawData.height > 0 &&
        (!sandboxEnv.isIsolatedOrigin || !sandboxEnv.origin || event.origin === sandboxEnv.origin)
      ) {
        const clamped = Math.max(minHeight, Math.min(maxHeight, Math.ceil(rawData.height)));
        setFrameHeight((prev) => (Math.abs(clamped - prev) < 2 ? prev : clamped));
        return;
      }
      const msg = validateSandboxMessageEvent(event, instanceId, sandboxEnv);
      if (!msg) return;

      switch (msg.type) {
        case "elaina_sandbox_ready": {
          mountedRef.current = true;
          const readyGalleryCount = Object.keys(seedRef.current.localGallery?.byRelPath ?? {}).length;
          lastHeavySeedSigRef.current = JSON.stringify({
            loreLen: seedRef.current.lorebookEntries?.length ?? 0,
            presetId: seedRef.current.activePreset?.id ?? "",
            presetPrompts: seedRef.current.activePreset?.prompts?.length ?? 0,
            regexLen: seedRef.current.tavernRegexes?.length ?? 0,
            galleryCard: readyGalleryCount > 0 ? (seedRef.current.localGallery?.cardId ?? "") : "",
            galleryCount: readyGalleryCount,
          });
          if (msg.tauriLeakDetected) {
            setDiagnostics((prev) => ({
              missingApis: prev?.missingApis ?? [],
              failedUrls: prev?.failedUrls ?? [],
              scriptErrors: prev?.scriptErrors ?? [],
              loadedVendors: prev?.loadedVendors ?? [],
              tauriLeakDetected: true,
            }));
          }
          postToSandbox({
            channel: SANDBOX_CHANNEL,
            instanceId,
            type: "elaina_sandbox_mount",
            html: htmlRef.current,
            seed: seedRef.current,
            proxyAvailable: sandboxEnv.proxyAvailable,
            vendorBasePath: sandboxEnv.vendorBasePath,
          });
          break;
        }
        case "elaina_iframe_height": {
          if (typeof msg.height === "number" && Number.isFinite(msg.height) && msg.height > 0) {
            const clamped = Math.max(minHeight, Math.min(maxHeight, Math.ceil(msg.height)));
            setFrameHeight((prev) => (Math.abs(clamped - prev) < 2 ? prev : clamped));
          }
          break;
        }
        case "elaina_sandbox_custom_event": {
          if (msg.eventName) {
            broadcastTheaterHostEvent(msg.eventName, msg.payload, instanceId);
          }
          break;
        }
        case "elaina_sandbox_diagnostics": {
          setDiagnostics(msg.diagnostics);
          break;
        }
        case "elaina_sandbox_health": {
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
          broadcastTheaterHostEvent(
            "elaina_script_buttons_updated",
            {
              scriptId: msg.scriptId,
              scriptName: msg.scriptName,
              buttons: msg.buttons,
            },
            instanceId,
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
          if (!sessionId) {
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
          void dispatchSandboxHostRpc(sessionId, msg.method, msg.params)
            .then(({ result, effects }) => {
              const cbs = callbacksRef.current;
              if (effects.session) cbs.onSessionUpdated?.(effects.session);
              if (effects.worldbooks) cbs.onWorldbooksUpdated?.(effects.worldbooks);
              if (effects.globalVars) cbs.onGlobalVarsUpdated?.(effects.globalVars);
              if (effects.preset) cbs.onPresetUpdated?.(effects.preset);
              if (effects.card) cbs.onCardUpdated?.(effects.card);
              if (effects.globalRegexScripts) {
                cbs.onGlobalRegexUpdated?.(effects.globalRegexScripts);
              }
              if (effects.variablesMutated) {
                broadcastTheaterHostEvent(
                  "variables_updated",
                  effects.session?.variables ?? {},
                  instanceId,
                );
              }
              if (effects.lorebookMutated) {
                broadcastTheaterHostEvent(
                  "lorebook_updated",
                  { count: effects.worldbooks?.length ?? 0 },
                  instanceId,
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
                cbs.onTriggerContinue?.();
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
    const unsubscribeHostEvents = subscribeTheaterHostEvents((eventName, payload, originId) => {
      if (!mountedRef.current) return;
      if (originId && originId === instanceId) return;
      postToSandbox({
        channel: SANDBOX_CHANNEL,
        instanceId,
        type: "elaina_sandbox_host_event",
        eventName,
        payload,
      });
    });
    const unsubscribePromptReady = enablePromptReadyHook
      ? registerSessionPromptReadyInterceptor((payload) => {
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
            postToSandbox({
              channel: SANDBOX_CHANNEL,
              instanceId,
              type: "elaina_sandbox_prompt_ready_request",
              requestId: reqId,
              payload,
            });
          });
        })
      : () => {};
    return () => {
      window.removeEventListener("message", onMessage);
      unsubscribeHostEvents();
      unsubscribePromptReady();
      for (const pending of pendingPromptReadyRef.current.values()) {
        window.clearTimeout(pending.timerId);
        pending.resolve([]);
      }
      pendingPromptReadyRef.current.clear();
    };
  }, [
    sessionId,
    instanceId,
    sandboxEnv,
    minHeight,
    maxHeight,
    enablePromptReadyHook,
  ]);

  useEffect(() => {
    if (!mountedRef.current) return;
    const curGalleryCount = Object.keys(seed.localGallery?.byRelPath ?? {}).length;
    const heavySig = JSON.stringify({
      loreLen: seed.lorebookEntries?.length ?? 0,
      presetId: seed.activePreset?.id ?? "",
      presetPrompts: seed.activePreset?.prompts?.length ?? 0,
      regexLen: seed.tavernRegexes?.length ?? 0,
      galleryCard: curGalleryCount > 0 ? (seed.localGallery?.cardId ?? "") : "",
      galleryCount: curGalleryCount,
    });
    if (heavySig !== lastHeavySeedSigRef.current) {
      lastHeavySeedSigRef.current = heavySig;
      postToSandbox({
        channel: SANDBOX_CHANNEL,
        instanceId,
        type: "elaina_sandbox_patch_state",
        seed,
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
          statData: seed.statData,
          variables: seed.variables,
          globalVars: seed.globalVars,
          chatMessages: seed.chatMessages,
          currentMessageId: seed.currentMessageId,
          lastMessageId: seed.lastMessageId,
          personaName: seed.personaName,
          stageTheme: seed.stageTheme,
          cardAccent: seed.cardAccent,
          charData: seed.charData,
        },
        partial: true,
      });
    }
  }, [seed, instanceId]);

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

  // Automatic circuit-breaker: only trips on fatal empty/crashed renders after probe confirms
  // zero usable UI (never trips on healthy cards that render visible controls despite minor warnings).
  const circuitBreakerReason: string | null = useMemo(() => {
    if (bypassCircuitBreaker || !health) return null;
    const hasUsableUi =
      health.textLen >= 20 || health.visibleElements > 0 || health.rootHeight >= 48;
    if (hasUsableUi) return null;
    // Wait for `settled` probe before tripping so slow async remote cards can finish mounting.
    if (health.phase !== "settled") return null;
    if (health.scriptErrorCount > 0) {
      const firstErr = diagnostics?.scriptErrors?.[0] ?? "卡内脚本抛出未捕获异常";
      return `脚本运行异常导致界面未能渲染（${firstErr}）`;
    }
    if (health.phase === "settled" && health.emptyRender) {
      if (health.missingApiCount > 0) {
        return `依赖未实现的酒馆扩展接口（${(diagnostics?.missingApis ?? []).slice(0, 3).join(", ")}），界面为空白`;
      }
      if (health.failedUrlCount > 0) {
        return "远程界面脚本或样式未能加载，页面为空白";
      }
      return "组件挂载后未渲染出可见内容（可能是纯占位脚本或受限宿主组件）";
    }
    return null;
  }, [bypassCircuitBreaker, health, diagnostics]);

  return (
    <div ref={containerRef} className="w-full overflow-hidden">
      {circuitBreakerReason ? (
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
      ) : isVisibleToMount ? (
        <iframe
          key={instanceId}
          ref={iframeRef}
          title={widget.name}
          scrolling="no"
          sandbox={sandboxEnv.isIsolatedOrigin ? "allow-scripts allow-same-origin" : "allow-scripts"}
          src={hostUrl}
          style={{ height: `${frameHeight}px` }}
          className={`block w-full border-0 bg-transparent overflow-hidden ${className}`}
        />
      ) : (
        <div
          style={{ height: `${Math.max(minHeight, 120)}px` }}
          className="flex items-center justify-center rounded-lg border border-dashed border-[#C5A265]/45 bg-[#FBF6EB]/75 text-[11.5px] text-[#7D684A]"
        >
          <span>滚动至此处自动挂载「{widget.name}」……</span>
        </div>
      )}
      {((!circuitBreakerReason && (diagIssueCount > 0 || sandboxEnv.status === "degraded")) ||
        (circuitBreakerReason && diagExpanded && diagnostics)) && (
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

export function buildWidgetSeedContext(params: {
  statData: Record<string, unknown> | null | undefined;
  variables?: Record<string, string>;
  globalVars?: Record<string, string>;
  turns: Array<{
    role: string;
    userInput?: string | null;
    rawOutput?: string | null;
    beats: Array<{ speakerId: string; displayText: string }>;
    statData?: Record<string, unknown> | null;
  }>;
  currentPageIndex: number;
  personaName: string;
  stageTheme?: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  card?: TheaterCharacterCard | null;
  worldbooks?: TheaterWorldbook[];
  activePreset?: TheaterPreset | null;
  presets?: TheaterPreset[];
  regexScripts?: TheaterRegexScript[];
  localGallery?: SandboxLocalGalleryMap | null;
}): TheaterHtmlWidgetSeedContext {
  const safeStat =
    params.statData && typeof params.statData === "object" ? params.statData : {};
  const personaName = params.personaName || "旅人";
  const charName = params.card?.name ?? "";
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

  const chatMessages = params.turns.map((turn, idx) => {
    const isUser = turn.role === "user";
    const text = isUser
      ? turn.userInput ?? ""
      : turn.rawOutput ??
        turn.beats
          .map((b) => b.displayText)
          .filter(Boolean)
          .join("\n\n");
    const turnStat =
      turn.statData && typeof turn.statData === "object" ? turn.statData : safeStat;
    const isOpeningStage = idx === 0 && !isUser && openingSwipes.length > 0;
    const matchedSwipeIdx = isOpeningStage
      ? Math.max(
          0,
          openingSwipes.findIndex((s) => s.trim() === text.trim()),
        )
      : 0;
    return {
      message_id: idx,
      name: isUser ? personaName : charName || "角色",
      role: (isUser ? "user" : "assistant") as "user" | "assistant",
      is_user: isUser,
      message: text,
      ...(isOpeningStage ? { swipe_id: matchedSwipeIdx, swipes: openingSwipes } : {}),
      data: { stat_data: turnStat },
    };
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
  for (const wb of params.worldbooks ?? []) {
    const trimmed = wb.name?.trim();
    if (trimmed && !allWbNames.some((n) => n.toLowerCase() === trimmed.toLowerCase())) {
      allWbNames.push(trimmed);
    }
  }
  for (const name of linkedNames) {
    if (!allWbNames.some((n) => n.toLowerCase() === name.toLowerCase())) {
      allWbNames.push(name);
    }
  }

  const lorebookEntries: Array<{ book: string; name: string; content: string }> = [];
  if (params.card?.lorebook && params.card.lorebook.length > 0) {
    for (const entry of params.card.lorebook) {
      lorebookEntries.push({
        book: params.card.name || "",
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

  return {
    statData: safeStat,
    variables: params.variables ?? {},
    globalVars: params.globalVars ?? {},
    chatMessages,
    currentMessageId,
    lastMessageId,
    personaName,
    stageTheme: params.stageTheme ?? "parchment",
    cardAccent: params.cardAccent ?? null,
    charWorldbookNames: {
      primary: linkedNames[0] ?? null,
      additional: linkedNames.slice(1),
    },
    worldbookNames: allWbNames,
    lorebookEntries,
    localGallery: params.localGallery ?? null,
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
            markdown_only: r.markdownOnly,
            prompt_only: r.promptOnly,
          })),
        }
      : {}),
  };
}
