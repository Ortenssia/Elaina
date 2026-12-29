import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  DEFAULT_INDEXTTS25_EMOTION_LABELS,
  DEFAULT_INDEXTTS25_EMOTION_PRESETS,
} from "../../Service/theaterApi";
import type {
  TheaterReaderController,
  TheaterReaderEngineMode,
} from "./hooks/useTheaterReader";
import { theaterFoley } from "./theaterFoley";
import { Select, type SelectGroup } from "../ui/select";

/**
 * Bespoke 1.5px stroke 3-bar linear waveform SVG.
 * Gently animates bar heights when `active` is true.
 */
export const ReaderWaveformIcon: React.FC<{
  active?: boolean;
  className?: string;
}> = ({ active = false, className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={`${className} ${active ? "theater-reader-wave-active" : ""}`}
  >
    <line className="theater-wave-bar-1" x1="3.5" y1="5.5" x2="3.5" y2="10.5" />
    <line className="theater-wave-bar-2" x1="8" y1="2.75" x2="8" y2="13.25" />
    <line className="theater-wave-bar-3" x1="12.5" y1="4.75" x2="12.5" y2="11.25" />
  </svg>
);

const ReaderPlayIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <polygon points="5.25,3.25 12.75,8 5.25,12.75" />
  </svg>
);

const ReaderPauseIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <line x1="5.75" y1="3.5" x2="5.75" y2="12.5" />
    <line x1="10.25" y1="3.5" x2="10.25" y2="12.5" />
  </svg>
);

const ReaderSpinnerIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    aria-hidden="true"
    className={`${className} animate-spin`}
  >
    <circle cx="8" cy="8" r="5.25" strokeOpacity="0.22" />
    <path d="M8 2.75A5.25 5.25 0 0 1 13.25 8" />
  </svg>
);

const ReaderPrevIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <line x1="4" y1="4" x2="4" y2="12" />
    <polyline points="11.5,4 6.5,8 11.5,12" />
  </svg>
);

const ReaderNextIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <polyline points="4.5,4 9.5,8 4.5,12" />
    <line x1="12" y1="4" x2="12" y2="12" />
  </svg>
);

const ReaderTimbreIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <line x1="2.75" y1="4.5" x2="13.25" y2="4.5" />
    <circle cx="6" cy="4.5" r="1.5" fill="currentColor" fillOpacity="0.15" />
    <line x1="2.75" y1="8.5" x2="13.25" y2="8.5" />
    <circle cx="10.5" cy="8.5" r="1.5" fill="currentColor" fillOpacity="0.15" />
    <line x1="2.75" y1="12.5" x2="13.25" y2="12.5" />
    <circle cx="7.25" cy="12.5" r="1.5" fill="currentColor" fillOpacity="0.15" />
  </svg>
);

const ReaderChevronIcon: React.FC<{ open?: boolean; className?: string }> = ({
  open = false,
  className = "h-3 w-3",
}) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={`${className} transition-transform duration-150 ${open ? "rotate-180" : ""}`}
  >
    <polyline points="4.25,6.25 8,10 11.75,6.25" />
  </svg>
);

