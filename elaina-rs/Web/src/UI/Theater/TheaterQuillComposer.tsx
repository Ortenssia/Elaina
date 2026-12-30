import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { theaterFoley } from "./theaterFoley";
import { useTheaterStreamSnapshot } from "./hooks/theaterStreamStore";
import {
  ChevronDownIcon,
  DiceIcon,
  ImageIcon,
  PencilIcon,
  SparklesIcon,
  XIcon,
} from "./TheaterIcons";

const DRAFT_KEY_PREFIX = "elaina:theater:draft:";
const DRAFT_DEBOUNCE_MS = 250;
const MAX_ATTACHMENTS = 4;
const MAX_ATTACHMENT_BYTES = 6 * 1024 * 1024;
const ALLOWED_IMAGE_MIME = new Set([
  "image/png",
  "image/jpeg",
  "image/webp",
  "image/gif",
]);

interface PendingAttachmentItem {
  id: string;
  dataUrl: string;
  name: string;
  bytes: number;
}

interface ComposerAutocompleteItem {
  key: string;
  label: string;
  syntax: string;
  desc: string;
  insertText: string;
  cursorOffsetFromEnd?: number;
}

const SLASH_COMMAND_ITEMS: readonly ComposerAutocompleteItem[] = [
  { key: "/roll", label: "/roll", syntax: "/roll 1d20+3", desc: "TRPG 掷骰检定（自动注入下轮 @D0）", insertText: "/roll " },
  { key: "/send", label: "/send", syntax: "/send 文本", desc: "以玩家身份发送一段消息", insertText: "/send " },
  { key: "/sendas", label: "/sendas", syntax: "/sendas name=角色 文本", desc: "以指定角色名义发送消息", insertText: "/sendas name=" },
  { key: "/trigger", label: "/trigger", syntax: "/trigger", desc: "触发当前角色继续生成回应", insertText: "/trigger" },
  { key: "/setvar", label: "/setvar", syntax: "/setvar key=变量名 值", desc: "设置当前篇章的会话变量", insertText: "/setvar key=" },
  { key: "/getvar", label: "/getvar", syntax: "/getvar 变量名", desc: "查看会话变量的当前值", insertText: "/getvar " },
  { key: "/addvar", label: "/addvar", syntax: "/addvar key=变量名 1", desc: "对数值型会话变量增减", insertText: "/addvar key=" },
  { key: "/echo", label: "/echo", syntax: "/echo 提示文本", desc: "仅在界面提示而不写入剧情", insertText: "/echo " },
  { key: "/hide", label: "/hide", syntax: "/hide 0", desc: "隐藏指定楼层不送入上下文", insertText: "/hide " },
  { key: "/unhide", label: "/unhide", syntax: "/unhide 0", desc: "恢复显示被隐藏的楼层", insertText: "/unhide " },
  { key: "/sys", label: "/sys", syntax: "/sys 旁白内容", desc: "插入一条系统旁白指令", insertText: "/sys " },
  { key: "/setinput", label: "/setinput", syntax: "/setinput 预填文本", desc: "将文本预填到当前输入框", insertText: "/setinput " },
];

const MACRO_ITEMS: readonly ComposerAutocompleteItem[] = [
  { key: "{{user}}", label: "{{user}}", syntax: "{{user}}", desc: "当前玩家人设名称", insertText: "{{user}}" },
  { key: "{{char}}", label: "{{char}}", syntax: "{{char}}", desc: "当前主演角色名称", insertText: "{{char}}" },
  { key: "{{roll:1d20}}", label: "{{roll:1d20}}", syntax: "{{roll:1d20}}", desc: "行内掷骰宏（发送时求值）", insertText: "{{roll:1d20}}" },
  { key: "{{getvar::}}", label: "{{getvar::}}", syntax: "{{getvar::变量名}}", desc: "读取指定会话变量的值", insertText: "{{getvar::}}", cursorOffsetFromEnd: 2 },
  { key: "{{random::}}", label: "{{random::}}", syntax: "{{random::项A::项B}}", desc: "从多个候选项中随机抽取一项", insertText: "{{random::}}", cursorOffsetFromEnd: 2 },
];

function getDraftStorageKey(sessionId?: string | null): string | null {
  const trimmed = sessionId?.trim();
  return trimmed ? `${DRAFT_KEY_PREFIX}${trimmed}` : null;
}

function readStoredDraft(key: string | null): string {
  if (!key) return "";
  try {
    if (typeof localStorage === "undefined") return "";
    return localStorage.getItem(key) ?? "";
  } catch {
    return "";
  }
}

function writeStoredDraft(key: string | null, value: string): void {
  if (!key) return;
  try {
    if (typeof localStorage === "undefined") return;
    if (value.length === 0) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, value);
    }
  } catch {
    // Ignore storage quota or private-mode failures
  }
}

function estimateDataUrlBytes(dataUrl: string): number {
  const comma = dataUrl.indexOf(",");
  if (comma < 0) return dataUrl.length;
  const b64 = dataUrl.slice(comma + 1);
  return Math.floor((b64.length * 3) / 4);
}

function readFileAsDataUrl(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") resolve(reader.result);
      else reject(new Error("图片读取失败"));
    };
    reader.onerror = () => reject(new Error("图片读取失败"));
    reader.readAsDataURL(file);
  });
}

function loadImageElement(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("图片解码失败"));
    img.src = src;
  });
}

function resolveAllowedImageMime(file: File): string | null {
  const mime = (file.type || "").toLowerCase();
  if (ALLOWED_IMAGE_MIME.has(mime)) return mime;
  const lowerName = (file.name || "").toLowerCase();
  if (lowerName.endsWith(".png")) return "image/png";
  if (lowerName.endsWith(".jpg") || lowerName.endsWith(".jpeg")) return "image/jpeg";
  if (lowerName.endsWith(".webp")) return "image/webp";
  if (lowerName.endsWith(".gif")) return "image/gif";
  return null;
}

