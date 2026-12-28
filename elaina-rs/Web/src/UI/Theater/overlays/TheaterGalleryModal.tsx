import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { SandboxProxyCacheStats } from "../../../Service/commandBus";
import type { TheaterCardGalleryScan } from "../../../Service/theaterApi";
import {
  getSandboxProxyCacheStats,
  purgeSandboxProxyCache,
} from "../../../Service/theaterBridgeHost";
import {
  isTheaterProxyUrl,
  resolveTheaterImageUrl,
  stripInternalRetryParams,
} from "../../../Service/theaterMediaProxy";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import type { CardGalleryItem, CardGalleryItemSource } from "../cardGallery";

// ── Resilient Remote Gallery Image Loader (Bounded Concurrency + Retry Backoff + Proxy Fallback) ──

const MAX_CONCURRENT_REMOTE_LOADS = 5;
const REMOTE_RETRY_DELAYS_MS = [450, 1100] as const;
const REMOTE_SLOT_SAFETY_TIMEOUT_MS = 12_000;
const LOADED_REMOTE_URL_CACHE_MAX = 2000;

let activeRemoteLoads = 0;
const remoteLoadWaiters: Array<() => void> = [];
const loadedRemoteUrls = new Set<string>();

function rememberLoadedRemoteUrl(url: string): void {
  if (loadedRemoteUrls.has(url)) return;
  if (loadedRemoteUrls.size >= LOADED_REMOTE_URL_CACHE_MAX) {
    const oldest = loadedRemoteUrls.values().next().value;
    if (oldest !== undefined) loadedRemoteUrls.delete(oldest);
  }
  loadedRemoteUrls.add(url);
}

function drainRemoteLoadQueue(): void {
  while (activeRemoteLoads < MAX_CONCURRENT_REMOTE_LOADS && remoteLoadWaiters.length > 0) {
    const next = remoteLoadWaiters.shift();
    if (!next) break;
    activeRemoteLoads += 1;
    next();
  }
}

function acquireRemoteImageSlot(onGrant: () => void): () => void {
  let granted = false;
  let released = false;
  let safetyTimer: number | null = null;

  const release = () => {
    if (released) return;
    released = true;
    if (safetyTimer !== null) {
      window.clearTimeout(safetyTimer);
      safetyTimer = null;
    }
    if (granted) {
      activeRemoteLoads = Math.max(0, activeRemoteLoads - 1);
      drainRemoteLoadQueue();
    } else {
      const idx = remoteLoadWaiters.indexOf(grant);
      if (idx !== -1) remoteLoadWaiters.splice(idx, 1);
    }
  };

  const grant = () => {
    if (released) {
      activeRemoteLoads = Math.max(0, activeRemoteLoads - 1);
      drainRemoteLoadQueue();
      return;
    }
    granted = true;
    safetyTimer = window.setTimeout(() => {
      release();
    }, REMOTE_SLOT_SAFETY_TIMEOUT_MS);
    onGrant();
  };

  if (activeRemoteLoads < MAX_CONCURRENT_REMOTE_LOADS) {
    activeRemoteLoads += 1;
    grant();
  } else {
    remoteLoadWaiters.push(grant);
  }

  return release;
}

// Stage progression for remote http(s):// images (proxy-first persistent disk cache):
//   Stage 0 -> Tauri `elaina-sandbox` `/proxy?url=...` FIRST (instant disk hit + caches on miss;
//              manual retry passes `bypassCache: true` so backend refetches cleanly without
//              putting `_r=` inside `url=`)
//   Stage 1 -> direct raw URL fallback (`referrerPolicy="no-referrer"`) on proxy error
//   failed  -> terminal error state with manual retry button
const PROXY_STAGE = 0;
const DIRECT_FALLBACK_STAGE = 1;

