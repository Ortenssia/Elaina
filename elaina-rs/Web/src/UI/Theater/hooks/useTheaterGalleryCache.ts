import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  theaterApi,
  type TheaterCardGalleryScan,
  type TheaterCharacterCard,
  type TheaterSession,
} from "../../../Service/theaterApi";
import {
  collectCardGalleryItems,
  GALLERY_AUTO_CACHE_EVENT,
  isGalleryAutoCacheEnabled,
  LIGHTBOX_OPEN_EVENT,
  setActiveLocalGalleryFiles,
  type CardGalleryItem,
} from "../cardGallery";
import { sanitizeCardImageUrl, setActiveScriptCgGalleryForCard } from "../scriptCgGallery";
import type { TheaterGalleryDownloadProgress } from "../overlays/TheaterGalleryModal";

export interface UseTheaterGalleryCacheParams {
  activeCard: TheaterCharacterCard | null;
  activeSession: TheaterSession | null;
  activeCardIdRef: React.MutableRefObject<string | null>;
  onResetCardOverlays: () => void;
  showNotice: (msg: string) => void;
}

const GALLERY_COUNT_CACHE_MAX = 64;
const galleryCountCacheByKey = new Map<string, number>();

function setGalleryCountCache(key: string, count: number): void {
  if (galleryCountCacheByKey.has(key)) {
    galleryCountCacheByKey.delete(key);
  } else if (galleryCountCacheByKey.size >= GALLERY_COUNT_CACHE_MAX) {
    const oldest = galleryCountCacheByKey.keys().next().value;
    if (oldest !== undefined) galleryCountCacheByKey.delete(oldest);
  }
  galleryCountCacheByKey.set(key, count);
}

/**
 * Manages per-card local offline gallery scanning, chunked remote image downloading,
 * "看过即存" background auto-caching, and global inline-image lightbox routing.
 */
