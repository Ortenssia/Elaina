use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const DEFAULT_MONOLOGUE_CAPACITY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MonologueKind {
    Reflection,
    Observation,
    Desire,
    Worry,
    Curiosity,
    MemoryTrigger,
}

impl MonologueKind {
    pub fn from_filter(value: &str) -> Option<Self> {
        match value {
            "reflection" => Some(Self::Reflection),
            "observation" => Some(Self::Observation),
            "desire" => Some(Self::Desire),
            "worry" => Some(Self::Worry),
            "curiosity" => Some(Self::Curiosity),
            "memory_trigger" => Some(Self::MemoryTrigger),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonologueStateRef {
    pub mood: String,
    pub valence: f64,
    pub arousal: f64,
    pub dominant_need: String,
    pub curiosity: f64,
    pub expression: f64,
    pub connection: f64,
    pub rest: f64,
    pub energy_label: String,
    pub energy_level: f64,
    pub time_phase: String,
    pub minutes_since_last_interaction: Option<i64>,
    pub tick_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonologueEntry {
    pub id: String,
    pub kind: MonologueKind,
    pub thought: String,
    pub created_at: DateTime<Utc>,
    pub trigger: String,
    pub state: MonologueStateRef,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InternalMonologue {
    pub max_entries: usize,
    pub entries: Vec<MonologueEntry>,
}

impl Default for InternalMonologue {
    fn default() -> Self {
        Self {
            max_entries: DEFAULT_MONOLOGUE_CAPACITY,
            entries: Vec::new(),
        }
    }
}

impl InternalMonologue {
    pub fn push(&mut self, entry: MonologueEntry) {
        if self.entries.last().is_some_and(|last| {
            last.kind == entry.kind
                && last.trigger == entry.trigger
                && last.thought == entry.thought
        }) {
            return;
        }

        self.entries.push(entry);
        self.enforce_capacity();
    }

    pub fn recent(&self, limit: usize, kind: Option<MonologueKind>) -> Vec<MonologueEntry> {
        let limit = limit.clamp(1, self.max_entries.max(1));
        self.entries
            .iter()
            .rev()
            .filter(|entry| kind.map_or(true, |expected| entry.kind == expected))
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn enforce_capacity(&mut self) {
        if self.max_entries == 0 {
            self.max_entries = DEFAULT_MONOLOGUE_CAPACITY;
        }
        if self.max_entries > DEFAULT_MONOLOGUE_CAPACITY {
            self.max_entries = DEFAULT_MONOLOGUE_CAPACITY;
        }
        let overflow = self.entries.len().saturating_sub(self.max_entries);
        if overflow > 0 {
            self.entries.drain(0..overflow);
        }
    }
}