async function prepareImageAttachment(
  file: File,
): Promise<{ dataUrl: string; bytes: number } | { error: string }> {
  const mime = resolveAllowedImageMime(file);
  if (!mime) {
    return { error: "仅支持 PNG / JPEG / WebP / GIF 图片" };
  }

  let dataUrl = await readFileAsDataUrl(file);
  // Ensure normalized image MIME prefix if browser omitted file.type
  if (dataUrl.startsWith("data:application/octet-stream;") || dataUrl.startsWith("data:;")) {
    dataUrl = `data:${mime};${dataUrl.slice(dataUrl.indexOf(";") + 1)}`;
  }

  let bytes = estimateDataUrlBytes(dataUrl);

  // Preserve animated GIF frames unless over size limit
  if (mime === "image/gif") {
    if (bytes >= MAX_ATTACHMENT_BYTES) {
      return { error: "GIF 图片超过 6 MiB 体积限制" };
    }
    return { dataUrl, bytes };
  }

  // Downscale very large images or files approaching the 6 MiB ceiling
  try {
    const img = await loadImageElement(dataUrl);
    const maxEdge = Math.max(img.naturalWidth || img.width, img.naturalHeight || img.height);
    const needsResize = maxEdge > 2048 || bytes >= MAX_ATTACHMENT_BYTES * 0.85;
    if (needsResize && maxEdge > 0) {
      const targetEdge = bytes >= MAX_ATTACHMENT_BYTES ? 1600 : 1920;
      const scale = maxEdge > targetEdge ? targetEdge / maxEdge : 1;
      const w = Math.max(1, Math.round((img.naturalWidth || img.width) * scale));
      const h = Math.max(1, Math.round((img.naturalHeight || img.height) * scale));
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d");
      if (ctx) {
        ctx.drawImage(img, 0, 0, w, h);
        const preferredMime = mime === "image/png" && bytes < MAX_ATTACHMENT_BYTES ? "image/png" : "image/jpeg";
        for (const quality of [0.88, 0.76, 0.62]) {
          const candidate =
            preferredMime === "image/png"
              ? canvas.toDataURL("image/png")
              : canvas.toDataURL("image/jpeg", quality);
          const candidateBytes = estimateDataUrlBytes(candidate);
          if (candidateBytes < bytes || bytes >= MAX_ATTACHMENT_BYTES) {
            dataUrl = candidate;
            bytes = candidateBytes;
          }
          if (bytes < MAX_ATTACHMENT_BYTES) break;
        }
      }
    }
  } catch {
    // Keep original dataUrl if canvas decode/resize is unavailable
  }

  if (bytes >= MAX_ATTACHMENT_BYTES) {
    return { error: "图片压缩后仍超过 6 MiB 上限，请换用更小的图片" };
  }
  return { dataUrl, bytes };
}

const TheaterStreamingFooterStatus: React.FC<{
  modernStage: boolean;
  stopping: boolean;
}> = React.memo(({ modernStage, stopping }) => {
  const snap = useTheaterStreamSnapshot();
  const proseChars = snap.displayText.trim().length;
  const thinkChars = snap.thinkingText.trim().length;
  if (stopping) {
    return (
      <span>
        {modernStage
          ? `正在停止……${proseChars > 0 ? `（已收 ${proseChars} 字，等待收尾）` : ""}`
          : `正在收笔中止……${proseChars > 0 ? `（已收 ${proseChars} 字）` : ""}`}
      </span>
    );
  }
  const progress =
    proseChars > 0
      ? ` · 已收 ${proseChars} 字`
      : thinkChars > 0
        ? ` · 推演中 ${thinkChars} 字`
        : "";
  return (
    <span className="inline-flex items-center gap-1.5">
      <span className="h-1.5 w-1.5 rounded-full bg-current opacity-75 animate-pulse" aria-hidden="true" />
      <span>
        {modernStage
          ? `生成中${progress}（Esc 停止 · 长文持续向下流式写入）`
          : `墨迹落纸中${progress}（按 Esc 或点右侧停笔）`}
      </span>
    </span>
  );
});

export interface TheaterQuillComposerProps {
  sessionId?: string | null;
  disabled: boolean;
  sending: boolean;
  stopping?: boolean;
  compact?: boolean;
  cleanModern?: boolean;
  modernStage?: boolean;
  collapsed?: boolean;
  onToggleCollapsed?: () => void;
  placeholder?: string;
  footerLeft?: React.ReactNode;
  restoreDraft?: { id: number; text: string; mode?: "replace_empty" | "replace" | "append" } | null;
  focusNonce?: number;
  pendingRollBadge?: { expr: string; text: string } | null;
  onClearRollBadge?: () => void;
  isViewingHistory?: boolean;
  displayedPageNumber?: number;
  totalPages?: number;
  onReturnToContinuePoint?: () => void;
  sentHistory?: readonly string[];
  onSubmitText: (text: string, attachments?: string[]) => void | Promise<void>;
  onStop?: () => void;
}

/**
 * Isolated Quill Stationery Composer so keystrokes, mirror caret measurement,
 * and quill animation NEVER re-render BackdropStage, MascotCanvas, or manuscript prose.
 */
