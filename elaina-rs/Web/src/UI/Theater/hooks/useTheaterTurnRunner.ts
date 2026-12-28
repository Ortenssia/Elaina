import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "../../../Service/commandBus";
import {
  broadcastTheaterHostEvent,
  dispatchSessionPromptReady,
  dispatchSessionWorldInfoLoaded,
  hasHostPromptInjections,
  hasSessionPromptReadyInterceptors,
} from "../../../Service/theaterBridgeHost";
import { theaterAmbientAudio } from "../theaterAmbientAudio";
import {
  isSPresetOutputActive,
  isSPresetRequestActive,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterPreparedRequestOverride,
  type TheaterPreset,
  type TheaterSendTurnResponse,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStoryNode,
  type TheaterTurn,
} from "../../../Service/theaterApi";
import { theaterPresetRuntimeHost } from "../../../Service/theaterPresetRuntimeHost";
import type { TheaterPendingDeleteChapter } from "../TheaterInteractionOverlays";
import { theaterFoley } from "../theaterFoley";
import {
  upsertSessionSummaryLocal,
  type StagePageEntry,
} from "../theaterReadingHelpers";
import { theaterStreamStore } from "./theaterStreamStore";
import { markTheaterSlashRunning } from "./useTheaterSessionController";

function extractCompletionPreviewText(turn: TheaterTurn | null | undefined): string {
  if (!turn) return "";
  const beatText = (turn.beats ?? [])
    .map((b) => (b.displayText ?? "").trim())
    .filter(Boolean)
    .join(" ");
  const source = beatText || turn.rawOutput || "";
  return source
    .replace(/<(thinking|thought|analysis|status|stat|system)[\s\S]*?<\/\1>/gi, " ")
    .replace(/<[^>]+>/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 140);
}

function triggerDesktopTurnReadyNotification(
  cardName: string | undefined | null,
  latestTurn: TheaterTurn | null | undefined,
  actionKind: "send" | "regenerate" | "continue",
  coverPath?: string | null,
) {
  try {
    if (localStorage.getItem("elaina_theater_desktop_notify") === "0") {
      return;
    }
  } catch {
    // default enabled when storage is unavailable
  }
  const preview = extractCompletionPreviewText(latestTurn);
  const trimmedCover = (coverPath ?? "").trim();
  void commandBus
    .notifyTheaterTurnReady({
      card_name: (cardName ?? "").trim(),
      preview_text: preview,
      action_kind: actionKind,
      ...(trimmedCover ? { cover_path: trimmedCover } : {}),
    })
    .catch(() => {});
}

function formatDesktopErrorPreview(err: unknown): string {
  const raw = String(err ?? "")
    .replace(/^Error:\s*/i, "")
    .replace(/\s+/g, " ")
    .trim();
  if (!raw) return "本轮生成出错，点击切回查看并重试。";
  const httpMatch = raw.match(/HTTP\s+(\d{3})/i);
  const msgMatch = raw.match(/"message"\s*:\s*"([^"]{1,120})"/i);
  if (httpMatch) {
    const code = httpMatch[1];
    const detail = msgMatch?.[1]?.trim();
    if (code === "429") {
      return detail ? `接口限流 (HTTP 429)：${detail}` : "接口限流 (HTTP 429)，点击切回重试";
    }
    if (code.startsWith("5")) {
      return detail
        ? `上游服务异常 (HTTP ${code})：${detail}`
        : `上游服务异常 (HTTP ${code})，点击切回重试`;
    }
    return detail ? `接口报错 (HTTP ${code})：${detail}` : `接口报错 (HTTP ${code})，点击切回查看`;
  }
  const lower = raw.toLowerCase();
  if (lower.includes("handshake") || lower.includes("[connect]")) {
    return "网络连接或握手中断，点击切回重试（原文已保留）";
  }
  if (lower.includes("timeout") || lower.includes("timed out")) {
    return "模型响应超时，点击切回重试（原文已保留）";
  }
  return raw.slice(0, 110);
}

function triggerDesktopTurnErrorNotification(
  cardName: string | undefined | null,
  err: unknown,
  actionKind: "send" | "regenerate" | "continue",
  coverPath?: string | null,
) {
  try {
    if (localStorage.getItem("elaina_theater_desktop_notify") === "0") {
      return;
    }
  } catch {
    // default enabled when storage is unavailable
  }
  const rawLower = String(err ?? "").toLowerCase();
  if (rawLower.includes("abort") || rawLower.includes("cancel") || rawLower.includes("已中止")) {
    return;
  }
  const preview = formatDesktopErrorPreview(err);
  const trimmedCover = (coverPath ?? "").trim();
  void commandBus
    .notifyTheaterTurnReady({
      card_name: (cardName ?? "").trim(),
      preview_text: preview,
      action_kind: actionKind,
      is_error: true,
      ...(trimmedCover ? { cover_path: trimmedCover } : {}),
    })
    .catch(() => {});
}

export type TheaterSpresetPhase =
  | "idle"
  | "preparing"
  | "streaming_tool"
  | "finalizing";

export interface TheaterPendingRollBadge {
  expr: string;
  text: string;
}

export interface TheaterExecuteNormalTurnOverrides {
  session?: TheaterSession;
  parentNodeId?: string | null;
  ignoreViewingHistory?: boolean;
}

export interface TheaterContinuePageOverrides {
  session?: TheaterSession;
  nodeId?: string | null;
  storyNode?: TheaterStoryNode | null;
}

function synthesizeStoryNodesFromSession(session: TheaterSession): TheaterStoryNode[] {
  if (session.storyNodes && session.storyNodes.length > 0) {
    return session.storyNodes;
  }
  const nodes: TheaterStoryNode[] = [];
  let pendingUser: TheaterTurn | null = null;
  for (const turn of session.turns ?? []) {
    if (turn.role === "user") {
      pendingUser = turn;
      continue;
    }
    if (turn.role === "stage" && turn.beats.length > 0) {
      const prevNode = nodes[nodes.length - 1];
      nodes.push({
        id: turn.id,
        parentId: prevNode ? prevNode.id : null,
        userInput: pendingUser?.userInput ?? turn.userInput ?? null,
        userAttachments: pendingUser?.userAttachments ?? turn.userAttachments,
        stageTurn: turn,
        statData: turn.statData ?? null,
        extra: turn.extra,
        createdAt: turn.createdAt,
      });
      pendingUser = null;
    }
  }
  return nodes;
}

function resolveStoryNodeById(
  session: TheaterSession | null | undefined,
  nodeId?: string | null,
): TheaterStoryNode | null {
  if (!session || !nodeId) return null;
  const nodes = synthesizeStoryNodesFromSession(session);
  return nodes.find((n) => n.id === nodeId) ?? null;
}

export function resolveActiveLeafStoryNode(
  session: TheaterSession | null | undefined,
): TheaterStoryNode | null {
  if (!session) return null;
  const nodes = synthesizeStoryNodesFromSession(session);
  if (nodes.length === 0) return null;
  if (session.activeLeafId) {
    const exact = nodes.find((n) => n.id === session.activeLeafId);
    if (exact) return exact;
  }
  for (let i = (session.turns?.length ?? 0) - 1; i >= 0; i -= 1) {
    const turn = session.turns[i];
    if (turn.role === "stage") {
      const matched = nodes.find((n) => n.id === turn.id);
      if (matched) return matched;
    }
  }
  return nodes[nodes.length - 1] ?? null;
}

function compactPromptContentForTrace(content: unknown): string {
  if (typeof content === "string") {
    return content;
  }
  if (Array.isArray(content)) {
    const parts: string[] = [];
    for (const part of content) {
      if (typeof part === "string") {
        parts.push(part);
      } else if (part && typeof part === "object") {
        const obj = part as Record<string, unknown>;
        if (typeof obj.text === "string") {
          parts.push(obj.text);
        } else if (obj.type === "image_url" && obj.image_url && typeof obj.image_url === "object") {
          const url = String((obj.image_url as Record<string, unknown>).url ?? "");
          if (url.startsWith("data:image/")) {
            const commaIdx = url.indexOf(",");
            const payloadLen = commaIdx >= 0 ? url.length - commaIdx - 1 : url.length;
            const approxBytes = Math.floor((payloadLen * 3) / 4);
            parts.push(`[image_url: ${approxBytes} bytes]`);
          } else {
            parts.push("[image_url: redacted]");
          }
        } else {
          try {
            parts.push(JSON.stringify(obj));
          } catch {
            // ignore non-serializable part
          }
        }
      }
    }
    return parts.join("\n");
  }
  if (content == null) return "";
  try {
    return JSON.stringify(content);
  } catch {
    return String(content);
  }
}

