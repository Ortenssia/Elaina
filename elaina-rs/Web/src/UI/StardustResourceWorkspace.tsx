import { useEffect, useState } from "react";
import { useStardustResources } from "../Service/useStardustResources";
import { stardustResourceKindLabel, stardustResourceSizeLabel } from "../Service/stardustResourceTypes";
import StardustResourcePreview from "./StardustResourcePreview";
import { StardustSourceExcerpts } from "./StardustContextCitations";
import StardustSelect from "./StardustSelect";

export type StardustResourceWorkspaceMode = "files" | "notes" | "knowledge";
const button = "inline-flex items-center justify-center rounded-xl border border-white/10 bg-white/[0.04] px-3.5 py-2 text-xs font-medium text-zinc-200 shadow-sm backdrop-blur-sm transition hover:border-purple-400/30 hover:bg-white/[0.08] hover:text-white active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40";
const input = "w-full min-w-0 rounded-xl border border-white/10 bg-black/40 px-3.5 py-2.5 text-sm text-zinc-100 placeholder-zinc-500 shadow-inner outline-none transition focus:border-purple-400/50 focus:bg-black/60 focus:ring-1 focus:ring-purple-400/30 disabled:opacity-40";

export default function StardustResourceWorkspace({ mode, onBusyChange }: { mode: StardustResourceWorkspaceMode; onBusyChange?: (busy: boolean) => void }) {
  const data = useStardustResources(onBusyChange);
  const [deleting, setDeleting] = useState(false);
  useEffect(() => { setDeleting(false); }, [mode, data.fileContent?.resource.id, data.noteContent?.resource.id, data.knowledge?.id]);
  const notes = mode === "notes", knowledge = mode === "knowledge";
  const selectedContent = notes ? data.noteContent : data.fileContent;
  const historicalNote = notes && !!data.noteContent && data.noteContent.revision.revision !== data.noteContent.resource.currentRevision;
  const list = data.resources.filter((resource) => notes ? resource.kind === "note" : resource.kind !== "note");
  const locked = data.busy || (notes ? data.reading.note : knowledge ? data.reading.knowledge : data.reading.file);
  const selectedId = knowledge ? data.knowledge?.id : selectedContent?.resource.id;

  return <div data-stardust-resource-workspace={mode} className="flex h-full min-h-0 min-w-0 font-sans bg-gradient-to-b from-purple-950/10 via-black/20 to-black/40">
    <aside className="flex w-60 shrink-0 flex-col border-r border-white/10 bg-black/25 p-3.5 backdrop-blur-md" aria-label={knowledge ? "知识库列表" : notes ? "笔记列表" : "文件列表"}>
      {notes && <button type="button" disabled={data.busy} onClick={data.newNote} className={`${button} mb-2 border-purple-400/30 bg-purple-600/20 text-purple-200 hover:bg-purple-600/30`}>新建笔记</button>}
      {knowledge && <button type="button" disabled={data.busy} onClick={data.newKnowledge} className={`${button} mb-2 border-purple-400/30 bg-purple-600/20 text-purple-200 hover:bg-purple-600/30`}>新建知识库</button>}
      <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pr-1">
        {(knowledge ? data.collections : list).map((item) => <button type="button" key={item.id} data-stardust-source-id={item.id} disabled={data.busy}
          aria-current={selectedId === item.id ? "page" : undefined} onClick={() => void (knowledge ? data.selectKnowledge(item.id) : notes ? data.selectNote(item.id) : data.selectFile(item.id))}
          className={`group block w-full rounded-xl border p-3 text-left transition-all ${selectedId === item.id ? "border-purple-400/40 bg-purple-500/15 text-zinc-100 shadow-[0_0_15px_rgba(168,85,247,0.12)] ring-1 ring-purple-400/20" : "border-white/5 bg-white/[0.02] text-zinc-400 hover:border-white/15 hover:bg-white/[0.05] hover:text-zinc-200"} disabled:opacity-40`}>
          <span className="block truncate text-xs font-medium group-hover:text-white">{"name" in item ? item.name : item.displayName}</span>
          <span className="mt-1 block text-[10px] text-zinc-500 group-hover:text-zinc-400">{"members" in item ? `${item.members.length} 个成员 · v${item.revision}` : `${stardustResourceKindLabel(item.kind)} · v${item.currentRevision}`}</span>
        </button>)}
        {data.loading && <p className="p-3 text-center text-xs text-zinc-500">正在读取…</p>}
      </div>
      <div className="pt-2 border-t border-white/5">
        <button type="button" disabled={data.busy} onClick={() => void data.reloadLists()} className={`${button} w-full`}>刷新来源列表</button>
      </div>
    </aside>
    <main className="min-h-0 min-w-0 flex-1 overflow-y-auto p-5 sm:p-6">
      <p role="status" className="mb-4 min-h-5 text-xs leading-6 text-purple-200">{data.message}</p>
      {!notes && !knowledge && <section className="mb-6 rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md">
        <h2 className="flex items-center gap-2 text-base font-semibold tracking-wide text-zinc-100">
          <span className="text-purple-400">✦</span> 导入文档或图片
        </h2>
        <p className="mt-2 text-xs leading-6 text-zinc-400">支持文本、Markdown、PDF、DOCX、PNG、JPEG、WebP。文件不超过 16 MiB，图片不超过 8 MiB，文本内容不超过 2 MiB。扫描 PDF 无可提取文字时会提示错误。</p>
        <fieldset disabled={data.busy} className="mt-4 space-y-3.5">
          <input aria-label="选择导入文件" type="file" accept=".txt,.md,.markdown,.pdf,.docx,.png,.jpg,.jpeg,.webp,text/plain,text/markdown,application/pdf,application/vnd.openxmlformats-officedocument.wordprocessingml.document,image/png,image/jpeg,image/webp"
            onChange={(event) => { const file = event.currentTarget.files?.[0]; if (file) data.selectUpload(file); event.currentTarget.value = ""; }} className="block max-w-full text-xs text-zinc-400 file:mr-3 file:rounded-xl file:border file:border-white/10 file:bg-white/[0.06] file:px-3 file:py-1.5 file:text-xs file:font-medium file:text-zinc-200 file:hover:bg-white/[0.1] file:cursor-pointer" />
          {data.file && <p className="break-all rounded-lg border border-purple-500/20 bg-purple-950/20 px-3 py-2 text-xs text-purple-200">已选择 {data.file.name} · {stardustResourceSizeLabel(data.file.size)}</p>}
          <input aria-label="文件显示名称" maxLength={200} value={data.fileName} onChange={(event) => data.setFileName(event.target.value)} placeholder="文件显示名称" className={input} />
          <div className="flex gap-2.5 pt-1">
            <button type="button" disabled={!data.file || !data.fileName.trim()} onClick={() => void data.importFile()} className={`${button} border-purple-400/40 bg-gradient-to-r from-purple-600 to-indigo-600 text-white font-medium hover:from-purple-500 hover:to-indigo-500`}>{data.busy ? "正在保存…" : "导入文件"}</button>
            {data.file && <button type="button" onClick={() => data.selectUpload(null)} className={button}>清除选择</button>}
          </div>
        </fieldset>
      </section>}

      {notes && <section className="space-y-4" data-stardust-note-editor>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="flex items-center gap-2 text-base font-semibold tracking-wide text-zinc-100">
            <span className="text-purple-400">✦</span> {data.noteContent ? "编辑笔记" : "新建笔记"}
          </h2>
          {data.noteContent && <button type="button" disabled={data.busy} onClick={() => void data.selectNote(data.noteContent!.resource.id)} className={button}>重新读取笔记</button>}
        </div>
        {data.noteContent && <div className="flex flex-wrap items-center gap-2 text-xs text-zinc-400">
          <span>笔记版本</span>
          <StardustSelect
            aria-label="笔记版本"
            disabled={data.busy}
            value={String(data.noteContent.revision.revision)}
            onChange={(val) => void data.selectNote(data.noteContent!.resource.id, Number(val))}
            className="w-auto"
            options={data.noteContent.resource.revisions.map((revision) => ({ value: String(revision.revision), label: `v${revision.revision} · ${revision.displayName}` }))}
          />
          {historicalNote && <span className="text-amber-300">历史版本只读，重新读取最新版本后可编辑。</span>}
        </div>}
        <fieldset disabled={locked || historicalNote} className="space-y-3.5">
          <input aria-label="笔记标题" maxLength={200} value={data.noteTitle} onChange={(event) => data.setNoteTitle(event.target.value)} placeholder="笔记标题" className={input} />
          <textarea aria-label="笔记正文" rows={18} value={data.noteText} onChange={(event) => data.setNoteText(event.target.value)} placeholder="写下需要保存的内容" className={`${input} resize-y leading-7`} />
          <button type="button" disabled={!data.noteTitle.trim() || !data.noteText.trim()} onClick={() => void data.saveNote()} className={`${button} border-purple-400/40 bg-gradient-to-r from-purple-600 to-indigo-600 text-white font-medium hover:from-purple-500 hover:to-indigo-500`}>{data.busy ? "正在保存…" : "保存笔记"}</button>
        </fieldset>
        {data.noteContent && <p className="break-all font-mono text-[10px] text-zinc-500">{data.noteContent.resource.id} · v{data.noteContent.revision.revision} · {data.noteContent.revision.contentHash}</p>}
      </section>}

      {knowledge && <section className="space-y-5" data-stardust-knowledge-editor>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="flex items-center gap-2 text-base font-semibold tracking-wide text-zinc-100">
            <span className="text-purple-400">✦</span> {data.knowledge ? data.knowledge.name : "新建知识库"}
          </h2>
          {data.knowledge && <button type="button" disabled={data.busy} onClick={() => void data.selectKnowledge(data.knowledge!.id)} className={button}>重新读取知识库</button>}
        </div>
        <p className="text-xs leading-6 text-zinc-400">按关键词检索已选文档与笔记。成员固定到所选版本；笔记编辑后，可明确更新成员版本。</p>
        <fieldset disabled={locked} className="space-y-4">
          <input aria-label="知识库名称" maxLength={200} value={data.knowledgeName} onChange={(event) => data.setKnowledgeName(event.target.value)} placeholder="知识库名称" className={input} />
          <div aria-label="知识库成员" className="max-h-72 space-y-2 overflow-y-auto rounded-2xl border border-white/10 bg-black/30 p-3.5 shadow-inner">
            {data.resources.filter((item) => item.kind !== "image").map((item) => { const pinned = data.members.find((member) => member.id === item.id); return <div key={item.id} className="flex flex-wrap items-center gap-3 rounded-xl border border-white/5 bg-white/[0.02] p-2.5 text-xs text-zinc-300 transition hover:border-white/15">
              <label className="flex min-w-0 flex-1 items-center gap-2.5 cursor-pointer"><input type="checkbox" aria-label={`知识库成员 ${item.id}`} checked={!!pinned} disabled={!pinned && data.members.length >= 128} className="rounded accent-purple-500"
                onChange={(event) => data.setMembers(event.target.checked ? [...data.members, { id: item.id, revision: item.currentRevision }] : data.members.filter((member) => member.id !== item.id))} />
                <span className="break-all font-medium">{item.displayName} · <span className="text-zinc-500">{stardustResourceKindLabel(item.kind)} · v{pinned?.revision ?? item.currentRevision}</span></span></label>
              {pinned && pinned.revision !== item.currentRevision && <button type="button" onClick={() => data.setMembers(data.members.map((member) => member.id === item.id ? { id: item.id, revision: item.currentRevision } : member))} className={`${button} border-amber-400/30 bg-amber-500/10 text-amber-200 hover:bg-amber-500/20`}>更新到 v{item.currentRevision}</button>}
            </div>; })}
            {data.members.filter((member) => !data.resources.some((item) => item.id === member.id)).map((member) => <div key={member.id} className="flex items-center justify-between gap-2 rounded-xl border border-amber-500/30 bg-amber-950/20 p-2.5 text-xs text-amber-200"><span className="break-all">成员 {member.id} · v{member.revision} 不在当前来源列表中</span><button type="button" onClick={() => data.setMembers(data.members.filter((item) => item.id !== member.id))} className={button}>移除成员</button></div>)}
          </div>
          <button type="button" disabled={!data.knowledgeName.trim()} onClick={() => void data.saveKnowledge()} className={`${button} border-purple-400/40 bg-gradient-to-r from-purple-600 to-indigo-600 text-white font-medium hover:from-purple-500 hover:to-indigo-500`}>{data.busy ? "正在保存…" : "保存知识库"}</button>
        </fieldset>
        {data.knowledge && <section className="space-y-3.5 border-t border-white/10 pt-5.5">
          <h3 className="flex items-center gap-2 text-sm font-semibold text-zinc-200">
            <span className="text-purple-400">✦</span> 本地关键词检索 · v{data.knowledge.revision}
          </h3>
          <div className="flex gap-3"><input aria-label="知识库检索词" maxLength={4096} value={data.query} onChange={(event) => data.setQuery(event.target.value)} placeholder="输入关键词" className={input} />
            <button type="button" disabled={locked || data.searching || !data.query.trim()} onClick={() => void data.search()} className={`${button} shrink-0 border-purple-400/30 bg-purple-600/20 text-purple-200 hover:bg-purple-600/30`}>{data.searching ? "正在检索…" : "检索"}</button></div>
          {data.searchResult && <div data-stardust-knowledge-search className="space-y-3"><p className="break-words text-xs text-zinc-400">关键词“{data.searchedQuery}” · {data.searchResult.excerpts.length} 条结果 · 知识库 v{data.searchResult.collection.expectedRevision}</p>
            <StardustSourceExcerpts excerpts={data.searchResult.excerpts} />{!data.searchResult.excerpts.length && <p className="text-xs text-zinc-500">没有匹配的内容，请尝试其他关键词。</p>}</div>}
        </section>}
      </section>}

      {!notes && !knowledge && data.reading.file && <p className="text-xs text-zinc-400 animate-pulse">正在读取内容…</p>}
      {!notes && !knowledge && data.fileContent && <div className="space-y-4">
        <div className="flex flex-wrap items-center gap-3">
          <StardustSelect
            aria-label="文件版本"
            value={String(data.fileContent.revision.revision)}
            disabled={data.busy}
            onChange={(val) => void data.selectFile(data.fileContent!.resource.id, Number(val))}
            className="w-auto"
            options={data.fileContent.resource.revisions.map((revision) => ({ value: String(revision.revision), label: `v${revision.revision} · ${revision.displayName}` }))}
          />
          <button type="button" disabled={data.busy} onClick={() => void data.selectFile(data.fileContent!.resource.id)} className={button}>重新读取文件</button>
        </div>
        <StardustResourcePreview content={data.fileContent} />
      </div>}
      {(knowledge ? !!data.knowledge : !!selectedContent) && <div className="mt-8 border-t border-white/10 pt-4.5">
        {deleting ? <div role="alert" className="flex flex-wrap items-center gap-3 rounded-xl border border-rose-500/30 bg-rose-950/25 p-3.5 text-xs text-rose-200"><span>删除{knowledge ? "此知识库" : "此来源"}？已有对话的引用快照仍会保留。</span>
          <button type="button" disabled={locked} onClick={() => void (knowledge ? data.deleteKnowledge() : data.deleteResource(selectedContent!)).then((ok) => { if (ok) setDeleting(false); })} className={`${button} border-rose-500/40 bg-rose-500/20 text-rose-200`}>确认删除来源</button>
          <button type="button" disabled={data.busy} onClick={() => setDeleting(false)} className={button}>保留来源</button></div>
          : <button type="button" disabled={locked} onClick={() => setDeleting(true)} className={`${button} border-rose-500/30 text-rose-300 hover:bg-rose-500/10`}>{knowledge ? "删除知识库" : notes ? "删除笔记" : "删除文件"}</button>}
      </div>}
    </main>
  </div>;
}
