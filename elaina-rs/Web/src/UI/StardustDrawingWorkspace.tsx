import { useState } from "react";
import { useStardustDrawing } from "../Service/useStardustDrawing";
import { isStardustDrawingActive, STARDUST_DRAWING_QUALITIES, STARDUST_DRAWING_SIZES, type StardustDrawingStatus } from "../Service/stardustDrawingTypes";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";
import { Select } from "./ui/select";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";

const labels: Record<StardustDrawingStatus, string> = { queued: "已排队", running: "正在生成", completed: "已完成", failed: "生成失败", cancelled: "已取消", interrupted: "生成已中断" };

const getStatusBadge = (status: StardustDrawingStatus) => {
  switch (status) {
    case "completed":
      return "border-emerald-400/30 bg-emerald-500/10 text-emerald-300";
    case "running":
      return "border-purple-400/40 bg-purple-500/20 text-purple-200 animate-pulse";
    case "failed":
      return "border-rose-400/30 bg-rose-500/10 text-rose-300";
    case "interrupted":
      return "border-amber-400/30 bg-amber-500/10 text-amber-300";
    case "cancelled":
      return "border-zinc-500/30 bg-zinc-500/10 text-zinc-400";
    default:
      return "border-sky-400/30 bg-sky-500/10 text-sky-300";
  }
};

