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
      <span className="text-xs text-zinc-500">{stardustResourceKindLabel(content.resource.kind)} · v{content.revision.revision} · {stardustResourceSizeLabel(content.revision.byteLen)}</span>
    </div>
    <details className="rounded-lg border border-white/10 px-3 py-2 text-[10px] text-zinc-500">
      <summary className="cursor-pointer">来源与版本</summary>
      <dl className="mt-2 space-y-1 break-all"><div>来源：{content.resource.id}</div><div>内容哈希：{content.revision.contentHash}</div>
        {content.revision.textHash && <div>文本哈希：{content.revision.textHash}</div>}<div>格式：{content.revision.mimeType}</div>
        {content.revision.image && <div>尺寸：{content.revision.image.width} × {content.revision.image.height}</div>}
      </dl>
    </details>
    {content.resource.kind === "image" ? url
      ? <img src={url} alt={content.revision.displayName} className="mx-auto max-h-[32rem] max-w-full rounded-lg object-contain" />
      : <p role="status" className="text-xs text-zinc-500">图片预览不可用，请重新读取。</p>
      : <div className="space-y-4 text-sm leading-7 text-zinc-300">
        {(content.pages.length ? content.pages : [{ text: content.text }]).map((page, index) => <article key={index} className="rounded-lg border border-white/10 bg-black/15 p-4">
          {page.page != null && <div className="mb-2 text-[10px] text-zinc-500">第 {page.page} 页</div>}
          <div className="whitespace-pre-wrap break-words">{page.text}</div>
        </article>)}
      </div>}
  </section>;
}