function useResilientGalleryImage(params: {
  src: string;
  rawUrl: string;
  isLocal: boolean;
  throttled: boolean;
  enabled?: boolean;
  cardId?: string;
}) {
  const { src, rawUrl, isLocal, throttled, enabled = true, cardId } = params;
  const targetRemoteUrl = useMemo(() => stripInternalRetryParams(rawUrl || src), [rawUrl, src]);
  const isRemoteHttp = !isLocal && /^https?:\/\//i.test(targetRemoteUrl);

  const [stage, setStage] = useState(PROXY_STAGE);
  const [manualNonce, setManualNonce] = useState(0);
  const [waitingBackoff, setWaitingBackoff] = useState(false);
  const [failed, setFailed] = useState(false);
  const [slotReady, setSlotReady] = useState(
    () => !throttled || !isRemoteHttp || loadedRemoteUrls.has(targetRemoteUrl),
  );

  const releaseSlotRef = useRef<(() => void) | null>(null);
  const backoffTimerRef = useRef<number | null>(null);

  const primaryResolvedSrc = useMemo(() => {
    if (!isRemoteHttp) return src;
    return resolveTheaterImageUrl(targetRemoteUrl, {
      bypassCache: manualNonce > 0,
      retryNonce: manualNonce > 0 ? manualNonce : undefined,
      cardId,
    });
  }, [isRemoteHttp, src, targetRemoteUrl, manualNonce, cardId]);

  const primaryIsProxy = isRemoteHttp && isTheaterProxyUrl(primaryResolvedSrc);

  const releaseCurrentSlot = () => {
    if (releaseSlotRef.current) {
      const fn = releaseSlotRef.current;
      releaseSlotRef.current = null;
      fn();
    }
  };

  useEffect(() => {
    if (backoffTimerRef.current !== null) {
      window.clearTimeout(backoffTimerRef.current);
      backoffTimerRef.current = null;
    }
    releaseCurrentSlot();
    setStage(PROXY_STAGE);
    setWaitingBackoff(false);
    setFailed(false);
    setSlotReady(!throttled || !isRemoteHttp || loadedRemoteUrls.has(targetRemoteUrl));
  }, [src, targetRemoteUrl, isLocal, throttled, isRemoteHttp]);

  useEffect(() => {
    if (!throttled || !isRemoteHttp || failed || waitingBackoff) return;
    if (!enabled) {
      releaseCurrentSlot();
      setSlotReady(false);
      return;
    }
    if (loadedRemoteUrls.has(targetRemoteUrl) && stage === PROXY_STAGE && manualNonce === 0) {
      setSlotReady(true);
      return;
    }
    setSlotReady(false);
    let cancelled = false;
    const release = acquireRemoteImageSlot(() => {
      if (!cancelled) setSlotReady(true);
    });
    releaseSlotRef.current = release;
    return () => {
      cancelled = true;
      release();
      if (releaseSlotRef.current === release) {
        releaseSlotRef.current = null;
      }
    };
  }, [throttled, isRemoteHttp, enabled, targetRemoteUrl, stage, manualNonce, failed, waitingBackoff]);

  useEffect(
    () => () => {
      if (backoffTimerRef.current !== null) {
        window.clearTimeout(backoffTimerRef.current);
        backoffTimerRef.current = null;
      }
      releaseCurrentSlot();
    },
    [],
  );

  const handleLoad = () => {
    releaseCurrentSlot();
    if (isRemoteHttp) {
      rememberLoadedRemoteUrl(targetRemoteUrl);
    }
  };

  const handleError = () => {
    releaseCurrentSlot();
    if (!isRemoteHttp) {
      setFailed(true);
      return;
    }
    if (primaryIsProxy && stage === PROXY_STAGE) {
      // Proxy failed -> fall back once to direct raw URL without modifying query tokens.
      setStage(DIRECT_FALLBACK_STAGE);
      return;
    }
    if (!primaryIsProxy && stage < REMOTE_RETRY_DELAYS_MS.length) {
      // Plain browser preview without proxy -> short backoff direct retry.
      const delayMs = REMOTE_RETRY_DELAYS_MS[stage] ?? 600;
      setWaitingBackoff(true);
      backoffTimerRef.current = window.setTimeout(() => {
        backoffTimerRef.current = null;
        setWaitingBackoff(false);
        setStage((s) => s + 1);
      }, delayMs);
      return;
    }
    setFailed(true);
  };

  const retryManually = () => {
    if (backoffTimerRef.current !== null) {
      window.clearTimeout(backoffTimerRef.current);
      backoffTimerRef.current = null;
    }
    releaseCurrentSlot();
    setFailed(false);
    setWaitingBackoff(false);
    setStage(PROXY_STAGE);
    setManualNonce((n) => n + 1);
  };

  const usingProxy = primaryIsProxy && stage === PROXY_STAGE;
  const effectiveSrc = !isRemoteHttp
    ? src
    : usingProxy
      ? primaryResolvedSrc
      : targetRemoteUrl;

  const readyToRender =
    !failed && !waitingBackoff && (!throttled || !isRemoteHttp || enabled) && slotReady;

  return {
    effectiveSrc,
    attemptKey: `${stage}:${manualNonce}`,
    usingProxy,
    failed,
    readyToRender,
    isRetrying: !failed && (waitingBackoff || stage > PROXY_STAGE),
    handleLoad,
    handleError,
    retryManually,
  };
}

