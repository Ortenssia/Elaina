import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { theaterFoley } from "./theaterFoley";

/**
 * Explicit UI sans & mono font stacks for Theater floating overlays, context menus,
 * popovers, and dialogs so Windows WebView2 always renders crisp ClearType UI text
 * (Microsoft YaHei UI / PingFang SC) instead of falling back to SimSun / cramped
 * unhinted variable glyphs or UA default button fonts.
 */
const THEATER_UI_SANS_FONT =
  'var(--th-font-sans, "Microsoft YaHei UI", "PingFang SC", "Hiragino Sans GB", "Segoe UI", system-ui, -apple-system, sans-serif)';
const THEATER_UI_MONO_FONT =
  'var(--th-font-mono, ui-monospace, "Cascadia Mono", "JetBrains Mono", Consolas, "Segoe UI", "Microsoft YaHei UI", monospace)';

export interface TheaterSelectionAnchor {
  text: string;
  x: number;
  y: number;
  below?: boolean;
}

export interface TheaterSelectionPopoverProps {
  anchor: TheaterSelectionAnchor | null;
  speaking?: boolean;
  onCopy: (text: string) => void;
  onQuoteToComposer: (text: string) => void;
  onRewriteWithDirector: (text: string) => void;
  onAppendToNotes: (text: string) => void;
  onAddToWorldbook: (text: string) => void;
  onSpeakSnippet?: (text: string) => void;
}

/**
 * Floating sunlit-parchment Selection Popover shown above/below highlighted prose.
 */
export const TheaterSelectionPopover: React.FC<TheaterSelectionPopoverProps> = ({
  anchor,
  speaking = false,
  onCopy,
  onQuoteToComposer,
  onRewriteWithDirector,
  onAppendToNotes,
  onAddToWorldbook,
  onSpeakSnippet,
}) => {
  const barRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    if (!anchor) {
      setPos(null);
      return;
    }
    const el = barRef.current;
    const width = el?.offsetWidth ?? 390;
    const height = el?.offsetHeight ?? 34;
    const pad = 12;
    const vw = typeof window !== "undefined" ? window.innerWidth : 1200;
    const vh = typeof window !== "undefined" ? window.innerHeight : 800;

    let left = Math.round(anchor.x - width / 2);
    left = Math.max(pad, Math.min(vw - width - pad, left));

    let top = anchor.below ? Math.round(anchor.y + 10) : Math.round(anchor.y - height - 10);
    if (top < 54) {
      top = Math.min(vh - height - pad, Math.round(anchor.y + 24));
    }
    setPos({ left, top });
  }, [anchor]);

  if (!anchor) return null;

  const btnCls =
    "inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[12px] font-medium leading-snug antialiased text-[var(--th-ink-primary)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-accent)] cursor-pointer whitespace-nowrap";

  return (
    <div
      ref={barRef}
      role="toolbar"
      aria-label="选中文本操作"
      onMouseDown={(e) => {
        // Keep browser text selection intact until click handler finishes
        e.preventDefault();
        e.stopPropagation();
      }}
      onClick={(e) => e.stopPropagation()}
      style={{
        position: "fixed",
        left: pos ? `${pos.left}px` : `${Math.max(12, anchor.x - 180)}px`,
        top: pos ? `${pos.top}px` : `${Math.max(54, anchor.y - 42)}px`,
        opacity: pos ? 1 : 0,
        fontFamily: THEATER_UI_SANS_FONT,
        boxShadow: "var(--th-shadow-popover)",
      }}
      className="theater-subpanel z-[var(--th-z-popover,60)] inline-flex items-center gap-0.5 rounded-full border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] px-1.5 py-0.5 font-sans antialiased backdrop-blur-sm select-none"
    >
      <button
        type="button"
        style={{ fontFamily: THEATER_UI_SANS_FONT }}
        className={btnCls}
        onClick={() => {
          theaterFoley.playClick("soft");
          onCopy(anchor.text);
        }}
        title="复制选中文本 (Ctrl+C)"
      >
        <span>复制</span>
      </button>
      <span className="h-3 w-px bg-[var(--th-border)]" aria-hidden="true" />
      <button
        type="button"
        style={{ fontFamily: THEATER_UI_SANS_FONT }}
        className={btnCls}
        onClick={() => {
          theaterFoley.playClick("soft");
          onQuoteToComposer(anchor.text);
        }}
        title="将选中片段引用填入输入框并聚焦"
      >
        <span>引用回应</span>
      </button>
      <button
        type="button"
        style={{ fontFamily: THEATER_UI_SANS_FONT }}
        className={btnCls}
        onClick={() => {
          theaterFoley.playClick("soft");
          onRewriteWithDirector(anchor.text);
        }}
        title="将选中片段设为导戏局部改写目标，随后点击重演或续写生效"
      >
        <span>局部改写</span>
      </button>
      <span className="h-3 w-px bg-[var(--th-border)]" aria-hidden="true" />
      <button
        type="button"
        style={{ fontFamily: THEATER_UI_SANS_FONT }}
        className={btnCls}
        onClick={() => {
          theaterFoley.playClick("soft");
          onAppendToNotes(anchor.text);
        }}
        title="一键追加到本篇「备忘 · 自由手记」"
      >
        <span>记入备忘</span>
      </button>
      <button
        type="button"
        style={{ fontFamily: THEATER_UI_SANS_FONT }}
        className={btnCls}
        onClick={() => {
          theaterFoley.playClick("soft");
          onAddToWorldbook(anchor.text);
        }}
        title="带着选中文本打开藏书阁新建世界书词条"
      >
        <span>收录世界书</span>
      </button>
      {onSpeakSnippet && (
        <>
          <span className="h-3 w-px bg-[var(--th-border)]" aria-hidden="true" />
          <button
            type="button"
            style={{ fontFamily: THEATER_UI_SANS_FONT }}
            className={`${btnCls} ${speaking ? "!text-[var(--th-danger)]" : ""}`}
            onClick={() => {
              theaterFoley.playClick("soft");
              onSpeakSnippet(anchor.text);
            }}
            title="使用当前角色音色朗读选中片段"
          >
            <span>{speaking ? "停止朗读" : "朗读"}</span>
          </button>
        </>
      )}
    </div>
  );
};

