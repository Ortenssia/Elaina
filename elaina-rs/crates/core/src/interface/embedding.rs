//! Text embeddings for retrieval. An embedder names its model and input
//! scheme, so vectors from different embedders are never compared.
use crate::Result;
use futures::future::BoxFuture;

/// What a text is to the model; asymmetric models encode the two apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedRole {
    /// A search query.
    Query,
    /// A stored passage that queries are matched against.
    Passage,
}

/// Whether an embedder can answer now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbedderState {
    /// Not loaded; the next request starts loading it.
    Idle,
    Loading,
    Ready,
    /// Failed with the reason; it is retried later.
    Unavailable(String),
}

pub trait TextEmbedder: Send + Sync {
    /// Stable identity of the model and its input scheme; stored vectors are
    /// keyed by it and reindexed when it changes.
    fn identity(&self) -> &str;
    fn state(&self) -> EmbedderState;
    /// One unit-length vector per text, in order. Fails while the model is
    /// still loading or unavailable; callers fall back or retry.
    fn embed<'a>(
        &'a self,
        role: EmbedRole,
        texts: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<Vec<f32>>>>;
}
