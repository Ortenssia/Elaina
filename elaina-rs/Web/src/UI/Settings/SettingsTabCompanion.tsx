import type { CompanionConfig, RuntimeConfig } from "../../Service/tts";
import type { SettingsTab } from "../../Service/settingsTypes";

interface SettingsTabCompanionProps {
  settingsTab: SettingsTab;
  runtimeConfig: RuntimeConfig | null;
  onUpdateCompanion: (patch: Partial<CompanionConfig>) => void;
  onUpdateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
}

export const SettingsTabCompanion = ({
  settingsTab,
  runtimeConfig,
  onUpdateCompanion,
  onUpdateRoast,
}: SettingsTabCompanionProps) => {
  if (settingsTab !== "companion" || !runtimeConfig) return null;

  return (
    <div className="flex flex-col gap-4 animate-fadeIn">
      <div className="flex items-center gap-2 text-[var(--elaina-primary-light)] mb-2 border-b border-white/5 pb-2">
        <span className="text-xl">★</span>
        <h2 className="font-bold font-serif text-lg">羁绊回响</h2>
      </div>

      <div className="text-sm text-zinc-400 mb-4 bg-white/5 p-3 rounded-lg border border-white/10">
        在此配置 Elaina 的主动陪伴行为。启用后，她不再局限于“一问一答”，而是会像活生生的旅伴一样，在空闲时主动感知你的状态，并不时抛出话题、关心或吐槽。
      </div>

      <div className="flex flex-col gap-3">
        <div className="text-zinc-300 font-bold border-l-2 border-[var(--elaina-primary)] pl-2">灵魂共鸣开关</div>
        <label className="flex items-center gap-2 px-3 py-3 rounded-lg bg-[#101a36] border border-white/10 cursor-pointer hover:border-pink-500/50 transition-colors">
          <input
            type="checkbox"
            checked={runtimeConfig.companion.proactive_companion ?? false}
            onChange={(e) => onUpdateCompanion({ proactive_companion: e.target.checked })}
            className="w-4 h-4 rounded text-pink-500 focus:ring-pink-500 bg-white/10 border-white/20"
          />
          <span className="text-sm text-white flex-1">允许主动发起对话（围观吐槽 + 空闲问候）</span>
        </label>

        {(runtimeConfig.companion.proactive_companion ?? false) && (
          <div className="mt-4 flex flex-col gap-3 p-4 bg-white/5 border border-white/10 rounded-lg animate-scaleUp">
            <div className="text-zinc-300 font-bold flex justify-between items-center">
              <span>围观吐槽频率与风格</span>
              <span className="text-xs text-zinc-500 font-normal">设定她多久找你搭一次话</span>
            </div>
            
            <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <div className="flex flex-col gap-1">
                <span className="text-xs text-zinc-400">时间间隔 (分钟)</span>
                <input
                  type="number"
                  min={0}
                  value={runtimeConfig.companion.roast.interval_minutes}
                  onChange={(e) => onUpdateRoast({ interval_minutes: Number(e.target.value) })}
                  className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400 text-sm"
                  title="为0则表示不使用定时吐槽"
                />
              </div>

              <div className="flex flex-col gap-1 md:col-span-2">
                <span className="text-xs text-zinc-400">话题与人设风格 (Prompt)</span>
                <input
                  type="text"
                  value={runtimeConfig.companion.roast.style}
                  onChange={(e) => onUpdateRoast({ style: e.target.value })}
                  className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400 text-sm"
                  placeholder="例如：傲娇、毒舌、关心、或者 sarcastic"
                  title="吐槽风格"
                />
              </div>

              <div className="flex flex-col gap-1">
                <span className="text-xs text-zinc-400">回复长度</span>
                <select
                  value={runtimeConfig.companion.roast.length}
                  onChange={(e) => onUpdateRoast({ length: e.target.value as "short" | "medium" | "long" })}
                  className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400 text-sm"
                >
                  <option value="short">简短 (Short)</option>
                  <option value="medium">中等 (Medium)</option>
                  <option value="long">话痨 (Long)</option>
                </select>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
