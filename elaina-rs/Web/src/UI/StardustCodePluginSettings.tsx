import { useState } from "react";
import type { useStardustCode } from "../Service/useStardustCode";
import { blankStardustCodeConfig } from "../Service/useStardustCode";
import type { StardustCodeCustomRegisterRequest } from "../Service/stardustCodeTypes";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";

export const codeInput = "w-full min-w-0 rounded-xl border border-white/10 bg-black/40 px-3.5 py-2.5 text-sm text-zinc-100 placeholder-zinc-500 shadow-inner outline-none transition focus:border-purple-400/50 focus:bg-black/60 focus:ring-1 focus:ring-purple-400/30 disabled:opacity-40";
export const codeButton = "inline-flex items-center justify-center rounded-xl border border-white/10 bg-white/[0.04] px-3.5 py-2 text-xs font-medium text-zinc-200 shadow-sm backdrop-blur-sm transition hover:border-purple-400/30 hover:bg-white/[0.08] hover:text-white active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40";
export const codePrimary = `${codeButton} border-purple-400/40 bg-gradient-to-r from-purple-600 to-indigo-600 text-white font-medium hover:from-purple-500 hover:to-indigo-500 shadow-lg shadow-purple-950/30`;
export type StardustCodeController = ReturnType<typeof useStardustCode>;
const installationLabels = { installing: "正在安装或检查", ready: "安装就绪", failed: "安装或检查失败", removing: "正在移除" };