export interface TheaterContextMenuItem {
  id: string;
  label: string;
  shortcut?: string;
  disabled?: boolean;
  accent?: boolean;
  dividerBefore?: boolean;
  onSelect: () => void;
}

export interface TheaterContextMenuState {
  x: number;
  y: number;
  title?: string;
  items: TheaterContextMenuItem[];
}

export const TheaterContextMenu: React.FC<{
  menu: TheaterContextMenuState | null;
  onClose: () => void;
}> = ({ menu, onClose }) => {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    if (!menu) {
      setPos(null);
      return;
    }
    const el = menuRef.current;
    const width = el?.offsetWidth ?? 232;
    const height = el?.offsetHeight ?? 260;
    const pad = 10;
    const vw = typeof window !== "undefined" ? window.innerWidth : 1200;
    const vh = typeof window !== "undefined" ? window.innerHeight : 800;

    const left = Math.max(pad, Math.min(vw - width - pad, Math.round(menu.x)));
    const top = Math.max(pad, Math.min(vh - height - pad, Math.round(menu.y)));
    setPos({ left, top });
  }, [menu]);

  useEffect(() => {
    if (!menu) return;
    const close = () => onClose();
    const onMouseDown = (e: MouseEvent) => {
      if (menuRef.current && menuRef.current.contains(e.target as Node)) return;
      onClose();
    };
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    window.addEventListener("elaina:theater-dismiss-contextmenu", close);
    return () => {
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("elaina:theater-dismiss-contextmenu", close);
    };
  }, [menu, onClose]);

  if (!menu) return null;

  return (
    <>
      <div
        aria-hidden="true"
        className="fixed inset-0 z-[var(--th-z-contextmenu,100)] bg-transparent"
        onPointerDown={(e) => {
          e.stopPropagation();
          onClose();
        }}
        onContextMenu={(e) => {
          if (!e.shiftKey) e.preventDefault();
          e.stopPropagation();
          onClose();
        }}
      />
      <div
        ref={menuRef}
        role="menu"
        onContextMenu={(e) => {
          if (!e.shiftKey) e.preventDefault();
        }}
        onClick={(e) => e.stopPropagation()}
        style={{
          position: "fixed",
          left: pos ? `${pos.left}px` : `${menu.x}px`,
          top: pos ? `${pos.top}px` : `${menu.y}px`,
          opacity: pos ? 1 : 0,
          fontFamily: THEATER_UI_SANS_FONT,
          boxShadow: "var(--th-shadow-popover)",
        }}
        className="theater-subpanel z-[var(--th-z-contextmenu,100)] min-w-[224px] max-w-[280px] rounded-[11px] border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] p-1.5 font-sans antialiased backdrop-blur-sm select-none"
      >
      {menu.title && (
        <div
          style={{ fontFamily: THEATER_UI_SANS_FONT }}
          className="mx-1 mb-1 border-b border-[var(--th-border)] px-1.5 pt-0.5 pb-1.5 text-[11.5px] font-medium leading-snug tracking-[0.02em] text-[var(--th-ink-muted)] truncate antialiased"
        >
          {menu.title}
        </div>
      )}
      {menu.items.map((item) => (
        <React.Fragment key={item.id}>
          {item.dividerBefore && (
            <div
              className="mx-1.5 my-1 border-t border-[var(--th-border)]"
              role="separator"
            />
          )}
          <button
            type="button"
            role="menuitem"
            disabled={item.disabled}
            style={{ fontFamily: THEATER_UI_SANS_FONT }}
            onClick={() => {
              if (item.disabled) return;
              theaterFoley.playClick("soft");
              onClose();
              item.onSelect();
            }}
            className={`flex w-full items-center justify-between gap-4 rounded-[7px] px-2.5 py-[6px] text-left text-[13px] font-normal leading-snug antialiased transition-colors ${
              item.disabled
                ? "opacity-40 cursor-not-allowed text-[var(--th-ink-muted)]"
                : item.accent
                  ? "text-[var(--th-danger)] hover:bg-[var(--th-danger-soft)] cursor-pointer"
                  : "text-[var(--th-ink-primary)] hover:bg-[var(--th-bg-hover)] cursor-pointer"
            }`}
          >
            <span className="truncate">{item.label}</span>
            {item.shortcut && (
              <kbd
                style={{ fontFamily: THEATER_UI_MONO_FONT }}
                className="shrink-0 rounded-[4px] border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-1.5 py-[1px] text-[11px] font-normal leading-tight tabular-nums text-[var(--th-ink-muted)]"
              >
                {item.shortcut}
              </kbd>
            )}
          </button>
        </React.Fragment>
      ))}
      </div>
    </>
  );
};

