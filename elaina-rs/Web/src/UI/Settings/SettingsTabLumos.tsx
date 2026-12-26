import { useState, useEffect } from "react";
import { commandBus } from "../../Service/commandBus";
import type {
  EnvironmentStateSnapshot,
  InternalMonologueSnapshot,
  LifeIntentSnapshot,
  LifeNarrativeSnapshot,
  LifeStateSnapshot,
} from "../../Service/commandBus";
import {
  Panel,
  MiniStat,
  EmptyLine,
  statusTone,
  compactPath,
  ProgressBar,
} from "./SettingsComponents";

interface PresenceInfo { label: string; color: string; desc: string; pulse: boolean }
const PRESENCE_CONFIG: Record<string, PresenceInfo> = {
  active: { label: "活跃", color: "text-[#2B3766] border-[#38487E]/34 bg-[#38487E]/10", desc: "检测到近期用户输入，正处于专注互动状态。", pulse: true },
  passive: { label: "静候", color: "text-[#7A5926] border-[#B08A4E]/44 bg-[#C5A265]/14", desc: "屏幕点亮但无输入。可能在阅读、看视频或短暂离开。", pulse: false },
  away: { label: "暂离", color: "text-[#6F6256] border-[#C5A265]/34 bg-[#EFE7D6]", desc: "无输入时间已达5分钟，判定用户目前已离开电脑前。", pulse: false },
  returning: { label: "返回中", color: "text-[#2E5E46] border-[#4A8064]/38 bg-[#4A8064]/10", desc: "刚从暂离状态恢复输入，正在重新连接交互。", pulse: true },
};

interface SettingsTabLumosProps {
  developerMode: boolean;
  environmentState: EnvironmentStateSnapshot | null;
  lifeState: LifeStateSnapshot | null;
  lifeIntents: LifeIntentSnapshot | null;
  internalMonologue: InternalMonologueSnapshot | null;
  lifeNarrative: LifeNarrativeSnapshot | null;
  onSetEnvironmentPermission: (granted: boolean) => void;
  onForceLifeTick: () => void;
  onResetLifeState: () => void;
}

