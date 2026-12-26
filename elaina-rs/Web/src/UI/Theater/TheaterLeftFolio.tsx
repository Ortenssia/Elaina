import React, { useEffect, useMemo, useRef, useState } from "react";
import MascotCanvas from "../../components/MascotCanvas";
import { elainaLineartFace } from "../../assets/grimoireAssets";
import type { MouthSignal } from "../../Service/mouthSignal";
import {
  mapTheaterCameraToStageCue,
  mapTheaterEmotionToMascotMood,
  type TheaterCharacterCard,
  type TheaterLorebookEntry,
  type TheaterLorebookHitTrace,
  type TheaterSession,
  type TheaterStageBeat,
  type TheaterStateSnapshot,
  type TheaterWeatherKind,
} from "../../Service/theaterApi";
import BackdropStage from "./BackdropStage";
import type { TheaterChapterIndexEntry } from "./TheaterInteractionOverlays";
import { theaterFoley } from "./theaterFoley";
import {
  THEATER_OPEN_GLOSS_TARGET_EVENT,
  type TheaterOpenGlossTargetDetail,
} from "./TheaterStyledRun";
import type { TheaterStatusBlock } from "./theaterRichText";
import { cameraTransformClass, formatSceneLabel, toRomanNumeral } from "./theaterReadingHelpers";
import { assetBadgeToneClass, worldbookMatchesCardLinks } from "./theaterAssetBadges";
import {
  CheckIcon,
  ChevronsLeftIcon,
  ExternalLinkIcon,
  ImageIcon,
  Maximize2Icon,
  PlusIcon,
  SettingsIcon,
  SparklesIcon,
} from "./TheaterIcons";

const LEFT_FOLIO_PREFS_KEY = "elaina_theater_left_folio_prefs_v2";

type LeftFolioTab = "scene" | "chapters" | "character";
type LeftFolioPortraitSize = "compact" | "balanced" | "tall";
type LeftFolioPortraitFit = "cover" | "contain";

interface LeftFolioPrefs {
  portraitSize: LeftFolioPortraitSize;
  portraitFit: LeftFolioPortraitFit;
  showStatus: boolean;
  showMemory: boolean;
  showLoreHits: boolean;
  showBioNote: boolean;
}

const DEFAULT_LEFT_FOLIO_PREFS: LeftFolioPrefs = {
  portraitSize: "balanced",
  portraitFit: "contain",
  showStatus: true,
  showMemory: true,
  showLoreHits: true,
  showBioNote: false,
};

function loadLeftFolioPrefs(): LeftFolioPrefs {
  try {
    const raw = localStorage.getItem(LEFT_FOLIO_PREFS_KEY);
    if (!raw) return DEFAULT_LEFT_FOLIO_PREFS;
    const parsed = JSON.parse(raw) as Partial<LeftFolioPrefs>;
    return {
      portraitSize:
        parsed.portraitSize === "compact" ||
        parsed.portraitSize === "balanced" ||
        parsed.portraitSize === "tall"
          ? parsed.portraitSize
          : DEFAULT_LEFT_FOLIO_PREFS.portraitSize,
      portraitFit:
        parsed.portraitFit === "cover" || parsed.portraitFit === "contain"
          ? parsed.portraitFit
          : DEFAULT_LEFT_FOLIO_PREFS.portraitFit,
      showStatus:
        typeof parsed.showStatus === "boolean"
          ? parsed.showStatus
          : DEFAULT_LEFT_FOLIO_PREFS.showStatus,
      showMemory:
        typeof parsed.showMemory === "boolean"
          ? parsed.showMemory
          : DEFAULT_LEFT_FOLIO_PREFS.showMemory,
      showLoreHits:
        typeof parsed.showLoreHits === "boolean"
          ? parsed.showLoreHits
          : DEFAULT_LEFT_FOLIO_PREFS.showLoreHits,
      showBioNote:
        typeof parsed.showBioNote === "boolean"
          ? parsed.showBioNote
          : DEFAULT_LEFT_FOLIO_PREFS.showBioNote,
    };
  } catch {
    return DEFAULT_LEFT_FOLIO_PREFS;
  }
}

function saveLeftFolioPrefs(prefs: LeftFolioPrefs): void {
  try {
    localStorage.setItem(LEFT_FOLIO_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage errors
  }
}

function cleanEntryPreview(raw: string): string {
  return (raw || "")
    .replace(/\r\n/g, "\n")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<\/?[A-Za-z][A-Za-z0-9_-]*(?:\s[^>]*)?>/g, "")
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .join("\n");
}

function formatHitReasonBadge(reason: string): string {
  const r = (reason || "").toLowerCase();
  if (r.includes("const") || r.includes("blue")) return "恒驻";
  if (r.includes("semantic") || r.includes("vector") || r.includes("rag")) return "语义";
  if (r.includes("sticky")) return "粘滞";
  if (r.includes("rec")) return "递归";
  return "命中";
}

export interface TheaterLeftFolioProps {
  activeCard: TheaterCharacterCard | null;
  activeSession: TheaterSession | null;
  theaterSnapshot: TheaterStateSnapshot | null;
  currentBeat: TheaterStageBeat | null;
  backgroundSrc: string | null;
  washGradient: string;
  effectiveWeather: TheaterWeatherKind;
  spriteSrc: string | null;
  avatarSrc: string | null;
  isNarrator: boolean;
  audioPlaying: boolean;
  mouthSignal: MouthSignal;
  isDarkSurface?: boolean;
  frontispieceStatusBlocks?: TheaterStatusBlock[];
  chapterIndexEntries?: TheaterChapterIndexEntry[];
  activePageIndex?: number;
  guestCards?: TheaterCharacterCard[];
  onSelectPage?: (pageIndex: number) => void;
  onCardContextMenu: (e: React.MouseEvent<HTMLElement>) => void;
  onOpenWorldbookInspector: () => void;
  onOpenStatusDock?: () => void;
  onOpenMemoryLedger?: () => void;
  onOpenCastSettings?: () => void;
  onCollapseLeftFolio?: () => void;
}

/**
 * Scheme A+ Flexible & Detailed Left Frontispiece:
 * - Full-bleed arch top portrait with configurable height (`紧凑 / 标准 / 舒展`),
 *   fit (`满幅裁切 / 等比完整`), guest cast badges, and one-click collapse.
 * - Customizable lower 3-tab intel booklet (`本幕` / `章回` / `角色`) with
 *   per-section toggles persisted in `localStorage`, live status overview,
 *   memory-table snapshot, interactive hit worldbook chips (inline full-text
 *   preview + direct jump to Codex), and instant chapter jumping.
 */
