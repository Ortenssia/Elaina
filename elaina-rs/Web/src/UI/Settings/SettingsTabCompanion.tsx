import { useEffect, useState } from "react";
import { Select } from "../ui/select";
import type {
  CompanionConfig,
  CompanionExpansionBias,
  ProactiveTopicResearchMode,
  RuntimeConfig,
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
        setPrivacyNotice(`已保存 ${entries.length} 条自定义隐私黑名单`);
        window.setTimeout(() => setPrivacyNotice(null), 2600);
      })
      .catch((err) => setPrivacyNotice(`保存失败：${String(err)}`));
  };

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
          <Select
            value={dialogue.expansionBias}
            onChange={(bias) => updateDialogue({ expansionBias: bias as CompanionExpansionBias })}
            className={inputClass}
            options={[{ value: "concise", label: "偏精炼" }, { value: "balanced", label: "自然平衡" }, { value: "rich", label: "偏丰富" }]}
          />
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
              <Select
                value={runtimeConfig.companion.roast.length}
                onChange={(length) => onUpdateRoast({ length: length as "short" | "medium" | "long" })}
                className={inputClass}
                options={[{ value: "short", label: "简短" }, { value: "medium", label: "适中" }, { value: "long", label: "丰富" }]}
              />
            </label>
            <label className="space-y-1.5 md:col-span-2">
              <span className="font-semibold text-[var(--elaina-text-muted)]">主动话题研究</span>
              <Select
                value={researchMode}
                onChange={(mode) => onUpdateProactiveTopicResearch(mode as ProactiveTopicResearchMode)}
                className={inputClass}
                options={[
                  { value: "off", label: "关闭（仅凭记忆与生活状态）" },
                  { value: "search_only", label: "仅一次搜索" },
                  { value: "search_and_read", label: "搜索并至多读取一页" },
                ]}
              />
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
      <section className="rounded-2xl border border-[var(--elaina-border-glass)] bg-white/[0.02] p-4">
        <div className="flex items-center justify-between gap-2">
          <h3 className="font-bold text-[var(--elaina-gold)]">呼吸陪伴与隐私边界</h3>
          <span className="rounded-full border border-white/10 bg-black/30 px-2.5 py-0.5 text-[11px] text-[var(--elaina-text-muted)]">
            当前姿态：{POSTURE_LABELS[currentPosture] ?? currentPosture}
          </span>
        </div>
        <p className="mt-2 leading-relaxed text-[var(--elaina-text-muted)]">
          默认 90% 时间保持安静共处与无声姿态响应，仅在自然停顿节点轻声提醒。密码管理器、网银支付、无痕浏览窗口已内置硬性脱敏，不会进入上下文或截图。
        </p>
        <label className="mt-3 flex items-center gap-3 rounded-xl border border-white/10 bg-black/20 px-3 py-3">
          <input
            type="checkbox"
            checked={closeEyes}
            onChange={(event) => handleToggleCloseEyes(event.target.checked)}
          />
          <span>
            <span className="block font-medium text-[var(--elaina-text-main)]">闭眼回避模式（一键暂停桌面感知）</span>
            <span className="mt-0.5 block text-[11px] text-[var(--elaina-text-muted)]">
              开启后角色立即闭眼，清空近期桌面轨迹，并阻止任何主动观测或桌面截图。
            </span>
          </span>
        </label>
        <div className="mt-3 space-y-2">
          <label className="block font-semibold text-[var(--elaina-text-muted)]">
            自定义隐私黑名单（进程名或窗口标题关键词，每行一条或逗号分隔）
          </label>
          <textarea
            rows={3}
            value={blacklistText}
            onChange={(event) => setBlacklistText(event.target.value)}
            placeholder="例如：keepassxc&#10;公司内网&#10;私人日记"
            className={`${inputClass} resize-y font-mono text-xs`}
          />
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] text-amber-200/80">{privacyNotice ?? ""}</span>
            <button
              type="button"
              onClick={handleSaveBlacklist}
              className="rounded-lg border border-[var(--elaina-gold)]/40 bg-[var(--elaina-gold)]/15 px-3 py-1.5 text-xs font-semibold text-[var(--elaina-gold)] hover:bg-[var(--elaina-gold)]/25"
            >
              保存黑名单
            </button>
          </div>
        </div>
      </section>
    </div>
  );
};
