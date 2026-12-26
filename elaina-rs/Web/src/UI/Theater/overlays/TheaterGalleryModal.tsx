import React, { useEffect, useMemo, useState } from "react";
import type { TheaterCardGalleryScan } from "../../../Service/theaterApi";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import type { CardGalleryItem, CardGalleryItemSource } from "../cardGallery";

export interface TheaterLightboxOverlayProps {
  items: CardGalleryItem[];
  index: number;
  onChangeIndex: (nextIndex: number) => void;
  onClose: () => void;
  onNotice?: (msg: string) => void;
  onSaveToLocal?: (url: string) => Promise<void>;
}

export const TheaterLightboxOverlay: React.FC<TheaterLightboxOverlayProps> = ({
  items,
  index,
  onChangeIndex,
  onClose,
  onNotice,
  onSaveToLocal,
}) => {
  const [zoomed, setZoomed] = useState(false);
  const [retryNonce, setRetryNonce] = useState(0);
  const [failed, setFailed] = useState(false);
  const [savingSingle, setSavingSingle] = useState(false);

  const clampedIndex = Math.max(0, Math.min(items.length - 1, index));
  const current = items[clampedIndex];

  useEffect(() => {
    setZoomed(false);
    setRetryNonce(0);
    setFailed(false);
  }, [clampedIndex, current?.src]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        onClose();
      } else if (e.key === "ArrowLeft" && items.length > 1) {
        e.preventDefault();
        onChangeIndex((clampedIndex - 1 + items.length) % items.length);
      } else if (e.key === "ArrowRight" && items.length > 1) {
        e.preventDefault();
        onChangeIndex((clampedIndex + 1) % items.length);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [clampedIndex, items.length, onChangeIndex, onClose]);

  if (!current) return null;

  const effectiveSrc =
    retryNonce > 0 && /^https?:\/\//i.test(current.src)
      ? `${current.src}${current.src.includes("?") ? "&" : "?"}_r=${retryNonce}`
      : current.src;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`全屏赏阅 · ${current.title}`}
      onClick={onClose}
      className="fixed inset-0 z-[95] flex flex-col items-center justify-between bg-[#141016]/94 p-4 text-[#F6EFE2] backdrop-blur-[3px]"
    >
      {/* Top Bar */}
      <div
        onClick={(e) => e.stopPropagation()}
        className="flex w-full max-w-[1160px] items-center justify-between gap-3 rounded-xl border border-[#C5A265]/35 bg-[#221C1B]/85 px-4 py-2 text-[12px]"
      >
        <div className="flex min-w-0 items-center gap-2">
          <span className="shrink-0 rounded border border-[#C5A265]/50 bg-[#3B2E22] px-1.5 py-0.5 text-[10px] text-[#E9CC8E]">
            {current.isLocal ? "本地" : current.sourceLabel}
          </span>
          <span className="truncate font-semibold text-[#FAF4E8]">{current.title}</span>
          {current.groupName && (
            <span className="hidden sm:inline truncate text-[11px] text-[#BFB29C]">
              · {current.groupName}
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {items.length > 1 && (
            <span className="font-mono text-[11px] text-[#D4C3A3]">
              {clampedIndex + 1} / {items.length}
            </span>
          )}
          <button
            type="button"
            onClick={() => setZoomed((v) => !v)}
            className="rounded border border-[#C5A265]/40 bg-[#2E2522] px-2 py-0.5 text-[11px] text-[#EDE2CD] hover:border-[#E5C687] cursor-pointer"
          >
            {zoomed ? "适应窗口" : "放大"}
          </button>
          {!current.isLocal && /^https?:\/\//i.test(current.rawUrl) && onSaveToLocal && (
            <button
              type="button"
              disabled={savingSingle}
              onClick={async () => {
                setSavingSingle(true);
                try {
                  await onSaveToLocal(current.rawUrl);
                } finally {
                  setSavingSingle(false);
                }
              }}
              className="rounded border border-[#5B8A63]/60 bg-[#243928] px-2 py-0.5 text-[11px] text-[#DCF5E0] hover:bg-[#2F4C34] disabled:opacity-50 cursor-pointer"
              title="将此外链图片拉取保存到本卡的本地离线图包目录"
            >
              {savingSingle ? "保存中…" : "⬇ 存到本地"}
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              try {
                void navigator.clipboard?.writeText(current.rawUrl);
                onNotice?.("已复制原图路径/链接");
              } catch {
                // ignore
              }
            }}
            className="rounded border border-[#C5A265]/40 bg-[#2E2522] px-2 py-0.5 text-[11px] text-[#EDE2CD] hover:border-[#E5C687] cursor-pointer"
            title={current.rawUrl}
          >
            复制地址
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded border border-[#C5A265]/45 bg-[#3D272A] px-2.5 py-0.5 text-[11px] text-[#FBF2E3] hover:bg-[#572E34] cursor-pointer"
          >
            关闭 (Esc)
          </button>
        </div>
      </div>

      {/* Main Image Stage */}
      <div
        onClick={(e) => e.stopPropagation()}
        className="relative flex min-h-0 w-full flex-1 items-center justify-center overflow-auto py-3"
      >
        {items.length > 1 && (
          <button
            type="button"
            onClick={() => onChangeIndex((clampedIndex - 1 + items.length) % items.length)}
            aria-label="上一张"
            className="fixed left-5 top-1/2 z-20 -translate-y-1/2 flex h-11 w-11 items-center justify-center rounded-full border border-[#C5A265]/50 bg-[#211B1A]/82 text-xl text-[#F5E4C2] hover:bg-[#3A2D24] cursor-pointer"
          >
            ‹
          </button>
        )}

        {failed ? (
          <div className="rounded-xl border border-[#C5A265]/45 bg-[#251E1D] px-6 py-5 text-center text-[12.5px] text-[#E6D6BC]">
            <div>▲ 当前图片暂不可达（可能是外链图床受限）</div>
            <div className="mt-1 max-w-[460px] truncate font-mono text-[11px] text-[#A89882]">
              {current.rawUrl}
            </div>
            <button
              type="button"
              onClick={() => {
                setFailed(false);
                setRetryNonce((n) => n + 1);
              }}
              className="mt-3 rounded-md bg-[#9E3B49] px-3 py-1 text-[11.5px] text-[#FDF8EE] hover:bg-[#842D39] cursor-pointer"
            >
              ↻ 重新加载
            </button>
          </div>
        ) : (
          <img
            src={effectiveSrc}
            alt={current.title}
            onClick={() => setZoomed((v) => !v)}
            onError={() => setFailed(true)}
            className={`rounded-xl border border-[#C5A265]/45 shadow-2xl transition-transform duration-200 ${
              zoomed
                ? "max-w-none max-h-none cursor-zoom-out"
                : "max-h-[82vh] max-w-[90vw] object-contain cursor-zoom-in"
            }`}
          />
        )}

        {items.length > 1 && (
          <button
            type="button"
            onClick={() => onChangeIndex((clampedIndex + 1) % items.length)}
            aria-label="下一张"
            className="fixed right-5 top-1/2 z-20 -translate-y-1/2 flex h-11 w-11 items-center justify-center rounded-full border border-[#C5A265]/50 bg-[#211B1A]/82 text-xl text-[#F5E4C2] hover:bg-[#3A2D24] cursor-pointer"
          >
            ›
          </button>
        )}
      </div>

      <div className="text-[11px] text-[#CBB894]">
        点击空白处或按 Esc 关闭 · 左右方向键切换图片 · 点击图片缩放
      </div>
    </div>
  );
};

