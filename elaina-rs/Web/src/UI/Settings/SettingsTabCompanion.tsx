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
    <div className="flex flex-col gap-3.5 text-xs">
      <div className="flex items-center gap-2 text-[var(--elaina-primary-light)] mb-2 border-b border-[var(--elaina-border-glass)] pb-2">
        <span className="text-xl">★</span>
        <h2 className="font-bold font-serif text-lg">伴侣互动</h2>
      </div>

      <div className="text-sm text-[var(--elaina-text-muted)] mb-4 bg-white/[0.02] backdrop-blur-md p-4 rounded-2xl border border-[var(--elaina-border-glass)] shadow-[inset_0_1px_1px_rgba(255,255,255,0.05)] leading-relaxed">
        在此配置 Elaina 的主动陪伴行为。启用后，她不再局限于“一问一答”，而是会像活生生的旅伴一样，在空闲时主动感知你的状态，并不时抛出话题、关心或吐槽。
      </div>

      <div className="flex flex-col gap-3">
        <div className="text-[var(--elaina-text-main)] font-bold border-l-2 border-[var(--elaina-primary)] pl-2">主动互动开关</div>
        <label className="group flex items-center gap-4 px-4 py-3.5 rounded-2xl bg-white/[0.02] backdrop-blur-md border border-[var(--elaina-border-glass)] cursor-pointer hover:border-white/20 hover:bg-white/[0.04] transition-all shadow-[inset_0_1px_1px_rgba(255,255,255,0.02)]">
          <div className="relative inline-flex items-center">
            <input
              type="checkbox"
              className="sr-only"
              checked={runtimeConfig.companion.proactive_companion ?? false}
              onChange={(e) => onUpdateCompanion({ proactive_companion: e.target.checked })}
            />
            <div className={`w-11 h-6 rounded-full transition-all duration-300 ease-in-out border ${
              runtimeConfig.companion.proactive_companion 
                ? "bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] border-transparent shadow-[0_0_12px_var(--elaina-purple-glow)]" 
                : "bg-black/50 border-white/20"
            }`}></div>
            <div className={`absolute left-1 top-1 w-4 h-4 bg-white rounded-full transition-transform duration-300 ease-in-out shadow-sm ${
              runtimeConfig.companion.proactive_companion ? "translate-x-5 shadow-[0_0_8px_rgba(255,255,255,0.8)]" : ""
            }`}></div>
          </div>
          <span className="text-sm font-medium text-[var(--elaina-text-main)] flex-1 group-hover:text-white transition-colors">允许主动发起对话（围观吐槽 + 空闲问候）</span>
        </label>

        {(runtimeConfig.companion.proactive_companion ?? false) && (
          <div className="mt-3 flex flex-col gap-4 p-5 bg-white/[0.02] backdrop-blur-md border border-[var(--elaina-border-glass)] hover:border-white/20 transition-all rounded-2xl shadow-[inset_0_1px_1px_rgba(255,255,255,0.05),0_8px_20px_rgba(0,0,0,0.15)] animate-fadeInUp">
            <div className="text-[var(--elaina-text-main)] font-bold flex justify-between items-center border-b border-white/5 pb-2">
              <span className="text-[var(--elaina-gold)]">吐槽频率与风格</span>
              <span className="text-xs text-[var(--elaina-text-muted)] font-normal tracking-wide">设定她多久找你搭一次话</span>
            </div>
            
            <div className="grid grid-cols-1 md:grid-cols-3 gap-5">
              <div className="flex flex-col gap-2">
                <span className="text-[11px] font-bold tracking-wider text-[var(--elaina-text-muted)]">时间间隔 (分钟)</span>
                <input
                  type="number"
                  min={0}
                  value={runtimeConfig.companion.roast.intervalMinutes}
                  onChange={(e) => onUpdateRoast({ intervalMinutes: Number(e.target.value) })}
                  className="w-full px-3 py-2.5 rounded-lg bg-black/40 border border-white/10 text-[var(--elaina-text-main)] focus:outline-none focus:ring-2 focus:ring-[var(--elaina-primary)]/60 focus:border-transparent focus:shadow-[inset_0_2px_4px_rgba(0,0,0,0.3),0_0_12px_var(--elaina-purple-glow)] transition-all shadow-[inset_0_2px_4px_rgba(0,0,0,0.2)] text-sm"
                  title="为0则表示不使用定时吐槽"
                />
              </div>

              <div className="flex flex-col gap-2 md:col-span-2">
                <span className="text-[11px] font-bold tracking-wider text-[var(--elaina-text-muted)]">话题与人设风格 (Prompt)</span>
                <input
                  type="text"
                  value={runtimeConfig.companion.roast.style}
                  onChange={(e) => onUpdateRoast({ style: e.target.value })}
                  className="w-full px-3 py-2.5 rounded-lg bg-black/40 border border-white/10 text-[var(--elaina-text-main)] focus:outline-none focus:ring-2 focus:ring-[var(--elaina-primary)]/60 focus:border-transparent focus:shadow-[inset_0_2px_4px_rgba(0,0,0,0.3),0_0_12px_var(--elaina-purple-glow)] transition-all shadow-[inset_0_2px_4px_rgba(0,0,0,0.2)] text-sm"
                  placeholder="例如：傲娇、毒舌、关心、或者 sarcastic"
                  title="吐槽风格"
                />
              </div>

              <div className="flex flex-col gap-2">
                <span className="text-[11px] font-bold tracking-wider text-[var(--elaina-text-muted)]">回复长度</span>
                <div className="relative">
                  <select
                    value={runtimeConfig.companion.roast.length}
                    onChange={(e) => onUpdateRoast({ length: e.target.value as "short" | "medium" | "long" })}
                    className="w-full appearance-none px-3 py-2.5 rounded-lg bg-black/40 border border-white/10 text-[var(--elaina-text-main)] focus:outline-none focus:ring-2 focus:ring-[var(--elaina-primary)]/60 focus:border-transparent focus:shadow-[inset_0_2px_4px_rgba(0,0,0,0.3),0_0_12px_var(--elaina-purple-glow)] transition-all shadow-[inset_0_2px_4px_rgba(0,0,0,0.2)] text-sm cursor-pointer"
                  >
                    <option value="short" className="bg-[#180f2b] text-white">简短 (Short)</option>
                    <option value="medium" className="bg-[#180f2b] text-white">中等 (Medium)</option>
                    <option value="long" className="bg-[#180f2b] text-white">话痨 (Long)</option>
                  </select>
                  <div className="absolute inset-y-0 right-3 flex items-center pointer-events-none text-[var(--elaina-text-muted)]">
                    <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth="2" d="M19 9l-7 7-7-7"></path></svg>
                  </div>
                </div>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
