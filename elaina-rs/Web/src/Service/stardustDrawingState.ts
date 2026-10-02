import type { StardustDrawingWorkspaceCatalog } from "./stardustWorkspaceTypes";
import { MAX_STARDUST_DRAWING_IMAGE_BYTES, STARDUST_DRAWING_QUALITIES, STARDUST_DRAWING_SIZES, isStardustDrawingActive, type StardustDrawingArtifact, type StardustDrawingImage, type StardustDrawingJob } from "./stardustDrawingTypes";

const canonical = (value: unknown): value is string => typeof value === "string" && value.length > 0 && value.trim() === value;
const mimeTypes = ["image/png", "image/jpeg", "image/webp"];
const artifactValid = (artifact: StardustDrawingArtifact) => mimeTypes.includes(artifact.mimeType) && /^[a-f0-9]{64}$/.test(artifact.contentHash)
  && Number.isSafeInteger(artifact.byteLen) && artifact.byteLen > 0 && artifact.byteLen <= MAX_STARDUST_DRAWING_IMAGE_BYTES
  && Number.isSafeInteger(artifact.width) && artifact.width > 0 && artifact.width <= 8192
  && Number.isSafeInteger(artifact.height) && artifact.height > 0 && artifact.height <= 8192 && artifact.width * artifact.height <= 16 * 1024 * 1024;
const sameArtifact = (left: StardustDrawingArtifact | null, right: StardustDrawingArtifact | null) => left === null || right === null ? left === right
  : left.mimeType === right.mimeType && left.width === right.width && left.height === right.height && left.contentHash === right.contentHash && left.byteLen === right.byteLen;
export const sameStardustDrawingIdentity = (left: StardustDrawingJob, right: StardustDrawingJob) => left.id === right.id && left.workspaceId === right.workspaceId && left.prompt === right.prompt && left.createdAt === right.createdAt
  && left.route.provider === right.route.provider && left.route.model === right.route.model
  && (left.options.size ?? null) === (right.options.size ?? null) && (left.options.quality ?? null) === (right.options.quality ?? null);
export function isStardustDrawingJob(job: StardustDrawingJob): boolean {
  return !!job && canonical(job.id) && canonical(job.workspaceId) && typeof job.prompt === "string" && !!job.prompt.trim()
    && !!job.route && canonical(job.route.provider) && canonical(job.route.model) && !!job.options
    && (job.options.size == null || STARDUST_DRAWING_SIZES.some((size) => size === job.options.size))
    && (job.options.quality == null || STARDUST_DRAWING_QUALITIES.some((quality) => quality === job.options.quality))
    && ["queued", "running", "completed", "failed", "cancelled", "interrupted"].includes(job.status)
    && Number.isSafeInteger(job.seq) && job.seq >= 0 && Number.isSafeInteger(job.revision) && job.revision === job.seq + 1
    && typeof job.createdAt === "string" && typeof job.updatedAt === "string" && (job.error === null || typeof job.error === "string")
    && (job.status === "completed" ? !!job.artifact && artifactValid(job.artifact) : job.artifact === null);
}
export function mergeStardustDrawingJob(current: StardustDrawingJob | undefined, incoming: StardustDrawingJob): StardustDrawingJob | undefined {
  if (!isStardustDrawingJob(incoming)) return current;
  if (!current) return incoming;
  if (!sameStardustDrawingIdentity(current, incoming) || incoming.seq < current.seq || incoming.revision < current.revision) return current;
  if ((incoming.seq === current.seq || incoming.revision === current.revision) && (incoming.status !== current.status || incoming.error !== current.error || !sameArtifact(incoming.artifact, current.artifact))) return current;
  if (!isStardustDrawingActive(current)) return current;
  return incoming;
}