function snapshotSPresetMessagesForTrace(
  messages: unknown,
): Array<{ role: string; content: string; source?: string }> | undefined {
  if (!Array.isArray(messages) || messages.length === 0) return undefined;
  const out: Array<{ role: string; content: string; source?: string }> = [];
  for (const item of messages) {
    if (!item || typeof item !== "object") continue;
    const msg = item as Record<string, unknown>;
    const role = typeof msg.role === "string" && msg.role.trim() ? msg.role.trim() : "user";
    const source =
      typeof msg.source === "string" && msg.source.trim()
        ? msg.source.trim()
        : typeof msg.name === "string" && msg.name.trim()
          ? `spreset:${msg.name.trim()}`
          : "spreset";
    const content = compactPromptContentForTrace(msg.content);
    out.push({ role, content, source });
  }
  return out.length > 0 ? out : undefined;
}

function extractRollBadgeExpr(slashCommand: string, fallbackText: string): string {
  const rollMatch = slashCommand.match(/(?:^|\|\s*)\/roll\s+([^|]+)/i);
  if (rollMatch && rollMatch[1]?.trim()) {
    return rollMatch[1].trim();
  }
  if (/\/roll\b/i.test(slashCommand)) {
    return "1d20";
  }
  const firstCmd = slashCommand.trim().split(/\s+/)[0];
  return firstCmd || fallbackText.slice(0, 16) || "/roll";
}

interface GrimoireEditWrapper {
  nodeId: string;
  prefix: string;
  suffix: string;
}

const TRAILING_PROTOCOL_BLOCK_RE =
  /^(?:\s*<(options?|summary|comment|ta_choices|action_options|ta_hub|UpdateVariable|StatusPlaceHolderImpl)\b[^>]*>[\s\S]*?<\/\1\s*>|\s*<\/(?:recorder_output|content|response)\s*>|\s*<!--[\s\S]*?-->)*\s*$/i;

function isTagOnlyLeadingPrefix(text: string): boolean {
  if (!text.trim()) return true;
  const stripped = text
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(
      /<(think|thinking|thought|think_nya|recorder_thinking|reasoning)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
      "",
    )
    .replace(/<\/?[A-Za-z][A-Za-z0-9_-]*(?:\s+[^>]*)?\/?>/g, "");
  return stripped.trim().length === 0;
}

function isProtocolOnlyTrailingSuffix(text: string): boolean {
  if (!text.trim()) return true;
  if (TRAILING_PROTOCOL_BLOCK_RE.test(text)) return true;
  const stripped = text
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<([A-Za-z][A-Za-z0-9_-]*)\b[^>]*>[\s\S]*?<\/\1\s*>/g, "")
    .replace(/<\/[A-Za-z][A-Za-z0-9_-]*\s*>/g, "");
  return stripped.trim().length === 0;
}

/**
 * Extracts clean inner prose for Grimoire inline editing ("润色") when a turn uses
 * `<game>` / `<game_content>` / `<gametxt>` wrappers and/or trailing `<options>` /
 * `<summary>` / `<comment>` protocol blocks, returning surrounding prefix/suffix so
 * saving re-wraps cleanly without exposing raw tags or destroying `raw_output` metadata.
 */
function splitGrimoireEditWrapper(
  displaySource: string,
  rawSource?: string | null,
): { prose: string; prefix: string; suffix: string } | null {
  const candidates = [displaySource];
  if (rawSource && rawSource.trim().length > 0 && rawSource !== displaySource) {
    candidates.push(rawSource);
  }

  for (const text of candidates) {
    const match = text.match(
      /^([\s\S]*?)(<(game|game_content|gametxt)\b[^>]*>[ \t]*\r?\n?)([\s\S]*?)(\r?\n?[ \t]*<\/\3\s*>)([\s\S]*)$/i,
    );
    if (match) {
      const [, leading, openTag, , inner, closeTag, trailing] = match;
      const cleanInner = inner.trim();
      if (
        cleanInner.length > 0 &&
        isTagOnlyLeadingPrefix(leading) &&
        isProtocolOnlyTrailingSuffix(trailing)
      ) {
        return {
          prose: cleanInner,
          prefix: `${leading}${openTag}`,
          suffix: `${closeTag}${trailing}`,
        };
      }
    }
  }

  const trailingMatch = displaySource.match(
    /^([\s\S]*?)(\r?\n\s*<(?:options?|summary|comment)\b[^>]*>[\s\S]*)$/i,
  );
  if (trailingMatch) {
    const [, before, trailing] = trailingMatch;
    if (before.trim().length > 0 && TRAILING_PROTOCOL_BLOCK_RE.test(trailing)) {
      return {
        prose: before.trim(),
        prefix: "",
        suffix: trailing,
      };
    }
  }

  return null;
}

export interface UseTheaterTurnRunnerParams {
  activeSession: TheaterSession | null;
  setActiveSession: React.Dispatch<React.SetStateAction<TheaterSession | null>>;
  setSessions: React.Dispatch<React.SetStateAction<TheaterSessionSummary[]>>;
  activeCard: TheaterCharacterCard | null;
  activePresetRef: React.MutableRefObject<TheaterPreset | null>;
  activeSessionIdRef: React.MutableRefObject<string | null>;
  effectiveRenderPipeline: "grimoire" | "tavern_compat";
  isViewingHistory: boolean;
  currentStoryNode: TheaterStoryNode | null;
  displayedStageTurnId: string | null;
  stagePages: StagePageEntry[];
  storyNodes: TheaterStoryNode[];
  activePageIndex: number;
  viewingPageIndex: number | null;
  sending: boolean;
  setSending: React.Dispatch<React.SetStateAction<boolean>>;
  sendingRef: React.MutableRefObject<boolean>;
  setStopping: React.Dispatch<React.SetStateAction<boolean>>;
  stoppingRef: React.MutableRefObject<boolean>;
  setSpresetPhase: React.Dispatch<React.SetStateAction<TheaterSpresetPhase>>;
  activeStreamTurnIdRef: React.MutableRefObject<string | null>;
  setStreamingTurn: React.Dispatch<React.SetStateAction<TheaterTurn | null>>;
  setViewingPageIndex: React.Dispatch<React.SetStateAction<number | null>>;
  setBeatIndex: React.Dispatch<React.SetStateAction<number>>;
  setThinkingExpanded: React.Dispatch<React.SetStateAction<boolean | null>>;
  setDirectorPopoverOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setBacklogOpen: React.Dispatch<React.SetStateAction<boolean>>;
  setRestoreComposerDraft: React.Dispatch<
    React.SetStateAction<{
      id: number;
      text: string;
      mode?: "replace_empty" | "replace" | "append";
    } | null>
  >;
  editDirtyEscConfirmRef?: React.MutableRefObject<number>;
  stopAudioAndLease: () => void;
  triggerPageFlip: (mode: "chapter" | "chapter-back" | "leaf", withSound?: boolean) => void;
  showNotice: (msg: string) => void;
}

/**
 * Owns Theater turn execution lifecycle: send, continue, regenerate, stop/cancel,
 * SPreset deferred prompt/output runtime orchestration, branch node selection/deletion,
 * in-place page editing, impersonate, and widget-originated message deduplication.
 */