export default function StardustDrawingWorkspace({ onBusyChange }: { onBusyChange?: (busy: boolean) => void }) {
  const drawing = useStardustDrawing(onBusyChange);
  const [deleteId, setDeleteId] = useState("");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [removeWorkspaceId, setRemoveWorkspaceId] = useState("");
  const { selected } = drawing;
  const descriptionLength = Array.from(drawing.prompt).length;

  return <section data-stardust-drawing className="flex h-full min-h-0 flex-col overflow-hidden bg-[#0d0d10] font-sans text-sm text-ink">
    <div className="shrink-0 space-y-3 border-b border-line bg-[#111115] px-4 py-3">
      <div className="flex flex-wrap items-end gap-2.5">
        <div className="min-w-48 flex-1 space-y-1">
          <span className="text-[11px] font-medium text-ink-subtle">绘图工作区</span>
          <Select aria-label="绘图工作区" data-drawing-workspace value={drawing.workspaceCatalog?.selectedId ?? ""} disabled={drawing.busy || drawing.workspaceLoading || !drawing.workspaceCatalog}
            onChange={(val) => { setDeleteId(""); setRemoveWorkspaceId(""); void drawing.changeWorkspace(val); }}
            placeholder="正在读取工作区…"
            className="w-full"
            options={drawing.workspaceCatalog ? drawing.workspaceCatalog.workspaces.map((ws) => ({ value: ws.id, label: ws.name })) : []}
          />
        </div>
        <Button size="sm" disabled={drawing.busy || !drawing.workspaceCatalog} onClick={() => setSettingsOpen((open) => !open)}>工作区设置</Button>
        <Button size="sm" disabled={drawing.busy || !drawing.workspaceCatalog || drawing.workspaceCatalog.workspaces.length >= 32}
          onClick={() => { drawing.beginWorkspace(); setSettingsOpen(true); setRemoveWorkspaceId(""); }}>新建工作区</Button>
        <Button size="sm" variant="ghost" disabled={drawing.busy} onClick={() => void drawing.loadWorkspaces()}>重新读取工作区</Button>
      </div>
      {settingsOpen && <fieldset disabled={drawing.busy || drawing.workspaceLoading} data-drawing-workspace-settings className="grid gap-3 rounded-xl border border-line bg-surface-raised/90 p-4 sm:grid-cols-2">
        <label className="space-y-1"><span className="text-xs text-ink-muted">工作区名称</span><Input aria-label="绘图工作区名称" value={drawing.workspaceName} onChange={(event) => drawing.setWorkspaceName(event.target.value)} maxLength={160} /></label>
        <ModelRouteSelect name="stardust-drawing-workspace-model" route={drawing.workspaceModel} groups={drawing.groups} optional emptyLabel="不设置默认模型" emptyHint="每次绘图时明确选择模型。" onChange={drawing.setWorkspaceModel} />
        <div className="space-y-1"><span className="text-xs text-ink-muted">默认图片尺寸</span><Select aria-label="工作区图片尺寸" value={drawing.workspaceSize} onChange={(val) => drawing.setWorkspaceSize(val)} className="w-full" placeholder="自动（服务商默认）" options={[{ value: "", label: "自动（服务商默认）" }, ...STARDUST_DRAWING_SIZES.map((size) => ({ value: size, label: size.replace("x", " × ") }))]} /></div>
        <div className="space-y-1"><span className="text-xs text-ink-muted">默认图片质量</span><Select aria-label="工作区图片质量" value={drawing.workspaceQuality} onChange={(val) => drawing.setWorkspaceQuality(val)} className="w-full" placeholder="自动（服务商默认）" options={[{ value: "", label: "自动（服务商默认）" }, ...STARDUST_DRAWING_QUALITIES.map((quality) => ({ value: quality, label: quality }))]} /></div>
        <label className="space-y-1 sm:col-span-2"><span className="text-xs text-ink-muted">默认输出目录</span><div className="flex gap-2"><Input aria-label="绘图输出目录" value={drawing.outputDirectory} onChange={(event) => drawing.setOutputDirectory(event.target.value)} placeholder="留空则保存时选择位置" />
          <Button onClick={() => void drawing.pickDirectory()}>选择目录</Button></div>
          <span className="block text-xs leading-5 text-ink-subtle">目录用于图片保存窗口的初始位置。图片完成后点击“保存图片”选择文件；不会自动写入。浏览器下载位置由浏览器决定。</span>
        </label>
        <div className="flex flex-wrap gap-2 pt-1 sm:col-span-2">
          <Button variant="accent" onClick={() => void drawing.saveWorkspace()}>{drawing.creatingWorkspace ? "创建工作区" : "保存工作区设置"}</Button>
          {drawing.creatingWorkspace && <Button onClick={drawing.cancelWorkspaceDraft}>取消新建</Button>}
          {!drawing.creatingWorkspace && drawing.workspace?.id !== "default" && <Button variant="danger" onClick={() => setRemoveWorkspaceId(drawing.workspace!.id)}>移除工作区配置</Button>}
        </div>
        {removeWorkspaceId === drawing.workspace?.id && <div role="alert" className="flex flex-wrap items-center gap-2 rounded-lg border border-danger/30 bg-danger/10 p-3 text-xs text-rose-200 sm:col-span-2"><span>移除此工作区配置？图片和任务将保留在默认工作区。</span>
          <Button size="sm" variant="danger" onClick={() => { setRemoveWorkspaceId(""); void drawing.removeWorkspace(); }}>确认移除工作区</Button>
          <Button size="sm" onClick={() => setRemoveWorkspaceId("")}>保留工作区</Button>
        </div>}
      </fieldset>}
    </div>
    <div className="flex min-h-0 flex-1 flex-col lg:flex-row">
      <aside className="flex max-h-52 shrink-0 flex-col border-b border-line bg-[#111115] lg:max-h-none lg:w-68 lg:border-b-0 lg:border-r">
        <div className="flex items-center justify-between gap-2 border-b border-line px-3.5 py-2.5">
          <h2 className="text-xs font-semibold uppercase tracking-wider text-ink-muted">绘图记录</h2>
          <Button size="sm" variant="ghost" onClick={() => void drawing.refresh()}>刷新记录</Button>
        </div>
        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto p-3" data-stardust-drawing-gallery>
          {drawing.loading && <p className="px-2 py-4 text-center text-xs text-ink-subtle">正在读取绘图记录…</p>}
          {!drawing.loading && !drawing.jobs.length && <p className="px-2 py-6 text-center text-xs leading-5 text-ink-subtle">生成的图片和任务会保存在这里。</p>}
          {drawing.jobs.map((job) => <button type="button" key={job.id} data-drawing-job={job.id} disabled={drawing.busy} aria-current={job.id === drawing.selectedId ? "true" : undefined}
            onClick={() => { setDeleteId(""); drawing.select(job.id); }} className={`group block w-full cursor-pointer rounded-lg border p-3 text-left transition duration-150 ${job.id === drawing.selectedId ? "border-line-strong bg-accent-soft text-white" : "border-line bg-surface-raised/60 text-ink-muted hover:border-white/15 hover:bg-surface-raised hover:text-ink"} disabled:opacity-40`}>
            <span className="block truncate text-xs font-medium text-ink">{job.prompt}</span>
            <span className="mt-1 block truncate font-mono text-[10px] text-ink-subtle">{job.route.model} · {job.route.provider}</span>
            <span data-drawing-status className={`mt-1.5 inline-block rounded border px-1.5 py-0.5 text-[10px] font-medium ${getStatusBadge(job.status)}`}>{labels[job.status]}</span>
          </button>)}
        </div>
      </aside>
      <main className="min-h-0 min-w-0 flex-1 overflow-y-auto p-5 sm:p-6">
        <div className="mx-auto max-w-4xl space-y-5">
          <form className="rounded-xl border border-line bg-surface-raised/85 p-5" onSubmit={(event) => { event.preventDefault(); void drawing.start(); }}>
            <fieldset disabled={drawing.busy || drawing.workspaceLoading || !drawing.workspace} className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <h3 className="font-sans text-sm font-semibold text-ink">新图片</h3>
                <Button size="sm" onClick={() => void drawing.loadOptions()}>读取绘图模型</Button>
              </div>
              <ModelRouteSelect name="stardust-drawing-model" route={drawing.route} groups={drawing.groups} onChange={drawing.setRoute} />
              <p className="text-xs leading-6 text-ink-muted">所选连接须支持 OpenAI 兼容 Images API。模型和尺寸、质量选项是否可用取决于服务商，可在全局设置刷新或登记模型。</p>
              <div className="grid gap-3 sm:grid-cols-2">
                <div className="space-y-1"><span className="text-xs text-ink-muted">图片尺寸</span><Select aria-label="图片尺寸" value={drawing.size} onChange={(val) => drawing.setSize(val)} className="w-full" placeholder="自动（服务商默认）" options={[{ value: "", label: "自动（服务商默认）" }, ...STARDUST_DRAWING_SIZES.map((size) => ({ value: size, label: size.replace("x", " × ") }))]} /></div>
                <div className="space-y-1"><span className="text-xs text-ink-muted">图片质量</span><Select aria-label="图片质量" value={drawing.quality} onChange={(val) => drawing.setQuality(val)} className="w-full" placeholder="自动（服务商默认）" options={[{ value: "", label: "自动（服务商默认）" }, ...STARDUST_DRAWING_QUALITIES.map((quality) => ({ value: quality, label: quality }))]} /></div>
              </div>
              <label className="block space-y-1"><span className="text-xs text-ink-muted">绘图描述</span><Textarea aria-label="绘图描述" value={drawing.prompt} onChange={(event) => drawing.setPrompt(event.target.value)} rows={4} placeholder="描述你想生成的画面…" /></label>
              <div className="flex items-center justify-between gap-3 pt-1">
                <span className={`font-mono text-xs ${descriptionLength > 12000 ? "text-rose-400" : "text-ink-subtle"}`}>{descriptionLength} / 12000 字符</span>
                <Button type="submit" variant="primary">{drawing.busy ? "正在提交…" : "生成图片"}</Button>
              </div>
            </fieldset>
          </form>
          <p role="status" aria-live="polite" className="min-h-5 text-xs leading-6 text-violet-300">{drawing.message}</p>
          {selected && <article data-drawing-selected={selected.id} className="rounded-xl border border-line bg-surface-raised/85 p-5">
            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-line pb-3.5">
              <div className="flex items-center gap-2.5">
                <span className={`inline-block rounded border px-2 py-0.5 text-xs font-medium ${getStatusBadge(selected.status)}`}>
                  <h3>{labels[selected.status]}</h3>
                </span>
              </div>
              <div className="flex flex-wrap gap-2">
                <Button size="sm" disabled={drawing.busy} onClick={() => void drawing.readJob()}>读取任务状态</Button>
                {selected.status === "completed" && selected.artifact && <Button size="sm" variant="accent" data-drawing-save={selected.id} disabled={drawing.busy} onClick={() => void drawing.saveImage()}>保存图片</Button>}
                {isStardustDrawingActive(selected) && <Button size="sm" disabled={drawing.busy} onClick={() => void drawing.cancel()}>停止生成</Button>}
                {!isStardustDrawingActive(selected) && <Button size="sm" disabled={drawing.busy} onClick={drawing.retry}>使用此描述再绘制</Button>}
                {!isStardustDrawingActive(selected) && <Button size="sm" variant="danger" disabled={drawing.busy} onClick={() => setDeleteId(selected.id)}>删除绘图</Button>}
              </div>
            </div>
            <p className="mt-3.5 whitespace-pre-wrap break-words rounded-lg border border-line bg-field p-3 text-xs leading-6 text-ink">{selected.prompt}</p>
            <p className="mt-2 font-mono text-[11px] text-ink-subtle">{selected.route.model} · {selected.route.provider} · {selected.options.size ?? "自动尺寸"} · {selected.options.quality ?? "自动质量"}</p>
            {selected.error && <p className="mt-3.5 whitespace-pre-wrap break-words rounded-lg border border-danger/30 bg-danger/10 p-3 text-xs text-rose-200">{selected.error}</p>}
            {selected.status === "interrupted" && <p className="mt-3 rounded-lg border border-warning/30 bg-warning/10 p-3 text-xs leading-6 text-amber-200">上一次生成未完成。不会自动重试；可以使用原描述创建新任务。</p>}
            {drawing.imageLoading && <p className="mt-4 animate-pulse text-xs text-ink-muted">正在校验已保存图片…</p>}
            {drawing.imageError && <p role="alert" className="mt-4 rounded-lg border border-danger/30 bg-danger/10 p-3 text-xs text-rose-300">{drawing.imageError}</p>}
            {selected.status === "completed" && !drawing.imageUrl && !drawing.imageLoading && <Button size="sm" className="mt-4" onClick={() => void drawing.readImage()}>重新读取图片</Button>}
            {drawing.imageUrl && selected.artifact && <figure className="mt-5 overflow-hidden rounded-xl border border-line bg-[#0b0b0e] p-3">
              <img data-drawing-image src={drawing.imageUrl} alt={selected.prompt} className="mx-auto max-h-[55vh] max-w-full rounded-lg object-contain" />
              <figcaption className="mt-2.5 text-center font-mono text-[11px] leading-5 text-ink-subtle">{selected.artifact.width} × {selected.artifact.height} · {(selected.artifact.byteLen / 1024).toFixed(1)} KiB · {selected.artifact.mimeType}</figcaption>
            </figure>}
            {deleteId === selected.id && <div role="alert" className="mt-4 flex flex-wrap items-center gap-3 rounded-lg border border-danger/30 bg-danger/10 p-3 text-xs text-rose-200">
              <span>删除此任务和保存的图片？</span><Button size="sm" variant="danger" disabled={drawing.busy} onClick={() => void drawing.remove()}>确认删除绘图</Button>
              <Button size="sm" disabled={drawing.busy} onClick={() => setDeleteId("")}>保留绘图</Button>
            </div>}
          </article>}
        </div>
      </main>
    </div>
  </section>;
}
