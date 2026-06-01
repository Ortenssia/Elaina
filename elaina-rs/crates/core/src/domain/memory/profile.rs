use serde::{Deserialize, Serialize};

use crate::infra::database::MemoryRepo;
use crate::Result;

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

pub fn build_memory_profile(repo: &dyn MemoryRepo) -> Result<MemoryProfile> {
    let counts = repo.get_memory_counts()?;
    let states = repo.get_all_character_states()?;
    let recent_milestones = repo.get_recent_milestones(5)?;
    let security_audit = repo.get_security_audit_log(5)?;

    let layers = vec![
        layer(
            "episodic_memory",
            "Episodic Memory",
            count(&counts, "dialogue_history") + count(&counts, "episodic_milestones"),
            true,
            "Dialogue turns and milestone events.",
        ),
        layer(
            "semantic_memory",
            "Semantic Memory",
            count(&counts, "user_facts"),
            true,
            "Stable user facts and project facts.",
        ),
        layer(
            "preference_memory",
            "Preference Memory",
            count(&counts, "user_facts"),
            true,
            "User preferences currently share the fact store.",
        ),
        layer(
            "procedural_memory",
            "Procedural Memory",
            count(&counts, "world_book_custom"),
            true,
            "Custom lore and behavior instructions that affect future work.",
        ),
        layer(
            "relationship_state",
            "Relationship State",
            states.len() as i64,
            true,
            "Character mood, intimacy, and other state values.",
        ),
        layer(
            "lore_memory",
            "Lore Memory",
            count(&counts, "world_book_total"),
            true,
            "World book entries used for contextual retrieval.",
        ),
    ];

    let mut audit = Vec::new();
    for milestone in recent_milestones {
        audit.push(MemoryAuditItem {
            kind: milestone
                .get("event_type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("milestone")
                .to_string(),
            summary: milestone
                .get("event_description")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            source: "episodic_milestones".into(),
        });
    }
    for item in security_audit {
        audit.push(MemoryAuditItem {
            kind: "security_audit".into(),
            summary: item
                .get("reason")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            source: "security_audit_log".into(),
        });
    }

    Ok(MemoryProfile { layers, audit })
}

fn count(counts: &std::collections::HashMap<String, i64>, key: &str) -> i64 {
    counts.get(key).copied().unwrap_or(0)
}

fn layer(
    id: &str,
    label: &str,
    count: i64,
    writable: bool,
    description: &str,
) -> MemoryLayerProfile {
    MemoryLayerProfile {
        id: id.into(),
        label: label.into(),
        count,
        writable,
        description: description.into(),
    }
}
