import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { theaterApi, type TheaterStateSnapshot } from "../../Service/theaterApi";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import "./TheaterFolio.css";
import { confirmTheaterAction } from "./theaterConfirmStore";
import { TheaterConfirmDialogHost } from "./overlays/TheaterConfirmDialogHost";
import { buildCodexUiTokens, CODEX_SECTION_GUIDES } from "./Codex/codexHelpers";
import { useCodexHydration, useIsDarkCodex } from "./Codex/codexHooks";
import type {
  CodexDirtyReporter,
  CodexSection,
  TheaterCodexViewProps,
  TheaterCodexWorldbookJump,
} from "./Codex/codexTypes";

export type { CodexSection, TheaterCodexViewProps, TheaterCodexWorldbookJump };

const PresetsTab = lazy(() => import("./Codex/PresetsTab"));
const WorldbooksTab = lazy(() => import("./Codex/WorldbooksTab"));
const RegexTab = lazy(() => import("./Codex/RegexTab"));
const ModelsTab = lazy(() => import("./Codex/ModelsTab"));
const PersonasTab = lazy(() => import("./Codex/PersonasTab"));
const TypographyTab = lazy(() => import("./Codex/TypographyTab"));
const UpdatesTab = lazy(() => import("./Codex/UpdatesTab"));
const InspectorTab = lazy(() => import("./Codex/InspectorTab"));

function CodexTabLoadingFallback({ isDarkCodex }: { isDarkCodex: boolean }) {
  return (
    <div
      className={`flex min-h-0 flex-1 items-center justify-center p-6 text-[13px] ${
        isDarkCodex ? "text-[#9CA3AF]" : "text-[#7D6A50]"
      }`}
    >
      <div
        className={`flex items-center gap-2.5 rounded-[8px] border px-4 py-2.5 ${
          isDarkCodex
            ? "border-white/12 bg-[#1B1D22]/85 text-[#D4DAE4]"
            : "border-[#DECBA8] bg-[#FCF7EC]/90 text-[#6D5A42]"
        }`}
      >
        <span className="inline-block h-2 w-2 animate-pulse rounded-full bg-[#8E3535]" />
        <span>正在展卷加载模块……</span>
      </div>
    </div>
  );
}