export interface TheaterSearchMatch {
  pageIndex: number;
  pageNumber: number;
  excerpt: string;
  source: "prose" | "user";
}

export interface TheaterSessionSearchBarProps {
  open: boolean;
  query: string;
  matches: TheaterSearchMatch[];
  activeMatchIndex: number;
  onQueryChange: (next: string) => void;
  onPrev: () => void;
  onNext: () => void;
  onJumpToMatch: (idx: number) => void;
  onClose: () => void;
}

/**
 * Compact sunlit-parchment full-session search strip (`Ctrl+F`).
 */
export const TheaterSessionSearchBar: React.FC<TheaterSessionSearchBarProps> = ({
  open,
  query,
  matches,
  activeMatchIndex,
  onQueryChange,
  onPrev,
  onNext,
  onJumpToMatch,
  onClose,
}) => {
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    window.setTimeout(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    }, 0);
  }, [open]);

  if (!open) return null;

  const currentMatch =
    matches.length > 0 ? matches[((activeMatchIndex % matches.length) + matches.length) % matches.length] : null;

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      style={{ fontFamily: THEATER_UI_SANS_FONT }}
      className="theater-subpanel mb-2 rounded-[9px] border border-[#C5A265]/75 bg-[#FAF3E4]/96 px-3 py-2 font-sans antialiased shadow-[0_6px_18px_rgba(62,45,24,0.12)] select-none"
    >
      <div style={{ fontFamily: THEATER_UI_SANS_FONT }} className="flex items-center gap-2">
        <span className="text-[11px] font-medium text-[#7A5E36] shrink-0">✦ 篇内检索</span>
        <input
          ref={inputRef}
          type="text"
          value={query}
          onChange={(e) => onQueryChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.keyCode === 229) return;
            if (e.key === "Enter") {
              e.preventDefault();
              if (e.shiftKey) onPrev();
              else onNext();
            } else if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              onClose();
            }
          }}
          placeholder="输入关键词跨页检索本篇正文与台词（Enter 下一处 / Shift+Enter 上一处）…"
          className="grimoire-ledger-input flex-1 !py-1 !text-[12px]"
        />
        <span className="shrink-0 font-mono text-[11px] text-[#7A6347] min-w-[54px] text-right">
          {query.trim()
            ? matches.length > 0
              ? `${(activeMatchIndex % matches.length) + 1} / ${matches.length}`
              : "0 命中"
            : "—"}
        </span>
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            disabled={matches.length === 0}
            onClick={onPrev}
            className="rounded border border-[#D4C09B] bg-[#FFFDF8] px-1.5 py-0.5 text-[11px] text-[#4E3B28] hover:bg-[#F3E8D3] disabled:opacity-40 cursor-pointer"
            title="上一处命中 (Shift+Enter)"
          >
            ▴
          </button>
          <button
            type="button"
            disabled={matches.length === 0}
            onClick={onNext}
            className="rounded border border-[#D4C09B] bg-[#FFFDF8] px-1.5 py-0.5 text-[11px] text-[#4E3B28] hover:bg-[#F3E8D3] disabled:opacity-40 cursor-pointer"
            title="下一处命中 (Enter)"
          >
            ▾
          </button>
          <button
            type="button"
            onClick={onClose}
            className="ml-0.5 rounded px-1.5 py-0.5 text-[11px] text-[#7D684A] hover:bg-[#EFE2C8] hover:text-[#7A2A34] cursor-pointer"
            title="关闭检索 (Esc)"
          >
            ✕
          </button>
        </div>
      </div>

      {currentMatch && (
        <div className="mt-1.5 flex items-center justify-between gap-2 border-t border-[#E6D8BC]/80 pt-1.5 text-[11px] text-[#5B4735]">
          <button
            type="button"
            onClick={() => onJumpToMatch(activeMatchIndex)}
            className="min-w-0 flex-1 truncate text-left hover:text-[#7A2A34] cursor-pointer"
            title="定位至该页"
          >
            <span className="mr-1.5 rounded bg-[#EFE3CC] px-1.5 py-[1px] font-mono text-[10px] text-[#6E5332]">
              第 {currentMatch.pageNumber} 页{currentMatch.source === "user" ? " · 玩家" : ""}
            </span>
            <span className="font-serif">{currentMatch.excerpt}</span>
          </button>
        </div>
      )}
    </div>
  );
};

