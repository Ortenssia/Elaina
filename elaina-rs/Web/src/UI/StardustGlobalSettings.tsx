import { useState, type ChangeEvent } from "react";
import { useStardustSettings } from "../Service/useStardustSettings";
import type { ConversationDirectorSettings } from "../Service/tts";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";
import { ProviderApiField } from "./Settings/ProviderApiField";
import StardustModelSetPicker from "./StardustModelSetPicker";
import { STARDUST_LANGUAGES } from "../Service/stardustLanguages";
import StardustCodeDefaultPlugin from "./StardustCodeDefaultPlugin";
import StardustSelect from "./StardustSelect";

const input = "w-full min-w-0 rounded-xl border border-violet-300/20 bg-black/40 px-3.5 py-2 text-xs text-zinc-100 outline-none transition-all focus:border-violet-400/50 focus:ring-2 focus:ring-violet-500/15 disabled:opacity-50 placeholder:text-zinc-600";
const button = "rounded-xl border border-violet-300/20 bg-violet-950/40 px-3.5 py-2 text-xs font-medium text-zinc-200 hover:bg-violet-800/30 hover:border-violet-300/35 hover:text-white transition-all disabled:cursor-not-allowed disabled:opacity-40 shadow-sm";
const primary = "rounded-xl bg-gradient-to-r from-violet-600 via-fuchsia-600 to-violet-600 px-5 py-2 text-xs font-bold text-white shadow-[0_4px_16px_rgba(124,58,237,0.3)] hover:brightness-110 active:scale-98 transition-all disabled:opacity-40";
const integer = (event: ChangeEvent<HTMLInputElement>) => event.target.value === "" ? NaN : Number(event.target.value);