interface GalleryTileProps {
  item: CardGalleryItem;
  onOpen: () => void;
}

const GalleryThumbTile: React.FC<GalleryTileProps> = React.memo(({ item, onOpen }) => {
  const [failed, setFailed] = useState(false);
  const [retryNonce, setRetryNonce] = useState(0);

  useEffect(() => {
    setFailed(false);
    setRetryNonce(0);
  }, [item.src]);

  const src =
    retryNonce > 0 && /^https?:\/\//i.test(item.src)
      ? `${item.src}${item.src.includes("?") ? "&" : "?"}_r=${retryNonce}`
      : item.src;

  return (
    <div className="group flex flex-col overflow-hidden rounded-[9px] border border-[#DFCCA8] bg-[#FFFDF8] shadow-[0_2px_8px_rgba(72,54,34,0.06)] transition-all hover:border-[#B08A4E] hover:shadow-[0_6px_16px_rgba(72,54,34,0.12)]">
      <div className="relative aspect-[4/3] w-full overflow-hidden bg-[#F2E9D7]">
        {failed ? (
          <div className="flex h-full w-full flex-col items-center justify-center gap-1.5 px-2 text-center text-[10.5px] text-[#8A6B4A]">
            <span>外链图床暂不可达</span>
            <button
              type="button"
              onClick={() => {
                setFailed(false);
                setRetryNonce((n) => n + 1);
              }}
              className="rounded border border-[#C5A265]/65 bg-[#FFFBF2] px-2 py-0.5 text-[10px] text-[#5C3D1E] hover:border-[#9E3B49] cursor-pointer"
            >
              ↻ 重试
            </button>
          </div>
        ) : (
          <button
            type="button"
            onClick={onOpen}
            className="block h-full w-full cursor-zoom-in"
            title={`点击全屏赏阅：${item.title}`}
          >
            <img
              src={src}
              alt={item.title}
              loading="lazy"
              decoding="async"
              onError={() => setFailed(true)}
              className="h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.03]"
            />
          </button>
        )}
        <span
          className={`pointer-events-none absolute left-1.5 top-1.5 rounded px-1.5 py-[1px] text-[9.5px] font-medium shadow-xs ${
            item.isLocal
              ? "bg-[#2C4E34]/85 text-[#F4FBF5]"
              : item.source === "session_unlocked"
                ? "bg-[#8A2F3D]/85 text-[#FDF6EE]"
                : "bg-[#2A2019]/76 text-[#F5E7CE]"
          }`}
        >
          {item.isLocal ? "本地" : item.sourceLabel}
        </span>
      </div>
      <button
        type="button"
        onClick={onOpen}
        className="flex flex-col px-2 py-1.5 text-left cursor-pointer"
      >
        <span className="truncate text-[11px] font-medium text-[#2E2118]">{item.title}</span>
        <span className="truncate text-[9.5px] text-[#8B765B]">
          {item.groupName || item.sourceLabel}
        </span>
      </button>
    </div>
  );
});

