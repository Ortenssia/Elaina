import { useState } from "react";
import { useStardustDrawing } from "../Service/useStardustDrawing";
import { isStardustDrawingActive, STARDUST_DRAWING_QUALITIES, STARDUST_DRAWING_SIZES, type StardustDrawingStatus } from "../Service/stardustDrawingTypes";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";

const input = "w-full min-w-0 rounded-lg border border-white/10 bg-black/30 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-violet-300/50 disabled:opacity-40";
const button = "rounded-lg border border-white/10 px-3 py-2 text-xs text-zinc-200 hover:bg-white/10 disabled:cursor-not-allowed disabled:opacity-40";
const labels: Record<StardustDrawingStatus, string> = { queued: "已排队", running: "正在生成", completed: "已完成", failed: "生成失败", cancelled: "已取消", interrupted: "生成已中断" };

export default function StardustDrawingWorkspace({ onBusyChange }: { onBusyChange?: (busy: boolean) => void }) {
  const drawing = useStardustDrawing(onBusyChange);
  const [deleteId, setDeleteId] = useState("");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [removeWorkspaceId, setRemoveWorkspaceId] = useState("");
  const { selected } = drawing;
  const descriptionLength = Array.from(drawing.prompt).length;
  return <section data-stardust-drawing className="flex h-full min-h-0 flex-col overflow-hidden text-sm text-zinc-300">
    <div className="shrink-0 space-y-3 border-b border-white/10 p-4">
      <div className="flex flex-wrap items-end gap-3">
        <label className="min-w-48 flex-1 space-y-1"><span className="text-xs text-zinc-400">绘图工作区</span>
          <select aria-label="绘图工作区" data-drawing-workspace value={drawing.workspaceCatalog?.selectedId ?? ""} disabled={drawing.busy || drawing.workspaceLoading || !drawing.workspaceCatalog}
            className={input} onChange={(event) => { setDeleteId(""); setRemoveWorkspaceId(""); void drawing.changeWorkspace(event.target.value); }}>
            {!drawing.workspaceCatalog && <option value="">正在读取工作区…</option>}
            {drawing.workspaceCatalog?.workspaces.map((workspace) => <option key={workspace.id} value={workspace.id}>{workspace.name}</option>)}
          </select>
        </label>
        <button type="button" className={button} disabled={drawing.busy || !drawing.workspaceCatalog} onClick={() => setSettingsOpen((open) => !open)}>工作区设置</button>
        <button type="button" className={button} disabled={drawing.busy || !drawing.workspaceCatalog || drawing.workspaceCatalog.workspaces.length >= 32}
          onClick={() => { drawing.beginWorkspace(); setSettingsOpen(true); setRemoveWorkspaceId(""); }}>新建工作区</button>
        <button type="button" className={button} disabled={drawing.busy} onClick={() => void drawing.loadWorkspaces()}>重新读取工作区</button>
      </div>
      {settingsOpen && <fieldset disabled={drawing.busy || drawing.workspaceLoading} data-drawing-workspace-settings className="grid gap-3 rounded-xl border border-white/10 bg-black/10 p-4 sm:grid-cols-2">
        <label className="space-y-1"><span className="text-xs">工作区名称</span><input aria-label="绘图工作区名称" value={drawing.workspaceName} onChange={(event) => drawing.setWorkspaceName(event.target.value)} className={input} maxLength={160} /></label>
        <ModelRouteSelect name="stardust-drawing-workspace-model" route={drawing.workspaceModel} groups={drawing.groups} className={input} optional emptyLabel="不设置默认模型" emptyHint="每次绘图时明确选择模型。" onChange={drawing.setWorkspaceModel} />
        <label className="space-y-1"><span className="text-xs">默认图片尺寸</span><select aria-label="工作区图片尺寸" value={drawing.workspaceSize} onChange={(event) => drawing.setWorkspaceSize(event.target.value)} className={input}>
          <option value="">自动（服务商默认）</option>{STARDUST_DRAWING_SIZES.map((size) => <option key={size} value={size}>{size.replace("x", " × ")}</option>)}
        </select></label>
        <label className="space-y-1"><span className="text-xs">默认图片质量</span><select aria-label="工作区图片质量" value={drawing.workspaceQuality} onChange={(event) => drawing.setWorkspaceQuality(event.target.value)} className={input}>
          <option value="">自动（服务商默认）</option>{STARDUST_DRAWING_QUALITIES.map((quality) => <option key={quality} value={quality}>{quality}</option>)}
        </select></label>
        <label className="space-y-1 sm:col-span-2"><span className="text-xs">默认输出目录</span><div className="flex gap-2"><input aria-label="绘图输出目录" value={drawing.outputDirectory} onChange={(event) => drawing.setOutputDirectory(event.target.value)} placeholder="留空则保存时选择位置" className={input} />
          <button type="button" className={`${button} shrink-0`} onClick={() => void drawing.pickDirectory()}>选择目录</button></div>
          <span className="block text-xs leading-5 text-zinc-500">目录用于图片保存窗口的初始位置。图片完成后点击“保存图片”选择文件；不会自动写入。浏览器下载位置由浏览器决定。</span>
        </label>
        <div className="flex flex-wrap gap-2 sm:col-span-2">
          <button type="button" className={`${button} border-violet-300/30 bg-violet-500/10`} onClick={() => void drawing.saveWorkspace()}>{drawing.creatingWorkspace ? "创建工作区" : "保存工作区设置"}</button>
          {drawing.creatingWorkspace && <button type="button" className={button} onClick={drawing.cancelWorkspaceDraft}>取消新建</button>}
          {!drawing.creatingWorkspace && drawing.workspace?.id !== "default" && <button type="button" className={`${button} text-rose-300`} onClick={() => setRemoveWorkspaceId(drawing.workspace!.id)}>移除工作区配置</button>}
        </div>
        {removeWorkspaceId === drawing.workspace?.id && <div role="alert" className="flex flex-wrap items-center gap-2 text-xs sm:col-span-2"><span>移除此工作区配置？图片和任务将保留在默认工作区。</span>
          <button type="button" className={`${button} text-rose-300`} onClick={() => { setRemoveWorkspaceId(""); void drawing.removeWorkspace(); }}>确认移除工作区</button>
          <button type="button" className={button} onClick={() => setRemoveWorkspaceId("")}>保留工作区</button>
        </div>}
      </fieldset>}
    </div>
    <div className="flex min-h-0 flex-1 flex-col lg:flex-row">
      <aside className="flex max-h-52 shrink-0 flex-col border-b border-white/10 bg-white/[0.015] lg:max-h-none lg:w-64 lg:border-b-0 lg:border-r">
        <div className="flex items-center justify-between gap-2 p-4"><h2 className="font-medium text-zinc-100">绘图记录</h2>
          <button type="button" className={button} onClick={() => void drawing.refresh()}>刷新记录</button>
        </div>
        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto px-3 pb-3" data-stardust-drawing-gallery>
          {drawing.loading && <p className="px-2 text-xs text-zinc-500">正在读取绘图记录…</p>}
          {!drawing.loading && !drawing.jobs.length && <p className="px-2 text-xs leading-6 text-zinc-500">生成的图片和任务会保存在这里。</p>}
          {drawing.jobs.map((job) => <button type="button" key={job.id} data-drawing-job={job.id} disabled={drawing.busy} aria-current={job.id === drawing.selectedId ? "true" : undefined}
            onClick={() => { setDeleteId(""); drawing.select(job.id); }} className={`block w-full rounded-lg border p-3 text-left ${job.id === drawing.selectedId ? "border-violet-300/25 bg-violet-500/10" : "border-white/5 hover:bg-white/5"} disabled:opacity-40`}>
            <span className="block truncate text-xs text-zinc-200">{job.prompt}</span>
            <span className="mt-2 block truncate text-[10px] text-zinc-500">{job.route.model} · {job.route.provider}</span>
            <span data-drawing-status className={`mt-1 block text-[10px] ${job.status === "failed" ? "text-rose-300" : "text-violet-300"}`}>{labels[job.status]}</span>
          </button>)}
        </div>
      </aside>
      <main className="min-h-0 min-w-0 flex-1 overflow-y-auto p-5">
        <div className="mx-auto max-w-4xl space-y-5">
          <form className="rounded-xl border border-white/10 bg-white/[0.025] p-4" onSubmit={(event) => { event.preventDefault(); void drawing.start(); }}>
            <fieldset disabled={drawing.busy || drawing.workspaceLoading || !drawing.workspace} className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3"><h3 className="font-medium text-zinc-100">新图片</h3>
                <button type="button" className={button} onClick={() => void drawing.loadOptions()}>读取绘图模型</button>
              </div>
              <ModelRouteSelect name="stardust-drawing-model" route={drawing.route} groups={drawing.groups} className={input} onChange={drawing.setRoute} />
              <p className="text-xs leading-6 text-zinc-500">所选连接须支持 OpenAI 兼容 Images API。模型和尺寸、质量选项是否可用取决于服务商，可在全局设置刷新或登记模型。</p>
              <div className="grid gap-3 sm:grid-cols-2">
                <label className="space-y-1"><span className="text-xs">图片尺寸</span><select aria-label="图片尺寸" value={drawing.size} onChange={(event) => drawing.setSize(event.target.value)} className={input}>
                  <option value="">自动（服务商默认）</option>{STARDUST_DRAWING_SIZES.map((size) => <option key={size} value={size}>{size.replace("x", " × ")}</option>)}
                </select></label>
                <label className="space-y-1"><span className="text-xs">图片质量</span><select aria-label="图片质量" value={drawing.quality} onChange={(event) => drawing.setQuality(event.target.value)} className={input}>
                  <option value="">自动（服务商默认）</option>{STARDUST_DRAWING_QUALITIES.map((quality) => <option key={quality} value={quality}>{quality}</option>)}
                </select></label>
              </div>
              <label className="block space-y-1"><span className="text-xs">绘图描述</span><textarea aria-label="绘图描述" value={drawing.prompt} onChange={(event) => drawing.setPrompt(event.target.value)} rows={4} placeholder="描述你想生成的画面…" className={input} /></label>
              <div className="flex items-center justify-between gap-3"><span className={`text-xs ${descriptionLength > 12000 ? "text-rose-300" : "text-zinc-500"}`}>{descriptionLength} / 12000 字符</span>
                <button type="submit" className={`${button} border-violet-400/25 bg-violet-600/70 text-white hover:bg-violet-500/70`}>{drawing.busy ? "正在提交…" : "生成图片"}</button>
              </div>
            </fieldset>
          </form>
          <p role="status" aria-live="polite" className="min-h-5 text-xs leading-6 text-violet-200">{drawing.message}</p>
          {selected && <article data-drawing-selected={selected.id} className="rounded-xl border border-white/10 bg-black/10 p-4">
            <div className="flex flex-wrap items-center justify-between gap-3"><h3 className="font-medium text-zinc-100">{labels[selected.status]}</h3>
              <div className="flex flex-wrap gap-2">
                <button type="button" disabled={drawing.busy} onClick={() => void drawing.readJob()} className={button}>读取任务状态</button>
                {selected.status === "completed" && selected.artifact && <button type="button" data-drawing-save={selected.id} disabled={drawing.busy} onClick={() => void drawing.saveImage()} className={`${button} border-violet-300/30 bg-violet-500/10`}>保存图片</button>}
                {isStardustDrawingActive(selected) && <button type="button" disabled={drawing.busy} onClick={() => void drawing.cancel()} className={button}>停止生成</button>}
                {!isStardustDrawingActive(selected) && <button type="button" disabled={drawing.busy} onClick={drawing.retry} className={button}>使用此描述再绘制</button>}
                {!isStardustDrawingActive(selected) && <button type="button" disabled={drawing.busy} onClick={() => setDeleteId(selected.id)} className={`${button} text-rose-300`}>删除绘图</button>}
              </div>
            </div>
            <p className="mt-3 whitespace-pre-wrap break-words text-xs leading-6 text-zinc-400">{selected.prompt}</p>
            <p className="mt-2 text-[10px] text-zinc-500">{selected.route.model} · {selected.route.provider} · {selected.options.size ?? "自动尺寸"} · {selected.options.quality ?? "自动质量"}</p>
            {selected.error && <p className="mt-4 whitespace-pre-wrap break-words text-xs text-rose-300">{selected.error}</p>}
            {selected.status === "interrupted" && <p className="mt-3 text-xs leading-6 text-amber-200">上一次生成未完成。不会自动重试；可以使用原描述创建新任务。</p>}
            {drawing.imageLoading && <p className="mt-5 text-xs text-zinc-500">正在校验已保存图片…</p>}
            {drawing.imageError && <p role="alert" className="mt-5 text-xs text-rose-300">{drawing.imageError}</p>}
            {selected.status === "completed" && !drawing.imageUrl && !drawing.imageLoading && <button type="button" onClick={() => void drawing.readImage()} className={`${button} mt-4`}>重新读取图片</button>}
            {drawing.imageUrl && selected.artifact && <figure className="mt-5">
              <img data-drawing-image src={drawing.imageUrl} alt={selected.prompt} className="mx-auto max-h-[55vh] max-w-full rounded-lg object-contain" />
              <figcaption className="mt-3 text-center text-[10px] leading-5 text-zinc-500">{selected.artifact.width} × {selected.artifact.height} · {(selected.artifact.byteLen / 1024).toFixed(1)} KiB · {selected.artifact.mimeType}</figcaption>
            </figure>}
            {deleteId === selected.id && <div role="alert" className="mt-4 flex flex-wrap items-center gap-3 border-t border-white/10 pt-4 text-xs">
              <span>删除此任务和保存的图片？</span><button type="button" disabled={drawing.busy} onClick={() => void drawing.remove()} className={`${button} text-rose-300`}>确认删除绘图</button>
              <button type="button" disabled={drawing.busy} onClick={() => setDeleteId("")} className={button}>保留绘图</button>
            </div>}
          </article>}
        </div>
      </main>
    </div>
  </section>;
}
