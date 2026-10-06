import { useState } from "react";
import { useStardustMcpServers } from "../Service/useStardustMcpServers";
import { stardustMcpDraft, stardustMcpHealthLabels, type StardustMcpHealth, type StardustMcpServer, type StardustMcpServerDraft } from "../Service/stardustMcpTypes";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";
import { Select } from "./ui/select";
import { Switch } from "./ui/switch";

interface Form {
  id: string; name: string; enabled: boolean; timeout: string; kind: "stdio" | "http";
  command: string; args: string; cwd: string; env: { name: string; from: string }[]; url: string; token: string;
}
const blank: Form = { id: "", name: "", enabled: true, timeout: "60", kind: "stdio", command: "", args: "", cwd: "", env: [], url: "", token: "" };
const formOf = (server: StardustMcpServer): Form => ({
  ...blank, id: server.id, name: server.name, enabled: server.enabled, timeout: String(server.timeoutSeconds),
  ...(server.transport.kind === "stdio"
    ? { kind: "stdio", command: server.transport.command, args: server.transport.args.join("\n"), cwd: server.transport.cwd ?? "", env: structuredClone(server.transport.env) }
    : { kind: "http", url: server.transport.url, token: server.transport.bearerTokenFrom ?? "" }),
});
const draftOf = (form: Form): StardustMcpServerDraft => ({
  name: form.name.trim(), enabled: form.enabled, timeoutSeconds: Number(form.timeout),
  transport: form.kind === "stdio"
    ? {
      kind: "stdio", command: form.command.trim(), args: form.args.split("\n").map((arg) => arg.trim()).filter(Boolean), cwd: form.cwd.trim() || null,
      env: form.env.filter((entry) => entry.name.trim() || entry.from.trim()).map((entry) => ({ name: entry.name.trim(), from: entry.from.trim() })),
    }
    : { kind: "http", url: form.url.trim(), bearerTokenFrom: form.token.trim() || null },
});
const target = (server: StardustMcpServer) => server.transport.kind === "stdio" ? [server.transport.command, ...server.transport.args].join(" ") : server.transport.url;
const healthColors: Record<StardustMcpHealth, string> = {
  connecting: "text-sky-300", supported: "text-emerald-300", degraded: "text-gold", unsupported: "text-rose-300", disabled: "text-zinc-500",
};

