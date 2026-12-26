import { useEffect, useRef, useState } from "react";
import { Select } from "../ui/select";
import { isComposingKey } from "../../Service/companionKeys";
import {
  INTERACTION_LANGUAGE_OPTIONS,
  type CompanionConfig,
  type CompanionExpansionBias,
  type ProactiveTopicResearchMode,
  type RuntimeConfig,
} from "../../Service/tts";
import { commandBus, type ProactiveVisualRoastGrantState } from "../../Service/commandBus";

const POSTURE_LABELS: Record<string, string> = {
  idle_calm: "平静陪伴",
  focused_accompany: "专注陪写中",
  music_sway: "音乐轻摆",
  late_night_drowsy: "深夜微困",
  eyes_closed: "闭眼回避中",
  listening: "会议静默聆听",
  curiously_watching: "好奇旁观",
};

const EXPANSION_PRESETS: Array<{ value: CompanionExpansionBias; label: string; desc: string }> = [
  { value: "concise", label: "偏精炼", desc: "简短轻快，点到为止" },
  { value: "balanced", label: "自然平衡", desc: "闲聊简短，正事自动展开" },
  { value: "rich", label: "偏丰富", desc: "更爱延展见闻与细节" },
];

type ProactiveTier = "quiet" | "natural" | "lively";

interface SettingsTabCompanionProps {
  runtimeConfig: RuntimeConfig | null;
  onUpdateCompanion: (patch: Partial<CompanionConfig>) => void;
  onUpdateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
  visualRoastGrant: ProactiveVisualRoastGrantState | null;
  onToggleVisualRoastGrant: (enabled: boolean) => void;
  onUpdateProactiveTopicResearch: (mode: ProactiveTopicResearchMode) => void;
}

const inputClass =
  "w-full min-w-0 rounded-lg border border-[#C5A265]/46 bg-[#FDFBF6] px-3 py-2 text-xs text-[#2F2722] placeholder:text-[#9A8B7C] outline-none transition focus:border-[#38487E]/62 focus:ring-1 focus:ring-[#38487E]/28";

interface CompanionNumberInputProps {
  value: number;
  min: number;
  max?: number;
  fallback: number;
  onCommit: (next: number) => void;
  className?: string;
}

const CompanionNumberInput = ({
  value,
  min,
  max,
  fallback,
  onCommit,
  className,
}: CompanionNumberInputProps) => {
  const clamp = (n: number) => {
    const rounded = Math.round(n);
    const boundedLow = Math.max(min, rounded);
    return max !== undefined ? Math.min(max, boundedLow) : boundedLow;
  };
  const [draft, setDraft] = useState(() => String(value));
  const focusedRef = useRef(false);

  useEffect(() => {
    if (!focusedRef.current) {
      setDraft(String(value));
    }
  }, [value]);

  const commitDraft = (raw: string) => {
    const trimmed = raw.trim();
    const parsed = trimmed === "" ? NaN : Number(trimmed);
    const next = Number.isFinite(parsed)
      ? clamp(parsed)
      : Number.isFinite(value)
        ? clamp(value)
        : clamp(fallback);
    setDraft(String(next));
    if (next !== value) {
      onCommit(next);
    }
  };

  return (
    <input
      type="number"
      min={min}
      max={max}
      value={draft}
      onFocus={() => {
        focusedRef.current = true;
      }}
      onChange={(event) => {
        const raw = event.target.value;
        setDraft(raw);
        const trimmed = raw.trim();
        if (trimmed === "") return;
        const parsed = Number(trimmed);
        if (!Number.isFinite(parsed)) return;
        const rounded = Math.round(parsed);
        if (rounded === parsed && rounded >= min && (max === undefined || rounded <= max) && rounded !== value) {
          onCommit(rounded);
        }
      }}
      onBlur={(event) => {
        focusedRef.current = false;
        commitDraft(event.target.value);
      }}
      onKeyDown={(event) => {
        if (isComposingKey(event.nativeEvent) || event.keyCode === 229) return;
        if (event.key === "Enter" && !event.repeat) {
          event.preventDefault();
          event.currentTarget.blur();
        }
      }}
      className={className}
    />
  );
};

