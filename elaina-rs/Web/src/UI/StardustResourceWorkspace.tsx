import { useEffect, useState } from "react";
import { useStardustResources } from "../Service/useStardustResources";
import { stardustResourceKindLabel, stardustResourceSizeLabel } from "../Service/stardustResourceTypes";
import StardustResourcePreview from "./StardustResourcePreview";
import StardustKnowledgeIndex from "./StardustKnowledgeIndex";
import { StardustSourceExcerpts } from "./StardustContextCitations";
import { Select } from "./ui/select";
import { Checkbox } from "./ui/checkbox";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";

export type StardustResourceWorkspaceMode = "files" | "notes" | "knowledge";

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

  return <div data-stardust-resource-workspace={mode} className="flex h-full min-h-0 min-w-0 bg-[#0d0d10] font-sans">
    <aside className="flex w-56 shrink-0 flex-col border-r border-line bg-[#111115] p-3" aria-label={knowledge ? "知识库列表" : notes ? "笔记列表" : "文件列表"}>
      {notes && <Button variant="primary" className="mb-2.5" disabled={data.busy} onClick={data.newNote}>新建笔记</Button>}
      {knowledge && <Button variant="primary" className="mb-2.5" disabled={data.busy} onClick={data.newKnowledge}>新建知识库</Button>}
      <div className="min-h-0 flex-1 space-y-1 overflow-y-auto pr-0.5">
        {(knowledge ? data.collections : list).map((item) => <button type="button" key={item.id} data-stardust-source-id={item.id} disabled={data.busy}
          aria-current={selectedId === item.id ? "page" : undefined} onClick={() => void (knowledge ? data.selectKnowledge(item.id) : notes ? data.selectNote(item.id) : data.selectFile(item.id))}
          className={`group block w-full cursor-pointer rounded-lg border px-2.5 py-2 text-left transition duration-150 ${selectedId === item.id ? "border-line-strong bg-accent-soft text-white" : "border-transparent text-ink-muted hover:bg-white/[0.05] hover:text-ink"} disabled:opacity-40`}>
          <span className="block truncate text-xs font-medium">{"name" in item ? item.name : item.displayName}</span>
          <span className="mt-0.5 block text-[10px] text-ink-subtle">{"members" in item ? `${item.members.length} 个成员 · v${item.revision}` : `${stardustResourceKindLabel(item.kind)} · v${item.currentRevision}`}</span>
        </button>)}
        {data.loading && <p className="p-3 text-center text-xs text-ink-subtle">正在读取…</p>}
      </div>
      <div className="border-t border-line pt-2">
        <Button size="sm" variant="ghost" className="w-full justify-center text-ink-subtle hover:text-ink" disabled={data.busy} onClick={() => void data.reloadLists()}>刷新来源列表</Button>
      </div>
    </aside>
    <main className="min-h-0 min-w-0 flex-1 overflow-y-auto p-5 sm:p-6">
      <div className="mx-auto max-w-4xl">
        <p role="status" className="mb-4 min-h-5 text-xs leading-6 text-violet-300">{data.message}</p>
        {!notes && !knowledge && <section className="mb-6 rounded-xl border border-line bg-surface-raised/85 p-5">
          <h2 className="font-sans text-sm font-semibold text-ink">导入文档或图片</h2>
          <p className="mt-1.5 text-xs leading-6 text-ink-muted">支持文本、Markdown、PDF、DOCX、PNG、JPEG、WebP。文件不超过 16 MiB，图片不超过 8 MiB，文本内容不超过 2 MiB。扫描 PDF 无可提取文字时会提示错误。</p>
          <fieldset disabled={data.busy} className="mt-4 space-y-3">
            <input aria-label="选择导入文件" type="file" accept=".txt,.md,.markdown,.pdf,.docx,.png,.jpg,.jpeg,.webp,text/plain,text/markdown,application/pdf,application/vnd.openxmlformats-officedocument.wordprocessingml.document,image/png,image/jpeg,image/webp"
              onChange={(event) => { const file = event.currentTarget.files?.[0]; if (file) data.selectUpload(file); event.currentTarget.value = ""; }} className="block max-w-full text-xs text-ink-muted file:mr-3 file:cursor-pointer file:rounded-lg file:border file:border-line file:bg-white/[0.06] file:px-3 file:py-1.5 file:text-xs file:font-medium file:text-ink file:hover:bg-white/[0.1]" />
            {data.file && <p className="break-all rounded-lg border border-line-strong bg-accent-soft px-3 py-2 text-xs text-violet-200">已选择 {data.file.name} · {stardustResourceSizeLabel(data.file.size)}</p>}
            <Input aria-label="文件显示名称" maxLength={200} value={data.fileName} onChange={(event) => data.setFileName(event.target.value)} placeholder="文件显示名称" />
            <div className="flex gap-2 pt-1">
              <Button variant="primary" disabled={!data.file || !data.fileName.trim()} onClick={() => void data.importFile()}>{data.busy ? "正在保存…" : "导入文件"}</Button>
              {data.file && <Button onClick={() => data.selectUpload(null)}>清除选择</Button>}
            </div>
          </fieldset>
        </section>}

        {notes && <section className="space-y-4 rounded-xl border border-line bg-surface-raised/85 p-5" data-stardust-note-editor>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="font-sans text-sm font-semibold text-ink">{data.noteContent ? "编辑笔记" : "新建笔记"}</h2>
            {data.noteContent && <Button size="sm" disabled={data.busy} onClick={() => void data.selectNote(data.noteContent!.resource.id)}>重新读取笔记</Button>}
          </div>
          {data.noteContent && <div className="flex flex-wrap items-center gap-2 text-xs text-ink-muted">
            <span>笔记版本</span>
            <Select
              aria-label="笔记版本"
              disabled={data.busy}
              value={String(data.noteContent.revision.revision)}
              onChange={(val) => void data.selectNote(data.noteContent!.resource.id, Number(val))}
              className="w-auto"
              options={data.noteContent.resource.revisions.map((revision) => ({ value: String(revision.revision), label: `v${revision.revision} · ${revision.displayName}` }))}
            />
            {historicalNote && <span className="text-amber-300">历史版本只读，重新读取最新版本后可编辑。</span>}
          </div>}
          <fieldset disabled={locked || historicalNote} className="space-y-3">
            <Input aria-label="笔记标题" maxLength={200} value={data.noteTitle} onChange={(event) => data.setNoteTitle(event.target.value)} placeholder="笔记标题" />
            <Textarea className="resize-y leading-7" aria-label="笔记正文" rows={18} value={data.noteText} onChange={(event) => data.setNoteText(event.target.value)} placeholder="写下需要保存的内容" />
            <Button variant="primary" disabled={!data.noteTitle.trim() || !data.noteText.trim()} onClick={() => void data.saveNote()}>{data.busy ? "正在保存…" : "保存笔记"}</Button>
          </fieldset>
          {data.noteContent && <p className="break-all font-mono text-[10px] text-ink-subtle">{data.noteContent.resource.id} · v{data.noteContent.revision.revision} · {data.noteContent.revision.contentHash}</p>}
        </section>}

        {knowledge && <section className="space-y-5 rounded-xl border border-line bg-surface-raised/85 p-5" data-stardust-knowledge-editor>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h2 className="font-sans text-sm font-semibold text-ink">{data.knowledge ? data.knowledge.name : "新建知识库"}</h2>
            {data.knowledge && <Button size="sm" disabled={data.busy} onClick={() => void data.selectKnowledge(data.knowledge!.id)}>重新读取知识库</Button>}
          </div>
          <p className="text-xs leading-6 text-ink-muted">用关键词和本地语义向量检索已选文档与笔记。成员固定到所选版本；笔记编辑后，可明确更新成员版本。</p>
          {data.knowledge && <StardustKnowledgeIndex knowledgeId={data.knowledge.id} />}
          <fieldset disabled={locked} className="space-y-3.5">
            <Input aria-label="知识库名称" maxLength={200} value={data.knowledgeName} onChange={(event) => data.setKnowledgeName(event.target.value)} placeholder="知识库名称" />
            <div aria-label="知识库成员" className="max-h-72 space-y-1.5 overflow-y-auto rounded-lg border border-line bg-field p-3">
              {data.resources.filter((item) => item.kind !== "image").map((item) => { const pinned = data.members.find((member) => member.id === item.id); return <div key={item.id} className="flex flex-wrap items-center gap-3 rounded-lg border border-line bg-surface-raised/60 p-2.5 text-xs text-ink-muted transition hover:border-white/15">
                <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5"><Checkbox aria-label={`知识库成员 ${item.id}`} checked={!!pinned} disabled={!pinned && data.members.length >= 128}
                  onCheckedChange={(checked) => data.setMembers(checked ? [...data.members, { id: item.id, revision: item.currentRevision }] : data.members.filter((member) => member.id !== item.id))} />
                  <span className="break-all font-medium text-ink">{item.displayName} · <span className="text-ink-subtle">{stardustResourceKindLabel(item.kind)} · v{pinned?.revision ?? item.currentRevision}</span></span></label>
                {pinned && pinned.revision !== item.currentRevision && <Button size="sm" variant="warning" onClick={() => data.setMembers(data.members.map((member) => member.id === item.id ? { id: item.id, revision: item.currentRevision } : member))}>更新到 v{item.currentRevision}</Button>}
              </div>; })}
              {data.members.filter((member) => !data.resources.some((item) => item.id === member.id)).map((member) => <div key={member.id} className="flex items-center justify-between gap-2 rounded-lg border border-warning/30 bg-warning/10 p-2.5 text-xs text-amber-200"><span className="break-all">成员 {member.id} · v{member.revision} 不在当前来源列表中</span><Button size="sm" onClick={() => data.setMembers(data.members.filter((item) => item.id !== member.id))}>移除成员</Button></div>)}
            </div>
            <Button variant="primary" disabled={!data.knowledgeName.trim()} onClick={() => void data.saveKnowledge()}>{data.busy ? "正在保存…" : "保存知识库"}</Button>
          </fieldset>
          {data.knowledge && <section className="space-y-3 border-t border-line pt-5">
            <h3 className="font-sans text-sm font-semibold text-ink">知识库检索 · v{data.knowledge.revision}</h3>
            <div className="flex gap-2.5"><Input aria-label="知识库检索词" maxLength={4096} value={data.query} onChange={(event) => data.setQuery(event.target.value)} placeholder="输入问题或关键词" />
              <Button variant="accent" disabled={locked || data.searching || !data.query.trim()} onClick={() => void data.search()}>{data.searching ? "正在检索…" : "检索"}</Button></div>
            {data.searchResult && <div data-stardust-knowledge-search className="space-y-3"><p data-stardust-retrieval-mode={data.searchResult.retrievalMode} className="break-words text-xs text-ink-muted">“{data.searchedQuery}” · {data.searchResult.retrievalMode === "hybrid" ? "关键词与语义混合检索" : "关键词检索"} · {data.searchResult.excerpts.length} 条结果 · 知识库 v{data.searchResult.collection.expectedRevision}{data.searchResult.coverage && data.searchResult.coverage.embedded < data.searchResult.coverage.chunks && ` · 语义索引 ${data.searchResult.coverage.embedded}/${data.searchResult.coverage.chunks} 段`}</p>
              <StardustSourceExcerpts excerpts={data.searchResult.excerpts} />{!data.searchResult.excerpts.length && <p className="text-xs text-ink-subtle">没有匹配的内容，请换个说法再试。</p>}</div>}
          </section>}
        </section>}

        {!notes && !knowledge && data.reading.file && <p className="animate-pulse text-xs text-ink-muted">正在读取内容…</p>}
        {!notes && !knowledge && data.fileContent && <div className="space-y-4 rounded-xl border border-line bg-surface-raised/85 p-5">
          <div className="flex flex-wrap items-center gap-3">
            <Select
              aria-label="文件版本"
              value={String(data.fileContent.revision.revision)}
              disabled={data.busy}
              onChange={(val) => void data.selectFile(data.fileContent!.resource.id, Number(val))}
              className="w-auto"
              options={data.fileContent.resource.revisions.map((revision) => ({ value: String(revision.revision), label: `v${revision.revision} · ${revision.displayName}` }))}
            />
            <Button size="sm" disabled={data.busy} onClick={() => void data.selectFile(data.fileContent!.resource.id)}>重新读取文件</Button>
          </div>
          <StardustResourcePreview content={data.fileContent} />
        </div>}
        {(knowledge ? !!data.knowledge : !!selectedContent) && <div className="mt-6 border-t border-line pt-4">
          {deleting ? <div role="alert" className="flex flex-wrap items-center gap-3 rounded-lg border border-danger/30 bg-danger/10 p-3 text-xs text-rose-200"><span>删除{knowledge ? "此知识库" : "此来源"}？已有对话的引用快照仍会保留。</span>
            <Button size="sm" variant="danger" disabled={locked} onClick={() => void (knowledge ? data.deleteKnowledge() : data.deleteResource(selectedContent!)).then((ok) => { if (ok) setDeleting(false); })}>确认删除来源</Button>
            <Button size="sm" disabled={data.busy} onClick={() => setDeleting(false)}>保留来源</Button></div>
            : <Button size="sm" variant="danger" disabled={locked} onClick={() => setDeleting(true)}>{knowledge ? "删除知识库" : notes ? "删除笔记" : "删除文件"}</Button>}
        </div>}
      </div>
    </main>
  </div>;
}
