import React, { useEffect, useMemo, useRef, useState } from "react";
import type {
  TheaterCharacterCard,
  TheaterRegexScript,
  TheaterSession,
  TheaterWorldbook,
} from "../../Service/theaterApi";
import {
  broadcastTheaterHostEvent,
  dispatchSandboxHostRpc,
  resolveSandboxHostUrl,
  subscribeTheaterHostEvents,
  validateSandboxMessageEvent,
} from "../../Service/theaterBridgeHost";
import {
  SANDBOX_CHANNEL,
  type HostToSandboxMessage,
  type SandboxDiagnosticsSnapshot,
  type SandboxSeedContext,
} from "../../Sandbox/types";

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
    if (!script.enabled || !script.markdownOnly || script.promptOnly) continue;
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
    const replacedFragment = match[0].replace(singleRe, script.replaceString);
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
  onUpdateStatData?: (statData: Record<string, unknown>, merge: boolean) => void;
  onSetMessage?: (messageId: number, message: string, swipeId?: number) => void;
  onCreateMessages?: (messages: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText?: (text: string) => void;
  onSetInput?: (text: string) => void;
  onNotice?: (message: string) => void;
  onFallbackToGrimoire?: () => void;
  onSessionUpdated?: (session: TheaterSession) => void;
  onWorldbooksUpdated?: (worldbooks: TheaterWorldbook[]) => void;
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
  onUpdateStatData,
  onSetMessage,
  onCreateMessages,
  onSendText,
  onSetInput,
  onNotice,
  onFallbackToGrimoire,
  onSessionUpdated,
  onWorldbooksUpdated,
  onTriggerContinue,
}) => {
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const [frameHeight, setFrameHeight] = useState<number>(Math.max(minHeight, 160));
  const [diagnostics, setDiagnostics] = useState<SandboxDiagnosticsSnapshot | null>(null);
  const [diagExpanded, setDiagExpanded] = useState(false);

  const htmlHash = useMemo(() => hashQuick(widget.html), [widget.html]);
  const instanceId = useMemo(
    () => `${widget.id}_${htmlHash}_${Math.random().toString(36).slice(2, 7)}`,
    [widget.id, htmlHash],
  );
  const { url: hostUrl, env: sandboxEnv } = useMemo(
    () => resolveSandboxHostUrl({ instanceId, reloadNonce: htmlHash }),
    [instanceId, htmlHash],
  );

  const seedRef = useRef(seed);
  seedRef.current = seed;
  const htmlRef = useRef(widget.html);
  htmlRef.current = widget.html;
  const mountedRef = useRef(false);
  const callbacksRef = useRef({
    onUpdateStatData,
    onSetMessage,
    onCreateMessages,
    onSendText,
    onSetInput,
    onNotice,
    onSessionUpdated,
    onWorldbooksUpdated,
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
    setDiagExpanded(false);

    const onMessage = (event: MessageEvent) => {
      if (event.source !== iframeRef.current?.contentWindow) return;
      const msg = validateSandboxMessageEvent(event, instanceId, sandboxEnv);
      if (!msg) return;

      switch (msg.type) {
        case "elaina_sandbox_ready": {
          mountedRef.current = true;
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
            const clamped = Math.max(minHeight, Math.min(maxHeight, Math.ceil(msg.height) + 4));
            setFrameHeight(clamped);
          }
          break;
        }
        case "elaina_sandbox_diagnostics": {
          setDiagnostics(msg.diagnostics);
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
              if (effects.variablesMutated) {
                broadcastTheaterHostEvent("variables_updated", effects.session?.variables ?? {});
              }
              if (effects.lorebookMutated) {
                broadcastTheaterHostEvent("lorebook_updated", {
                  count: effects.worldbooks?.length ?? 0,
                });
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
    const unsubscribeHostEvents = subscribeTheaterHostEvents((eventName, payload) => {
      if (!mountedRef.current) return;
      postToSandbox({
        channel: SANDBOX_CHANNEL,
        instanceId,
        type: "elaina_sandbox_host_event",
        eventName,
        payload,
      });
    });
    return () => {
      window.removeEventListener("message", onMessage);
      unsubscribeHostEvents();
    };
  }, [
    sessionId,
    instanceId,
    sandboxEnv,
    minHeight,
    maxHeight,
  ]);

  useEffect(() => {
    if (!mountedRef.current) return;
    postToSandbox({
      channel: SANDBOX_CHANNEL,
      instanceId,
      type: "elaina_sandbox_patch_state",
      seed,
    });
  }, [seed, instanceId]);

  const diagIssueCount =
    (diagnostics?.missingApis.length ?? 0) +
    (diagnostics?.failedUrls.length ?? 0) +
    (diagnostics?.scriptErrors.length ?? 0) +
    (diagnostics?.tauriLeakDetected ? 1 : 0);

  return (
    <div className="w-full overflow-hidden">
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
      {(diagIssueCount > 0 || sandboxEnv.status === "degraded") && (
        <div className="mt-1 rounded-md border border-[#D4B68C]/70 bg-[#FAF2E2]/90 px-2 py-1 text-[10.5px] text-[#7A542E]">
          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              onClick={() => setDiagExpanded((v) => !v)}
              className="inline-flex items-center gap-1.5 text-left hover:underline cursor-pointer"
            >
              <span>{diagIssueCount > 0 ? "▲" : "ℹ"}</span>
              <span>
                {diagIssueCount > 0
                  ? `沙盒诊断：${diagIssueCount} 项兼容提示`
                  : "沙盒处于开发降级模式（未挂载独立协议）"}
              </span>
              <span className="opacity-70">{diagExpanded ? "收起 ▴" : "详情 ▾"}</span>
            </button>
            {onFallbackToGrimoire && (
              <button
                type="button"
                onClick={onFallbackToGrimoire}
                className="shrink-0 font-medium text-[#7A2A34] hover:underline cursor-pointer"
              >
                切书卷视图
              </button>
            )}
          </div>
          {diagExpanded && diagnostics && (
            <div className="mt-1.5 space-y-1 border-t border-[#E4D1B1]/80 pt-1.5 font-mono text-[10px] leading-[1.5] text-[#6B4B2A] break-all select-text">
              {diagnostics.tauriLeakDetected && (
                <div className="text-[#9E2A2B]">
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
                <div className="opacity-75">
                  已懒加载运行库：{diagnostics.loadedVendors.join(", ")}
                </div>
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
  turns: Array<{
    role: string;
    userInput?: string | null;
    rawOutput?: string | null;
    beats: Array<{ speakerId: string; displayText: string }>;
    statData?: Record<string, unknown> | null;
  }>;
  currentPageIndex: number;
  personaName: string;
  card?: TheaterCharacterCard | null;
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

  return {
    statData: safeStat,
    variables: params.variables ?? {},
    chatMessages,
    currentMessageId,
    lastMessageId,
    personaName,
    charData: {
      name: params.card?.name ?? "",
      description: params.card?.description ?? "",
      personality: params.card?.personality ?? "",
      scenario: params.card?.scenario ?? "",
      first_mes: params.card?.firstMes ?? "",
      alternate_greetings: params.card?.alternateGreetings ?? [],
    },
  };
}
