//! Neutral drawing contracts: no owner, provider or persistence implementation.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingRoute {
    pub provider: String,
    pub model: String,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingOptions {
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingRequest {
    pub prompt: String,
    pub route: DrawingRoute,
    #[serde(default)]
    pub options: DrawingOptions,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawingStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}
impl DrawingStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingArtifact {
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub content_hash: String,
    pub byte_len: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingJob {
    pub id: String,
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
    pub prompt: String,
    pub route: DrawingRoute,
    pub options: DrawingOptions,
    pub status: DrawingStatus,
    pub seq: u64,
    pub revision: u64,
    pub error: Option<String>,
    pub artifact: Option<DrawingArtifact>,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DrawingImage {
    pub job: DrawingJob,
    pub original_base64: String,
}

/// Error of a job that was active when the application stopped.
pub const DRAWING_RESTART_INTERRUPTED: &str =
    "The application stopped before this drawing completed. Retry explicitly to create a new job.";

fn default_workspace_id() -> String {
    "default".into()
}