export const TheaterLeftFolio = React.memo(function TheaterLeftFolio({
  activeCard,
  activeSession,
  theaterSnapshot,
  currentBeat,
  backgroundSrc,
  washGradient,
  effectiveWeather,
  spriteSrc,
  avatarSrc,
  isNarrator,
  audioPlaying,
  mouthSignal,
  isDarkSurface = false,
  frontispieceStatusBlocks = [],
  chapterIndexEntries = [],
  activePageIndex = 0,
  guestCards = [],
  onSelectPage,
  onCardContextMenu,
  onOpenWorldbookInspector,
  onOpenStatusDock,
  onOpenMemoryLedger,
  onOpenCastSettings,
  onCollapseLeftFolio,
}: TheaterLeftFolioProps) {
  const [prefs, setPrefs] = useState<LeftFolioPrefs>(() => loadLeftFolioPrefs());
  const [activeTab, setActiveTab] = useState<LeftFolioTab>("scene");
  const [customizeOpen, setCustomizeOpen] = useState(false);
  const [statusExpandedAll, setStatusExpandedAll] = useState(false);
  const [selectedHitKey, setSelectedHitKey] = useState<string | null>(null);
  const customizeBtnRef = useRef<HTMLButtonElement | null>(null);
  const customizeDrawerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!customizeOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (customizeBtnRef.current?.contains(target)) return;
      if (customizeDrawerRef.current?.contains(target)) return;
      setCustomizeOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        setCustomizeOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [customizeOpen]);

  const patchPrefs = (patch: Partial<LeftFolioPrefs>) => {
    setPrefs((prev) => {
      const next = { ...prev, ...patch };
      saveLeftFolioPrefs(next);
      return next;
    });
  };

  // Clear inline hit preview when switching sessions or cards
  useEffect(() => {
    setSelectedHitKey(null);
    setStatusExpandedAll(false);
  }, [activeSession?.id, activeCard?.id]);

  const activePresetObj = useMemo(() => {
    const targetId = activeSession?.presetId ?? theaterSnapshot?.activePresetId;
    return theaterSnapshot?.presets?.find((p) => p.id === targetId) ?? null;
  }, [activeSession?.presetId, theaterSnapshot?.activePresetId, theaterSnapshot?.presets]);
  const activePresetName = activePresetObj?.name ?? "叙事卷轴";
  const activePresetScopeTag = useMemo(() => {
    if (!activePresetObj) return null;
    if (activeCard && theaterSnapshot?.cardPresetPrefs?.[activeCard.id] === activePresetObj.id) {
      return {
        label: "绑卡",
        tone: "crimson" as const,
        title: `已绑定为「${activeCard.name}」的专属预设`,
      };
    }
    if (activeSession?.presetId && activeSession.presetId === activePresetObj.id) {
      return {
        label: "本场",
        tone: "amber" as const,
        title: "本场篇章单独锁定该预设",
      };
    }
    if (theaterSnapshot?.activePresetId === activePresetObj.id) {
      return {
        label: "默认",
        tone: "emerald" as const,
        title: "跟随全局默认预设",
      };
    }
    return null;
  }, [
    activePresetObj,
    activeCard,
    activeSession?.presetId,
    theaterSnapshot?.cardPresetPrefs,
    theaterSnapshot?.activePresetId,
  ]);

  // Resolve full content & Codex target key for each worldbook hit trace
  const resolvedLoreHits = useMemo(() => {
    const rawHits: TheaterLorebookHitTrace[] = activeSession?.lastPromptTrace?.lorebookHits ?? [];
    const lookupEntry = (
      hit: TheaterLorebookHitTrace,
    ): { entry?: TheaterLorebookEntry; worldbookId?: string } => {
      if (activeCard?.lorebook?.length) {
        const byId = activeCard.lorebook.find((e) => e.id === hit.entryId);
        if (byId) return { entry: byId, worldbookId: `card:${activeCard.id}` };
        const byName = activeCard.lorebook.find(
          (e) =>
            (e.name ?? "").trim() === hit.entryName.trim() ||
            (e.keys ?? []).some((k) => k.trim() === hit.entryName.trim()),
        );
        if (byName && hit.worldbookName.includes(activeCard.name)) {
          return { entry: byName, worldbookId: `card:${activeCard.id}` };
        }
      }
      for (const wb of theaterSnapshot?.worldbooks ?? []) {
        const byId = wb.entries.find((e) => e.id === hit.entryId);
        if (byId) return { entry: byId, worldbookId: wb.id };
        if (wb.name === hit.worldbookName) {
          const byName = wb.entries.find(
            (e) =>
              (e.name ?? "").trim() === hit.entryName.trim() ||
              (e.keys ?? []).some((k) => k.trim() === hit.entryName.trim()),
          );
          if (byName) return { entry: byName, worldbookId: wb.id };
        }
      }
      return {};
    };

    const seen = new Set<string>();
    const out: Array<{
      key: string;
      entryId: string;
      entryName: string;
      worldbookName: string;
      worldbookId?: string;
      reason: string;
      chars: number;
      content: string;
    }> = [];
    for (const hit of rawHits) {
      const k = `${hit.worldbookName}::${hit.entryId || hit.entryName}`;
      if (seen.has(k)) continue;
      seen.add(k);
      const found = lookupEntry(hit);
      out.push({
        key: k,
        entryId: found.entry?.id ?? hit.entryId,
        entryName: hit.entryName || found.entry?.name || "世界书词条",
        worldbookName: hit.worldbookName,
        worldbookId: found.worldbookId,
        reason: hit.reason,
        chars: hit.chars,
        content: cleanEntryPreview(found.entry?.content ?? ""),
      });
    }
    return out;
  }, [activeSession?.lastPromptTrace?.lorebookHits, activeCard, theaterSnapshot?.worldbooks]);

  const fallbackCardLorePreview = useMemo(() => {
    if (resolvedLoreHits.length > 0 || !activeCard?.lorebook?.length) return [];
    return activeCard.lorebook
      .filter((e) => e.enabled !== false && e.content.trim().length > 0)
      .slice(0, 12)
      .map((e) => ({
        key: `card:${activeCard.id}::${e.id}`,
        entryId: e.id,
        entryName:
          e.name && !/^lore_\d+$/.test(e.name.trim()) ? e.name.trim() : e.keys[0] || "世界书词条",
        worldbookName: `${activeCard.name} · 内嵌世界书`,
        worldbookId: `card:${activeCard.id}`,
        reason: e.constant ? "constant" : "keyword",
        chars: e.content.length,
        content: cleanEntryPreview(e.content),
      }));
  }, [resolvedLoreHits.length, activeCard]);

  const displayedLoreItems =
    resolvedLoreHits.length > 0 ? resolvedLoreHits : fallbackCardLorePreview;

  const activeSelectedLore = useMemo(
    () => displayedLoreItems.find((item) => item.key === selectedHitKey) ?? null,
    [displayedLoreItems, selectedHitKey],
  );

  // Summarize non-empty memory table rows (时空 / 人物 / 背包 / 事件)
  const memorySnapshotRows = useMemo(() => {
    const tables = activeSession?.memoryTables ?? [];
    const rows: Array<{ tableName: string; summary: string }> = [];
    for (const tbl of tables) {
      if (!tbl.rows || tbl.rows.length === 0) continue;
      const latestRows = tbl.rows.slice(-2);
      for (const row of latestRows) {
        const parts = row
          .map((cell, idx) => {
            const val = (cell ?? "").trim();
            if (!val) return "";
            const col = tbl.columns?.[idx]?.trim();
            return col && latestRows.length === 1 ? `${col}:${val}` : val;
          })
          .filter(Boolean);
        if (parts.length > 0) {
          rows.push({
            tableName: tbl.name,
            summary: parts.join(" · "),
          });
        }
      }
      if (rows.length >= 4) break;
    }
    return rows.slice(0, 4);
  }, [activeSession?.memoryTables]);

  // Flatten compact status highlights while retaining full section view on expand
  const totalStatusFields = useMemo(
    () => frontispieceStatusBlocks.reduce((acc, b) => acc + b.fields.length, 0),
    [frontispieceStatusBlocks],
  );

  const compactStatusFields = useMemo(() => {
    const items: Array<{
      blockTitle: string;
      key: string;
      value: string;
      kind: "meter" | "badge" | "text";
      percent?: number;
      tone?: "crimson" | "indigo" | "gold" | "muted";
    }> = [];
    // Prioritize meters first, then badges, then concise text
    for (const kind of ["meter", "badge", "text"] as const) {
      for (const block of frontispieceStatusBlocks) {
        for (const f of block.fields) {
          if (f.kind !== kind) continue;
          items.push({ blockTitle: block.title, ...f });
          if (items.length >= 6) return items;
        }
      }
    }
    return items;
  }, [frontispieceStatusBlocks]);

  // Derive live subtitle under character name (memory 时空 > currentSceneTag > mood)
  const sceneSubline = useMemo(() => {
    const timeSpaceRow = memorySnapshotRows.find(
      (r) => r.tableName.includes("时空") || r.tableName.includes("场景") || r.tableName.includes("地点"),
    );
    if (timeSpaceRow) return timeSpaceRow.summary;
    const tag = formatSceneLabel(activeSession?.currentSceneTag, activeCard?.name);
    const mood = activeSession?.currentBgmMood?.trim();
    return mood && mood !== "calm" && mood !== "none" ? `${tag} · ${mood}` : tag;
  }, [memorySnapshotRows, activeSession?.currentSceneTag, activeSession?.currentBgmMood, activeCard?.name]);

  const isLiveRigCard = activeCard?.visualKind === "layered_rig";
  const isNaturalAutoPortrait =
    !isLiveRigCard &&
    Boolean(
      (activeCard?.visualKind === "portrait_sprites" && spriteSrc) || avatarSrc,
    ) &&
    prefs.portraitFit === "contain" &&
    prefs.portraitSize !== "compact";

  const portraitHeightClass = isNaturalAutoPortrait
    ? ""
    : prefs.portraitSize === "compact"
      ? "h-[205px]"
      : prefs.portraitSize === "tall"
        ? "h-[365px]"
        : "h-[280px]";

  const portraitMaxHeightClass =
    prefs.portraitSize === "tall" ? "max-h-[480px]" : "max-h-[385px]";

  const togglePortraitFit = () => {
    theaterFoley.playClick("soft");
    patchPrefs({ portraitFit: prefs.portraitFit === "contain" ? "cover" : "contain" });
  };

  const cyclePortraitSize = () => {
    theaterFoley.playClick("soft");
    const order: LeftFolioPortraitSize[] = ["compact", "balanced", "tall"];
    const next = order[(order.indexOf(prefs.portraitSize) + 1) % order.length];
    patchPrefs({ portraitSize: next });
  };

  const dispatchJumpToLore = (item: {
    worldbookId?: string;
    entryId: string;
    entryName: string;
    worldbookName: string;
  }) => {
    theaterFoley.playDrawerRustle();
    const detail: TheaterOpenGlossTargetDetail = {
      worldbookId: item.worldbookId,
      entryId: item.entryId,
      entryName: item.entryName,
      worldbookName: item.worldbookName,
      category: "worldbook",
    };
    window.dispatchEvent(new CustomEvent(THEATER_OPEN_GLOSS_TARGET_EVENT, { detail }));
  };

  const surfaceBg = isDarkSurface ? "bg-[#1D1917]" : "bg-[#F7F1E5]";
  const cardBg = isDarkSurface
    ? "border-[rgba(205,174,122,0.22)] bg-[#24201C]/92 text-[#E5DED3]"
    : "border-[#C5A265]/42 bg-[#FBF6EB]/92 text-[#3B2E24]";
  const mutedText = isDarkSurface ? "text-[#B5A99B]" : "text-[#7D6850]";
  const headingText = isDarkSurface ? "text-[#F2ECE2]" : "text-[#2B231E]";
  const dividerBorder = isDarkSurface ? "border-[rgba(205,174,122,0.20)]" : "border-[#C5A265]/34";
  const accentLinkClass = isDarkSurface
    ? "text-[#93B4F5] hover:text-[#BFD4FF]"
    : "text-[#38487E] hover:text-[#233262]";
  const crimsonLinkClass = isDarkSurface
    ? "text-[#F6C8CE] hover:text-white"
    : "text-[#8B2A38] hover:text-[#6B1C28]";
  const crimsonActiveClass = isDarkSurface
    ? "border-[#E08A95]/50 bg-[#9E3B49]/25 text-[#F6C8CE]"
    : "border-[#9E3B49]/50 bg-[#9E3B49]/12 text-[#8B2A38]";
  const amberActiveClass = isDarkSurface
    ? "bg-[#C5A265]/25 font-medium text-[#E5C489]"
    : "bg-[#C5A265]/25 font-medium text-[#7A5424]";
  const guestChipClass = isDarkSurface
    ? "border-[#93B4F5]/35 bg-[#93B4F5]/14 text-[#C4D8FF]"
    : "border-[#38487E]/28 bg-[#38487E]/10 text-[#38487E]";

  const speakerDisplayName = currentBeat?.speakerId ?? activeCard?.name ?? "伊蕾娜";
  const activeExternalWorldbooks = useMemo(() => {
    return (theaterSnapshot?.worldbooks ?? []).filter(
      (wb) =>
        wb.enabledGlobally ||
        (activeSession?.worldbookIds ?? []).includes(wb.id) ||
        worldbookMatchesCardLinks(wb, activeCard),
    );
  }, [theaterSnapshot?.worldbooks, activeSession?.worldbookIds, activeCard]);
  const linkedExternalWbCount = useMemo(() => {
    return (theaterSnapshot?.worldbooks ?? []).filter((wb) =>
      worldbookMatchesCardLinks(wb, activeCard),
    ).length;
  }, [theaterSnapshot?.worldbooks, activeCard]);
  const totalLoreCount =
    (activeCard?.lorebook?.length ?? 0) +
    activeExternalWorldbooks.reduce((acc, wb) => acc + (wb.entries?.length ?? 0), 0);

  return (
    <section
      onContextMenu={onCardContextMenu}
      className="theater-folio-left relative flex flex-col min-h-0 p-2"
    >
      <div
        className={`relative flex-1 min-h-0 flex flex-col rounded-[10px] border border-[#C5A265]/52 ${surfaceBg} shadow-[inset_0_0_0_1px_rgba(255,253,246,0.72),0_4px_14px_rgba(72,54,34,0.06)] overflow-hidden`}
      >
        {!isDarkSurface && (
          <div
            aria-hidden="true"
            className="theater-folio-inner-frame pointer-events-none absolute inset-[4px] z-30 rounded-[7px] border border-[#C5A265]/30"
          />
        )}

        {/* DEDICATED TOP HEADER BAR (above portrait — zero pixels covering artwork) */}
        <div className="relative z-20 flex shrink-0 items-center justify-between gap-1.5 px-2.5 pt-2 pb-1.5">
          <span
            title={formatSceneLabel(activeSession?.currentSceneTag, activeCard?.name)}
            className={`inline-flex min-w-0 items-center gap-1 truncate text-[12px] tracking-[0.06em] ${mutedText}`}
          >
            <SparklesIcon className="h-3 w-3 shrink-0 opacity-75" />
            <span className="truncate">
              {formatSceneLabel(activeSession?.currentSceneTag, activeCard?.name)}
            </span>
          </span>
          <div className="flex shrink-0 items-center gap-1">
            <button
              type="button"
              onClick={togglePortraitFit}
              title={`切换立绘缩放（当前：${prefs.portraitFit === "contain" ? "原比例满宽" : "定高裁切"}）`}
              className={`flex h-6 items-center justify-center rounded-md border px-2 text-[11.5px] font-medium transition cursor-pointer ${
                isDarkSurface
                  ? "border-[rgba(205,174,122,0.28)] bg-[#2A2520] text-[#D8CFC2] hover:bg-[#352F28]"
                  : "border-[#C5A265]/45 bg-[#FFFDF8] text-[#6B543A] hover:bg-[#F3E9D6]"
              }`}
            >
              {prefs.portraitFit === "contain" ? "原比" : "定高"}
            </button>
            <button
              type="button"
              onClick={cyclePortraitSize}
              title={`切换立绘高度（当前：${
                prefs.portraitSize === "compact"
                  ? "紧凑"
                  : prefs.portraitSize === "tall"
                    ? "舒展"
                    : "标准"
              }）`}
              aria-label="切换立绘高度"
              className={`flex h-6 w-6 items-center justify-center rounded-md border transition cursor-pointer ${
                isDarkSurface
                  ? "border-[rgba(205,174,122,0.28)] bg-[#2A2520] text-[#D8CFC2] hover:bg-[#352F28]"
                  : "border-[#C5A265]/45 bg-[#FFFDF8] text-[#6B543A] hover:bg-[#F3E9D6]"
              }`}
            >
              <Maximize2Icon className="h-3 w-3" />
            </button>
            {onCollapseLeftFolio && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onCollapseLeftFolio();
                }}
                title="收起左侧扉页（正文拉宽）"
                aria-label="收起左侧扉页"
                className={`flex h-6 w-6 items-center justify-center rounded-md border leading-none transition cursor-pointer ${
                  isDarkSurface
                    ? "border-[rgba(205,174,122,0.28)] bg-[#2A2520] text-[#D8CFC2] hover:bg-[#352F28]"
                    : "border-[#C5A265]/45 bg-[#FFFDF8] text-[#6B543A] hover:bg-[#F3E9D6]"
                }`}
              >
                <ChevronsLeftIcon className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        </div>

        {/* UNOBSTRUCTED EDGE-TO-EDGE PORTRAIT FRAME (zero blank bars, zero overlays, zero arch clipping) */}
        <div
          className={`relative z-10 mx-2.5 shrink-0 ${portraitHeightClass} overflow-hidden rounded-[8px] border border-[#C5A265]/42 ${
            isDarkSurface ? "bg-[#151210]" : "bg-[#EFE6D5]/40"
          }`}
        >
          {/* Weather / Backdrop Canvas only needed for live rig or fallback card */}
          {(isLiveRigCard || (!spriteSrc && !avatarSrc)) && (
            <BackdropStage
              src={backgroundSrc}
              washGradient={washGradient}
              camera={currentBeat?.camera}
              weather={effectiveWeather}
              theme={isDarkSurface ? "dark" : "parchment"}
            />
          )}

          {/* Portrait / Layered Rig / Sprite */}
          <div
            className={`relative z-10 flex w-full items-center justify-center transition-all duration-500 ease-out ${
              isNaturalAutoPortrait ? "" : "h-full"
            } ${cameraTransformClass(currentBeat?.camera)} ${
              isNarrator ? "opacity-88" : "opacity-100"
            }`}
          >
            {isLiveRigCard ? (
              <div className="w-full h-full flex items-center justify-center pointer-events-none">
                <MascotCanvas
                  mood={mapTheaterEmotionToMascotMood(currentBeat?.emotion)}
                  motionGroup={
                    currentBeat?.motion && currentBeat.motion !== "none"
                      ? currentBeat.motion
                      : "Idle"
                  }
                  cameraCue={mapTheaterCameraToStageCue(currentBeat?.camera)}
                  speechText={currentBeat?.speechText ?? ""}
                  mouthSignal={mouthSignal}
                  renderScale={1.5}
                  interactionEnabled={false}
                  syncRender={false}
                />
              </div>
            ) : activeCard?.visualKind === "portrait_sprites" && spriteSrc ? (
              <img
                src={spriteSrc}
                alt={activeCard.name}
                className={`block w-full ${
                  isNaturalAutoPortrait
                    ? `h-auto ${portraitMaxHeightClass} object-cover object-top`
                    : "h-full object-cover object-top"
                } transition-transform duration-500 ${audioPlaying ? "scale-[1.015]" : "scale-100"}`}
              />
            ) : avatarSrc ? (
              <img
                src={avatarSrc}
                alt={activeCard?.name ?? "Character"}
                className={`block w-full ${
                  isNaturalAutoPortrait
                    ? `h-auto ${portraitMaxHeightClass} object-cover object-top`
                    : "h-full object-cover object-top"
                } transition-transform duration-500 ${audioPlaying ? "scale-[1.012]" : "scale-100"}`}
              />
            ) : (
              <div className="flex flex-col items-center justify-center gap-1.5 px-4 text-center">
                <div className="h-12 w-12 overflow-hidden rounded-full border border-[#C5A265]/70 bg-[#FBF7EE]">
                  <img
                    src={elainaLineartFace}
                    alt=""
                    className="h-full w-full object-cover"
                    style={{ mixBlendMode: "multiply" }}
                  />
                </div>
                <div
                  style={{ fontFamily: "var(--font-display)" }}
                  className={`text-sm font-semibold ${headingText}`}
                >
                  {activeCard?.name ?? "伊蕾娜"}
                </div>
              </div>
            )}
          </div>
        </div>

        {/* CHARACTER NAMEPLATE BELOW PORTRAIT (zero overlap with artwork) */}
        <div className="relative z-20 flex shrink-0 items-center justify-between gap-2 px-2.5 pt-1.5 pb-1">
          <div className="min-w-0 flex-1">
            <div
              style={{ fontFamily: "var(--font-display)" }}
              title={speakerDisplayName}
              className={`truncate text-[14px] font-bold tracking-[0.03em] ${headingText}`}
            >
              {speakerDisplayName}
            </div>
            <div title={sceneSubline} className={`truncate text-[12px] leading-tight ${mutedText}`}>
              {sceneSubline}
            </div>
          </div>
          {guestCards.length > 0 && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onOpenCastSettings?.();
              }}
              title={`同场客串：${guestCards.map((c) => c.name).join("、")}（点击管理）`}
              className="flex shrink-0 items-center -space-x-1.5 cursor-pointer"
            >
              {guestCards.slice(0, 3).map((guest) => (
                <span
                  key={guest.id}
                  className="flex h-6 w-6 items-center justify-center rounded-full border border-[#F7F1E5] bg-[#38487E] text-[11px] font-semibold text-[#FBF6EB] shadow-xs"
                >
                  {guest.name.slice(0, 1)}
                </span>
              ))}
            </button>
          )}
        </div>

        {/* LOWER INTEL BOOKLET: 3-Tab Switcher + Customize Gear */}
        <div className="relative z-20 flex flex-1 min-h-0 flex-col px-2.5 pb-2 pt-0.5">
          <div className={`flex shrink-0 items-center justify-between gap-1 border-b pb-1 ${dividerBorder}`}>
            <div className="flex items-center gap-0.5 text-[12px]">
              {(
                [
                  { id: "scene", label: "本幕" },
                  {
                    id: "chapters",
                    label: chapterIndexEntries.length > 0 ? `章回(${chapterIndexEntries.length})` : "章回",
                  },
                  { id: "character", label: "角色" },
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
                    className={`rounded-md px-2 py-0.5 transition-colors cursor-pointer ${
                      active
                        ? isDarkSurface
                          ? "bg-[#9E3B49]/28 font-semibold text-[#F6C8CE]"
                          : "bg-[#9E3B49]/12 font-semibold text-[#8B2A38]"
                        : `${mutedText} hover:bg-[#C5A265]/15`
                    }`}
                  >
                    {tab.label}
                  </button>
                );
              })}
            </div>
            <button
              ref={customizeBtnRef}
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setCustomizeOpen((v) => !v);
              }}
              aria-label="自定义扉页显示模块与立绘比例"
              title="自定义扉页显示模块与立绘比例"
              className={`inline-flex h-6 w-6 items-center justify-center rounded-md transition-colors cursor-pointer ${
                customizeOpen
                  ? amberActiveClass
                  : `${mutedText} hover:bg-[#C5A265]/15`
              }`}
            >
              <SettingsIcon className="h-3.5 w-3.5" />
            </button>
          </div>

          {/* Inline Flexible Customization Drawer */}
          {customizeOpen && (
            <div
              ref={customizeDrawerRef}
              className={`mt-1.5 shrink-0 rounded-lg border p-2.5 text-[12px] space-y-2 ${cardBg}`}
            >
              <div className="flex items-center justify-between gap-1">
                <span className={mutedText}>立绘比例</span>
                <div className="flex items-center gap-1">
                  {(
                    [
                      ["compact", "紧凑"],
                      ["balanced", "标准"],
                      ["tall", "舒展"],
                    ] as const
                  ).map(([val, lbl]) => (
                    <button
                      key={val}
                      type="button"
                      onClick={() => patchPrefs({ portraitSize: val })}
                      className={`rounded px-2 py-0.5 text-[11.5px] cursor-pointer ${
                        prefs.portraitSize === val
                          ? "bg-[#9E3B49] font-medium text-[#FDF8EE]"
                          : "border border-[#C5A265]/40 opacity-85 hover:opacity-100"
                      }`}
                    >
                      {lbl}
                    </button>
                  ))}
                  <button
                    type="button"
                    onClick={() =>
                      patchPrefs({ portraitFit: prefs.portraitFit === "cover" ? "contain" : "cover" })
                    }
                    className="rounded border border-[#C5A265]/45 px-2 py-0.5 text-[11.5px] cursor-pointer hover:bg-[#C5A265]/15"
                    title="切换满幅裁切或等比完整显示"
                  >
                    {prefs.portraitFit === "cover" ? "裁切" : "完整"}
                  </button>
                </div>
              </div>
              <div className="flex flex-wrap gap-1.5 pt-0.5">
                {(
                  [
                    ["showStatus", "状态速览"],
                    ["showMemory", "账本摘要"],
                    ["showLoreHits", "命中词条"],
                    ["showBioNote", "设定摘要"],
                  ] as const
                ).map(([key, label]) => (
                  <button
                    key={key}
                    type="button"
                    onClick={() => patchPrefs({ [key]: !prefs[key] })}
                    className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11.5px] transition cursor-pointer ${
                      prefs[key]
                        ? `${crimsonActiveClass} font-medium`
                        : "border-[#C5A265]/35 opacity-65 hover:opacity-95"
                    }`}
                  >
                    {prefs[key] ? (
                      <CheckIcon className="h-3 w-3 shrink-0" />
                    ) : (
                      <PlusIcon className="h-3 w-3 shrink-0" />
                    )}
                    <span>{label}</span>
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* TAB 1: SCENE INTEL (`本幕`) */}
          {activeTab === "scene" && (
            <div className="theater-scroll mt-1.5 flex-1 min-h-0 overflow-y-auto space-y-2 pr-0.5">
              {/* Block 1: Live Status Overview (expandable to all sections right inside folio) */}
              {prefs.showStatus && frontispieceStatusBlocks.length > 0 && (
                <div className={`rounded-lg border p-2.5 space-y-1.5 ${cardBg}`}>
                  <div className="flex items-center justify-between gap-1 text-[12px]">
                    <span className="inline-flex items-center gap-1 font-semibold">
                      <SparklesIcon className="h-3 w-3 text-[#C5A265]" />
                      <span>状态速览</span>
                      <span className={`font-normal ${mutedText}`}>({totalStatusFields})</span>
                    </span>
                    <div className="flex items-center gap-2">
                      {totalStatusFields > compactStatusFields.length && (
                        <button
                          type="button"
                          onClick={() => setStatusExpandedAll((v) => !v)}
                          className={`text-[11.5px] hover:underline cursor-pointer ${mutedText}`}
                        >
                          {statusExpandedAll ? "收起" : "全部"}
                        </button>
                      )}
                      {onOpenStatusDock && (
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            onOpenStatusDock();
                          }}
                          className={`inline-flex items-center gap-0.5 text-[11.5px] hover:underline cursor-pointer ${accentLinkClass}`}
                          title="展开完整侧栏状态档案"
                        >
                          <span>完整</span>
                          <ExternalLinkIcon className="h-3 w-3" />
                        </button>
                      )}
                    </div>
                  </div>

                  {statusExpandedAll ? (
                    <div className="space-y-2 pt-0.5">
                      {frontispieceStatusBlocks.map((block, bIdx) => (
                        <div key={`${block.title}-${bIdx}`} className="space-y-1">
                          <div className={`text-[11.5px] font-semibold ${mutedText}`}>
                            {block.title}
                          </div>
                          {block.fields.map((f, fIdx) => (
                            <div key={`${f.key}-${fIdx}`} className="text-[12px] leading-snug">
                              {f.kind === "meter" && typeof f.percent === "number" ? (
                                <div className="space-y-0.5">
                                  <div className="flex items-center justify-between gap-1">
                                    <span className="truncate opacity-85">{f.key}</span>
                                    <span className="shrink-0 font-mono text-[11.5px] font-semibold tabular-nums">
                                      {f.value}
                                    </span>
                                  </div>
                                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#C5A265]/22">
                                    <div
                                      className="h-full rounded-full"
                                      style={{
                                        width: `${Math.max(4, Math.min(100, f.percent))}%`,
                                        background:
                                          f.tone === "crimson"
                                            ? "linear-gradient(90deg,#C05462,#9E3B49)"
                                            : f.tone === "indigo"
                                              ? "linear-gradient(90deg,#5A6EA8,#38487E)"
                                              : "linear-gradient(90deg,#C89D54,#A6762D)",
                                      }}
                                    />
                                  </div>
                                </div>
                              ) : (
                                <div className="flex items-start justify-between gap-1.5">
                                  <span className={`shrink-0 ${mutedText}`}>{f.key}</span>
                                  <span className="min-w-0 text-right break-words">{f.value}</span>
                                </div>
                              )}
                            </div>
                          ))}
                        </div>
                      ))}
                    </div>
                  ) : (
                    <div className="space-y-1.5">
                      {compactStatusFields.map((f, idx) => (
                        <div key={`${f.blockTitle}-${f.key}-${idx}`} className="text-[12px]">
                          {f.kind === "meter" && typeof f.percent === "number" ? (
                            <div className="space-y-0.5">
                              <div className="flex items-center justify-between gap-1">
                                <span className="truncate opacity-85" title={`${f.blockTitle} · ${f.key}`}>
                                  {f.key}
                                </span>
                                <span className="shrink-0 font-mono text-[11.5px] font-semibold tabular-nums">
                                  {f.value}
                                </span>
                              </div>
                              <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#C5A265]/22">
                                <div
                                  className="h-full rounded-full"
                                  style={{
                                    width: `${Math.max(4, Math.min(100, f.percent))}%`,
                                    background:
                                      f.tone === "crimson"
                                        ? "linear-gradient(90deg,#C05462,#9E3B49)"
                                        : f.tone === "indigo"
                                          ? "linear-gradient(90deg,#5A6EA8,#38487E)"
                                          : "linear-gradient(90deg,#C89D54,#A6762D)",
                                  }}
                                />
                              </div>
                            </div>
                          ) : f.kind === "badge" ? (
                            <div className="flex items-center justify-between gap-1.5">
                              <span className={`truncate ${mutedText}`}>{f.key}</span>
                              <span className="shrink-0 max-w-[130px] truncate rounded-full border border-[#C5A265]/45 bg-[#C5A265]/12 px-2 py-0.5 text-[11.5px] font-medium">
                                {f.value}
                              </span>
                            </div>
                          ) : (
                            <div className="line-clamp-2 leading-snug">
                              <span className={`mr-1 ${mutedText}`}>{f.key}：</span>
                              <span>{f.value}</span>
                            </div>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {/* Block 2: Memory Tables Snapshot (`剧场账本速览`) */}
              {prefs.showMemory && memorySnapshotRows.length > 0 && (
                <div className={`rounded-lg border p-2.5 space-y-1.5 ${cardBg}`}>
                  <div className="flex items-center justify-between text-[12px]">
                    <span className="inline-flex items-center gap-1 font-semibold">
                      <SparklesIcon className="h-3 w-3 text-[#C5A265]" />
                      <span>剧场账本速览</span>
                    </span>
                    {onOpenMemoryLedger && (
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          onOpenMemoryLedger();
                        }}
                        className={`inline-flex items-center gap-0.5 text-[11.5px] hover:underline cursor-pointer ${accentLinkClass}`}
                      >
                        <span>账本</span>
                        <ExternalLinkIcon className="h-3 w-3" />
                      </button>
                    )}
                  </div>
                  <div className="space-y-1">
                    {memorySnapshotRows.map((row, idx) => (
                      <div key={`${row.tableName}-${idx}`} className="text-[12px] leading-snug">
                        <span className="mr-1.5 rounded bg-[#C5A265]/18 px-1.5 py-0.5 text-[11px] font-medium">
                          {row.tableName}
                        </span>
                        <span className="opacity-90 break-words">{row.summary}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* Block 3: Live Hit Worldbook Chips + Inline Full-Text Preview & Codex Jump */}
              {prefs.showLoreHits && (
                <div className={`rounded-lg border p-2.5 space-y-1.5 ${cardBg}`}>
                  <div className="flex items-center justify-between gap-1 text-[12px]">
                    <span className="inline-flex items-center gap-1 font-semibold">
                      <SparklesIcon className="h-3 w-3 text-[#C5A265]" />
                      <span>
                        {resolvedLoreHits.length > 0
                          ? `本幕命中词条 (${resolvedLoreHits.length})`
                          : `角色世界书 (${totalLoreCount})`}
                      </span>
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onOpenWorldbookInspector();
                      }}
                      className={`inline-flex items-center gap-0.5 text-[11.5px] hover:underline cursor-pointer ${accentLinkClass}`}
                    >
                      <span>透视</span>
                      <ExternalLinkIcon className="h-3 w-3" />
                    </button>
                  </div>

                  {displayedLoreItems.length > 0 ? (
                    <>
                      <div className="flex flex-wrap gap-1.5">
                        {displayedLoreItems.map((item) => {
                          const selected = selectedHitKey === item.key;
                          return (
                            <button
                              key={item.key}
                              type="button"
                              onClick={() => {
                                theaterFoley.playClick("soft");
                                setSelectedHitKey(selected ? null : item.key);
                              }}
                              title={`${item.entryName}（${item.worldbookName} · ${formatHitReasonBadge(item.reason)} · ${item.chars} 字）`}
                              className={`inline-flex max-w-full items-center gap-1 rounded-md border px-2 py-0.5 text-[12px] transition cursor-pointer ${
                                selected
                                  ? `${crimsonActiveClass} font-medium`
                                  : isDarkSurface
                                    ? "border-[rgba(148,163,184,0.28)] bg-white/6 text-[#CBD5E1] hover:bg-white/12"
                                    : "border-[#38487E]/25 bg-[#38487E]/8 text-[#2F4073] hover:bg-[#38487E]/15"
                              }`}
                            >
                              <span className="truncate max-w-[140px]">{item.entryName}</span>
                              <span className="shrink-0 text-[11px] opacity-70">
                                {formatHitReasonBadge(item.reason)}
                              </span>
                            </button>
                          );
                        })}
                      </div>

                      {activeSelectedLore && (
                        <div
                          className={`mt-1.5 rounded-md border p-2.5 text-[12px] leading-relaxed space-y-1.5 ${
                            isDarkSurface
                              ? "border-[rgba(205,174,122,0.28)] bg-[#171412] text-[#E5DED3]"
                              : "border-[#C5A265]/55 bg-[#FFFDF8] text-[#3C2F23]"
                          }`}
                        >
                          <div className="flex items-center justify-between gap-1.5 border-b border-[#C5A265]/28 pb-1">
                            <span className={`truncate font-semibold ${accentLinkClass}`}>
                              {activeSelectedLore.entryName}
                            </span>
                            <button
                              type="button"
                              onClick={() => dispatchJumpToLore(activeSelectedLore)}
                              className={`inline-flex shrink-0 items-center gap-0.5 text-[11.5px] font-medium hover:underline cursor-pointer ${crimsonLinkClass}`}
                            >
                              <span>跳藏书阁</span>
                              <ExternalLinkIcon className="h-3 w-3" />
                            </button>
                          </div>
                          <div className="max-h-[128px] overflow-y-auto whitespace-pre-line break-words select-text text-[12px] leading-[1.6] opacity-90">
                            {activeSelectedLore.content || "（点击右上角「跳藏书阁」查看完整条目内容）"}
                          </div>
                        </div>
                      )}
                    </>
                  ) : (
                    <div className={`text-[12px] leading-snug ${mutedText}`}>
                      本幕暂无触发词条；推进剧情或挂载世界书后将自动展示。
                    </div>
                  )}
                </div>
              )}

              {/* Block 4: Recent Chapters Quick-Jump (fills lower space cleanly when no MVU/Memory tables) */}
              {frontispieceStatusBlocks.length === 0 &&
                memorySnapshotRows.length === 0 &&
                chapterIndexEntries.length > 1 && (
                  <div className={`rounded-lg border p-2.5 space-y-1.5 ${cardBg}`}>
                    <div className="flex items-center justify-between text-[12px]">
                      <span className="inline-flex items-center gap-1 font-semibold">
                        <SparklesIcon className="h-3 w-3 text-[#C5A265]" />
                        <span>近期章回</span>
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setActiveTab("chapters");
                        }}
                        className={`inline-flex items-center gap-0.5 text-[11.5px] hover:underline cursor-pointer ${accentLinkClass}`}
                      >
                        <span>全部 ({chapterIndexEntries.length})</span>
                        <ExternalLinkIcon className="h-3 w-3" />
                      </button>
                    </div>
                    <div className="space-y-1">
                      {[...chapterIndexEntries]
                        .slice(-4)
                        .reverse()
                        .map((entry) => {
                          const isCurrent = entry.pageIndex === activePageIndex;
                          return (
                            <button
                              key={entry.nodeId || entry.pageIndex}
                              type="button"
                              onClick={() => {
                                theaterFoley.playClick("soft");
                                onSelectPage?.(entry.pageIndex);
                              }}
                              className={`flex w-full items-center gap-1.5 rounded px-2 py-1 text-left text-[12px] transition cursor-pointer ${
                                isCurrent
                                  ? isDarkSurface
                                    ? "bg-[#9E3B49]/22 font-medium text-[#F5E8EA]"
                                    : "bg-[#9E3B49]/12 font-medium text-[#6F1E2A]"
                                  : "hover:bg-[#C5A265]/14"
                              }`}
                            >
                              <span className="shrink-0 font-mono text-[11px] opacity-75">
                                #{entry.pageNumber}
                              </span>
                              <span className="min-w-0 flex-1 truncate opacity-90">
                                {entry.userPrompt || entry.preview || "（开篇幕）"}
                              </span>
                            </button>
                          );
                        })}
                    </div>
                  </div>
                )}

              {/* Block 5: Optional Character Bio Quick Note */}
              {prefs.showBioNote && (activeCard?.personality || activeCard?.description) && (
                <div className={`rounded-lg border p-2.5 text-[12px] leading-relaxed ${cardBg}`}>
                  <div className="mb-1 inline-flex items-center gap-1 font-semibold">
                    <SparklesIcon className="h-3 w-3 text-[#C5A265]" />
                    <span>设定提要</span>
                  </div>
                  <div className="line-clamp-4 opacity-85 whitespace-pre-line">
                    {activeCard.personality || activeCard.description}
                  </div>
                </div>
              )}
            </div>
          )}

          {/* TAB 2: CHAPTERS (`章回`) */}
          {activeTab === "chapters" && (
            <div className="theater-scroll mt-1.5 flex-1 min-h-0 overflow-y-auto space-y-1.5 pr-0.5">
              {chapterIndexEntries.length > 0 ? (
                [...chapterIndexEntries].reverse().map((entry) => {
                  const isCurrent = entry.pageIndex === activePageIndex;
                  return (
                    <button
                      key={entry.nodeId || entry.pageIndex}
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onSelectPage?.(entry.pageIndex);
                      }}
                      className={`w-full rounded-lg border px-2.5 py-1.5 text-left transition cursor-pointer ${
                        isCurrent
                          ? isDarkSurface
                            ? "border-[#D47A86]/55 bg-[#9E3B49]/22 text-[#F5E8EA]"
                            : "border-[#9E3B49]/45 bg-[#9E3B49]/10 text-[#6F1E2A]"
                          : `${cardBg} hover:border-[#C5A265]/75`
                      }`}
                    >
                      <div className="flex items-center justify-between gap-1 text-[12px]">
                        <span className="font-semibold tracking-wide">
                          {toRomanNumeral(entry.pageNumber)} · 第 {entry.pageNumber} 幕
                        </span>
                        <span className="flex items-center gap-1 text-[11px] opacity-80">
                          {entry.hasCg ? <ImageIcon className="h-3 w-3" /> : null}
                          {entry.siblingCount > 1 ? `分支${entry.siblingCount}` : ""}
                          {entry.isArchived ? "封" : ""}
                          {isCurrent ? "当前" : ""}
                        </span>
                      </div>
                      <div className={`mt-0.5 truncate text-[12px] ${isCurrent ? "opacity-90" : mutedText}`}>
                        {entry.userPrompt || entry.preview || "（开篇幕）"}
                      </div>
                    </button>
                  );
                })
              ) : (
                <div className={`rounded-lg border p-3 text-center text-[12px] ${cardBg} ${mutedText}`}>
                  当前为旅途初章，发送回合后将在此生成可跳转章回目录。
                </div>
              )}
            </div>
          )}

          {/* TAB 3: CHARACTER & CAST DOSSIER (`角色`) */}
          {activeTab === "character" && (
            <div className="theater-scroll mt-1.5 flex-1 min-h-0 overflow-y-auto space-y-2 pr-0.5 text-[12px]">
              <div className={`rounded-lg border p-2.5 space-y-1.5 ${cardBg}`}>
                <div className="flex items-center justify-between gap-1">
                  <span className="font-semibold">{activeCard?.name ?? "伊蕾娜"}</span>
                  {(activeCard?.alternateGreetings?.length ?? 0) > 0 && (
                    <span className={`text-[11.5px] ${mutedText}`}>
                      {(activeCard?.alternateGreetings?.length ?? 0) + 1} 个开场
                    </span>
                  )}
                </div>
                {(activeCard?.tags?.length ?? 0) > 0 && (
                  <div className="flex flex-wrap gap-1 pt-0.5">
                    {activeCard!.tags.slice(0, 8).map((tag) => (
                      <span
                        key={tag}
                        className="rounded-full border border-[#C5A265]/38 bg-[#C5A265]/10 px-2 py-0.5 text-[11px]"
                      >
                        {tag}
                      </span>
                    ))}
                  </div>
                )}
                {(activeCard?.personality || activeCard?.description) && (
                  <div className={`pt-1 whitespace-pre-line leading-relaxed max-h-[150px] overflow-y-auto select-text ${mutedText}`}>
                    {activeCard?.personality || activeCard?.description}
                  </div>
                )}
              </div>

              <div className={`rounded-lg border p-2.5 space-y-1.5 ${cardBg}`}>
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-1 font-semibold">
                    <SparklesIcon className="h-3 w-3 text-[#C5A265]" />
                    <span>同场客串 ({guestCards.length}/3)</span>
                  </span>
                  {onOpenCastSettings && (
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onOpenCastSettings();
                      }}
                      className={`inline-flex items-center gap-0.5 text-[11.5px] hover:underline cursor-pointer ${accentLinkClass}`}
                    >
                      <span>配置</span>
                      <ExternalLinkIcon className="h-3 w-3" />
                    </button>
                  )}
                </div>
                {guestCards.length > 0 ? (
                  <div className="flex flex-wrap gap-1.5">
                    {guestCards.map((g) => (
                      <span
                        key={g.id}
                        className={`rounded-md border px-2 py-0.5 text-[11.5px] ${guestChipClass}`}
                      >
                        {g.name}
                      </span>
                    ))}
                  </div>
                ) : (
                  <div className={mutedText}>未挂载客串角色（可点「配置」拉入最多 3 位客串）。</div>
                )}
              </div>
            </div>
          )}

          {/* Compact Footer Plate: Preset Name + Scope Pill + Worldbook Count */}
          <div
            className={`mt-1.5 flex shrink-0 items-center justify-between gap-1.5 border-t pt-1.5 text-[12px] ${dividerBorder}`}
          >
            <div className="flex min-w-0 items-center gap-1.5">
              <span className={`truncate font-medium ${headingText}`} title={activePresetName}>
                {activePresetName}
              </span>
              {activePresetScopeTag && (
                <span
                  title={activePresetScopeTag.title}
                  className={`shrink-0 rounded-full border px-1.5 py-0 text-[11px] leading-tight ${assetBadgeToneClass(
                    activePresetScopeTag.tone,
                  )}`}
                >
                  {activePresetScopeTag.label}
                </span>
              )}
            </div>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onOpenWorldbookInspector();
              }}
              title={
                linkedExternalWbCount > 0
                  ? `含本卡内嵌 + ${linkedExternalWbCount} 本卡绑外挂世界书`
                  : "查看世界书与拼装透视"
              }
              className={`shrink-0 text-[12px] hover:underline cursor-pointer ${accentLinkClass}`}
            >
              世界书 {totalLoreCount}
              {linkedExternalWbCount > 0 ? ` · 绑${linkedExternalWbCount}` : ""}
              {resolvedLoreHits.length > 0 ? ` · 命中 ${resolvedLoreHits.length}` : ""}
            </button>
          </div>
        </div>
      </div>
    </section>
  );
});
