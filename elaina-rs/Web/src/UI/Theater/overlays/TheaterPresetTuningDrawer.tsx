import React, { useEffect, useMemo, useState } from "react";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterRoleMergeStrategy,
  TheaterSession,
  TheaterSessionSummary,
} from "../../../Service/theaterApi";
import { GrimoireCheckbox } from "../../Grimoire/GrimoireControls";
import {
  assetBadgeToneClass,
  buildScopePillDescriptor,
  classifyTheaterPreset,
} from "../theaterAssetBadges";
import { theaterFoley } from "../theaterFoley";

interface TheaterPresetTuningDrawerProps {
  open: boolean;
  preset: TheaterPreset | null;
  activeCard?: TheaterCharacterCard | null;
  activeSession?: TheaterSession | null;
  activePresetId?: string | null;
  cards?: TheaterCharacterCard[];
  cardPresetPrefs?: Record<string, string>;
  sessions?: TheaterSessionSummary[];
  saving?: boolean;
  onSavePreset: (nextPreset: TheaterPreset) => Promise<void>;
  onOpenFullCodex: () => void;
  onClose: () => void;
}

const ROLE_MERGE_OPTIONS: Array<{
  value: TheaterRoleMergeStrategy;
  label: string;
  shortDesc: string;
  desc: string;
}> = [
  {
    value: "native",
    label: "原生多角色 · Native",
    shortDesc: "保留全部 system 与尾部破甲（推荐）",
    desc: "原样保留各条 system / user / assistant 角色，兼容猫神/SPreset 等多角色预设",
  },
  {
    value: "merge_consecutive",
    label: "合并同角色 · Semi-Strict",
    shortDesc: "尾部 system 转 user，合并相邻同角色",
    desc: "保留首段 system，中后段 system 转 user 并合并连续同角色（会降级尾部 system 破甲）",
  },
  {
    value: "strict_alternating",
    label: "严格交替 · Strict",
    shortDesc: "强制 user / assistant 一问一答交替",
    desc: "中后段 system 标 [System Note] 并严格交替角色，仅在接口报 roles must alternate 时启用",
  },
  {
    value: "single_user",
    label: "单用户拍平 · Single-User",
    shortDesc: "全部中后段与历史折入单条 user",
    desc: "除开头 system 外将全部历史与指令压平为单条 user 消息，仅适合极少数特殊接口或玩法",
  },
];

/**
 * Top-bar first-class Preset Tuning Drawer (`预设调优台`):
 * Visually toggle individual prompt entries (e.g. Meowssiah switches, TRANS-AM modes),
 * adjust Prompt Post-Processing (`roleMerge`), and toggle SPreset without digging into JSON.
 */
