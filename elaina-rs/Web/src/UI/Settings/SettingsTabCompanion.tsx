import type {
  CompanionConfig,
  CompanionExpansionBias,
  ProactiveTopicResearchMode,
  RuntimeConfig,
} from "../../Service/tts";
import type { ProactiveVisualRoastGrantState } from "../../Service/commandBus";

interface SettingsTabCompanionProps {
  runtimeConfig: RuntimeConfig | null;
  onUpdateCompanion: (patch: Partial<CompanionConfig>) => void;
  onUpdateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
  visualRoastGrant: ProactiveVisualRoastGrantState | null;
  onToggleVisualRoastGrant: (enabled: boolean) => void;
  onUpdateProactiveTopicResearch: (mode: ProactiveTopicResearchMode) => void;
}

const inputClass =
  "w-full min-w-0 rounded-lg border border-white/10 bg-black/40 px-3 py-2.5 text-sm text-[var(--elaina-text-main)] outline-none transition focus:border-transparent focus:ring-2 focus:ring-[var(--elaina-primary)]/60";

export const SettingsTabCompanion = ({
  runtimeConfig,
  onUpdateCompanion,
  onUpdateRoast,
  visualRoastGrant,
  onToggleVisualRoastGrant,
  onUpdateProactiveTopicResearch,
}: SettingsTabCompanionProps) => {
  if (!runtimeConfig) return null;

  const proactiveEnabled = runtimeConfig.companion.proactive_companion ?? false;
  const visualRoastGranted = visualRoastGrant?.granted ?? false;
  const researchMode: ProactiveTopicResearchMode =
    runtimeConfig.companion.proactive_topic_research?.mode ?? "off";
  const dialogue = runtimeConfig.companion.dialogue ?? {
    expansionBias: "balanced" as const,
    speechLookahead: 2,
  };
  const updateDialogue = (patch: Partial<typeof dialogue>) =>
    onUpdateCompanion({ dialogue: { ...dialogue, ...patch } });

  return (
    <div className="flex flex-col gap-4 text-xs">
      <header className="flex items-center gap-2 border-b border-[var(--elaina-border-glass)] pb-2 text-[var(--elaina-primary-light)]">
        <span className="text-xl">★</span>
        <h2 className="font-serif text-lg font-bold">桌宠交谈</h2>
      </header>

      <section className="rounded-2xl border border-[var(--elaina-border-glass)] bg-white/[0.02] p-4">
        <h3 className="font-bold text-[var(--elaina-gold)]">日常交谈</h3>
        <p className="mt-2 leading-relaxed text-[var(--elaina-text-muted)]">
          回复长度始终由语义判断：问候会自然简短，安慰、解释、步骤和旅行故事会自动展开；你说“简短一点”“详细展开”或“继续”时会优先遵从。本项只调整默认倾向，不是硬字数。
        </p>
        <label className="mt-4 grid items-center gap-2 md:grid-cols-[150px_minmax(0,1fr)]">
          <span className="font-semibold text-[var(--elaina-text-main)]">内容展开倾向</span>
          <select
            value={dialogue.expansionBias}
            onChange={(event) => updateDialogue({
              expansionBias: event.target.value as CompanionExpansionBias,
            })}
            className={inputClass}
          >
            <option value="concise">偏精炼</option>
            <option value="balanced">自然平衡</option>
            <option value="rich">偏丰富</option>
          </select>
        </label>
      </section>

      <section className="rounded-2xl border border-[var(--elaina-border-glass)] bg-white/[0.02] p-4">
        <h3 className="font-bold text-[var(--elaina-gold)]">主动互动</h3>
        <p className="mt-2 leading-relaxed text-[var(--elaina-text-muted)]">
          管理空闲问候与围观吐槽。这里的长度只影响主动互动回复，不会改变你主动发起的日常对话，也不会影响演绎篇章。
        </p>
        <label className="mt-4 flex items-center gap-3 rounded-xl border border-white/10 bg-black/20 px-3 py-3">
          <input
            type="checkbox"
            checked={proactiveEnabled}
            onChange={(event) => onUpdateCompanion({ proactive_companion: event.target.checked })}
          />
          <span className="font-medium text-[var(--elaina-text-main)]">允许主动发起对话</span>
        </label>

        {proactiveEnabled ? (
          <div className="mt-4 grid gap-4 md:grid-cols-3">
            <label className="space-y-1.5">
              <span className="font-semibold text-[var(--elaina-text-muted)]">时间间隔（分钟）</span>
              <input
                type="number"
                min={0}
                value={runtimeConfig.companion.roast.intervalMinutes}
                onChange={(event) => onUpdateRoast({ intervalMinutes: Number(event.target.value) })}
                className={inputClass}
              />
            </label>
            <label className="space-y-1.5 md:col-span-2">
              <span className="font-semibold text-[var(--elaina-text-muted)]">话题与人设风格</span>
              <input
                value={runtimeConfig.companion.roast.style}
                onChange={(event) => onUpdateRoast({ style: event.target.value })}
                className={inputClass}
                placeholder="例如：关心近况、分享见闻、自然幽默"
              />
            </label>
            <label className="space-y-1.5">
              <span className="font-semibold text-[var(--elaina-text-muted)]">主动互动回复</span>
              <select
                value={runtimeConfig.companion.roast.length}
                onChange={(event) => onUpdateRoast({
                  length: event.target.value as "short" | "medium" | "long",
                })}
                className={inputClass}
              >
                <option value="short">简短</option>
                <option value="medium">适中</option>
                <option value="long">丰富</option>
              </select>
            </label>
            <label className="space-y-1.5 md:col-span-2">
              <span className="font-semibold text-[var(--elaina-text-muted)]">主动话题研究</span>
              <select
                value={researchMode}
                onChange={(event) => onUpdateProactiveTopicResearch(
                  event.target.value as ProactiveTopicResearchMode,
                )}
                className={inputClass}
              >
                <option value="off">关闭（仅凭记忆与生活状态）</option>
                <option value="search_only">仅一次搜索</option>
                <option value="search_and_read">搜索并至多读取一页</option>
              </select>
            </label>
            <label className="flex items-start gap-3 rounded-xl border border-white/10 bg-black/20 px-3 py-3 md:col-span-3">
              <input
                className="mt-0.5"
                type="checkbox"
                checked={visualRoastGranted}
                onChange={(event) => onToggleVisualRoastGrant(event.target.checked)}
              />
              <span>
                <span className="block font-medium text-[var(--elaina-text-main)]">允许定时围观吐槽截取桌面</span>
                <span className="mt-1 block leading-relaxed text-[var(--elaina-text-muted)]">
                  截图仅用于本次主动吐槽、用完即删；模型不能自行扩大授权。
                </span>
              </span>
            </label>
          </div>
        ) : null}
      </section>
    </div>
  );
};
