import { useEffect, useState } from "react";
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

type LumosView = "dialogue" | "identity" | "mind" | "voice";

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
  "min-w-0 w-full rounded-lg border border-[#C5A265]/46 bg-[#FDFBF6] px-3 py-2 text-xs text-[#2F2722] placeholder:text-[#9A8B7C] focus:outline-none focus:border-[#38487E]/62 focus:ring-1 focus:ring-[#38487E]/28";

const BASE_VIEWS: { id: LumosView; label: string; hint: string }[] = [
  { id: "dialogue", label: "日常交谈", hint: "主动节奏、回复风格与工具" },
  { id: "identity", label: "角色关系", hint: "旅人称呼、档案与情绪表达" },
];

const DEV_VIEWS: { id: LumosView; label: string; hint: string }[] = [
  { id: "mind", label: "心智与生命", hint: "开发者 · 环境、意图与内心" },
  { id: "voice", label: "状态诊断", hint: "开发者 · 语音服务与状态" },
];

const MOOD_PRESETS: Array<{ value: string; label: string }> = [
  { value: "Normal", label: "平静" },
  { value: "Happy", label: "愉快" },
  { value: "Teasing", label: "打趣" },
  { value: "Proud", label: "得意" },
  { value: "Sulking", label: "赌气" },
];

