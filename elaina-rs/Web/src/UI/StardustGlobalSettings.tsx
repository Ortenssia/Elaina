import { useCallback, useEffect, useRef, useState, type ChangeEvent } from "react";
import { useStardustSettings } from "../Service/useStardustSettings";
import type { ConversationDirectorSettings } from "../Service/tts";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";
import { ProviderApiField } from "./Settings/ProviderApiField";
import StardustModelSetPicker from "./StardustModelSetPicker";
import { STARDUST_LANGUAGES } from "../Service/stardustLanguages";
import StardustMcpServers from "./StardustMcpServers";
import StardustBackupSettings from "./StardustBackupSettings";
import StardustShortcutSettings from "./StardustShortcutSettings";
import StardustQuickAskSettings from "./StardustQuickAskSettings";
import { quickAskConfigError } from "../Service/quickAskTypes";
import { stardustBackupConfigError } from "../Service/stardustBackupTypes";
import { Select } from "./ui/select";
import { Switch } from "./ui/switch";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";
import { StardustIcon } from "./ui/stardust-icons";

const integer = (event: ChangeEvent<HTMLInputElement>) => event.target.value === "" ? NaN : Number(event.target.value);

export default function StardustGlobalSettings({ onBusyChange }: { onBusyChange?: (busy: boolean) => void }) {
  const busyReasons = useRef(new Set<string>());
  const busyCallback = useRef(onBusyChange);
  busyCallback.current = onBusyChange;
  const [backupBusy, setBackupBusy] = useState(false);
  const reportBusy = useCallback((reason: string, busy: boolean) => {
    if (busy) busyReasons.current.add(reason); else busyReasons.current.delete(reason);
    busyCallback.current?.(busyReasons.current.size > 0);
  }, []);
  const settingsBusyChanged = useCallback((busy: boolean) => reportBusy("settings", busy), [reportBusy]);
  const backupBusyChanged = useCallback((busy: boolean) => { setBackupBusy(busy); reportBusy("backup", busy); }, [reportBusy]);
  useEffect(() => () => { busyReasons.current.clear(); busyCallback.current?.(false); }, []);
  const settings = useStardustSettings(settingsBusyChanged);
  const [manualModel, setManualModel] = useState("");
  const { draft, providerDraft } = settings;
  const locked = settings.loading || settings.saving || backupBusy;
  const providerSaved = Object.prototype.hasOwnProperty.call(settings.providers, settings.providerId);
  const providerNumber = (key: "max_tokens" | "timeout_seconds" | "temperature", label: string, min: number, max: number, step = 1) => (
    <label className="space-y-1.5" key={key}>
      <span className="text-xs text-zinc-300">{label}</span>
      <Input aria-label={label} name={`stardust-provider-${key}`} type="number" min={min} max={max} step={step}
        value={Number.isFinite(providerDraft?.[key]) ? providerDraft![key] : ""} disabled={locked}
        onChange={(event) => settings.updateProvider({ [key]: integer(event) })} />
    </label>
  );
  const defaultNumber = (key: "maxBeats" | "speechLookahead" | "worldBookMaxEntries" | "worldBookMaxChars" | "styleExampleMax", label: string, min: number, max: number) => (
    <label className="space-y-1.5" key={key}>
      <span className="text-xs text-zinc-300">{label}</span>
      <Input aria-label={label} name={`stardust-default-${key}`} type="number" min={min} max={max}
        value={Number.isFinite(draft?.[key]) ? draft![key] : ""} disabled={locked}
        onChange={(event) => settings.update({ [key]: integer(event) })} />
    </label>
  );
  const directorSelect = <K extends keyof Pick<ConversationDirectorSettings, "initiative" | "pace" | "narration" | "perspective">>(key: K, label: string, options: [ConversationDirectorSettings[K], string][]) => (
    <div className="space-y-1.5" key={key}>
      <span className="text-xs text-zinc-300">{label}</span>
      <Select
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
      <div className="mx-auto max-w-5xl space-y-5">
        <div className="flex flex-wrap items-start justify-between gap-3 border-b border-line pb-4">
          <div>
            <div className="inline-flex items-center gap-1.5 rounded-md border border-line bg-white/[0.03] px-2.5 py-0.5 text-[11px] font-medium text-zinc-400 mb-1.5">
              <StardustIcon glyph="⚙" className="h-3.5 w-3.5 text-accent" /> 全局枢纽
            </div>
            <h2 className="text-xl font-semibold tracking-tight text-zinc-100">全局设置</h2>
            <p className="mt-1 text-xs leading-5 text-zinc-400">共享连接供各工作区选择；篇章的模型与演绎偏好单独保存。</p>
          </div>
          <Button disabled={locked} onClick={() => void settings.reload()}>重新读取配置</Button>
        </div>
        <p role="status" aria-live="polite" className="min-h-5 text-xs leading-5 text-violet-300">{settings.message || (settings.loading ? "正在读取平台设置…" : "编辑后请保存对应部分。")}</p>

        <section className="rounded-xl border border-line bg-surface-raised/85 p-5">
          <div className="flex items-center gap-2">
            <StardustIcon glyph="✦" className="h-4 w-4 text-accent" />
            <h3 className="text-sm font-semibold text-zinc-100">连接与模型目录</h3>
          </div>
          <p className="mt-1 text-xs leading-5 text-zinc-400">连接凭据和请求参数属于共享服务。修改已有连接会影响所有选择该连接的工作区，包括 Lumos。</p>
          <div className="mt-4 flex flex-wrap items-end gap-3">
            <label className="min-w-48 flex-1 space-y-1"><span className="text-xs text-zinc-300">已保存的连接</span>
              <Select
                aria-label="已保存的连接"
                value={providerSaved ? settings.providerId : ""}
                disabled={locked}
                onChange={(val) => settings.selectProvider(val)}
                placeholder="选择连接"
                options={[
                  { value: "", label: "选择连接", disabled: true },
                  ...Object.keys(settings.providers).map((id) => ({ value: id, label: id })),
                ]}
              />
            </label>
            <label className="min-w-48 flex-1 space-y-1"><span className="text-xs text-zinc-300">新连接标识</span>
              <Input aria-label="新连接标识" value={settings.newProviderId} disabled={locked}
                onChange={(event) => settings.setNewProviderId(event.target.value)} placeholder="例如 MyProvider" />
            </label>
            <Button disabled={locked} onClick={settings.createProvider}>添加连接</Button>
          </div>

          {providerDraft && <div className="mt-4 space-y-4 rounded-lg border border-line bg-black/25 p-4" data-stardust-provider={settings.providerId}>
            <div className="text-xs font-semibold text-violet-200">{settings.providerId}{!providerSaved && " · 尚未保存"}</div>
            <fieldset disabled={locked} className="grid min-w-0 gap-3.5 md:grid-cols-2">
              <ProviderApiField value={providerDraft.api_type} onChange={(api_type) => settings.updateProvider({ api_type })} id="stardust-provider-api-type" />
              <label className="space-y-1"><span className="text-xs text-zinc-300">接口地址</span><Input aria-label="接口地址" name="stardust-provider-url" value={providerDraft.base_url} onChange={(event) => settings.updateProvider({ base_url: event.target.value })} placeholder="https://…" /></label>
              <label className="space-y-1 md:col-span-2"><span className="text-xs text-zinc-300">API 密钥</span><Input aria-label="API 密钥" name="stardust-provider-key" type="password" autoComplete="off" value={providerDraft.api_key} onChange={(event) => settings.updateProvider({ api_key: event.target.value })} /></label>
              {providerNumber("max_tokens", "默认最大输出", 1, 4294967295)}
              {providerNumber("timeout_seconds", "请求超时（秒）", 1, 4294967295)}
              {providerNumber("temperature", "默认采样温度", 0, 2, 0.05)}
            </fieldset>
            {providerDraft.model_parameters && Object.keys(providerDraft.model_parameters).length > 0 && <p className="text-xs text-zinc-500">此连接已设置的独立模型参数会保留。</p>}
            <Button variant="primary" disabled={locked} onClick={() => void settings.saveProvider()}>保存连接</Button>
            <div className="border-t border-line pt-4">
              <div className="flex flex-wrap items-end gap-3">
                <Button disabled={locked || settings.catalogBusy} onClick={() => void settings.requestCatalog()}>{settings.catalogBusy ? "正在读取模型…" : "刷新此连接模型"}</Button>
                <label className="min-w-48 flex-1 space-y-1"><span className="text-xs text-zinc-300">手动模型 ID</span><Input aria-label="手动模型 ID" value={manualModel} disabled={locked || settings.catalogBusy} onChange={(event) => setManualModel(event.target.value)} /></label>
                <Button disabled={locked || settings.catalogBusy || !manualModel.trim()} onClick={() => void settings.requestCatalog(manualModel)}>登记模型</Button>
              </div>
              <p className="mt-3 text-xs text-zinc-500">{settings.selectedCatalog ? `当前接口有 ${settings.selectedCatalog.models.length} 个模型。` : "当前连接的模型目录尚未读取；接口、密钥或类型改变后请重新刷新。新连接请先保存。"}</p>
              {settings.selectedCatalog && <div className="mt-2.5 flex flex-wrap gap-1.5" aria-label="当前接口模型">
                {settings.selectedCatalog.models.map((model) => <span key={model.id} className="rounded-md border border-line bg-white/[0.03] px-2 py-0.5 font-mono text-[11px] text-zinc-300">{model.id}</span>)}
              </div>}
            </div>
          </div>}
        </section>

        {draft && <section className="rounded-xl border border-line bg-surface-raised/85 p-5" data-stardust-workbench-defaults>
          <div className="flex items-center gap-2">
            <StardustIcon glyph="✦" className="h-4 w-4 text-accent" />
            <h3 className="text-sm font-semibold text-zinc-100">工作区默认设置</h3>
          </div>
          <p className="mt-1 text-xs leading-5 text-zinc-400">创建新会话时使用这些默认值。已有会话保留自己的设置；聊天与翻译各自选择模型。</p>
          <fieldset disabled={locked} className="mt-4 grid min-w-0 gap-4 lg:grid-cols-2">
            <div className="space-y-3.5 rounded-lg border border-line bg-black/25 p-4">
              <h4 className="text-xs font-semibold text-zinc-200 flex items-center gap-1.5"><StardustIcon glyph="◌" className="h-3.5 w-3.5 text-accent" /> 普通聊天</h4>
              <StardustModelSetPicker name="stardust-default-chat-model" models={draft.workbench.chat.defaultModels} groups={settings.groups} disabled={locked}
                onChange={(defaultModels) => settings.update({ workbench: { ...draft.workbench, chat: { ...draft.workbench.chat, defaultModels } } })} />
              <label className="block space-y-1.5"><span className="text-xs text-zinc-300">聊天系统提示词</span><Textarea aria-label="聊天系统提示词" value={draft.workbench.chat.systemPrompt} rows={4}
                onChange={(event) => settings.update({ workbench: { ...draft.workbench, chat: { ...draft.workbench.chat, systemPrompt: event.target.value } } })} /></label>
              <label className="block space-y-1.5"><span className="text-xs text-zinc-300">上下文消息数</span><Input aria-label="上下文消息数" type="number" min={2} max={200} value={Number.isFinite(draft.workbench.chat.maxContextMessages) ? draft.workbench.chat.maxContextMessages : ""}
                onChange={(event) => settings.update({ workbench: { ...draft.workbench, chat: { ...draft.workbench.chat, maxContextMessages: integer(event) } } })} /></label>
              <p className="text-xs leading-5 text-zinc-500">只使用当前会话中选定的完整问答。角色卡、篇章提示词和 Lumos 记忆不会加入普通聊天。</p>
            </div>
            <div className="space-y-3.5 rounded-lg border border-line bg-black/25 p-4">
              <h4 className="text-xs font-semibold text-zinc-200 flex items-center gap-1.5"><StardustIcon glyph="文" className="h-3.5 w-3.5 text-accent" /> 翻译</h4>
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
                    <Select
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
            <div className="space-y-3.5 lg:col-span-2 rounded-lg border border-line bg-black/25 p-4">
              <h4 className="text-xs font-semibold text-zinc-200 flex items-center gap-1.5"><StardustIcon glyph="▧" className="h-3.5 w-3.5 text-accent" /> 绘图</h4>
              <ModelRouteSelect name="stardust-default-drawing-model" route={draft.workbench.drawing.defaultModel ?? { provider: "", model: "" }}
                groups={settings.groups.map((group) => ({ provider: group.provider, models: group.models.map((model) => ({ id: model.id })) }))}
                optional emptyLabel="每次生成时选择模型" emptyHint="未指定绘图默认模型。" disabled={locked}
                onChange={(route) => settings.update({ workbench: { ...draft.workbench, drawing: { ...draft.workbench.drawing, defaultModel: route.provider && route.model ? route : null } } })} />
              <p className="text-xs leading-5 text-zinc-500">绘图使用独立模型。所选连接须支持 OpenAI 兼容 Images API；模型和尺寸、质量选项是否可用取决于服务商。</p>
            </div>
            <div className="space-y-3.5 lg:col-span-2 rounded-lg border border-line bg-black/25 p-4">
              <h4 className="text-xs font-semibold text-zinc-200 flex items-center gap-1.5"><StardustIcon glyph="⌘" className="h-3.5 w-3.5 text-accent" /> 编码中枢</h4>
              <div className="grid gap-3 md:grid-cols-2">
                <label className="block space-y-1.5"><span className="text-xs text-zinc-300">同时进行的运行数（1–8）</span><Input aria-label="同时进行的编码运行数" type="number" min={1} max={8} step={1} value={draft.workbench.hub.maxParallelRuns} disabled={locked}
                  onChange={(event) => settings.update({ workbench: { ...draft.workbench, hub: { ...draft.workbench.hub, maxParallelRuns: Math.round(Number(event.target.value)) } } })} /></label>
                <label className="block space-y-1.5"><span className="text-xs text-zinc-300">每轮最长时间（分钟，5–480）</span><Input aria-label="编码每轮最长时间" type="number" min={5} max={480} step={1} value={draft.workbench.hub.turnTimeoutMinutes} disabled={locked}
                  onChange={(event) => settings.update({ workbench: { ...draft.workbench, hub: { ...draft.workbench.hub, turnTimeoutMinutes: Math.round(Number(event.target.value)) } } })} /></label>
              </div>
              <p className="text-xs leading-5 text-zinc-500">超出数量的运行会排队，前面的结束后自动开始；追问不受这个限制。一轮超过时间会被停止。</p>
            </div>
          </fieldset>
        </section>}

        <StardustMcpServers />

        {draft && <StardustQuickAskSettings config={draft.workbench.quickAsk} disabled={locked}
          onChange={(quickAsk) => settings.update({ workbench: { ...draft.workbench, quickAsk } })} />}

        <StardustShortcutSettings />

        {draft && <StardustBackupSettings config={draft.workbench.backup} disabled={settings.loading || settings.saving}
          onBusyChange={backupBusyChanged} onChange={(backup) => settings.update({ workbench: { ...draft.workbench, backup } })} />}

        {draft && <section className="rounded-xl border border-line bg-surface-raised/85 p-5">
          <div className="flex items-center gap-2">
            <StardustIcon glyph="✦" className="h-4 w-4 text-accent" />
            <h3 className="text-sm font-semibold text-zinc-100">篇章默认模型</h3>
          </div>
          <p className="mt-1 text-xs leading-5 text-zinc-400">用于演绎篇章。Lumos 的模型路由在自己的设置中管理；其他工作区使用各自的模型设置。</p>
          <fieldset disabled={locked} className="mt-4 grid min-w-0 gap-3.5 md:grid-cols-2">
            <div className="rounded-lg border border-line bg-black/25 p-4"><span className="mb-2 block text-xs font-medium text-zinc-300">篇章主模型</span><ModelRouteSelect name="stardust-model-primary" route={draft.modelPrimary} groups={settings.groups}
              onChange={(route) => settings.update({ modelPrimary: { ...draft.modelPrimary, ...route } })} /></div>
            <div className="rounded-lg border border-line bg-black/25 p-4"><span className="mb-2 block text-xs font-medium text-zinc-300">篇章备用模型</span><ModelRouteSelect name="stardust-model-backup" route={draft.modelBackup ?? { provider: "", model: "" }} groups={settings.groups} optional
              onChange={(route) => settings.update({ modelBackup: route.provider ? { ...draft.modelBackup, ...route } : null })} /></div>
          </fieldset>
          <details className="mt-4 rounded-lg border border-line bg-black/20 p-4">
            <summary className="cursor-pointer text-xs font-semibold text-zinc-200 hover:text-white transition-colors">篇章默认偏好</summary>
            <fieldset disabled={locked} className="mt-4 grid min-w-0 gap-3.5 md:grid-cols-2 lg:grid-cols-3">
              <label className="space-y-1.5 md:col-span-2 lg:col-span-3"><span className="text-xs text-zinc-300">默认角色设定</span><Textarea aria-label="默认角色设定" name="stardust-default-persona" value={draft.persona} onChange={(event) => settings.update({ persona: event.target.value })} rows={4} /></label>
              {directorSelect("initiative", "角色主动性", [["restrained", "克制"], ["natural", "自然"], ["active", "主动推进"]])}
              {directorSelect("pace", "篇章节奏", [["slow", "慢节奏"], ["natural", "自然"], ["fast", "快速推进"]])}
              {directorSelect("narration", "叙述密度", [["dialogue_only", "只保留台词"], ["light", "轻叙述"], ["novel", "小说感"]])}
              {directorSelect("perspective", "叙述视角", [["first_person", "第一人称"], ["second_person", "第二人称"], ["third_person", "第三人称"]])}
              {defaultNumber("maxBeats", "每轮最大段数", 1, 8)}
              {defaultNumber("speechLookahead", "语音前瞻", 1, 3)}
              {defaultNumber("worldBookMaxEntries", "世界书条目上限", 0, 16)}
              {defaultNumber("worldBookMaxChars", "世界书字符上限", 0, 6000)}
              {defaultNumber("styleExampleMax", "风格示例上限", 0, 4)}
              <label className="flex items-center gap-2 text-xs text-zinc-200"><Switch aria-label="篇章语音" checked={draft.voiceEnabled} onCheckedChange={(checked) => settings.update({ voiceEnabled: checked })} />篇章语音</label>
              <label className="flex items-center gap-2 text-xs text-zinc-200"><Switch aria-label="允许补全低风险用户动作" checked={draft.director.allowUserActions} onCheckedChange={(checked) => settings.updateDirector({ allowUserActions: checked })} />允许补全低风险用户动作</label>
            </fieldset>
            <p className="mt-3 text-xs leading-5 text-zinc-500">角色卡、世界书和高级提示词在篇章设置中检查与确认。全局保存会保留其配置。</p>
          </details>
          <Button variant="primary" className="mt-4" disabled={locked || Boolean(stardustBackupConfigError(draft.workbench.backup) || quickAskConfigError(draft.workbench.quickAsk))} onClick={() => void settings.saveDefaults()}>保存全部默认设置</Button>
        </section>}
      </div>
    </section>
  );
}
