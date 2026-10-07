import type { StardustResourceContextSnapshot, StardustResourceExcerpt } from "../Service/stardustResourceTypes";

export function StardustSourceExcerpts({ excerpts }: { excerpts: StardustResourceExcerpt[] }) {
  return <div className="space-y-3">{excerpts.map((excerpt) => <article key={excerpt.citationId} data-stardust-citation-id={excerpt.citationId} className="rounded-lg border border-white/10 bg-black/15 p-3">
    <div className="flex flex-wrap gap-x-3 gap-y-1 text-[10px] text-violet-200"><span>[{excerpt.citationId}] {excerpt.displayName}</span><span>v{excerpt.source.revision}</span>
      {excerpt.page != null && <span>第 {excerpt.page} 页</span>}{excerpt.lineStart != null && <span>行 {excerpt.lineStart}{excerpt.lineEnd != null && excerpt.lineEnd !== excerpt.lineStart ? `–${excerpt.lineEnd}` : ""}</span>}
      {excerpt.collectionId && <span>知识库 {excerpt.collectionId} · v{excerpt.collectionRevision}</span>}
    </div>
    <p className="mt-2 whitespace-pre-wrap break-words text-xs leading-6 text-zinc-300">{excerpt.text}</p>
    <details className="mt-2 break-all text-[10px] text-zinc-600"><summary className="cursor-pointer">来源标识与内容哈希</summary><div className="mt-1">{excerpt.source.id} · {excerpt.contentHash}</div></details>
  </article>)}</div>;
}

export default function StardustContextCitations({ snapshot }: { snapshot: StardustResourceContextSnapshot }) {
  const images = snapshot.images ?? [];
  if (!snapshot.resources.length && !snapshot.collections.length && !snapshot.excerpts.length && !images.length) return null;
  return <details data-stardust-context-snapshot className="rounded-xl border border-white/10 px-4 py-3">
    <summary className="cursor-pointer text-xs text-violet-200">引用快照 · {snapshot.resources.length} 个来源 · {snapshot.collections.length} 个知识库 · {images.length} 张图片</summary>
    <div className="mt-3 space-y-3">
      <p className="text-[10px] leading-5 text-zinc-500">保留提交时使用的版本，后续编辑或删除来源不会改变这里的内容。{snapshot.retrievalMode === "keyword" && "知识库使用本地关键词检索。"}{snapshot.retrievalMode === "hybrid" && "知识库使用关键词与本地语义向量混合检索。"}</p>
      <div className="space-y-1 break-all text-[10px] text-zinc-500">{snapshot.resources.map((source) => <div key={`${source.id}/${source.revision}`}>来源 {source.id} · v{source.revision}</div>)}
        {snapshot.collections.map((source) => <div key={`${source.id}/${source.expectedRevision}`}>知识库 {source.id} · v{source.expectedRevision}</div>)}
      </div>
      {images.map((source) => <div key={`${source.source.id}/${source.source.revision}`} className="rounded-lg border border-white/10 p-3 text-[10px] text-zinc-400">
        <div>{source.displayName} · v{source.source.revision} · {source.width} × {source.height}</div><div className="mt-1 break-all text-zinc-600">{source.source.id} · {source.mimeType} · {source.blobHash}</div>
      </div>)}
      <StardustSourceExcerpts excerpts={snapshot.excerpts} />
    </div>
  </details>;
}
