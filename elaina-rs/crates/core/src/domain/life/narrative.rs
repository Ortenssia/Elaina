//! Narrative domain types (Phase 5).
//!
//! Stores accumulated growth markers, diary metadata, and reflection summaries.

use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

/// A growth marker record that represents an extracted trait or learned detail
/// from Elaina's self-reflection.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GrowthMarker {
    /// Unique ID for this growth marker.
    pub id: String,
    /// Detailed text describing the growth or pattern.
    pub text: String,
    /// When this growth marker was established.
    pub created_at: DateTime<Utc>,
}

/// Persistent narrative and reflection state.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct LifeNarrativeState {
    /// List of growth markers Elaina has accumulated.
    pub growth_markers: Vec<GrowthMarker>,
    /// Date of the last generated diary entry (format: YYYY-MM-DD).
    pub last_diary_date: Option<String>,
    /// Date of the last run self-reflection (format: YYYY-MM-DD).
    pub last_reflection_date: Option<String>,
    /// Most recent reflection summary text.
    pub reflection_summary: Option<String>,
}

// ── Lumos task queue for diary generation and narration ────────────────

/// Status of a Lumos task item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LumosTaskStatus {
    Pending,
    Running,
    Done,
    Failed,
}

/// Kind of Lumos task.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LumosTaskKind {
    DiaryGeneration,
    NarrationSynthesis,
}

/// A single item in the Lumos task queue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LumosTaskItem {
    pub id: String,
    pub kind: LumosTaskKind,
    pub day_number: u32,
    pub status: LumosTaskStatus,
    pub retry_count: u32,
    pub max_retries: u32,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Persistent queue of Lumos background tasks.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LumosTaskQueue {
    pub items: Vec<LumosTaskItem>,
}

impl LumosTaskQueue {
    /// Add a new task to the queue.
    pub fn enqueue(&mut self, kind: LumosTaskKind, day_number: u32) {
        let now = Utc::now();
        self.items.push(LumosTaskItem {
            id: format!("lumos-{}-{}", now.timestamp_millis(), self.items.len()),
            kind,
            day_number,
            status: LumosTaskStatus::Pending,
            retry_count: 0,
            max_retries: 3,
            last_error: None,
            created_at: now,
            updated_at: now,
        });
    }

    /// Get the next Pending item of the given kind.
    pub fn next_pending(&self, kind: &LumosTaskKind) -> Option<&LumosTaskItem> {
        self.items
            .iter()
            .find(|item| item.kind == *kind && item.status == LumosTaskStatus::Pending)
    }

    /// Get the next Failed item eligible for retry.
    pub fn next_retryable(&self, kind: &LumosTaskKind) -> Option<&LumosTaskItem> {
        self.items
            .iter()
            .find(|item| {
                item.kind == *kind
                    && item.status == LumosTaskStatus::Failed
                    && item.retry_count < item.max_retries
            })
    }

    /// Mark an item as Running.
    pub fn mark_running(&mut self, id: &str) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.status = LumosTaskStatus::Running;
            item.updated_at = Utc::now();
        }
    }

    /// Mark an item as Done.
    pub fn mark_done(&mut self, id: &str) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.status = LumosTaskStatus::Done;
            item.updated_at = Utc::now();
        }
    }

    /// Mark an item as Failed, recording the error. Retry count is incremented
    /// only if the item was previously Running.
    pub fn mark_failed(&mut self, id: &str, error: String) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.status = LumosTaskStatus::Failed;
            item.retry_count += 1;
            item.last_error = Some(error);
            item.updated_at = Utc::now();
        }
    }

    /// Get a summary of queue state for UI display.
    pub fn summary(&self) -> serde_json::Value {
        let pending = self
            .items
            .iter()
            .filter(|i| i.status == LumosTaskStatus::Pending)
            .count();
        let running = self
            .items
            .iter()
            .filter(|i| i.status == LumosTaskStatus::Running)
            .count();
        let done = self
            .items
            .iter()
            .filter(|i| i.status == LumosTaskStatus::Done)
            .count();
        let failed = self
            .items
            .iter()
            .filter(|i| i.status == LumosTaskStatus::Failed)
            .count();
        serde_json::json!({
            "total": self.items.len(),
            "pending": pending,
            "running": running,
            "done": done,
            "failed": failed,
            "items": self.items.iter().map(|i| serde_json::json!({
                "id": i.id,
                "kind": i.kind,
                "day_number": i.day_number,
                "status": i.status,
                "retry_count": i.retry_count,
                "max_retries": i.max_retries,
                "last_error": i.last_error,
                "created_at": i.created_at.to_rfc3339(),
            })).collect::<Vec<_>>(),
        })
    }
}