const SHORTCUT_GROUPS: Array<{
  title: string;
  items: Array<{ keys: string; desc: string }>;
}> = [
  {
    title: "阅读与分支导航",
    items: [
      { keys: "← / → · PgUp / PgDn", desc: "翻至上一页 / 下一页" },
      { keys: "↑ / ↓", desc: "平滑滚动正文（触顶/触底自动翻页）" },
      { keys: "Home / End", desc: "跳回开篇首 页 / 最新一页" },
      { keys: "[ / ] · Alt+← / →", desc: "切换当前页同层草稿（< 稿 1/N >）" },
      { keys: "Space", desc: "快进未播完的打字机或下一节拍" },
    ],
  },
  {
    title: "手稿创作与生成",
    items: [
      { keys: "/ 或 I", desc: "聚焦底部落墨输入框" },
      { keys: "Enter / Shift+Enter", desc: "输入框内提交发送 / 换行" },
      { keys: "E", desc: "原位「润色」当前页正文" },
      { keys: "Ctrl+S / Ctrl+Enter", desc: "润色编辑态下立即落笔保存" },
      { keys: "C / Ctrl+Shift+C", desc: "原地「续写」当前页" },
      { keys: "R / Ctrl+Shift+R", desc: "「重演」生成当前页新版草稿" },
      { keys: "连按两次 D", desc: "快捷删除当前页（仅删本页，保留后续章节）" },
      { keys: "Shift+Delete", desc: "删除当前页弹窗（可选仅删此章或剪除后续）" },
      { keys: "Esc", desc: "逐层关闭浮层 / 生成中立即「停笔中止」" },
    ],
  },
  {
    title: "面板、检索与排版",
    items: [
      { keys: "Ctrl+F", desc: "开关全篇章关键词检索与跨页跳转" },
      { keys: "Ctrl+1 / 2 / 3 / 4", desc: "开关 目录 / 备忘 / 藏书阁 / 分支树" },
      { keys: "Ctrl+= / Ctrl+- / Ctrl+0", desc: "放大 / 缩小 / 重置正文字号" },
      { keys: "F11", desc: "切换沉浸全屏画布（释放 ~94% 视口）" },
      { keys: "M", desc: "切换角色语音播报静音" },
      { keys: "Shift + 右键", desc: "呼出系统原生右键菜单（排查用）" },
      { keys: "?", desc: "打开 / 关闭本快捷键速查卡" },
    ],
  },
];