export default function StardustGlobalSettings({ onBusyChange }: { onBusyChange?: (busy: boolean) => void }) {
  const settings = useStardustSettings(onBusyChange);
  const [manualModel, setManualModel] = useState("");
  const { draft, providerDraft } = settings;
  const locked = settings.loading || settings.saving;
  const providerSaved = Object.prototype.hasOwnProperty.call(settings.providers, settings.providerId);
  const providerNumber = (key: "max_tokens" | "timeout_seconds" | "temperature", label: string, min: number, max: number, step = 1) => (
    <label className="space-y-1.5" key={key}>
      <span className="text-xs text-zinc-300">{label}</span>
      <input aria-label={label} name={`stardust-provider-${key}`} type="number" min={min} max={max} step={step}
        value={Number.isFinite(providerDraft?.[key]) ? providerDraft![key] : ""} disabled={locked}
        onChange={(event) => settings.updateProvider({ [key]: integer(event) })} className={input} />
    </label>
  );
  const defaultNumber = (key: "maxBeats" | "speechLookahead" | "worldBookMaxEntries" | "worldBookMaxChars" | "styleExampleMax", label: string, min: number, max: number) => (
    <label className="space-y-1.5" key={key}>
      <span className="text-xs text-zinc-300">{label}</span>
      <input aria-label={label} name={`stardust-default-${key}`} type="number" min={min} max={max}
        value={Number.isFinite(draft?.[key]) ? draft![key] : ""} disabled={locked}
        onChange={(event) => settings.update({ [key]: integer(event) })} className={input} />
    </label>
  );
  const directorSelect = <K extends keyof Pick<ConversationDirectorSettings, "initiative" | "pace" | "narration" | "perspective">>(key: K, label: string, options: [ConversationDirectorSettings[K], string][]) => (
    <div className="space-y-1.5" key={key}>
      <span className="text-xs text-zinc-300">{label}</span>
      <StardustSelect
        aria-label={label}
        name={`stardust-default-${key}`}
        value={draft?.director[key] ?? ""}
        disabled={locked}
        onChange={(val) => settings.updateDirector({ [key]: val } as Partial<ConversationDirectorSettings>)}
        className="w-full"
        options={options.map(([value, text]) => ({ value: String(value), label: text }))}
      />
    </div>
  );

  return (
    <section data-stardust-global-settings className="h-full overflow-y-auto px-6 py-6 text-sm text-zinc-300">
      <div className="mx-auto max-w-5xl space-y-6">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="inline-flex items-center gap-1.5 rounded-full border border-violet-300/20 bg-violet-950/40 px-3 py-0.5 text-[10px] text-violet-200/80 mb-1.5">
              <span>⚙</span> 全局枢纽
            </div>
            <h2 className="font-serif text-2xl font-bold tracking-wide text-transparent bg-clip-text bg-gradient-to-r from-violet-100 via-[#fff8dc] to-violet-200">全局设置</h2>
            <p className="mt-1 text-xs leading-6 text-zinc-400">共享连接供各工作区选择；篇章的模型与演绎偏好单独保存。</p>
          </div>
          <button type="button" disabled={settings.loading || settings.saving} onClick={() => void settings.reload()} className={button}>重新读取配置</button>
        </div>
        <p role="status" aria-live="polite" className="min-h-5 text-xs leading-6 text-violet-200">{settings.message || (settings.loading ? "正在读取平台设置…" : "编辑后请保存对应部分。")}</p>

        <section className="rounded-3xl border border-violet-300/15 bg-gradient-to-br from-violet-950/25 via-[#160c2b]/50 to-[#0e071c]/80 p-6 shadow-sm">
          <div className="flex items-center gap-2">
            <span className="text-violet-300 font-bold">✦</span>
            <h3 className="font-serif text-base font-semibold text-zinc-100">连接与模型目录</h3>
          </div>
          <p className="mt-1.5 text-xs leading-6 text-zinc-400">连接凭据和请求参数属于共享服务。修改已有连接会影响所有选择该连接的工作区，包括 Lumos。</p>
          <div className="mt-4 flex flex-wrap items-end gap-3">
            <label className="min-w-48 flex-1 space-y-1"><span className="text-xs">已保存的连接</span>
              <StardustSelect
                aria-label="已保存的连接"
                value={providerSaved ? settings.providerId : ""}
                disabled={settings.loading || settings.saving}
                onChange={(val) => settings.selectProvider(val)}
                buttonClassName={input}
                placeholder="选择连接"
                options={[
                  { value: "", label: "选择连接", disabled: true },
                  ...Object.keys(settings.providers).map((id) => ({ value: id, label: id })),
                ]}
              />
            </label>
            <label className="min-w-48 flex-1 space-y-1"><span className="text-xs">新连接标识</span>
              <input aria-label="新连接标识" value={settings.newProviderId} disabled={settings.loading || settings.saving}
                onChange={(event) => settings.setNewProviderId(event.target.value)} placeholder="例如 MyProvider" className={input} />
            </label>
            <button type="button" disabled={settings.loading || settings.saving} onClick={settings.createProvider} className={button}>添加连接</button>
          </div>

          {providerDraft && <div className="mt-5 space-y-4" data-stardust-provider={settings.providerId}>
            <div className="text-xs font-semibold text-violet-200">{settings.providerId}{!providerSaved && " · 尚未保存"}</div>
            <fieldset disabled={locked} className="grid min-w-0 gap-4 md:grid-cols-2">
              <ProviderApiField value={providerDraft.api_type} onChange={(api_type) => settings.updateProvider({ api_type })} id="stardust-provider-api-type" />
              <label className="space-y-1"><span>接口地址</span><input aria-label="接口地址" name="stardust-provider-url" value={providerDraft.base_url} onChange={(event) => settings.updateProvider({ base_url: event.target.value })} placeholder="https://…" className={input} /></label>
              <label className="space-y-1 md:col-span-2"><span>API 密钥</span><input aria-label="API 密钥" name="stardust-provider-key" type="password" autoComplete="off" value={providerDraft.api_key} onChange={(event) => settings.updateProvider({ api_key: event.target.value })} className={input} /></label>
              {providerNumber("max_tokens", "默认最大输出", 1, 4294967295)}
              {providerNumber("timeout_seconds", "请求超时（秒）", 1, 4294967295)}
              {providerNumber("temperature", "默认采样温度", 0, 2, 0.05)}
            </fieldset>
            {providerDraft.model_parameters && Object.keys(providerDraft.model_parameters).length > 0 && <p className="text-xs text-zinc-500">此连接已设置的独立模型参数会保留。</p>}
            <button type="button" disabled={locked} onClick={() => void settings.saveProvider()} className={primary}>保存连接</button>
            <div className="border-t border-white/10 pt-4">
              <div className="flex flex-wrap items-end gap-3">
                <button type="button" disabled={locked || settings.catalogBusy} onClick={() => void settings.requestCatalog()} className={button}>{settings.catalogBusy ? "正在读取模型…" : "刷新此连接模型"}</button>
                <label className="min-w-48 flex-1 space-y-1"><span className="text-xs">手动模型 ID</span><input aria-label="手动模型 ID" value={manualModel} disabled={locked || settings.catalogBusy} onChange={(event) => setManualModel(event.target.value)} className={input} /></label>
                <button type="button" disabled={locked || settings.catalogBusy || !manualModel.trim()} onClick={() => void settings.requestCatalog(manualModel)} className={button}>登记模型</button>
              </div>
              <p className="mt-3 text-xs text-zinc-500">{settings.selectedCatalog ? `当前接口有 ${settings.selectedCatalog.models.length} 个模型。` : "当前连接的模型目录尚未读取；接口、密钥或类型改变后请重新刷新。新连接请先保存。"}</p>
              {settings.selectedCatalog && <div className="mt-3 flex flex-wrap gap-2" aria-label="当前接口模型">
                {settings.selectedCatalog.models.map((model) => <span key={model.id} className="rounded-md bg-white/5 px-2 py-1 text-xs text-zinc-400">{model.id}</span>)}
              </div>}
            </div>
          </div>}
        </section>

        {draft && <section className="rounded-3xl border border-violet-300/15 bg-gradient-to-br from-violet-950/25 via-[#160c2b]/50 to-[#0e071c]/80 p-6 shadow-sm" data-stardust-workbench-defaults>
          <div className="flex items-center gap-2">
            <span className="text-violet-300 font-bold">✦</span>
            <h3 className="font-serif text-base font-semibold text-zinc-100">工作区默认设置</h3>
          </div>
          <p className="mt-1.5 text-xs leading-6 text-zinc-400">创建新会话时使用这些默认值。已有会话保留自己的设置；聊天与翻译各自选择模型。</p>
          <fieldset disabled={locked} className="mt-5 grid min-w-0 gap-6 lg:grid-cols-2">
            <div className="space-y-4 rounded-2xl border border-violet-300/10 bg-black/25 p-4.5">
              <h4 className="font-serif text-sm font-semibold text-violet-200/90 flex items-center gap-1.5"><span>◌</span> 普通聊天</h4>
              <StardustModelSetPicker name="stardust-default-chat-model" models={draft.workbench.chat.defaultModels} groups={settings.groups} disabled={locked}
                onChange={(defaultModels) => settings.update({ workbench: { ...draft.workbench, chat: { ...draft.workbench.chat, defaultModels } } })} />
              <label className="block space-y-1.5"><span className="text-xs text-zinc-300">聊天系统提示词</span><textarea aria-label="聊天系统提示词" value={draft.workbench.chat.systemPrompt} rows={4} className={input}
                onChange={(event) => settings.update({ workbench: { ...draft.workbench, chat: { ...draft.workbench.chat, systemPrompt: event.target.value } } })} /></label>
              <label className="block space-y-1.5"><span className="text-xs text-zinc-300">上下文消息数</span><input aria-label="上下文消息数" type="number" min={2} max={200} value={Number.isFinite(draft.workbench.chat.maxContextMessages) ? draft.workbench.chat.maxContextMessages : ""} className={input}
                onChange={(event) => settings.update({ workbench: { ...draft.workbench, chat: { ...draft.workbench.chat, maxContextMessages: integer(event) } } })} /></label>
              <p className="text-xs leading-6 text-zinc-500">只使用当前会话中选定的完整问答。角色卡、篇章提示词和 Lumos 记忆不会加入普通聊天。</p>
            </div>
            <div className="space-y-4 rounded-2xl border border-violet-300/10 bg-black/25 p-4.5">
              <h4 className="font-serif text-sm font-semibold text-violet-200/90 flex items-center gap-1.5"><span>文</span> 翻译</h4>
              <StardustModelSetPicker name="stardust-default-translation-model" models={draft.workbench.translation.defaultModels} groups={settings.groups} disabled={locked}
                onChange={(defaultModels) => settings.update({ workbench: { ...draft.workbench, translation: { ...draft.workbench.translation, defaultModels } } })} />
              {(["sourceLanguage", "targetLanguage"] as const).map((key) => {
                const label = key === "sourceLanguage" ? "默认源语言" : "默认目标语言";
                const current = draft.workbench.translation[key];
                const opts = [
                  ...(key === "sourceLanguage" ? [{ value: "auto", label: "自动识别" }] : []),
                  ...(current && current !== "auto" && !STARDUST_LANGUAGES.some(([code]) => code === current) ? [{ value: current, label: current }] : []),
                  ...STARDUST_LANGUAGES.map(([code, l]) => ({ value: code, label: l })),
                ];
                return (
                  <div key={key} className="block space-y-1.5">
                    <span className="text-xs text-zinc-300">{label}</span>
                    <StardustSelect
                      aria-label={label}
                      value={current}
                      disabled={locked}
                      onChange={(val) => settings.update({ workbench: { ...draft.workbench, translation: { ...draft.workbench.translation, [key]: val } } })}
                      className="w-full"
                      options={opts}
                    />
                  </div>
                );
              })}
            </div>
            <div className="space-y-4 lg:col-span-2 rounded-2xl border border-violet-300/10 bg-black/25 p-4.5">
              <h4 className="font-serif text-sm font-semibold text-violet-200/90 flex items-center gap-1.5"><span>▧</span> 绘图</h4>
              <ModelRouteSelect name="stardust-default-drawing-model" route={draft.workbench.drawing.defaultModel ?? { provider: "", model: "" }}
                groups={settings.groups.map((group) => ({ provider: group.provider, models: group.models.map((model) => ({ id: model.id })) }))}
                optional emptyLabel="每次生成时选择模型" emptyHint="未指定绘图默认模型。" disabled={locked} className={input}
                onChange={(route) => settings.update({ workbench: { ...draft.workbench, drawing: { ...draft.workbench.drawing, defaultModel: route.provider && route.model ? route : null } } })} />
              <p className="text-xs leading-6 text-zinc-500">绘图使用独立模型。所选连接须支持 OpenAI 兼容 Images API；模型和尺寸、质量选项是否可用取决于服务商。</p>
            </div>
            <div className="space-y-4 lg:col-span-2 rounded-2xl border border-violet-300/10 bg-black/25 p-4.5">
              <h4 className="font-serif text-sm font-semibold text-violet-200/90 flex items-center gap-1.5"><span>◇</span> Agent 助手</h4>
              <ModelRouteSelect name="stardust-default-agent-model" route={draft.workbench.agent.defaultModel ?? { provider: "", model: "" }}
                groups={settings.groups} optional emptyLabel="创建助手时选择模型" emptyHint="未指定 Agent 助手默认模型。" disabled={locked} className={input}
                onChange={(route) => settings.update({ workbench: { ...draft.workbench, agent: { ...draft.workbench.agent, defaultModel: route.provider && route.model ? { ...draft.workbench.agent.defaultModel, ...route } : null } } })} />
              <p className="text-xs leading-6 text-zinc-500">仅用于创建新的 Stardust 助手。已有助手保留自己的模型、提示词和工具选择；Lumos 的活跃 Agent 不会改变。</p>
            </div>
            <div className="space-y-4 lg:col-span-2 rounded-2xl border border-violet-300/10 bg-black/25 p-4.5">
              <h4 className="font-serif text-sm font-semibold text-violet-200/90 flex items-center gap-1.5"><span>⌘</span> Agent Code</h4>
              <StardustCodeDefaultPlugin value={draft.workbench.code.defaultPluginId} disabled={locked} className={input}
                onChange={(defaultPluginId) => settings.update({ workbench: { ...draft.workbench, code: { ...draft.workbench.code, defaultPluginId } } })} />
              <ModelRouteSelect name="stardust-default-code-model" route={draft.workbench.code.defaultModel ?? { provider: "", model: "" }}
                groups={settings.groups.map((group) => ({ provider: group.provider, models: group.models.map((model) => ({ id: model.id })) }))}
                optional emptyLabel="准备编码会话时选择模型" emptyHint="未指定编码默认模型。" disabled={locked} className={input}
                onChange={(route) => settings.update({ workbench: { ...draft.workbench, code: { ...draft.workbench.code, defaultModel: route.provider && route.model ? route : null } } })} />
              <label className="block space-y-1.5"><span className="text-xs text-zinc-300">默认编码推理选项</span><input aria-label="默认编码推理选项" value={draft.workbench.code.defaultReasoning ?? ""} className={input}
                onChange={(event) => settings.update({ workbench: { ...draft.workbench, code: { ...draft.workbench.code, defaultReasoning: event.target.value || null } } })} /></label>
              <p className="text-xs leading-6 text-zinc-500">仅填入新编码会话的表单。留空采用插件默认推理选项，可用选项以插件实际返回为准；不会启动或安装插件。</p>
            </div>
          </fieldset>
        </section>}

        {draft && <section className="rounded-3xl border border-violet-300/15 bg-gradient-to-br from-violet-950/25 via-[#160c2b]/50 to-[#0e071c]/80 p-6 shadow-sm">
          <div className="flex items-center gap-2">
            <span className="text-violet-300 font-bold">✦</span>
            <h3 className="font-serif text-base font-semibold text-zinc-100">篇章默认模型</h3>
          </div>
          <p className="mt-1.5 text-xs leading-6 text-zinc-400">用于演绎篇章。Lumos 的模型路由在自己的设置中管理；其他工作区使用各自的模型设置。</p>
          <fieldset disabled={locked} className="mt-5 grid min-w-0 gap-4 md:grid-cols-2">
            <div className="rounded-2xl border border-violet-300/10 bg-black/25 p-4"><span className="mb-2 block text-xs font-medium text-zinc-300">篇章主模型</span><ModelRouteSelect name="stardust-model-primary" route={draft.modelPrimary} groups={settings.groups} className={input}
              onChange={(route) => settings.update({ modelPrimary: { ...draft.modelPrimary, ...route } })} /></div>
            <div className="rounded-2xl border border-violet-300/10 bg-black/25 p-4"><span className="mb-2 block text-xs font-medium text-zinc-300">篇章备用模型</span><ModelRouteSelect name="stardust-model-backup" route={draft.modelBackup ?? { provider: "", model: "" }} groups={settings.groups} optional className={input}
              onChange={(route) => settings.update({ modelBackup: route.provider ? { ...draft.modelBackup, ...route } : null })} /></div>
          </fieldset>
          <details className="mt-5 rounded-2xl border border-violet-300/10 bg-black/20 p-4">
            <summary className="cursor-pointer font-serif text-sm font-semibold text-violet-200/90 hover:text-white transition-colors">篇章默认偏好</summary>
            <fieldset disabled={locked} className="mt-4 grid min-w-0 gap-4 md:grid-cols-2 lg:grid-cols-3">
              <label className="space-y-1.5 md:col-span-2 lg:col-span-3"><span className="text-xs text-zinc-300">默认角色设定</span><textarea aria-label="默认角色设定" name="stardust-default-persona" value={draft.persona} onChange={(event) => settings.update({ persona: event.target.value })} rows={4} className={input} /></label>
              {directorSelect("initiative", "角色主动性", [["restrained", "克制"], ["natural", "自然"], ["active", "主动推进"]])}
              {directorSelect("pace", "篇章节奏", [["slow", "慢节奏"], ["natural", "自然"], ["fast", "快速推进"]])}
              {directorSelect("narration", "叙述密度", [["dialogue_only", "只保留台词"], ["light", "轻叙述"], ["novel", "小说感"]])}
              {directorSelect("perspective", "叙述视角", [["first_person", "第一人称"], ["second_person", "第二人称"], ["third_person", "第三人称"]])}
              {defaultNumber("maxBeats", "每轮最大段数", 1, 8)}
              {defaultNumber("speechLookahead", "语音前瞻", 1, 3)}
              {defaultNumber("worldBookMaxEntries", "世界书条目上限", 0, 16)}
              {defaultNumber("worldBookMaxChars", "世界书字符上限", 0, 6000)}
              {defaultNumber("styleExampleMax", "风格示例上限", 0, 4)}
              <label className="flex items-center gap-2 text-xs text-zinc-200"><input aria-label="篇章语音" type="checkbox" checked={draft.voiceEnabled} onChange={(event) => settings.update({ voiceEnabled: event.target.checked })} className="h-4 w-4 rounded accent-violet-500" />篇章语音</label>
              <label className="flex items-center gap-2 text-xs text-zinc-200"><input aria-label="允许补全低风险用户动作" type="checkbox" checked={draft.director.allowUserActions} onChange={(event) => settings.updateDirector({ allowUserActions: event.target.checked })} className="h-4 w-4 rounded accent-violet-500" />允许补全低风险用户动作</label>
            </fieldset>
            <p className="mt-3 text-xs leading-6 text-zinc-500">角色卡、世界书和高级提示词在篇章设置中检查与确认。全局保存会保留其配置。</p>
          </details>
          <button type="button" disabled={locked} onClick={() => void settings.saveDefaults()} className={`${primary} mt-5`}>保存全部默认设置</button>
        </section>}
      </div>
    </section>
  );
}
