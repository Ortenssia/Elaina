import type { useStardustChatSources } from "../Service/useStardustChatSources";
import type { StardustResourceSummary } from "../Service/stardustResourceTypes";
import StardustResourcePreview from "./StardustResourcePreview";
import { StardustSourceExcerpts } from "./StardustContextCitations";
import { Checkbox } from "./ui/checkbox";

const button = "rounded-lg border border-white/10 px-2 py-1 text-[10px] text-zinc-400 hover:bg-white/10 disabled:opacity-40";
export default function StardustChatSources({ sources, disabled, query }: { sources: ReturnType<typeof useStardustChatSources>; disabled: boolean; query: string }) {
  const imageCount = sources.attachmentRefs.filter((ref) => sources.resources.some((item) => item.id === ref.id && item.kind === "image")).length;
  const renderResource = (item: StardustResourceSummary, note: boolean) => {
    const selected = (note ? sources.noteRefs : sources.attachmentRefs), update = note ? sources.setNoteRefs : sources.setAttachmentRefs;
    const pinned = selected.find((ref) => ref.id === item.id), revision = pinned?.revision ?? item.currentRevision;
    return <div key={item.id} className="flex flex-wrap items-center gap-2 text-xs text-zinc-400">
      <label className="flex min-w-0 flex-1 items-center gap-2"><Checkbox aria-label={`聊天${note ? "笔记" : "附件"} ${item.id}`} checked={!!pinned}
        disabled={disabled || (!pinned && (selected.length >= 8 || (!note && item.kind === "image" && imageCount >= 4)))}
        onCheckedChange={(checked) => update(checked ? [...selected, { id: item.id, revision: item.currentRevision }] : selected.filter((ref) => ref.id !== item.id))} />
        <span className="break-all">{item.displayName} · v{revision}{item.kind === "image" ? " · 图片" : ""}</span></label>
      {pinned && revision !== item.currentRevision && <button type="button" disabled={disabled} className={button} onClick={() => update(selected.map((ref) => ref.id === item.id ? { id: item.id, revision: item.currentRevision } : ref))}>使用 v{item.currentRevision}</button>}
      <button type="button" disabled={disabled} className={button} onClick={() => void sources.previewResource(item.id, revision)}>预览</button>
    </div>;
  };
  return <details data-stardust-chat-sources className="mt-3">
    <summary className="cursor-pointer text-xs text-zinc-500">引用资料 · {sources.attachmentRefs.length} 个附件 · {sources.noteRefs.length} 篇笔记 · {sources.knowledgeBaseRefs.length} 个知识库</summary>
    <div className="mt-3 space-y-4 rounded-lg border border-white/10 p-3">
      <p className="text-[10px] leading-5 text-zinc-500">只发送勾选的资料；预览不会自动选择。引用内容作为参考材料。单次最多 8 个附件、8 篇笔记、4 个知识库，其中图片最多 4 张。正文总计不超过 32,000 字符，图片编码总计不超过 16 MiB；较长文档可加入知识库检索。</p>
      <button type="button" disabled={disabled || sources.loading} onClick={() => void sources.reload()} className={button}>{sources.loading ? "正在读取来源…" : "刷新可选来源"}</button>
      {sources.message && <p role="status" className="text-xs leading-6 text-violet-200">{sources.message}</p>}
      <div className="grid gap-4 lg:grid-cols-2">
        <section className="space-y-2"><h3 className="text-xs text-zinc-200">附件</h3>{sources.resources.filter((item) => item.kind !== "note").map((item) => renderResource(item, false))}
          {!sources.loading && !sources.resources.some((item) => item.kind !== "note") && <p className="text-[10px] text-zinc-600">先在文件工作区导入资料。</p>}</section>
        <section className="space-y-2"><h3 className="text-xs text-zinc-200">笔记</h3>{sources.resources.filter((item) => item.kind === "note").map((item) => renderResource(item, true))}
          {!sources.loading && !sources.resources.some((item) => item.kind === "note") && <p className="text-[10px] text-zinc-600">先在笔记工作区保存内容。</p>}</section>
      </div>
      <section className="space-y-2"><h3 className="text-xs text-zinc-200">知识库 · 本地关键词检索</h3>
        {sources.collections.map((item) => { const pinned = sources.knowledgeBaseRefs.find((ref) => ref.id === item.id), revision = pinned?.expectedRevision ?? item.revision; return <div key={item.id} className="flex flex-wrap items-center gap-2 text-xs text-zinc-400">
          <label className="flex min-w-0 flex-1 items-center gap-2"><Checkbox aria-label={`聊天知识库 ${item.id}`} checked={!!pinned} disabled={disabled || (!pinned && sources.knowledgeBaseRefs.length >= 4)}
            onCheckedChange={(checked) => sources.setKnowledgeBaseRefs(checked ? [...sources.knowledgeBaseRefs, { id: item.id, expectedRevision: item.revision }] : sources.knowledgeBaseRefs.filter((ref) => ref.id !== item.id))} />
            <span className="break-all">{item.name} · v{revision} · {item.members.length} 个成员</span></label>
          {pinned && revision !== item.revision && <button type="button" disabled={disabled} className={button} onClick={() => sources.setKnowledgeBaseRefs(sources.knowledgeBaseRefs.map((ref) => ref.id === item.id ? { id: item.id, expectedRevision: item.revision } : ref))}>使用 v{item.revision}</button>}
          <button type="button" disabled={disabled || !query.trim()} className={button} onClick={() => void sources.previewKnowledge(item.id, revision, query)}>预览检索</button>
        </div>; })}
      </section>
      {[...sources.attachmentRefs, ...sources.noteRefs].filter((ref) => !sources.resources.some((item) => item.id === ref.id)).map((ref) => <div key={ref.id} className="flex items-center gap-2 text-xs text-amber-200"><span className="break-all">来源 {ref.id} · v{ref.revision} 不在当前列表中</span><button type="button" disabled={disabled} className={button} onClick={() => { sources.setAttachmentRefs(sources.attachmentRefs.filter((item) => item.id !== ref.id)); sources.setNoteRefs(sources.noteRefs.filter((item) => item.id !== ref.id)); }}>移除引用</button></div>)}
      {sources.knowledgeBaseRefs.filter((ref) => !sources.collections.some((item) => item.id === ref.id)).map((ref) => <div key={ref.id} className="flex items-center gap-2 text-xs text-amber-200"><span className="break-all">知识库 {ref.id} 不在当前列表中</span><button type="button" disabled={disabled} className={button} onClick={() => sources.setKnowledgeBaseRefs(sources.knowledgeBaseRefs.filter((item) => item.id !== ref.id))}>移除引用</button></div>)}
      {sources.previewing && <p className="text-xs text-zinc-500">正在读取预览…</p>}
      {sources.preview && <div className="max-h-96 overflow-y-auto"><StardustResourcePreview content={sources.preview} /></div>}
      {sources.searchPreview && <div className="max-h-96 overflow-y-auto"><p className="mb-2 break-words text-[10px] text-zinc-500">关键词预览“{sources.searchPreviewQuery}” · 知识库 v{sources.searchPreview.collection.expectedRevision}。提交时按发送的输入检索并固定实际引用片段。</p><StardustSourceExcerpts excerpts={sources.searchPreview.excerpts} /></div>}
    </div>
  </details>;
}