const ReaderCloseIcon: React.FC<{ className?: string }> = ({ className = "h-3.5 w-3.5" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <line x1="4.25" y1="4.25" x2="11.75" y2="11.75" />
    <line x1="11.75" y1="4.25" x2="4.25" y2="11.75" />
  </svg>
);

export interface TheaterReaderBarProps {
  reader: TheaterReaderController;
  isModernTavernSurface: boolean;
  isDarkResolvedSurface: boolean;
}

export function formatKokoroVoiceLabel(voiceId: string): string {
  const id = voiceId.trim();
  const zf = id.match(/^zf_(\d+)$/i);
  if (zf) return `中文女声 #${zf[1]} (${id})`;
  const zm = id.match(/^zm_(\d+)$/i);
  if (zm) return `中文男声 #${zm[1]} (${id})`;
  const af = id.match(/^af_([a-z0-9_-]+)$/i);
  if (af) return `英文女声 · ${af[1]} (${id})`;
  const bf = id.match(/^bf_([a-z0-9_-]+)$/i);
  if (bf) return `英式女声 · ${bf[1]} (${id})`;
  const am = id.match(/^am_([a-z0-9_-]+)$/i);
  if (am) return `英文男声 · ${am[1]} (${id})`;
  const bm = id.match(/^bm_([a-z0-9_-]+)$/i);
  if (bm) return `英式男声 · ${bm[1]} (${id})`;
  return id;
}

function formatReaderSpeedLabel(speed: number): string {
  const hundredths = Math.round(speed * 100);
  if (hundredths % 10 === 0) {
    return `${(hundredths / 100).toFixed(1)}×`;
  }
  return `${(hundredths / 100).toFixed(2)}×`;
}

/**
 * Floating narrative reader control strip mounted above the composer only while
 * reading is active (`status !== "idle"`). Uses strictly bespoke 1.5px linear SVGs.
 */
export const TheaterReaderBar = React.memo(function TheaterReaderBar({
  reader,
  isModernTavernSurface,
  isDarkResolvedSurface,
}: TheaterReaderBarProps) {
  const [voiceMenuOpen, setVoiceMenuOpen] = useState(false);
  const [emoSlidersOpen, setEmoSlidersOpen] = useState(false);
  const [narratorDraft, setNarratorDraft] = useState(reader.narratorVoice);
  const [dialogueDraft, setDialogueDraft] = useState(reader.dialogueVoice);
  const [refAudioDraft, setRefAudioDraft] = useState(reader.effectiveIndexRefAudioPath);
  const popoverRootRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setNarratorDraft(reader.narratorVoice);
  }, [reader.narratorVoice]);

  useEffect(() => {
    setDialogueDraft(reader.dialogueVoice);
  }, [reader.dialogueVoice]);

  useEffect(() => {
    setRefAudioDraft(reader.effectiveIndexRefAudioPath);
  }, [reader.effectiveIndexRefAudioPath]);

  useEffect(() => {
    if (!voiceMenuOpen) return;
    void reader.ensureVoicesLoaded();
    const onPointerDown = (e: MouseEvent) => {
      if (e.target instanceof Element && e.target.closest("[data-elaina-select-content]")) {
        return;
      }
      if (
        popoverRootRef.current &&
        e.target instanceof Node &&
        !popoverRootRef.current.contains(e.target)
      ) {
        setVoiceMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (document.querySelector("[data-elaina-select-content]")) return;
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        setVoiceMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [voiceMenuOpen, reader]);

  const narrationPresets = useMemo(
    () => (reader.voicesInfo?.curatedPresets ?? []).filter((p) => p.group === "narration"),
    [reader.voicesInfo?.curatedPresets],
  );
  const dialoguePresets = useMemo(
    () => (reader.voicesInfo?.curatedPresets ?? []).filter((p) => p.group === "dialogue"),
    [reader.voicesInfo?.curatedPresets],
  );
  const allVoices = reader.voicesInfo?.voices ?? [];
  const groupedVoices = useMemo(() => {
    const zhFemale: string[] = [];
    const zhMale: string[] = [];
    const enOther: string[] = [];
    for (const v of allVoices) {
      if (/^zf_/i.test(v)) zhFemale.push(v);
      else if (/^zm_/i.test(v)) zhMale.push(v);
      else enOther.push(v);
    }
    return { zhFemale, zhMale, enOther };
  }, [allVoices]);

  const indexMeta = reader.voicesInfo?.indexTts25;
  const emotionLabels = indexMeta?.emotionLabels ?? DEFAULT_INDEXTTS25_EMOTION_LABELS;
  const emotionPresets = indexMeta?.emotionPresets ?? DEFAULT_INDEXTTS25_EMOTION_PRESETS;
  const sampleRefAudios = indexMeta?.sampleRefAudios ?? [];

  if (reader.status === "idle") return null;

  const isDark = isDarkResolvedSurface;
  const totalCount = reader.segments.length;
  const currentOrdinal = totalCount > 0 ? Math.min(totalCount, reader.currentIndex + 1) : 0;
  const segKind = reader.activeSegment?.kind ?? "narration";
  const activeSpeakerLabel =
    !reader.isSelectionMode &&
    segKind === "dialogue" &&
    reader.activeSpeaker &&
    reader.activeSpeaker.trim().length > 0
      ? reader.activeSpeaker.trim()
      : null;
  const isPlaying = reader.status === "playing";
  const isLoading = reader.status === "loading";

  const engineBadgeLabel =
    reader.effectiveEngineMode === "dual"
      ? "双轨"
      : reader.effectiveEngineMode === "indextts25"
        ? "IndexTTS"
        : "Kokoro";

  const showKokoroNarration =
    reader.effectiveEngineMode === "kokoro" || reader.effectiveEngineMode === "dual";
  const showKokoroDialogue = reader.effectiveEngineMode === "kokoro";
  const showIndexSection =
    reader.effectiveEngineMode === "dual" || reader.effectiveEngineMode === "indextts25";

  const barSurfaceClass = isDark
    ? "border-[var(--th-border,rgba(148,163,184,0.26))] bg-[var(--th-bg-surface,#1E2128)] text-[var(--th-ink-primary,#F3F4F6)] shadow-[0_6px_20px_rgba(0,0,0,0.42)]"
    : isModernTavernSurface
      ? "border-[var(--card-border,rgba(148,163,184,0.32))] bg-white/95 text-[#1F2328] shadow-[0_4px_16px_rgba(15,23,42,0.08)]"
      : "border-[#C5A265]/60 bg-[#FAF4E8]/96 text-[#312418] shadow-[0_4px_16px_rgba(72,54,34,0.12)]";

  const iconBtnClass = isDark
    ? "inline-flex h-7 w-7 items-center justify-center rounded-lg text-[#D1D5DB] transition-colors hover:bg-white/10 hover:text-white disabled:opacity-35 cursor-pointer"
    : isModernTavernSurface
      ? "inline-flex h-7 w-7 items-center justify-center rounded-lg text-[#4B5563] transition-colors hover:bg-black/5 hover:text-[#111827] disabled:opacity-35 cursor-pointer"
      : "inline-flex h-7 w-7 items-center justify-center rounded-lg text-[#6B5334] transition-colors hover:bg-[#EFE4CE]/80 hover:text-[#7A2A34] disabled:opacity-35 cursor-pointer";

  const subtlePillClass = (active: boolean) =>
    isDark
      ? active
        ? "border-[var(--th-accent,#D8B986)] bg-white/12 text-white font-medium"
        : "border-white/10 bg-white/[0.03] text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-white/[0.08]"
      : isModernTavernSurface
        ? active
          ? "border-[var(--card-accent,#374151)] bg-[var(--card-tint,rgba(107,114,128,0.10))] text-[var(--card-accent-ink,#111827)] font-medium"
          : "border-black/10 bg-black/[0.02] text-[#4B5563] hover:text-[#111827] hover:bg-black/[0.05]"
        : active
          ? "border-[#9E3B49]/60 bg-[#9E3B49]/12 text-[#7A2A34] font-medium"
          : "border-[#C5A265]/45 bg-[#F4EBD7]/65 text-[#6A5233] hover:bg-[#EFE2C6]";

  const inputClass = isDark
    ? "w-full rounded-md border border-white/15 bg-[#13151A] px-2.5 py-1.5 text-[12px] font-mono text-[#F3F4F6] focus:border-[var(--card-accent,#9CA3AF)] focus:outline-none"
    : isModernTavernSurface
      ? "w-full rounded-md border border-slate-300/80 bg-slate-50 px-2.5 py-1.5 text-[12px] font-mono text-[#1F2328] focus:border-[var(--card-accent,#4B5563)] focus:outline-none"
      : "w-full rounded-md border border-[#C5A265]/55 bg-[#FFFDF8] px-2.5 py-1.5 text-[12px] font-mono text-[#312418] focus:border-[#8E3535] focus:outline-none";

  const sectionDividerClass = isDark
    ? "border-t border-white/10 pt-2.5"
    : isModernTavernSurface
      ? "border-t border-black/10 pt-2.5"
      : "border-t border-[#C5A265]/35 pt-2.5";

  const engineOptions: Array<{ mode: TheaterReaderEngineMode; label: string; requiresIndex: boolean }> = [
    { mode: "dual", label: "双轨（旁白快/对白情）", requiresIndex: true },
    { mode: "kokoro", label: "纯 Kokoro", requiresIndex: false },
    { mode: "indextts25", label: "纯 IndexTTS-2.5", requiresIndex: true },
  ];

  return (
    <div
      data-testid="theater-reader-bar"
      className={`relative z-30 mb-1.5 flex flex-wrap items-center justify-between gap-2 rounded-xl border px-3 py-1.5 font-sans text-[12.5px] backdrop-blur-md transition-colors ${barSurfaceClass}`}
      onClick={(e) => e.stopPropagation()}
    >
      {/* Left: Transport Controls + Progress + Track Kind */}
      <div className="flex items-center gap-1.5 min-w-0">
        <button
          type="button"
          disabled={reader.currentIndex <= 0}
          onClick={() => {
            theaterFoley.playClick("soft");
            reader.prevSegment();
          }}
          className={iconBtnClass}
          title="上一句"
          aria-label="上一句"
        >
          <ReaderPrevIcon />
        </button>

        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            reader.togglePlayPause();
          }}
          className={
            isDark
              ? "inline-flex h-7 w-7 items-center justify-center rounded-full border border-[var(--th-accent,#D8B986)] bg-white/10 text-white transition-colors hover:bg-white/16 cursor-pointer"
              : isModernTavernSurface
                ? "inline-flex h-7 w-7 items-center justify-center rounded-full border border-[var(--card-accent,#374151)] bg-[var(--card-tint,rgba(107,114,128,0.10))] text-[var(--card-accent-ink,#111827)] transition-colors hover:opacity-90 cursor-pointer"
                : "inline-flex h-7 w-7 items-center justify-center rounded-full border border-[#9E3B49]/55 bg-[#9E3B49]/10 text-[#7A2A34] transition-colors hover:bg-[#9E3B49]/18 cursor-pointer"
          }
          title={isLoading ? "语音合成中…" : isPlaying ? "暂停朗读" : "继续朗读"}
          aria-label={isLoading ? "语音合成中" : isPlaying ? "暂停朗读" : "继续朗读"}
        >
          {isLoading ? (
            <ReaderSpinnerIcon />
          ) : isPlaying ? (
            <ReaderPauseIcon />
          ) : (
            <ReaderPlayIcon />
          )}
        </button>

        <button
          type="button"
          disabled={reader.currentIndex >= totalCount - 1}
          onClick={() => {
            theaterFoley.playClick("soft");
            reader.nextSegment();
          }}
          className={iconBtnClass}
          title="下一句"
          aria-label="下一句"
        >
          <ReaderNextIcon />
        </button>

        <span
          className="mx-0.5 tabular-nums text-[12px] font-medium opacity-85"
          data-testid="reader-progress"
        >
          {currentOrdinal} / {totalCount}
        </span>

        <span
          data-testid="reader-track-badge"
          className={`inline-flex max-w-[180px] items-center gap-1 rounded-full border px-2.5 py-0.5 text-[12px] ${
            segKind === "dialogue"
              ? isDark
                ? "border-[var(--th-accent,#D8B986)] bg-white/10 text-[#F9FAFB]"
                : isModernTavernSurface
                  ? "border-[var(--card-accent,#4B5563)] bg-[var(--card-tint,rgba(107,114,128,0.08))] text-[var(--card-accent-ink,#111827)]"
                  : "border-[#9E3B49]/45 bg-[#9E3B49]/10 text-[#7A2A34]"
              : isDark
                ? "border-white/12 bg-white/[0.04] text-[#D1D5DB]"
                : isModernTavernSurface
                  ? "border-black/10 bg-black/[0.03] text-[#4B5563]"
                  : "border-[#C5A265]/50 bg-[#F4EBD7]/75 text-[#6A5233]"
          }`}
          title={activeSpeakerLabel ? `对白 · ${activeSpeakerLabel}` : undefined}
        >
          <ReaderWaveformIcon active={isPlaying} className="h-3.5 w-3.5 shrink-0" />
          <span className="truncate">
            {reader.isSelectionMode
              ? "选段"
              : segKind === "dialogue"
                ? activeSpeakerLabel
                  ? `对白 · ${activeSpeakerLabel}`
                  : "对白"
                : "旁白"}
          </span>
        </span>
        {reader.voicesInfo?.ready === false && reader.voicesInfo.error && (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setVoiceMenuOpen(true);
            }}
            className="inline-flex items-center rounded-full border border-amber-500/45 bg-amber-500/12 px-2 py-0.5 text-[11px] font-medium text-amber-700 dark:text-amber-300 cursor-pointer"
            title={reader.voicesInfo.error}
          >
            语音未就绪
          </button>
        )}
      </div>

      {/* Right: Scope Toggle, Voice Popover, Speed, Auto-Read, Close */}
      <div className="flex items-center gap-1.5">
        {!reader.isSelectionMode && (
          <div
            className={`inline-flex items-center rounded-lg border p-[1px] text-[12px] ${
              isDark
                ? "border-white/12 bg-white/[0.03]"
                : isModernTavernSurface
                  ? "border-black/10 bg-black/[0.02]"
                  : "border-[#C5A265]/45 bg-[#F4EBD7]/65"
            }`}
            role="group"
            aria-label="朗读范围"
          >
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                reader.setScope("all");
              }}
              className={`rounded-md px-2.5 py-0.5 transition-colors cursor-pointer ${
                reader.scope === "all"
                  ? isDark
                    ? "bg-white/14 text-white font-medium"
                    : isModernTavernSurface
                      ? "bg-white text-[#111827] shadow-xs font-medium"
                      : "bg-[#FFFBF2] text-[#7A2A34] font-medium"
                  : "opacity-75 hover:opacity-100"
              }`}
            >
              全文
            </button>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                reader.setScope("dialogue");
              }}
              className={`rounded-md px-2.5 py-0.5 transition-colors cursor-pointer ${
                reader.scope === "dialogue"
                  ? isDark
                    ? "bg-white/14 text-white font-medium"
                    : isModernTavernSurface
                      ? "bg-white text-[#111827] shadow-xs font-medium"
                      : "bg-[#FFFBF2] text-[#7A2A34] font-medium"
                  : "opacity-75 hover:opacity-100"
              }`}
            >
              仅对白
            </button>
          </div>
        )}

        {/* Voice & Dual-Track Emotion Popover */}
        <div ref={popoverRootRef} className="relative">
          <button
            type="button"
            aria-expanded={voiceMenuOpen}
            aria-label="声线设置"
            onClick={() => {
              theaterFoley.playClick("soft");
              setVoiceMenuOpen((v) => !v);
            }}
            className={`inline-flex items-center gap-1 whitespace-nowrap rounded-lg border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${subtlePillClass(voiceMenuOpen)}`}
            title="设置双轨朗读引擎、旁白/对白声线与 IndexTTS-2.5 8 维情感克隆"
          >
            <ReaderTimbreIcon className="h-3.5 w-3.5 shrink-0" />
            <span>声线</span>
            <span className="text-[11.5px] opacity-75">· {engineBadgeLabel}</span>
          </button>

          {voiceMenuOpen && (
            <div
              data-testid="reader-voice-popover"
              className={`theater-subpanel absolute right-0 bottom-full z-40 mb-2 w-[408px] max-w-[94vw] max-h-[74vh] overflow-y-auto rounded-xl border p-3.5 text-[12.5px] shadow-xl ${
                isDark
                  ? "border-[var(--th-border,rgba(148,163,184,0.28))] bg-[var(--th-bg-surface,#1B1D22)] text-[var(--th-ink-primary,#F3F4F6)]"
                  : isModernTavernSurface
                    ? "border-[var(--card-border,rgba(148,163,184,0.34))] bg-white text-[#1F2328]"
                    : "border-[#C5A265]/70 bg-[#FAF4E8] text-[#312418]"
              }`}
            >
              <div className="mb-2.5 flex items-center justify-between gap-2">
                <span className="font-semibold text-[13px]">双轨声线与情感</span>
                <span className="text-[11.5px] opacity-75">
                  {reader.loadingVoices
                    ? "读取声线中…"
                    : reader.indexReady
                      ? "Kokoro + IndexTTS-2.5 就绪"
                      : reader.voicesInfo?.ready === false
                        ? "语音包未就绪"
                        : `Kokoro 本地中文 (${allVoices.length || 103} 声线)`}
                </span>
              </div>

              {/* 3-way Engine Mode Segmented Control */}
              <div
                className={`mb-2.5 grid grid-cols-3 gap-1 rounded-lg border p-0.5 text-[11.5px] ${
                  isDark
                    ? "border-white/12 bg-white/[0.03]"
                    : isModernTavernSurface
                      ? "border-black/10 bg-black/[0.02]"
                      : "border-[#C5A265]/45 bg-[#F4EBD7]/65"
                }`}
                role="group"
                aria-label="朗读引擎模式"
              >
                {engineOptions.map((opt) => {
                  const disabled = opt.requiresIndex && !reader.indexReady;
                  const active = reader.effectiveEngineMode === opt.mode;
                  return (
                    <button
                      key={opt.mode}
                      type="button"
                      disabled={disabled}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        reader.setEngineMode(opt.mode);
                      }}
                      className={`truncate rounded-md px-1.5 py-1 text-center transition-colors ${
                        disabled
                          ? "opacity-40 cursor-not-allowed"
                          : active
                            ? isDark
                              ? "bg-white/14 text-white font-medium cursor-pointer"
                              : isModernTavernSurface
                                ? "bg-white text-[#111827] shadow-xs font-medium cursor-pointer"
                                : "bg-[#FFFBF2] text-[#7A2A34] font-medium cursor-pointer"
                            : "opacity-75 hover:opacity-100 cursor-pointer"
                      }`}
                      title={
                        disabled
                          ? "未检测到本地 IndexTTS-2.5 模型"
                          : opt.label
                      }
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>

              {!reader.indexReady && (
                <div className="mb-2.5 rounded-lg border border-current/12 bg-current/[0.04] px-2.5 py-1.5 text-[12px] opacity-80">
                  未检测到本地 IndexTTS-2.5 模型，当前自动使用零显存 Kokoro 本地中文引擎。
                </div>
              )}

              {reader.voicesInfo?.ready === false && reader.voicesInfo.error && (
                <div className="mb-2.5 rounded-lg border border-amber-500/35 bg-amber-500/10 px-2.5 py-1.5 text-[12px] leading-snug">
                  {reader.voicesInfo.error}
                </div>
              )}

              {/* Kokoro Narration Track */}
              {showKokoroNarration && (
                <div className="mb-3 space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[12px] font-medium opacity-90">
                      旁白声线 · Kokoro CPU
                    </span>
                    <button
                      type="button"
                      onClick={() => reader.previewVoice(narratorDraft)}
                      className={`inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[12px] transition-colors cursor-pointer ${subtlePillClass(
                        reader.previewingVoice === narratorDraft,
                      )}`}
                    >
                      <ReaderWaveformIcon
                        active={reader.previewingVoice === narratorDraft}
                        className="h-3.5 w-3.5"
                      />
                      <span>{reader.previewingVoice === narratorDraft ? "试听中" : "试听"}</span>
                    </button>
                  </div>
                  {narrationPresets.length > 0 && (
                    <div className="flex flex-wrap gap-1.5">
                      {narrationPresets.map((preset) => (
                        <button
                          key={preset.id}
                          type="button"
                          onClick={() => {
                            setNarratorDraft(preset.expr);
                            reader.setNarratorVoice(preset.expr);
                          }}
                          className={`whitespace-nowrap rounded-md border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${subtlePillClass(
                            reader.narratorVoice === preset.expr,
                          )}`}
                        >
                          {preset.label}
                        </button>
                      ))}
                    </div>
                  )}
                  <div className="flex items-center gap-1.5">
                    <input
                      type="text"
                      value={narratorDraft}
                      onChange={(e) => setNarratorDraft(e.target.value)}
                      onBlur={() => reader.setNarratorVoice(narratorDraft)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") reader.setNarratorVoice(narratorDraft);
                      }}
                      placeholder="如 zf_001 或 zf_001*0.6+zf_008*0.4"
                      aria-label="旁白声线表达式"
                      className={inputClass}
                    />
                    {allVoices.length > 0 && (
                      <Select
                        tone="auto"
                        size="xs"
                        aria-label="选择全部旁白声线"
                        value={allVoices.includes(reader.narratorVoice) ? reader.narratorVoice : ""}
                        onChange={(val) => {
                          if (!val) return;
                          setNarratorDraft(val);
                          reader.setNarratorVoice(val);
                        }}
                        className="w-[152px] shrink-0"
                        options={[{ value: "", label: "全部声线" }]}
                        groups={[
                          ...(groupedVoices.zhFemale.length > 0
                            ? [
                                {
                                  label: "中文女声",
                                  options: groupedVoices.zhFemale.map((v) => ({
                                    value: v,
                                    label: formatKokoroVoiceLabel(v),
                                  })),
                                },
                              ]
                            : []),
                          ...(groupedVoices.zhMale.length > 0
                            ? [
                                {
                                  label: "中文男声",
                                  options: groupedVoices.zhMale.map((v) => ({
                                    value: v,
                                    label: formatKokoroVoiceLabel(v),
                                  })),
                                },
                              ]
                            : []),
                          ...(groupedVoices.enOther.length > 0
                            ? [
                                {
                                  label: "英文声线",
                                  options: groupedVoices.enOther.map((v) => ({
                                    value: v,
                                    label: formatKokoroVoiceLabel(v),
                                  })),
                                },
                              ]
                            : []),
                        ] satisfies SelectGroup[]}
                      />
                    )}
                  </div>
                </div>
              )}

              {/* Kokoro Dialogue Track (Pure Kokoro mode) */}
              {showKokoroDialogue && (
                <div className={`space-y-1.5 ${sectionDividerClass}`}>
                  <div className="flex items-center justify-between">
                    <span className="text-[12px] font-medium opacity-90">对白声线</span>
                    <button
                      type="button"
                      onClick={() => reader.previewVoice(dialogueDraft)}
                      className={`inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[12px] transition-colors cursor-pointer ${subtlePillClass(
                        reader.previewingVoice === dialogueDraft,
                      )}`}
                    >
                      <ReaderWaveformIcon
                        active={reader.previewingVoice === dialogueDraft}
                        className="h-3.5 w-3.5"
                      />
                      <span>{reader.previewingVoice === dialogueDraft ? "试听中" : "试听"}</span>
                    </button>
                  </div>
                  {dialoguePresets.length > 0 && (
                    <div className="flex flex-wrap gap-1.5">
                      {dialoguePresets.map((preset) => (
                        <button
                          key={preset.id}
                          type="button"
                          onClick={() => {
                            setDialogueDraft(preset.expr);
                            reader.setDialogueVoice(preset.expr);
                          }}
                          className={`whitespace-nowrap rounded-md border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${subtlePillClass(
                            reader.dialogueVoice === preset.expr,
                          )}`}
                        >
                          {preset.label}
                        </button>
                      ))}
                    </div>
                  )}
                  <div className="flex items-center gap-1.5">
                    <input
                      type="text"
                      value={dialogueDraft}
                      onChange={(e) => setDialogueDraft(e.target.value)}
                      onBlur={() => reader.setDialogueVoice(dialogueDraft)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") reader.setDialogueVoice(dialogueDraft);
                      }}
                      placeholder="如 zf_003 或 zf_001*0.55+zf_003*0.45"
                      aria-label="对白声线表达式"
                      className={inputClass}
                    />
                    {allVoices.length > 0 && (
                      <Select
                        tone="auto"
                        size="xs"
                        aria-label="选择全部对白声线"
                        value={allVoices.includes(reader.dialogueVoice) ? reader.dialogueVoice : ""}
                        onChange={(val) => {
                          if (!val) return;
                          setDialogueDraft(val);
                          reader.setDialogueVoice(val);
                        }}
                        className="w-[152px] shrink-0"
                        options={[{ value: "", label: "全部声线" }]}
                        groups={[
                          ...(groupedVoices.zhFemale.length > 0
                            ? [
                                {
                                  label: "中文女声",
                                  options: groupedVoices.zhFemale.map((v) => ({
                                    value: v,
                                    label: formatKokoroVoiceLabel(v),
                                  })),
                                },
                              ]
                            : []),
                          ...(groupedVoices.zhMale.length > 0
                            ? [
                                {
                                  label: "中文男声",
                                  options: groupedVoices.zhMale.map((v) => ({
                                    value: v,
                                    label: formatKokoroVoiceLabel(v),
                                  })),
                                },
                              ]
                            : []),
                          ...(groupedVoices.enOther.length > 0
                            ? [
                                {
                                  label: "英文声线",
                                  options: groupedVoices.enOther.map((v) => ({
                                    value: v,
                                    label: formatKokoroVoiceLabel(v),
                                  })),
                                },
                              ]
                            : []),
                        ] satisfies SelectGroup[]}
                      />
                    )}
                  </div>
                </div>
              )}

              {/* IndexTTS-2.5 Reference Cloning & 8-Dim Emotion Controls (Dual / IndexTTS-2.5 mode) */}
              {showIndexSection && (
                <div
                  data-testid="reader-indextts-section"
                  className={`space-y-2 ${showKokoroNarration ? sectionDividerClass : ""}`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[12px] font-medium opacity-90">
                      {reader.effectiveEngineMode === "dual"
                        ? "对白克隆与情感 · IndexTTS-2.5"
                        : "全文克隆与情感 · IndexTTS-2.5"}
                    </span>
                    <button
                      type="button"
                      data-testid="reader-indextts-preview-btn"
                      onClick={() => reader.previewIndexTts()}
                      className={`inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[12px] transition-colors cursor-pointer ${subtlePillClass(
                        reader.previewingVoice === "__indextts25__",
                      )}`}
                    >
                      <ReaderWaveformIcon
                        active={reader.previewingVoice === "__indextts25__"}
                        className="h-3.5 w-3.5"
                      />
                      <span>
                        {reader.previewingVoice === "__indextts25__" ? "试听中" : "试听"}
                      </span>
                    </button>
                  </div>

                  {/* Speaker Reference WAV Selector */}
                  <div className="space-y-1">
                    <div className="flex items-center justify-between gap-2 text-[12px]">
                      <span className="opacity-80">参考音色</span>
                      {reader.cardBoundRefAudioPath && (
                        <span className="rounded bg-current/[0.08] px-1.5 py-0.5 text-[11px] opacity-85">
                          已优先使用角色卡绑定音色
                        </span>
                      )}
                    </div>
                    {sampleRefAudios.length > 0 && (
                      <Select
                        tone="auto"
                        size="xs"
                        aria-label="选择 IndexTTS-2.5 参考音色"
                        value={
                          sampleRefAudios.some((s) => s.path === reader.effectiveIndexRefAudioPath)
                            ? reader.effectiveIndexRefAudioPath
                            : ""
                        }
                        onChange={(val) => {
                          if (!val) return;
                          setRefAudioDraft(val);
                          reader.setIndexRefAudioPath(val);
                        }}
                        options={[
                          { value: "", label: "选择内置或角色参考音频…" },
                          ...sampleRefAudios.map((sample) => ({
                            value: sample.path,
                            label: sample.label,
                          })),
                        ]}
                      />
                    )}
                    <input
                      type="text"
                      value={refAudioDraft}
                      onChange={(e) => setRefAudioDraft(e.target.value)}
                      onBlur={() => reader.setIndexRefAudioPath(refAudioDraft)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") reader.setIndexRefAudioPath(refAudioDraft);
                      }}
                      placeholder="输入自定义参考 .wav 路径（项目相对路径或绝对路径）"
                      aria-label="参考音频路径"
                      className={inputClass}
                    />
                  </div>

                  {/* Emotion Presets */}
                  <div className="space-y-1">
                    <span className="block text-[12px] opacity-80">情绪预设</span>
                    <div className="flex flex-wrap gap-1.5">
                      {emotionPresets.map((preset) => (
                        <button
                          key={preset.id}
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            reader.selectIndexEmoPreset(
                              preset.id,
                              preset.emoAlpha,
                              preset.emoVector,
                            );
                          }}
                          className={`whitespace-nowrap rounded-md border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer ${subtlePillClass(
                            reader.indexEmoPresetId === preset.id,
                          )}`}
                        >
                          {preset.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* Collapsible Fine-Grained 8-Dim Emotion Sliders */}
                  <div>
                    <button
                      type="button"
                      aria-expanded={emoSlidersOpen}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setEmoSlidersOpen((v) => !v);
                      }}
                      className="flex w-full items-center justify-between rounded-md px-1 py-1 text-[12px] opacity-85 hover:opacity-100 cursor-pointer"
                    >
                      <span>精细 8 维情感调节（强度 {Math.round(reader.indexEmoAlpha * 100)}%）</span>
                      <ReaderChevronIcon open={emoSlidersOpen} className="h-3.5 w-3.5" />
                    </button>

                    {emoSlidersOpen && (
                      <div
                        data-testid="reader-emo-sliders"
                        className={`mt-1.5 space-y-2 rounded-lg border p-2.5 ${
                          isDark
                            ? "border-white/10 bg-white/[0.03]"
                            : isModernTavernSurface
                              ? "border-black/10 bg-black/[0.02]"
                              : "border-[#C5A265]/40 bg-[#F4EBD7]/45"
                        }`}
                      >
                        <label className="block space-y-0.5">
                          <div className="flex items-center justify-between text-[12px]">
                            <span>情感强度</span>
                            <span className="tabular-nums opacity-85">
                              {Math.round(reader.indexEmoAlpha * 100)}%
                            </span>
                          </div>
                          <input
                            type="range"
                            min={0}
                            max={1}
                            step={0.05}
                            value={reader.indexEmoAlpha}
                            aria-label="情感强度"
                            onChange={(e) => reader.setIndexEmoAlpha(parseFloat(e.target.value))}
                            className="h-1.5 w-full cursor-pointer accent-[var(--card-accent,#8E3535)]"
                          />
                        </label>

                        <div className="grid grid-cols-2 gap-x-3 gap-y-1.5">
                          {emotionLabels.slice(0, 8).map((label, idx) => {
                            const val = reader.indexEmoVector[idx] ?? 0;
                            return (
                              <label key={`emo-dim-${idx}`} className="block space-y-0.5">
                                <div className="flex items-center justify-between text-[11.5px]">
                                  <span>{label}</span>
                                  <span className="tabular-nums opacity-80">
                                    {val.toFixed(2)}
                                  </span>
                                </div>
                                <input
                                  type="range"
                                  min={0}
                                  max={1}
                                  step={0.05}
                                  value={val}
                                  aria-label={`情感维度 ${label}`}
                                  onChange={(e) =>
                                    reader.setIndexEmoDim(idx, parseFloat(e.target.value))
                                  }
                                  className="h-1.5 w-full cursor-pointer accent-[var(--card-accent,#8E3535)]"
                                />
                              </label>
                            );
                          })}
                        </div>
                      </div>
                    )}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>

        {/* Speed Cycle Pill */}
        <button
          type="button"
          data-testid="reader-speed-btn"
          onClick={() => {
            theaterFoley.playClick("soft");
            reader.cycleSpeed();
          }}
          className={`shrink-0 whitespace-nowrap rounded-lg border px-2.5 py-1 text-[12px] tabular-nums transition-colors cursor-pointer ${subtlePillClass(
            Math.abs(reader.speed - 1.0) > 0.02,
          )}`}
          title="切换朗读语速（0.85× / 1.0× / 1.15× / 1.3×）"
          aria-label="切换朗读语速"
        >
          {formatReaderSpeedLabel(reader.speed)}
        </button>

        {/* Auto-Read Toggle */}
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            reader.setAutoReadNewTurn(!reader.autoReadNewTurn);
          }}
          className={`rounded-lg border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${subtlePillClass(
            reader.autoReadNewTurn,
          )}`}
          title="开启后，每次新一幕生成完成将自动开始朗读"
          aria-pressed={reader.autoReadNewTurn}
        >
          新幕自动读
        </button>

        {/* Close */}
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            setVoiceMenuOpen(false);
            reader.stop();
          }}
          className={iconBtnClass}
          title="停止并关闭朗读栏"
          aria-label="关闭朗读栏"
        >
          <ReaderCloseIcon />
        </button>
      </div>
    </div>
  );
});
