use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryProfile {
    pub layers: Vec<MemoryLayerProfile>,
    pub audit: Vec<MemoryAuditItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryLayerProfile {
    pub id: String,
    pub label: String,
    pub count: i64,
    pub writable: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryAuditItem {
    pub kind: String,
    pub summary: String,
    pub source: String,
}
