import React, { useMemo, useRef, useState } from "react";
import { theaterFoley } from "./theaterFoley";

export interface QuickReplyEntry {
  label: string;
  message: string;
  title?: string;
  preventAutoExecute?: boolean;
}

export interface QuickReplySet {
  name: string;
  entries: QuickReplyEntry[];
}

const QUICK_REPLY_STORAGE_KEY = "elaina_theater_quick_reply_sets";
const QUICK_REPLY_CHANGED_EVENT = "elaina:theater:quick-reply-sets-changed";

function sanitizeQuickReplyEntry(raw: unknown): QuickReplyEntry | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Record<string, unknown>;
  if (obj.isHidden === true) return null;
  const label = String(obj.label ?? obj.name ?? "").trim();
  const message = String(obj.message ?? obj.text ?? obj.command ?? "").trim();
  if (!label && !message) return null;
  const title = typeof obj.title === "string" && obj.title.trim() ? obj.title.trim() : undefined;
  const preventAutoExecute = Boolean(
    obj.preventAutoExecute ?? obj.prevent_auto_execute ?? false,
  );
  return {
    label: label || message.slice(0, 18),
    message: message || label,
    ...(title ? { title } : {}),
    ...(preventAutoExecute ? { preventAutoExecute: true } : {}),
  };
}

/**
 * Parses a SillyTavern Quick Reply `.json` set (`{ name, qrList: [...] }`),
 * simplified `{ name, entries: [...] }`, or bare entry array into a normalized `QuickReplySet`.
 */
export function parseSillyTavernQuickReplyJson(
  rawJson: string,
  fallbackName = "导入快捷回复",
): QuickReplySet {
  const parsed = JSON.parse(rawJson) as unknown;
  let name = fallbackName.trim() || "导入快捷回复";
  let rawList: unknown[] = [];

  if (Array.isArray(parsed)) {
    rawList = parsed;
  } else if (parsed && typeof parsed === "object") {
    const obj = parsed as Record<string, unknown>;
    if (typeof obj.name === "string" && obj.name.trim()) {
      name = obj.name.trim();
    }
    if (Array.isArray(obj.qrList)) {
      rawList = obj.qrList;
    } else if (Array.isArray(obj.entries)) {
      rawList = obj.entries;
    } else if (Array.isArray(obj.items)) {
      rawList = obj.items;
    } else if (Array.isArray(obj.quickReplies)) {
      rawList = obj.quickReplies;
    }
  }

  const entries: QuickReplyEntry[] = [];
  for (const item of rawList) {
    const clean = sanitizeQuickReplyEntry(item);
    if (clean) entries.push(clean);
  }
  // If every entry was marked `isHidden: true`, still allow importing them cleanly rather than failing empty.
  if (entries.length === 0 && rawList.length > 0) {
    for (const item of rawList) {
      if (!item || typeof item !== "object") continue;
      const obj = { ...(item as Record<string, unknown>), isHidden: false };
      const clean = sanitizeQuickReplyEntry(obj);
      if (clean) entries.push(clean);
    }
  }
  if (entries.length === 0) {
    throw new Error("未在 JSON 中找到有效的 qrList / entries 快捷回复条目");
  }
  return { name, entries };
}

export function loadQuickReplySets(): QuickReplySet[] {
  try {
    if (typeof localStorage === "undefined") return [];
    const raw = localStorage.getItem(QUICK_REPLY_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const sets: QuickReplySet[] = [];
    for (const item of parsed) {
      if (!item || typeof item !== "object") continue;
      const obj = item as Record<string, unknown>;
      const name = typeof obj.name === "string" ? obj.name.trim() : "";
      const entries = Array.isArray(obj.entries)
        ? obj.entries.map(sanitizeQuickReplyEntry).filter((e): e is QuickReplyEntry => Boolean(e))
        : [];
      if (name && entries.length > 0) {
        sets.push({ name, entries });
      }
    }
    return sets;
  } catch {
    return [];
  }
}

export function saveQuickReplySets(sets: QuickReplySet[]): void {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(QUICK_REPLY_STORAGE_KEY, JSON.stringify(sets));
    }
    if (typeof window !== "undefined") {
      window.dispatchEvent(new CustomEvent(QUICK_REPLY_CHANGED_EVENT));
    }
  } catch {
    // Ignore storage quota or private-mode errors
  }
}

