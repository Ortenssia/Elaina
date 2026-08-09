import type {
  CompanionConfig,
  ProactiveTopicResearchMode,
  RuntimeConfig,
} from "../../Service/tts";
import type { ProactiveVisualRoastGrantState } from "../../Service/commandBus";
import { commandBus, type RpSessionState } from "../../Service/commandBus";
import { DEFAULT_ROLEPLAY_SESSION_ID } from "../../Service/roleplaySession";
import { useEffect, useState } from "react";

interface SettingsTabCompanionProps {
  runtimeConfig: RuntimeConfig | null;
  onUpdateCompanion: (patch: Partial<CompanionConfig>) => void;
  onUpdateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
  /** Active scoped visual-roast grant state (single source of truth). */
  visualRoastGrant: ProactiveVisualRoastGrantState | null;
  onToggleVisualRoastGrant: (enabled: boolean) => void;
  onUpdateProactiveTopicResearch: (mode: ProactiveTopicResearchMode) => void;
}

export const SettingsTabCompanion = ({
  runtimeConfig,
  onUpdateCompanion,
  onUpdateRoast,
  visualRoastGrant,
  onToggleVisualRoastGrant,
  onUpdateProactiveTopicResearch,
}: SettingsTabCompanionProps) => {
  const [rpSession, setRpSession] = useState<RpSessionState | null>(null);
  const [rpMessage, setRpMessage] = useState("");
  const sessionId = DEFAULT_ROLEPLAY_SESSION_ID;

  useEffect(() => {
    if (!runtimeConfig) return;
    let active = true;
    void commandBus.getRpSession(sessionId)
      .then((session) => { if (active) setRpSession(session); })
      .catch((error) => { if (active) setRpMessage(`RP 状态读取失败：${String(error)}`); });
    return () => { active = false; };
  }, [runtimeConfig, sessionId]);

  if (!runtimeConfig) return null;

  const proactiveEnabled = runtimeConfig.companion.proactive_companion ?? false;
  const visualRoastGranted = visualRoastGrant?.granted ?? false;
  const researchMode: ProactiveTopicResearchMode =
    runtimeConfig.companion.proactive_topic_research?.mode ?? "off";
  const rp = runtimeConfig.companion.rp ?? {
    director: {
      pace: "natural" as const,
      initiative: "natural" as const,
      narration: "light" as const,
      perspective: "second_person" as const,
      allowUserActions: false,
    },
    maxBeats: 4,
    worldBookMaxEntries: 6,
    worldBookMaxChars: 1800,
    styleExampleMax: 2,
    speechLookahead: 2,
    prewarmTts: true,
    dialogueQueueCapacity: 4,
    cardImportEnabled: true,
  };

  return (
    <div className="flex flex-col gap-3.5 text-xs">
      <div className="flex items-center gap-2 text-[var(--elaina-primary-light)] mb-2 border-b border-[var(--elaina-border-glass)] pb-2">
        <span className="text-xl">★</span>
        <h2 className="font-bold font-serif text-lg">伴侣互动</h2>
      </div>

      <div className="text-sm text-[var(--elaina-text-muted)] mb-4 bg-white/[0.02] backdrop-blur-md p-4 rounded-2xl border border-[var(--elaina-border-glass)] shadow-[inset_0_1px_1px_rgba(255,255,255,0.05)] leading-relaxed">
        在此配置 Elaina 的主动陪伴行为。启用后，她不再局限于“一问一答”，而是会像活生生的旅伴一样，在空闲时主动感知你的状态，并不时抛出话题、关心或吐槽。
      </div>

      <div className="flex flex-col gap-3 rounded-2xl border border-[var(--elaina-border-glass)] bg-white/[0.02] p-4">
        <div className="font-bold text-[var(--elaina-text-main)]">角色扮演叙事策略</div>
        <p className="text-[var(--elaina-text-muted)]">
          演绎篇章使用逐句 beat 与即时语音；这里调整整段旅程的演出风格与预算，不再给每条消息分配输入身份。
        </p>
        <div className="grid grid-cols-2 gap-3">
          <label className="flex flex-col gap-1">
            <span className="text-[var(--elaina-text-muted)]">主动性</span>
            <select
              value={rp.director.initiative}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, director: { ...rp.director, initiative: event.target.value as "restrained" | "natural" | "active" } } })}
              className="rounded-lg border border-white/10 bg-black/40 px-3 py-2"
            >
              <option value="restrained">克制</option>
              <option value="natural">自然</option>
              <option value="active">主动推进</option>
            </select>
          </label>
          <label className="flex flex-col gap-1">
            <span className="text-[var(--elaina-text-muted)]">节奏</span>
            <select
              value={rp.director.pace}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, director: { ...rp.director, pace: event.target.value as "slow" | "natural" | "fast" } } })}
              className="rounded-lg border border-white/10 bg-black/40 px-3 py-2"
            >
              <option value="slow">慢节奏</option>
              <option value="natural">自然</option>
              <option value="fast">快速推进</option>
            </select>
          </label>
          <label className="flex flex-col gap-1">
            <span className="text-[var(--elaina-text-muted)]">叙述密度</span>
            <select
              value={rp.director.narration}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, director: { ...rp.director, narration: event.target.value as "dialogue_only" | "light" | "novel" } } })}
              className="rounded-lg border border-white/10 bg-black/40 px-3 py-2"
            >
              <option value="dialogue_only">只说话</option>
              <option value="light">轻叙述</option>
              <option value="novel">小说感</option>
            </select>
          </label>
          <label className="flex flex-col gap-1">
            <span className="text-[var(--elaina-text-muted)]">每轮最大 beat</span>
            <input
              type="number"
              min={1}
              max={8}
              value={rp.maxBeats}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, maxBeats: Number(event.target.value) } })}
              className="rounded-lg border border-white/10 bg-black/40 px-3 py-2"
            />
          </label>
          <label className="flex flex-col gap-1">
            <span className="text-[var(--elaina-text-muted)]">叙述视角</span>
            <select
              value={rp.director.perspective}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, director: { ...rp.director, perspective: event.target.value as "first_person" | "second_person" | "third_person" } } })}
              className="rounded-lg border border-white/10 bg-black/40 px-3 py-2"
            >
              <option value="first_person">第一人称</option>
              <option value="second_person">第二人称</option>
              <option value="third_person">第三人称</option>
            </select>
          </label>
          <label className="flex flex-col gap-1">
            <span className="text-[var(--elaina-text-muted)]">语音预合成句数</span>
            <input
              type="number"
              min={1}
              max={3}
              value={rp.speechLookahead}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, speechLookahead: Number(event.target.value) } })}
              className="rounded-lg border border-white/10 bg-black/40 px-3 py-2"
            />
          </label>
          <label className="flex flex-col gap-1">
            <span className="text-[var(--elaina-text-muted)]">等待队列上限</span>
            <input
              type="number"
              min={1}
              max={16}
              value={rp.dialogueQueueCapacity}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, dialogueQueueCapacity: Number(event.target.value) } })}
              className="rounded-lg border border-white/10 bg-black/40 px-3 py-2"
            />
          </label>
        </div>
        <div className="grid gap-2 md:grid-cols-2">
          <label className="flex items-center justify-between gap-2 rounded-lg border border-white/10 bg-black/20 px-3 py-2">
            <span>允许代写用户动作</span>
            <input
              type="checkbox"
              checked={rp.director.allowUserActions}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, director: { ...rp.director, allowUserActions: event.target.checked } } })}
            />
          </label>
          <label className="flex items-center justify-between gap-2 rounded-lg border border-white/10 bg-black/20 px-3 py-2">
            <span>启动时预热语音</span>
            <input
              type="checkbox"
              checked={rp.prewarmTts}
              onChange={(event) => onUpdateCompanion({ rp: { ...rp, prewarmTts: event.target.checked } })}
            />
          </label>
        </div>
        <p className="text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">
          导入角色卡、世界书和示例只在「演绎篇章」中作为不可信参考；固定输出协议、工具权限与用户行为边界不可被覆盖。为防止参考内容永久污染场景，当前篇章一旦导入过角色卡，模型生成的场景账本变更会保持关闭。
        </p>
        <div className="border-t border-white/10 pt-3">
          <label className="flex cursor-pointer items-center justify-between rounded-lg border border-white/10 bg-black/20 px-3 py-2">
            <span>导入 Character Card V2（先隔离，确认后启用）</span>
            <input
              className="hidden"
              type="file"
              disabled={!rp.cardImportEnabled}
              accept="application/json,.json"
              onChange={(event) => {
                const file = event.target.files?.[0];
                if (!file) return;
                if (file.size > 1024 * 1024) {
                  setRpMessage("角色卡超过 1 MiB，已拒绝读取。");
                  event.target.value = "";
                  return;
                }
                void file.text()
                  .then((raw) => commandBus.importRpCharacterCard(sessionId, JSON.parse(raw)))
                  .then((session) => {
                    setRpSession(session);
                    setRpMessage("角色卡已隔离导入；确认后才会进入提示词。");
                  })
                  .catch((error) => setRpMessage(`角色卡导入失败：${String(error)}`));
                event.target.value = "";
              }}
            />
            <span className="rounded bg-[var(--elaina-primary)] px-2 py-1 text-white">
              {rp.cardImportEnabled ? "选择 JSON" : "导入已禁用"}
            </span>
          </label>
          {rpMessage && <p className="mt-2 text-[11px] text-[var(--elaina-text-muted)]">{rpMessage}</p>}
          {rpSession?.importedCards.map((card) => (
            <div key={card.id} className="mt-2 rounded-lg bg-black/20 px-3 py-2">
              <div className="flex items-center justify-between gap-3">
                <div className="min-w-0">
                  <div className="truncate">{card.name}</div>
                  <div className="text-[10px] text-[var(--elaina-text-muted)]">
                    世界书 {card.worldBook.length} 条 · 风格示例 {card.styleExamples.length} 条
                  </div>
                </div>
                <button
                  type="button"
                  className="shrink-0 rounded border border-[var(--elaina-primary)] px-2 py-1"
                  onClick={() => void commandBus.reviewRpCharacterCard(sessionId, card.id, !card.reviewed).then(setRpSession)}
                >
                  {card.reviewed ? "停用" : "确认启用"}
                </button>
              </div>
              <details className="mt-2 border-t border-white/5 pt-2">
                <summary className="cursor-pointer text-[11px] text-[var(--elaina-primary-light)]">
                  审阅将进入提示词的实际内容
                </summary>
                <div className="mt-2 max-h-64 space-y-2 overflow-y-auto text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                  <div><span className="font-semibold text-[var(--elaina-text-main)]">描述：</span><span className="whitespace-pre-wrap break-words">{card.description || "（空）"}</span></div>
                  <div><span className="font-semibold text-[var(--elaina-text-main)]">性格：</span><span className="whitespace-pre-wrap break-words">{card.personality || "（空）"}</span></div>
                  <div><span className="font-semibold text-[var(--elaina-text-main)]">场景：</span><span className="whitespace-pre-wrap break-words">{card.scenario || "（空）"}</span></div>
                  <div><span className="font-semibold text-[var(--elaina-text-main)]">首次发言：</span><span className="whitespace-pre-wrap break-words">{card.firstMessage || "（空）"}</span></div>
                  {card.worldBook.filter((entry) => entry.enabled).map((entry, index) => (
                    <div key={`${entry.key}-${index}`} className="rounded border border-white/5 bg-black/20 p-2">
                      <div className="font-semibold text-[var(--elaina-text-main)]">世界书 · {entry.key || "未命名"}</div>
                      <div className="mt-1 whitespace-pre-wrap break-words">{entry.content}</div>
                    </div>
                  ))}
                  {card.styleExamples.map((example, index) => (
                    <div key={`${example.id}-${index}`} className="rounded border border-white/5 bg-black/20 p-2">
                      <div className="font-semibold text-[var(--elaina-text-main)]">风格示例 {index + 1}</div>
                      <div className="mt-1 whitespace-pre-wrap break-words">旅行者：{example.user || "（空）"}</div>
                      <div className="mt-1 whitespace-pre-wrap break-words">角色：{example.character || "（空）"}</div>
                    </div>
                  ))}
                </div>
                <div className="text-[10px] text-[var(--elaina-text-muted)]">
                  已隔离字段：{card.quarantinedFields.join(", ") || "无"}
                </div>
              </details>
            </div>
          ))}
        </div>
        {rpSession?.lastPromptTrace && (
          <details className="border-t border-white/10 pt-3">
            <summary className="cursor-pointer">查看本轮提示词来源追踪</summary>
            <pre className="mt-2 max-h-52 overflow-auto whitespace-pre-wrap rounded-lg bg-black/30 p-2 text-[10px]">
              {JSON.stringify(rpSession.lastPromptTrace, null, 2)}
            </pre>
          </details>
        )}
      </div>

      <div className="flex flex-col gap-3">
        <div className="text-[var(--elaina-text-main)] font-bold border-l-2 border-[var(--elaina-primary)] pl-2">主动互动开关</div>
        <label className="group flex items-center gap-4 px-4 py-3.5 rounded-2xl bg-white/[0.02] backdrop-blur-md border border-[var(--elaina-border-glass)] cursor-pointer hover:border-white/20 hover:bg-white/[0.04] transition-all shadow-[inset_0_1px_1px_rgba(255,255,255,0.02)]">
          <div className="relative inline-flex items-center">
            <input
              type="checkbox"
              className="sr-only"
              checked={proactiveEnabled}
              onChange={(e) => onUpdateCompanion({ proactive_companion: e.target.checked })}
            />
            <div className={`w-11 h-6 rounded-full transition-all duration-300 ease-in-out border ${
              proactiveEnabled
                ? "bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] border-transparent shadow-[0_0_12px_var(--elaina-purple-glow)]"
                : "bg-black/50 border-white/20"
            }`}></div>
            <div className={`absolute left-1 top-1 w-4 h-4 bg-white rounded-full transition-transform duration-300 ease-in-out shadow-sm ${
              proactiveEnabled ? "translate-x-5 shadow-[0_0_8px_rgba(255,255,255,0.8)]" : ""
            }`}></div>
          </div>
          <span className="text-sm font-medium text-[var(--elaina-text-main)] flex-1 group-hover:text-white transition-colors">允许主动发起对话（围观吐槽 + 空闲问候）</span>
        </label>

        {proactiveEnabled && (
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

            {/* ── Proactive visual roast: scoped desktop-capture grant ── */}
            <div className="mt-2 pt-3 border-t border-white/5 flex flex-col gap-2">
              <label className="group flex items-center gap-4 px-3 py-3 rounded-xl bg-white/[0.02] border border-[var(--elaina-border-glass)] cursor-pointer hover:border-white/20 transition-all">
                <div className="relative inline-flex items-center">
                  <input
                    type="checkbox"
                    className="sr-only"
                    checked={visualRoastGranted}
                    onChange={(e) => onToggleVisualRoastGrant(e.target.checked)}
                    title="授权仅在定时吐槽时截取桌面，作用域受限，可随时撤销"
                  />
                  <div className={`w-11 h-6 rounded-full transition-all duration-300 ease-in-out border ${
                    visualRoastGranted
                      ? "bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] border-transparent shadow-[0_0_12px_var(--elaina-purple-glow)]"
                      : "bg-black/50 border-white/20"
                  }`}></div>
                  <div className={`absolute left-1 top-1 w-4 h-4 bg-white rounded-full transition-transform duration-300 ease-in-out shadow-sm ${
                    visualRoastGranted ? "translate-x-5 shadow-[0_0_8px_rgba(255,255,255,0.8)]" : ""
                  }`}></div>
                </div>
                <div className="flex flex-col flex-1">
                  <span className="text-sm font-medium text-[var(--elaina-text-main)] group-hover:text-white transition-colors">
                    允许定时围观吐槽截取桌面
                  </span>
                  <span className="text-[11px] text-[var(--elaina-text-muted)] leading-snug">
                    勾选后，定时吐槽可在发言前看一眼桌面并据此吐槽。截图仅用于本次吐槽、用完即删，且不会被模型自行触发。可随时取消勾选立即撤销。
                  </span>
                </div>
              </label>
            </div>

            {/* ── Proactive topic research: bounded web policy ────────── */}
            <div className="mt-1 pt-3 border-t border-white/5 flex flex-col gap-2">
              <div className="text-[11px] font-bold tracking-wider text-[var(--elaina-text-muted)]">
                主动话题研究（限定联网）
              </div>
              <div className="relative">
                <select
                  value={researchMode}
                  onChange={(e) =>
                    onUpdateProactiveTopicResearch(
                      e.target.value as ProactiveTopicResearchMode,
                    )
                  }
                  className="w-full appearance-none px-3 py-2.5 rounded-lg bg-black/40 border border-white/10 text-[var(--elaina-text-main)] focus:outline-none focus:ring-2 focus:ring-[var(--elaina-primary)]/60 focus:border-transparent focus:shadow-[inset_0_2px_4px_rgba(0,0,0,0.3),0_0_12px_var(--elaina-purple-glow)] transition-all shadow-[inset_0_2px_4px_rgba(0,0,0,0.2)] text-sm cursor-pointer"
                  title="仅在主动抛出话题时进行受限联网研究"
                >
                  <option value="off" className="bg-[#180f2b] text-white">关闭（仅凭记忆/生活系统）</option>
                  <option value="search_only" className="bg-[#180f2b] text-white">仅一次搜索 (search_only)</option>
                  <option value="search_and_read" className="bg-[#180f2b] text-white">搜索 + 至多读一页 (search_and_read)</option>
                </select>
                <div className="absolute inset-y-0 right-3 flex items-center pointer-events-none text-[var(--elaina-text-muted)]">
                  <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth="2" d="M19 9l-7 7-7-7"></path></svg>
                </div>
              </div>
              <span className="text-[11px] text-[var(--elaina-text-muted)] leading-snug">
                仅对部分主动话题生效（问候/关心/休息不会联网）。后端不可用时诚实地降级为本地回应，不会谎称获取了新信息。需配置搜索后端才真正联网。
              </span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