export const SettingsTabLumos = ({
  developerMode,
  environmentState,
  lifeState,
  lifeIntents,
  internalMonologue,
  lifeNarrative,
  onSetEnvironmentPermission,
  onForceLifeTick,
  onResetLifeState,
}: SettingsTabLumosProps) => {
  const [selectedDiaryPath, setSelectedDiaryPath] = useState<string | null>(null);
  const [diaryContent, setDiaryContent] = useState<string | null>(null);
  const [diaryLoading, setDiaryLoading] = useState(false);

  useEffect(() => {
    if (!selectedDiaryPath) {
      setDiaryContent(null);
      setDiaryLoading(false);
      return;
    }
    let cancelled = false;
    setDiaryLoading(true);
    commandBus.readWorldArtifact(selectedDiaryPath)
      .then((res) => {
        if (cancelled) return;
        const art = res.artifacts?.find((a) => a.path === selectedDiaryPath);
        setDiaryContent(art ? art.content : "无法读取日记内容。");
      })
      .catch((err) => {
        if (cancelled) return;
        setDiaryContent(`加载失败: ${err}`);
      })
      .finally(() => {
        if (!cancelled) setDiaryLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedDiaryPath]);

  useEffect(() => {
    if (!selectedDiaryPath) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopImmediatePropagation();
        setSelectedDiaryPath(null);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [selectedDiaryPath]);

  const relationship = lifeState?.relationship;
  const relationshipMilestones = relationship?.milestones ?? [];
  const relationshipMemories = relationship?.key_shared_memories ?? [];
  const activeIntents = lifeIntents?.active ?? [];
  const monologueEntries = internalMonologue?.entries ?? [];
  const lifePct = (value?: number | null) => Math.round((value ?? 0) * 100) / 100;
  const scorePct = (value?: number | null) => Math.round(value ?? 0) / 100;

  return (
    <div className="flex flex-col gap-4 text-xs text-[var(--elaina-text-main)]">
      <Panel
        title="Environmental OS / 环境感知"
        actions={
          <button
            type="button"
            onClick={() => onSetEnvironmentPermission(!environmentState?.permission_granted)}
            className={`px-3 py-1 rounded-lg text-[10.5px] font-semibold transition-colors border cursor-pointer ${
              environmentState?.permission_granted
                ? "bg-[#A13E4C]/08 border-[#A13E4C]/38 text-[#8E2F3D] hover:bg-[#A13E4C]/16"
                : "bg-[#38487E] border-[#2C3966] text-[#FBF7EE] hover:bg-[#2F3D6E]"
            }`}
          >
            {environmentState?.permission_granted ? "停用窗口感知" : "启用窗口感知"}
          </button>
        }
      >
        <div className="grid gap-4 xl:grid-cols-[0.95fr_1.05fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex flex-col gap-3 justify-between">
            <div>
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--elaina-border-glass)] pb-2">
                <div>
                  <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                    Presence State
                  </div>
                  <div className="mt-1 text-base font-black text-[var(--elaina-gold)] font-serif">
                    {(() => {
                      const presence = environmentState?.presence || "away";
                      return PRESENCE_CONFIG[presence]?.label || presence;
                    })()}
                  </div>
                </div>
                {(() => {
                  const presence = environmentState?.presence || "away";
                  return (
                    <div className={`flex items-center gap-1.5 px-2.5 py-0.5 rounded-full border text-[10px] font-bold ${PRESENCE_CONFIG[presence]?.color || ""}`}>
                      {PRESENCE_CONFIG[presence]?.pulse && (
                        <span className="relative flex h-2 w-2">
                          <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-current opacity-75"></span>
                          <span className="relative inline-flex rounded-full h-2 w-2 bg-current"></span>
                        </span>
                      )}
                      <span>{presence.toUpperCase()}</span>
                    </div>
                  );
                })()}
              </div>
              <p className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-muted)] font-serif">
                {(() => {
                  const presence = environmentState?.presence || "away";
                  return PRESENCE_CONFIG[presence]?.desc || "";
                })()}
              </p>
              <div className="mt-2 text-[10px] text-[var(--elaina-text-muted)] font-mono">
                最近活跃时间: {environmentState?.last_active_at ? new Date(environmentState.last_active_at).toLocaleString() : "暂无记录"}
              </div>
            </div>

            <div className="border-t border-[var(--elaina-border-glass)] pt-3">
              <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)] mb-2">
                前台窗口感知
              </div>
              {environmentState?.permission_granted ? (
                <div className="rounded-xl bg-[#F4ECE0]/82 border border-[#C5A265]/34 p-2.5 flex flex-col gap-1.5 mb-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[10px] text-[var(--elaina-text-muted)] font-serif">当前前台分类:</span>
                    <span className="px-2 py-0.5 rounded bg-[#38487E]/12 text-[#2B3766] font-bold text-[10px] font-mono">
                      {environmentState.screen_context || "Unknown"}
                    </span>
                  </div>
                  <div className="text-[10px] leading-relaxed text-[#4B3F36] font-serif">
                    {environmentState.screen_context === "Editor" && "💻 Elaina 识别您在开发/写作，她会尽量保持安静不打扰您的专注。"}
                    {environmentState.screen_context === "Game" && "🎮 Elaina 识别您在游戏；当前采用中性陪伴策略，不会自动生成游戏吐槽。"}
                    {environmentState.screen_context === "Browser" && "🌐 Elaina 识别您在浏览网页；当前采用标准交互策略。"}
                    {(environmentState.screen_context === "Other" || environmentState.screen_context === "Unknown" || !environmentState.screen_context) && "💼 混杂或日常办公前台，使用标准交互策略。"}
                  </div>
                </div>
              ) : (
                <div className="rounded-xl bg-[#A13E4C]/06 border border-[#A13E4C]/22 p-2.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)] mb-2 font-serif">
                  🔒 前台窗口标题收集权限未启用。Elaina 无法识别您的前台应用（仅在本地提取并自动分类，保障隐私安全）。
                </div>
              )}
              <div className="rounded-xl bg-[#F4ECE0]/72 border border-[#C5A265]/32 p-2.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                <div className="font-mono text-[#38487E] font-medium">
                  policy: {environmentState?.policy.support ?? "unknown"}
                  {environmentState?.policy.suppress_low_priority_interruptions ? " · suppressing low-priority interruptions" : " · neutral"}
                </div>
                <div className="mt-1">{environmentState?.policy.reason ?? "环境策略尚未加载。"}</div>
              </div>
            </div>
          </div>

          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex flex-col justify-between min-h-[220px]">
            <div>
              <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                Hourly Active Routine / 每日活跃模式图谱
              </div>
              <p className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)] font-serif">
                记录在每个小时内，您保持活跃的 tick 次数。用于自动习得您的日常作息 routine。
              </p>
            </div>
            
            <div className="mt-3 flex items-end justify-between h-28 border-b border-[#C5A265]/32 pb-1 gap-1 px-1">
              {Array.from({ length: 24 }).map((_, i) => {
                const ticks = environmentState?.activity_patterns.hourly_active_ticks?.[i] || 0;
                const activeTicks = environmentState?.activity_patterns.hourly_active_ticks || [];
                const maxTick = activeTicks.length > 0 ? Math.max(...activeTicks) : 1;
                const pct = maxTick > 0 ? (ticks / maxTick) * 100 : 0;
                return (
                  <div key={i} className="group relative flex-1 flex flex-col justify-end h-full items-center">
                    <div 
                      className={`w-full bg-gradient-to-t from-[#38487E] to-[#C5A265] rounded-t hover:brightness-110 transition-all duration-300 cursor-pointer`}
                      style={{ height: `${Math.max(pct, ticks > 0 ? 4 : 1)}%` }}
                    />
                    <div className="absolute bottom-full mb-1 hidden group-hover:block z-10 bg-[#2F2722] text-[9px] text-[#FBF7EE] px-1.5 py-0.5 rounded border border-[#C5A265]/45 whitespace-nowrap shadow-md font-mono">
                      {i}点: {ticks} ticks
                    </div>
                  </div>
                );
              })}
            </div>
            <div className="flex justify-between text-[9px] font-mono text-[var(--elaina-text-muted)] mt-1 px-1">
              <span>00:00</span>
              <span>06:00</span>
              <span>12:00</span>
              <span>18:00</span>
              <span>23:00</span>
            </div>
            <div className="mt-2 text-[9px] text-[var(--elaina-text-muted)] font-mono flex items-center justify-between border-t border-[var(--elaina-border-glass)] pt-2">
              <span>总观测点数: {environmentState?.activity_patterns.total_observed_ticks || 0}</span>
              <span>
                学习置信度: {Math.round((environmentState?.policy.learned_active_window?.confidence ?? 0) * 100)}%
              </span>
            </div>
            {environmentState?.policy.learned_active_window && (
              <div className="mt-2 grid grid-cols-3 gap-2">
                <MiniStat
                  label="Typical Hours"
                  value={`${environmentState.policy.learned_active_window.start_hour}:00-${environmentState.policy.learned_active_window.end_hour}:59`}
                />
                <MiniStat
                  label="Observed Days"
                  value={`${environmentState.policy.learned_active_window.observed_days}`}
                />
                <MiniStat
                  label="Session Estimate"
                  value={`${environmentState.policy.learned_active_window.estimated_session_minutes}m`}
                />
              </div>
            )}
          </div>
        </div>
      </Panel>

      <Panel
        title="生命状态"
        actions={
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onForceLifeTick}
              className="rounded-lg bg-[#F4ECE0] hover:bg-[#EAE0CE] border border-[#C5A265]/48 px-2.5 py-1 text-[10px] font-semibold text-[#38487E] cursor-pointer transition-colors"
            >
              推进心智周期
            </button>
            {developerMode && (
              <button
                type="button"
                onClick={onResetLifeState}
                className="rounded-lg bg-[#A13E4C]/08 hover:bg-[#A13E4C]/16 border border-[#A13E4C]/38 px-2.5 py-1 text-[10px] font-semibold text-[#8E2F3D] cursor-pointer transition-colors"
              >
                重置生命状态
              </button>
            )}
            <span className={`rounded-full border px-2 py-0.5 text-[9.5px] font-semibold ${statusTone(Boolean(lifeState?.energy.can_be_proactive))}`}>
              {lifeState?.energy.can_be_proactive ? "精力充沛" : "需要休息"}
            </span>
          </div>
        }
      >
        <div className="grid gap-4 xl:grid-cols-[0.9fr_1.1fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--elaina-border-glass)] pb-2">
              <div>
                <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                  Emotion & Drive
                </div>
                <div className="mt-1 text-lg font-black text-[var(--elaina-gold)]">
                  {lifeState?.emotion.mood ?? "unknown"} / {lifeState?.needs.dominant ?? "unknown"}
                </div>
              </div>
            </div>
            <div className="mt-2 font-mono text-[10px] text-[var(--elaina-text-muted)]">
              rhythm: {lifeState?.time.rhythm?.id ?? "unknown"} · ticks {lifeState?.tick_count ?? 0}
            </div>
            
            <div className="mt-4 grid grid-cols-2 gap-x-4 gap-y-3">
              <ProgressBar label="好奇心" percentage={lifePct(lifeState?.needs.curiosity)} color="bg-[#DFC086]" />
              <ProgressBar label="倾诉欲" percentage={lifePct(lifeState?.needs.expression)} color="bg-[#B47A96]" />
              <ProgressBar label="亲近感" percentage={lifePct(lifeState?.needs.connection)} color="bg-[#C4A265]" />
              <ProgressBar label="休整需求" percentage={lifePct(lifeState?.needs.rest)} color="bg-[#6F78B8]" />
              <div className="col-span-2 border-t border-[#C4A265]/16 pt-3 mt-1" />
              <ProgressBar label="心境效价" percentage={lifePct((lifeState?.emotion.valence ?? 0) / 2 + 0.5)} color="bg-[#9E8AC9]" />
              <ProgressBar label="情绪唤醒" percentage={lifePct(lifeState?.emotion.arousal)} color="bg-[#C28191]" />
              <ProgressBar label={`魔力精力 (${lifeState?.energy.label ?? ""})`} percentage={lifePct(lifeState?.energy.level)} color="bg-[#E4C284]" />
              <ProgressBar label="主动权重" percentage={lifePct(lifeState?.time.rhythm?.proactive_weight)} color="bg-[#7CC2F0]" />
            </div>
          </div>

          <div className="grid gap-3">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-bold text-[#7A5E38]">表达建议</span>
                <span className="font-mono text-[10px] text-[#38487E]">
                  {lifeState?.expression.expression_id ?? "idle"} · {lifeState?.expression.motion_group ?? "mood_normal"}
                </span>
              </div>
              <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">
                voice: {lifeState?.expression.voice_tone ?? "balanced"}
              </div>
              <div className="mt-1 text-[10px] leading-relaxed text-[#38487E]">
                rhythm: {lifeState?.time.rhythm?.label ?? "not loaded"} · greeting: {lifeState?.time.rhythm?.greeting_style ?? "unknown"}
              </div>
              <div className="mt-2 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                {lifeState?.expression.dialogue_style ?? "no dialogue style advice loaded"}
              </div>
            </div>
            
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">时间与记忆痕迹</div>
              <div className="mt-2 grid grid-cols-2 gap-2">
                <MiniStat label="Time Phase" value={lifeState?.time.phase ?? "unknown"} />
                <MiniStat label="Season" value={lifeState?.time.season ?? "unknown"} />
                <MiniStat label="Local Hour" value={`${lifeState?.time.local_hour ?? "--"}`} />
                <MiniStat label="Days Away" value={`${lifeState?.time.days_since_last_interaction ?? 0}`} />
              </div>
            </div>
          </div>
        </div>
      </Panel>

      <Panel title="Relationship OS / 关系状态">
        <div className="grid gap-4 xl:grid-cols-[0.85fr_1.15fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                  Phase & Trust
                </div>
                <div className="mt-1 text-lg font-black text-[var(--elaina-gold)]">
                  {relationship?.phase ?? "unknown"}
                </div>
              </div>
            </div>
            <div className="mt-4 grid grid-cols-1 gap-3">
              <ProgressBar label="Intimacy" percentage={scorePct(relationship?.intimacy)} color="bg-pink-500" />
              <ProgressBar label="Trust" percentage={scorePct(relationship?.trust)} color="bg-blue-400" />
              <ProgressBar label="Warmth" percentage={lifePct(relationship?.behavior.warmth)} color="bg-amber-500" />
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Shared" value={`${relationship?.shared_experience_count ?? 0}`} />
              <MiniStat label="Streak" value={`${relationship?.interaction_streak_days ?? 0}d`} />
            </div>
          </div>

          <div className="grid gap-3">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="mb-2 text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                Milestones
              </div>
              <div className="grid max-h-32 gap-2 overflow-auto">
                {relationshipMilestones.slice(-5).reverse().map((milestone) => (
                  <div key={milestone.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-black text-[var(--elaina-gold)]">{milestone.title}</span>
                      <span className="font-mono text-[10px] text-[var(--elaina-text-muted)]">{milestone.kind}</span>
                    </div>
                    <div className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                      {milestone.description}
                    </div>
                  </div>
                ))}
                {relationshipMilestones.length === 0 && <EmptyLine text="暂无 relationship_milestone。" />}
              </div>
            </div>
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="mb-2 text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                Key Shared Memories
              </div>
              <div className="grid max-h-32 gap-2 overflow-auto">
                {relationshipMemories.slice(-4).reverse().map((memory) => (
                  <div key={memory.key} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                    <div className="font-mono text-[10px] text-[#38487E]">{memory.key}</div>
                    <div className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                      {memory.summary}
                    </div>
                  </div>
                ))}
                {relationshipMemories.length === 0 && <EmptyLine text="暂无共享记忆锚点。" />}
              </div>
            </div>
          </div>
        </div>
      </Panel>
      
      {developerMode && (
        <Panel title="Life Intents / Internal Monologue">
          <div className="grid gap-4 xl:grid-cols-2">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                Life Intents ({activeIntents.length})
              </div>
              <div className="grid max-h-44 mt-2 gap-2 overflow-auto">
                {activeIntents.map((intent) => (
                  <div key={intent.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-black text-[var(--elaina-gold)]">{intent.kind}</span>
                      <span className="font-mono text-[10px] text-[#38487E]">
                        {intent.status} · p{intent.priority}
                      </span>
                    </div>
                    <div className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                      {intent.source_state.reason}
                    </div>
                  </div>
                ))}
                {activeIntents.length === 0 && <EmptyLine text="暂无 active life_intent。" />}
              </div>
            </div>
            
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                Internal Monologue / Private Thought Stream ({monologueEntries.length})
              </div>
              <div className="grid max-h-44 mt-2 gap-2 overflow-auto">
                {monologueEntries.map((entry) => (
                  <div key={entry.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-black text-[var(--elaina-gold)]">{entry.kind}</span>
                    </div>
                    <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-main)]">
                      {entry.thought}
                    </div>
                  </div>
                ))}
                {monologueEntries.length === 0 && <EmptyLine text="暂无 internal_monologue。" />}
              </div>
            </div>
          </div>
        </Panel>
      )}

      <Panel title="Life Story / 生命叙事">
        <div className="grid gap-4 xl:grid-cols-[1.15fr_0.85fr]">
          <div className="flex flex-col gap-3">
            {/* Self-Reflection Summary Section */}
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                Self-Reflection Summary / 每日心境反思
              </div>
              <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-main)] italic">
                {lifeNarrative?.reflection_summary ? (
                  `“ ${lifeNarrative.reflection_summary} ”`
                ) : (
                  "今日尚未进行深度反思总结。"
                )}
              </div>
            </div>

            {/* Growth Markers Section */}
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex-1 flex flex-col min-h-[220px]">
              <div className="mb-2 text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">
                旅途蜕变印记
              </div>
              <div className="grid gap-2 overflow-y-auto max-h-[300px] flex-1 pr-1">
                {lifeNarrative?.growth_markers && lifeNarrative.growth_markers.length > 0 ? (
                  lifeNarrative.growth_markers.map((marker) => (
                    <div key={marker.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[#F4ECE0]/72 p-3 flex items-start gap-3 transition-all hover:bg-[#EFE7D6]">
                      <span className="text-[#B08A4E] text-xs mt-0.5">✦</span>
                      <div className="flex-1">
                        <div className="text-[11px] leading-relaxed text-[var(--elaina-text-main)]">
                          {marker.text}
                        </div>
                        <div className="mt-1 font-mono text-[9px] text-[var(--elaina-text-muted)]">
                          印刻于 {marker.created_at}
                        </div>
                      </div>
                    </div>
                  ))
                ) : (
                  <EmptyLine text="尚未留存任何成长印记。在与 Elaina 共同经历更多故事后，这里会被填满。" />
                )}
              </div>
            </div>
          </div>

          {/* Diary Timeline Section */}
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex flex-col min-h-[340px]">
            <div className="mb-2 text-[10px] font-bold uppercase tracking-[0.16em] text-[var(--elaina-text-muted)] flex items-center justify-between">
              <span>Diary Timeline / 独白手札</span>
            </div>
            <div className="grid gap-2 overflow-y-auto max-h-[360px] flex-1 pr-1">
              {lifeNarrative?.diaries && lifeNarrative.diaries.length > 0 ? (
                lifeNarrative.diaries.map((diary) => {
                  const datePart = diary.path.split("/").pop()?.replace(/\.(?:md|html)$/i, "") ?? diary.title;
                  return (
                    <button
                      key={diary.path}
                      onClick={() => setSelectedDiaryPath(diary.path)}
                      className="w-full text-left rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 hover:bg-[var(--elaina-primary)]/10 hover:border-[var(--elaina-primary)]/40 transition-all flex flex-col gap-1 group cursor-pointer"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-black text-[#7A5E38] group-hover:text-[#2B3766] transition-colors">
                          {diary.title || "手札"}
                        </span>
                        <span className="font-mono text-[10px] text-[#38487E]">
                          {datePart}
                        </span>
                      </div>
                      <div className="mt-0.5 text-[9px] text-[var(--elaina-text-muted)] flex items-center justify-between">
                        <span>{compactPath(diary.path)}</span>
                        <span>{diary.modified ? new Date(diary.modified).toLocaleTimeString() : ""}</span>
                      </div>
                    </button>
                  );
                })
              ) : (
                <EmptyLine text="日记本空空如也。等 Elaina 经历一天的活动，在夜幕降临时（默认 21:00）便会执笔书写。" />
              )}
            </div>
          </div>
        </div>
      </Panel>
      
      {/* Diary Reader Modal Overlay */}
      {selectedDiaryPath && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#2C241E]/45 p-4 animate-fadeIn">
          <div className="parchment-page relative w-full max-w-2xl max-h-[85vh] rounded-3xl border border-[#C5A265]/60 p-6 shadow-[0_24px_60px_rgba(52,38,24,0.28)] flex flex-col gap-4">
            <div className="flex items-center justify-between border-b border-[#C5A265]/30 pb-3">
              <div>
                <h3 style={{ fontFamily: "var(--font-display)" }} className="text-lg font-bold text-[#2F2722]">
                  {selectedDiaryPath.split("/").pop()?.replace(/\.(?:md|html)$/i, "") ?? "日记手札"}
                </h3>
                <p className="mt-0.5 text-[10px] font-mono text-[#7D6E5F]">
                  {compactPath(selectedDiaryPath)}
                </p>
              </div>
              <button
                onClick={() => setSelectedDiaryPath(null)}
                className="text-[#7D6E5F] hover:text-[#2F2722] transition-colors text-2xl px-2 cursor-pointer"
              >
                ×
              </button>
            </div>

            <div className="flex-1 min-h-0 overflow-y-auto pr-1">
              {diaryLoading ? (
                <div className="h-64 flex flex-col items-center justify-center gap-3">
                  <div className="w-8 h-8 rounded-full border-4 border-[#38487E] border-t-transparent animate-spin" />
                  <span className="text-xs text-[#7D6E5F]">正以秘术载入手札...</span>
                </div>
              ) : (
                <div className="text-sm leading-relaxed text-[#2F2722] whitespace-pre-wrap font-serif selection:bg-[#38487E] selection:text-[#FBF7EE] p-2">
                  {diaryContent}
                </div>
              )}
            </div>

            <div className="border-t border-[#C5A265]/30 pt-3 flex justify-end">
              <button
                onClick={() => setSelectedDiaryPath(null)}
                className="px-5 py-1.5 text-xs font-semibold text-[#FBF7EE] bg-[#38487E] hover:bg-[#2F3D6E] border border-[#2C3966] rounded-xl transition-all cursor-pointer"
              >
                收起手札
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