export function subscribeQuickReplySets(listener: () => void): () => void {
  if (typeof window === "undefined") return () => {};
  const onCustom = () => listener();
  const onStorage = (ev: StorageEvent) => {
    if (ev.key === QUICK_REPLY_STORAGE_KEY) listener();
  };
  window.addEventListener(QUICK_REPLY_CHANGED_EVENT, onCustom);
  window.addEventListener("storage", onStorage);
  return () => {
    window.removeEventListener(QUICK_REPLY_CHANGED_EVENT, onCustom);
    window.removeEventListener("storage", onStorage);
  };
}

export interface TheaterQuickReplyBarProps {
  sets: QuickReplySet[];
  open: boolean;
  disabled?: boolean;
  isModernTavernSurface?: boolean;
  isDarkResolvedSurface?: boolean;
  onSetsChange: (next: QuickReplySet[]) => void;
  onClose?: () => void;
  onExecuteEntry: (entry: QuickReplyEntry) => void;
  onNotice?: (message: string) => void;
}

/**
 * Compact SillyTavern Quick Reply (`.json` QR Sets) bar anchored directly above the composer.
 * Hidden when no QR sets exist unless explicitly toggled open for importing.
 */
export const TheaterQuickReplyBar: React.FC<TheaterQuickReplyBarProps> = React.memo(
  ({
    sets,
    open,
    disabled = false,
    isModernTavernSurface = false,
    isDarkResolvedSurface = false,
    onSetsChange,
    onClose,
    onExecuteEntry,
    onNotice,
  }) => {
    const fileInputRef = useRef<HTMLInputElement | null>(null);
    const [activeSetName, setActiveSetName] = useState<string>(sets[0]?.name ?? "");

    const resolvedActiveSet = useMemo(() => {
      if (sets.length === 0) return null;
      return sets.find((s) => s.name === activeSetName) ?? sets[0];
    }, [sets, activeSetName]);

    if (!open) return null;

    const handleImportFile = async (files: FileList | null) => {
      const file = files?.[0];
      if (!file) return;
      try {
        const text = await file.text();
        const fallbackName = file.name.replace(/\.json$/i, "");
        const imported = parseSillyTavernQuickReplyJson(text, fallbackName);
        const filtered = sets.filter((s) => s.name !== imported.name);
        const next = [...filtered, imported];
        saveQuickReplySets(next);
        onSetsChange(next);
        setActiveSetName(imported.name);
        onNotice?.(`已导入快捷回复组「${imported.name}」（${imported.entries.length} 项）`);
      } catch (err) {
        onNotice?.(`导入快捷回复 JSON 失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        if (fileInputRef.current) fileInputRef.current.value = "";
      }
    };

    const handleDeleteSet = (targetName: string) => {
      theaterFoley.playClick("soft");
      const next = sets.filter((s) => s.name !== targetName);
      saveQuickReplySets(next);
      onSetsChange(next);
      if (activeSetName === targetName) {
        setActiveSetName(next[0]?.name ?? "");
      }
      onNotice?.(`已移除快捷回复组「${targetName}」`);
    };

    const containerCls = isDarkResolvedSurface
      ? "border-[rgba(148,163,184,0.22)] bg-[#191C22]/90 text-[#E5E7EB]"
      : isModernTavernSurface
        ? "border-[rgba(148,163,184,0.28)] bg-white/92 text-[#374151]"
        : "border-[#D4C09B]/80 bg-[#FAF4E7]/92 text-[#4B3928]";

    const pillCls = isDarkResolvedSurface
      ? "border-white/15 bg-white/[0.06] text-[#E5E7EB] hover:border-white/35 hover:bg-white/[0.12]"
      : isModernTavernSurface
        ? "border-[rgba(148,163,184,0.34)] bg-[#F9FAFB] text-[#374151] hover:border-[#6B7280] hover:bg-[#F3F4F6]"
        : "border-[#C9B288]/75 bg-[#FFFDF8] text-[#4E3B28] hover:border-[#9E3B49]/65 hover:text-[#7A2A34]";

    return (
      <div
        data-testid="theater-quick-reply-bar"
        className={`mx-auto mb-1.5 flex w-full max-w-[920px] flex-wrap items-center gap-1.5 rounded-[10px] border px-2.5 py-1.5 text-[11px] shadow-[0_2px_8px_rgba(32,24,14,0.06)] ${containerCls}`}
      >
        <input
          ref={fileInputRef}
          type="file"
          accept=".json,application/json"
          className="hidden"
          onChange={(e) => void handleImportFile(e.target.files)}
        />

        <span
          className="shrink-0 text-[10.5px] font-medium opacity-80"
          title="酒馆 Quick Reply（.json）快捷指令组"
        >
          快捷指令
        </span>

        {sets.length > 1 && (
          <div className="flex shrink-0 items-center gap-1 border-r border-current/15 pr-1.5">
            {sets.map((set) => {
              const active = resolvedActiveSet?.name === set.name;
              return (
                <button
                  key={set.name}
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setActiveSetName(set.name);
                  }}
                  className={`rounded-md px-1.5 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
                    active
                      ? isDarkResolvedSurface
                        ? "bg-white/18 font-medium text-white"
                        : "bg-[#9E3B49] font-medium text-[#FDF8EE]"
                      : "opacity-75 hover:opacity-100"
                  }`}
                >
                  {set.name}
                </button>
              );
            })}
          </div>
        )}

        {resolvedActiveSet ? (
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1">
            {resolvedActiveSet.entries.map((entry, idx) => (
              <button
                key={`${resolvedActiveSet.name}-${idx}-${entry.label}`}
                type="button"
                disabled={disabled}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onExecuteEntry(entry);
                }}
                title={
                  entry.title
                    ? `${entry.title}\n${entry.message}`
                    : entry.preventAutoExecute
                      ? `填入输入框：${entry.message}`
                      : `执行：${entry.message}`
                }
                className={`max-w-[200px] truncate rounded-md border px-2 py-0.5 text-[11px] font-medium transition-colors cursor-pointer disabled:opacity-45 ${pillCls}`}
              >
                {entry.preventAutoExecute ? "✎ " : ""}
                {entry.label}
              </button>
            ))}
          </div>
        ) : (
          <span className="flex-1 text-[11px] opacity-75">
            尚未导入酒馆快捷指令集（Quick Reply .json）
          </span>
        )}

        <div className="ml-auto flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              fileInputRef.current?.click();
            }}
            className="rounded border border-current/25 px-1.5 py-0.5 text-[10.5px] opacity-85 hover:opacity-100 cursor-pointer"
            title="导入 SillyTavern Quick Reply .json 快捷指令集"
          >
            + 导入 JSON
          </button>
          {resolvedActiveSet && (
            <button
              type="button"
              onClick={() => handleDeleteSet(resolvedActiveSet.name)}
              className="rounded border border-current/20 px-1.5 py-0.5 text-[10.5px] opacity-70 hover:text-[#9E3B49] hover:opacity-100 cursor-pointer"
              title={`删除当前快捷回复组「${resolvedActiveSet.name}」`}
            >
              删组
            </button>
          )}
          {onClose && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onClose();
              }}
              aria-label="收起快捷回复栏"
              className="px-1 text-[11px] opacity-65 hover:opacity-100 cursor-pointer"
            >
              ×
            </button>
          )}
        </div>
      </div>
    );
  },
);