export function useTheaterTurnRunner({
  activeSession,
  setActiveSession,
  setSessions,
  activeCard,
  activePresetRef,
  activeSessionIdRef,
  effectiveRenderPipeline,
  isViewingHistory,
  currentStoryNode,
  displayedStageTurnId,
  stagePages,
  storyNodes,
  activePageIndex,
  viewingPageIndex,
  sending,
  setSending,
  sendingRef,
  setStopping,
  stoppingRef,
  setSpresetPhase,
  activeStreamTurnIdRef,
  setStreamingTurn,
  setViewingPageIndex,
  setBeatIndex,
  setThinkingExpanded,
  setDirectorPopoverOpen,
  setBacklogOpen,
  setRestoreComposerDraft,
  editDirtyEscConfirmRef,
  stopAudioAndLease,
  triggerPageFlip,
  showNotice,
}: UseTheaterTurnRunnerParams) {
  const localEditDirtyConfirmRef = useRef<number>(0);
  const dirtyConfirmRef = editDirtyEscConfirmRef ?? localEditDirtyConfirmRef;
  const [pendingUserPrompt, setPendingUserPrompt] = useState<string | null>(null);
  const [pendingNewPage, setPendingNewPage] = useState(false);
  const [guidedNote, setGuidedNote] = useState("");
  const [impersonating, setImpersonating] = useState(false);
  const [pendingRollBadge, setPendingRollBadge] = useState<TheaterPendingRollBadge | null>(null);
  const pendingD0InjectionsRef = useRef<string[]>([]);
  const slashRunningRef = useRef(false);
  const activeSendingSessionIdRef = useRef<string | null>(null);
  const continuePageRef = useRef<
    ((overrides?: TheaterContinuePageOverrides) => Promise<void>) | null
  >(null);

  // In-place manuscript editing ("润色")
  const [editingNodeId, setEditingNodeId] = useState<string | null>(null);
  const [editUserDraft, setEditUserDraft] = useState("");
  const [editProseDraft, setEditProseDraft] = useState("");
  const [savingEdit, setSavingEdit] = useState(false);
  const editProseWrapperRef = useRef<GrimoireEditWrapper | null>(null);

  // Direct chapter deletion modal state
  const [pendingDeleteChapter, setPendingDeleteChapter] =
    useState<TheaterPendingDeleteChapter | null>(null);
  const [deletingChapter, setDeletingChapter] = useState(false);
  const deletingChapterRef = useRef(false);

  // Per-turn monotonic cancel token / AbortController & phase tracking
  const turnCancelEpochRef = useRef(0);
  const turnAbortControllerRef = useRef<AbortController | null>(null);
  const turnPhaseRef = useRef<"idle" | "preparing" | "executing" | "finalizing">("idle");
  const backendCancelDispatchedEpochRef = useRef(0);
  const stopUnlockTimerRef = useRef<number | null>(null);

  // Monotonic sequence guard for branch tree select/delete IPCs
  const treeOpSeqRef = useRef(0);

  // Session-scoped dedup timestamp for opening-card `createChatMessages` + `/trigger` bursts
  const recentWidgetSendAtRef = useRef<{ sessionId: string | null; at: number }>({
    sessionId: null,
    at: 0,
  });

  const clearStopUnlockTimer = useCallback(() => {
    if (stopUnlockTimerRef.current !== null) {
      window.clearTimeout(stopUnlockTimerRef.current);
      stopUnlockTimerRef.current = null;
    }
  }, []);

  useEffect(() => () => {
    clearStopUnlockTimer();
    turnAbortControllerRef.current?.abort();
  }, [clearStopUnlockTimer]);

  // Exit inline edit cleanly when switching pages/sessions
  useEffect(() => {
    editProseWrapperRef.current = null;
    setEditingNodeId(null);
  }, [displayedStageTurnId, activeSession?.id]);

  const clearPendingRollBadge = useCallback(() => {
    pendingD0InjectionsRef.current = [];
    setPendingRollBadge(null);
  }, []);

  const resetForSessionSwitch = useCallback(() => {
    treeOpSeqRef.current += 1;
    editProseWrapperRef.current = null;
    setEditingNodeId(null);
    recentWidgetSendAtRef.current = { sessionId: null, at: 0 };
    pendingD0InjectionsRef.current = [];
    setPendingRollBadge(null);
  }, []);

  const handleStopGeneration = useCallback(async () => {
    const cancelSessionId = activeSendingSessionIdRef.current ?? activeSession?.id ?? null;
    if (!cancelSessionId || !sendingRef.current) return;
    const epoch = turnCancelEpochRef.current;
    // Allow re-issuing backend cancelTurn if Stop was initially clicked during preparation
    // and execution somehow started before abort took effect.
    if (
      stoppingRef.current &&
      (turnPhaseRef.current !== "executing" ||
        backendCancelDispatchedEpochRef.current === epoch)
    ) {
      return;
    }
    theaterFoley.playClick("soft");
    stoppingRef.current = true;
    setStopping(true);
    turnAbortControllerRef.current?.abort();

    // If still in local preparation (before backend execute starts), aborting the controller
    // short-circuits runTurnWithSPreset without sending an early no-op cancelTurn.
    if (turnPhaseRef.current === "preparing") {
      return;
    }

    backendCancelDispatchedEpochRef.current = epoch;
    clearStopUnlockTimer();
    try {
      await theaterApi.cancelTurn(cancelSessionId);
      // Never lock the Stop button permanently if cancelTurn raced before backend registered the turn.
      stopUnlockTimerRef.current = window.setTimeout(() => {
        stopUnlockTimerRef.current = null;
        if (sendingRef.current && turnCancelEpochRef.current === epoch) {
          backendCancelDispatchedEpochRef.current = 0;
          stoppingRef.current = false;
          setStopping(false);
        }
      }, 2500);
    } catch (err) {
      backendCancelDispatchedEpochRef.current = 0;
      stoppingRef.current = false;
      setStopping(false);
      showNotice(`停笔指令发送失败：${String(err)}`);
    }
  }, [activeSession?.id, clearStopUnlockTimer, sendingRef, stoppingRef, setStopping, showNotice]);

  const runTurnWithSPreset = useCallback(
    async (
      mode: "normal" | "regenerate" | "continue",
      prepParams: {
        sessionId: string;
        sessionOverride?: TheaterSession;
        text?: string;
        parentNodeId?: string | null;
        nodeId?: string | null;
        guidedInstruction?: string | null;
        attachments?: string[];
        extraD0Injections?: string[];
      },
      execute: (opts?: TheaterPreparedRequestOverride) => Promise<TheaterSendTurnResponse>,
    ): Promise<TheaterSendTurnResponse> => {
      const turnEpoch = turnCancelEpochRef.current;
      const abortSignal = turnAbortControllerRef.current?.signal;
      const fallbackSession = prepParams.sessionOverride ?? activeSession;
      const makeCancelledRes = (): TheaterSendTurnResponse => ({
        session: fallbackSession!,
        latestTurn: null,
        loreMatched: 0,
        memoryWriteTarget: "theater_isolated",
        cancelled: true,
        partialSaved: false,
      });
      const isTurnCancelled = () =>
        stoppingRef.current ||
        Boolean(abortSignal?.aborted) ||
        turnCancelEpochRef.current !== turnEpoch ||
        activeSessionIdRef.current !== prepParams.sessionId;
      const raceWithAbort = <T,>(promise: Promise<T>): Promise<T | null> => {
        if (!abortSignal) return promise;
        if (abortSignal.aborted) return Promise.resolve(null);
        return new Promise<T | null>((resolve, reject) => {
          const onAbort = () => resolve(null);
          abortSignal.addEventListener("abort", onAbort, { once: true });
          promise.then(
            (val) => {
              abortSignal.removeEventListener("abort", onAbort);
              resolve(val);
            },
            (err) => {
              abortSignal.removeEventListener("abort", onAbort);
              reject(err);
            },
          );
        });
      };

      const preset = activePresetRef.current;
      const reqActive = isSPresetRequestActive(preset);
      const outActive = isSPresetOutputActive(preset);
      const hasSessionScripts = [
        ...(preset?.tavernHelperScripts ?? []),
        ...(activeCard?.tavernHelperScripts ?? []),
      ].some((s) => s.enabled && s.content.trim().length > 0);
      const hasPromptInjections = hasHostPromptInjections(prepParams.sessionId);
      if (!reqActive && !outActive && !hasSessionScripts && !hasPromptInjections) {
        if (isTurnCancelled() && fallbackSession) {
          return makeCancelledRes();
        }
        turnPhaseRef.current = "executing";
        return execute();
      }

      let preparedRequest: Record<string, unknown> | null | undefined;
      let storageMutations: Record<string, string | null> | undefined;
      let chatMetadata: Record<string, unknown> | undefined;
      let prepareToken: string | undefined;
      let scriptMsAcc = 0;
      let measuredScriptRun = false;
      let spresetMessages: Array<{ role: string; content: string; source?: string }> | undefined;

      if (reqActive || hasSessionScripts || hasPromptInjections) {
        turnPhaseRef.current = "preparing";
        setSpresetPhase("preparing");
        const prepared = await raceWithAbort(
          theaterApi.prepareTurn({
            sessionId: prepParams.sessionId,
            mode,
            text: prepParams.text,
            parentNodeId: prepParams.parentNodeId,
            nodeId: prepParams.nodeId,
            guidedInstruction: prepParams.guidedInstruction,
            ...(prepParams.attachments && prepParams.attachments.length > 0
              ? { attachments: prepParams.attachments }
              : {}),
            ...(prepParams.extraD0Injections && prepParams.extraD0Injections.length > 0
              ? { extraD0Injections: prepParams.extraD0Injections }
              : {}),
          }),
        );
        if (!prepared || (isTurnCancelled() && fallbackSession)) {
          setSpresetPhase("idle");
          turnPhaseRef.current = "idle";
          return makeCancelledRes();
        }
        preparedRequest = prepared.request;
        prepareToken = prepared.prepareToken;
        const worldInfoEntries = prepared.worldInfoLoaded;
        let worldInfoDispatched = false;

        if (reqActive && preset?.spreset) {
          if (
            hasSessionScripts &&
            worldInfoEntries &&
            hasSessionPromptReadyInterceptors(prepParams.sessionId) &&
            preparedRequest &&
            Array.isArray((preparedRequest as { messages?: unknown }).messages)
          ) {
            const wiStart = performance.now();
            const wiMessages = await raceWithAbort(
              dispatchSessionWorldInfoLoaded(
                (preparedRequest as { messages: Array<Record<string, unknown>> }).messages,
                worldInfoEntries,
                2500,
                prepParams.sessionId,
              ),
            );
            scriptMsAcc += Math.max(0, performance.now() - wiStart);
            measuredScriptRun = true;
            if (!wiMessages || (isTurnCancelled() && fallbackSession)) {
              setSpresetPhase("idle");
              turnPhaseRef.current = "idle";
              return makeCancelledRes();
            }
            preparedRequest = {
              ...preparedRequest,
              messages: wiMessages,
            };
            worldInfoDispatched = true;
          }

          const spStart = performance.now();
          const sandboxRes = await raceWithAbort(
            theaterPresetRuntimeHost.prepareRequest({
              spreset: prepared.spreset ?? preset.spreset,
              request: preparedRequest,
              storage: prepared.storage ?? {},
              context: prepared.context,
            }),
          );
          scriptMsAcc += Math.max(0, performance.now() - spStart);
          measuredScriptRun = true;
          if (!sandboxRes || (isTurnCancelled() && fallbackSession)) {
            setSpresetPhase("idle");
            turnPhaseRef.current = "idle";
            return makeCancelledRes();
          }
          preparedRequest = sandboxRes.request;
          spresetMessages = snapshotSPresetMessagesForTrace(
            (sandboxRes.request as { messages?: unknown })?.messages,
          );
          if (
            sandboxRes.storageMutations &&
            Object.keys(sandboxRes.storageMutations).length > 0
          ) {
            storageMutations = sandboxRes.storageMutations;
          }
          if (sandboxRes.chatMetadata && typeof sandboxRes.chatMetadata === "object") {
            chatMetadata = sandboxRes.chatMetadata;
          }
          if (sandboxRes.warnings.length > 0) {
            showNotice(`SPreset 提示：${sandboxRes.warnings[0]}`);
          }
        }

        if (
          (hasSessionScripts || hasPromptInjections) &&
          preparedRequest &&
          Array.isArray((preparedRequest as { messages?: unknown }).messages)
        ) {
          const currentMessages = (
            preparedRequest as { messages: Array<Record<string, unknown>> }
          ).messages;
          const hookStart = performance.now();
          const intercepted = await raceWithAbort(
            dispatchSessionPromptReady(
              currentMessages,
              2500,
              prepParams.sessionId,
              worldInfoDispatched
                ? { phase: "prompt_ready" }
                : { worldInfoEntries, phase: "all" },
            ),
          );
          scriptMsAcc += Math.max(0, performance.now() - hookStart);
          measuredScriptRun = true;
          if (!intercepted || (isTurnCancelled() && fallbackSession)) {
            setSpresetPhase("idle");
            turnPhaseRef.current = "idle";
            return makeCancelledRes();
          }
          preparedRequest = {
            ...preparedRequest,
            messages: intercepted,
          };
        }
      }

      // Check cancellation right before starting backend execution.
      if (isTurnCancelled() && fallbackSession) {
        setSpresetPhase("idle");
        turnPhaseRef.current = "idle";
        return makeCancelledRes();
      }

      const preExecuteScriptMs = measuredScriptRun ? Math.max(0, Math.round(scriptMsAcc)) : undefined;

      setSpresetPhase("idle");
      turnPhaseRef.current = "executing";
      let res = await execute({
        ...(preparedRequest ? { preparedRequest } : {}),
        ...(storageMutations ? { storageMutations } : {}),
        ...(chatMetadata ? { chatMetadata } : {}),
        ...(outActive ? { deferOutputPreprocess: true } : {}),
        ...(prepareToken ? { prepareToken } : {}),
        ...(preExecuteScriptMs !== undefined ? { scriptMs: preExecuteScriptMs } : {}),
        ...(spresetMessages ? { spresetMessages } : {}),
      });

      if (res.needsOutputPreprocess && res.pendingToken && preset?.spreset) {
        const abortPendingFinalization = () => {
          setSpresetPhase("idle");
          turnPhaseRef.current = "idle";
          // Immediately release backend `PendingFinalizationEntry` & `SessionInFlightGuard`
          // instead of leaking the 90s TTL lock when cancelled or switching sessions.
          void theaterApi.cancelTurn(prepParams.sessionId).catch(() => {});
          return res.cancelled ? res : makeCancelledRes();
        };
        if (isTurnCancelled()) {
          return abortPendingFinalization();
        }
        turnPhaseRef.current = "finalizing";
        setSpresetPhase("finalizing");
        let processedText = res.rawText ?? "";
        let outputStorageMutations: Record<string, string | null> | undefined;
        let finalizeScriptMs: number | undefined;
        const fmtStart = performance.now();
        try {
          const formatted = await raceWithAbort(
            theaterPresetRuntimeHost.formatOutput({
              spreset: preset.spreset,
              calls: res.toolCalls ?? [],
              buffer: res.rawText ?? "",
              final: true,
              resetState: true,
            }),
          );
          finalizeScriptMs = Math.max(0, Math.round(performance.now() - fmtStart));
          if (!formatted || isTurnCancelled()) {
            return abortPendingFinalization();
          }
          processedText = formatted.output;
          const rawMutations = (
            formatted as { storageMutations?: Record<string, string | null> }
          ).storageMutations;
          if (rawMutations && Object.keys(rawMutations).length > 0) {
            outputStorageMutations = rawMutations;
          }
          if (formatted.warnings.length > 0) {
            showNotice(`SPreset 输出提示：${formatted.warnings[0]}`);
          }
        } catch (err) {
          finalizeScriptMs = Math.max(0, Math.round(performance.now() - fmtStart));
          if (isTurnCancelled()) {
            return abortPendingFinalization();
          }
          showNotice(`SPreset 输出格式化已降级为原文：${String(err)}`);
        }
        if (isTurnCancelled()) {
          return abortPendingFinalization();
        }
        res = await theaterApi.finalizeTurn({
          pendingToken: res.pendingToken,
          processedText,
          ...(outputStorageMutations ? { storageMutations: outputStorageMutations } : {}),
          ...(finalizeScriptMs !== undefined ? { scriptMs: finalizeScriptMs } : {}),
        });
      }
      setSpresetPhase("idle");
      turnPhaseRef.current = "idle";
      return res;
    },
    [
      activePresetRef,
      activeSession,
      activeSessionIdRef,
      activeCard,
      setSpresetPhase,
      showNotice,
      stoppingRef,
    ],
  );

  const executeNormalTurn = useCallback(
    async (
      content: string,
      cleanAttachments: string[],
      overrides?: TheaterExecuteNormalTurnOverrides,
    ) => {
      const targetSession = overrides?.session ?? activeSession;
      if (!targetSession || sendingRef.current || sending) return;
      const hasAttachments = cleanAttachments.length > 0;
      if (!content && !hasAttachments) return;
      const targetSessionId = targetSession.id;
      const armedGuide = guidedNote.trim();
      const extraD0 =
        pendingD0InjectionsRef.current.length > 0
          ? [...pendingD0InjectionsRef.current]
          : undefined;
      // If browsing an older page, sending naturally spawns a new branch child right under that page!
      const branchParentId =
        overrides?.parentNodeId !== undefined
          ? (overrides.parentNodeId ?? undefined)
          : overrides?.ignoreViewingHistory
            ? undefined
            : isViewingHistory
              ? currentStoryNode?.id
              : undefined;
      turnCancelEpochRef.current += 1;
      turnAbortControllerRef.current = new AbortController();
      turnPhaseRef.current = "idle";
      backendCancelDispatchedEpochRef.current = 0;
      clearStopUnlockTimer();
      activeSendingSessionIdRef.current = targetSessionId;
      sendingRef.current = true;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      activeStreamTurnIdRef.current = null;
      theaterStreamStore.reset(targetSessionId);
      setStreamingTurn(null);
      setThinkingExpanded(null);
      setViewingPageIndex(null);
      setPendingUserPrompt(content || `[附带 ${cleanAttachments.length} 张图片]`);
      setPendingNewPage(true);
      setDirectorPopoverOpen(false);
      if (armedGuide) {
        setGuidedNote("");
      }
      setSending(true);
      broadcastTheaterHostEvent("generation_started", { sessionId: targetSessionId });
      try {
        const res = await runTurnWithSPreset(
          "normal",
          {
            sessionId: targetSessionId,
            sessionOverride: targetSession,
            text: content,
            parentNodeId: branchParentId,
            guidedInstruction: armedGuide || undefined,
            attachments: hasAttachments ? cleanAttachments : undefined,
            extraD0Injections: extraD0,
          },
          (opts) =>
            theaterApi.sendTurn(
              targetSessionId,
              content,
              branchParentId,
              armedGuide || undefined,
              {
                ...opts,
                ...(hasAttachments ? { attachments: cleanAttachments } : {}),
                ...(extraD0 ? { extraD0Injections: extraD0 } : {}),
              },
            ),
        );
        // Commit streaming->persisted handoff + sending=false in ONE synchronous React batch
        // before refreshing the sidebar catalog so `isWaitingFirstStreamBeat` never flashes true
        // and never unmounts/resets the manuscript scroll position.
        clearStopUnlockTimer();
        turnPhaseRef.current = "idle";
        turnAbortControllerRef.current = null;
        activeSendingSessionIdRef.current = null;
        sendingRef.current = false;
        stoppingRef.current = false;
        setStopping(false);
        setSpresetPhase("idle");
        activeStreamTurnIdRef.current = null;
        theaterStreamStore.reset(targetSessionId);
        setStreamingTurn(null);
        setPendingUserPrompt(null);
        setPendingNewPage(false);
        setSending(false);
        if (res.cancelled && !res.partialSaved) {
          broadcastTheaterHostEvent("generation_ended", {
            sessionId: targetSessionId,
            cancelled: true,
          });
          if (activeSessionIdRef.current === targetSessionId) {
            if (content) {
              setRestoreComposerDraft({ id: Date.now(), text: content });
            }
            if (armedGuide) {
              setGuidedNote(armedGuide);
            }
            showNotice("已停笔中止（原文已保留至输入框）");
          }
          return;
        }
        if (extraD0 && activeSessionIdRef.current === targetSessionId) {
          pendingD0InjectionsRef.current = [];
          setPendingRollBadge(null);
        }
        setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
        broadcastTheaterHostEvent("message_received", {
          sessionId: res.session.id,
          turnId: res.latestTurn?.id ?? null,
        });
        if (!res.cancelled) {
          triggerDesktopTurnReadyNotification(
            activeCard?.name || res.session.title,
            res.latestTurn,
            "send",
            activeCard?.avatarPath,
          );
        }
        broadcastTheaterHostEvent("generation_ended", {
          sessionId: res.session.id,
          ...(res.cancelled ? { cancelled: true } : {}),
        });
        if (activeSessionIdRef.current !== targetSessionId) return;
        setActiveSession(res.session);
        setViewingPageIndex(null);
        setBeatIndex(0);
        if (res.cancelled && res.partialSaved) {
          showNotice("已停笔中止（已保留已生成正文，可点「续写」补完）");
        } else if (res.streamWarning) {
          showNotice(`流式输出中断（已保留已生成正文，可点「续写」补完）：${res.streamWarning}`);
        } else if (res.loreMatched > 0) {
          showNotice(`世界书命中 ${res.loreMatched} 条设定`);
        }
      } catch (err) {
        clearStopUnlockTimer();
        turnPhaseRef.current = "idle";
        turnAbortControllerRef.current = null;
        activeSendingSessionIdRef.current = null;
        sendingRef.current = false;
        stoppingRef.current = false;
        setStopping(false);
        setSpresetPhase("idle");
        activeStreamTurnIdRef.current = null;
        theaterStreamStore.reset(targetSessionId);
        setStreamingTurn(null);
        setPendingUserPrompt(null);
        setPendingNewPage(false);
        setSending(false);
        broadcastTheaterHostEvent("generation_ended", { sessionId: targetSessionId, error: true });
        if (activeSessionIdRef.current === targetSessionId) {
          if (content) {
            setRestoreComposerDraft({ id: Date.now(), text: content });
          }
          if (armedGuide) {
            setGuidedNote(armedGuide);
          }
          showNotice(`推进篇章失败（已保留原文至输入框）：${String(err)}`);
        }
        triggerDesktopTurnErrorNotification(
          activeCard?.name || targetSession.title,
          err,
          "send",
          activeCard?.avatarPath,
        );
      } finally {
        if (activeSendingSessionIdRef.current === targetSessionId) {
          activeSendingSessionIdRef.current = null;
        }
      }
    },
    [
      activeSession,
      activeSessionIdRef,
      activeStreamTurnIdRef,
      clearStopUnlockTimer,
      currentStoryNode?.id,
      guidedNote,
      isViewingHistory,
      runTurnWithSPreset,
      sending,
      sendingRef,
      setActiveSession,
      setBeatIndex,
      setDirectorPopoverOpen,
      setRestoreComposerDraft,
      setSending,
      setSessions,
      setSpresetPhase,
      setStopping,
      setStreamingTurn,
      setThinkingExpanded,
      setViewingPageIndex,
      showNotice,
      stoppingRef,
    ],
  );

  const handleSend = useCallback(
    async (contentRaw: string, attachments?: string[]) => {
      if (!activeSession || sendingRef.current || sending || slashRunningRef.current) return;
      const content = contentRaw.trim();
      const cleanAttachments = (attachments ?? []).filter(
        (a) => typeof a === "string" && a.trim().length > 0,
      );
      if (!content && cleanAttachments.length === 0) return;

      // Composer `/` Slash Command Routing (always executeGeneration = false so backend
      // never bypasses frontend SPreset / prompt hooks).
      if (content.startsWith("/") && cleanAttachments.length === 0) {
        const targetSessionId = activeSession.id;
        slashRunningRef.current = true;
        markTheaterSlashRunning(targetSessionId, true);
        let slashMarked = true;
        const releaseSlashLock = () => {
          slashRunningRef.current = false;
          if (slashMarked) {
            slashMarked = false;
            markTheaterSlashRunning(targetSessionId, false);
          }
        };
        try {
          const res = await theaterApi.executeSlash(targetSessionId, content, false);
          if (res.session) {
            setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
          }
          if (activeSessionIdRef.current !== targetSessionId) return;
          if (res.session) {
            setActiveSession(res.session);
          }
          if (res.messagesMutated) {
            setViewingPageIndex(null);
          }
          if (Array.isArray(res.bgmDirectives) && res.bgmDirectives.length > 0) {
            for (const directive of res.bgmDirectives) {
              void theaterAmbientAudio.applySlashBgmDirective(directive);
            }
          }
          if (res.d0Injections && res.d0Injections.length > 0) {
            const validInjections = res.d0Injections.map((s) => s.trim()).filter(Boolean);
            if (validInjections.length > 0) {
              pendingD0InjectionsRef.current = [
                ...pendingD0InjectionsRef.current,
                ...validInjections,
              ];
              const latestText =
                (res.echoes && res.echoes.length > 0
                  ? res.echoes[res.echoes.length - 1]
                  : validInjections[validInjections.length - 1]) || validInjections[0];
              setPendingRollBadge({
                expr: extractRollBadgeExpr(content, latestText),
                text: latestText,
              });
            }
          }
          if (res.setInput) {
            setRestoreComposerDraft({
              id: Date.now(),
              text: res.setInput,
              mode: "replace",
            });
          }
          if (res.echoes && res.echoes.length > 0) {
            showNotice(res.echoes.join(" · "));
          } else if (res.unsupportedCommands && res.unsupportedCommands.length > 0) {
            showNotice(`暂不支持的斜杠指令：${res.unsupportedCommands.join(", ")}`);
          } else if (res.d0Injections && res.d0Injections.length > 0) {
            showNotice(
              `投骰结果已暂存至下轮 @D0：${res.d0Injections[res.d0Injections.length - 1]}`,
            );
          } else if (res.variablesMutated || res.messagesMutated) {
            showNotice(
              res.pipeOutput ? `斜杠指令已执行：${res.pipeOutput}` : "斜杠指令已执行",
            );
          } else if (res.pipeOutput) {
            showNotice(res.pipeOutput);
          }

          const effectiveSession = res.session ?? activeSession;
          const postSlashLeafNode = resolveActiveLeafStoryNode(effectiveSession);
          const preservedHistoryNode =
            !res.messagesMutated && isViewingHistory && currentStoryNode?.id
              ? resolveStoryNodeById(effectiveSession, currentStoryNode.id)
              : null;
          const resolvedTargetNode = preservedHistoryNode ?? postSlashLeafNode;

          const queuedText = (res.queuedSends ?? [])
            .map((s) => s.trim())
            .filter(Boolean)
            .join("\n\n");
          releaseSlashLock();
          if (queuedText) {
            await executeNormalTurn(queuedText, [], {
              session: effectiveSession,
              parentNodeId: resolvedTargetNode?.id ?? null,
              ignoreViewingHistory: Boolean(res.messagesMutated),
            });
          } else if (res.triggerRequested) {
            await continuePageRef.current?.({
              session: effectiveSession,
              nodeId: resolvedTargetNode?.id ?? null,
              storyNode: resolvedTargetNode,
            });
          }
        } catch (err) {
          if (activeSessionIdRef.current === targetSessionId) {
            setRestoreComposerDraft({ id: Date.now(), text: content });
            showNotice(`斜杠指令执行失败：${String(err)}`);
          }
        } finally {
          releaseSlashLock();
        }
        return;
      }

      await executeNormalTurn(content, cleanAttachments);
    },
    [
      activeSession,
      activeSessionIdRef,
      currentStoryNode?.id,
      executeNormalTurn,
      isViewingHistory,
      sending,
      sendingRef,
      setActiveSession,
      setRestoreComposerDraft,
      setSessions,
      setViewingPageIndex,
      showNotice,
    ],
  );

  const handleImpersonate = useCallback(async () => {
    if (!activeSession || sending || impersonating) return;
    const targetSessionId = activeSession.id;
    setImpersonating(true);
    try {
      const res = await theaterApi.impersonate(targetSessionId, guidedNote.trim() || null);
      if (activeSessionIdRef.current !== targetSessionId) return;
      setRestoreComposerDraft({ id: Date.now(), text: res.draft });
      setDirectorPopoverOpen(false);
      theaterFoley.playClick("brass");
      showNotice("已代写玩家发言填入输入框，可调整后落墨封缄");
    } catch (err) {
      if (activeSessionIdRef.current === targetSessionId) {
        showNotice(`替我发言生成失败：${String(err)}`);
      }
    } finally {
      setImpersonating(false);
    }
  }, [
    activeSession,
    activeSessionIdRef,
    sending,
    impersonating,
    guidedNote,
    setRestoreComposerDraft,
    setDirectorPopoverOpen,
    showNotice,
  ]);

  const handleWidgetSetMessage = useCallback(
    async (messageId: number, message: string, swipeId?: number) => {
      if (!activeSession || !message.trim()) return;
      const targetSessionId = activeSession.id;
      const targetTurn =
        activeSession.turns[messageId]?.role === "stage"
          ? activeSession.turns[messageId]
          : stagePages[messageId]?.stageTurn ?? stagePages[0]?.stageTurn;
      if (!targetTurn?.id) return;
      try {
        const updated = await theaterApi.editNode(targetSessionId, targetTurn.id, {
          displayText: message,
          ...(swipeId !== undefined ? { greetingIndex: swipeId } : {}),
        });
        setSessions((prev) => upsertSessionSummaryLocal(prev, updated));
        if (activeSessionIdRef.current !== targetSessionId) return;
        setActiveSession(updated);
        setBeatIndex(0);
        theaterFoley.playPageTurn("forward");
        showNotice(
          swipeId !== undefined ? `已切换至开场白 ${swipeId + 1}` : "已同步更新本页内容",
        );
      } catch (err) {
        if (activeSessionIdRef.current === targetSessionId) {
          showNotice(`切换开局失败：${String(err)}`);
        }
      }
    },
    [activeSession, activeSessionIdRef, stagePages, setActiveSession, setBeatIndex, setSessions, showNotice],
  );

  const handleWidgetCreateMessages = useCallback(
    (messages: Array<{ role: "user" | "assistant"; message: string }>) => {
      const firstUser = messages.find((m) => m.role === "user" && m.message.trim());
      if (firstUser) {
        recentWidgetSendAtRef.current = {
          sessionId: activeSessionIdRef.current,
          at: Date.now(),
        };
        void handleSend(firstUser.message);
      }
    },
    [activeSessionIdRef, handleSend],
  );

  const handleWidgetSendText = useCallback(
    (txt: string) => {
      const trimmed = txt.trim();
      if (!trimmed) return;
      // Ignore follow-up `/trigger` ("继续") fired immediately after `createChatMessages`
      // by opening-card widgets, which would otherwise attempt a duplicate turn.
      const recent = recentWidgetSendAtRef.current;
      if (
        (trimmed === "继续" || sendingRef.current) &&
        recent.sessionId === activeSessionIdRef.current &&
        Date.now() - recent.at < 3000
      ) {
        return;
      }
      void handleSend(trimmed);
    },
    [activeSessionIdRef, handleSend, sendingRef],
  );

  const handleStartEditCurrentPage = useCallback(() => {
    if (!currentStoryNode || sending) return;
    if (editingNodeId === currentStoryNode.id) {
      const originalCombined = currentStoryNode.stageTurn.beats
        .map((b) => b.displayText)
        .join("\n\n");
      const wrapper = editProseWrapperRef.current;
      const baselineProse =
        wrapper && wrapper.nodeId === currentStoryNode.id
          ? (splitGrimoireEditWrapper(originalCombined, currentStoryNode.stageTurn.rawOutput)?.prose ??
            originalCombined)
          : originalCombined;
      const isDirty =
        editProseDraft.trim() !== baselineProse.trim() ||
        (currentStoryNode.userInput !== undefined &&
          editUserDraft !== (currentStoryNode.userInput ?? ""));
      const now = Date.now();
      if (isDirty && now - dirtyConfirmRef.current > 2400) {
        dirtyConfirmRef.current = now;
        showNotice("当前润色有未保存修改：按 Ctrl+S 保存，或再点一次「润色」/ 按 Esc 放弃");
        return;
      }
      dirtyConfirmRef.current = 0;
      theaterFoley.playClick("soft");
      setEditingNodeId(null);
      return;
    }
    dirtyConfirmRef.current = 0;
    theaterFoley.playClick("soft");
    setEditUserDraft(currentStoryNode.userInput ?? "");
    const combinedProse = currentStoryNode.stageTurn.beats
      .map((b) => b.displayText)
      .join("\n\n");
    if (effectiveRenderPipeline === "grimoire") {
      const wrapped = splitGrimoireEditWrapper(
        combinedProse,
        currentStoryNode.stageTurn.rawOutput,
      );
      if (wrapped) {
        editProseWrapperRef.current = {
          nodeId: currentStoryNode.id,
          prefix: wrapped.prefix,
          suffix: wrapped.suffix,
        };
        setEditProseDraft(wrapped.prose);
        setEditingNodeId(currentStoryNode.id);
        return;
      }
    }
    editProseWrapperRef.current = null;
    setEditProseDraft(combinedProse);
    setEditingNodeId(currentStoryNode.id);
  }, [
    currentStoryNode,
    dirtyConfirmRef,
    editProseDraft,
    editUserDraft,
    editingNodeId,
    effectiveRenderPipeline,
    sending,
    showNotice,
  ]);

  const handleSaveEditCurrentPage = useCallback(async () => {
    if (!activeSession || !editingNodeId || savingEdit) return;
    const trimmedProse = editProseDraft.trim();
    if (!trimmedProse) {
      showNotice("正文不能为空");
      return;
    }
    const wrapper = editProseWrapperRef.current;
    const finalDisplayText =
      wrapper && wrapper.nodeId === editingNodeId
        ? `${wrapper.prefix}${trimmedProse}${wrapper.suffix}`
        : trimmedProse;
    const targetSessionId = activeSession.id;
    setSavingEdit(true);
    try {
      const updated = await theaterApi.editNode(targetSessionId, editingNodeId, {
        ...(currentStoryNode?.userInput !== undefined ? { userInput: editUserDraft } : {}),
        displayText: finalDisplayText,
      });
      if (activeSessionIdRef.current !== targetSessionId) return;
      theaterFoley.playWaxSeal();
      setActiveSession(updated);
      editProseWrapperRef.current = null;
      setEditingNodeId(null);
      showNotice("已润色并保存本页手稿");
    } catch (err) {
      if (activeSessionIdRef.current === targetSessionId) {
        showNotice(`润色保存失败：${String(err)}`);
      }
    } finally {
      setSavingEdit(false);
    }
  }, [
    activeSession,
    activeSessionIdRef,
    editingNodeId,
    savingEdit,
    editProseDraft,
    editUserDraft,
    currentStoryNode?.userInput,
    setActiveSession,
    showNotice,
  ]);

  const handleRegenerateCurrentPage = useCallback(async () => {
    if (!activeSession || !currentStoryNode || sendingRef.current || sending) return;
    const targetSessionId = activeSession.id;
    const isRootOpeningGreeting =
      !currentStoryNode.parentId &&
      !(currentStoryNode.userInput && currentStoryNode.userInput.trim()) &&
      !(currentStoryNode.userAttachments && currentStoryNode.userAttachments.length > 0);
    const armedGuide = isRootOpeningGreeting ? "" : guidedNote.trim();
    theaterFoley.playPageTurn("forward");
    turnCancelEpochRef.current += 1;
    turnAbortControllerRef.current = new AbortController();
    turnPhaseRef.current = "idle";
    backendCancelDispatchedEpochRef.current = 0;
    clearStopUnlockTimer();
    activeSendingSessionIdRef.current = targetSessionId;
    sendingRef.current = true;
    stoppingRef.current = false;
    setStopping(false);
    setSpresetPhase("idle");
    activeStreamTurnIdRef.current = null;
    theaterStreamStore.reset(targetSessionId);
    setStreamingTurn(null);
    setThinkingExpanded(null);
    setPendingUserPrompt(currentStoryNode.userInput ?? null);
    setPendingNewPage(false);
    if (armedGuide) {
      setDirectorPopoverOpen(false);
      setGuidedNote("");
    }
    setSending(true);
    setEditingNodeId(null);
    broadcastTheaterHostEvent("generation_started", { sessionId: targetSessionId });
    try {
      let res: TheaterSendTurnResponse;
      if (isRootOpeningGreeting) {
        turnPhaseRef.current = "executing";
        res = await theaterApi.regenerateNode(targetSessionId, currentStoryNode.id);
      } else {
        res = await runTurnWithSPreset(
          "regenerate",
          {
            sessionId: targetSessionId,
            sessionOverride: activeSession,
            nodeId: currentStoryNode.id,
            guidedInstruction: armedGuide || undefined,
          },
          (opts) =>
            theaterApi.regenerateNode(
              targetSessionId,
              currentStoryNode.id,
              opts || armedGuide
                ? {
                    ...opts,
                    ...(armedGuide ? { guidedInstruction: armedGuide } : {}),
                  }
                : undefined,
            ),
        );
      }
      clearStopUnlockTimer();
      turnPhaseRef.current = "idle";
      turnAbortControllerRef.current = null;
      activeSendingSessionIdRef.current = null;
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      activeStreamTurnIdRef.current = null;
      theaterStreamStore.reset(targetSessionId);
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      if (res.cancelled && !res.partialSaved) {
        broadcastTheaterHostEvent("generation_ended", {
          sessionId: targetSessionId,
          cancelled: true,
        });
        if (activeSessionIdRef.current === targetSessionId) {
          if (armedGuide) {
            setGuidedNote(armedGuide);
          }
          showNotice("已停笔中止重演");
        }
        return;
      }
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      if (!res.cancelled) {
        triggerDesktopTurnReadyNotification(
          activeCard?.name || res.session.title,
          res.latestTurn,
          "regenerate",
          activeCard?.avatarPath,
        );
      }
      broadcastTheaterHostEvent("generation_ended", {
        sessionId: res.session.id,
        ...(res.cancelled ? { cancelled: true } : {}),
      });
      if (activeSessionIdRef.current !== targetSessionId) return;
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      if (res.cancelled && res.partialSaved) {
        showNotice("已停笔中止（已保留已生成草稿，可点「续写」补完）");
      } else if (res.streamWarning) {
        showNotice(`重演流式中断（已保留已生成内容）：${res.streamWarning}`);
      } else {
        showNotice("已生成新版草稿（原稿保留在分支树中）");
      }
    } catch (err) {
      clearStopUnlockTimer();
      turnPhaseRef.current = "idle";
      turnAbortControllerRef.current = null;
      activeSendingSessionIdRef.current = null;
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      activeStreamTurnIdRef.current = null;
      theaterStreamStore.reset(targetSessionId);
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: targetSessionId, error: true });
      setSending(false);
      if (activeSessionIdRef.current === targetSessionId) {
        if (armedGuide) {
          setGuidedNote(armedGuide);
        }
        showNotice(`重演失败：${String(err)}`);
      }
      triggerDesktopTurnErrorNotification(
        activeCard?.name || activeSession.title,
        err,
        "regenerate",
        activeCard?.avatarPath,
      );
    } finally {
      if (activeSendingSessionIdRef.current === targetSessionId) {
        activeSendingSessionIdRef.current = null;
      }
    }
  }, [
    activeSession,
    activeSessionIdRef,
    activeStreamTurnIdRef,
    clearStopUnlockTimer,
    currentStoryNode,
    guidedNote,
    runTurnWithSPreset,
    sending,
    sendingRef,
    setActiveSession,
    setBeatIndex,
    setDirectorPopoverOpen,
    setSending,
    setSessions,
    setSpresetPhase,
    setStopping,
    setStreamingTurn,
    setThinkingExpanded,
    setViewingPageIndex,
    showNotice,
    stoppingRef,
  ]);

  const handleContinueCurrentPage = useCallback(
    async (overrides?: TheaterContinuePageOverrides) => {
      const safeOverrides =
        overrides && typeof overrides === "object" && !("nativeEvent" in overrides)
          ? overrides
          : undefined;
      const targetSession = safeOverrides?.session ?? activeSession;
      const targetStoryNode =
        safeOverrides?.storyNode !== undefined
          ? safeOverrides.storyNode
          : safeOverrides?.nodeId
            ? resolveStoryNodeById(targetSession, safeOverrides.nodeId)
            : safeOverrides?.session
              ? resolveActiveLeafStoryNode(safeOverrides.session)
              : currentStoryNode;
      if (!targetSession || !targetStoryNode || sendingRef.current || sending) return;
      const targetSessionId = targetSession.id;
      const armedGuide = guidedNote.trim();
      const isOrphanUserLeaf = (targetStoryNode.stageTurn.beats?.length ?? 0) === 0;
      theaterFoley.playClick("soft");
      turnCancelEpochRef.current += 1;
      turnAbortControllerRef.current = new AbortController();
      turnPhaseRef.current = "idle";
      backendCancelDispatchedEpochRef.current = 0;
      clearStopUnlockTimer();
      activeSendingSessionIdRef.current = targetSessionId;
      sendingRef.current = true;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      activeStreamTurnIdRef.current = null;
      setThinkingExpanded(null);
      if (isOrphanUserLeaf) {
        setViewingPageIndex(null);
      }
      setPendingUserPrompt(targetStoryNode.userInput ?? null);
      setPendingNewPage(isOrphanUserLeaf);
      if (armedGuide) {
        setDirectorPopoverOpen(false);
        setGuidedNote("");
      }
      setSending(true);
      setEditingNodeId(null);
      broadcastTheaterHostEvent("generation_started", { sessionId: targetSessionId });
      if (isOrphanUserLeaf) {
        // Standalone user turn created by `createChatMessages([{role:'user'}])` + `/trigger`:
        // start a clean fresh stream for the new page instead of seeding an empty stub turn.
        theaterStreamStore.reset(targetSessionId);
        setStreamingTurn(null);
      } else {
        // Pre-seed streamingTurn with existing page content so the reader watches seamless append
        theaterStreamStore.seedFromTurn(targetStoryNode.stageTurn, targetSessionId);
        setStreamingTurn({
          ...targetStoryNode.stageTurn,
          beats: targetStoryNode.stageTurn.beats,
        });
      }
      try {
        const res = await runTurnWithSPreset(
          "continue",
          {
            sessionId: targetSessionId,
            sessionOverride: targetSession,
            nodeId: targetStoryNode.id,
            guidedInstruction: armedGuide || undefined,
          },
          (opts) =>
            theaterApi.continueNode(
              targetSessionId,
              targetStoryNode.id,
              opts || armedGuide
                ? {
                    ...opts,
                    ...(armedGuide ? { guidedInstruction: armedGuide } : {}),
                  }
                : undefined,
            ),
        );
        clearStopUnlockTimer();
        turnPhaseRef.current = "idle";
        turnAbortControllerRef.current = null;
        activeSendingSessionIdRef.current = null;
        sendingRef.current = false;
        stoppingRef.current = false;
        setStopping(false);
        setSpresetPhase("idle");
        activeStreamTurnIdRef.current = null;
        theaterStreamStore.reset(targetSessionId);
        setStreamingTurn(null);
        setPendingUserPrompt(null);
        setPendingNewPage(false);
        setSending(false);
        if (res.cancelled && !res.partialSaved) {
          broadcastTheaterHostEvent("generation_ended", {
            sessionId: targetSessionId,
            cancelled: true,
          });
          if (activeSessionIdRef.current === targetSessionId) {
            if (armedGuide) {
              setGuidedNote(armedGuide);
            }
            showNotice("已停笔中止续写");
          }
          return;
        }
        setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
        broadcastTheaterHostEvent("message_received", {
          sessionId: res.session.id,
          turnId: res.latestTurn?.id ?? null,
        });
        if (!res.cancelled) {
          triggerDesktopTurnReadyNotification(
            activeCard?.name || res.session.title,
            res.latestTurn,
            "continue",
            activeCard?.avatarPath,
          );
        }
        broadcastTheaterHostEvent("generation_ended", {
          sessionId: res.session.id,
          ...(res.cancelled ? { cancelled: true } : {}),
        });
        if (activeSessionIdRef.current !== targetSessionId) return;
        setActiveSession(res.session);
        if (isOrphanUserLeaf) {
          setViewingPageIndex(null);
          setBeatIndex(0);
        }
        if (res.cancelled && res.partialSaved) {
          showNotice("已停笔中止（已保留新增续写内容）");
        } else if (res.streamWarning) {
          showNotice(`续写流式中断（已保留新增内容）：${res.streamWarning}`);
        } else if (!isOrphanUserLeaf) {
          showNotice("已原地续写并补全本页手稿");
        }
      } catch (err) {
        clearStopUnlockTimer();
        turnPhaseRef.current = "idle";
        turnAbortControllerRef.current = null;
        activeSendingSessionIdRef.current = null;
        sendingRef.current = false;
        stoppingRef.current = false;
        setStopping(false);
        setSpresetPhase("idle");
        activeStreamTurnIdRef.current = null;
        theaterStreamStore.reset(targetSessionId);
        setStreamingTurn(null);
        setPendingUserPrompt(null);
        setPendingNewPage(false);
        setSending(false);
        broadcastTheaterHostEvent("generation_ended", { sessionId: targetSessionId, error: true });
        if (activeSessionIdRef.current === targetSessionId) {
          if (armedGuide) {
            setGuidedNote(armedGuide);
          }
          showNotice(`续写失败：${String(err)}`);
        }
        triggerDesktopTurnErrorNotification(
          activeCard?.name || targetSession.title,
          err,
          "continue",
          activeCard?.avatarPath,
        );
      } finally {
        if (activeSendingSessionIdRef.current === targetSessionId) {
          activeSendingSessionIdRef.current = null;
        }
      }
    },
    [
      activeSession,
      activeSessionIdRef,
      activeStreamTurnIdRef,
      clearStopUnlockTimer,
      currentStoryNode,
      guidedNote,
      runTurnWithSPreset,
      sending,
      sendingRef,
      setActiveSession,
      setBeatIndex,
      setDirectorPopoverOpen,
      setSending,
      setSessions,
      setSpresetPhase,
      setStopping,
      setStreamingTurn,
      setThinkingExpanded,
      setViewingPageIndex,
      showNotice,
      stoppingRef,
    ],
  );

  continuePageRef.current = handleContinueCurrentPage;

  const countNodeDescendants = useCallback(
    (nodeId: string): number => {
      const seen = new Set<string>([nodeId]);
      let added = true;
      while (added) {
        added = false;
        for (const n of storyNodes) {
          if (!seen.has(n.id) && n.parentId && seen.has(n.parentId)) {
            seen.add(n.id);
            added = true;
          }
        }
      }
      return Math.max(0, seen.size - 1);
    },
    [storyNodes],
  );

  const requestDeleteChapter = useCallback(
    (entry: { nodeId: string; pageNumber: number; preview: string; siblingCount: number }) => {
      if (sendingRef.current || sending || deletingChapterRef.current || storyNodes.length <= 1) {
        if (storyNodes.length <= 1) {
          showNotice("至少保留一页开篇章节，无法删除整篇唯一节点");
        }
        return;
      }
      setPendingDeleteChapter({
        nodeId: entry.nodeId,
        pageNumber: entry.pageNumber,
        preview: entry.preview,
        siblingCount: entry.siblingCount,
        descendantCount: countNodeDescendants(entry.nodeId),
      });
    },
    [sending, sendingRef, storyNodes.length, countNodeDescendants, showNotice],
  );

  const handleSelectTreeNode = useCallback(
    async (nodeId: string, followLatestDescendant: boolean) => {
      if (!activeSession || sendingRef.current || sending || deletingChapterRef.current) return;
      const targetSessionId = activeSession.id;
      const opSeq = ++treeOpSeqRef.current;
      try {
        stopAudioAndLease();
        const updated = await theaterApi.selectNode(
          targetSessionId,
          nodeId,
          followLatestDescendant,
        );
        if (opSeq !== treeOpSeqRef.current || activeSessionIdRef.current !== targetSessionId) {
          return;
        }
        setStreamingTurn(null);
        setActiveSession(updated);
        // Find where the chosen node sits along the newly activated path
        const pathStageIds = updated.turns
          .filter((t) => t.role === "stage" && t.beats.length > 0)
          .map((t) => t.id);
        const targetPos = pathStageIds.indexOf(nodeId);
        if (followLatestDescendant && targetPos >= 0 && targetPos < pathStageIds.length - 1) {
          setViewingPageIndex(targetPos);
        } else {
          setViewingPageIndex(null);
        }
        setBeatIndex(0);
        triggerPageFlip("chapter", true);
        if (!followLatestDescendant) {
          showNotice("已定位到此分支起点，下一次书写将由此分岔");
        }
      } catch (err) {
        if (opSeq === treeOpSeqRef.current && activeSessionIdRef.current === targetSessionId) {
          showNotice(`切换分支失败：${String(err)}`);
        }
      }
    },
    [
      activeSession,
      activeSessionIdRef,
      sending,
      sendingRef,
      stopAudioAndLease,
      setStreamingTurn,
      setActiveSession,
      setViewingPageIndex,
      setBeatIndex,
      triggerPageFlip,
      showNotice,
    ],
  );

  const handleDeleteTreeNode = useCallback(
    async (nodeId: string, mode: "single" | "prune" = "prune") => {
      if (!activeSession || sendingRef.current || sending || deletingChapterRef.current) return;
      const targetSessionId = activeSession.id;
      const opSeq = ++treeOpSeqRef.current;
      deletingChapterRef.current = true;
      setDeletingChapter(true);
      try {
        stopAudioAndLease();
        const prevIdx = activePageIndex;
        const wasLatest = viewingPageIndex === null;
        const updated = await theaterApi.deleteNode(targetSessionId, nodeId, mode);
        setSessions((prev) => upsertSessionSummaryLocal(prev, updated));
        if (opSeq !== treeOpSeqRef.current || activeSessionIdRef.current !== targetSessionId) {
          return;
        }
        setStreamingTurn(null);
        setActiveSession(updated);
        setPendingDeleteChapter(null);
        const nextPageCount = updated.turns.filter(
          (t) => t.role === "stage" && t.beats.length > 0,
        ).length;
        if (wasLatest || nextPageCount <= 1) {
          setViewingPageIndex(null);
        } else {
          const clampedIdx = Math.max(0, Math.min(nextPageCount - 1, prevIdx));
          setViewingPageIndex(clampedIdx >= nextPageCount - 1 ? null : clampedIdx);
        }
        setBeatIndex(0);
        triggerPageFlip("chapter-back", true);
        showNotice(
          mode === "single"
            ? "已仅删该章并自动衔接后续章节"
            : "已删除该章节节点",
        );
      } catch (err) {
        if (opSeq === treeOpSeqRef.current && activeSessionIdRef.current === targetSessionId) {
          showNotice(`删除章节失败：${String(err)}`);
        }
      } finally {
        deletingChapterRef.current = false;
        setDeletingChapter(false);
      }
    },
    [
      activePageIndex,
      activeSession,
      activeSessionIdRef,
      sending,
      sendingRef,
      stopAudioAndLease,
      setStreamingTurn,
      setActiveSession,
      setSessions,
      setViewingPageIndex,
      setBeatIndex,
      triggerPageFlip,
      viewingPageIndex,
      showNotice,
    ],
  );

  const handleBranchTreeSelect = useCallback(
    (nodeId: string, followLatest: boolean) => {
      void handleSelectTreeNode(nodeId, followLatest);
      if (!followLatest) setBacklogOpen(false);
    },
    [handleSelectTreeNode, setBacklogOpen],
  );

  const handleBranchTreeDelete = useCallback(
    (nodeId: string, mode: "single" | "prune" = "prune") => {
      void handleDeleteTreeNode(nodeId, mode);
    },
    [handleDeleteTreeNode],
  );

  return {
    pendingUserPrompt,
    pendingNewPage,
    pendingRollBadge,
    clearPendingRollBadge,
    guidedNote,
    setGuidedNote,
    impersonating,
    editingNodeId,
    setEditingNodeId,
    editUserDraft,
    setEditUserDraft,
    editProseDraft,
    setEditProseDraft,
    savingEdit,
    pendingDeleteChapter,
    setPendingDeleteChapter,
    deletingChapter,
    slashRunningRef,
    activeSendingSessionIdRef,
    recentWidgetSendAtRef,
    resetForSessionSwitch,
    handleStopGeneration,
    runTurnWithSPreset,
    handleSend,
    handleImpersonate,
    handleWidgetSetMessage,
    handleWidgetCreateMessages,
    handleWidgetSendText,
    handleStartEditCurrentPage,
    handleSaveEditCurrentPage,
    handleRegenerateCurrentPage,
    handleContinueCurrentPage,
    handleContinue: handleContinueCurrentPage,
    handleRegenerate: handleRegenerateCurrentPage,
    handleDeleteTurn: handleDeleteTreeNode,
    countNodeDescendants,
    requestDeleteChapter,
    handleSelectTreeNode,
    handleDeleteTreeNode,
    handleBranchTreeSelect,
    handleBranchTreeDelete,
  };
}