export function useTheaterGalleryCache({
  activeCard,
  activeSession,
  activeCardIdRef,
  onResetCardOverlays,
  showNotice,
}: UseTheaterGalleryCacheParams) {
  const [galleryOpen, setGalleryOpen] = useState(false);
  const [localGalleryScan, setLocalGalleryScan] = useState<TheaterCardGalleryScan | null>(null);
  const [loadingLocalGallery, setLoadingLocalGallery] = useState(false);
  const [galleryAutoCacheOn, setGalleryAutoCacheOn] = useState<boolean>(() =>
    isGalleryAutoCacheEnabled(),
  );
  const [galleryDownloadProgress, setGalleryDownloadProgress] =
    useState<TheaterGalleryDownloadProgress | null>(null);
  const [lightboxState, setLightboxState] = useState<{
    items: CardGalleryItem[];
    index: number;
  } | null>(null);

  const galleryDownloadCancelRef = useRef(false);
  const galleryDownloadRunIdRef = useRef(0);
  const galleryScanTokenRef = useRef(0);
  const autoCacheInFlightRef = useRef(0);
  const autoCachedUrlsRef = useRef<Set<string>>(new Set());
  const syncedCardIdRef = useRef<string | null>(activeCard?.id ?? null);
  const onResetCardOverlaysRef = useRef(onResetCardOverlays);
  onResetCardOverlaysRef.current = onResetCardOverlays;

  // Synchronously clear module-level local image overrides when switching cards so the first
  // render frame of the new card never resolves a matching filename from the previous card.
  const currentCardId = activeCard?.id ?? null;
  if (syncedCardIdRef.current !== currentCardId) {
    syncedCardIdRef.current = currentCardId;
    setActiveLocalGalleryFiles(null);
  }

  // Synchronously compute & publish the active card's script CG gallery index during render
  // so `[cg:...]` tokens resolve immediately on frame 0 without flashing raw text.
  const activeScriptCgGallery = useMemo(
    () => setActiveScriptCgGalleryForCard(activeCard),
    [activeCard],
  );

  // Never expose a stale scan belonging to a different card during the switch render frame.
  const effectiveLocalGalleryScan =
    localGalleryScan && currentCardId && localGalleryScan.cardId === currentCardId
      ? localGalleryScan
      : null;

  const refreshLocalGallery = useCallback(async (cardId?: string | null) => {
    const targetId = cardId ?? activeCardIdRef.current;
    const token = ++galleryScanTokenRef.current;
    if (!targetId) {
      setLocalGalleryScan(null);
      setActiveLocalGalleryFiles(null);
      return;
    }
    setLoadingLocalGallery(true);
    try {
      const scan = await theaterApi.listCardGalleryFiles(targetId);
      if (token !== galleryScanTokenRef.current || activeCardIdRef.current !== targetId) return;
      setLocalGalleryScan(scan);
      setActiveLocalGalleryFiles(scan);
    } catch {
      if (token !== galleryScanTokenRef.current || activeCardIdRef.current !== targetId) return;
      setLocalGalleryScan(null);
      setActiveLocalGalleryFiles(null);
    } finally {
      if (token === galleryScanTokenRef.current) {
        setLoadingLocalGallery(false);
      }
    }
  }, [activeCardIdRef]);

  useEffect(
    () => () => {
      setActiveScriptCgGalleryForCard(null);
      setActiveLocalGalleryFiles(null);
    },
    [],
  );

  useEffect(() => {
    galleryDownloadCancelRef.current = true;
    galleryDownloadRunIdRef.current += 1;
    setGalleryDownloadProgress(null);
    autoCachedUrlsRef.current.clear();
    setLightboxState(null);
    setGalleryOpen(false);
    onResetCardOverlaysRef.current();
    setLocalGalleryScan((prev) => (prev && prev.cardId === activeCard?.id ? prev : null));
    void refreshLocalGallery(activeCard?.id);
  }, [activeCard?.id, activeSession?.id, refreshLocalGallery]);

  const handleDownloadGalleryUrls = useCallback(
    async (urls: string[], showToast = true) => {
      const cardId = activeCardIdRef.current;
      if (!cardId || urls.length === 0) return;
      const unique = Array.from(
        new Set(
          urls
            .map((u) => sanitizeCardImageUrl(u))
            .filter((u): u is string => Boolean(u && /^https?:\/\//i.test(u))),
        ),
      );
      if (unique.length === 0) return;

      const runId = ++galleryDownloadRunIdRef.current;
      galleryDownloadCancelRef.current = false;
      const CHUNK = 24;
      let done = 0;
      let downloaded = 0;
      let skipped = 0;
      let failed = 0;
      let lastError: string | null = null;
      setGalleryDownloadProgress({
        running: true,
        total: unique.length,
        done: 0,
        downloaded: 0,
        skipped: 0,
        failed: 0,
        lastError: null,
      });

      const isStaleRun = () =>
        galleryDownloadRunIdRef.current !== runId || activeCardIdRef.current !== cardId;

      try {
        for (let i = 0; i < unique.length; i += CHUNK) {
          if (galleryDownloadCancelRef.current || isStaleRun()) break;
          const batch = unique.slice(i, i + CHUNK);
          const rep = await theaterApi.downloadCardGalleryImages(cardId, batch);
          if (isStaleRun()) return;
          done += batch.length;
          downloaded += rep.downloaded;
          skipped += rep.skipped;
          failed += rep.failed;
          if (rep.failures && rep.failures.length > 0) {
            lastError = rep.failures[0].reason;
          }
          if (rep.scan) {
            setLocalGalleryScan(rep.scan);
            setActiveLocalGalleryFiles(rep.scan);
          }
          setGalleryDownloadProgress({
            running: !galleryDownloadCancelRef.current && done < unique.length,
            total: unique.length,
            done,
            downloaded,
            skipped,
            failed,
            lastError,
          });
        }
      } catch (err) {
        if (isStaleRun()) return;
        failed += Math.max(1, unique.length - done);
        lastError = String(err);
      } finally {
        if (!isStaleRun()) {
          setGalleryDownloadProgress({
            running: false,
            total: unique.length,
            done,
            downloaded,
            skipped,
            failed,
            lastError,
          });
          if (showToast) {
            showNotice(
              galleryDownloadCancelRef.current
                ? `已中止拉取（已新存 ${downloaded} 张 · 跳过 ${skipped} 张）`
                : `离线拉取结束：新存 ${downloaded} 张 · 跳过 ${skipped} 张${failed > 0 ? ` · 失败 ${failed} 张` : ""}`,
            );
          }
        }
      }
    },
    [activeCardIdRef, showNotice],
  );

  // Background "看过即存" auto-cache listener for viewed inline & Shadow DOM images
  useEffect(() => {
    const onAutoCache = (ev: Event) => {
      const cardId = activeCardIdRef.current;
      if (!cardId || !isGalleryAutoCacheEnabled()) return;
      if (autoCacheInFlightRef.current >= 3) return;
      const rawUrl = (ev as CustomEvent<{ url?: string }>).detail?.url;
      const url = sanitizeCardImageUrl(rawUrl);
      if (!url || !/^https?:\/\//i.test(url)) return;
      if (autoCachedUrlsRef.current.has(url)) return;
      autoCachedUrlsRef.current.add(url);
      autoCacheInFlightRef.current += 1;
      void theaterApi
        .downloadCardGalleryImages(cardId, [url])
        .then((rep) => {
          if (activeCardIdRef.current !== cardId) return;
          if (rep.failed > 0 && rep.downloaded === 0 && rep.skipped === 0) {
            autoCachedUrlsRef.current.delete(url);
          }
          if (rep.downloaded > 0 && rep.scan) {
            setLocalGalleryScan(rep.scan);
            setActiveLocalGalleryFiles(rep.scan);
          }
        })
        .catch(() => {
          autoCachedUrlsRef.current.delete(url);
        })
        .finally(() => {
          autoCacheInFlightRef.current = Math.max(0, autoCacheInFlightRef.current - 1);
        });
    };
    window.addEventListener(GALLERY_AUTO_CACHE_EVENT, onAutoCache);
    return () => window.removeEventListener(GALLERY_AUTO_CACHE_EVENT, onAutoCache);
  }, [activeCardIdRef]);

  const sessionIllustrationSig = useMemo(() => {
    const turns = activeSession?.turns;
    if (!turns || turns.length === 0) return "0:0";
    let cgCount = 0;
    let inlineReadyCount = 0;
    for (const t of turns) {
      if (t.cgPath) cgCount += 1;
      if (t.inlineIllustrations) {
        for (const ill of t.inlineIllustrations) {
          if (ill.imagePath && ill.status === "ready") inlineReadyCount += 1;
        }
      }
    }
    return `${cgCount}:${inlineReadyCount}`;
  }, [activeSession?.turns]);

  const galleryActive = galleryOpen || Boolean(lightboxState);

  const cardGalleryItems = useMemo(() => {
    if (!galleryActive) return [];
    return collectCardGalleryItems({
      card: activeCard,
      session: activeSession,
      localScan: effectiveLocalGalleryScan,
      scriptGallery: activeScriptCgGallery,
    });
  }, [
    galleryActive,
    activeCard,
    activeSession,
    effectiveLocalGalleryScan,
    activeScriptCgGallery,
  ]);

  const galleryCacheKey = `${activeCard?.id ?? ""}::${activeCard?.tavernHelperScripts?.length ?? 0}::${activeSession?.id ?? ""}::${activeSession?.turns?.length ?? 0}::${sessionIllustrationSig}::${effectiveLocalGalleryScan?.files?.length ?? 0}::${activeCard?.isSummary ? "s" : "f"}`;
  const lastGalleryScopeRef = useRef<string>(`${activeCard?.id ?? ""}::${activeSession?.id ?? ""}`);

  const [idleGalleryCount, setIdleGalleryCount] = useState<number>(
    () => galleryCountCacheByKey.get(galleryCacheKey) ?? 0,
  );

  useEffect(() => {
    const scopeKey = `${activeCard?.id ?? ""}::${activeSession?.id ?? ""}`;
    const scopeChanged = lastGalleryScopeRef.current !== scopeKey;
    lastGalleryScopeRef.current = scopeKey;

    if (galleryActive) {
      setGalleryCountCache(galleryCacheKey, cardGalleryItems.length);
      setIdleGalleryCount(cardGalleryItems.length);
      return;
    }
    const cached = galleryCountCacheByKey.get(galleryCacheKey);
    if (cached !== undefined) {
      setIdleGalleryCount(cached);
      return;
    }
    if (scopeChanged) {
      setIdleGalleryCount(effectiveLocalGalleryScan?.files?.length ?? 0);
    }
    if (!activeCard && !activeSession) return;
    let cancelled = false;
    const computeCount = () => {
      if (cancelled) return;
      const items = collectCardGalleryItems({
        card: activeCard,
        session: activeSession,
        localScan: effectiveLocalGalleryScan,
        scriptGallery: activeScriptCgGallery,
      });
      if (cancelled) return;
      setGalleryCountCache(galleryCacheKey, items.length);
      setIdleGalleryCount(items.length);
    };
    const win = window as unknown as {
      requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => number;
      cancelIdleCallback?: (id: number) => void;
    };
    let idleId: number | null = null;
    let timerId: number | null = null;
    if (typeof win.requestIdleCallback === "function") {
      idleId = win.requestIdleCallback(computeCount, { timeout: 600 });
    } else {
      timerId = window.setTimeout(computeCount, 300);
    }
    return () => {
      cancelled = true;
      if (idleId !== null && typeof win.cancelIdleCallback === "function") {
        win.cancelIdleCallback(idleId);
      }
      if (timerId !== null) {
        window.clearTimeout(timerId);
      }
    };
  }, [
    galleryActive,
    galleryCacheKey,
    cardGalleryItems.length,
    activeCard,
    activeSession,
    effectiveLocalGalleryScan,
    activeScriptCgGallery,
  ]);

  const cardGalleryCount = galleryActive
    ? cardGalleryItems.length
    : Math.max(idleGalleryCount, effectiveLocalGalleryScan?.files?.length ?? 0);

  // Global listener so clicking any inline Markdown/HTML image or Shadow DOM CG opens the unified Lightbox
  useEffect(() => {
    const onOpenLightbox = (ev: Event) => {
      const detail = (
        ev as CustomEvent<{
          src?: string;
          rawUrl?: string;
          title?: string;
          gallery?: Array<{ src: string; rawUrl?: string; title?: string }>;
        }>
      ).detail;
      if (!detail?.src) return;
      const itemsToSearch =
        cardGalleryItems.length > 0
          ? cardGalleryItems
          : collectCardGalleryItems({
              card: activeCard,
              session: activeSession,
              localScan: effectiveLocalGalleryScan,
              scriptGallery: activeScriptCgGallery,
            });
      const normDetailRaw = sanitizeCardImageUrl(detail.rawUrl) || detail.rawUrl;
      const normDetailSrc = sanitizeCardImageUrl(detail.src) || detail.src;
      const idx = itemsToSearch.findIndex(
        (item) =>
          item.src === detail.src ||
          item.src === normDetailSrc ||
          (normDetailRaw && item.rawUrl === normDetailRaw),
      );
      if (idx >= 0) {
        setLightboxState({ items: itemsToSearch, index: idx });
      } else if (Array.isArray(detail.gallery) && detail.gallery.length > 0) {
        const now = Date.now();
        const galleryItems: CardGalleryItem[] = detail.gallery
          .filter((entry) => Boolean(entry?.src))
          .map((entry, gIdx) => ({
            id: `sandbox_gallery_${now}_${gIdx}`,
            src: entry.src,
            rawUrl: entry.rawUrl || entry.src,
            title: entry.title || "卡内插图",
            source: "session_unlocked",
            sourceLabel: "卡内插图",
            isLocal: !/^https?:\/\//i.test(entry.src),
          }));
        const matchedIdx = galleryItems.findIndex(
          (item) =>
            item.src === detail.src ||
            item.src === normDetailSrc ||
            (normDetailRaw && item.rawUrl === normDetailRaw),
        );
        if (matchedIdx >= 0) {
          setLightboxState({ items: galleryItems, index: matchedIdx });
        } else {
          setLightboxState({
            items: [
              {
                id: `inline_${now}`,
                src: detail.src,
                rawUrl: detail.rawUrl || detail.src,
                title: detail.title || "插图",
                source: "session_unlocked",
                sourceLabel: "本幕插图",
                isLocal: !/^https?:\/\//i.test(detail.src),
              },
              ...galleryItems,
            ],
            index: 0,
          });
        }
      } else {
        setLightboxState({
          items: [
            {
              id: `inline_${Date.now()}`,
              src: detail.src,
              rawUrl: detail.rawUrl || detail.src,
              title: detail.title || "插图",
              source: "session_unlocked",
              sourceLabel: "本幕插图",
              isLocal: !/^https?:\/\//i.test(detail.src),
            },
          ],
          index: 0,
        });
      }
    };
    window.addEventListener(LIGHTBOX_OPEN_EVENT, onOpenLightbox);
    return () => window.removeEventListener(LIGHTBOX_OPEN_EVENT, onOpenLightbox);
  }, [
    cardGalleryItems,
    activeCard,
    activeSession,
    effectiveLocalGalleryScan,
    activeScriptCgGallery,
  ]);

  return {
    galleryOpen,
    setGalleryOpen,
    localGalleryScan: effectiveLocalGalleryScan,
    setLocalGalleryScan,
    loadingLocalGallery,
    galleryAutoCacheOn,
    setGalleryAutoCacheOn,
    galleryDownloadProgress,
    galleryDownloadCancelRef,
    lightboxState,
    setLightboxState,
    cardGalleryItems,
    cardGalleryCount,
    refreshLocalGallery,
    handleDownloadGalleryUrls,
  };
}
