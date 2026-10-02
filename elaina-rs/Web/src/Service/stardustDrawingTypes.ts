export interface StardustDrawingRoute { provider: string; model: string }
export interface StardustDrawingOptions { size?: string | null; quality?: string | null }
export interface StardustDrawingRequest { workspaceId?: string; workspaceRevision?: number; prompt: string; route: StardustDrawingRoute; options: StardustDrawingOptions }
export type StardustDrawingStatus = "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted";
export interface StardustDrawingArtifact { mimeType: string; width: number; height: number; contentHash: string; byteLen: number }
export interface StardustDrawingJob {
  id: string;
  workspaceId: string;
  prompt: string;
  route: StardustDrawingRoute;
  options: StardustDrawingOptions;
  status: StardustDrawingStatus;
  seq: number;
  revision: number;
  error: string | null;
  artifact: StardustDrawingArtifact | null;
  createdAt: string;
  updatedAt: string;
}
export interface StardustDrawingImage { job: StardustDrawingJob; originalBase64: string }
export const STARDUST_DRAWING_SIZES = ["1024x1024", "1024x1536", "1536x1024", "1024x1792", "1792x1024"] as const;
export const STARDUST_DRAWING_QUALITIES = ["low", "medium", "high", "standard", "hd"] as const;
export const MAX_STARDUST_DRAWING_IMAGE_BYTES = 16 * 1024 * 1024;
export const isStardustDrawingActive = (job: StardustDrawingJob) => job.status === "queued" || job.status === "running";