export const TheaterPresetTuningDrawer: React.FC<TheaterPresetTuningDrawerProps> = ({
  open,
  preset,
  activeCard = null,
  activeSession = null,
  activePresetId = null,
  cards,
  cardPresetPrefs,
  sessions,
  saving = false,
  onSavePreset,
  onOpenFullCodex,
  onClose,
}) => {
  const [query, setQuery] = useState("");
  const [filterMode, setFilterMode] = useState<"all" | "enabled" | "disabled">("all");
  const [expandedRows, setExpandedRows] = useState<Record<string, boolean>>({});

  useEffect(() => {
    setExpandedRows({});
  }, [preset?.id]);

  const toggleablePrompts = useMemo(() => {
    if (!preset) return [];
    const q = query.trim().toLowerCase();
    return preset.prompts
      .map((blk, idx) => ({ blk, idx }))
      .filter(({ blk }) => !blk.marker)
      .filter(({ blk }) => {
        if (filterMode === "enabled" && !blk.enabled) return false;
        if (filterMode === "disabled" && blk.enabled) return false;
        if (!q) return true;
        return (
          blk.name.toLowerCase().includes(q) ||
          blk.identifier.toLowerCase().includes(q) ||
          blk.content.toLowerCase().includes(q)
        );
      });
  }, [preset, query, filterMode]);

  if (!open || !preset) return null;

  const enabledCount = preset.prompts.filter((p) => !p.marker && p.enabled).length;
  const totalNonMarker = preset.prompts.filter((p) => !p.marker).length;
  const presetCls = classifyTheaterPreset(preset, {
    cards,
    cardPresetPrefs,
    sessions,
    activePresetId,
  });
  const isBoundToActiveCard = Boolean(
    activeCard && cardPresetPrefs && cardPresetPrefs[activeCard.id] === preset.id,
  );
  const isPinnedToSession = Boolean(activeSession && activeSession.presetId === preset.id);
  const isGlobalDefault = Boolean(activePresetId && preset.id === activePresetId);
  const scopePill = isBoundToActiveCard
    ? buildScopePillDescriptor("card_bound", activeCard?.name)
    : isPinnedToSession
      ? buildScopePillDescriptor("session", "📌 本场锁定")
      : isGlobalDefault
        ? buildScopePillDescriptor("global", "★ 全局默认")
        : null;

  const handleTogglePrompt = (promptIdx: number) => {
    theaterFoley.playClick("soft");
    const nextPrompts = preset.prompts.map((p, idx) =>
      idx === promptIdx ? { ...p, enabled: !p.enabled } : p,
    );
    void onSavePreset({ ...preset, prompts: nextPrompts });
  };

  const handleBatchToggleFiltered = (nextEnabled: boolean) => {
    if (saving || toggleablePrompts.length === 0) return;
    const targetIndices = new Set(toggleablePrompts.map((item) => item.idx));
    const hasChange = toggleablePrompts.some(({ blk }) => blk.enabled !== nextEnabled);
    if (!hasChange) return;
    theaterFoley.playClick("soft");
    const nextPrompts = preset.prompts.map((p, idx) =>
      targetIndices.has(idx) ? { ...p, enabled: nextEnabled } : p,
    );
    void onSavePreset({ ...preset, prompts: nextPrompts });
  };

  const filteredEnabledCount = toggleablePrompts.filter(({ blk }) => blk.enabled).length;
  const filteredDisabledCount = toggleablePrompts.length - filteredEnabledCount;

  const handleChangeRoleMerge = (roleMerge: TheaterRoleMergeStrategy) => {
    theaterFoley.playClick("soft");
    void onSavePreset({ ...preset, roleMerge });
  };

  const handleToggleSPreset = () => {
    theaterFoley.playClick("soft");
    void onSavePreset({ ...preset, spresetEnabled: preset.spresetEnabled === false });
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="当前预设 · 预设条目开关"
      onClick={onClose}
      className="absolute inset-0 z-40 flex justify-end bg-[#1D1714]/32 backdrop-blur-[1.5px]"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          paddingBottom: "env(safe-area-inset-bottom, 0px)",
        }}
        className="theater-subpanel flex h-full w-full max-w-[480px] flex-col border-l border-[#C5A265]/55 bg-[#FBF6EB] text-[#2F2418] shadow-[-12px_0_32px_rgba(40,28,16,0.22)]"
      >
        <div className="flex items-start justify-between gap-3 border-b border-[#DFCCA8] bg-[#F4EBD7]/90 px-4 py-3.5">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className="text-[15px] font-semibold shrink-0">当前预设</span>
              <span className="truncate text-[13.5px] font-medium text-[#5D4A35]" title={preset.name}>
                {preset.name}
              </span>
              <span className="shrink-0 rounded-full bg-[#38487E]/12 px-2 py-0.5 text-[12px] font-medium tabular-nums text-[#38487E]">
                {enabledCount} / {totalNonMarker} 已启用
              </span>
            </div>
            {(scopePill || presetCls.badges.length > 0) && (
              <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                {scopePill && (
                  <span
                    title={scopePill.title}
                    className={`rounded-full border px-2 py-0.5 text-[12px] font-medium ${assetBadgeToneClass(
                      scopePill.tone,
                    )}`}
                  >
                    {scopePill.label}
                  </span>
                )}
                {presetCls.badges.slice(0, 3).map((b, i) => (
                  <span
                    key={`tuning_badge_${i}`}
                    title={b.title}
                    className={`rounded-full border px-2 py-0.5 text-[12px] ${assetBadgeToneClass(
                      b.tone,
                    )}`}
                  >
                    {b.label}
                  </span>
                ))}
              </div>
            )}
            <div className="mt-1 text-[12px] text-[#7D6A50]">
              预设条目开关 · 拨动即刻生效并自动落盘
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                onClose();
                onOpenFullCodex();
              }}
              className="rounded-md border border-[#C5A265]/55 bg-[#FFFDF7] px-2.5 py-1.5 text-[12.5px] font-medium text-[#5C4426] transition-colors hover:bg-[#EFE2C6] cursor-pointer"
            >
              高级编辑
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label="关闭当前预设抽屉"
              title="关闭"
              className="inline-flex h-8 w-8 items-center justify-center rounded-md border border-[#C5A265]/55 bg-[#FFFDF7] text-[#7A2A34] transition-colors hover:bg-[#EFE2C6] cursor-pointer"
            >
              <svg viewBox="0 0 16 16" fill="none" aria-hidden="true" className="h-4 w-4">
                <path
                  d="M4 4L12 12M12 4L4 12"
                  stroke="currentColor"
                  strokeWidth="1.6"
                  strokeLinecap="round"
                />
              </svg>
            </button>
          </div>
        </div>

        {/* Post-Processing + SPreset Quick Controls */}
        <div className="space-y-3 border-b border-[#E4D3B3] bg-[#F7F0E0]/75 px-4 py-3.5 text-[12.5px]">
          <div>
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
              <span className="text-[12.5px] font-semibold text-[#6E5434]">
                Prompt 后处理（消息角色合并策略）
              </span>
              {preset.spresetEnabled !== false &&
                preset.spreset?.forcedPostProcessing?.enabled && (
                  <span
                    title={`SPreset 已开启强制后处理（mode=${preset.spreset.forcedPostProcessing.mode || "none"}），发包时将优先生效`}
                    className="rounded-full border border-[#38487E]/30 bg-[#EEF1F8] px-2 py-0.5 text-[10.5px] font-medium text-[#38487E]"
                  >
                    已由 SPreset 强制接管
                  </span>
                )}
            </div>
            <div className="grid grid-cols-2 gap-2">
              {ROLE_MERGE_OPTIONS.map((opt) => {
                const selected = preset.roleMerge === opt.value;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    disabled={saving}
                    onClick={() => handleChangeRoleMerge(opt.value)}
                    title={opt.desc}
                    className={`rounded-md border px-2.5 py-2 text-left transition-colors cursor-pointer ${
                      selected
                        ? "border-[#38487E] bg-[#38487E] text-[#FBF7EE]"
                        : "border-[#D5C2A0] bg-[#FFFDF8] text-[#5C4426] hover:bg-[#F3E8D0]"
                    }`}
                  >
                    <div className="text-[12px] font-semibold leading-tight">
                      {opt.label}
                    </div>
                    <div
                      className={`mt-1 text-[10.5px] leading-snug ${
                        selected ? "text-[#FBF7EE]/85" : "text-[#85725C]"
                      }`}
                    >
                      {opt.shortDesc}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          {preset.spreset && (
            <div className="flex items-center justify-between gap-3 rounded-lg border border-[#C5A265]/45 bg-[#FFFDF7] px-3.5 py-2.5">
              <div className="min-w-0">
                <div className="text-[13px] font-semibold text-[#5C4426]">
                  SPreset 扩展脚本管线
                </div>
                <div className="mt-0.5 text-[12px] leading-snug text-[#85725C]">
                  含真实对话上下文、持久化 chatMetadata 与虚拟工具流
                </div>
              </div>
              <button
                type="button"
                disabled={saving}
                onClick={handleToggleSPreset}
                className={`shrink-0 rounded-full px-3 py-1 text-[12px] font-semibold cursor-pointer transition-colors ${
                  preset.spresetEnabled !== false
                    ? "bg-[#9E3B49] text-white"
                    : "bg-[#E7DAC1] text-[#6E5C49]"
                }`}
              >
                {preset.spresetEnabled !== false ? "已启用" : "已暂停"}
              </button>
            </div>
          )}
        </div>

        {/* Search + Filter + Batch Actions */}
        <div className="space-y-2 border-b border-[#E4D3B3] px-4 py-2.5 text-[12.5px]">
          <div className="flex items-center gap-2">
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape" && query) {
                  e.preventDefault();
                  e.stopPropagation();
                  setQuery("");
                }
              }}
              placeholder="筛选条目名称 / 关键词（如 视角、文风、防抢话…）"
              className="min-w-0 flex-1 rounded-md border border-[#D4C09B] bg-[#FFFDF8] px-3 py-1.5 text-[12.5px] text-[#2F2418] outline-none focus:border-[#38487E]"
            />
            <div className="inline-flex shrink-0 rounded-md border border-[#D4C09B] bg-[#FFFDF8] p-0.5 text-[12px]">
              {(["all", "enabled", "disabled"] as const).map((m) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => setFilterMode(m)}
                  className={`rounded px-2.5 py-1 transition-colors cursor-pointer ${
                    filterMode === m ? "bg-[#38487E] text-white font-medium" : "text-[#7A6750] hover:text-[#2F2418]"
                  }`}
                >
                  {m === "all" ? "全部" : m === "enabled" ? "开启" : "关闭"}
                </button>
              ))}
            </div>
          </div>
          {toggleablePrompts.length > 0 && (
            <div className="flex items-center justify-between gap-2 text-[11.5px] text-[#7D6A50]">
              <span className="tabular-nums">
                当前显示 {toggleablePrompts.length} 条（开 {filteredEnabledCount} / 关 {filteredDisabledCount}）
              </span>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  disabled={saving || filteredDisabledCount === 0}
                  onClick={() => handleBatchToggleFiltered(true)}
                  className="rounded border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 text-[11.5px] font-medium text-[#38487E] transition-colors hover:bg-[#EFE2C6] disabled:opacity-45 cursor-pointer disabled:cursor-not-allowed"
                >
                  本页全开
                </button>
                <button
                  type="button"
                  disabled={saving || filteredEnabledCount === 0}
                  onClick={() => handleBatchToggleFiltered(false)}
                  className="rounded border border-[#D4C09B] bg-[#FFFDF8] px-2 py-0.5 text-[11.5px] font-medium text-[#7A2A34] transition-colors hover:bg-[#EFE2C6] disabled:opacity-45 cursor-pointer disabled:cursor-not-allowed"
                >
                  本页全关
                </button>
              </div>
            </div>
          )}
        </div>

        {/* Prompt Toggle List */}
        <div className="flex-1 overflow-y-auto px-3.5 py-3 space-y-2">
          {toggleablePrompts.length === 0 ? (
            <div className="py-10 text-center text-[13px] text-[#85725C]">
              没有匹配的预设条目
            </div>
          ) : (
            toggleablePrompts.map(({ blk, idx }) => {
              const rowKey = `${blk.id}_${idx}`;
              const trimmedContent = blk.content.trim();
              const isExpanded = Boolean(expandedRows[rowKey]);
              const toggleExpand = () => {
                if (!trimmedContent) return;
                theaterFoley.playClick("soft");
                setExpandedRows((prev) => ({ ...prev, [rowKey]: !prev[rowKey] }));
              };
              return (
                <div
                  key={rowKey}
                  className={`flex items-start gap-3 rounded-lg border px-3.5 py-2.5 transition-colors ${
                    blk.enabled
                      ? "border-[#C5A265]/55 bg-[#FFFDF8] hover:border-[#A88652]"
                      : "border-[#E5D7BD]/70 bg-[#F5EDE0]/55 opacity-80 hover:opacity-100"
                  }`}
                >
                  <GrimoireCheckbox
                    checked={blk.enabled}
                    disabled={saving}
                    onChange={() => handleTogglePrompt(idx)}
                    ariaLabel={`切换预设条目 ${blk.name || blk.identifier}`}
                    className="mt-0.5 shrink-0"
                  />
                  <div className="min-w-0 flex-1">
                    <button
                      type="button"
                      onClick={toggleExpand}
                      aria-expanded={trimmedContent ? isExpanded : undefined}
                      className={`flex w-full items-center justify-between gap-2 text-left ${
                        trimmedContent ? "cursor-pointer" : "cursor-default"
                      }`}
                    >
                      <span className="truncate text-[13px] font-medium text-[#2F2418]">
                        {blk.name || blk.identifier}
                      </span>
                      <span className="flex shrink-0 items-center gap-1.5">
                        <span className="rounded bg-[#EFE4CE] px-2 py-0.5 font-mono text-[12px] text-[#7A6243]">
                          {blk.role}
                          {blk.injectionPosition === "in_chat" ? ` @D${blk.injectionDepth}` : ""}
                        </span>
                        {trimmedContent && (
                          <span
                            aria-hidden="true"
                            className="inline-flex h-5 w-5 items-center justify-center rounded text-[11px] text-[#7A6243]"
                            title={isExpanded ? "收起完整内容" : "展开完整内容"}
                          >
                            {isExpanded ? "▴" : "▾"}
                          </span>
                        )}
                      </span>
                    </button>
                    {trimmedContent &&
                      (isExpanded ? (
                        <div className="theater-scroll mt-2 max-h-[260px] overflow-y-auto rounded-md border border-[#E4D3B3]/80 bg-[#FBF6EA]/70 px-2.5 py-2 font-mono text-[11.5px] leading-relaxed text-[#4E3E2D] whitespace-pre-wrap break-words select-text">
                          {trimmedContent}
                        </div>
                      ) : (
                        <button
                          type="button"
                          onClick={toggleExpand}
                          className="mt-1 block w-full text-left line-clamp-2 text-[12px] leading-relaxed text-[#7B6A55] hover:text-[#4E3E2D] cursor-pointer"
                          title="点击展开完整条目正文"
                        >
                          {trimmedContent.slice(0, 140)}
                          {trimmedContent.length > 140 ? "…" : ""}
                        </button>
                      ))}
                  </div>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};
