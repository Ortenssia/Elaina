import { useState } from "react";
import { Select } from "../ui/select";
import type {
  EnvironmentStateSnapshot,
  InternalMonologueSnapshot,
  LifeIntentSnapshot,
  LifeNarrativeSnapshot,
  LifeStateSnapshot,
  ProactiveVisualRoastGrantState,
} from "../../Service/commandBus";
import {
  EMOTION_DECORATION_STYLE_OPTIONS,
  normalizeEmotionDecorationStyle,
  type CompanionConfig,
  type ProactiveTopicResearchMode,
  type RuntimeConfig,
  type TravelerConfig,
  type TtsServiceStatus,
} from "../../Service/tts";
import StatusTab from "../StatusTab";
import { SettingsTabCompanion } from "./SettingsTabCompanion";
import { SettingsTabLumos } from "./SettingsTabLumos";

type LumosView = "mind" | "dialogue" | "identity" | "voice";

interface SettingsTabLumosHubProps {
  onOpenHandbook: () => void;
  developerMode: boolean;
  runtimeConfig: RuntimeConfig;
  environmentState: EnvironmentStateSnapshot | null;
  lifeState: LifeStateSnapshot | null;
  lifeIntents: LifeIntentSnapshot | null;
  internalMonologue: InternalMonologueSnapshot | null;
  lifeNarrative: LifeNarrativeSnapshot | null;
  levelDesc: string;
  currentMood: string;
  intimacy: number;
  ttsServices: TtsServiceStatus[];
  visualRoastGrant: ProactiveVisualRoastGrantState | null;
  onSetEnvironmentPermission: (granted: boolean) => void;
  onForceLifeTick: () => void;
  onResetLifeState: () => void;
  onUpdateCompanion: (patch: Partial<CompanionConfig>) => void;
  onUpdateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
  onToggleVisualRoastGrant: (enabled: boolean) => void;
  onUpdateProactiveTopicResearch: (mode: ProactiveTopicResearchMode) => void;
  onUpdateTraveler: (patch: Partial<TravelerConfig>) => void;
  onRefreshTtsServices: () => void;
  onForceMood: (newMood: string) => void;
}

const inputClass =
  "min-w-0 w-full rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/60 px-3 py-2 text-xs text-[var(--elaina-text-main)] focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50";

const views: { id: LumosView; label: string; hint: string }[] = [
  { id: "mind", label: "心智与生命", hint: "环境、意图与内心" },
  { id: "dialogue", label: "日常交谈", hint: "语义长度与主动互动" },
  { id: "identity", label: "角色关系", hint: "旅行者档案与表达" },
  { id: "voice", label: "声音与提醒", hint: "提醒音效与语音状态" },
];

