import { useEffect, useRef, useState } from "react";
import { commandBus, type ConversationImportedCharacterCardState, type ConversationSessionState } from "../Service/commandBus";
import { normalizeStardustConfig, type StardustConfig, type RuntimeConfig } from "../Service/tts";
import { conversationCharacterCardFileBase64 } from "../Service/conversationCharacterCardFile";
import ConversationPromptSettings from "./ConversationPromptSettings";

interface ConversationSettingsProps {
  sessionId: string;
  session: ConversationSessionState | null;
  onSessionChange: (session: ConversationSessionState) => void;
  onConfigChange: (config: StardustConfig) => void;
  onClose: () => void;
}

const inputClass =
  "w-full min-w-0 rounded-xl border border-violet-300/20 bg-black/40 px-3.5 py-2 text-xs text-zinc-100 outline-none transition-all focus:border-violet-400/50 focus:ring-2 focus:ring-violet-500/15";

export default function ConversationSettings({
  sessionId,
  session,
  onSessionChange,
  onConfigChange,
  onClose,
}: ConversationSettingsProps) {
  const [runtimeConfig, setRuntimeConfig] = useState<RuntimeConfig | null>(null);
  const [draft, setDraft] = useState<StardustConfig | null>(null);
  const [message, setMessage] = useState("");
  const [saving, setSaving] = useState(false);
  const [reviewingCardId, setReviewingCardId] = useState<string | null>(null);
  const [importingCard, setImportingCard] = useState(false);
  const cardMutationLock = useRef(false);

  useEffect(() => {
    let active = true;
    void commandBus.getRuntimeConfig()
      .then((config) => {
        if (!active) return;
        setRuntimeConfig(config);
        setDraft(normalizeStardustConfig(config.stardust));
      })
      .catch((error) => active && setMessage(`篇章设置读取失败：${String(error)}`));
    return () => { active = false; };
  }, []);

  const update = (patch: Partial<StardustConfig>) => {
    setDraft((current) => current ? { ...current, ...patch } : current);
  };
  const updateDirector = (patch: Partial<StardustConfig["director"]>) => {
    setDraft((current) => current
      ? { ...current, director: { ...current.director, ...patch } }
      : current);
  };

  const save = async () => {
    if (!runtimeConfig || !draft || saving) return;
    setSaving(true);
    setMessage("");
    try {
      await commandBus.saveStardustConfig(draft, runtimeConfig.stardust);
      const latest = await commandBus.getRuntimeConfig();
      setRuntimeConfig(latest);
      setDraft(normalizeStardustConfig(latest.stardust));
      onConfigChange(latest.stardust);
      setMessage("篇章设置已保存；下一轮演绎生效。");
    } catch (error) {
      setMessage(`篇章设置保存失败：${String(error)}。草稿已保留；如配置已改变，请收起并重新打开设置读取最新配置。`);
    } finally {
      setSaving(false);
    }
  };

  const reviewCard = async (
    card: ConversationImportedCharacterCardState,
    approved: boolean,
    promptInstructionsReviewed?: boolean,
  ) => {
    if (cardMutationLock.current) return;
    cardMutationLock.current = true;
    setReviewingCardId(card.id);
    setMessage("");
    try {
      const updated = await commandBus.reviewConversationCharacterCard(
        sessionId, card.id, approved, promptInstructionsReviewed,
        promptInstructionsReviewed === true ? {
          systemPrompt: card.systemPrompt ?? "",
          postHistoryInstructions: card.postHistoryInstructions ?? "",
        } : undefined,
      );
      onSessionChange(updated);
      setMessage(promptInstructionsReviewed === undefined
        ? (approved ? "角色已启用；卡内提示词按单独确认状态与篇章设置应用。" : "角色已停用。")
        : (promptInstructionsReviewed
          ? "已单独确认角色卡提示词；保存并启用高级提示词及角色卡选项后生效。"
          : "已撤销角色卡提示词确认。"));
    } catch (error) {
      setMessage(`角色卡确认失败：${String(error)}`);
    } finally {
      cardMutationLock.current = false;
      setReviewingCardId(null);
    }
  };

  const importCard = async (file: File) => {
    if (cardMutationLock.current) return;
    cardMutationLock.current = true;
    setImportingCard(true);
    setMessage("");
    try {
      const rawBase64 = await conversationCharacterCardFileBase64(file);
      const updated = await commandBus.importConversationCharacterCardFile(sessionId, rawBase64);
      onSessionChange(updated);
      setMessage("角色卡已导入；请重新确认角色和卡内提示词。");
    } catch (error) {
      setMessage(`角色卡导入失败：${String(error)}`);
    } finally {
      cardMutationLock.current = false;
      setImportingCard(false);
    }
  };

  const copyCardPrompt = (card: ConversationImportedCharacterCardState) => {
    if (!draft) return;
    if (draft.promptPresets.presets.length >= 16) {
      setMessage("最多保存 16 个提示词预设，请先删除一个。");
      return;
    }
    const preset = {
      id: `prompt-${globalThis.crypto.randomUUID()}`,
      name: Array.from(`${card.name} · 角色卡提示词`).slice(0, 80).join(""),
      mainPrompt: card.systemPrompt ?? "",
      postHistoryInstructions: card.postHistoryInstructions ?? "",
    };
    update({ promptPresets: {
      ...draft.promptPresets,
      presets: [...draft.promptPresets.presets, preset],
      selectedPresetId: preset.id,
    } });
    setMessage("已复制到预设草稿；请检查并保存，保存后按高级提示词开关生效。开关保持原状态。");
  };
  const isActiveCard = (card: ConversationImportedCharacterCardState) =>
    card.reviewed && session?.activeCharacterId === card.id;

  if (!draft) {
    return (
      <div className="border-b border-violet-300/10 bg-[#10091a] px-6 py-5 text-xs text-zinc-500">
        {message || "正在读取篇章设置…"}
      </div>
    );
  }

  return (
    <section className="max-h-[72vh] overflow-y-auto border-b border-violet-300/15 bg-gradient-to-b from-[#140b24]/98 to-[#0d0718]/98 px-6 py-6 text-xs text-zinc-300 shadow-2xl backdrop-blur-xl">
      <div className="mx-auto max-w-4xl space-y-6">
        <div className="flex items-start justify-between gap-4">
          <div>
            <div className="inline-flex items-center gap-1.5 rounded-full border border-violet-300/20 bg-violet-950/40 px-3 py-0.5 text-[10px] text-violet-200/80 mb-1.5">
              <span>✦</span> 篇章控制中心
            </div>
            <h3 className="font-serif text-lg font-bold tracking-wide text-transparent bg-clip-text bg-gradient-to-r from-violet-100 via-[#fff8dc] to-violet-200">篇章设置</h3>
            <p className="mt-1 leading-relaxed text-zinc-400">
              这里控制 Stardust 对话的模型、演绎节奏、旁白和参考资料。Lumos 的日常交谈与生命状态在 Lumos 设置中调整。
            </p>
          </div>
          <button type="button" onClick={onClose} className="rounded-xl border border-violet-300/20 bg-violet-950/40 px-3.5 py-1.5 text-xs font-medium text-violet-200 transition-all hover:bg-violet-800/30 hover:border-violet-300/35 hover:shadow-[0_0_8px_rgba(196,168,245,0.2)]">
            收起
          </button>
        </div>

        <div className="grid gap-3.5 sm:grid-cols-2 lg:grid-cols-3">
          <label className="flex items-center gap-3.5 rounded-2xl border border-violet-300/20 bg-gradient-to-r from-violet-950/40 to-black/30 p-4 sm:col-span-2 lg:col-span-3 shadow-sm hover:border-violet-300/30 transition-all">
            <input type="checkbox" checked={draft.voiceEnabled} onChange={(event) => update({ voiceEnabled: event.target.checked })} className="h-4 w-4 rounded accent-violet-500" />
            <span><span className="block font-medium text-zinc-100">篇章语音</span><span className="mt-0.5 block text-[11px] text-zinc-400">只影响演绎篇章，不改变桌宠的发声状态。</span></span>
          </label>
          <label className="space-y-1.5"><span>角色主动性</span><select value={draft.director.initiative} onChange={(event) => updateDirector({ initiative: event.target.value as StardustConfig["director"]["initiative"] })} className={inputClass}><option value="restrained">克制</option><option value="natural">自然</option><option value="active">主动推进</option></select></label>
          <label className="space-y-1.5"><span>篇章节奏</span><select value={draft.director.pace} onChange={(event) => updateDirector({ pace: event.target.value as StardustConfig["director"]["pace"] })} className={inputClass}><option value="slow">慢节奏</option><option value="natural">自然</option><option value="fast">快速推进</option></select></label>
          <label className="space-y-1.5"><span>叙述密度</span><select value={draft.director.narration} onChange={(event) => updateDirector({ narration: event.target.value as StardustConfig["director"]["narration"] })} className={inputClass}><option value="dialogue_only">只保留台词</option><option value="light">轻叙述</option><option value="novel">小说感</option></select></label>
          <label className="space-y-1.5"><span>叙述视角</span><select value={draft.director.perspective} onChange={(event) => updateDirector({ perspective: event.target.value as StardustConfig["director"]["perspective"] })} className={inputClass}><option value="first_person">第一人称</option><option value="second_person">第二人称</option><option value="third_person">第三人称</option></select></label>
          <label className="space-y-1.5"><span>每轮最大段数</span><input type="number" min={1} max={8} value={draft.maxBeats} onChange={(event) => update({ maxBeats: Number(event.target.value) })} className={inputClass} /></label>
          <label className="space-y-1.5"><span>Stardust 语音前瞻</span><input type="number" min={1} max={3} value={draft.speechLookahead} onChange={(event) => update({ speechLookahead: Number(event.target.value) })} className={inputClass} /></label>
        </div>

        <details className="group rounded-2xl border border-violet-300/15 bg-gradient-to-br from-violet-950/20 to-black/30 p-4 shadow-sm">
          <summary className="cursor-pointer font-serif text-sm font-semibold text-violet-200/90 hover:text-white transition-colors flex items-center justify-between">
            <span className="flex items-center gap-2"><span>✦</span> 对话模型与角色</span>
            <span className="text-zinc-500 text-xs group-open:rotate-180 transition-transform">⌄</span>
          </summary>
          <div className="mt-3.5 grid gap-3.5 sm:grid-cols-2">
            <label className="space-y-1.5"><span>提供方</span><input value={draft.modelPrimary?.provider ?? ""} onChange={(event) => update({ modelPrimary: { ...draft.modelPrimary, provider: event.target.value } })} className={inputClass} /></label>
            <label className="space-y-1.5"><span>模型</span><input value={draft.modelPrimary?.model ?? ""} onChange={(event) => update({ modelPrimary: { ...draft.modelPrimary, model: event.target.value } })} className={inputClass} /></label>
            <label className="space-y-1.5 sm:col-span-2"><span>角色设定</span><textarea value={draft.persona ?? ""} onChange={(event) => update({ persona: event.target.value })} rows={3} className={inputClass} /></label>
          </div>
        </details>

        <ConversationPromptSettings
          settings={draft.promptPresets}
          onChange={(promptPresets) => update({ promptPresets })}
          onMessage={setMessage}
        />

        <label className="flex items-start gap-3.5 rounded-2xl border border-violet-300/15 bg-gradient-to-r from-violet-950/30 to-black/30 p-4 shadow-sm hover:border-violet-300/30 transition-all">
          <input type="checkbox" checked={draft.director.allowUserActions} onChange={(event) => updateDirector({ allowUserActions: event.target.checked })} className="mt-0.5 h-4 w-4 rounded accent-violet-500" />
          <span><span className="block font-medium text-zinc-100">允许补全低风险用户动作</span><span className="mt-1 block text-[11px] leading-relaxed text-zinc-400">仍不得替用户决定同意、情感、承诺、伤害或不可逆选择。</span></span>
        </label>

        <details className="group rounded-2xl border border-violet-300/15 bg-gradient-to-br from-violet-950/20 to-black/30 p-4 shadow-sm">
          <summary className="cursor-pointer font-serif text-sm font-semibold text-violet-200/90 hover:text-white transition-colors flex items-center justify-between">
            <span className="flex items-center gap-2"><span>✦</span> 高级参考预算</span>
            <span className="text-zinc-500 text-xs group-open:rotate-180 transition-transform">⌄</span>
          </summary>
          <div className="mt-3.5 grid gap-3.5 sm:grid-cols-2 lg:grid-cols-3">
            <label className="space-y-1.5"><span>世界书条目</span><input type="number" min={0} max={16} value={draft.worldBookMaxEntries} onChange={(event) => update({ worldBookMaxEntries: Number(event.target.value) })} className={inputClass} /></label>
            <label className="space-y-1.5"><span>世界书字符</span><input type="number" min={0} max={6000} value={draft.worldBookMaxChars} onChange={(event) => update({ worldBookMaxChars: Number(event.target.value) })} className={inputClass} /></label>
            <label className="space-y-1.5"><span>风格示例</span><input type="number" min={0} max={4} value={draft.styleExampleMax} onChange={(event) => update({ styleExampleMax: Number(event.target.value) })} className={inputClass} /></label>
          </div>
        </details>

        <div className="rounded-2xl border border-violet-300/15 bg-gradient-to-br from-violet-950/25 to-black/30 p-5 shadow-sm space-y-3">
          <div className="flex items-center justify-between gap-3">
            <div>
              <div className="font-serif text-sm font-semibold text-violet-100">角色卡与世界书</div>
              <div className="mt-1 text-[11px] text-zinc-400">角色与参考资料确认后生效；卡内提示词需要预览并单独确认。</div>
            </div>
            <label className="cursor-pointer rounded-xl border border-violet-300/30 bg-violet-600/20 px-3.5 py-2 font-medium text-violet-100 hover:bg-violet-600/30 hover:border-violet-300/50 hover:shadow-[0_0_12px_rgba(168,85,247,0.3)] transition-all">
              导入角色卡
              <input
                className="hidden"
                type="file"
                disabled={!draft.cardImportEnabled || importingCard || reviewingCardId !== null}
                accept="application/json,image/png,image/apng,image/jpeg,image/webp,.json,.png,.apng,.jpg,.jpeg,.webp"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  if (!file) return;
                  void importCard(file);
                  event.target.value = "";
                }}
              />
            </label>
          </div>
          <p className="text-[11px] leading-relaxed text-zinc-500">支持 JSON、PNG/APNG，以及在 EXIF 中携带角色卡的 JPEG/WebP。图片须包含嵌入的角色资料；图片最多 16 MiB，角色资料最多 1 MiB。</p>
          <div className="mt-3 space-y-2.5">
            {session?.importedCards.map((card) => (
              <div key={card.id} className="space-y-2 rounded-xl border border-violet-300/15 bg-black/30 p-3.5 shadow-sm">
                <div className="flex items-center justify-between gap-3">
                  <span className="min-w-0 font-medium text-zinc-200 truncate">{card.name}{isActiveCard(card) ? <span className="ml-2 rounded-full border border-violet-300/30 bg-violet-500/20 px-2 py-0.5 text-[10px] text-violet-200">当前角色</span> : null}</span>
                  <button type="button" disabled={importingCard || reviewingCardId !== null} className="shrink-0 rounded-lg border border-violet-300/25 bg-violet-950/40 px-2.5 py-1 text-xs text-violet-200 hover:bg-violet-800/30 disabled:opacity-40 transition-colors" onClick={() => void reviewCard(card, !isActiveCard(card))}>{isActiveCard(card) ? "停用角色" : card.reviewed ? "使用此角色" : "确认角色"}</button>
                </div>
                {card.systemPrompt || card.postHistoryInstructions ? (
                  <details className="rounded-xl border border-white/6 bg-black/20 p-2.5">
                    <summary className="cursor-pointer font-medium text-violet-200/80 hover:text-violet-100 transition-colors">预览角色卡提示词 · {card.promptInstructionsReviewed ? "已单独确认" : "未确认"}</summary>
                    <div className="mt-3 space-y-3">
                      <label className="block space-y-1"><span>卡内主提示词</span><textarea readOnly rows={4} value={card.systemPrompt ?? ""} className={inputClass} /></label>
                      <label className="block space-y-1"><span>卡内历史后指令</span><textarea readOnly rows={4} value={card.postHistoryInstructions ?? ""} className={inputClass} /></label>
                      <div className="flex flex-wrap gap-2">
                        <button type="button" disabled={importingCard || reviewingCardId !== null || !card.reviewed} className="rounded-lg border border-violet-300/25 bg-violet-950/40 px-2.5 py-1 text-xs text-violet-200 hover:bg-violet-800/30 disabled:opacity-40 transition-colors" onClick={() => void reviewCard(card, card.reviewed, !card.promptInstructionsReviewed)}>{card.promptInstructionsReviewed ? "撤销提示词确认" : "单独确认卡内提示词"}</button>
                        <button type="button" disabled={draft.promptPresets.presets.length >= 16} className="rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-xs text-zinc-300 hover:bg-white/10 disabled:opacity-40 transition-colors" onClick={() => copyCardPrompt(card)}>复制到可编辑预设</button>
                      </div>
                      <p className="text-[11px] leading-relaxed text-zinc-500">先确认角色，再单独确认卡内提示词；高级提示词开关与角色卡优先选项保存后才会应用于当前角色。复制只创建预设草稿，保存后按高级提示词开关生效。</p>
                    </div>
                  </details>
                ) : <p className="text-[11px] text-zinc-500">这张卡没有主提示词或历史后指令。</p>}
                {card.quarantinedFields.length ? <p className="break-words text-[11px] text-zinc-500">未导入的资源与扩展字段：{card.quarantinedFields.join("、")}</p> : null}
              </div>
            ))}
          </div>
        </div>

        {message ? <div className="rounded-xl border border-violet-300/20 bg-violet-950/30 px-4 py-2.5 text-xs text-violet-200 shadow-sm">{message}</div> : null}
        <div className="flex justify-end pt-2">
          <button type="button" disabled={saving} onClick={() => void save()} className="rounded-2xl bg-gradient-to-r from-violet-600 via-fuchsia-600 to-violet-600 px-7 py-2.5 font-bold text-white shadow-[0_8px_20px_rgba(124,58,237,0.35)] hover:brightness-110 active:scale-98 transition-all disabled:opacity-40">
            {saving ? "保存中…" : "保存篇章设置"}
          </button>
        </div>
      </div>
    </section>
  );
}
