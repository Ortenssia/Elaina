import { useState, useEffect } from "react";
import type { SettingsTab } from "../../Service/settingsTypes";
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

interface SettingsTabLifeEngineProps {
  settingsTab: SettingsTab;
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

export const SettingsTabLifeEngine = ({
  settingsTab,
  developerMode,
  environmentState,
  lifeState,
  lifeIntents,
  internalMonologue,
  lifeNarrative,
  onSetEnvironmentPermission,
  onForceLifeTick,
  onResetLifeState,
}: SettingsTabLifeEngineProps) => {
  const [selectedDiaryPath, setSelectedDiaryPath] = useState<string | null>(null);
  const [diaryContent, setDiaryContent] = useState<string | null>(null);
  const [diaryLoading, setDiaryLoading] = useState(false);

  useEffect(() => {
    if (!selectedDiaryPath) {
      setDiaryContent(null);
      return;
    }
    setDiaryLoading(true);
    commandBus.readWorldArtifact(selectedDiaryPath)
      .then((res) => {
        const art = res.artifacts?.find((a) => a.path === selectedDiaryPath);
        setDiaryContent(art ? art.content : "无法读取日记内容。");
      })
      .catch((err) => {
        setDiaryContent(`加载失败: ${err}`);
      })
      .finally(() => {
        setDiaryLoading(false);
      });
  }, [selectedDiaryPath]);

  if (settingsTab !== "life") return null;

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
            onClick={() => onSetEnvironmentPermission(!environmentState?.permission_granted)}
            className={`px-3 py-1.5 rounded-lg text-[10px] font-black transition-all border cursor-pointer ${
              environmentState?.permission_granted
                ? "bg-rose-500/10 border-rose-500/30 text-rose-300 hover:bg-rose-500/20"
                : "bg-emerald-500/15 border-emerald-500/35 text-emerald-300 hover:bg-emerald-500/25"
            }`}
          >
            {environmentState?.permission_granted ? "禁用窗口嗅探" : "启用窗口嗅探"}
          </button>
        }
      >
        <div className="grid gap-4 xl:grid-cols-[0.95fr_1.05fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex flex-col gap-3 justify-between">
            <div>
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/5 pb-2">
                <div>
                  <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                    Presence State
                  </div>
                  <div className="mt-1 text-base font-black text-[var(--elaina-gold)] font-serif">
                    {(() => {
                      const presence = environmentState?.presence || "away";
                      const presenceConfig: Record<string, { label: string, color: string, desc: string, pulse: boolean }> = {
                        active: { label: "活跃 / Active", color: "text-violet-400 border-violet-400/35 bg-violet-950/20", desc: "检测到近期用户输入，正处于专注互动状态。", pulse: true },
                        passive: { label: "消极 / Passive", color: "text-amber-400 border-amber-400/35 bg-amber-950/20", desc: "屏幕点亮但无输入。可能在阅读、看视频或短暂离开。", pulse: false },
                        away: { label: "暂离 / Away", color: "text-zinc-400 border-zinc-500/30 bg-zinc-900/10", desc: "无输入时间已达5分钟，判定用户目前已离开电脑前。", pulse: false },
                        returning: { label: "返回中 / Returning", color: "text-emerald-400 border-emerald-400/35 bg-emerald-950/20", desc: "刚从暂离状态恢复输入，正在重新连接交互。", pulse: true },
                      };
                      return presenceConfig[presence]?.label || presence;
                    })()}
                  </div>
                </div>
                {(() => {
                  const presence = environmentState?.presence || "away";
                  const presenceConfig: Record<string, { label: string, color: string, desc: string, pulse: boolean }> = {
                    active: { label: "活跃 / Active", color: "text-violet-400 border-violet-400/35 bg-violet-950/20", desc: "检测到近期用户输入，正处于专注互动状态。", pulse: true },
                    passive: { label: "消极 / Passive", color: "text-amber-400 border-amber-400/35 bg-amber-950/20", desc: "屏幕点亮但无输入。可能在阅读、看视频或短暂离开。", pulse: false },
                    away: { label: "暂离 / Away", color: "text-zinc-400 border-zinc-500/30 bg-zinc-900/10", desc: "无输入时间已达5分钟，判定用户目前已离开电脑前。", pulse: false },
                    returning: { label: "返回中 / Returning", color: "text-emerald-400 border-emerald-400/35 bg-emerald-950/20", desc: "刚从暂离状态恢复输入，正在重新连接交互。", pulse: true },
                  };
                  return (
                    <div className={`flex items-center gap-1.5 px-2.5 py-0.5 rounded-full border text-[10px] font-black ${presenceConfig[presence]?.color || ""}`}>
                      {presenceConfig[presence]?.pulse && (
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
                  const presenceConfig: Record<string, { label: string, color: string, desc: string, pulse: boolean }> = {
                    active: { label: "活跃 / Active", color: "text-violet-400 border-violet-400/35 bg-violet-950/20", desc: "检测到近期用户输入，正处于专注互动状态。", pulse: true },
                    passive: { label: "消极 / Passive", color: "text-amber-400 border-amber-400/35 bg-amber-950/20", desc: "屏幕点亮但无输入。可能在阅读、看视频或短暂离开。", pulse: false },
                    away: { label: "暂离 / Away", color: "text-zinc-400 border-zinc-500/30 bg-zinc-900/10", desc: "无输入时间已达5分钟，判定用户目前已离开电脑前。", pulse: false },
                    returning: { label: "返回中 / Returning", color: "text-emerald-400 border-emerald-400/35 bg-emerald-950/20", desc: "刚从暂离状态恢复输入，正在重新连接交互。", pulse: true },
                  };
                  return presenceConfig[presence]?.desc || "";
                })()}
              </p>
              <div className="mt-2 text-[10px] text-[var(--elaina-text-muted)] font-mono">
                最近活跃时间: {environmentState?.last_active_at ? new Date(environmentState.last_active_at).toLocaleString() : "暂无记录"}
              </div>
            </div>

            <div className="border-t border-white/5 pt-3">
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)] mb-2">
                Foreground App Sensing / 前台窗口感知
              </div>
              {environmentState?.permission_granted ? (
                <div className="rounded-xl bg-black/20 border border-[var(--elaina-border-glass)] p-2.5 flex flex-col gap-1.5 mb-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[10px] text-[var(--elaina-text-muted)] font-serif">当前前台分类:</span>
                    <span className="px-2 py-0.5 rounded bg-[var(--elaina-primary)]/20 text-[var(--elaina-gold)] font-bold text-[10px] font-mono">
                      {environmentState.screen_context || "Unknown"}
                    </span>
                  </div>
                  <div className="text-[10px] leading-relaxed text-slate-300 font-serif">
                    {environmentState.screen_context === "Editor" && "💻 Elaina 识别您在开发/写作，她会尽量保持安静不打扰您的专注。"}
                    {environmentState.screen_context === "Game" && "🎮 Elaina 识别您在游戏，她会在您游戏时默默陪伴，并触发趣味吐槽。"}
                    {environmentState.screen_context === "Browser" && "🌐 Elaina 识别您在浏览网页，她会乐于同您闲聊和互动。"}
                    {(environmentState.screen_context === "Other" || environmentState.screen_context === "Unknown" || !environmentState.screen_context) && "💼 混杂或日常办公前台，使用标准交互策略。"}
                  </div>
                </div>
              ) : (
                <div className="rounded-xl bg-rose-950/10 border border-rose-500/10 p-2.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)] mb-2 font-serif">
                  🔒 前台窗口标题收集权限未启用。Elaina 无法识别您的前台应用（仅在本地提取并自动分类，保障隐私安全）。
                </div>
              )}
            </div>
          </div>

          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex flex-col justify-between min-h-[220px]">
            <div>
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Hourly Active Routine / 每日活跃模式图谱
              </div>
              <p className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)] font-serif">
                记录在每个小时内，您保持活跃的 tick 次数。用于自动习得您的日常作息 routine。
              </p>
            </div>
            
            <div className="mt-3 flex items-end justify-between h-28 border-b border-white/10 pb-1 gap-1 px-1">
              {Array.from({ length: 24 }).map((_, i) => {
                const ticks = environmentState?.activity_patterns.hourly_active_ticks?.[i] || 0;
                const activeTicks = environmentState?.activity_patterns.hourly_active_ticks || [];
                const maxTick = activeTicks.length > 0 ? Math.max(...activeTicks) : 1;
                const pct = maxTick > 0 ? (ticks / maxTick) * 100 : 0;
                return (
                  <div key={i} className="group relative flex-1 flex flex-col justify-end h-full items-center">
                    <div 
                      className={`w-full bg-gradient-to-t from-[var(--elaina-primary)] to-[var(--elaina-gold)] rounded-t hover:brightness-125 transition-all duration-300 cursor-pointer ${ticks > 0 ? "shadow-[0_0_8px_rgba(248,216,122,0.15)]" : ""}`}
                      style={{ height: `${Math.max(pct, ticks > 0 ? 4 : 1)}%` }}
                    />
                    <div className="absolute bottom-full mb-1 hidden group-hover:block z-10 bg-slate-950/95 text-[9px] text-[var(--elaina-gold)] px-1.5 py-0.5 rounded border border-[var(--elaina-border-glass)] whitespace-nowrap shadow-xl font-mono">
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
            <div className="mt-2 text-[9px] text-[var(--elaina-text-muted)] font-mono flex items-center justify-between border-t border-white/5 pt-2">
              <span>总观测点数: {environmentState?.activity_patterns.total_observed_ticks || 0}</span>
              <span>学习强度: {environmentState?.activity_patterns.total_observed_ticks ? "已建立心智模型" : "开始学习作息"}</span>
            </div>
          </div>
        </div>
      </Panel>

      <Panel
        title="Life OS"
        actions={
          <div className="flex items-center gap-2">
            <button
              onClick={onForceLifeTick}
              className="rounded bg-violet-600/30 hover:bg-violet-600/50 border border-violet-500/30 px-2 py-1 text-[9px] font-black text-violet-200 cursor-pointer"
            >
              ⚡ 强制Tick
            </button>
            {developerMode && (
              <button
                onClick={onResetLifeState}
                className="rounded bg-rose-600/20 hover:bg-rose-600/40 border border-rose-500/25 px-2 py-1 text-[9px] font-black text-rose-200 cursor-pointer"
              >
                🔄 重置生命
              </button>
            )}
            <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(lifeState?.energy.can_be_proactive))}`}>
              {lifeState?.energy.can_be_proactive ? "PROACTIVE OK" : "LOW ENERGY"}
            </span>
          </div>
        }
      >
        <div className="grid gap-4 xl:grid-cols-[0.9fr_1.1fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/5 pb-2">
              <div>
                <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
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
              <ProgressBar label="Curiosity" percentage={lifePct(lifeState?.needs.curiosity)} color="bg-emerald-400" />
              <ProgressBar label="Expression" percentage={lifePct(lifeState?.needs.expression)} color="bg-pink-400" />
              <ProgressBar label="Connection" percentage={lifePct(lifeState?.needs.connection)} color="bg-amber-400" />
              <ProgressBar label="Rest" percentage={lifePct(lifeState?.needs.rest)} color="bg-blue-400" />
              <div className="col-span-2 border-t border-white/5 pt-3 mt-1" />
              <ProgressBar label="Valence" percentage={lifePct((lifeState?.emotion.valence ?? 0) / 2 + 0.5)} color="bg-purple-400" />
              <ProgressBar label="Arousal" percentage={lifePct(lifeState?.emotion.arousal)} color="bg-rose-400" />
              <ProgressBar label={`Energy (${lifeState?.energy.label ?? ""})`} percentage={lifePct(lifeState?.energy.level)} color="bg-yellow-400" />
              <ProgressBar label="Proactive" percentage={lifePct(lifeState?.time.rhythm?.proactive_weight)} color="bg-cyan-400" />
            </div>
          </div>

          <div className="grid gap-3">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-black text-[var(--elaina-gold)]">Expression Advice</span>
                <span className="font-mono text-[10px] text-sky-300">
                  {lifeState?.expression.expression_id ?? "idle"} · {lifeState?.expression.motion_group ?? "mood_normal"}
                </span>
              </div>
              <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">
                voice: {lifeState?.expression.voice_tone ?? "balanced"}
              </div>
              <div className="mt-1 text-[10px] leading-relaxed text-sky-300">
                rhythm: {lifeState?.time.rhythm?.label ?? "not loaded"} · greeting: {lifeState?.time.rhythm?.greeting_style ?? "unknown"}
              </div>
              <div className="mt-2 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                {lifeState?.expression.dialogue_style ?? "no dialogue style advice loaded"}
              </div>
            </div>
            
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">Time & Memory Trace</div>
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

      <Panel title="Relationship OS">
        <div className="grid gap-4 xl:grid-cols-[0.85fr_1.15fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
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
              <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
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
              <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Key Shared Memories
              </div>
              <div className="grid max-h-32 gap-2 overflow-auto">
                {relationshipMemories.slice(-4).reverse().map((memory) => (
                  <div key={memory.key} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                    <div className="font-mono text-[10px] text-sky-300">{memory.key}</div>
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
        <Panel title="Developer Tools: Life Intents & Monologue">
          <div className="grid gap-4 xl:grid-cols-2">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Active Intents ({activeIntents.length})
              </div>
              <div className="grid max-h-44 mt-2 gap-2 overflow-auto">
                {activeIntents.map((intent) => (
                  <div key={intent.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-black text-[var(--elaina-gold)]">{intent.kind}</span>
                      <span className="font-mono text-[10px] text-sky-300">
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
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Private Thought Stream / Internal Monologue ({monologueEntries.length})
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
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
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
              <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Growth Markers / 旅途蜕变印记
              </div>
              <div className="grid gap-2 overflow-y-auto max-h-[300px] flex-1 pr-1">
                {lifeNarrative?.growth_markers && lifeNarrative.growth_markers.length > 0 ? (
                  lifeNarrative.growth_markers.map((marker) => (
                    <div key={marker.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 flex items-start gap-3 transition-all hover:bg-white/[0.02]">
                      <span className="text-amber-400 text-xs mt-0.5">✦</span>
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
            <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)] flex items-center justify-between">
              <span>Diary Timeline / 独白手札</span>
            </div>
            <div className="grid gap-2 overflow-y-auto max-h-[360px] flex-1 pr-1">
              {lifeNarrative?.diaries && lifeNarrative.diaries.length > 0 ? (
                lifeNarrative.diaries.map((diary) => {
                  const datePart = diary.path.split("/").pop()?.replace(".md", "") ?? diary.title;
                  return (
                    <button
                      key={diary.path}
                      onClick={() => setSelectedDiaryPath(diary.path)}
                      className="w-full text-left rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 hover:bg-[var(--elaina-primary)]/10 hover:border-[var(--elaina-primary)]/40 transition-all flex flex-col gap-1 group cursor-pointer"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-black text-[var(--elaina-gold)] group-hover:text-white transition-colors">
                          {diary.title || "手札"}
                        </span>
                        <span className="font-mono text-[10px] text-sky-300">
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
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm animate-fadeIn">
          <div className="relative w-full max-w-2xl max-h-[85vh] rounded-3xl border border-[var(--elaina-border-glass)] bg-[linear-gradient(135deg,rgba(15,10,25,0.96),rgba(30,18,45,0.92))] p-6 shadow-[0_24px_64px_rgba(0,0,0,0.8)] backdrop-blur-2xl flex flex-col gap-4">
            <div className="flex items-center justify-between border-b border-white/10 pb-3">
              <div>
                <h3 className="text-lg font-black text-[var(--elaina-gold)]">
                  {selectedDiaryPath.split("/").pop()?.replace(".md", "") ?? "日记手札"}
                </h3>
                <p className="mt-0.5 text-[10px] font-mono text-[var(--elaina-text-muted)]">
                  {compactPath(selectedDiaryPath)}
                </p>
              </div>
              <button
                onClick={() => setSelectedDiaryPath(null)}
                className="text-[var(--elaina-text-muted)] hover:text-white transition-colors text-2xl px-2 cursor-pointer"
              >
                ×
              </button>
            </div>

            <div className="flex-1 min-h-0 overflow-y-auto pr-1">
              {diaryLoading ? (
                <div className="h-64 flex flex-col items-center justify-center gap-3">
                  <div className="w-8 h-8 rounded-full border-4 border-[var(--elaina-gold)] border-t-transparent animate-spin" />
                  <span className="text-xs text-[var(--elaina-text-muted)]">正以秘术载入手札...</span>
                </div>
              ) : (
                <div className="text-sm leading-relaxed text-slate-100 whitespace-pre-wrap font-serif selection:bg-[var(--elaina-primary)] selection:text-white p-2">
                  {diaryContent}
                </div>
              )}
            </div>

            <div className="border-t border-white/10 pt-3 flex justify-end">
              <button
                onClick={() => setSelectedDiaryPath(null)}
                className="px-5 py-1.5 text-xs font-bold text-white bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:opacity-90 rounded-xl transition-all shadow-[0_4px_12px_rgba(124,92,191,0.4)] cursor-pointer"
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