export function SettingsTabLumosHub(props: SettingsTabLumosHubProps) {
  const [view, setView] = useState<LumosView>("mind");
  const { runtimeConfig } = props;
  const emotionStyle = normalizeEmotionDecorationStyle(
    runtimeConfig.companion.emotion_decoration_style,
    runtimeConfig.companion.display_emotion_decoration ?? true,
  );

  return (
    <div className="flex flex-col gap-4">
      <section className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#C4A265]/26 bg-[#26202F]/90 p-4">
        <div>
          <h3 style={{ fontFamily: "var(--font-display)" }} className="text-[14.5px] font-semibold tracking-[0.06em] text-[#F2DFB6]">旅行手记</h3>
          <p className="mt-0.5 text-xs text-[#A89EB3]">翻阅她的旅途、分别时的经历，以及留下的记忆。</p>
        </div>
        <button type="button" onClick={props.onOpenHandbook}
          className="rounded-lg border border-[#C4A265]/42 bg-[#C4A265]/14 px-4 py-1.5 text-xs font-semibold text-[#F0D8A6] hover:bg-[#C4A265]/24 transition-colors cursor-pointer">
          查看旅行手记
        </button>
      </section>
      <div className="grid gap-1.5 sm:grid-cols-2 xl:grid-cols-4 rounded-xl border border-[#C4A265]/20 bg-[#26202F]/80 p-1.5">
        {views.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setView(item.id)}
            className={`rounded-lg border px-3 py-2 text-left transition-all cursor-pointer ${
              view === item.id
                ? "border-[#DFC086]/48 bg-[#322A3F] text-[#FAF5EB]"
                : "border-transparent bg-transparent text-[#B0A7BA] hover:bg-[#2C2537] hover:text-[#F4EFE6]"
            }`}
          >
            <span className="block text-xs font-semibold">{item.label}</span>
            <span className="mt-0.5 block text-[10px] opacity-75">{item.hint}</span>
          </button>
        ))}
      </div>

      {view === "mind" ? (
        <SettingsTabLumos
          developerMode={props.developerMode}
          environmentState={props.environmentState}
          lifeState={props.lifeState}
          lifeIntents={props.lifeIntents}
          internalMonologue={props.internalMonologue}
          lifeNarrative={props.lifeNarrative}
          onSetEnvironmentPermission={props.onSetEnvironmentPermission}
          onForceLifeTick={props.onForceLifeTick}
          onResetLifeState={props.onResetLifeState}
        />
      ) : null}

      {view === "dialogue" ? (
        <SettingsTabCompanion
          runtimeConfig={runtimeConfig}
          onUpdateCompanion={props.onUpdateCompanion}
          onUpdateRoast={props.onUpdateRoast}
          visualRoastGrant={props.visualRoastGrant}
          onToggleVisualRoastGrant={props.onToggleVisualRoastGrant}
          onUpdateProactiveTopicResearch={props.onUpdateProactiveTopicResearch}
        />
      ) : null}

      {view === "identity" ? (
        <div className="flex flex-col gap-4 text-xs">
          <section className="rounded-2xl border border-[var(--elaina-border-glass)] bg-white/[0.02] p-4">
            <h3 className="mb-3 font-bold text-[var(--elaina-gold)]">旅行者与关系上下文</h3>
            <div className="grid gap-3 md:grid-cols-2">
              <label>
                <span className="mb-1 block text-[var(--elaina-text-muted)]">她对你的称呼</span>
                <input
                  value={runtimeConfig.traveler?.name || "旅行者"}
                  onChange={(event) => props.onUpdateTraveler({ name: event.target.value })}
                  className={inputClass}
                />
              </label>
              <label className="md:col-span-2">
                <span className="mb-1 block text-[var(--elaina-text-muted)]">旅行者档案</span>
                <textarea
                  value={runtimeConfig.traveler?.persona || ""}
                  onChange={(event) => props.onUpdateTraveler({ persona: event.target.value })}
                  className={`${inputClass} min-h-24 resize-y`}
                  placeholder="只写稳定、与角色关系相关的信息；不要放系统指令。"
                />
              </label>
            </div>
          </section>

          <section className="rounded-2xl border border-[var(--elaina-border-glass)] bg-white/[0.02] p-4">
            <h3 className="mb-3 font-bold text-[var(--elaina-gold)]">角色表达边界</h3>
            <div className="grid items-center gap-3 md:grid-cols-[160px_minmax(0,1fr)]">
              <span className="text-[var(--elaina-text-muted)]">情绪表达风格</span>
              <Select
                value={emotionStyle}
                onChange={(value) => {
                  const style = normalizeEmotionDecorationStyle(value);
                  props.onUpdateCompanion({
                    emotion_decoration_style: style,
                    display_emotion_decoration: style !== "restrained",
                  });
                }}
                className={inputClass}
                options={EMOTION_DECORATION_STYLE_OPTIONS.map((option) => ({ value: option.value, label: option.label }))}
              />
              <span className="text-[var(--elaina-text-muted)]">语音化内心</span>
              <label className="flex items-center gap-2 rounded-lg border border-white/10 bg-black/20 px-3 py-2">
                <input
                  type="checkbox"
                  checked={runtimeConfig.companion.voice_thoughts}
                  onChange={(event) => props.onUpdateCompanion({ voice_thoughts: event.target.checked })}
                />
                <span>允许朗读内心与括号内容</span>
              </label>
            </div>
          </section>
        </div>
      ) : null}

      {view === "voice" ? (
        <div className="flex flex-col gap-4">
          <section className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-4">
            <label htmlFor="reminder-sound" className="mb-2 block text-xs font-bold text-[var(--elaina-gold)]">闹钟与提醒音效</label>
            <input id="reminder-sound" value={runtimeConfig.companion.alarm_sound}
              onChange={(event) => props.onUpdateCompanion({ alarm_sound: event.target.value })}
              className={inputClass} aria-describedby="reminder-sound-hint" placeholder="音效文件名" />
            <p id="reminder-sound-hint" className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">填写已有的提醒音效文件名，保存后用于闹钟与提醒。角色说话的语音引擎在「魔力回路」选择。</p>
          </section>
        <StatusTab
          levelDesc={props.levelDesc}
          currentMood={props.currentMood}
          intimacy={props.intimacy}
          ttsServices={props.ttsServices}
          activeTtsProvider={runtimeConfig.tts_primary.provider}
          onRefreshTtsServices={props.onRefreshTtsServices}
          onForceMood={props.onForceMood}
        />
        </div>
      ) : null}
    </div>
  );
}
