//! Narrative domain types (Phase 5).
//!
//! Stores accumulated growth markers, diary metadata, and reflection summaries.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const MAX_GROWTH_MARKERS: usize = 128;
pub const MAX_LUMOS_TASK_ITEMS: usize = 256;
pub const MAX_GROWTH_PRIORITY_BONUS: i32 = 6;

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

impl LifeNarrativeState {
    pub fn add_growth_marker(&mut self, text: &str, created_at: DateTime<Utc>) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let normalized = normalize_marker(text);
        if self
            .growth_markers
            .iter()
            .any(|marker| normalize_marker(&marker.text) == normalized)
        {
            return false;
        }
        self.growth_markers.push(GrowthMarker {
            id: format!(
                "marker-{}-{}",
                created_at.timestamp_nanos_opt().unwrap_or_default(),
                self.growth_markers.len()
            ),
            text: text.to_string(),
            created_at,
        });
        if self.growth_markers.len() > MAX_GROWTH_MARKERS {
            let excess = self.growth_markers.len() - MAX_GROWTH_MARKERS;
            self.growth_markers.drain(0..excess);
        }
        true
    }

    pub fn enforce_capacity(&mut self) {
        let mut deduplicated: Vec<GrowthMarker> = Vec::new();
        for marker in self.growth_markers.drain(..) {
            let normalized = normalize_marker(&marker.text);
            if normalized.is_empty()
                || deduplicated
                    .iter()
                    .any(|existing| normalize_marker(&existing.text) == normalized)
            {
                continue;
            }
            deduplicated.push(marker);
        }
        if deduplicated.len() > MAX_GROWTH_MARKERS {
            deduplicated.drain(0..deduplicated.len() - MAX_GROWTH_MARKERS);
        }
        self.growth_markers = deduplicated;
    }

    pub fn behavior_influence(&self) -> GrowthBehaviorInfluence {
        let marker_count = self.growth_markers.len();
        GrowthBehaviorInfluence {
            marker_count,
            maturity: (marker_count as f64 / 24.0).clamp(0.0, 1.0),
            expression_priority_bonus: (marker_count / 4).min(MAX_GROWTH_PRIORITY_BONUS as usize)
                as i32,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct GrowthBehaviorInfluence {
    pub marker_count: usize,
    pub maturity: f64,
    pub expression_priority_bonus: i32,
}

fn normalize_marker(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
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
    #[serde(default)]
    pub date: String,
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
    /// Ensure one task exists for a date/kind. Failed tasks are moved back to
    /// pending only while retry budget remains.
    pub fn ensure_task(&mut self, kind: LumosTaskKind, day_number: u32, date: &str) -> bool {
        self.ensure_task_at(kind, day_number, date, Utc::now())
    }

    pub fn ensure_task_at(
        &mut self,
        kind: LumosTaskKind,
        day_number: u32,
        date: &str,
        now: DateTime<Utc>,
    ) -> bool {
        if let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.kind == kind && item.date == date)
        {
            if item.status == LumosTaskStatus::Pending {
                return true;
            }
            if item.status == LumosTaskStatus::Failed && item.retry_count < item.max_retries {
                item.status = LumosTaskStatus::Pending;
                item.updated_at = now;
                return true;
            }
            return false;
        }
        self.items.push(LumosTaskItem {
            id: format!("lumos-{}-{}", now.timestamp_millis(), self.items.len()),
            kind,
            day_number,
            date: date.to_string(),
            status: LumosTaskStatus::Pending,
            retry_count: 0,
            max_retries: 3,
            last_error: None,
            created_at: now,
            updated_at: now,
        });
        self.enforce_capacity();
        true
    }

    pub fn claim_pending(&mut self, kind: &LumosTaskKind, date: &str) -> Option<String> {
        self.claim_pending_at(kind, date, Utc::now())
    }

    pub fn claim_pending_at(
        &mut self,
        kind: &LumosTaskKind,
        date: &str,
        now: DateTime<Utc>,
    ) -> Option<String> {
        let item = self.items.iter_mut().find(|item| {
            item.kind == *kind && item.date == date && item.status == LumosTaskStatus::Pending
        })?;
        item.status = LumosTaskStatus::Running;
        item.updated_at = now;
        Some(item.id.clone())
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
        self.mark_done_at(id, Utc::now());
    }

    pub fn mark_done_at(&mut self, id: &str, now: DateTime<Utc>) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.status = LumosTaskStatus::Done;
            item.last_error = None;
            item.updated_at = now;
        }
    }

    /// Mark an item as Failed, recording the error. Retry count is incremented
    /// only if the item was previously Running.
    pub fn mark_failed(&mut self, id: &str, error: String) {
        self.mark_failed_at(id, error, Utc::now());
    }

    pub fn mark_failed_at(&mut self, id: &str, error: String, now: DateTime<Utc>) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.status = LumosTaskStatus::Failed;
            item.retry_count = item.retry_count.saturating_add(1);
            item.last_error = Some(error);
            item.updated_at = now;
        }
        self.enforce_capacity();
    }

    pub fn recover_stale_running(&mut self) -> usize {
        let mut recovered = 0;
        for item in &mut self.items {
            if item.status == LumosTaskStatus::Running {
                item.status = LumosTaskStatus::Failed;
                item.retry_count = item.retry_count.saturating_add(1);
                item.last_error = Some("interrupted by previous process exit".into());
                item.updated_at = Utc::now();
                recovered += 1;
            }
        }
        self.enforce_capacity();
        recovered
    }

    pub fn enforce_capacity(&mut self) {
        while self.items.len() > MAX_LUMOS_TASK_ITEMS {
            let removable = self
                .items
                .iter()
                .position(|item| {
                    item.status == LumosTaskStatus::Done
                        || (item.status == LumosTaskStatus::Failed
                            && item.retry_count >= item.max_retries)
                })
                .or_else(|| {
                    self.items
                        .iter()
                        .position(|item| item.status != LumosTaskStatus::Running)
                });
            let Some(index) = removable else {
                break;
            };
            self.items.remove(index);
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
                "date": i.date,
                "status": i.status,
                "retry_count": i.retry_count,
                "max_retries": i.max_retries,
                "last_error": i.last_error,
                "created_at": i.created_at.to_rfc3339(),
            })).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_is_unique_per_kind_and_date_and_retryable() {
        let mut queue = LumosTaskQueue::default();
        assert!(queue.ensure_task(LumosTaskKind::DiaryGeneration, 1, "2026-06-11"));
        assert!(queue.ensure_task(LumosTaskKind::DiaryGeneration, 1, "2026-06-11"));
        let id = queue
            .claim_pending(&LumosTaskKind::DiaryGeneration, "2026-06-11")
            .unwrap();
        queue.mark_failed(&id, "provider unavailable".into());
        assert!(queue.ensure_task(LumosTaskKind::DiaryGeneration, 1, "2026-06-11"));
        assert!(queue
            .claim_pending(&LumosTaskKind::DiaryGeneration, "2026-06-11")
            .is_some());
    }

    #[test]
    fn stale_running_tasks_recover_as_retryable_failures() {
        let mut queue = LumosTaskQueue::default();
        queue.ensure_task(LumosTaskKind::DiaryGeneration, 1, "2026-06-11");
        queue.claim_pending(&LumosTaskKind::DiaryGeneration, "2026-06-11");
        assert_eq!(queue.recover_stale_running(), 1);
        assert_eq!(queue.items[0].status, LumosTaskStatus::Failed);
        assert!(queue.ensure_task(LumosTaskKind::DiaryGeneration, 1, "2026-06-11"));
    }

    #[test]
    fn queue_and_growth_markers_remain_bounded_and_deduplicated() {
        let mut queue = LumosTaskQueue::default();
        for day in 0..500 {
            let date = format!("2025-{:03}", day);
            queue.ensure_task(LumosTaskKind::DiaryGeneration, day, &date);
            let id = queue
                .claim_pending(&LumosTaskKind::DiaryGeneration, &date)
                .unwrap();
            queue.mark_done(&id);
        }
        assert_eq!(queue.items.len(), MAX_LUMOS_TASK_ITEMS);

        let mut narrative = LifeNarrativeState::default();
        assert!(narrative.add_growth_marker("  Learned patience  ", Utc::now()));
        assert!(!narrative.add_growth_marker("learned   patience", Utc::now()));
        for index in 0..200 {
            narrative.add_growth_marker(&format!("marker {index}"), Utc::now());
        }
        assert_eq!(narrative.growth_markers.len(), MAX_GROWTH_MARKERS);
    }

    #[test]
    fn growth_markers_have_bounded_behavior_influence() {
        let mut narrative = LifeNarrativeState::default();
        let before = narrative.behavior_influence();
        for index in 0..40 {
            narrative.add_growth_marker(&format!("growth {index}"), Utc::now());
        }
        let after = narrative.behavior_influence();

        assert_eq!(before.expression_priority_bonus, 0);
        assert_eq!(after.expression_priority_bonus, MAX_GROWTH_PRIORITY_BONUS);
        assert!((0.0..=1.0).contains(&after.maturity));
    }
}