export function SettingsTabLumosHub(props: SettingsTabLumosHubProps) {
  const [view, setView] = useState<LumosView>("dialogue");
  const { runtimeConfig } = props;
  const visibleViews = props.developerMode ? [...BASE_VIEWS, ...DEV_VIEWS] : BASE_VIEWS;

  useEffect(() => {
    if (!props.developerMode && (view === "mind" || view === "voice")) {
      setView("dialogue");
    }
  }, [props.developerMode, view]);

  const emotionStyle = normalizeEmotionDecorationStyle(
    runtimeConfig.companion.emotion_decoration_style,
    runtimeConfig.companion.display_emotion_decoration ?? true,
  );
  const streakDays = props.lifeState?.relationship?.interaction_streak_days ?? 0;

  return (
    <div className="flex flex-col gap-4">
      {/* Compact live companion status + Handbook entry */}
      <section className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#C5A265]/42 bg-[#FBF7EE]/94 px-4 py-3 shadow-[0_2px_8px_rgba(72,54,34,0.04)]">
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs">
          <div>
            <span className="text-[#7D6E5F]">关系</span>
            <span className="ml-1.5 font-semibold text-[#7A5E38]">
              {props.levelDesc || "同行旅伴"}
            </span>
          </div>
          <span className="h-3 w-px bg-[#C5A265]/40 hidden sm:inline-block" aria-hidden="true" />
          <div>
            <span className="text-[#7D6E5F]">羁绊</span>
            <span className="ml-1.5 font-semibold text-[#2B3766]">{props.intimacy.toFixed(1)}</span>
          </div>
          <span className="h-3 w-px bg-[#C5A265]/40 hidden sm:inline-block" aria-hidden="true" />
          <div>
            <span className="text-[#7D6E5F]">心情</span>
            <span className="ml-1.5 font-semibold text-[#38487E]">{props.currentMood}</span>
          </div>
          {streakDays > 0 && (
            <>
              <span className="h-3 w-px bg-[#C5A265]/40 hidden sm:inline-block" aria-hidden="true" />
              <div>
                <span className="text-[#7D6E5F]">同行</span>
                <span className="ml-1.5 font-semibold text-[#5C4E42]">{streakDays} 天</span>
              </div>
            </>
          )}
        </div>
        <button
          type="button"
          onClick={props.onOpenHandbook}
          className="rounded-lg border border-[#2C3966] bg-[#38487E] px-3.5 py-1.5 text-xs font-semibold text-[#FBF7EE] hover:bg-[#2F3D6E] transition-colors cursor-pointer"
        >
          翻开旅行手记
        </button>
      </section>

      <div
        className={`grid gap-1.5 rounded-xl border border-[#C5A265]/38 bg-[#F3ECE0]/92 p-1.5 ${
          props.developerMode ? "sm:grid-cols-4" : "sm:grid-cols-2"
        }`}
      >
        {visibleViews.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setView(item.id)}
            className={`rounded-lg border px-3 py-2 text-left transition-all cursor-pointer ${
              view === item.id
                ? "border-[#C5A265]/58 bg-[#FDFBF6] text-[#2B3766] shadow-[0_1px_4px_rgba(72,54,34,0.08)]"
                : "border-transparent bg-transparent text-[#6F6256] hover:bg-[#F9F4E8]/72 hover:text-[#2F2722]"
            }`}
          >
            <span className="block text-xs font-semibold">{item.label}</span>
            <span className="mt-0.5 block text-[10px] opacity-75">{item.hint}</span>
          </button>
        ))}
      </div>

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
          <section className="parchment-card rounded-2xl p-4">
            <h3 className="mb-1 font-bold text-[#7A5E38]">旅人档案与称呼</h3>
            <p className="mb-3 text-[11px] text-[#6F6256]">
              她会记住你的称呼与背景，并在日常聊天里自然提及。
            </p>
            <div className="grid gap-3 md:grid-cols-2">
              <label>
                <span className="mb-1 block text-[#6F6256] font-medium">她对你的称呼</span>
                <input
                  value={runtimeConfig.traveler?.name || "旅行者"}
                  onChange={(event) => props.onUpdateTraveler({ name: event.target.value })}
                  className={inputClass}
                  placeholder="例如：旅行者、你的昵称"
                />
              </label>
              <div>
                <span className="mb-1 block text-[#6F6256] font-medium">快速拨动此刻心情</span>
                <div className="flex flex-wrap gap-1.5 pt-0.5">
                  {MOOD_PRESETS.map((mood) => (
                    <button
                      key={mood.value}
                      type="button"
                      onClick={() => props.onForceMood(mood.value)}
                      className={`px-2.5 py-1.5 rounded-lg text-[11px] transition-all cursor-pointer border ${
                        props.currentMood === mood.value
                          ? "bg-[#38487E] border-[#2C3966] text-[#FBF7EE] font-semibold"
                          : "bg-[#FDFBF6] hover:bg-[#EFE7D6] border-[#C5A265]/42 text-[#463B32]"
                      }`}
                    >
                      {mood.label}
                    </button>
                  ))}
                </div>
              </div>
              <label className="md:col-span-2">
                <span className="mb-1 block text-[#6F6256] font-medium">关于你（稳定背景信息）</span>
                <textarea
                  value={runtimeConfig.traveler?.persona || ""}
                  onChange={(event) => props.onUpdateTraveler({ persona: event.target.value })}
                  className={`${inputClass} min-h-24 resize-y`}
                  placeholder="例如：正在写代码的学生、喜欢咖啡和深夜听歌、养了一只猫……只写稳定事实，无需写系统规则。"
                />
              </label>
            </div>
          </section>

          <section className="parchment-card rounded-2xl p-4">
            <h3 className="mb-3 font-bold text-[#7A5E38]">情绪与提醒偏好</h3>
            <div className="grid items-center gap-3 md:grid-cols-[140px_minmax(0,1fr)]">
              <span className="text-[#6F6256]">情绪装饰风格</span>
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
                options={EMOTION_DECORATION_STYLE_OPTIONS.map((option) => ({
                  value: option.value,
                  label: option.label,
                }))}
              />
              <span className="text-[#6F6256]">语音化内心</span>
              <label className="flex items-center gap-2 rounded-lg border border-[#C5A265]/38 bg-[#FDFBF6] px-3 py-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={runtimeConfig.companion.voice_thoughts}
                  onChange={(event) => props.onUpdateCompanion({ voice_thoughts: event.target.checked })}
                />
                <span>允许朗读括号内的轻声自语</span>
              </label>
              <label htmlFor="reminder-sound" className="text-[#6F6256]">
                闹钟与提醒音效
              </label>
              <input
                id="reminder-sound"
                value={runtimeConfig.companion.alarm_sound}
                onChange={(event) => props.onUpdateCompanion({ alarm_sound: event.target.value })}
                className={inputClass}
                placeholder="例如：chime.wav（留空使用默认）"
              />
            </div>
          </section>
        </div>
      ) : null}

      {view === "mind" && props.developerMode ? (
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

      {view === "voice" && props.developerMode ? (
        <StatusTab
          levelDesc={props.levelDesc}
          currentMood={props.currentMood}
          intimacy={props.intimacy}
          ttsServices={props.ttsServices}
          activeTtsProvider={runtimeConfig.tts_primary.provider}
          onRefreshTtsServices={props.onRefreshTtsServices}
          onForceMood={props.onForceMood}
        />
      ) : null}
    </div>
  );
}
