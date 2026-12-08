//! Local E5 embedding boundary.
//!
//! The heavy Python `local_e5_worker.py` subprocess has been removed from the
//! runtime. Callers fall back cleanly to configured remote Embedding APIs or
//! keyword retrieval until a native Rust ONNX (`ort`) E5 backend is wired here.

use crate::interface::embedding::{EmbedRole, EmbedderState, TextEmbedder};
use crate::{AppError, Result};
use futures::future::BoxFuture;

pub const LOCAL_E5_PROVIDER: &str = "local_e5";
pub const LOCAL_E5_MODEL: &str = "intfloat/multilingual-e5-small";
pub const LOCAL_E5_IDENTITY: &str = "intfloat/multilingual-e5-small::prefix-v1";

const RETIRED_MESSAGE: &str =
    "Local Python E5 runtime has been removed; configure a remote Embedding API or native ONNX backend";

#[derive(Clone, Default)]
pub struct LocalE5Embedder;

impl LocalE5Embedder {
    pub fn new() -> Self {
        Self
    }

    pub fn begin_indexing(&self) -> Option<u64> {
        None
    }

    pub fn for_generation(&self, _epoch: u64) -> Self {
        Self
    }

    pub fn finish_indexing(&self, _epoch: u64, _success: bool) {}

    pub fn is_current(&self, _epoch: u64) -> bool {
        false
    }

    pub fn is_ready(&self) -> bool {
        false
    }

    pub fn is_index_ready(&self) -> bool {
        false
    }

    pub fn release(&self) -> &'static str {
        "already_unloaded"
    }

    pub async fn embed_batch(&self, _texts: &[String]) -> Result<Vec<Vec<f32>>> {
        Err(AppError::Unsupported(RETIRED_MESSAGE.into()))
    }
}

impl TextEmbedder for LocalE5Embedder {
    fn identity(&self) -> &str {
        LOCAL_E5_IDENTITY
    }

    fn state(&self) -> EmbedderState {
        EmbedderState::Unavailable(RETIRED_MESSAGE.into())
    }

    fn embed<'a>(
        &'a self,
        _role: EmbedRole,
        texts: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<Vec<f32>>>> {
        Box::pin(async move { self.embed_batch(texts).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_e5_reports_unavailable_without_spawning_python() {
        let local = LocalE5Embedder::new();
        assert_eq!(local.identity(), LOCAL_E5_IDENTITY);
        assert!(!local.is_ready());
        assert!(!local.is_index_ready());
        assert!(local.begin_indexing().is_none());
        assert_eq!(local.release(), "already_unloaded");
        assert!(matches!(local.state(), EmbedderState::Unavailable(_)));
        assert!(matches!(
            local.embed_batch(&["hello".into()]).await,
            Err(AppError::Unsupported(_))
        ));
    }
}