export const TheaterShortcutsHelpModal: React.FC<{
  open: boolean;
  onClose: () => void;
}> = ({ open, onClose }) => {
  if (!open) return null;

  return (
    <div
      onClick={() => {
        theaterFoley.playClick("soft");
        onClose();
      }}
      className="absolute inset-0 z-[var(--th-z-modal,80)] flex items-center justify-center bg-[var(--th-bg-overlay)] p-4 select-none"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{ fontFamily: THEATER_UI_SANS_FONT }}
        className="grimoire-floating-card theater-subpanel flex max-h-[84vh] w-full max-w-[640px] flex-col overflow-hidden rounded-[14px] border border-[#C5A265]/80 bg-[#FAF4E7] font-sans antialiased"
      >
        <div className="flex items-center justify-between border-b border-[#D8C29B] bg-[#F4E9D6]/90 px-4 py-2.5">
          <div className="flex items-center gap-2">
            <span className="text-[#9E3B49] text-[12px]">✦</span>
            <span
              style={{ fontFamily: "var(--font-display)" }}
              className="text-[14px] font-semibold tracking-[0.04em] text-[#2F2318]"
            >
              《妮可冒险谭》快捷键与交互速查
            </span>
          </div>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onClose();
            }}
            className="rounded px-2 py-0.5 text-[11.5px] text-[#7A6347] hover:bg-[#EAE0CE] hover:text-[#7A2A34] cursor-pointer"
          >
            关闭 ✕
          </button>
        </div>

        <div
          style={{ fontFamily: THEATER_UI_SANS_FONT }}
          className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4"
        >
          <p className="text-[12px] leading-relaxed text-[#6E5A42]">
            正文支持直接鼠标划选文本并呼出浮条（复制 / 引用回应 / 局部改写 / 记入备忘 / 收录世界书 / 朗读），
            也可在正文、选区或左侧角色卡上单击右键打开羊皮纸菜单；单键快捷键仅在阅读态生效，绝不干扰输入与弹窗编辑。
          </p>

          <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2">
            {SHORTCUT_GROUPS.map((group, gi) => (
              <div
                key={group.title}
                className={`rounded-[10px] border border-[#DFCEB0] bg-[#FFFDF8] p-3 space-y-2 ${
                  gi === 2 ? "md:col-span-2" : ""
                }`}
              >
                <div className="text-[12.5px] font-semibold text-[#7A2A34]">{group.title}</div>
                <div className="divide-y divide-[#EFE4CF]">
                  {group.items.map((item) => (
                    <div
                      key={item.keys}
                      className="flex items-center justify-between gap-2 py-1.5 text-[12px] leading-snug"
                    >
                      <span className="text-[#453526]">{item.desc}</span>
                      <kbd
                        style={{ fontFamily: THEATER_UI_MONO_FONT }}
                        className="shrink-0 rounded border border-[#D4C09B] bg-[#F6EFE0] px-1.5 py-0.5 text-[11px] tabular-nums text-[#5B452B]"
                      >
                        {item.keys}
                      </kbd>
                    </div>
                  ))}
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
};

export interface TheaterChapterIndexEntry {
  pageIndex: number;
  pageNumber: number;
  nodeId: string;
  userPrompt?: string;
  preview: string;
  siblingCount: number;
  siblingIndex: number;
  isArchived: boolean;
  hasCg: boolean;
}

export interface TheaterChapterJumpModalProps {
  open: boolean;
  entries: TheaterChapterIndexEntry[];
  activeIndex: number;
  busy: boolean;
  canDelete: boolean;
  onJumpToPage: (pageIndex: number) => void;
  onRequestDelete: (entry: TheaterChapterIndexEntry) => void;
  onClose: () => void;
}

/**
 * Clickable Chapter Navigator & Quick Delete Popover (`CAPUT X · Y`).
 */
export const TheaterChapterJumpModal: React.FC<TheaterChapterJumpModalProps> = ({
  open,
  entries,
  activeIndex,
  busy,
  canDelete,
  onJumpToPage,
  onRequestDelete,
  onClose,
}) => {
  const [pageInput, setPageInput] = useState("");
  const [filterMode, setFilterMode] = useState<"all" | "branched" | "cg" | "active">("all");
  const listRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    setPageInput("");
    window.setTimeout(() => {
      inputRef.current?.focus();
      const activeRow = listRef.current?.querySelector<HTMLElement>('[data-active-chapter="true"]');
      activeRow?.scrollIntoView({ block: "center" });
    }, 0);
  }, [open]);

  if (!open) return null;

  const filtered = entries.filter((e) => {
    if (filterMode === "branched") return e.siblingCount > 1;
    if (filterMode === "cg") return e.hasCg;
    if (filterMode === "active") return !e.isArchived;
    return true;
  });

  const handleJumpInput = () => {
    const num = Number.parseInt(pageInput.trim(), 10);
    if (!Number.isFinite(num) || entries.length === 0) return;
    const clamped = Math.max(1, Math.min(entries.length, num));
    theaterFoley.playPageTurn("forward");
    onJumpToPage(clamped - 1);
    onClose();
  };

  return (
    <div
      onClick={() => {
        theaterFoley.playClick("soft");
        onClose();
      }}
      className="absolute inset-0 z-[var(--th-z-modal,80)] flex items-center justify-center bg-[var(--th-bg-overlay)] p-4 select-none"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{ fontFamily: THEATER_UI_SANS_FONT }}
        className="grimoire-floating-card theater-subpanel flex max-h-[82vh] w-full max-w-[560px] flex-col overflow-hidden rounded-[14px] border border-[#C5A265]/80 bg-[#FAF4E7] font-sans antialiased"
      >
        <div className="flex items-center justify-between gap-2 border-b border-[#D8C29B] bg-[#F4E9D6]/90 px-4 py-2.5">
          <div className="flex items-center gap-2 min-w-0">
            <span className="text-[#9E3B49] text-[12px]">✦</span>
            <span
              style={{ fontFamily: "var(--font-display)" }}
              className="text-[14px] font-semibold tracking-[0.04em] text-[#2F2318] truncate"
            >
              章节速览与跳转（共 {entries.length} 幕）
            </span>
          </div>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onClose();
            }}
            className="rounded px-2 py-0.5 text-[11.5px] text-[#7A6347] hover:bg-[#EAE0CE] hover:text-[#7A2A34] cursor-pointer"
          >
            关闭 ✕
          </button>
        </div>

        {/* Direct Page Number Jump & Filter Pills */}
        <div
          style={{ fontFamily: THEATER_UI_SANS_FONT }}
          className="flex flex-wrap items-center justify-between gap-2 border-b border-[#E5D6B8] bg-[#F7EEDC]/65 px-4 py-2"
        >
          <div className="flex items-center gap-1.5 text-[11.5px] text-[#5B4735]">
            <span>直达第</span>
            <input
              ref={inputRef}
              type="number"
              min={1}
              max={Math.max(1, entries.length)}
              value={pageInput}
              onChange={(e) => setPageInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                if (e.key === "Enter") {
                  e.preventDefault();
                  handleJumpInput();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  onClose();
                }
              }}
              placeholder={String(activeIndex + 1)}
              className="grimoire-ledger-input !w-14 !px-1.5 !py-0.5 text-center font-mono !text-[11.5px]"
            />
            <span>幕</span>
            <button
              type="button"
              disabled={!pageInput.trim()}
              onClick={handleJumpInput}
              className="rounded border border-[#9E3B49]/55 bg-[#9E3B49] px-2 py-0.5 text-[11px] text-[#FDF8EE] disabled:opacity-40 cursor-pointer"
            >
              跳转
            </button>
          </div>

          <div className="flex items-center gap-1 text-[10.5px]">
            {(
              [
                ["all", `全部 (${entries.length})`],
                ["active", "未归档"],
                ["branched", "多稿"],
                ["cg", "含插画"],
              ] as const
            ).map(([k, label]) => (
              <button
                key={k}
                type="button"
                onClick={() => setFilterMode(k)}
                className={`rounded-full border px-2 py-0.5 transition-colors cursor-pointer ${
                  filterMode === k
                    ? "border-[#8E3535] bg-[#8E3535] text-[#FDF8EE]"
                    : "border-[#D4C09B] bg-[#FFFDF8] text-[#6D5A42] hover:bg-[#F3E8D3]"
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        {/* Scrollable Full Chapter List */}
        <div
          ref={listRef}
          style={{ fontFamily: THEATER_UI_SANS_FONT }}
          className="min-h-0 flex-1 divide-y divide-[#ECE0C8] overflow-y-auto px-3 py-1.5"
        >
          {filtered.length === 0 ? (
            <div className="py-10 text-center text-[12px] text-[#846E50]">该筛选条件下暂无章节</div>
          ) : (
            filtered.map((entry) => {
              const isCurrent = entry.pageIndex === activeIndex;
              return (
                <div
                  key={entry.nodeId}
                  data-active-chapter={isCurrent ? "true" : undefined}
                  onClick={() => {
                    theaterFoley.playPageTurn("forward");
                    onJumpToPage(entry.pageIndex);
                    onClose();
                  }}
                  className={`group flex items-start justify-between gap-2.5 rounded-[8px] px-2.5 py-2 my-0.5 transition-colors cursor-pointer ${
                    isCurrent
                      ? "bg-[#F4E4D8]/85 shadow-[inset_3px_0_0_#9E3B49]"
                      : "hover:bg-[#F5EBD7]/80"
                  }`}
                >
                  <div className="min-w-0 flex-1 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                      <span
                        className={`font-mono font-semibold ${
                          isCurrent ? "text-[#862D3A]" : "text-[#7A5E38]"
                        }`}
                      >
                        第 {entry.pageNumber} 幕
                      </span>
                      {entry.siblingCount > 1 && (
                        <span className="rounded bg-[#EEF1FA] px-1.5 py-[0.5px] text-[9.5px] text-[#38487E]">
                          稿 {entry.siblingIndex + 1}/{entry.siblingCount}
                        </span>
                      )}
                      {entry.isArchived && (
                        <span className="rounded bg-[#ECE2CE] px-1.5 py-[0.5px] text-[9.5px] text-[#7D684A]">
                          已归档
                        </span>
                      )}
                      {entry.hasCg && (
                        <span className="rounded bg-[#F8EDD6] px-1.5 py-[0.5px] text-[9.5px] text-[#8B6224]">
                          ✦ CG
                        </span>
                      )}
                      {entry.userPrompt && (
                        <span className="truncate text-[#6E5B4C] italic max-w-[240px]">
                          「{entry.userPrompt}」
                        </span>
                      )}
                    </div>
                    <div className="truncate font-serif text-[12px] text-[#3B2E26]">
                      {entry.preview}
                    </div>
                  </div>
                  {canDelete && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={(e) => {
                        e.stopPropagation();
                        theaterFoley.playClick("soft");
                        onRequestDelete(entry);
                      }}
                      className="shrink-0 rounded px-2 py-0.5 text-[11px] text-[#8E7A69] opacity-55 transition hover:bg-[#F8E4DF] hover:text-[#9E3B49] group-hover:opacity-100 disabled:opacity-30 cursor-pointer"
                      title={`删除第 ${entry.pageNumber} 幕`}
                    >
                      删除
                    </button>
                  )}
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};

export interface TheaterPendingDeleteChapter {
  nodeId: string;
  pageNumber: number;
  preview: string;
  siblingCount: number;
  descendantCount: number;
}

export interface TheaterDeleteChapterModalProps {
  target: TheaterPendingDeleteChapter | null;
  busy: boolean;
  onConfirm: (nodeId: string, mode: "single" | "prune") => void;
  onCancel: () => void;
}

/**
 * Calm sunlit-parchment Chapter Delete confirmation offering single-chapter stitch vs subtree prune.
 */
export const TheaterDeleteChapterModal: React.FC<TheaterDeleteChapterModalProps> = ({
  target,
  busy,
  onConfirm,
  onCancel,
}) => {
  if (!target) return null;

  const hasDescendants = target.descendantCount > 0;

  return (
    <div
      onClick={() => {
        if (!busy) {
          theaterFoley.playClick("soft");
          onCancel();
        }
      }}
      className="fixed inset-0 z-[var(--th-z-modal,80)] flex items-center justify-center bg-[var(--th-bg-overlay)] p-4 select-none"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{ fontFamily: THEATER_UI_SANS_FONT, boxShadow: "var(--th-shadow-popover)" }}
        className="grimoire-floating-card theater-subpanel w-full max-w-[440px] overflow-hidden rounded-[14px] border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] text-[var(--th-ink-primary)] font-sans antialiased"
      >
        <div className="flex items-center justify-between border-b border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-2.5">
          <span
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[14px] font-semibold text-[var(--th-danger)]"
          >
            ✦ 删除第 {target.pageNumber} 幕
            {target.siblingCount > 1 ? "（当前版草稿）" : ""}
          </span>
          <button
            type="button"
            disabled={busy}
            onClick={onCancel}
            className="text-[11.5px] text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)] cursor-pointer"
          >
            ✕
          </button>
        </div>

        <div
          style={{ fontFamily: THEATER_UI_SANS_FONT }}
          className="space-y-3 p-4 text-[12.5px] text-[var(--th-ink-primary)]"
        >
          <div className="rounded-[8px] border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3 py-2 font-serif text-[12px] text-[var(--th-ink-secondary)] line-clamp-3">
            {target.preview}
          </div>

          {hasDescendants ? (
            <p className="leading-relaxed text-[var(--th-ink-secondary)]">
              第 {target.pageNumber} 幕之后还有 <strong>{target.descendantCount}</strong> 个后续章节/分支节点。
              请选择删除方式：
            </p>
          ) : (
            <p className="leading-relaxed text-[var(--th-ink-secondary)]">
              确认移除此章节？
              {target.siblingCount > 1
                ? " 删除后将自动切换至同层其他草稿。"
                : " 删除后将自动回退至上一幕。"}
            </p>
          )}

          <div className="flex flex-col gap-2 pt-1">
            {hasDescendants ? (
              <>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    theaterFoley.playClick("brass");
                    onConfirm(target.nodeId, "single");
                  }}
                  className="w-full rounded-[8px] border border-[var(--th-accent)] bg-[var(--th-accent)] px-3 py-2 text-[12px] font-medium text-[var(--th-accent-ink)] transition hover:opacity-90 disabled:opacity-50 cursor-pointer"
                >
                  {busy
                    ? "处理中…"
                    : `仅删第 ${target.pageNumber} 幕（保留后续 ${target.descendantCount} 个节点并自动衔接）`}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onConfirm(target.nodeId, "prune");
                  }}
                  className="w-full rounded-[8px] border border-[var(--th-danger)]/55 bg-[var(--th-danger-soft)] px-3 py-2 text-[12px] font-medium text-[var(--th-danger)] transition hover:opacity-90 disabled:opacity-50 cursor-pointer"
                >
                  删第 {target.pageNumber} 幕及之后全部（共 {target.descendantCount + 1} 个节点）
                </button>
              </>
            ) : (
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  theaterFoley.playClick("brass");
                  onConfirm(target.nodeId, "prune");
                }}
                className="w-full rounded-[8px] border border-[var(--th-accent)] bg-[var(--th-accent)] px-3 py-2 text-[12px] font-medium text-[var(--th-accent-ink)] transition hover:opacity-90 disabled:opacity-50 cursor-pointer"
              >
                {busy ? "删除中…" : `确认删除第 ${target.pageNumber} 幕`}
              </button>
            )}
            <button
              type="button"
              disabled={busy}
              onClick={onCancel}
              className="w-full rounded-[8px] border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3 py-1.5 text-[12px] text-[var(--th-ink-secondary)] transition hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
            >
              取消
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