/** Only display the immutable saved bytes after validating their admission metadata. */
export async function stardustDrawingImageUrl(image: StardustDrawingImage, expected: StardustDrawingJob): Promise<string> {
  const job = image.job, encoded = image.originalBase64;
  if (!isStardustDrawingJob(job) || job.status !== "completed" || !sameStardustDrawingIdentity(job, expected)
    || job.revision !== expected.revision || job.seq !== expected.seq || !sameArtifact(job.artifact, expected.artifact)
    || typeof encoded !== "string" || encoded.length > 4 * Math.ceil(MAX_STARDUST_DRAWING_IMAGE_BYTES / 3)
    || encoded.length % 4 !== 0 || !/^[A-Za-z0-9+/]*={0,2}$/.test(encoded)) throw new Error("图片读取结果与已保存的任务不匹配。");
  const bytes = Uint8Array.from(atob(encoded), (value) => value.charCodeAt(0));
  if (!job.artifact || bytes.length !== job.artifact.byteLen || bytes.length > MAX_STARDUST_DRAWING_IMAGE_BYTES) throw new Error("图片字节数不匹配。");
  const prefix = (values: number[]) => values.every((value, index) => bytes[index] === value);
  const mime = prefix([137,80,78,71,13,10,26,10]) ? "image/png" : prefix([255,216,255]) ? "image/jpeg"
    : prefix([82,73,70,70]) && bytes[8] === 87 && bytes[9] === 69 && bytes[10] === 66 && bytes[11] === 80 ? "image/webp" : "";
  if (mime !== job.artifact.mimeType) throw new Error("图片格式与已保存的元数据不匹配。");
  const hash = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)), (value) => value.toString(16).padStart(2, "0")).join("");
  if (hash !== job.artifact.contentHash) throw new Error("图片内容哈希不匹配，请重新读取。");
  const url = `data:${mime};base64,${encoded}`;
  await new Promise<void>((resolve, reject) => {
    const preview = new Image();
    const timer = setTimeout(() => { preview.src = ""; reject(new Error("图片解码超时，请重新读取。")); }, 10000);
    preview.onload = () => {
      clearTimeout(timer);
      if (preview.naturalWidth === job.artifact!.width && preview.naturalHeight === job.artifact!.height) resolve();
      else reject(new Error("图片尺寸与已保存的元数据不匹配。"));
    };
    preview.onerror = () => { clearTimeout(timer); reject(new Error("已保存的图片无法解码，请重新读取。")); };
    preview.src = url;
  });
  return url;
}

export function isStardustDrawingWorkspaceCatalog(catalog: StardustDrawingWorkspaceCatalog): boolean {
  return !!catalog && Number.isSafeInteger(catalog.revision) && catalog.revision > 0 && typeof catalog.selectedId === "string"
    && Array.isArray(catalog.workspaces) && catalog.workspaces.length > 0 && catalog.workspaces.length <= 32
    && new Set(catalog.workspaces.map((workspace) => workspace.id)).size === catalog.workspaces.length
    && catalog.workspaces.some((workspace) => workspace.id === "default") && catalog.workspaces.some((workspace) => workspace.id === catalog.selectedId)
    && catalog.workspaces.every((workspace) => !!workspace && /^[A-Za-z0-9_-]{1,64}$/.test(workspace.id)
      && Number.isSafeInteger(workspace.revision) && workspace.revision > 0 && typeof workspace.name === "string" && !!workspace.name.trim()
      && Array.from(workspace.name).length <= 80 && !/[\u0000-\u001f\u007f]/.test(workspace.name)
      && (workspace.defaultModel === null || !!workspace.defaultModel && canonical(workspace.defaultModel.provider) && canonical(workspace.defaultModel.model))
      && !!workspace.options && (workspace.options.size == null || workspace.options.size === "auto" || STARDUST_DRAWING_SIZES.some((size) => size === workspace.options.size))
      && (workspace.options.quality == null || workspace.options.quality === "auto" || STARDUST_DRAWING_QUALITIES.some((quality) => quality === workspace.options.quality))
      && (workspace.outputDirectory === null || typeof workspace.outputDirectory === "string" && !!workspace.outputDirectory.trim()
        && new TextEncoder().encode(workspace.outputDirectory).length <= 4096 && !/[\u0000-\u001f\u007f]/.test(workspace.outputDirectory)));
}
export function stardustDrawingWorkspaceId(job: StardustDrawingJob, catalog: StardustDrawingWorkspaceCatalog): string {
  return catalog.workspaces.some((workspace) => workspace.id === job.workspaceId) ? job.workspaceId : "default";
}
