import { useState } from "react";
import type { StardustHub } from "../Service/useStardustHub";
import { hubHealthLabels, hubSourceLabels, type HubLogin, type HubWorker, type HubWorkerChoice, type HubWorkerManifest } from "../Service/stardustHubTypes";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";
import { Select } from "./ui/select";
import { Switch } from "./ui/switch";

const healthTone = { supported: "text-emerald-300", degraded: "text-gold", unsupported: "text-rose-300" } as const;
const blankCustom = { id: "", name: "", executable: "", args: "" };

function WorkerCard({ hub, worker }: { hub: StardustHub; worker: HubWorker }) {
  const [draft, setDraft] = useState<HubWorkerChoice>(() => structuredClone(worker.choice));
  const [removing, setRemoving] = useState(false);
  const manifest = worker.manifest, probe = worker.probe;
  const logins: HubLogin[] = [...(manifest.login.own ? ["own" as const] : []), ...(manifest.login.provider ? ["provider" as const] : [])];
  const changed = JSON.stringify(draft) !== JSON.stringify(worker.choice);
  const setLogin = (login: HubLogin) => setDraft((previous) => ({
    ...previous, login, route: login === "provider" ? previous.route ?? { provider: "", model: "" } : null,
    settings: login === "provider" ? Object.fromEntries(Object.entries(previous.settings).filter(([id]) => id !== "model")) : previous.settings,
  }));
  const setSetting = (id: string, value: string) => setDraft((previous) => {
    const settings = { ...previous.settings };
    if (value) settings[id] = value; else delete settings[id];
    return { ...previous, settings };
  });
  const ready = draft.login !== "provider" || !!(draft.route?.provider && draft.route.model);

  return <div data-hub-worker={worker.id} data-hub-health={probe?.health ?? "unchecked"} className="space-y-3 rounded-xl border border-line bg-surface-raised/80 p-4">
    <div className="flex flex-wrap items-start justify-between gap-3">
      <div className="min-w-0">
        <p className="text-sm font-medium text-ink">{worker.name} <span className="text-[11px] font-normal text-ink-subtle">{worker.preset ? "预设" : "自定义"} · {manifest.protocol === "pi_rpc" ? "Pi RPC" : "ACP"}</span></p>
        <p className="mt-1 break-all font-mono text-[11px] text-ink-subtle">
          {manifest.install ? `${manifest.install.package}@${manifest.install.version}` : manifest.executable ?? manifest.detect?.command}
        </p>
      </div>
      <span className="text-xs">{probe
        ? <><span className={healthTone[probe.health]}>{hubHealthLabels[probe.health]}</span>{probe.version ? ` · ${probe.version}` : ""}{probe.source ? ` · ${hubSourceLabels[probe.source]}` : ""}{probe.resume ? " · 可续接" : ""}</>
        : <span className="text-ink-subtle">尚未检查</span>}</span>
    </div>
    {probe?.detail && <p className="whitespace-pre-wrap break-words text-[11px] text-ink-muted">{probe.detail}</p>}
    {worker.installation && <p className="break-all text-[11px] text-ink-subtle">托管安装 {worker.installation.version}：{worker.installation.directory}</p>}
    <div className="flex flex-wrap items-center gap-3">
      <label className="flex items-center gap-2 text-xs text-ink"><Switch aria-label={`启用 ${worker.name}`} checked={draft.enabled} disabled={hub.busy || !ready}
        onCheckedChange={(enabled) => { const next = { ...draft, enabled }; setDraft(next); void hub.saveWorker(worker, next); }} />启用</label>
      {logins.length > 1 && <Select aria-label={`${worker.name} 的登录方式`} value={draft.login} onChange={(value) => setLogin(value as HubLogin)}
        options={[{ value: "own", label: "插件自己的登录" }, { value: "provider", label: "Workbench 服务商" }]} />}
      {logins.length === 1 && <span className="text-[11px] text-ink-subtle">{logins[0] === "own" ? "使用插件自己的登录" : "使用 Workbench 服务商"}</span>}
    </div>
    {draft.login === "provider" && <ModelRouteSelect name={`hub-worker-route-${worker.id}`} route={draft.route ?? { provider: "", model: "" }} groups={hub.groups}
      onChange={(route) => setDraft((previous) => ({ ...previous, route: route.provider || route.model ? { provider: route.provider, model: route.model } : null }))} />}
    {manifest.settings.filter((setting) => !(setting.id === "model" && draft.login === "provider")).map((setting) =>
      <label key={setting.id} className="block space-y-1 text-xs"><span className="text-ink-muted">{setting.name}</span>
        {setting.choices.length
          ? <Select aria-label={`${worker.name} 的${setting.name}`} value={draft.settings[setting.id] ?? ""} onChange={(value) => setSetting(setting.id, value)}
            options={[{ value: "", label: "插件默认" }, ...setting.choices.map((choice) => ({ value: choice, label: choice }))]} />
          : <Input aria-label={`${worker.name} 的${setting.name}`} value={draft.settings[setting.id] ?? ""} onChange={(event) => setSetting(setting.id, event.target.value.trim())} placeholder="留空使用插件默认" />}
      </label>)}
    {draft.login === "own" && <p className="text-[11px] leading-5 text-ink-subtle">插件读取你电脑上它自己的登录与配置（例如先在终端里登录过一次），不会拿到 Workbench 的任何密钥。</p>}
    {draft.login === "provider" && <p className="text-[11px] leading-5 text-ink-subtle">插件在独立的主目录里运行，只拿到所选服务商的地址和密钥。</p>}
    <div className="flex flex-wrap gap-2">
      {changed && <Button size="sm" variant="primary" disabled={hub.busy || !ready} onClick={() => void hub.saveWorker(worker, draft)}>保存设置</Button>}
      {manifest.install && !worker.installation && <Button size="sm" disabled={hub.busy || worker.installing} onClick={() => void hub.installWorker(worker)}>{worker.installing ? "正在安装…" : `安装 ${manifest.install.version}`}</Button>}
      {worker.installation && <Button size="sm" disabled={hub.busy} onClick={() => void hub.uninstallWorker(worker)}>移除托管安装</Button>}
      <Button size="sm" disabled={hub.busy || worker.installing} onClick={() => void hub.probeWorker(worker)}>检查</Button>
      {worker.revision !== null && (removing
        ? <><Button size="sm" variant="danger" disabled={hub.busy} onClick={() => void hub.deleteWorker(worker).then(() => setRemoving(false))}>{worker.preset ? "确认重置" : "确认删除"}</Button><Button size="sm" variant="ghost" onClick={() => setRemoving(false)}>保留</Button></>
        : <Button size="sm" variant="ghost" disabled={hub.busy} onClick={() => setRemoving(true)}>{worker.preset ? "重置" : "删除"}</Button>)}
    </div>
  </div>;
}