export interface TheaterLightboxOverlayProps {
  items: CardGalleryItem[];
  index: number;
  cardId?: string;
  onChangeIndex: (nextIndex: number) => void;
  onClose: () => void;
  onNotice?: (msg: string) => void;
  onSaveToLocal?: (url: string) => Promise<void>;
}

export const TheaterLightboxOverlay: React.FC<TheaterLightboxOverlayProps> = ({
  items,
  index,
  cardId,
  onChangeIndex,
  onClose,
  onNotice,
  onSaveToLocal,
}) => {
  const [zoomed, setZoomed] = useState(false);
  const [isPanning, setIsPanning] = useState(false);
  const [savingSingle, setSavingSingle] = useState(false);
  const stageScrollRef = useRef<HTMLDivElement | null>(null);
  const panStateRef = useRef<{
    active: boolean;
    pointerId: number | null;
    startX: number;
    startY: number;
    startScrollLeft: number;
    startScrollTop: number;
    moved: boolean;
  }>({
    active: false,
    pointerId: null,
    startX: 0,
    startY: 0,
    startScrollLeft: 0,
    startScrollTop: 0,
    moved: false,
  });
  const suppressNextClickRef = useRef(false);

  const clampedIndex = Math.max(0, Math.min(items.length - 1, index));
  const current = items[clampedIndex];

  const imgState = useResilientGalleryImage({
    src: current?.src ?? "",
    rawUrl: current?.rawUrl ?? "",
    isLocal: current?.isLocal ?? true,
    throttled: false,
    cardId,
  });

  const centerStageScroll = useCallback(() => {
    const el = stageScrollRef.current;
    if (!el) return;
    el.scrollLeft = Math.max(0, Math.round((el.scrollWidth - el.clientWidth) / 2));
    el.scrollTop = Math.max(0, Math.round((el.scrollHeight - el.clientHeight) / 2));
  }, []);

  useEffect(() => {
    setZoomed(false);
    setIsPanning(false);
    panStateRef.current.active = false;
    panStateRef.current.moved = false;
    suppressNextClickRef.current = false;
  }, [clampedIndex, current?.src]);

  useEffect(() => {
    const el = stageScrollRef.current;
    if (!el) return;
    if (!zoomed) {
      el.scrollLeft = 0;
      el.scrollTop = 0;
      setIsPanning(false);
      panStateRef.current.active = false;
      return;
    }
    let raf2 = 0;
    const raf1 = window.requestAnimationFrame(() => {
      centerStageScroll();
      raf2 = window.requestAnimationFrame(() => {
        centerStageScroll();
      });
    });
    return () => {
      window.cancelAnimationFrame(raf1);
      if (raf2) window.cancelAnimationFrame(raf2);
    };
  }, [zoomed, clampedIndex, imgState.effectiveSrc, centerStageScroll]);

  const handleStagePointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!zoomed || e.button !== 0) return;
      const stage = stageScrollRef.current;
      if (!stage) return;
      if ((e.target as HTMLElement | null)?.closest("button")) return;
      panStateRef.current = {
        active: true,
        pointerId: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        startScrollLeft: stage.scrollLeft,
        startScrollTop: stage.scrollTop,
        moved: false,
      };
      setIsPanning(true);
      try {
        stage.setPointerCapture(e.pointerId);
      } catch {
        // ignore pointer capture failures
      }
    },
    [zoomed],
  );

  const handleStagePointerMove = useCallback((e: React.PointerEvent<HTMLDivElement>) => {
    const state = panStateRef.current;
    if (!state.active) return;
    const stage = stageScrollRef.current;
    if (!stage) return;
    const dx = e.clientX - state.startX;
    const dy = e.clientY - state.startY;
    if (!state.moved && Math.hypot(dx, dy) > 5) {
      state.moved = true;
    }
    if (state.moved) {
      stage.scrollLeft = state.startScrollLeft - dx;
      stage.scrollTop = state.startScrollTop - dy;
    }
  }, []);

  const endStagePan = useCallback((e: React.PointerEvent<HTMLDivElement>) => {
    const state = panStateRef.current;
    if (!state.active) return;
    const wasDragged = state.moved;
    const pointerId = state.pointerId;
    state.active = false;
    state.pointerId = null;
    state.moved = false;
    setIsPanning(false);
    if (wasDragged) {
      suppressNextClickRef.current = true;
      window.setTimeout(() => {
        suppressNextClickRef.current = false;
      }, 60);
    }
    if (pointerId !== null) {
      try {
        stageScrollRef.current?.releasePointerCapture(pointerId);
      } catch {
        // ignore
      }
    }
    void e;
  }, []);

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
        className="flex w-full max-w-[1160px] items-center justify-between gap-3 rounded-xl border border-[#C5A265]/35 bg-[#221C1B]/85 px-4 py-2.5 text-[12.5px]"
      >
        <div className="flex min-w-0 items-center gap-2.5">
          <span className="shrink-0 rounded border border-[#C5A265]/50 bg-[#3B2E22] px-2 py-0.5 text-[11.5px] text-[#E9CC8E]">
            {current.isLocal ? "本地" : current.sourceLabel}
          </span>
          <span className="truncate text-[13.5px] font-semibold text-[#FAF4E8]">{current.title}</span>
          {current.groupName && (
            <span className="hidden sm:inline truncate text-[12px] text-[#BFB29C]">
              · {current.groupName}
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {items.length > 1 && (
            <span className="font-mono text-[12px] text-[#D4C3A3]">
              {clampedIndex + 1} / {items.length}
            </span>
          )}
          <button
            type="button"
            onClick={() => setZoomed((v) => !v)}
            className="rounded border border-[#C5A265]/40 bg-[#2E2522] px-2.5 py-1 text-[12.5px] text-[#EDE2CD] hover:border-[#E5C687] cursor-pointer"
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
              className="rounded border border-[#5B8A63]/60 bg-[#243928] px-2.5 py-1 text-[12.5px] text-[#DCF5E0] hover:bg-[#2F4C34] disabled:opacity-50 cursor-pointer"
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
            className="rounded border border-[#C5A265]/40 bg-[#2E2522] px-2.5 py-1 text-[12.5px] text-[#EDE2CD] hover:border-[#E5C687] cursor-pointer"
            title={current.rawUrl}
          >
            复制地址
          </button>
          <button
            type="button"
            onClick={onClose}
            className="rounded border border-[#C5A265]/45 bg-[#3D272A] px-3 py-1 text-[12.5px] text-[#FBF2E3] hover:bg-[#572E34] cursor-pointer"
          >
            关闭 (Esc)
          </button>
        </div>
      </div>

      {/* Main Image Stage */}
      <div
        ref={stageScrollRef}
        onClick={(e) => {
          e.stopPropagation();
          if (suppressNextClickRef.current) {
            suppressNextClickRef.current = false;
            return;
          }
          if (e.target === stageScrollRef.current) {
            onClose();
          }
        }}
        onPointerDown={handleStagePointerDown}
        onPointerMove={handleStagePointerMove}
        onPointerUp={endStagePan}
        onPointerCancel={endStagePan}
        className={`relative flex min-h-0 w-full flex-1 overflow-auto py-3 ${
          zoomed ? (isPanning ? "cursor-grabbing select-none" : "cursor-grab select-none") : ""
        }`}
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

        {imgState.failed ? (
          <div className="m-auto shrink-0 rounded-xl border border-[#C5A265]/45 bg-[#251E1D] px-6 py-5 text-center text-[13px] text-[#E6D6BC]">
            <div>▲ 当前图片暂不可达（可能是外链图床受限）</div>
            <div className="mt-1.5 max-w-[460px] truncate font-mono text-[12px] text-[#A89882]">
              {current.rawUrl}
            </div>
            <button
              type="button"
              onClick={imgState.retryManually}
              className="mt-3.5 rounded-md bg-[#9E3B49] px-3.5 py-1.5 text-[12.5px] text-[#FDF8EE] hover:bg-[#842D39] cursor-pointer"
            >
              ↻ 重新加载
            </button>
          </div>
        ) : !imgState.readyToRender ? (
          <div className="m-auto shrink-0 rounded-xl border border-[#C5A265]/30 bg-[#251E1D]/85 px-5 py-3 text-[12.5px] text-[#D8C7A8]">
            {imgState.usingProxy ? "正在经本地代理重试加载…" : "正在重试加载图片…"}
          </div>
        ) : (
          <img
            key={`${imgState.effectiveSrc}#${imgState.attemptKey}`}
            src={imgState.effectiveSrc}
            alt={current.title}
            draggable={false}
            referrerPolicy={imgState.usingProxy ? undefined : "no-referrer"}
            onClick={() => {
              if (suppressNextClickRef.current) {
                suppressNextClickRef.current = false;
                return;
              }
              setZoomed((v) => !v);
            }}
            onLoad={() => {
              imgState.handleLoad();
              if (zoomed) {
                window.requestAnimationFrame(() => centerStageScroll());
              }
            }}
            onError={imgState.handleError}
            className={`m-auto shrink-0 rounded-xl border border-[#C5A265]/45 shadow-2xl transition-transform duration-200 ${
              zoomed
                ? isPanning
                  ? "max-w-none max-h-none cursor-grabbing"
                  : "max-w-none max-h-none cursor-grab"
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

      <div className="text-[12px] text-[#CBB894]">
        点击空白处或按 Esc 关闭 · 左右方向键切换图片 · 点击图片缩放 · 放大后可拖拽平移
      </div>
    </div>
  );
};

interface GalleryTileProps {
  item: CardGalleryItem;
  cardId?: string;
  onOpen: () => void;
}

const GalleryThumbTile: React.FC<GalleryTileProps> = React.memo(({ item, cardId, onOpen }) => {
  const tileRef = useRef<HTMLDivElement | null>(null);
  const [nearViewport, setNearViewport] = useState(
    () => typeof IntersectionObserver === "undefined",
  );

  useEffect(() => {
    if (nearViewport || typeof IntersectionObserver === "undefined") return;
    const el = tileRef.current;
    if (!el) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          setNearViewport(true);
          observer.disconnect();
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [nearViewport]);

  const imgState = useResilientGalleryImage({
    src: item.src,
    rawUrl: item.rawUrl,
    isLocal: item.isLocal,
    throttled: true,
    enabled: nearViewport,
    cardId,
  });

  return (
    <div
      ref={tileRef}
      className="group flex flex-col overflow-hidden rounded-[9px] border border-[#DFCCA8] bg-[#FFFDF8] shadow-[0_2px_8px_rgba(72,54,34,0.06)] transition-all hover:border-[#B08A4E] hover:shadow-[0_6px_16px_rgba(72,54,34,0.12)]"
    >
      <div className="relative aspect-[4/3] w-full overflow-hidden bg-[#F2E9D7]">
        {imgState.failed ? (
          <div className="flex h-full w-full flex-col items-center justify-center gap-2 px-2.5 text-center text-[12px] text-[#8A6B4A]">
            <span>外链图床暂不可达</span>
            <button
              type="button"
              onClick={imgState.retryManually}
              className="rounded border border-[#C5A265]/65 bg-[#FFFBF2] px-2.5 py-1 text-[12px] text-[#5C3D1E] hover:border-[#9E3B49] cursor-pointer"
            >
              ↻ 重试
            </button>
          </div>
        ) : !imgState.readyToRender ? (
          <button
            type="button"
            onClick={onOpen}
            className="flex h-full w-full items-center justify-center bg-[#EFE4CE] text-[12px] text-[#9A8363] animate-pulse cursor-zoom-in"
            title={`点击全屏赏阅：${item.title}`}
          >
            {imgState.isRetrying ? "重试中…" : "排队加载…"}
          </button>
        ) : (
          <button
            type="button"
            onClick={onOpen}
            className="block h-full w-full cursor-zoom-in"
            title={`点击全屏赏阅：${item.title}`}
          >
            <img
              key={`${imgState.effectiveSrc}#${imgState.attemptKey}`}
              src={imgState.effectiveSrc}
              alt={item.title}
              referrerPolicy={imgState.usingProxy ? undefined : "no-referrer"}
              decoding="async"
              onLoad={imgState.handleLoad}
              onError={imgState.handleError}
              className="h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.03]"
            />
          </button>
        )}
        <span
          className={`pointer-events-none absolute left-2 top-2 rounded px-2 py-0.5 text-[11.5px] font-medium shadow-xs ${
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
        className="flex flex-col gap-0.5 px-2.5 py-2 text-left cursor-pointer"
      >
        <span className="truncate text-[12.5px] font-medium text-[#2E2118]">{item.title}</span>
        <span className="truncate text-[11.5px] text-[#8B765B]">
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
  const [dirSettingsOpen, setDirSettingsOpen] = useState(false);
  const [proxyCacheStats, setProxyCacheStats] = useState<SandboxProxyCacheStats | null>(null);
  const [loadingProxyStats, setLoadingProxyStats] = useState(false);
  const [purgingProxyCache, setPurgingProxyCache] = useState(false);
  const [proxyPurgeNotice, setProxyPurgeNotice] = useState<string | null>(null);
  const gridScrollRef = useRef<HTMLDivElement | null>(null);

  const refreshProxyCacheStats = useCallback(async () => {
    setLoadingProxyStats(true);
    try {
      const stats = await getSandboxProxyCacheStats();
      setProxyCacheStats(stats);
    } finally {
      setLoadingProxyStats(false);
    }
  }, []);

  useEffect(() => {
    if (!open || !dirSettingsOpen) return;
    setProxyPurgeNotice(null);
    void refreshProxyCacheStats();
  }, [open, dirSettingsOpen, refreshProxyCacheStats]);

  useEffect(() => {
    if (!open) return;
    setDirInput(localScan?.customDir ?? "");
  }, [open, localScan?.customDir]);

  useEffect(() => {
    setVisibleLimit(PAGE_SIZE);
    if (gridScrollRef.current) {
      gridScrollRef.current.scrollTop = 0;
    }
  }, [activeTab, search, open]);

  useEffect(() => {
    if (!open || lightboxOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        if (search) {
          setSearch("");
          return;
        }
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open, lightboxOpen, search, onClose]);

  const counts = useMemo(() => {
    const c = { all: items.length, session_unlocked: 0, card_assets: 0, local_pack: 0, expressions: 0 };
    for (const item of items) {
      c[item.source] += 1;
    }
    return c;
  }, [items]);

  const offlineStats = useMemo(() => {
    let localCount = 0;
    for (const item of items) {
      if (item.isLocal) localCount += 1;
    }
    return { localCount, totalCount: items.length };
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
      className="absolute inset-0 z-50 flex items-center justify-center bg-[#231910]/48 p-4 backdrop-blur-[2px]"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="parchment-page theater-subpanel flex h-[min(86vh,780px)] w-[min(94vw,1060px)] flex-col overflow-hidden rounded-[14px] border border-[#C5A265]/75 shadow-[0_24px_60px_rgba(38,24,12,0.34)] text-[#2F231D]"
      >
        {/* Header */}
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2.5 border-b border-[#D6BE94] bg-[#F5ECDA]/92 px-5 py-3">
          <div className="flex min-w-0 items-center gap-2.5">
            <h3
              style={{ fontFamily: "var(--font-display)" }}
              className="truncate text-[16px] font-semibold text-[#2B1F16]"
            >
              ✦ 卡内图库 · {cardName}
            </h3>
            <span className="shrink-0 rounded-full border border-[#C5A265]/55 bg-[#FBF6EA] px-2.5 py-0.5 text-[12px] text-[#7A5926]">
              共 {items.length} 张
            </span>
            {offlineStats.totalCount > 0 && (localScan !== null || offlineStats.localCount > 0) && (
              <span
                title={`本卡图库中已有 ${offlineStats.localCount} 张本地离线图片（共 ${offlineStats.totalCount} 张）`}
                className={`shrink-0 rounded-full border px-2.5 py-0.5 text-[12px] tabular-nums ${
                  offlineStats.localCount === offlineStats.totalCount
                    ? "border-[#4B6B4F]/50 bg-[#E6F1E6] text-[#2A4E2F]"
                    : "border-[#C5A265]/45 bg-[#FAF4E7] text-[#6E593F]"
                }`}
              >
                已离线 {offlineStats.localCount} / {offlineStats.totalCount}
              </span>
            )}
          </div>
          <div className="flex items-center gap-2.5">
            <input
              type="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape" && search) {
                  e.preventDefault();
                  e.stopPropagation();
                  setSearch("");
                }
              }}
              placeholder="检索图名 / 分组 / 文件名……"
              className="grimoire-ledger-input !w-[220px] !py-1.5 !text-[12.5px]"
            />
            <button
              type="button"
              onClick={onClose}
              className="rounded-md px-2.5 py-1 text-[12.5px] text-[#6E5C48] hover:bg-[#EAE0CA] hover:text-[#2B1F16] cursor-pointer"
            >
              关闭 ✕
            </button>
          </div>
        </div>

        {/* Unified Category Tabs + Offline Controls Bar */}
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2.5 border-b border-[#E6D7BC] bg-[#F8F1E3]/85 px-5 py-2.5">
          <div className="flex flex-wrap items-center gap-1.5 text-[12.5px]">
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
                  className={`rounded-full border px-3 py-1 transition-colors cursor-pointer ${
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

          <div className="flex shrink-0 flex-wrap items-center gap-2">
            {onToggleAutoCache && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onToggleAutoCache(!autoCacheEnabled);
                }}
                title="开启后，正文里实际浏览加载成功的外链插图会自动顺手保存到本卡本地图包目录（避免全量爬图占空间）"
                className={`rounded-md border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${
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
            <button
              type="button"
              aria-expanded={dirSettingsOpen}
              onClick={() => {
                theaterFoley.playClick("soft");
                setDirSettingsOpen((v) => !v);
              }}
              className={`rounded-md border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${
                dirSettingsOpen || localScan?.customDir
                  ? "border-[#9E3B49]/55 bg-[#F4E6D6] font-medium text-[#6C2E2C]"
                  : "border-[#D4BE95] bg-[#FFFDF8] text-[#5E4934] hover:border-[#A88652]"
              }`}
              title="展开或收起本地图包目录绑定、打开文件夹与手动扫描"
            >
              本地目录设置{localScan?.customDir ? " · 已绑" : ""} {dirSettingsOpen ? "▴" : "▾"}
            </button>
          </div>
        </div>

        {/* Collapsible Local Image Pack Directory Settings Strip */}
        {dirSettingsOpen && (
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2.5 border-b border-[#E4D4B5] bg-[#FAF4E7]/95 px-5 py-2.5 text-[12px]">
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
                className="min-w-[220px] flex-1 rounded border border-[#D4BE95] bg-[#FFFDF8] px-2.5 py-1.5 font-mono text-[12px] text-[#2F231D] focus:border-[#9E3B49] focus:outline-none"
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
            <div className="flex shrink-0 items-center gap-2">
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

            {/* Sandbox Proxy Cache (RAM + Persistent Disk) Stats & Purge */}
            <div className="flex w-full flex-wrap items-center justify-between gap-2 border-t border-[#E6D7BC]/80 pt-2 text-[11.5px] text-[#6B5741]">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-semibold text-[#5E4325]">代理媒体缓存：</span>
                {loadingProxyStats && !proxyCacheStats ? (
                  <span>读取中…</span>
                ) : proxyCacheStats ? (
                  <span className="font-mono tabular-nums">
                    内存 {(proxyCacheStats.ramBytes / (1024 * 1024)).toFixed(1)} MB ({proxyCacheStats.ramEntries} 项)
                    {proxyCacheStats.disk
                      ? ` · 磁盘 ${(proxyCacheStats.disk.totalBytes / (1024 * 1024)).toFixed(1)} / ${(proxyCacheStats.disk.maxBytes / (1024 * 1024)).toFixed(0)} MB (${proxyCacheStats.disk.entryCount} 项)`
                      : ""}
                  </span>
                ) : (
                  <span>当前运行环境未启用本地代理缓存</span>
                )}
                {proxyPurgeNotice && (
                  <span className="text-[#2A4E2F]">{proxyPurgeNotice}</span>
                )}
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                <GrimoireButton
                  variant="parchment"
                  size="xs"
                  disabled={loadingProxyStats || purgingProxyCache}
                  onClick={() => void refreshProxyCacheStats()}
                >
                  ↻ 刷新统计
                </GrimoireButton>
                <GrimoireButton
                  variant="parchment"
                  size="xs"
                  disabled={purgingProxyCache || !proxyCacheStats}
                  onClick={async () => {
                    setPurgingProxyCache(true);
                    setProxyPurgeNotice(null);
                    try {
                      const freed = await purgeSandboxProxyCache({ includeDisk: true });
                      setProxyPurgeNotice(
                        `已清理 ${(freed / (1024 * 1024)).toFixed(1)} MB 代理缓存`,
                      );
                      await refreshProxyCacheStats();
                    } finally {
                      setPurgingProxyCache(false);
                    }
                  }}
                  title="清空 elaina-sandbox 的内存与磁盘代理媒体缓存（不影响已绑定到本地图包的离线文件）"
                >
                  {purgingProxyCache ? "清理中…" : "清理代理缓存（含磁盘）"}
                </GrimoireButton>
              </div>
            </div>
          </div>
        )}

        {/* Live Offline Download Progress Banner */}
        {downloadProgress && (downloadProgress.running || downloadProgress.done > 0) && (
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[#E4D4B5] bg-[#F4EAD5]/90 px-5 py-2 text-[12px] text-[#5B4326]">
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
              <span className="max-w-[360px] truncate text-[12px] text-[#8E3522]" title={downloadProgress.lastError}>
                失败示例：{downloadProgress.lastError}
              </span>
            )}
          </div>
        )}

        {/* Paginated Lazy Grid */}
        <div
          ref={gridScrollRef}
          className="theater-scroll min-h-0 flex-1 overflow-y-auto p-5"
        >
          {visibleItems.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center gap-2 text-center text-[13.5px] text-[#7D6A52]">
              <div>当前分类下暂无图片。</div>
              <div className="max-w-[480px] text-[12px] leading-relaxed text-[#948066]">
                提示：你可以点击上方「本地目录设置 → 打开文件夹」将下载好的酒馆离线图包放入本卡目录，正文里同名外链图也将自动优先走本地秒开。
              </div>
            </div>
          ) : (
            <>
              <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5">
                {visibleItems.map((item, idx) => (
                  <GalleryThumbTile
                    key={item.id}
                    item={item}
                    cardId={localScan?.cardId}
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
