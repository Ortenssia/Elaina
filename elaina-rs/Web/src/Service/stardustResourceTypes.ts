export type StardustResourceKind = "document" | "image" | "note";
export interface StardustResourceRef { id: string; revision: number }
export interface StardustKnowledgeRef { id: string; expectedRevision: number }

export interface StardustResourceRevision {
  resourceId: string;
  displayName: string;
  revision: number;
  mimeType: string;
  contentHash: string;
  byteLen: number;
  textHash?: string | null;
  textChars: number;
  pageCount: number;
  image?: { width: number; height: number } | null;
  createdAt: string;
}
interface StardustResourceMetadata {
  id: string;
  kind: StardustResourceKind;
  displayName: string;
  currentRevision: number;
  deleted: boolean;
  createdAt: string;
  updatedAt: string;
}
export interface StardustResourceSummary extends StardustResourceMetadata { latest: StardustResourceRevision }
export interface StardustResourceRecord extends StardustResourceMetadata { revisions: StardustResourceRevision[] }
export interface StardustResourceContent {
  resource: StardustResourceRecord;
  revision: StardustResourceRevision;
  text: string;
  pages: { page?: number | null; text: string }[];
  originalBase64?: string | null;
}
export interface StardustKnowledgeRevision { revision: number; members: StardustResourceRef[]; createdAt: string }
interface StardustKnowledgeMetadata {
  id: string;
  name: string;
  revision: number;
  deleted: boolean;
  createdAt: string;
  updatedAt: string;
}
export interface StardustKnowledgeSummary extends StardustKnowledgeMetadata { members: StardustResourceRef[] }
export interface StardustKnowledgeRecord extends StardustKnowledgeMetadata { revisions: StardustKnowledgeRevision[] }
export interface StardustResourceExcerpt {
  citationId: string;
  source: StardustResourceRef;
  displayName: string;
  text: string;
  contentHash: string;
  page: number | null;
  collectionId: string | null;
  collectionRevision: number | null;
  lineStart: number | null;
  lineEnd: number | null;
}
export interface StardustResourceImageRef {
  source: StardustResourceRef;
  displayName: string;
  blobHash: string;
  mimeType: string;
  width: number;
  height: number;
}
export interface StardustResourceContextSnapshot {
  resources: StardustResourceRef[];
  collections: StardustKnowledgeRef[];
  excerpts: StardustResourceExcerpt[];
  images?: StardustResourceImageRef[];
  /** `hybrid` when any knowledge base ranked by vectors beside keywords. */
  retrievalMode?: StardustRetrievalMode | null;
}
type StardustRetrievalMode = "keyword" | "hybrid";
export interface StardustKnowledgeSearch {
  collection: StardustKnowledgeRef;
  retrievalMode: StardustRetrievalMode;
  excerpts: StardustResourceExcerpt[];
  /** Member chunks with a vector, for a hybrid search. */
  coverage?: { embedded: number; chunks: number };
}

export const stardustResourceKindLabel = (kind: StardustResourceKind) => ({ document: "文档", image: "图片", note: "笔记" })[kind];
export const stardustResourceSizeLabel = (bytes: number) => bytes < 1024 ? `${bytes} B` : bytes < 1024 * 1024 ? `${(bytes / 1024).toFixed(1)} KiB` : `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