export const SettingsTabCompanion = ({
  runtimeConfig,
  onUpdateCompanion,
  onUpdateRoast,
  visualRoastGrant,
  onToggleVisualRoastGrant,
  onUpdateProactiveTopicResearch,
}: SettingsTabCompanionProps) => {
  const [closeEyes, setCloseEyes] = useState(false);
  const [currentPosture, setCurrentPosture] = useState("idle_calm");
  const [blacklistText, setBlacklistText] = useState("");
  const [privacyNotice, setPrivacyNotice] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    void commandBus
      .getAmbientPerception()
      .then((snap) => {
        if (disposed) return;
        setCloseEyes(Boolean(snap.closeEyes));
        if (snap.currentPosture) setCurrentPosture(snap.currentPosture);
        setBlacklistText((snap.customBlacklist ?? []).join("\n"));
      })
      .catch(() => {});
    return () => {
      disposed = true;
    };
  }, []);

  if (!runtimeConfig) return null;

  const handleToggleCloseEyes = (enabled: boolean) => {
    setCloseEyes(enabled);
    setCurrentPosture(enabled ? "eyes_closed" : "idle_calm");
    void commandBus
      .setCloseEyes(enabled)
      .then((res) => {
        setCloseEyes(Boolean(res.closeEyes));
        if (res.currentPosture) setCurrentPosture(res.currentPosture);
      })
      .catch(() => setCloseEyes(!enabled));
  };

  const handleSaveBlacklist = () => {
    const entries = blacklistText
      .split(/[\r\n,，]+/)
      .map((item) => item.trim())
      .filter((item) => item.length > 0);
    void commandBus
      .updatePrivacyBlacklist(entries)
      .then(() => {
        setPrivacyNotice(`已保存 ${entries.length} 条隐私黑名单`);
        window.setTimeout(() => setPrivacyNotice(null), 2600);
      })
      .catch((err) => setPrivacyNotice(`保存失败：${String(err)}`));
  };

  const proactiveEnabled = runtimeConfig.companion.proactive_companion ?? false;
  const intervalMinutes = runtimeConfig.companion.roast.intervalMinutes ?? 10;
  const currentTier: ProactiveTier = !proactiveEnabled
    ? "quiet"
    : intervalMinutes <= 6
      ? "lively"
      : "natural";

  const applyProactiveTier = (tier: ProactiveTier) => {
    if (tier === "quiet") {
      onUpdateCompanion({ proactive_companion: false });
      return;
    }
    if (tier === "lively") {
      onUpdateCompanion({ proactive_companion: true });
      onUpdateRoast({ intervalMinutes: 5, length: "medium" });
      return;
    }
    onUpdateCompanion({ proactive_companion: true });
    onUpdateRoast({ intervalMinutes: 10, length: "medium" });
  };

  const visualRoastGranted = visualRoastGrant?.granted ?? false;
  const researchMode: ProactiveTopicResearchMode =
    runtimeConfig.companion.proactive_topic_research?.mode ?? "off";
  const dialogue = runtimeConfig.companion.dialogue ?? {
    expansionBias: "balanced" as const,
    speechLookahead: 2,
  };
  const updateDialogue = (patch: Partial<typeof dialogue>) =>
    onUpdateCompanion({ dialogue: { ...dialogue, ...patch } });

  const interactionLanguage = runtimeConfig.companion.interaction_language || "bilingual";

  return (
    <div className="flex flex-col gap-4 text-xs">
      {/* 1. Proactive companion rhythm */}
      <section className="parchment-card rounded-2xl p-4">
        <div className="flex items-baseline justify-between gap-2">
          <h3 className="font-bold text-[#7A5E38]">主动陪伴节奏</h3>
          <span className="text-[11px] text-[#7D6E5F]">
            {proactiveEnabled ? `空闲约 ${intervalMinutes} 分钟后轻声搭话` : "当前仅响应你的主动对话"}
          </span>
        </div>
        <div className="mt-3 grid gap-2 sm:grid-cols-3">
          {([
            {
              id: "quiet" as const,
              title: "安静守候",
              desc: "只在你主动呼唤时开口，不打扰专注工作",
            },
            {
              id: "natural" as const,
              title: "自然搭话",
              desc: "空闲约 10 分钟后随口聊两句（推荐）",
            },
            {
              id: "lively" as const,
              title: "活跃陪伴",
              desc: "约 5 分钟空闲就主动找话题或分享见闻",
            },
          ]).map((tier) => {
            const active = currentTier === tier.id;
            return (
              <button
                key={tier.id}
                type="button"
                onClick={() => applyProactiveTier(tier.id)}
                className={`rounded-xl border p-3 text-left transition-all cursor-pointer ${
                  active
                    ? "border-[#38487E]/68 bg-[#38487E]/08 shadow-[0_1px_5px_rgba(44,57,102,0.10)]"
                    : "border-[#C5A265]/36 bg-[#FDFBF6]/80 hover:border-[#B08A4E]/62 hover:bg-[#F9F4E8]"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className={`font-semibold ${active ? "text-[#2B3766]" : "text-[#2F2722]"}`}>
                    {tier.title}
                  </span>
                  {active && (
                    <span className="h-2 w-2 rounded-full bg-[#38487E]" aria-hidden="true" />
                  )}
                </div>
                <p className="mt-1 text-[10.5px] leading-relaxed text-[#6F6256]">{tier.desc}</p>
              </button>
            );
          })}
        </div>

        {proactiveEnabled && (
          <div className="mt-3 grid gap-3 rounded-xl border border-[#C5A265]/30 bg-[#F4ECE0]/65 p-3 md:grid-cols-[120px_120px_minmax(0,1fr)]">
            <label className="space-y-1">
              <span className="text-[11px] font-medium text-[#6F6256]">间隔（分钟）</span>
              <CompanionNumberInput
                min={3}
                fallback={10}
                value={runtimeConfig.companion.roast.intervalMinutes}
                onCommit={(intervalMinutes) => onUpdateRoast({ intervalMinutes })}
                className={inputClass}
              />
            </label>
            <label className="space-y-1">
              <span className="text-[11px] font-medium text-[#6F6256]">主动篇幅</span>
              <Select
                value={runtimeConfig.companion.roast.length}
                onChange={(length) => onUpdateRoast({ length: length as "short" | "medium" | "long" })}
                className={inputClass}
                options={[
                  { value: "short", label: "简短" },
                  { value: "medium", label: "适中" },
                  { value: "long", label: "丰富" },
                ]}
              />
            </label>
            <label className="space-y-1">
              <span className="text-[11px] font-medium text-[#6F6256]">话题倾向</span>
              <input
                value={runtimeConfig.companion.roast.style}
                onChange={(event) => onUpdateRoast({ style: event.target.value })}
                className={inputClass}
                placeholder="例如：关心近况、分享旅途见闻、自然吐槽"
              />
            </label>
          </div>
        )}
      </section>

      {/* 2. Dialogue style & bilingual subtitle */}
      <section className="parchment-card rounded-2xl p-4">
        <h3 className="font-bold text-[#7A5E38]">对话风格与气泡语言</h3>
        <div className="mt-3 flex flex-col gap-3">
          <div>
            <span className="mb-1.5 block text-[11px] font-medium text-[#6F6256]">回复展开倾向</span>
            <div className="grid gap-2 sm:grid-cols-3">
              {EXPANSION_PRESETS.map((preset) => {
                const active = dialogue.expansionBias === preset.value;
                return (
                  <button
                    key={preset.value}
                    type="button"
                    onClick={() => updateDialogue({ expansionBias: preset.value })}
                    className={`rounded-xl border px-3 py-2 text-left transition-all cursor-pointer ${
                      active
                        ? "border-[#38487E]/68 bg-[#38487E]/08 text-[#2B3766]"
                        : "border-[#C5A265]/36 bg-[#FDFBF6]/80 text-[#463B32] hover:border-[#B08A4E]/62"
                    }`}
                  >
                    <span className="block font-semibold">{preset.label}</span>
                    <span className="mt-0.5 block text-[10px] text-[#6F6256]">{preset.desc}</span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="grid gap-3 pt-1 sm:grid-cols-2">
            <label className="space-y-1">
              <span className="block text-[11px] font-medium text-[#6F6256]">交互与气泡语言</span>
              <Select
                value={interactionLanguage}
                onChange={(value) => {
                  const isBilingual = value === "bilingual";
                  onUpdateCompanion({
                    interaction_language: value,
                    display_primary_language: value === "ja" ? "ja" : "zh",
                    display_subtitle_enabled: isBilingual,
                    display_subtitle_language: isBilingual ? "ja" : runtimeConfig.companion.display_subtitle_language ?? "ja",
                  });
                }}
                className={inputClass}
                options={INTERACTION_LANGUAGE_OPTIONS.map((option) => ({
                  value: option.value,
                  label: option.label,
                }))}
              />
            </label>
            <div className="flex items-end">
              <label className="flex w-full items-center gap-2 rounded-lg border border-[#C5A265]/38 bg-[#FDFBF6] px-3 py-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={runtimeConfig.companion.display_subtitle_enabled ?? true}
                  onChange={(event) =>
                    onUpdateCompanion({ display_subtitle_enabled: event.target.checked })
                  }
                />
                <span className="text-[#2F2722]">在气泡底部显示双语副字幕</span>
              </label>
            </div>
          </div>
        </div>
      </section>

      {/* 3. Tool proactivity & capability boundaries */}
      <section className="parchment-card rounded-2xl p-4">
        <div className="flex items-baseline justify-between gap-2">
          <h3 className="font-bold text-[#7A5E38]">工具与主动能力</h3>
          <span className="text-[10.5px] text-[#7D6E5F]">查证类工具默认自动使用，系统改动仍由你授权</span>
        </div>

        <div className="mt-3 grid gap-2.5 sm:grid-cols-2">
          <div className="rounded-xl border border-[#C5A265]/32 bg-[#FDFBF6]/85 p-3">
            <div className="flex items-center justify-between gap-2">
              <span className="font-semibold text-[#2F2722]">联网查证与背景研究</span>
              <span className="rounded-full border border-[#38487E]/28 bg-[#38487E]/08 px-2 py-0.5 text-[10px] font-medium text-[#2B3766]">
                聊天自动可用
              </span>
            </div>
            <p className="mt-1 text-[10.5px] leading-relaxed text-[#6F6256]">
              日常问及近况、资料或新闻时会主动搜索核实；空闲主动搭话时的背景研究深度如下：
            </p>
            <div className="mt-2">
              <Select
                value={researchMode}
                onChange={(mode) => onUpdateProactiveTopicResearch(mode as ProactiveTopicResearchMode)}
                className={inputClass}
                options={[
                  { value: "off", label: "主动搭话不额外联网" },
                  { value: "search_only", label: "主动搭话可快速搜一次" },
                  { value: "search_and_read", label: "主动搭话可搜索并阅读一页" },
                ]}
              />
            </div>
          </div>

          <div className="rounded-xl border border-[#C5A265]/32 bg-[#FDFBF6]/85 p-3">
            <div className="flex items-center justify-between gap-2">
              <span className="font-semibold text-[#2F2722]">桌面视觉围观</span>
              <span className="rounded-full border border-[#C5A265]/44 bg-[#F4ECE0] px-2 py-0.5 text-[10px] font-medium text-[#7A5926]">
                {visualRoastGranted ? "已授权围观" : "仅按需查看"}
              </span>
            </div>
            <p className="mt-1 text-[10.5px] leading-relaxed text-[#6F6256]">
              你提到屏幕内容时她会按需看一眼；开启下方授权后，空闲围观吐槽也可截取当前桌面（用完即删）。
            </p>
            <label className="mt-2.5 flex items-center gap-2 cursor-pointer text-[11px] font-medium text-[#2F2722]">
              <input
                type="checkbox"
                checked={visualRoastGranted}
                onChange={(event) => onToggleVisualRoastGrant(event.target.checked)}
              />
              <span>允许定时围观截取桌面</span>
            </label>
          </div>

          <div className="flex items-center justify-between gap-2 rounded-xl border border-[#C5A265]/26 bg-[#F4ECE0]/55 px-3 py-2.5">
            <div>
              <div className="font-semibold text-[#2F2722]">实时时间、天气与世界书</div>
              <div className="text-[10px] text-[#6F6256]">聊到时间、天气或旅途典故时自动查询</div>
            </div>
            <span className="shrink-0 rounded-full border border-[#38487E]/28 bg-[#38487E]/08 px-2 py-0.5 text-[10px] font-medium text-[#2B3766]">
              自动
            </span>
          </div>

          <div className="flex items-center justify-between gap-2 rounded-xl border border-[#C5A265]/26 bg-[#F4ECE0]/55 px-3 py-2.5">
            <div>
              <div className="font-semibold text-[#2F2722]">音量、换装与本地操作</div>
              <div className="text-[10px] text-[#6F6256]">有副作用的系统动作仅在你明确吩咐时执行</div>
            </div>
            <span className="shrink-0 rounded-full border border-[#C5A265]/42 bg-[#FDFBF6] px-2 py-0.5 text-[10px] font-medium text-[#7A5E38]">
              指令触发
            </span>
          </div>
        </div>
      </section>

      {/* 4. Close eyes & privacy boundary */}
      <section className="parchment-card rounded-2xl p-4">
        <div className="flex items-center justify-between gap-2">
          <h3 className="font-bold text-[#7A5E38]">闭眼勿扰与隐私保护</h3>
          <span className="rounded-full border border-[#C5A265]/40 bg-[#F4ECE0] px-2.5 py-0.5 text-[10.5px] text-[#5C4E42]">
            当前姿态：{POSTURE_LABELS[currentPosture] ?? currentPosture}
          </span>
        </div>
        <label className="mt-2.5 flex items-center gap-3 rounded-xl border border-[#C5A265]/36 bg-[#F4ECE0]/72 px-3 py-2.5 cursor-pointer">
          <input
            type="checkbox"
            checked={closeEyes}
            onChange={(event) => handleToggleCloseEyes(event.target.checked)}
          />
          <span>
            <span className="block font-medium text-[#2F2722]">闭眼回避模式（一键暂停桌面感知）</span>
            <span className="mt-0.5 block text-[10.5px] text-[#6F6256]">
              密码管理器、支付与无痕窗口已默认脱敏；开启后角色立即闭眼并停止任何桌面观测。
            </span>
          </span>
        </label>

        <details className="mt-3">
          <summary className="cursor-pointer select-none text-[11px] font-medium text-[#6F6256] hover:text-[#38487E]">
            自定义隐私黑名单（进程名或窗口标题关键词）
          </summary>
          <div className="mt-2 space-y-2">
            <textarea
              rows={3}
              value={blacklistText}
              onChange={(event) => setBlacklistText(event.target.value)}
              placeholder={"例如：keepassxc\n公司内网\n私人日记"}
              className={`${inputClass} resize-y font-mono text-xs`}
            />
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] text-[#7A5926]">{privacyNotice ?? ""}</span>
              <button
                type="button"
                onClick={handleSaveBlacklist}
                className="rounded-lg border border-[#2C3966] bg-[#38487E] px-3 py-1.5 text-xs font-semibold text-[#FBF7EE] hover:bg-[#2F3D6E] cursor-pointer"
              >
                保存黑名单
              </button>
            </div>
          </div>
        </details>
      </section>
    </div>
  );
};