export function TheaterCodexView({
  embeddedInSettings = false,
  snapshot: externalSnapshot,
  onSnapshotChange,
  activeSession = null,
  activeCard = null,
  onRefreshState,
  onSessionUpdated,
  onClose,
  initialSection = "presets",
  initialPresetSubTab,
  initialWorldbookSeed = null,
  initialWorldbookJump = null,
  initialModelTarget = null,
}: TheaterCodexViewProps) {
  const [localSnapshot, setLocalSnapshot] = useState<TheaterStateSnapshot | null>(
    externalSnapshot ?? null,
  );
  const snapshot = externalSnapshot ?? localSnapshot;

  const [section, setSection] = useState<CodexSection>(initialSection);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Cross-tab shared selection & persistent UI state
  const [selectedPresetId, setSelectedPresetId] = useState<string>("");
  const [selectedWbKey, setSelectedWbKey] = useState<string>("");
  const [proseMonoMode, setProseMonoMode] = useState(false);
  const wbScrollMapRef = useRef<Map<string, number>>(new Map());
  const presetBlockScrollMapRef = useRef<Map<string, number>>(new Map());
  const lastConsumedWorldbookSeedIdRef = useRef<number>(0);
  const lastConsumedWorldbookJumpNonceRef = useRef<number>(0);
  const [regexScopeRequest, setRegexScopeRequest] = useState<{
    scope: "global" | "card" | "preset";
    nonce: number;
  } | null>(null);

  // Unsaved-draft dirty guard across tab switches & closing Codex
  const activeTabDirtyRef = useRef<CodexDirtyReporter>({ dirty: false, label: "" });
  const reportTabDirty = useCallback((state: CodexDirtyReporter) => {
    activeTabDirtyRef.current = state;
  }, []);

  const runWithDiscardGuard = useCallback((actionDesc: string, action: () => void) => {
    if (!activeTabDirtyRef.current.dirty) {
      action();
      return;
    }
    const label = activeTabDirtyRef.current.label || "当前页面";
    void confirmTheaterAction({
      title: `放弃${label}修改？`,
      message: `当前${label}存在未保存的修改，${actionDesc}将放弃这些修改。确定继续？`,
      confirmLabel: "确定放弃",
      cancelLabel: "继续编辑",
    }).then((ok) => {
      if (ok) action();
    });
  }, []);

  const handleSelectSection = useCallback(
    (nextSection: CodexSection) => {
      if (nextSection === section) return;
      runWithDiscardGuard("切换标签页", () => {
        activeTabDirtyRef.current = { dirty: false, label: "" };
        setSection(nextSection);
      });
    },
    [section, runWithDiscardGuard],
  );

  const handleRequestClose = useCallback(() => {
    if (!onClose) return;
    runWithDiscardGuard("关闭藏书阁", () => {
      onClose();
    });
  }, [onClose, runWithDiscardGuard]);

  const codexRootRef = useRef<HTMLDivElement | null>(null);
  const isDarkCodex = useIsDarkCodex(codexRootRef, embeddedInSettings, section);

  // Switch to worldbooks automatically when an external jump or excerpt seed arrives
  useEffect(() => {
    if (
      initialWorldbookJump &&
      initialWorldbookJump.nonce !== lastConsumedWorldbookJumpNonceRef.current
    ) {
      setSection("worldbooks");
    }
  }, [initialWorldbookJump]);

  useEffect(() => {
    if (
      initialWorldbookSeed &&
      initialWorldbookSeed.id !== lastConsumedWorldbookSeedIdRef.current
    ) {
      setSection("worldbooks");
    }
  }, [initialWorldbookSeed]);

  const reloadAll = useCallback(async () => {
    if (onRefreshState) {
      await onRefreshState();
    } else {
      const next = await theaterApi.getState({ slim: true });
      setLocalSnapshot(next);
    }
  }, [onRefreshState]);

  useEffect(() => {
    if (!externalSnapshot) {
      theaterApi
        .getState({ slim: true })
        .then(setLocalSnapshot)
        .catch((err) => setNotice(`载入藏书阁失败：${String(err)}`));
    }
  }, [externalSnapshot]);

  const showFlash = useCallback((msg: string) => {
    setNotice(msg);
    window.setTimeout(() => {
      setNotice((prev) => (prev === msg ? null : prev));
    }, 4200);
  }, []);

  const { presets, worldbooks, hydration } = useCodexHydration({
    snapshot,
    externalSnapshot,
    setLocalSnapshot,
    onSnapshotChange,
    setNotice,
  });

  const cards = useMemo(() => snapshot?.cards ?? [], [snapshot]);
  const sessions = useMemo(() => snapshot?.sessions ?? [], [snapshot]);
  const globalRegexScripts = useMemo(() => snapshot?.regexScripts ?? [], [snapshot]);
  const modelProfiles = useMemo(() => snapshot?.modelProfiles ?? [], [snapshot]);
  const personas = useMemo(() => snapshot?.personas ?? [], [snapshot]);
  const cardWorldbookPrefs = useMemo(() => snapshot?.cardWorldbookPrefs ?? {}, [snapshot]);
  const cardPresetPrefs = useMemo(() => snapshot?.cardPresetPrefs ?? {}, [snapshot]);
  const defaultPersonaId = snapshot?.defaultPersonaId ?? personas[0]?.id ?? "";
  const activePresetId = snapshot?.activePresetId ?? presets[0]?.id ?? "";

  const ui = useMemo(
    () => buildCodexUiTokens(embeddedInSettings, proseMonoMode, isDarkCodex),
    [embeddedInSettings, proseMonoMode, isDarkCodex],
  );

  const surfaceBg = embeddedInSettings
    ? "bg-[#FAF4E8]/92 border-[#C8AE82]"
    : "bg-[#F8F0E0] border-[#C5A776]";

  const handleOpenGlobalRegex = useCallback(() => {
    runWithDiscardGuard("切换至正则页", () => {
      activeTabDirtyRef.current = { dirty: false, label: "" };
      setRegexScopeRequest((prev) => ({ scope: "global", nonce: (prev?.nonce ?? 0) + 1 }));
      setSection("regex");
    });
  }, [runWithDiscardGuard]);

  const sharedTabProps = {
    ui,
    isDarkCodex,
    busy,
    setBusy,
    setNotice,
    showFlash,
    reloadAll,
    onReportDirty: reportTabDirty,
  };

  return (
    <div
      ref={codexRootRef}
      className={`theater-subpanel theater-codex-surface flex h-full min-h-0 flex-col overflow-hidden rounded-[4px] border text-[#2F2418] ${surfaceBg}`}
      style={{
        fontFamily: '"LXGW WenKai", "Noto Serif SC", Georgia, serif',
        colorScheme: embeddedInSettings ? "light" : undefined,
        boxShadow: "inset 0 0 0 1px rgba(255,253,248,0.72)",
      }}
    >
      {/* Codex Ledger Header */}
      <div className="flex flex-col gap-2 border-b border-[#DCCAA8] bg-[#F3E8D3]/80 px-3 sm:px-4 py-2.5 md:flex-row md:flex-wrap md:items-center md:justify-between">
        <div className="flex min-w-0 flex-col gap-2 md:flex-row md:items-center md:gap-4">
          <div className="flex items-center justify-between gap-2">
            <div className="flex min-w-0 items-baseline gap-2">
              <span className="shrink-0 whitespace-nowrap text-[16px] font-semibold tracking-[0.06em] text-[#2B2015]">
                藏书阁
              </span>
              <span className="hidden sm:inline truncate text-[12px] tracking-[0.1em] text-[#8E7858]">
                典籍卷轴 · 预设 / 世界书 / 正则 / 模型 / 墨韵
              </span>
            </div>
            {onClose && (
              <div className="shrink-0 md:hidden">
                <GrimoireButton variant="parchment" size="sm" onClick={handleRequestClose}>
                  返回正页
                </GrimoireButton>
              </div>
            )}
          </div>

          <nav className="flex w-full flex-nowrap items-center gap-1 overflow-x-auto pb-0.5 text-[13px] md:w-auto md:pb-0 [scrollbar-width:none]">
            {(
              [
                ["presets", `叙事预设 (${presets.length})`],
                ["worldbooks", `世界书 (${worldbooks.length})`],
                ["regex", `正则脚本 (${globalRegexScripts.length})`],
                ["models", `模型配置 (${modelProfiles.length})`],
                ["personas", `玩家人设 (${personas.length})`],
                ["typography", "墨韵排版"],
                [
                  "updates",
                  (() => {
                    const subs = snapshot?.subscriptions ?? [];
                    const pending = subs.filter((s) => s.hasUpdate).length;
                    return pending > 0 ? `更新中心 (${pending} 新)` : `更新中心 (${subs.length})`;
                  })(),
                ],
                ...(activeSession ? [["inspector", "拼装透视"] as const] : []),
              ] as const
            ).map(([key, label]) => {
              const active = section === key;
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => handleSelectSection(key)}
                  className={`shrink-0 whitespace-nowrap border-b-2 px-2.5 py-1 transition-colors cursor-pointer ${
                    active
                      ? "border-[#8E3535] font-medium text-[#7F2A2A]"
                      : "border-transparent text-[#6A5740] hover:text-[#2F2418]"
                  }`}
                >
                  {label}
                </button>
              );
            })}
          </nav>
        </div>

        <div className="flex items-center gap-2 empty:hidden">
          {notice && (
            <span className="rounded-[6px] border border-[#D4B98C] bg-[#FDF6E7] px-2.5 py-0.5 text-[12px] text-[#7A3528]">
              {notice}
            </span>
          )}
          {onClose && (
            <div className="hidden md:block">
              <GrimoireButton variant="parchment" size="sm" onClick={handleRequestClose}>
                返回正页
              </GrimoireButton>
            </div>
          )}
        </div>
      </div>

      {/* Calm 1-Line Contextual Section Guide Strip */}
      <div className="border-b border-[#E4D4B5] bg-[#FAF4E8]/85 px-4 py-1.5 text-[12px] text-[#756046]">
        {CODEX_SECTION_GUIDES[section]}
      </div>

      {/* Lazy-Loaded Domain Tab Content */}
      <Suspense fallback={<CodexTabLoadingFallback isDarkCodex={isDarkCodex} />}>
        {section === "presets" && (
          <PresetsTab
            {...sharedTabProps}
            presets={presets}
            cards={cards}
            sessions={sessions}
            cardPresetPrefs={cardPresetPrefs}
            activePresetId={activePresetId}
            activeSession={activeSession}
            activeCard={activeCard}
            onSessionUpdated={onSessionUpdated}
            selectedPresetId={selectedPresetId}
            onSelectedPresetIdChange={setSelectedPresetId}
            initialPresetSubTab={initialPresetSubTab}
            proseMonoMode={proseMonoMode}
            setProseMonoMode={setProseMonoMode}
            presetBlockScrollMapRef={presetBlockScrollMapRef}
            hydration={hydration}
          />
        )}

        {section === "worldbooks" && (
          <WorldbooksTab
            {...sharedTabProps}
            worldbooks={worldbooks}
            cards={cards}
            sessions={sessions}
            cardWorldbookPrefs={cardWorldbookPrefs}
            globalRegexScripts={globalRegexScripts}
            activeSession={activeSession}
            activeCard={activeCard}
            onSessionUpdated={onSessionUpdated}
            selectedWbKey={selectedWbKey}
            onSelectedWbKeyChange={setSelectedWbKey}
            proseMonoMode={proseMonoMode}
            setProseMonoMode={setProseMonoMode}
            wbScrollMapRef={wbScrollMapRef}
            hydration={hydration}
            initialWorldbookSeed={initialWorldbookSeed}
            initialWorldbookJump={initialWorldbookJump}
            lastConsumedWorldbookSeedIdRef={lastConsumedWorldbookSeedIdRef}
            lastConsumedWorldbookJumpNonceRef={lastConsumedWorldbookJumpNonceRef}
            onOpenGlobalRegex={handleOpenGlobalRegex}
          />
        )}

        {section === "regex" && (
          <RegexTab
            {...sharedTabProps}
            presets={presets}
            worldbooks={worldbooks}
            globalRegexScripts={globalRegexScripts}
            selectedPresetId={selectedPresetId}
            activePresetId={activePresetId}
            activeSession={activeSession}
            activeCard={activeCard}
            hydration={hydration}
            scopeRequest={regexScopeRequest}
          />
        )}

        {section === "typography" && (
          <TypographyTab
            {...sharedTabProps}
            snapshotInjectTypographyGuide={snapshot?.injectTypographyGuide}
            onRefreshState={onRefreshState}
          />
        )}

        {section === "models" && (
          <ModelsTab
            {...sharedTabProps}
            modelProfiles={modelProfiles}
            initialModelTarget={initialModelTarget}
          />
        )}

        {section === "personas" && (
          <PersonasTab
            {...sharedTabProps}
            personas={personas}
            defaultPersonaId={defaultPersonaId}
            activeSession={activeSession}
            onSessionUpdated={onSessionUpdated}
          />
        )}

        {section === "inspector" && activeSession && (
          <InspectorTab {...sharedTabProps} activeSession={activeSession} />
        )}

        {section === "updates" && (
          <UpdatesTab
            cards={cards}
            worldbooks={worldbooks}
            presets={presets}
            subscriptions={snapshot?.subscriptions ?? []}
            onRefreshState={reloadAll}
            onNotice={setNotice}
          />
        )}
      </Suspense>
      {embeddedInSettings && <TheaterConfirmDialogHost />}
    </div>
  );
}
