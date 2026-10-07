//! Neutral Stardust resource contracts and immutable context port.
use crate::Result;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceRef {
    pub id: String,
    pub revision: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CollectionRef {
    pub id: String,
    #[serde(default)]
    pub expected_revision: Option<u64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceExcerpt {
    pub citation_id: String,
    pub source: ResourceRef,
    pub display_name: String,
    pub text: String,
    pub content_hash: String,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub collection_id: Option<String>,
    #[serde(default)]
    pub collection_revision: Option<u64>,
    #[serde(default)]
    pub line_start: Option<u32>,
    #[serde(default)]
    pub line_end: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceImageRef {
    pub source: ResourceRef,
    pub display_name: String,
    pub blob_hash: String,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceContextSnapshot {
    pub resources: Vec<ResourceRef>,
    pub collections: Vec<CollectionRef>,
    pub excerpts: Vec<ResourceExcerpt>,
    pub images: Vec<ResourceImageRef>,
    pub retrieval_mode: Option<String>,
}
pub const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_CONTEXT_CHARS: usize = 32_000;
pub const MAX_ENCODED_IMAGE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    Document,
    Image,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ImageMetadata {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourcePage {
    pub page: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ExtractedResource {
    pub kind: ResourceKind,
    pub mime_type: String,
    pub text: String,
    pub pages: Vec<ResourcePage>,
    pub image: Option<ImageMetadata>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceRevision {
    pub resource_id: String,
    pub revision: u64,
    pub display_name: String,
    pub mime_type: String,
    pub content_hash: String,
    pub byte_len: usize,
    pub text_hash: Option<String>,
    pub text_chars: usize,
    pub page_count: usize,
    pub image: Option<ImageMetadata>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceRecord {
    pub id: String,
    pub kind: ResourceKind,
    pub display_name: String,
    pub current_revision: u64,
    pub deleted: bool,
    pub created_at: String,
    pub updated_at: String,
    pub revisions: Vec<ResourceRevision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceSummary {
    pub id: String,
    pub kind: ResourceKind,
    pub display_name: String,
    pub current_revision: u64,
    pub deleted: bool,
    pub created_at: String,
    pub updated_at: String,
    pub latest: ResourceRevision,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResourceContent {
    pub resource: ResourceRecord,
    pub revision: ResourceRevision,
    pub text: String,
    pub pages: Vec<ResourcePage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_base64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KnowledgeRevision {
    pub revision: u64,
    pub members: Vec<ResourceRef>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KnowledgeRecord {
    pub id: String,
    pub name: String,
    pub revision: u64,
    pub deleted: bool,
    pub created_at: String,
    pub updated_at: String,
    pub revisions: Vec<KnowledgeRevision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KnowledgeSummary {
    pub id: String,
    pub name: String,
    pub revision: u64,
    pub deleted: bool,
    pub created_at: String,
    pub updated_at: String,
    pub members: Vec<ResourceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KnowledgeSearchResult {
    pub collection: CollectionRef,
    /// `hybrid` when member vectors ranked beside keywords, else `keyword`.
    pub retrieval_mode: String,
    pub excerpts: Vec<ResourceExcerpt>,
    /// How many member chunks had a vector, for a hybrid search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<SearchCoverage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SearchCoverage {
    pub embedded: usize,
    pub chunks: usize,
}

/// A query embedded by a named embedder; only that embedder's vectors are
/// compared with it.
#[derive(Debug, Clone, PartialEq)]
pub struct QueryVector {
    pub embedder: String,
    pub vector: Vec<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct ResourceContextRequest {
    pub attachment_refs: Vec<ResourceRef>,
    pub note_refs: Vec<ResourceRef>,
    pub knowledge_base_refs: Vec<CollectionRef>,
    pub query: String,
    /// The query's vector for hybrid knowledge searches; keyword only when
    /// absent.
    pub query_vector: Option<QueryVector>,
}

#[derive(Debug, Clone)]
pub struct ResolvedResourceContext {
    pub snapshot: ResourceContextSnapshot,
}

pub trait StardustResourceContext: Send + Sync {
    fn resolve_context(&self, request: &ResourceContextRequest) -> Result<ResolvedResourceContext>;
    fn image_bytes(&self, reference: &ResourceImageRef) -> Result<Vec<u8>>;
    /// The query's vector for hybrid knowledge searches, if an embedder can
    /// answer now; resolved before `resolve_context`.
    fn embed_query<'a>(&'a self, _query: &'a str) -> BoxFuture<'a, Option<QueryVector>> {
        Box::pin(async { None })
    }
}
