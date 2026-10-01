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
  "w-full min-w-0 rounded-lg border border-white/10 bg-black/45 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-violet-300/40 focus:ring-2 focus:ring-violet-500/15";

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
      <div className="border-b border-white/5 bg-[#10091a] px-5 py-5 text-xs text-zinc-500">
        {message || "正在读取篇章设置…"}
      </div>
    );
  }

  return (
    <section className="max-h-[70vh] overflow-y-auto border-b border-violet-300/10 bg-[#10091a]/98 px-5 py-5 text-xs text-zinc-300">
      <div className="mx-auto max-w-4xl space-y-5">
        <div className="flex items-start justify-between gap-4">
          <div>
            <h3 className="font-serif text-base font-bold text-violet-100">篇章设置</h3>
            <p className="mt-1 leading-relaxed text-zinc-500">
              这里控制 Stardust 对话的模型、演绎节奏、旁白和参考资料。Lumos 的日常交谈与生命状态在 Lumos 设置中调整。
            </p>
          </div>
          <button type="button" onClick={onClose} className="rounded-lg border border-white/10 px-3 py-1.5 text-zinc-400 hover:bg-white/5">
            收起
          </button>
        </div>

        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          <label className="flex items-center gap-3 rounded-xl border border-white/10 bg-black/20 px-3 py-2 sm:col-span-2 lg:col-span-3"><input type="checkbox" checked={draft.voiceEnabled} onChange={(event) => update({ voiceEnabled: event.target.checked })} /><span><span className="block text-zinc-200">篇章语音</span><span className="mt-0.5 block text-[10px] text-zinc-500">只影响演绎篇章，不改变桌宠的发声状态。</span></span></label>
          <label className="space-y-1"><span>角色主动性</span><select value={draft.director.initiative} onChange={(event) => updateDirector({ initiative: event.target.value as StardustConfig["director"]["initiative"] })} className={inputClass}><option value="restrained">克制</option><option value="natural">自然</option><option value="active">主动推进</option></select></label>
          <label className="space-y-1"><span>篇章节奏</span><select value={draft.director.pace} onChange={(event) => updateDirector({ pace: event.target.value as StardustConfig["director"]["pace"] })} className={inputClass}><option value="slow">慢节奏</option><option value="natural">自然</option><option value="fast">快速推进</option></select></label>
          <label className="space-y-1"><span>叙述密度</span><select value={draft.director.narration} onChange={(event) => updateDirector({ narration: event.target.value as StardustConfig["director"]["narration"] })} className={inputClass}><option value="dialogue_only">只保留台词</option><option value="light">轻叙述</option><option value="novel">小说感</option></select></label>
          <label className="space-y-1"><span>叙述视角</span><select value={draft.director.perspective} onChange={(event) => updateDirector({ perspective: event.target.value as StardustConfig["director"]["perspective"] })} className={inputClass}><option value="first_person">第一人称</option><option value="second_person">第二人称</option><option value="third_person">第三人称</option></select></label>
          <label className="space-y-1"><span>每轮最大段数</span><input type="number" min={1} max={8} value={draft.maxBeats} onChange={(event) => update({ maxBeats: Number(event.target.value) })} className={inputClass} /></label>
          <label className="space-y-1"><span>Stardust 语音前瞻</span><input type="number" min={1} max={3} value={draft.speechLookahead} onChange={(event) => update({ speechLookahead: Number(event.target.value) })} className={inputClass} /></label>
        </div>

        <details className="rounded-xl border border-white/8 bg-black/15 p-3">
          <summary className="cursor-pointer font-semibold text-violet-200/75">对话模型与角色</summary>
          <div className="mt-3 grid gap-3 sm:grid-cols-2">
            <label className="space-y-1"><span>提供方</span><input value={draft.modelPrimary?.provider ?? ""} onChange={(event) => update({ modelPrimary: { ...draft.modelPrimary, provider: event.target.value } })} className={inputClass} /></label>
            <label className="space-y-1"><span>模型</span><input value={draft.modelPrimary?.model ?? ""} onChange={(event) => update({ modelPrimary: { ...draft.modelPrimary, model: event.target.value } })} className={inputClass} /></label>
            <label className="space-y-1 sm:col-span-2"><span>角色设定</span><textarea value={draft.persona ?? ""} onChange={(event) => update({ persona: event.target.value })} className={inputClass} /></label>
          </div>
        </details>

        <ConversationPromptSettings
          settings={draft.promptPresets}
          onChange={(promptPresets) => update({ promptPresets })}
          onMessage={setMessage}
        />

        <label className="flex items-start gap-3 rounded-xl border border-white/10 bg-black/20 px-3 py-3">
          <input type="checkbox" checked={draft.director.allowUserActions} onChange={(event) => updateDirector({ allowUserActions: event.target.checked })} />
          <span><span className="block text-zinc-200">允许补全低风险用户动作</span><span className="mt-1 block text-[10px] leading-relaxed text-zinc-500">仍不得替用户决定同意、情感、承诺、伤害或不可逆选择。</span></span>
        </label>

        <details className="rounded-xl border border-white/8 bg-black/15 p-3">
          <summary className="cursor-pointer font-semibold text-violet-200/75">高级参考预算</summary>
          <div className="mt-3 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            <label className="space-y-1"><span>世界书条目</span><input type="number" min={0} max={16} value={draft.worldBookMaxEntries} onChange={(event) => update({ worldBookMaxEntries: Number(event.target.value) })} className={inputClass} /></label>
            <label className="space-y-1"><span>世界书字符</span><input type="number" min={0} max={6000} value={draft.worldBookMaxChars} onChange={(event) => update({ worldBookMaxChars: Number(event.target.value) })} className={inputClass} /></label>
            <label className="space-y-1"><span>风格示例</span><input type="number" min={0} max={4} value={draft.styleExampleMax} onChange={(event) => update({ styleExampleMax: Number(event.target.value) })} className={inputClass} /></label>
          </div>
        </details>

        <div className="rounded-xl border border-white/8 bg-black/15 p-3">
          <div className="flex items-center justify-between gap-3">
            <div><div className="font-semibold text-violet-200/75">角色卡与世界书</div><div className="mt-1 text-[10px] text-zinc-500">角色与参考资料确认后生效；卡内提示词需要预览并单独确认。</div></div>
            <label className="cursor-pointer rounded-lg border border-violet-300/20 px-3 py-2 text-violet-100">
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
          <p className="mt-2 text-[10px] leading-relaxed text-zinc-500">支持 JSON、PNG/APNG，以及在 EXIF 中携带角色卡的 JPEG/WebP。图片须包含嵌入的角色资料；图片最多 16 MiB，角色资料最多 1 MiB。</p>
          <div className="mt-3 space-y-2">
            {session?.importedCards.map((card) => (
              <div key={card.id} className="space-y-2 rounded-lg border border-white/6 bg-black/20 px-3 py-2">
                <div className="flex items-center justify-between gap-3">
                  <span className="min-w-0 truncate">{card.name}{isActiveCard(card) ? <span className="ml-2 text-[10px] text-violet-300">当前角色</span> : null}</span>
                  <button type="button" disabled={importingCard || reviewingCardId !== null} className="shrink-0 rounded border border-violet-300/20 px-2 py-1 disabled:opacity-40" onClick={() => void reviewCard(card, !isActiveCard(card))}>{isActiveCard(card) ? "停用角色" : card.reviewed ? "使用此角色" : "确认角色"}</button>
                </div>
                {card.systemPrompt || card.postHistoryInstructions ? (
                  <details className="rounded-lg border border-white/6 p-2">
                    <summary className="cursor-pointer text-violet-200/75">预览角色卡提示词 · {card.promptInstructionsReviewed ? "已单独确认" : "未确认"}</summary>
                    <div className="mt-3 space-y-3">
                      <label className="block space-y-1"><span>卡内主提示词</span><textarea readOnly rows={4} value={card.systemPrompt ?? ""} className={inputClass} /></label>
                      <label className="block space-y-1"><span>卡内历史后指令</span><textarea readOnly rows={4} value={card.postHistoryInstructions ?? ""} className={inputClass} /></label>
                      <div className="flex flex-wrap gap-2">
                        <button type="button" disabled={importingCard || reviewingCardId !== null || !card.reviewed} className="rounded border border-violet-300/20 px-2 py-1 disabled:opacity-40" onClick={() => void reviewCard(card, card.reviewed, !card.promptInstructionsReviewed)}>{card.promptInstructionsReviewed ? "撤销提示词确认" : "单独确认卡内提示词"}</button>
                        <button type="button" disabled={draft.promptPresets.presets.length >= 16} className="rounded border border-white/10 px-2 py-1 disabled:opacity-40" onClick={() => copyCardPrompt(card)}>复制到可编辑预设</button>
                      </div>
                      <p className="text-[10px] leading-relaxed text-zinc-500">先确认角色，再单独确认卡内提示词；高级提示词开关与角色卡优先选项保存后才会应用于当前角色。复制只创建预设草稿，保存后按高级提示词开关生效。</p>
                    </div>
                  </details>
                ) : <p className="text-[10px] text-zinc-500">这张卡没有主提示词或历史后指令。</p>}
                {card.quarantinedFields.length ? <p className="break-words text-[10px] text-zinc-500">未导入的资源与扩展字段：{card.quarantinedFields.join("、")}</p> : null}
              </div>
            ))}
          </div>
        </div>

        {message ? <div className="rounded-lg border border-white/8 bg-black/20 px-3 py-2 text-zinc-400">{message}</div> : null}
        <div className="flex justify-end"><button type="button" disabled={saving} onClick={() => void save()} className="rounded-xl bg-violet-600 px-5 py-2.5 font-bold text-white disabled:opacity-40">{saving ? "保存中…" : "保存篇章设置"}</button></div>
      </div>
    </section>
  );
}
