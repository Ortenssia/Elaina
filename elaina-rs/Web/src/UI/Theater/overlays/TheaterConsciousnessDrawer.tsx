import React, { useEffect, useState } from "react";
import type {
  TheaterPersonaAnalyzerConfig,
  TheaterPersonaDossierGroup,
  TheaterSession,
} from "../../../Service/theaterApi";
import { theaterFoley } from "../theaterFoley";
import { SparklesIcon, XIcon } from "../TheaterIcons";
import { TheaterPersonaAnalyzerPanel } from "../TheaterPersonaAnalyzerPanel";

export interface TheaterConsciousnessDrawerProps {
  activeSession: TheaterSession;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  running: boolean;
  cancelling?: boolean;
  saving: boolean;
  onClose: () => void;
  onUpdateAnalyzer: (payload: {
    enabled?: boolean;
    config?: TheaterPersonaAnalyzerConfig;
    initDefault?: boolean;
    templateId?: string;
    importRubyJson?: string;
  }) => Promise<void>;
  onRunAnalyzer: (taskId?: string) => Promise<void>;
  onCancelAnalyzer?: () => Promise<void>;
  onUpdateDossierEntry: (payload: {
    entryId: string;
    title?: string;
    content?: string;
    group?: TheaterPersonaDossierGroup;
    enabled?: boolean;
    constant?: boolean;
    extraKeys?: string[];
    delete?: boolean;
  }) => Promise<void>;
  onShowNotice: (msg: string) => void;
}

/**
 * Standalone slide-over drawer for the Theater Consciousness Engine (`意识`).
 * Mirrors `TheaterNotesDrawer` geometry and adaptive dark/parchment styling via
 * `.parchment-page.theater-subpanel`.
 *
 * Director Mode (spoiler-gated) is kept strictly local to the drawer and
 * automatically reset whenever the active session changes so no previous card's
 * spoilers flash across session switches.
 */
export const TheaterConsciousnessDrawer: React.FC<TheaterConsciousnessDrawerProps> = ({
  activeSession,
  availableModelGroups,
  running,
  cancelling = false,
  saving,
  onClose,
  onUpdateAnalyzer,
  onRunAnalyzer,
  onCancelAnalyzer,
  onUpdateDossierEntry,
  onShowNotice,
}) => {
  const [directorMode, setDirectorMode] = useState(false);

  useEffect(() => {
    setDirectorMode(false);
  }, [activeSession.id]);

  const activeTemplateId = (activeSession.personaAnalyzerConfig?.templateId ?? "")
    .trim()
    .toLowerCase();
  const isFourAxis = activeTemplateId === "living_mind_four";

  return (
    <div
      onClick={() => {
        theaterFoley.playDrawerRustle();
        onClose();
      }}
      className="absolute inset-0 z-40 flex justify-end bg-[#1D1714]/28"
    >
      <aside
        role="dialog"
        aria-modal="true"
        aria-label="意识引擎"
        data-testid="consciousness-drawer"
        onClick={(e) => e.stopPropagation()}
        className={`parchment-page grimoire-sheet theater-subpanel relative h-full ${
          directorMode ? "w-[780px]" : "w-[540px]"
        } max-w-full border-l border-[#C5A265]/65 flex flex-col text-[#2F2418] overflow-hidden shadow-[-14px_0_40px_rgba(68,50,30,0.22)] transition-[width] duration-200`}
      >
        <div className="flex items-center justify-between gap-3 border-b border-[#D8C29B] bg-[#F4E9D6]/65 px-4 py-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <SparklesIcon className="h-4 w-4 shrink-0 text-[#7A2A34]" />
              <h2
                style={{ fontFamily: "var(--font-display)" }}
                className="text-[16px] font-semibold tracking-[0.04em] text-[#332418]"
              >
                意识
              </h2>
              {directorMode && (
                <span
                  data-testid="director-mode-header-badge"
                  className="whitespace-nowrap rounded-full border border-[#9E3B49] bg-[#F8E7E2] px-2 py-0.5 text-[12px] font-medium text-[#7A2A34]"
                >
                  导演视角 · 含剧透
                </span>
              )}
              {running && (
                <span className="whitespace-nowrap rounded-full border border-[#9E3B49] bg-[#F8E7E2] px-2 py-0.5 text-[12px] font-medium text-[#7A2A34]">
                  推演中
                </span>
              )}
            </div>
            <div className="mt-0.5 text-[13px] leading-[1.5] text-[#7D6A50]">
              {isFourAxis
                ? "四元意识（试用） · 场域 / 本体 / 认识 / 目的 · 分支履历与导演审阅"
                : "是论心智 · 存在底色 · 诠释与生成"}
            </div>
          </div>

          <button
            type="button"
            onClick={() => {
              theaterFoley.playDrawerRustle();
              onClose();
            }}
            aria-label="关闭意识抽屉"
            title="关闭"
            className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-[#C5A265]/45 bg-[#FFFDF7]/80 text-[#7D6A50] transition-colors hover:bg-[#EFE2C6] hover:text-[#2F2418] cursor-pointer"
          >
            <XIcon className="h-4 w-4" />
          </button>
        </div>

        <TheaterPersonaAnalyzerPanel
          activeSession={activeSession}
          availableModelGroups={availableModelGroups}
          running={running}
          cancelling={cancelling}
          saving={saving}
          directorMode={directorMode}
          onDirectorModeChange={setDirectorMode}
          onUpdateAnalyzer={onUpdateAnalyzer}
          onRunAnalyzer={onRunAnalyzer}
          onCancelAnalyzer={onCancelAnalyzer}
          onUpdateDossierEntry={onUpdateDossierEntry}
          onShowNotice={onShowNotice}
        />
      </aside>
    </div>
  );
};