export default function StardustCodePluginSettings({ code }: { code: StardustCodeController }) {
  const plugin = code.plugins.find((item) => item.id === code.pluginId), entry = code.catalog.find((item) => item.id === code.pluginId);
  const [removeConfirm, setRemoveConfirm] = useState(false), [customArgs, setCustomArgs] = useState("[]"), [customError, setCustomError] = useState("");
  const [custom, setCustom] = useState<StardustCodeCustomRegisterRequest>({ id: "", name: "", expectedRevision: null, launch: { executable: "", args: [], credentialEnvironmentKey: null, endpointEnvironmentKey: null, modelOptionValue: null }, config: blankStardustCodeConfig() });
  const config = code.pluginDraft.config;
  const customLaunchField = (key: "executable" | "credentialEnvironmentKey" | "endpointEnvironmentKey" | "modelOptionValue", label: string) => <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">{label}</span><input aria-label={label} value={custom.launch[key] ?? ""} className={codeInput} onChange={(event) => setCustom({ ...custom, launch: { ...custom.launch, [key]: event.target.value || (key === "executable" ? "" : null) } })} /></label>;
  const register = async () => {
    setCustomError("");
    try { const args: unknown = JSON.parse(customArgs); if (!Array.isArray(args) || args.some((arg) => typeof arg !== "string")) throw new Error("参数须为 JSON 字符串数组。"); await code.registerCustom({ ...custom, launch: { ...custom.launch, args } }); }
    catch (error) { setCustomError(String(error)); }
  };
  return <div data-stardust-code-plugins className="space-y-6">
    <section className="rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md">
      <h3 className="flex items-center gap-2 text-base font-semibold tracking-wide text-zinc-100">
        <span className="text-purple-400">✦</span> 插件运行环境
      </h3>
      <fieldset disabled={code.busy} className="mt-4.5 grid gap-4 sm:grid-cols-2">
        {(["nodeExecutable", "npmExecutable"] as const).map((key) => <label key={key} className="space-y-1.5"><span className="text-xs font-medium text-zinc-300">{key === "nodeExecutable" ? "Node 可执行文件" : "npm 可执行文件"}</span><input aria-label={key === "nodeExecutable" ? "Node 可执行文件" : "npm 可执行文件"} value={code.runtime[key] ?? ""} onChange={(event) => code.setRuntime({ ...code.runtime, [key]: event.target.value || null })} className={codeInput} /></label>)}
        <p className="text-xs leading-6 text-zinc-400 sm:col-span-2">留空从运行环境发现 Node 与 npm。托管插件需要 Node 22.19 或以上；检查不会安装或启动编码任务。</p>
        <button type="button" onClick={() => void code.discoverRuntime()} className={codeButton}>检查 Node 与 npm</button>
      </fieldset>
      {code.discovery && <div data-code-runtime-result className="mt-4 space-y-2 rounded-xl border border-white/5 bg-black/20 p-3.5 text-xs"><p className={code.discovery.ready ? "font-semibold text-emerald-300" : "font-semibold text-rose-300"}>{code.discovery.ready ? "运行环境可用" : "运行环境不可用"}</p><p className="break-all font-mono text-[11px] text-zinc-400">Node {code.discovery.nodeVersion ?? "未知"} · {code.discovery.nodeExecutable ?? "未发现"}</p><p className="break-all font-mono text-[11px] text-zinc-400">npm {code.discovery.npmVersion ?? "未知"} · {code.discovery.npmExecutable ?? "未发现"}</p>{code.discovery.diagnostic && <p className="text-rose-300">{code.discovery.diagnostic}</p>}</div>}
    </section>
    <section className="rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md">
      <h3 className="flex items-center gap-2 text-base font-semibold tracking-wide text-zinc-100">
        <span className="text-purple-400">✦</span> 安装、检查与启用
      </h3>
      <fieldset disabled={code.busy} className="mt-4.5 space-y-4.5">
        <label className="block space-y-1.5"><span className="text-xs font-medium text-zinc-300">编码插件</span><select aria-label="编码插件" value={code.pluginId} onChange={(event) => { code.selectPlugin(event.target.value); setRemoveConfirm(false); }} className={codeInput}><option value="">请选择插件</option>
          {code.catalog.map((item) => <option key={item.id} value={item.id}>{item.name} · {item.version}</option>)}
          {code.plugins.filter((item) => !code.catalog.some((row) => row.id === item.id)).map((item) => <option key={item.id} value={item.id}>{item.name} · 自定义 ACP</option>)}
          {code.pluginId && !code.catalog.some((item) => item.id === code.pluginId) && !plugin && <option value={code.pluginId} disabled>已保存的插件暂不可用</option>}
        </select></label>
        {entry && <p className="text-xs leading-6 text-zinc-400">安装固定版本 {entry.package}@{entry.version}，禁用包安装脚本，并检查实际入口与协议。</p>}
        {(entry?.kind === "deepseek_acp" || plugin?.kind === "deepseek_acp") && <p data-code-dsh-filesystem-notice className="rounded-xl border border-amber-500/20 bg-amber-950/20 p-3 text-xs leading-6 text-amber-200">DeepSeek Harness 0.2.0-rc.2 的内置 write 新建文件需要支持硬链接的文件系统。exFAT 工作区可显式使用原生 pwsh/bash 工具写入，或改用支持硬链接的工作区。</p>}
        {plugin ? <div data-code-plugin-state={plugin.id} className="space-y-2 rounded-xl border border-white/5 bg-black/20 p-3.5 text-xs"><p className={plugin.installationStatus === "failed" ? "font-semibold text-rose-300" : "font-semibold text-purple-200"}>{installationLabels[plugin.installationStatus]} · v{plugin.revision}{plugin.enabled ? " · 已启用" : " · 未启用"}</p>
          {plugin.probe && <p className="break-words font-mono text-[11px] text-zinc-400">协议 {plugin.probe.protocol} · {plugin.probe.ready ? "实际检查通过" : "实际检查未通过"}{plugin.probe.packageVersion ? ` · ${plugin.probe.packageVersion}` : ""}</p>}
          {plugin.error && <p className="whitespace-pre-wrap text-rose-300">{plugin.error}</p>}{plugin.probe?.diagnostic && <p className="whitespace-pre-wrap text-rose-300">{plugin.probe.diagnostic}</p>}
        </div> : code.pluginId && <p className="text-xs text-zinc-500">此插件尚未安装。</p>}
        <div className="flex flex-wrap gap-2.5">{entry && entry.kind !== "custom_acp" && <button type="button" disabled={plugin?.installationStatus === "installing" || plugin?.installationStatus === "removing"} onClick={() => void code.install()} className={codePrimary}>{plugin ? "重新安装固定版本" : "安装固定版本"}</button>}
          <button type="button" onClick={() => void code.refreshPlugins()} className={codeButton}>刷新插件状态</button>
          {plugin && <><button type="button" onClick={() => void code.probePlugin()} className={codeButton}>检查插件协议</button><button type="button" onClick={code.rereadPlugin} className={codeButton}>重新读取插件配置</button><button type="button" onClick={() => setRemoveConfirm(true)} className={`${codeButton} border-rose-500/30 text-rose-300 hover:bg-rose-500/10`}>移除插件</button></>}
        </div>
        {plugin && <div className="space-y-4 border-t border-white/10 pt-4.5">
          <label className="flex items-center gap-2.5 text-xs font-medium text-zinc-200 cursor-pointer"><input aria-label="启用编码插件" type="checkbox" checked={code.pluginDraft.enabled} onChange={(event) => code.setPluginDraft({ enabled: event.target.checked })} className="rounded accent-purple-500" />启用此编码插件</label>
          <ModelRouteSelect name="stardust-code-plugin-default-model" route={config.defaultRoute ?? { provider: "", model: "" }} groups={code.groups} optional emptyLabel="准备会话时选择模型" className={codeInput} onChange={(route) => code.setPluginDraft({ config: { ...config, defaultRoute: route.provider && route.model ? route : null } })} />
          <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">插件默认推理选项</span><input aria-label="插件默认推理选项" value={config.defaultReasoning ?? ""} className={codeInput} onChange={(event) => code.setPluginDraft({ config: { ...config, defaultReasoning: event.target.value || null } })} /></label>
          <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">每轮超时（秒）</span><input aria-label="每轮超时（秒）" type="number" min={1} value={Number.isFinite(config.turnTimeoutSeconds) ? config.turnTimeoutSeconds : ""} className={codeInput} onChange={(event) => code.setPluginDraft({ config: { ...config, turnTimeoutSeconds: event.target.value ? Number(event.target.value) : NaN } })} /></label>
          <label className="flex items-center gap-2.5 text-xs font-medium text-zinc-200 cursor-pointer"><input aria-label="允许项目插件资源" type="checkbox" checked={config.projectResources} onChange={(event) => code.setPluginDraft({ config: { ...config, projectResources: event.target.checked } })} className="rounded accent-purple-500" />允许加载项目插件资源</label>
          <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">额外环境变量名称（每行一个）</span><textarea aria-label="额外环境变量名称" rows={3} value={config.inheritedEnvironmentKeys.join("\n")} className={codeInput} onChange={(event) => code.setPluginDraft({ config: { ...config, inheritedEnvironmentKeys: event.target.value.split("\n").filter(Boolean) } })} /></label>
          <p className="text-xs leading-6 text-zinc-400">只保存变量名称。密钥来自当前共享连接，运行时读取；安装不会自动启用插件。禁用插件会停止正在使用它的进程，保留工作区与历史。</p>
          <button type="button" onClick={() => void code.savePlugin()} className={codePrimary}>保存插件配置</button>
          {plugin.kind === "custom_acp" && <button type="button" className={codeButton} onClick={() => { setCustom({ id: plugin.id, name: plugin.name, expectedRevision: plugin.revision, launch: structuredClone(plugin.customLaunch!), config: structuredClone(plugin.config) }); setCustomArgs(JSON.stringify(plugin.customLaunch?.args ?? [])); }}>读取自定义启动配置</button>}
        </div>}
        {removeConfirm && <div role="alert" className="flex flex-wrap items-center gap-3 rounded-xl border border-rose-500/30 bg-rose-950/25 p-3.5 text-xs text-rose-200"><span>移除插件？正在使用它的会话须先停止，历史会保留。</span><button type="button" className={`${codeButton} border-rose-500/40 bg-rose-500/20 text-rose-200`} onClick={() => void code.removePlugin().then((success) => { if (success) setRemoveConfirm(false); })}>确认移除插件</button><button type="button" className={codeButton} onClick={() => setRemoveConfirm(false)}>保留插件</button></div>}
      </fieldset>
    </section>
    <details className="rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md transition hover:border-purple-400/20"><summary className="cursor-pointer text-base font-semibold tracking-wide text-zinc-100">添加或更新自定义 ACP 插件</summary>
      <fieldset disabled={code.busy} className="mt-4.5 space-y-4">
        <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">自定义插件 ID</span><input aria-label="自定义插件 ID" value={custom.id} className={codeInput} onChange={(event) => setCustom({ ...custom, id: event.target.value, expectedRevision: null })} /></label>
        <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">自定义插件名称</span><input aria-label="自定义插件名称" value={custom.name} className={codeInput} onChange={(event) => setCustom({ ...custom, name: event.target.value })} /></label>
        {customLaunchField("executable", "ACP 可执行文件")}
        <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">启动参数（JSON 数组）</span><textarea aria-label="启动参数（JSON 数组）" rows={3} value={customArgs} className={codeInput} onChange={(event) => setCustomArgs(event.target.value)} /></label>
        {customLaunchField("credentialEnvironmentKey", "密钥环境变量名称")}{customLaunchField("endpointEnvironmentKey", "接口环境变量名称")}
        <ModelRouteSelect name="stardust-code-custom-model" route={custom.config.defaultRoute ?? { provider: "", model: "" }} groups={code.groups} className={codeInput} onChange={(route) => setCustom({ ...custom, config: { ...custom.config, defaultRoute: route } })} />
        {customLaunchField("modelOptionValue", "ACP 模型选项值")}
        <p className="text-xs leading-6 text-zinc-400">仅支持可实际初始化的 ACP 程序。模型选项值须与它声明的选项一致，并对应所选共享模型；不在这里填写密钥或接口值。登记后先执行无密钥协议检查，不会自动启用或发送任务。</p>
        {customError && <p className="rounded-xl border border-rose-500/30 bg-rose-950/20 p-3 text-xs text-rose-300">{customError}</p>}<button type="button" onClick={() => void register()} className={codePrimary}>登记并检查 ACP 插件</button>
      </fieldset>
    </details>
  </div>;
}
