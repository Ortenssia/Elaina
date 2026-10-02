//! Authoritative Stardust export payload; native destination selection is a
//! separate user operation. No renderer HTML or client-supplied image bytes.
use serde::{Deserialize, Serialize};
pub const MAX_STARDUST_EXPORT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatExportFormat {
    Markdown,
    Json,
    Html,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StardustExportData {
    pub filename: String,
    pub mime_type: String,
    pub base64: String,
    pub source_id: String,
    pub source_revision: u64,
    pub output_directory: Option<String>,
}
