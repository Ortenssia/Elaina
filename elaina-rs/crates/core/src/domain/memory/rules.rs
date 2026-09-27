/// Clamp intimacy score to [0, 100].
pub fn clamp_intimacy(value: f64) -> f64 {
    value.clamp(0.0, 100.0)
}

/// Classify intimacy score into one of four relationship tiers.
pub fn classify_intimacy_level(score: f64) -> &'static str {
    if score <= 15.0 {
        "polite_cold"
    } else if score <= 50.0 {
        "normal"
    } else if score <= 85.0 {
        "friendly"
    } else {
        "cherished"
    }
}

/// The five valid mood states.
pub const ALLOWED_MOODS: &[&str] = &["Happy", "Teasing", "Sulking", "Angry", "Proud", "Normal"];

/// Normalize mood string to one of the allowed values.
pub fn normalize_mood(raw: &str) -> String {
    let cleaned = raw.trim();
    for mood in ALLOWED_MOODS {
        if mood.eq_ignore_ascii_case(cleaned) {
            return mood.to_string();
        }
    }
    "Normal".to_string()
}

/// Sanitize a memory key: lowercase, alphanumeric + underscore only.
pub fn sanitize_memory_key(raw: &str) -> String {
    raw.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect()
}

/// `episodic_milestones` also stores the memory-audit trail written by the
/// scheduler, action loops and life-intent resolution. These rows record what
/// the runtime did; they are not remembered experiences and must not be
/// offered as memories.
pub const AUDIT_MILESTONE_EVENT_TYPES: &[&str] =
    &["action_loop", "scheduler", "life_intent", "memory_audit"];

pub fn is_audit_milestone(event_type: &str) -> bool {
    AUDIT_MILESTONE_EVENT_TYPES.contains(&event_type)
}