/** Worker plugins: presets, custom ACP agents, their installs and choices. */
export default function StardustHubWorkers({ hub }: { hub: StardustHub }) {
  const [custom, setCustom] = useState<typeof blankCustom | null>(null);
  const update = (patch: Partial<typeof blankCustom>) => setCustom((previous) => previous && { ...previous, ...patch });
  const submit = async () => {
    if (!custom) return;
    const manifest: HubWorkerManifest = {
      protocol: "acp", args: custom.args.split("\n").map((arg) => arg.trim()).filter(Boolean), install: null, detect: null,
      executable: custom.executable.trim(), login: { preferred: "own", own: true, provider: null }, settings: [{ id: "model", name: "模型", choices: [] }],
    };
    const saved = await hub.saveCustomWorker(custom.id.trim(), null, { name: custom.name.trim(), manifest }, { enabled: true, login: "own", route: null, settings: {} });
    if (saved) setCustom(null);
  };
  return <section data-hub-workers className="space-y-4">
    <div>
      <h3 className="font-sans text-base font-semibold text-ink">编码插件</h3>
      <p className="mt-1 text-xs leading-6 text-ink-muted">编码中枢把任务交给这些外部编码 agent。预设插件可以安装固定版本，或使用你已经装好的命令；任何支持 ACP 的程序都可以作为自定义插件加入。启用插件、启动运行都会记入安全审计。</p>
    </div>
    {hub.workers.map((worker) => <WorkerCard key={`${worker.id}:${worker.revision ?? 0}`} hub={hub} worker={worker} />)}
    {custom ? <fieldset data-hub-custom-form disabled={hub.busy} className="grid gap-3 rounded-xl border border-line bg-surface-raised/80 p-4 text-xs md:grid-cols-2">
      <label className="space-y-1 text-ink-muted">标识<Input aria-label="自定义插件标识" value={custom.id} onChange={(event) => update({ id: event.target.value })} placeholder="my-agent" /></label>
      <label className="space-y-1 text-ink-muted">名称<Input aria-label="自定义插件名称" value={custom.name} onChange={(event) => update({ name: event.target.value })} /></label>
      <label className="space-y-1 text-ink-muted md:col-span-2">可执行文件（绝对路径，不能是 shell）<Input aria-label="自定义插件可执行文件" value={custom.executable} onChange={(event) => update({ executable: event.target.value })} /></label>
      <label className="space-y-1 text-ink-muted md:col-span-2">参数（每行一个，例如 acp）<Textarea aria-label="自定义插件参数" rows={2} value={custom.args} onChange={(event) => update({ args: event.target.value })} /></label>
      <div className="flex flex-wrap gap-2 md:col-span-2">
        <Button variant="primary" onClick={() => void submit()}>添加自定义插件</Button>
        <Button variant="ghost" onClick={() => setCustom(null)}>取消</Button>
      </div>
    </fieldset> : <Button disabled={hub.busy} onClick={() => setCustom({ ...blankCustom })}>添加自定义 ACP 插件</Button>}
  </section>;
}
