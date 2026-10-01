import { useEffect, useState } from "react";
import { commandBus, type ConversationSessionState } from "../Service/commandBus";
import type { StardustConfig, RuntimeConfig } from "../Service/tts";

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

  useEffect(() => {
    let active = true;
    void commandBus.getRuntimeConfig()
      .then((config) => {
        if (!active) return;
        setRuntimeConfig(config);
        setDraft(config.stardust);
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
      await commandBus.saveStardustConfig(draft);
      const latest = await commandBus.getRuntimeConfig();
      setRuntimeConfig(latest);
      setDraft(latest.stardust);
      onConfigChange(latest.stardust);
      setMessage("篇章设置已保存；下一轮演绎生效。");
    } catch (error) {
      setMessage(`篇章设置保存失败：${String(error)}`);
    } finally {
      setSaving(false);
    }
  };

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
            <div><div className="font-semibold text-violet-200/75">角色卡与世界书</div><div className="mt-1 text-[10px] text-zinc-500">导入内容先隔离，确认启用后才进入 Stardust 提示词。</div></div>
            <label className="cursor-pointer rounded-lg border border-violet-300/20 px-3 py-2 text-violet-100">
              导入 JSON
              <input
                className="hidden"
                type="file"
                disabled={!draft.cardImportEnabled}
                accept="application/json,.json"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  if (!file) return;
                  if (file.size > 1024 * 1024) {
                    setMessage("角色卡超过 1 MiB，已拒绝读取。");
                    event.target.value = "";
                    return;
                  }
                  void file.text()
                    .then((raw) => commandBus.importConversationCharacterCard(sessionId, JSON.parse(raw)))
                    .then(onSessionChange)
                    .catch((error) => setMessage(`角色卡导入失败：${String(error)}`));
                  event.target.value = "";
                }}
              />
            </label>
          </div>
          <div className="mt-3 space-y-2">
            {session?.importedCards.map((card) => (
              <div key={card.id} className="flex items-center justify-between gap-3 rounded-lg border border-white/6 bg-black/20 px-3 py-2">
                <span className="min-w-0 truncate">{card.name}</span>
                <button type="button" className="shrink-0 rounded border border-violet-300/20 px-2 py-1" onClick={() => void commandBus.reviewConversationCharacterCard(sessionId, card.id, !card.reviewed).then(onSessionChange)}>{card.reviewed ? "停用" : "确认启用"}</button>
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