export const TheaterQuillComposer = React.memo(function TheaterQuillComposer({
  sessionId = null,
  disabled,
  sending,
  stopping,
  compact = false,
  cleanModern = false,
  modernStage = false,
  collapsed = false,
  onToggleCollapsed,
  placeholder,
  footerLeft,
  restoreDraft,
  focusNonce,
  pendingRollBadge = null,
  onClearRollBadge,
  isViewingHistory = false,
  displayedPageNumber = 1,
  totalPages = 1,
  onReturnToContinuePoint,
  sentHistory,
  onSubmitText,
  onStop,
}: TheaterQuillComposerProps) {
  const [inputText, setInputText] = useState<string>(() =>
    readStoredDraft(getDraftStorageKey(sessionId)),
  );
  const [caretIndex, setCaretIndex] = useState<number>(() =>
    readStoredDraft(getDraftStorageKey(sessionId)).length,
  );
  const [inputFocused, setInputFocused] = useState(false);
  const [quillPos, setQuillPos] = useState({ left: 320, top: -24 });
  const [quillScribbling, setQuillScribbling] = useState(false);
  const [sealStamped, setSealStamped] = useState(false);
  const [sheetFlicking, setSheetFlicking] = useState(false);
  const [flickDragDy, setFlickDragDy] = useState(0);

  // Autocomplete & Attachments state
  const [activeSuggestionIdx, setActiveSuggestionIdx] = useState(0);
  const [dismissedAutocompleteSig, setDismissedAutocompleteSig] = useState<string | null>(null);
  const [attachments, setAttachments] = useState<PendingAttachmentItem[]>([]);
  const [attachmentNotice, setAttachmentNotice] = useState<string | null>(null);
  const [isDragOver, setIsDragOver] = useState(false);
  const [localSentHistory, setLocalSentHistory] = useState<string[]>([]);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const caretMarkerRef = useRef<HTMLSpanElement | null>(null);
  const quillTimerRef = useRef<number | null>(null);
  const flickStartYRef = useRef<number | null>(null);
  const lastRestoredDraftIdRef = useRef<number>(0);
  const attachmentNoticeTimerRef = useRef<number | null>(null);

  // Console-style ↑/↓ sent-message history navigation refs (session-scoped)
  const historyIdxRef = useRef<number | null>(null);
  const historyDraftSnapshotRef = useRef<string>("");
  const recalledTextRef = useRef<string | null>(null);

  const resetHistoryBrowse = useCallback(() => {
    historyIdxRef.current = null;
    historyDraftSnapshotRef.current = "";
    recalledTextRef.current = null;
  }, []);

  const mergedSentHistory = useMemo(() => {
    const out: string[] = [];
    const pushDedup = (raw: string | null | undefined) => {
      const trimmed = raw?.trim();
      if (!trimmed) return;
      if (out.length === 0 || out[out.length - 1] !== trimmed) {
        out.push(trimmed);
      }
    };
    if (sentHistory) {
      for (const item of sentHistory) pushDedup(item);
    }
    for (const item of localSentHistory) pushDedup(item);
    return out.length > 200 ? out.slice(-200) : out;
  }, [sentHistory, localSentHistory]);

  // Per-session draft persistence refs (prevents cross-session draft leaks)
  const inputTextRef = useRef<string>(inputText);
  const activeSessionIdRef = useRef<string | null | undefined>(sessionId);
  const draftTimerRef = useRef<number | null>(null);
  const suppressNextDebounceRef = useRef<boolean>(false);

  const showAttachmentNotice = useCallback((msg: string) => {
    setAttachmentNotice(msg);
    if (attachmentNoticeTimerRef.current !== null) {
      window.clearTimeout(attachmentNoticeTimerRef.current);
    }
    attachmentNoticeTimerRef.current = window.setTimeout(() => {
      setAttachmentNotice(null);
      attachmentNoticeTimerRef.current = null;
    }, 3600);
  }, []);

  // Session switch: synchronously flush previous session's draft, load new session's draft, clear attachments
  useEffect(() => {
    if (activeSessionIdRef.current === sessionId) return;
    if (draftTimerRef.current !== null) {
      window.clearTimeout(draftTimerRef.current);
      draftTimerRef.current = null;
    }
    const prevKey = getDraftStorageKey(activeSessionIdRef.current);
    writeStoredDraft(prevKey, inputTextRef.current);

    activeSessionIdRef.current = sessionId;
    const nextDraft = readStoredDraft(getDraftStorageKey(sessionId));
    inputTextRef.current = nextDraft;
    suppressNextDebounceRef.current = true;
    setInputText(nextDraft);
    setCaretIndex(nextDraft.length);
    setAttachments([]);
    setAttachmentNotice(null);
    setDismissedAutocompleteSig(null);
    setLocalSentHistory([]);
    resetHistoryBrowse();
  }, [sessionId, resetHistoryBrowse]);

  // Debounced per-session draft save (~250ms)
  useEffect(() => {
    if (suppressNextDebounceRef.current) {
      suppressNextDebounceRef.current = false;
      return;
    }
    inputTextRef.current = inputText;
    const targetSessionId = sessionId;
    const key = getDraftStorageKey(targetSessionId);
    if (!key) return;
    if (draftTimerRef.current !== null) {
      window.clearTimeout(draftTimerRef.current);
    }
    draftTimerRef.current = window.setTimeout(() => {
      draftTimerRef.current = null;
      if (activeSessionIdRef.current !== targetSessionId) return;
      writeStoredDraft(key, inputTextRef.current);
    }, DRAFT_DEBOUNCE_MS);
    return () => {
      if (draftTimerRef.current !== null) {
        window.clearTimeout(draftTimerRef.current);
        draftTimerRef.current = null;
      }
    };
  }, [inputText, sessionId]);

  // Flush active draft cleanly on unmount
  useEffect(() => {
    return () => {
      if (draftTimerRef.current !== null) {
        window.clearTimeout(draftTimerRef.current);
        draftTimerRef.current = null;
      }
      if (attachmentNoticeTimerRef.current !== null) {
        window.clearTimeout(attachmentNoticeTimerRef.current);
        attachmentNoticeTimerRef.current = null;
      }
      writeStoredDraft(getDraftStorageKey(activeSessionIdRef.current), inputTextRef.current);
    };
  }, []);

  useEffect(() => {
    if (!restoreDraft || restoreDraft.id === lastRestoredDraftIdRef.current) return;
    lastRestoredDraftIdRef.current = restoreDraft.id;
    let nextLength = restoreDraft.text.length;
    setInputText((prev) => {
      let nextVal = prev;
      if (restoreDraft.mode === "replace") {
        nextVal = restoreDraft.text;
      } else if (restoreDraft.mode === "append") {
        nextVal =
          prev.trim().length > 0
            ? `${prev.replace(/\s+$/, "")}\n${restoreDraft.text}`
            : restoreDraft.text;
      } else if (prev.trim().length === 0) {
        nextVal = restoreDraft.text;
      }
      nextLength = nextVal.length;
      inputTextRef.current = nextVal;
      return nextVal;
    });
    setCaretIndex(nextLength);
    setDismissedAutocompleteSig(null);
    resetHistoryBrowse();
    window.setTimeout(() => {
      const ta = textareaRef.current;
      if (!ta) return;
      ta.focus();
      const end = ta.value.length;
      ta.setSelectionRange(end, end);
    }, 0);
  }, [restoreDraft, resetHistoryBrowse]);

  useEffect(() => {
    if (!focusNonce) return;
    const ta = textareaRef.current;
    if (!ta || ta.disabled) return;
    ta.focus();
    const end = ta.value.length;
    ta.setSelectionRange(end, end);
  }, [focusNonce]);

  // Slash command (`/`) and macro (`{{`) autocomplete detection
  const autocomplete = useMemo(() => {
    if (disabled || sending) return null;
    const safeCaret = Math.max(0, Math.min(caretIndex, inputText.length));
    const beforeCaret = inputText.slice(0, safeCaret);

    const macroMatch = beforeCaret.match(/\{\{([a-zA-Z0-9_:-]*)$/);
    if (macroMatch) {
      const q = macroMatch[1].toLowerCase();
      const items = MACRO_ITEMS.filter(
        (it) =>
          it.label.toLowerCase().includes(q) ||
          it.syntax.toLowerCase().includes(q) ||
          it.desc.toLowerCase().includes(q),
      );
      if (items.length === 0) return null;
      if (items.length === 1 && items[0].insertText === macroMatch[0]) return null;
      const replaceStart = safeCaret - macroMatch[0].length;
      const sig = `macro:${replaceStart}:${beforeCaret}`;
      if (dismissedAutocompleteSig === sig) return null;
      return {
        mode: "macro" as const,
        replaceStart,
        replaceEnd: safeCaret,
        sig,
        items,
      };
    }

    const slashMatch = beforeCaret.match(/^\/([a-zA-Z0-9_-]*)$/);
    if (slashMatch) {
      const q = slashMatch[1].toLowerCase();
      const items = SLASH_COMMAND_ITEMS.filter(
        (it) => it.label.slice(1).toLowerCase().includes(q) || it.desc.toLowerCase().includes(q),
      );
      if (items.length === 0) return null;
      if (items.length === 1 && items[0].insertText === beforeCaret) return null;
      const sig = `slash:0:${beforeCaret}`;
      if (dismissedAutocompleteSig === sig) return null;
      return {
        mode: "slash" as const,
        replaceStart: 0,
        replaceEnd: safeCaret,
        sig,
        items,
      };
    }

    return null;
  }, [inputText, caretIndex, disabled, sending, dismissedAutocompleteSig]);

  useEffect(() => {
    setActiveSuggestionIdx(0);
  }, [autocomplete?.sig]);

  const applyAutocompleteItem = useCallback(
    (item: ComposerAutocompleteItem) => {
      if (!autocomplete) return;
      const nextVal =
        inputText.slice(0, autocomplete.replaceStart) +
        item.insertText +
        inputText.slice(autocomplete.replaceEnd);
      const nextCaret =
        autocomplete.replaceStart + item.insertText.length - (item.cursorOffsetFromEnd ?? 0);
      inputTextRef.current = nextVal;
      setInputText(nextVal);
      setCaretIndex(nextCaret);
      setDismissedAutocompleteSig(null);
      theaterFoley.playClick("soft");
      window.setTimeout(() => {
        const ta = textareaRef.current;
        if (!ta) return;
        ta.focus();
        ta.setSelectionRange(nextCaret, nextCaret);
      }, 0);
    },
    [autocomplete, inputText],
  );

  // Quick-wrap formatting helper (*动作描写*, “台词”, （OOC：）)
  const applyQuickWrap = useCallback(
    (kind: "action" | "dialogue" | "ooc") => {
      if (disabled || sending) return;
      const ta = textareaRef.current;
      const start = ta ? ta.selectionStart ?? caretIndex : caretIndex;
      const end = ta ? ta.selectionEnd ?? caretIndex : caretIndex;
      const selected = inputText.slice(start, end);

      const spec =
        kind === "action"
          ? { prefix: "*", suffix: "*", placeholder: "动作描写" }
          : kind === "dialogue"
            ? { prefix: "“", suffix: "”", placeholder: "台词" }
            : { prefix: "（OOC：", suffix: "）", placeholder: "" };

      const inner = selected.length > 0 ? selected : spec.placeholder;
      const wrapped = `${spec.prefix}${inner}${spec.suffix}`;
      const nextVal = inputText.slice(0, start) + wrapped + inputText.slice(end);
      inputTextRef.current = nextVal;
      setInputText(nextVal);
      setDismissedAutocompleteSig(null);
      theaterFoley.playClick("soft");

      const selStart =
        selected.length > 0 ? start + wrapped.length : start + spec.prefix.length;
      const selEnd =
        selected.length > 0
          ? start + wrapped.length
          : start + spec.prefix.length + inner.length;
      setCaretIndex(selEnd);
      window.setTimeout(() => {
        const el = textareaRef.current;
        if (!el) return;
        el.focus();
        el.setSelectionRange(selStart, selEnd);
      }, 0);
    },
    [disabled, sending, caretIndex, inputText],
  );

  // Multimodal image attachment intake (paste / drop / file picker)
  const addImageFiles = useCallback(
    async (rawFiles: File[]) => {
      if (disabled || sending || rawFiles.length === 0) return;
      const imageCandidates = rawFiles.filter(
        (f) => f.type.startsWith("image/") || resolveAllowedImageMime(f) !== null,
      );
      if (imageCandidates.length === 0) return;

      const remainingSlots = MAX_ATTACHMENTS - attachments.length;
      if (remainingSlots <= 0) {
        showAttachmentNotice(`最多可附加 ${MAX_ATTACHMENTS} 张图片`);
        return;
      }

      const slice = imageCandidates.slice(0, remainingSlots);
      if (imageCandidates.length > remainingSlots) {
        showAttachmentNotice(`最多附加 ${MAX_ATTACHMENTS} 张图片，已截取前 ${remainingSlots} 张`);
      }

      const added: PendingAttachmentItem[] = [];
      let lastErr: string | null = null;
      for (const file of slice) {
        const res = await prepareImageAttachment(file);
        if ("error" in res) {
          lastErr = res.error;
        } else {
          added.push({
            id: `att_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
            dataUrl: res.dataUrl,
            name: file.name || "粘贴图片",
            bytes: res.bytes,
          });
        }
      }

      if (added.length > 0) {
        setAttachments((prev) => [...prev, ...added].slice(0, MAX_ATTACHMENTS));
        theaterFoley.playClick("soft");
      }
      if (lastErr) {
        showAttachmentNotice(lastErr);
      }
    },
    [disabled, sending, attachments.length, showAttachmentNotice],
  );

  const removeAttachment = useCallback((id: string) => {
    setAttachments((prev) => prev.filter((item) => item.id !== id));
    theaterFoley.playClick("soft");
  }, []);

  const syncQuillToCaret = useCallback(
    (animateScribble: boolean) => {
      if (modernStage) return;
      const marker = caretMarkerRef.current;
      const ta = textareaRef.current;
      if (!marker || !ta) return;

      const nibOffsetX = 6;
      const nibOffsetY = 43;
      const scrollTop = ta.scrollTop || 0;
      const maxX = Math.max(24, ta.clientWidth - 28);
      const maxY = Math.max(20, ta.clientHeight - 6);

      // When unfocused & empty, rest the quill calmly on the right margin away from the left placeholder.
      const isEmptyIdle = !inputFocused && ta.value.length === 0;
      const rawX = isEmptyIdle
        ? Math.max(88, ta.clientWidth - 46)
        : Math.min(maxX, Math.max(4, marker.offsetLeft));
      const rawBaselineY = isEmptyIdle
        ? 24
        : Math.min(maxY, Math.max(18, marker.offsetTop - scrollTop + 19));

      setQuillPos({
        left: Math.round(rawX - nibOffsetX),
        top: Math.round(rawBaselineY - nibOffsetY),
      });

      if (animateScribble) {
        setQuillScribbling(true);
        if (quillTimerRef.current !== null) {
          window.clearTimeout(quillTimerRef.current);
        }
        quillTimerRef.current = window.setTimeout(() => {
          setQuillScribbling(false);
          quillTimerRef.current = null;
        }, 125);
      }
    },
    [inputFocused, modernStage],
  );

  // Resize textarea height strictly when user edits text (never on parent streaming ticks!)
  useLayoutEffect(() => {
    const ta = textareaRef.current;
    if (!ta) return;
    ta.style.height = "auto";
    const minH = compact ? 26 : 34;
    const maxH = compact ? 68 : 82;
    ta.style.height = `${Math.min(maxH, Math.max(minH, ta.scrollHeight))}px`;
  }, [inputText, compact]);

  useLayoutEffect(() => {
    if (modernStage) return;
    syncQuillToCaret(false);
  }, [inputText, caretIndex, inputFocused, modernStage, syncQuillToCaret]);

  useEffect(() => {
    if (modernStage) return;
    const onResize = () => syncQuillToCaret(false);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      if (quillTimerRef.current !== null) window.clearTimeout(quillTimerRef.current);
    };
  }, [modernStage, syncQuillToCaret]);

  const canSubmit = !disabled && !sending && (inputText.trim().length > 0 || attachments.length > 0);

  const commit = useCallback(
    (viaFlick: boolean) => {
      if (disabled || sending) return;
      const content = inputText.trim();
      const outgoingAttachments = attachments.map((a) => a.dataUrl);
      if (!content && outgoingAttachments.length === 0) return;

      if (modernStage) {
        theaterFoley.playClick("soft");
      } else {
        theaterFoley.playWaxSeal();
        setSealStamped(true);
        if (viaFlick) setSheetFlicking(true);
        window.setTimeout(() => {
          setSealStamped(false);
          setSheetFlicking(false);
        }, 360);
      }

      if (draftTimerRef.current !== null) {
        window.clearTimeout(draftTimerRef.current);
        draftTimerRef.current = null;
      }
      writeStoredDraft(getDraftStorageKey(sessionId), "");
      if (content) {
        setLocalSentHistory((prev) => {
          if (prev.length > 0 && prev[prev.length - 1] === content) return prev;
          const next = [...prev, content];
          return next.length > 100 ? next.slice(-100) : next;
        });
      }
      resetHistoryBrowse();
      inputTextRef.current = "";
      setInputText("");
      setCaretIndex(0);
      setAttachments([]);
      setAttachmentNotice(null);
      setDismissedAutocompleteSig(null);

      void onSubmitText(content, outgoingAttachments.length > 0 ? outgoingAttachments : undefined);
    },
    [disabled, sending, inputText, attachments, modernStage, sessionId, onSubmitText, resetHistoryBrowse],
  );

  const quillRotation = quillScribbling
    ? -10
    : !inputFocused && inputText.length === 0
      ? 28
      : !inputFocused
        ? 14
        : 0;
  const quillLift = quillScribbling ? -2 : 0;

  if (collapsed && !sending) {
    return (
      <div
        className={
          modernStage
            ? "relative z-20 flex items-center justify-between gap-2 rounded-[10px] border px-2.5 py-1 font-sans text-[12.5px]"
            : "relative z-20 flex items-center justify-between gap-2 rounded-[8px] border border-[#C5A265]/42 bg-[#F8F1E3]/92 px-2.5 py-1 font-sans text-[12.5px] text-[#6B5742]"
        }
        style={
          modernStage
            ? {
                borderColor: "var(--card-border, rgba(148, 163, 184, 0.30))",
                backgroundColor: "var(--card-tint, rgba(107, 114, 128, 0.05))",
              }
            : undefined
        }
      >
        <div className="flex min-w-0 flex-1 items-center gap-2">
          {footerLeft}
        </div>
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            onToggleCollapsed?.();
          }}
          className={
            modernStage
              ? "theater-modern-pill shrink-0"
              : "shrink-0 inline-flex items-center gap-1.5 rounded-md border border-[#C5A265]/50 bg-[#FFFBF2] px-2.5 py-1 text-[12px] font-medium text-[#6B3B28] hover:border-[#9E3B49] hover:text-[#8E2A38] cursor-pointer"
          }
          title={modernStage ? "展开底部输入框（快捷键 / 或 I）" : "展开底部书写框（快捷键 / 或 I）"}
        >
          <PencilIcon className="h-3.5 w-3.5 shrink-0" />
          <span>{modernStage ? "展开输入" : "展开书写栏"}</span>
          <ChevronDownIcon className="h-3.5 w-3.5 shrink-0 rotate-180 opacity-80" />
        </button>
      </div>
    );
  }

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        commit(false);
      }}
      onDragOver={(e) => {
        if (disabled || sending) return;
        if (Array.from(e.dataTransfer.types).includes("Files")) {
          e.preventDefault();
          if (!isDragOver) setIsDragOver(true);
        }
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
          setIsDragOver(false);
        }
      }}
      onDrop={(e) => {
        setIsDragOver(false);
        if (disabled || sending) return;
        const files = Array.from(e.dataTransfer.files ?? []);
        if (files.some((f) => f.type.startsWith("image/") || resolveAllowedImageMime(f) !== null)) {
          e.preventDefault();
          void addImageFiles(files);
        }
      }}
      className={`theater-quill-desk relative z-20 ${compact ? "is-compact" : "mt-0.5"} ${cleanModern || modernStage ? "is-clean-modern" : ""} ${sheetFlicking ? "flicking-away" : ""}`}
      style={
        !modernStage && flickDragDy < 0
          ? { transform: `translateY(${Math.max(flickDragDy * 0.62, -46)}px) rotate(-0.4deg)` }
          : undefined
      }
    >
      {/* Hidden image file picker */}
      <input
        ref={fileInputRef}
        type="file"
        accept="image/png,image/jpeg,image/webp,image/gif"
        multiple
        className="hidden"
        onChange={(e) => {
          const files = Array.from(e.target.files ?? []);
          e.target.value = "";
          if (files.length > 0) {
            void addImageFiles(files);
          }
        }}
      />

      {/* Slash Command / Macro Autocomplete Popover */}
      {autocomplete && autocomplete.items.length > 0 && (
        <div
          role="listbox"
          aria-label={autocomplete.mode === "slash" ? "斜杠指令补全" : "常用宏补全"}
          className={
            modernStage
              ? "theater-subpanel absolute bottom-full left-0 z-50 mb-1.5 max-h-[248px] w-[380px] max-w-[92vw] overflow-y-auto rounded-[11px] border p-1.5 font-sans shadow-xl"
              : "grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-1.5 max-h-[248px] w-[380px] max-w-[92vw] overflow-y-auto p-1.5 font-sans text-[#2F2418]"
          }
        >
          <div className="mb-1 flex items-center justify-between px-2 py-1 text-[11.5px] opacity-75">
            <span className="inline-flex items-center gap-1">
              <SparklesIcon className="h-3.5 w-3.5 shrink-0" />
              <span>
                {autocomplete.mode === "slash"
                  ? "斜杠指令（↑/↓ 选择 · Tab/Enter 补全）"
                  : "常用宏变量（↑/↓ 选择 · Tab/Enter 补全）"}
              </span>
            </span>
            <span>Esc 关闭</span>
          </div>
          <div className="flex flex-col gap-0.5">
            {autocomplete.items.map((item, idx) => {
              const isActive = idx === activeSuggestionIdx;
              return (
                <button
                  key={item.key}
                  type="button"
                  role="option"
                  aria-selected={isActive}
                  onMouseEnter={() => setActiveSuggestionIdx(idx)}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    applyAutocompleteItem(item);
                  }}
                  className={`flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-left text-[12.5px] transition-colors cursor-pointer ${
                    modernStage
                      ? isActive
                        ? "bg-current/[0.10] font-medium"
                        : "hover:bg-current/[0.06]"
                      : isActive
                        ? "bg-[#EFE1C3] text-[#3B2216] font-medium"
                        : "text-[#4D3B28] hover:bg-[#F4EAD4]"
                  }`}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span
                        className={`font-mono text-[12.5px] font-semibold ${
                          modernStage
                            ? "text-[var(--card-accent-ink,#F3DFB8)]"
                            : "text-[#8E2A38]"
                        }`}
                      >
                        {item.label}
                      </span>
                      <span className="truncate font-mono text-[11.5px] opacity-70">
                        {item.syntax}
                      </span>
                    </div>
                    <div className="truncate text-[12px] opacity-80">{item.desc}</div>
                  </div>
                </button>
              );
            })}
          </div>
        </div>
      )}

      {/* TRPG /roll Pending @D0 Parchment Badge */}
      {pendingRollBadge && (
        <div
          className={
            modernStage
              ? "mb-1.5 flex items-center justify-between gap-2 rounded-[9px] border px-3 py-1.5 font-sans text-[12.5px]"
              : "mb-1.5 flex items-center justify-between gap-2 rounded-[8px] border border-[#C5A265]/75 bg-[#FBF3E1]/95 px-3 py-1.5 font-sans text-[12.5px] text-[#4A331E] shadow-[0_2px_8px_rgba(74,51,30,0.10)]"
          }
          style={
            modernStage
              ? {
                  borderColor: "var(--card-border, rgba(148, 163, 184, 0.35))",
                  backgroundColor: "var(--card-tint, rgba(148, 163, 184, 0.10))",
                }
              : undefined
          }
        >
          <div className="flex min-w-0 items-center gap-2">
            <DiceIcon className="h-4 w-4 shrink-0 opacity-85" />
            <span
              className={
                modernStage
                  ? "shrink-0 rounded border border-current/25 bg-current/[0.08] px-1.5 py-0.5 font-mono text-[12px] font-semibold"
                  : "shrink-0 rounded border border-[#B08A4E]/55 bg-[#F4E6C8]/85 px-1.5 py-0.5 font-mono text-[12px] font-semibold text-[#7A2A34]"
              }
            >
              {pendingRollBadge.expr}
            </span>
            <span className="truncate font-serif">{pendingRollBadge.text}</span>
            <span
              className={`hidden shrink-0 rounded-full border px-2 py-0.5 text-[11.5px] opacity-80 sm:inline ${
                modernStage ? "border-current/25" : "border-[#B08A4E]/45"
              }`}
            >
              下轮 @D0 注入
            </span>
          </div>
          {onClearRollBadge && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onClearRollBadge();
              }}
              aria-label="清除待注入掷骰结果"
              title="移除本次掷骰检定（不再注入下轮 @D0）"
              className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-md opacity-70 hover:bg-current/[0.08] hover:opacity-100 cursor-pointer"
            >
              <XIcon className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      )}

      <div
        className={`theater-deckle-shell ${isDragOver ? "ring-2 ring-[#9E3B49]/70 ring-offset-1" : ""}`}
        onPointerDown={(e) => {
          if (modernStage || (e.target as HTMLElement).closest("textarea, button, input")) return;
          flickStartYRef.current = e.clientY;
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (modernStage || flickStartYRef.current === null) return;
          const dy = e.clientY - flickStartYRef.current;
          if (dy < 0) setFlickDragDy(dy);
        }}
        onPointerUp={(e) => {
          if (modernStage || flickStartYRef.current === null) return;
          const dy = e.clientY - flickStartYRef.current;
          flickStartYRef.current = null;
          setFlickDragDy(0);
          if (dy < -32 && (inputText.trim() || attachments.length > 0)) {
            commit(true);
          }
        }}
        onPointerCancel={() => {
          flickStartYRef.current = null;
          setFlickDragDy(0);
        }}
      >
        {!modernStage && <div aria-hidden="true" className="theater-deckle-bg" />}

        {/* History-Mode Draft-Fork Guard: prevents accidental history forks without clearing draft */}
        {isViewingHistory &&
          !sending &&
          (inputText.trim().length > 0 || attachments.length > 0) && (
            <div
              data-testid="composer-history-fork-guard"
              className={`relative z-[2] mb-1.5 flex flex-wrap items-center justify-between gap-2 rounded-md border px-2.5 py-1 font-sans text-[12px] leading-snug ${
                modernStage
                  ? "border-amber-500/35 bg-amber-500/10 text-current"
                  : "border-[#C58E44]/60 bg-[#FBF0D9]/95 text-[#6E481B]"
              }`}
            >
              <span className="truncate">
                回看第 {displayedPageNumber} 幕中 · 直接发送将从此分岔
              </span>
              {onReturnToContinuePoint && (
                <button
                  type="button"
                  data-testid="composer-return-continue-btn"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onReturnToContinuePoint();
                  }}
                  className={`shrink-0 rounded-full border px-2.5 py-0.5 text-[11.5px] font-medium transition-colors cursor-pointer ${
                    modernStage
                      ? "border-amber-500/50 bg-amber-500/18 hover:bg-amber-500/28"
                      : "border-[#9E3B49]/45 bg-[#9E3B49]/10 text-[#7A2A34] hover:bg-[#9E3B49]/18"
                  }`}
                >
                  返回第 {totalPages} 幕发送
                </button>
              )}
            </div>
          )}

        {/* Multimodal Attachment Thumbnail Strip */}
        {(attachments.length > 0 || attachmentNotice) && (
          <div className="relative z-[2] mb-1.5 flex flex-wrap items-center gap-1.5">
            {attachments.map((att, idx) => (
              <div
                key={att.id}
                className="group relative h-11 w-11 shrink-0 overflow-hidden rounded-md border border-[#C5A265]/65 bg-[#F4EAD4]"
                title={`${att.name} (${Math.max(1, Math.round(att.bytes / 1024))} KB)`}
              >
                <img
                  src={att.dataUrl}
                  alt={`附图 ${idx + 1}: ${att.name}`}
                  className="h-full w-full object-cover"
                />
                <button
                  type="button"
                  onClick={() => removeAttachment(att.id)}
                  aria-label={`移除附图 ${idx + 1}`}
                  title="移除此图片"
                  className="absolute top-0.5 right-0.5 flex h-5 w-5 items-center justify-center rounded-full bg-black/75 text-white opacity-90 hover:bg-[#9E3B49] hover:opacity-100 cursor-pointer"
                >
                  <XIcon className="h-3 w-3" />
                </button>
              </div>
            ))}
            {attachmentNotice && (
              <span className="font-sans text-[12px] text-[#9E3B49]">{attachmentNotice}</span>
            )}
          </div>
        )}

        <div className="theater-writing-zone">
          {!modernStage && (
            <>
              <div aria-hidden="true" className="theater-caret-mirror">
                {inputText.slice(0, caretIndex)}
                <span ref={caretMarkerRef}>{"\u200b"}</span>
              </div>

              <svg
                aria-hidden="true"
                viewBox="0 0 80 80"
                fill="none"
                className="theater-floating-quill"
                style={{
                  opacity: !inputFocused && inputText.length === 0 ? 0.56 : 1,
                  transform: `translate3d(${quillPos.left}px, ${quillPos.top + quillLift}px, 0) rotate(${quillRotation}deg)`,
                }}
              >
                <path d="M10 72 L24 54" stroke="#4A3728" strokeWidth="2.3" strokeLinecap="round" />
                <path d="M10 72 L15 65 L18 68 Z" fill="#2B1D14" />
                <path
                  d="M22 57 C 26 34, 46 14, 72 6 C 66 26, 49 48, 22 57 Z"
                  fill="#FBF8F1"
                  stroke="#9C8D7C"
                  strokeWidth="1.2"
                />
                <path d="M20 59 Q 45 33, 70 8" stroke="#C5A265" strokeWidth="1.25" />
              </svg>
            </>
          )}

          <textarea
            ref={textareaRef}
            rows={1}
            value={inputText}
            disabled={disabled || sending}
            onFocus={(e) => {
              setInputFocused(true);
              setCaretIndex(e.currentTarget.selectionStart ?? e.currentTarget.value.length);
              if (!modernStage) theaterFoley.playQuillTouch();
            }}
            onBlur={() => setInputFocused(false)}
            onScroll={() => {
              if (!modernStage) syncQuillToCaret(false);
            }}
            onPaste={(e) => {
              const items = Array.from(e.clipboardData?.items ?? []);
              const imageFiles: File[] = [];
              for (const item of items) {
                if (item.kind === "file" && item.type.startsWith("image/")) {
                  const file = item.getAsFile();
                  if (file) imageFiles.push(file);
                }
              }
              if (imageFiles.length > 0) {
                const plainText = e.clipboardData?.getData("text/plain") ?? "";
                if (!plainText) {
                  e.preventDefault();
                }
                void addImageFiles(imageFiles);
              }
            }}
            onChange={(e) => {
              const nextVal = e.target.value;
              const nextCaret = e.target.selectionStart ?? nextVal.length;
              resetHistoryBrowse();
              inputTextRef.current = nextVal;
              setInputText(nextVal);
              setCaretIndex(nextCaret);
              setDismissedAutocompleteSig(null);
              if (!modernStage) {
                theaterFoley.playQuillScratch();
                requestAnimationFrame(() => syncQuillToCaret(true));
              }
            }}
            onSelect={(e) => {
              setCaretIndex(e.currentTarget.selectionStart ?? e.currentTarget.value.length);
            }}
            onKeyDown={(e) => {
              // Guard CJK IME composition (both native isComposing and legacy keyCode 229)
              if (e.nativeEvent.isComposing || e.keyCode === 229) {
                return;
              }
              // Autocomplete navigation when open
              if (autocomplete && autocomplete.items.length > 0) {
                if (e.key === "ArrowDown") {
                  e.preventDefault();
                  setActiveSuggestionIdx((idx) => (idx + 1) % autocomplete.items.length);
                  return;
                }
                if (e.key === "ArrowUp") {
                  e.preventDefault();
                  setActiveSuggestionIdx(
                    (idx) => (idx - 1 + autocomplete.items.length) % autocomplete.items.length,
                  );
                  return;
                }
                if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) {
                  const chosen =
                    autocomplete.items[activeSuggestionIdx] ?? autocomplete.items[0];
                  const matchedSpan = inputText.slice(
                    autocomplete.replaceStart,
                    autocomplete.replaceEnd,
                  );
                  if (e.key === "Enter" && chosen && chosen.insertText === matchedSpan) {
                    // Already matches the exact command/macro text; fall through to submit.
                  } else {
                    e.preventDefault();
                    if (chosen) applyAutocompleteItem(chosen);
                    return;
                  }
                }
                if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  setDismissedAutocompleteSig(autocomplete.sig);
                  return;
                }
              }

              // Console-style ↑/↓ sent-message history navigation (caret-safe, draft-preserving)
              if (
                !e.altKey &&
                !e.ctrlKey &&
                !e.metaKey &&
                !e.shiftKey &&
                (e.key === "ArrowUp" || e.key === "ArrowDown")
              ) {
                const ta = e.currentTarget;
                const selStart = ta.selectionStart ?? inputText.length;
                const selEnd = ta.selectionEnd ?? inputText.length;
                const isCollapsed = selStart === selEnd;

                if (e.key === "ArrowUp" && mergedSentHistory.length > 0 && isCollapsed) {
                  const canRecallPrev =
                    inputText.length === 0 ||
                    !inputText.slice(0, selStart).includes("\n") ||
                    (historyIdxRef.current !== null &&
                      inputText === recalledTextRef.current &&
                      selStart === inputText.length);
                  if (canRecallPrev) {
                    e.preventDefault();
                    let nextIdx: number;
                    if (historyIdxRef.current === null) {
                      historyDraftSnapshotRef.current = inputText;
                      nextIdx = mergedSentHistory.length - 1;
                    } else {
                      const clamped = Math.min(historyIdxRef.current, mergedSentHistory.length - 1);
                      nextIdx = Math.max(0, clamped - 1);
                    }
                    const nextVal = mergedSentHistory[nextIdx] ?? "";
                    historyIdxRef.current = nextIdx;
                    recalledTextRef.current = nextVal;
                    inputTextRef.current = nextVal;
                    setInputText(nextVal);
                    setCaretIndex(nextVal.length);
                    setDismissedAutocompleteSig(null);
                    requestAnimationFrame(() => {
                      const el = textareaRef.current;
                      if (!el) return;
                      const end = el.value.length;
                      el.setSelectionRange(end, end);
                      setCaretIndex(end);
                      if (!modernStage) syncQuillToCaret(false);
                    });
                    return;
                  }
                } else if (
                  e.key === "ArrowDown" &&
                  historyIdxRef.current !== null &&
                  isCollapsed
                ) {
                  const canStepNext =
                    !inputText.slice(selEnd).includes("\n") ||
                    inputText === recalledTextRef.current;
                  if (canStepNext) {
                    e.preventDefault();
                    const curIdx = historyIdxRef.current;
                    let nextVal: string;
                    if (curIdx < mergedSentHistory.length - 1) {
                      const nextIdx = curIdx + 1;
                      nextVal = mergedSentHistory[nextIdx] ?? "";
                      historyIdxRef.current = nextIdx;
                      recalledTextRef.current = nextVal;
                    } else {
                      nextVal = historyDraftSnapshotRef.current;
                      resetHistoryBrowse();
                    }
                    inputTextRef.current = nextVal;
                    setInputText(nextVal);
                    setCaretIndex(nextVal.length);
                    setDismissedAutocompleteSig(null);
                    requestAnimationFrame(() => {
                      const el = textareaRef.current;
                      if (!el) return;
                      const end = el.value.length;
                      el.setSelectionRange(end, end);
                      setCaretIndex(end);
                      if (!modernStage) syncQuillToCaret(false);
                    });
                    return;
                  }
                }
              }

              // Quick-wrap shortcuts: Alt+1 (*动作*), Alt+2 (“台词”), Alt+3 (（OOC：）)
              if (e.altKey && !e.ctrlKey && !e.metaKey) {
                if (e.key === "1") {
                  e.preventDefault();
                  applyQuickWrap("action");
                  return;
                }
                if (e.key === "2") {
                  e.preventDefault();
                  applyQuickWrap("dialogue");
                  return;
                }
                if (e.key === "3") {
                  e.preventDefault();
                  applyQuickWrap("ooc");
                  return;
                }
              }

              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                commit(false);
              } else if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                if (sending && onStop) {
                  onStop();
                } else {
                  e.currentTarget.blur();
                }
              }
            }}
            placeholder={
              placeholder ||
              (modernStage
                ? "输入对话、行动，或以 / 唤出指令（支持粘贴/拖拽附图）……"
                : "蘸墨写下你的话语或行动（支持 / 指令、{{ 宏与贴图）……")
            }
            className="theater-stationery-textarea"
          />
        </div>

        <div
          className={`relative z-[1] mt-0.5 flex flex-wrap items-center justify-between gap-x-2 gap-y-1 border-t pt-1 ${
            modernStage ? "" : "border-[#C5A265]/22"
          }`}
          style={
            modernStage
              ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.22))" }
              : undefined
          }
        >
          <div
            className={`flex min-w-0 flex-1 items-center gap-2 font-sans text-[12.5px] leading-tight ${
              modernStage ? "" : "text-[#8A7662]"
            }`}
          >
            {sending ? (
              <TheaterStreamingFooterStatus
                modernStage={modernStage}
                stopping={Boolean(stopping)}
              />
            ) : (
              footerLeft
            )}
          </div>

          <div className="ml-auto flex shrink-0 items-center gap-1">
            {!sending && (
              <div className="hidden items-center gap-0.5 sm:flex">
                <button
                  type="button"
                  disabled={disabled}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => applyQuickWrap("action")}
                  title="包裹为动作描写 *动作*（快捷键 Alt+1）"
                  className={
                    modernStage
                      ? "rounded-md px-1.5 py-0.5 font-sans text-[12px] opacity-75 hover:bg-current/[0.06] hover:opacity-100 disabled:opacity-35 cursor-pointer"
                      : "rounded-md px-1.5 py-0.5 font-sans text-[12px] text-[#6E5A42] hover:bg-[#EDE1C8]/80 hover:text-[#4D3B26] disabled:opacity-35 cursor-pointer"
                  }
                >
                  *动作*
                </button>
                <button
                  type="button"
                  disabled={disabled}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => applyQuickWrap("dialogue")}
                  title="包裹为角色台词 “台词”（快捷键 Alt+2）"
                  className={
                    modernStage
                      ? "rounded-md px-1.5 py-0.5 font-sans text-[12px] opacity-75 hover:bg-current/[0.06] hover:opacity-100 disabled:opacity-35 cursor-pointer"
                      : "rounded-md px-1.5 py-0.5 font-sans text-[12px] text-[#6E5A42] hover:bg-[#EDE1C8]/80 hover:text-[#4D3B26] disabled:opacity-35 cursor-pointer"
                  }
                >
                  “台词”
                </button>
                <button
                  type="button"
                  disabled={disabled}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => applyQuickWrap("ooc")}
                  title="包裹为场外注释 （OOC：）（快捷键 Alt+3）"
                  className={
                    modernStage
                      ? "rounded-md px-1.5 py-0.5 font-sans text-[12px] opacity-75 hover:bg-current/[0.06] hover:opacity-100 disabled:opacity-35 cursor-pointer"
                      : "rounded-md px-1.5 py-0.5 font-sans text-[12px] text-[#6E5A42] hover:bg-[#EDE1C8]/80 hover:text-[#4D3B26] disabled:opacity-35 cursor-pointer"
                  }
                >
                  OOC
                </button>
              </div>
            )}
            {!sending && (
              <button
                type="button"
                disabled={disabled || attachments.length >= MAX_ATTACHMENTS}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  fileInputRef.current?.click();
                }}
                aria-label="添加多模态图片附件"
                title={`添加图片附件（最多 ${MAX_ATTACHMENTS} 张，支持 Ctrl+V 粘贴或拖拽，单张 < 6 MiB）`}
                className={
                  modernStage
                    ? "inline-flex items-center gap-1 rounded-md px-1.5 py-1 font-sans text-[12px] opacity-80 hover:bg-current/[0.06] hover:opacity-100 disabled:opacity-35 cursor-pointer"
                    : "inline-flex items-center gap-1 rounded-md px-1.5 py-1 font-sans text-[12px] text-[#6E5A42] hover:bg-[#EDE1C8]/80 hover:text-[#4D3B26] disabled:opacity-35 cursor-pointer"
                }
              >
                <ImageIcon className="h-4 w-4" />
                {attachments.length > 0 && (
                  <span className="font-mono text-[11.5px] font-semibold text-[#9E3B49]">
                    {attachments.length}
                  </span>
                )}
              </button>
            )}
            {onToggleCollapsed && !sending && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onToggleCollapsed();
                }}
                className={
                  modernStage
                    ? "inline-flex items-center gap-0.5 rounded-md px-2 py-0.5 font-sans text-[12.5px] leading-tight opacity-80 hover:bg-current/[0.06] hover:opacity-100 cursor-pointer"
                    : "inline-flex items-center gap-0.5 rounded-md px-2 py-0.5 font-sans text-[12.5px] leading-tight text-[#6E5A42] hover:bg-[#EDE1C8]/80 hover:text-[#4D3B26] cursor-pointer"
                }
                title="收起底部输入栏，释放更多浏览空间"
              >
                <span>收起</span>
                <ChevronDownIcon className="h-3.5 w-3.5 opacity-80" />
              </button>
            )}
            {sending ? (
              <button
                type="button"
                disabled={Boolean(stopping)}
                onClick={() => onStop?.()}
                className={
                  modernStage
                    ? "theater-modern-stop-btn shrink-0"
                    : "theater-wax-seal is-stop shrink-0"
                }
                title={modernStage ? "停止当前生成 (Esc)" : "停笔中止当前生成 (Esc)"}
              >
                <span>
                  {modernStage
                    ? stopping
                      ? "停止中…"
                      : "停止"
                    : stopping
                      ? "收笔中…"
                      : "停笔中止"}
                </span>
                {!modernStage && (
                  <svg width="22" height="22" viewBox="0 0 40 40" fill="none" aria-hidden="true">
                    <path
                      d="M20 3 C25 2, 30 5, 34 9 C38 14, 38 20, 36 26 C34 32, 28 37, 21 37 C14 38, 7 34, 4 27 C2 20, 4 12, 9 7 C13 3, 16 4, 20 3 Z"
                      fill="#8B2B39"
                      stroke="#5A1520"
                      strokeWidth="1.5"
                    />
                    <circle
                      cx="20"
                      cy="20"
                      r="11.5"
                      fill="none"
                      stroke="#F0D79E"
                      strokeWidth="1"
                      opacity="0.9"
                    />
                    <rect x="14.5" y="14.5" width="11" height="11" rx="2" fill="#FBF2DD" />
                  </svg>
                )}
              </button>
            ) : (
              <button
                type="submit"
                disabled={!canSubmit}
                className={
                  modernStage
                    ? "theater-modern-send-btn shrink-0"
                    : `theater-wax-seal shrink-0 ${sealStamped ? "stamped" : ""}`
                }
                title={modernStage ? "发送 (Enter)" : "落墨封缄 (Enter)"}
              >
                <span>{modernStage ? "发送" : "落墨封缄"}</span>
                {!modernStage && (
                  <svg width="22" height="22" viewBox="0 0 40 40" fill="none" aria-hidden="true">
                    <path
                      d="M20 3 C25 2, 30 5, 34 9 C38 14, 38 20, 36 26 C34 32, 28 37, 21 37 C14 38, 7 34, 4 27 C2 20, 4 12, 9 7 C13 3, 16 4, 20 3 Z"
                      fill="#9E3B49"
                      stroke="#6E202C"
                      strokeWidth="1.5"
                    />
                    <circle
                      cx="20"
                      cy="20"
                      r="11.5"
                      fill="none"
                      stroke="#E5C687"
                      strokeWidth="1"
                      opacity="0.85"
                    />
                    <polygon
                      points="20,10.5 22.3,17.2 29.2,17.5 23.7,21.5 25.6,28 20,24.1 14.4,28 16.3,21.5 10.8,17.5 17.7,17.2"
                      fill="#E5C687"
                      opacity="0.92"
                    />
                  </svg>
                )}
              </button>
            )}
          </div>
        </div>
      </div>
    </form>
  );
});