/** MCP servers: their definitions, status and skipped tools. */
export default function StardustMcpServers() {
  const mcp = useStardustMcpServers();
  const [form, setForm] = useState<Form | null>(null);
  const [editing, setEditing] = useState<StardustMcpServer | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const update = (patch: Partial<Form>) => setForm((previous) => previous && { ...previous, ...patch });
  const setEnv = (index: number, patch: Partial<Form["env"][number]>) =>
    setForm((previous) => previous && { ...previous, env: previous.env.map((entry, at) => at === index ? { ...entry, ...patch } : entry) });
  const close = () => { setForm(null); setEditing(null); };
  const submit = async () => {
    if (!form) return;
    const ok = editing ? await mcp.save(editing, draftOf(form)) : await mcp.create(form.id.trim(), draftOf(form));
    if (ok) close();
  };
  return <section data-stardust-mcp-servers className="rounded-3xl border border-violet-300/15 bg-gradient-to-br from-violet-950/25 via-[#160c2b]/50 to-[#0e071c]/80 p-6 shadow-sm">
    <div className="flex items-center gap-2">
      <span className="text-violet-300 font-bold">✦</span>
      <h3 className="font-serif text-base font-semibold text-zinc-100">MCP 服务器</h3>
    </div>
    <p className="mt-1.5 text-xs leading-6 text-zinc-400">MCP 服务器为聊天回答提供更多工具，在助手设置中选择。每次调用都要先经你批准，或在助手设置中设为总是允许。本地命令只能看到系统路径和你引用的环境变量；命令参数原样保存，密钥请写进 .env，再在这里引用变量名。</p>
    <p role="status" aria-live="polite" className="mt-2 min-h-5 text-xs text-violet-200">{mcp.message || (mcp.loading ? "正在读取 MCP 服务器…" : "")}</p>
    <div className="mt-3 space-y-3">
      {mcp.servers.map((server) => <div key={server.id} data-stardust-mcp-server={server.id} data-mcp-health={server.status.health} className="rounded-2xl border border-violet-300/10 bg-black/25 p-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <p className="text-sm text-zinc-100">{server.name} <span className="font-mono text-[11px] text-zinc-500">{server.id}</span></p>
            <p className="mt-1 break-all font-mono text-[11px] text-zinc-500">{target(server)}</p>
          </div>
          <span className={`text-xs ${healthColors[server.status.health]}`}>{stardustMcpHealthLabels[server.status.health]}{server.status.tools.length ? ` · ${server.status.tools.length} 个工具` : ""}</span>
        </div>
        {server.status.error && <pre className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap break-all text-[11px] text-rose-300">{server.status.error}</pre>}
        {server.status.skipped.length > 0 && <details className="mt-2 text-[11px] text-zinc-400">
          <summary className="cursor-pointer">{server.status.skipped.length} 个工具无法使用</summary>
          <ul className="mt-1 space-y-1">{server.status.skipped.map((tool) => <li key={tool.name}><span className="font-mono text-zinc-300">{tool.name}</span>：{tool.reason}</li>)}</ul>
        </details>}
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-2 text-xs"><Switch aria-label={`启用 MCP 服务器 ${server.name}`} checked={server.enabled} disabled={mcp.busy} onCheckedChange={(checked) => void mcp.save(server, { ...stardustMcpDraft(server), enabled: checked })} />启用</label>
          <Button size="sm" disabled={mcp.busy} onClick={() => { setEditing(server); setForm(formOf(server)); }}>编辑</Button>
          <Button size="sm" disabled={mcp.busy || !server.enabled} onClick={() => void mcp.refresh(server)}>重新连接</Button>
          {removing === server.id
            ? <><Button size="sm" variant="danger" disabled={mcp.busy} onClick={() => void mcp.remove(server).then((ok) => { if (ok) setRemoving(null); })}>确认删除</Button><Button size="sm" variant="ghost" onClick={() => setRemoving(null)}>保留</Button></>
            : <Button size="sm" variant="ghost" disabled={mcp.busy} onClick={() => setRemoving(server.id)}>删除</Button>}
        </div>
      </div>)}
      {!mcp.loading && mcp.servers.length === 0 && !form && <p className="text-xs text-zinc-500">还没有 MCP 服务器。</p>}
    </div>
    {form ? <fieldset data-stardust-mcp-form disabled={mcp.busy} className="mt-4 grid min-w-0 gap-3 rounded-2xl border border-violet-300/10 bg-black/20 p-4 text-xs md:grid-cols-2">
      {editing
        ? <p className="md:col-span-2 text-zinc-400">编辑 <span className="font-mono">{editing.id}</span></p>
        : <label className="space-y-1">标识<Input aria-label="MCP 服务器标识" value={form.id} onChange={(event) => update({ id: event.target.value })} placeholder="files" /><span className="block text-[11px] text-zinc-500">小写字母、数字、下划线或连字符；工具名以它开头，之后不能修改。</span></label>}
      <label className="space-y-1">名称<Input aria-label="MCP 服务器名称" value={form.name} onChange={(event) => update({ name: event.target.value })} /></label>
      <div className="space-y-1"><span className="block">连接方式</span><Select aria-label="MCP 连接方式" value={form.kind} onChange={(value) => update({ kind: value as Form["kind"] })} className="w-full" options={[{ value: "stdio", label: "本地命令（stdio）" }, { value: "http", label: "HTTP 地址" }]} /></div>
      <label className="space-y-1">调用超时（秒）<Input aria-label="MCP 调用超时" type="number" min={1} max={600} value={form.timeout} onChange={(event) => update({ timeout: event.target.value })} /></label>
      {form.kind === "stdio" ? <>
        <label className="space-y-1">命令<Input aria-label="MCP 命令" value={form.command} onChange={(event) => update({ command: event.target.value })} placeholder="npx" /></label>
        <label className="space-y-1">工作目录（可选）<Input aria-label="MCP 工作目录" value={form.cwd} onChange={(event) => update({ cwd: event.target.value })} placeholder="绝对路径" /></label>
        <label className="space-y-1 md:col-span-2">参数（每行一个）<Textarea aria-label="MCP 命令参数" rows={3} value={form.args} onChange={(event) => update({ args: event.target.value })} /></label>
        <div className="space-y-2 md:col-span-2"><p>环境变量（值在启动时从 .env 读取，不会保存）</p>
          {form.env.map((entry, index) => <div key={index} className="flex items-center gap-2">
            <Input aria-label={`环境变量名 ${index + 1}`} value={entry.name} onChange={(event) => setEnv(index, { name: event.target.value })} placeholder="服务器看到的名称" />
            <span className="text-zinc-500">←</span>
            <Input aria-label={`环境变量来源 ${index + 1}`} value={entry.from} onChange={(event) => setEnv(index, { from: event.target.value })} placeholder=".env 中的变量名" />
            <Button size="sm" variant="ghost" onClick={() => update({ env: form.env.filter((_, at) => at !== index) })}>移除</Button>
          </div>)}
          <Button size="sm" onClick={() => update({ env: [...form.env, { name: "", from: "" }] })}>添加环境变量</Button>
        </div>
      </> : <>
        <label className="space-y-1 md:col-span-2">地址<Input aria-label="MCP 地址" value={form.url} onChange={(event) => update({ url: event.target.value })} placeholder="https://example.com/mcp" /></label>
        <label className="space-y-1">令牌环境变量（可选）<Input aria-label="MCP 令牌环境变量" value={form.token} onChange={(event) => update({ token: event.target.value })} placeholder=".env 中保存令牌的变量名" /></label>
      </>}
      <label className="flex items-center gap-2 md:col-span-2"><Switch aria-label="保存后连接" checked={form.enabled} onCheckedChange={(checked) => update({ enabled: checked })} />保存后连接</label>
      <div className="flex flex-wrap gap-2 md:col-span-2">
        <Button variant="primary" onClick={() => void submit()}>{editing ? "保存 MCP 服务器" : "添加 MCP 服务器"}</Button>
        <Button variant="ghost" onClick={close}>取消</Button>
      </div>
    </fieldset> : <Button className="mt-4" disabled={mcp.busy || mcp.loading} onClick={() => { setEditing(null); setForm(structuredClone(blank)); }}>新建 MCP 服务器</Button>}
  </section>;
}
