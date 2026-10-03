import { MAX_STARDUST_RESOURCE_IMAGE_BYTES } from "../Service/stardustResourceFile";
import { stardustResourceKindLabel, stardustResourceSizeLabel, type StardustResourceContent } from "../Service/stardustResourceTypes";

export function stardustResourceImageUrl(content: StardustResourceContent): string | null {
  const encoded = content.originalBase64;
  if (content.resource.kind !== "image" || !encoded || !["image/png", "image/jpeg", "image/webp"].includes(content.revision.mimeType)
    || content.revision.byteLen > MAX_STARDUST_RESOURCE_IMAGE_BYTES || encoded.length > 4 * Math.ceil(MAX_STARDUST_RESOURCE_IMAGE_BYTES / 3)
    || encoded.length % 4 !== 0 || !/^[A-Za-z0-9+/]*={0,2}$/.test(encoded)) return null;
  return `data:${content.revision.mimeType};base64,${encoded}`;
}

export default function StardustResourcePreview({ content }: { content: StardustResourceContent }) {
  const url = stardustResourceImageUrl(content);
  return <section data-stardust-resource-preview={content.resource.id} className="min-w-0 space-y-4">
    <div className="flex flex-wrap items-start justify-between gap-3">
      <h3 className="break-all text-sm font-semibold text-zinc-100">{content.revision.displayName}</h3>
      <span className="rounded-lg border border-purple-500/20 bg-purple-950/20 px-2 py-0.5 text-xs text-purple-300">{stardustResourceKindLabel(content.resource.kind)} · v{content.revision.revision} · {stardustResourceSizeLabel(content.revision.byteLen)}</span>
    </div>
    <details className="rounded-xl border border-white/10 bg-black/25 px-3.5 py-2.5 text-[11px] text-zinc-400 backdrop-blur-sm">
      <summary className="cursor-pointer font-medium hover:text-zinc-200">来源与版本</summary>
      <dl className="mt-2.5 space-y-1 font-mono text-[10px] break-all text-zinc-400"><div>来源：{content.resource.id}</div><div>内容哈希：{content.revision.contentHash}</div>
        {content.revision.textHash && <div>文本哈希：{content.revision.textHash}</div>}<div>格式：{content.revision.mimeType}</div>
        {content.revision.image && <div>尺寸：{content.revision.image.width} × {content.revision.image.height}</div>}
      </dl>
    </details>
    {content.resource.kind === "image" ? url
      ? <div className="overflow-hidden rounded-2xl border border-white/10 bg-black/40 p-2 shadow-2xl">
          <img src={url} alt={content.revision.displayName} className="mx-auto max-h-[32rem] max-w-full rounded-xl object-contain shadow-inner" />
        </div>
      : <p role="status" className="rounded-xl border border-white/10 bg-black/20 p-4 text-center text-xs text-zinc-400">图片预览不可用，请重新读取。</p>
      : <div className="space-y-4 text-sm leading-7 text-zinc-300">
        {(content.pages.length ? content.pages : [{ text: content.text }]).map((page, index) => <article key={index} className="rounded-2xl border border-white/10 bg-black/30 p-5 shadow-lg backdrop-blur-sm">
          {page.page != null && <div className="mb-2.5 text-[10px] font-medium tracking-wider uppercase text-purple-300">第 {page.page} 页</div>}
          <div className="whitespace-pre-wrap break-words">{page.text}</div>
        </article>)}
      </div>}
  </section>;
}