export interface TheaterGalleryDownloadProgress {
  running: boolean;
  total: number;
  done: number;
  downloaded: number;
  skipped: number;
  failed: number;
  lastError?: string | null;
}

export interface TheaterGalleryModalProps {
  open: boolean;
  lightboxOpen?: boolean;
  cardName: string;
  items: CardGalleryItem[];
  localScan: TheaterCardGalleryScan | null;
  loadingLocal?: boolean;
  autoCacheEnabled?: boolean;
  downloadProgress?: TheaterGalleryDownloadProgress | null;
  onToggleAutoCache?: (next: boolean) => void;
  onDownloadRemoteUrls?: (urls: string[]) => Promise<void>;
  onCancelDownload?: () => void;
  onBindLocalDir: (dirPath: string | null) => Promise<void>;
  onOpenLocalDir: () => Promise<void>;
  onRefreshLocal: () => Promise<void>;
  onOpenLightbox: (list: CardGalleryItem[], idx: number) => void;
  onClose: () => void;
}

const PAGE_SIZE = 36;

export const TheaterGalleryModal: React.FC<TheaterGalleryModalProps> = ({
  open,
  lightboxOpen = false,
  cardName,
  items,
  localScan,
  loadingLocal = false,
  autoCacheEnabled = false,
  downloadProgress = null,
  onToggleAutoCache,
  onDownloadRemoteUrls,
  onCancelDownload,
  onBindLocalDir,
  onOpenLocalDir,
  onRefreshLocal,
  onOpenLightbox,
  onClose,
}) => {
  const [activeTab, setActiveTab] = useState<"all" | CardGalleryItemSource>("all");
  const [search, setSearch] = useState("");
  const [visibleLimit, setVisibleLimit] = useState(PAGE_SIZE);
  const [dirInput, setDirInput] = useState("");
  const [savingDir, setSavingDir] = useState(false);

  useEffect(() => {
    if (!open) return;
    setDirInput(localScan?.customDir ?? "");
  }, [open, localScan?.customDir]);

  useEffect(() => {
    setVisibleLimit(PAGE_SIZE);
  }, [activeTab, search, open]);

  useEffect(() => {
    if (!open || lightboxOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open, lightboxOpen, onClose]);

  const counts = useMemo(() => {
    const c = { all: items.length, session_unlocked: 0, card_assets: 0, local_pack: 0, expressions: 0 };
    for (const item of items) {
      c[item.source] += 1;
    }
    return c;
  }, [items]);

  const uncachedRemoteUrls = useMemo(() => {
    const set = new Set<string>();
    for (const item of items) {
      if (!item.isLocal && /^https?:\/\//i.test(item.rawUrl)) {
        set.add(item.rawUrl);
      }
    }
    return Array.from(set);
  }, [items]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return items.filter((item) => {
      if (activeTab !== "all" && item.source !== activeTab) return false;
      if (!q) return true;
      return (
        item.title.toLowerCase().includes(q) ||
        (item.groupName ?? "").toLowerCase().includes(q) ||
        item.rawUrl.toLowerCase().includes(q)
      );
    });
  }, [items, activeTab, search]);

  if (!open) return null;

  const visibleItems = filtered.slice(0, visibleLimit);

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`卡内图库 · ${cardName}`}
      onClick={onClose}
      className="fixed inset-0 z-[72] flex items-center justify-center bg-[#231910]/48 p-4 backdrop-blur-[2px]"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="parchment-page theater-subpanel flex h-[min(86vh,780px)] w-[min(94vw,1060px)] flex-col overflow-hidden rounded-[14px] border border-[#C5A265]/75 shadow-[0_24px_60px_rgba(38,24,12,0.34)] text-[#2F231D]"
      >
        {/* Header */}
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[#D6BE94] bg-[#F5ECDA]/92 px-4 py-3">
          <div className="flex min-w-0 items-center gap-2">
            <h3
              style={{ fontFamily: "var(--font-display)" }}
              className="truncate text-[15px] font-semibold text-[#2B1F16]"
            >
              ✦ 卡内图库 · {cardName}
            </h3>
            <span className="shrink-0 rounded-full border border-[#C5A265]/55 bg-[#FBF6EA] px-2 py-0.5 text-[10.5px] text-[#7A5926]">
              共 {items.length} 张
            </span>
          </div>
          <div className="flex items-center gap-2">
            <input
              type="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="检索图名 / 分组 / 文件名……"
              className="grimoire-ledger-input !w-[200px] !py-1 !text-[11.5px]"
            />
            <button
              type="button"
              onClick={onClose}
              className="rounded-md px-2 py-1 text-xs text-[#6E5C48] hover:bg-[#EAE0CA] hover:text-[#2B1F16] cursor-pointer"
            >
              关闭 ✕
            </button>
          </div>
        </div>

        {/* Local Image Pack Binding Bar */}
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[#E4D4B5] bg-[#FAF4E7]/90 px-4 py-2 text-[11px]">
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
            <span className="shrink-0 font-semibold text-[#5E4325]">
              本地图包（离线优先替代外链）：
            </span>
            <input
              type="text"
              value={dirInput}
              onChange={(e) => setDirInput(e.target.value)}
              placeholder={
                localScan?.defaultDir
                  ? `默认：${localScan.defaultDir}`
                  : "输入或粘贴本地图片文件夹路径"
              }
              className="min-w-[200px] flex-1 rounded border border-[#D4BE95] bg-[#FFFDF8] px-2 py-1 font-mono text-[10.5px] text-[#2F231D] focus:border-[#9E3B49] focus:outline-none"
            />
            <GrimoireButton
              variant="seal"
              size="xs"
              disabled={savingDir || !dirInput.trim()}
              onClick={async () => {
                setSavingDir(true);
                try {
                  await onBindLocalDir(dirInput.trim());
                } finally {
                  setSavingDir(false);
                }
              }}
            >
              绑定目录
            </GrimoireButton>
            {localScan?.customDir && (
              <GrimoireButton
                variant="parchment"
                size="xs"
                disabled={savingDir}
                onClick={async () => {
                  setSavingDir(true);
                  try {
                    setDirInput("");
                    await onBindLocalDir(null);
                  } finally {
                    setSavingDir(false);
                  }
                }}
              >
                恢复默认
              </GrimoireButton>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            {onToggleAutoCache && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onToggleAutoCache(!autoCacheEnabled);
                }}
                title="开启后，正文里实际浏览加载成功的外链插图会自动顺手保存到本卡本地图包目录（避免全量爬图占空间）"
                className={`rounded-md border px-2 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
                  autoCacheEnabled
                    ? "border-[#4B6B4F]/60 bg-[#E6F1E6] font-medium text-[#2A4E2F]"
                    : "border-[#D4BE95] bg-[#FFFDF8] text-[#6B5741] hover:border-[#A88652]"
                }`}
              >
                {autoCacheEnabled ? "● 看过即存：开" : "○ 看过即存：关"}
              </button>
            )}
            {onDownloadRemoteUrls && uncachedRemoteUrls.length > 0 && (
              downloadProgress?.running ? (
                <GrimoireButton
                  variant="parchment"
                  size="xs"
                  onClick={() => onCancelDownload?.()}
                >
                  ■ 停止 ({downloadProgress.done}/{downloadProgress.total})
                </GrimoireButton>
              ) : (
                <GrimoireButton
                  variant="seal"
                  size="xs"
                  onClick={() => void onDownloadRemoteUrls(uncachedRemoteUrls)}
                  title="将本卡尚未离线的外链插图按 4 并发限速拉取并保存到本地图包目录（已有文件自动跳过）"
                >
                  ⬇ 一键离线保存 ({uncachedRemoteUrls.length})
                </GrimoireButton>
              )
            )}
            <GrimoireButton
              variant="parchment"
              size="xs"
              onClick={() => void onOpenLocalDir()}
              title="在系统资源管理器中打开本卡图包目录（不存在将自动创建），把图片放进去即可离线加载"
            >
              打开文件夹
            </GrimoireButton>
            <GrimoireButton
              variant="parchment"
              size="xs"
              disabled={loadingLocal}
              onClick={() => void onRefreshLocal()}
            >
              {loadingLocal ? "扫描中…" : `↻ 扫描 (${localScan?.files.length ?? 0})`}
            </GrimoireButton>
          </div>
        </div>

        {/* Live Offline Download Progress Banner */}
        {downloadProgress && (downloadProgress.running || downloadProgress.done > 0) && (
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[#E4D4B5] bg-[#F4EAD5]/90 px-4 py-1.5 text-[11px] text-[#5B4326]">
            <div className="flex min-w-0 items-center gap-2">
              <span className={downloadProgress.running ? "animate-pulse text-[#9E3B49]" : "text-[#2E5B34]"}>
                {downloadProgress.running ? "⬇ 正在离线拉取：" : "✓ 最近离线拉取完成："}
              </span>
              <span className="font-mono">
                {downloadProgress.done}/{downloadProgress.total}
              </span>
              <span>
                （新存 {downloadProgress.downloaded} · 跳过 {downloadProgress.skipped}
                {downloadProgress.failed > 0 ? ` · 失败 ${downloadProgress.failed}` : ""}）
              </span>
            </div>
            {downloadProgress.lastError && (
              <span className="max-w-[360px] truncate text-[10.5px] text-[#8E3522]" title={downloadProgress.lastError}>
                失败示例：{downloadProgress.lastError}
              </span>
            )}
          </div>
        )}

        {/* Category Tabs */}
        <div className="flex shrink-0 items-center gap-1.5 border-b border-[#E6D7BC] bg-[#F8F1E3]/80 px-4 py-2 text-[11.5px]">
          {(
            [
              { id: "all", label: "全部", count: counts.all },
              { id: "session_unlocked", label: "本篇已出现", count: counts.session_unlocked },
              { id: "card_assets", label: "卡内图源", count: counts.card_assets },
              { id: "local_pack", label: "本地图包", count: counts.local_pack },
              { id: "expressions", label: "立绘差分", count: counts.expressions },
            ] as const
          ).map((tab) => {
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setActiveTab(tab.id);
                }}
                className={`rounded-full border px-2.5 py-0.5 transition-colors cursor-pointer ${
                  active
                    ? "border-[#9E3B49]/65 bg-[#9E3B49] font-medium text-[#FDF8EE]"
                    : "border-[#D6C19A] bg-[#FFFDF7] text-[#614D39] hover:border-[#A88652]"
                }`}
              >
                {tab.label} ({tab.count})
              </button>
            );
          })}
        </div>

        {/* Paginated Lazy Grid */}
        <div className="theater-scroll min-h-0 flex-1 overflow-y-auto p-4">
          {visibleItems.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center gap-2 text-center text-[12.5px] text-[#7D6A52]">
              <div>当前分类下暂无图片。</div>
              <div className="max-w-[460px] text-[11px] text-[#948066]">
                提示：你可以点击上方「打开文件夹」将下载好的酒馆离线图包放入本卡目录，正文里同名外链图也将自动优先走本地秒开。
              </div>
            </div>
          ) : (
            <>
              <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
                {visibleItems.map((item, idx) => (
                  <GalleryThumbTile
                    key={item.id}
                    item={item}
                    onOpen={() => {
                      theaterFoley.playClick("brass");
                      onOpenLightbox(filtered, idx);
                    }}
                  />
                ))}
              </div>
              {filtered.length > visibleLimit && (
                <div className="mt-4 flex justify-center">
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setVisibleLimit((n) => n + PAGE_SIZE);
                    }}
                  >
                    加载更多（剩余 {filtered.length - visibleLimit} 张）
                  </GrimoireButton>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
};
