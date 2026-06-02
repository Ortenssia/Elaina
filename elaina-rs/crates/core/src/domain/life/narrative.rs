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
