use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const CONVERSATION_BEAT_SCHEMA_ID: &str = "elaina.stardust.conversation-beat.v1";
pub const CONVERSATION_CONTEXT_SCHEMA_ID: &str = "elaina.stardust.conversation-context.v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationDirectorSettings {
    pub pace: String,
    pub initiative: String,
    pub narration: String,
    pub perspective: String,
    pub allow_user_actions: bool,
}

impl Default for ConversationDirectorSettings {
    fn default() -> Self {
        Self {
            pace: "natural".into(),
            initiative: "natural".into(),
            narration: "light".into(),
            perspective: "second_person".into(),
            allow_user_actions: false,
        }
    }
}

impl ConversationDirectorSettings {
    pub fn normalize(&mut self) {
        self.pace = one_of(&self.pace, &["slow", "natural", "fast"], "natural");
        self.initiative = one_of(
            &self.initiative,
            &["restrained", "natural", "active"],
            "natural",
        );
        self.narration = one_of(
            &self.narration,
            &["dialogue_only", "light", "novel"],
            "light",
        );
        self.perspective = one_of(
            &self.perspective,
            &["first_person", "second_person", "third_person"],
            "second_person",
        );
    }
}

fn one_of(value: &str, allowed: &[&str], fallback: &str) -> String {
    let normalized = value.trim().to_ascii_lowercase();
    allowed
        .iter()
        .find(|candidate| **candidate == normalized)
        .copied()
        .unwrap_or(fallback)
        .to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ConversationTurnContext {
    pub session_id: String,
    pub alternative_of_turn_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationBeat {
    pub schema_id: String,
    pub sequence: u64,
    pub narration_zh: String,
    pub speech_zh: String,
    pub speech: String,
    pub speech_language: String,
    pub emotion: String,
    pub motion: String,
    pub pause_after_ms: u32,
    pub final_beat: bool,
}

impl Default for ConversationBeat {
    fn default() -> Self {
        Self {
            schema_id: CONVERSATION_BEAT_SCHEMA_ID.into(),
            sequence: 0,
            narration_zh: String::new(),
            speech_zh: String::new(),
            speech: String::new(),
            speech_language: "ja".into(),
            emotion: "Normal".into(),
            motion: "none".into(),
            pause_after_ms: 220,
            final_beat: false,
        }
    }
}

impl ConversationBeat {
    /// Chinese text that the character actually says.
    ///
    /// This is the only Stardust conversation field allowed to become the companion bubble's
    /// final display authority. Narration remains structured transcript data.
    pub fn spoken_zh(&self) -> String {
        self.speech_zh.trim().to_string()
    }

    /// Chinese transcript context for the dedicated Stardust conversation surface and the next
    /// Stardust conversation turn. This must never be reused as companion-bubble text.
    pub fn transcript_zh(&self) -> String {
        match (
            self.narration_zh.trim().is_empty(),
            self.speech_zh.trim().is_empty(),
        ) {
            (true, true) => String::new(),
            (false, true) => self.narration_zh.trim().to_string(),
            (true, false) => self.speech_zh.trim().to_string(),
            (false, false) => format!("{}\n{}", self.narration_zh.trim(), self.speech_zh.trim()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationSceneDelta {
    pub location: Option<String>,
    pub time_label: Option<String>,
    pub relationship_beat: Option<String>,
    pub tension: Option<u8>,
    pub add_open_threads: Vec<String>,
    pub resolve_open_threads: Vec<String>,
    pub character_positions: BTreeMap<String, String>,
    pub held_objects: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationSceneState {
    pub revision: u64,
    pub location: String,
    pub time_label: String,
    pub participants: Vec<String>,
    pub character_positions: BTreeMap<String, String>,
    pub held_objects: BTreeMap<String, Vec<String>>,
    pub open_threads: Vec<String>,
    pub relationship_beat: String,
    pub tension: u8,
    pub recent_openings: Vec<String>,
    pub recent_motions: Vec<String>,
}

impl Default for ConversationSceneState {
    fn default() -> Self {
        Self {
            revision: 0,
            location: "星尘会话空间".into(),
            time_label: "现在".into(),
            participants: vec!["user".into(), "elaina".into()],
            character_positions: BTreeMap::new(),
            held_objects: BTreeMap::new(),
            open_threads: Vec::new(),
            relationship_beat: "conversation_opening".into(),
            tension: 20,
            recent_openings: Vec::new(),
            recent_motions: Vec::new(),
        }
    }
}

impl ConversationSceneState {
    pub fn apply_delta(&mut self, delta: ConversationSceneDelta) {
        if let Some(location) = bounded_text(delta.location, 120) {
            self.location = location;
        }
        if let Some(time_label) = bounded_text(delta.time_label, 80) {
            self.time_label = time_label;
        }
        if let Some(beat) = bounded_text(delta.relationship_beat, 80) {
            self.relationship_beat = beat;
        }
        if let Some(tension) = delta.tension {
            self.tension = tension.min(100);
        }
        for item in delta.add_open_threads {
            if let Some(item) = bounded_text(Some(item), 160) {
                if !self.open_threads.contains(&item) && self.open_threads.len() < 12 {
                    self.open_threads.push(item);
                }
            }
        }
        self.open_threads.retain(|item| {
            !delta
                .resolve_open_threads
                .iter()
                .any(|resolved| resolved.trim() == item)
        });
        for (participant, position) in delta.character_positions {
            if let (Some(participant), Some(position)) = (
                bounded_text(Some(participant), 64),
                bounded_text(Some(position), 120),
            ) {
                if self.character_positions.contains_key(&participant)
                    || self.character_positions.len() < 16
                {
                    self.character_positions.insert(participant, position);
                }
            }
        }
        for (participant, objects) in delta.held_objects {
            if let Some(participant) = bounded_text(Some(participant), 64) {
                let objects = objects
                    .into_iter()
                    .filter_map(|item| bounded_text(Some(item), 80))
                    .take(12)
                    .collect();
                if self.held_objects.contains_key(&participant) || self.held_objects.len() < 16 {
                    self.held_objects.insert(participant, objects);
                }
            }
        }
        self.revision = self.revision.saturating_add(1);
    }

    pub fn record_beat(&mut self, beat: &ConversationBeat) {
        if let Some(opening) = beat
            .speech_zh
            .split(['。', '！', '？', '!', '?'])
            .next()
            .and_then(|text| bounded_text(Some(text.to_string()), 80))
        {
            push_bounded_unique(&mut self.recent_openings, opening, 8);
        }
        if beat.motion != "none" {
            push_bounded_unique(&mut self.recent_motions, beat.motion.clone(), 8);
        }
    }
}

fn bounded_text(value: Option<String>, max_chars: usize) -> Option<String> {
    let value = value?.trim().to_string();
    if value.is_empty() {
        return None;
    }
    Some(value.chars().take(max_chars).collect())
}

fn push_bounded_unique(values: &mut Vec<String>, value: String, max: usize) {
    values.retain(|existing| existing != &value);
    values.push(value);
    if values.len() > max {
        values.drain(0..values.len() - max);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationStyleExample {
    pub id: String,
    pub tags: Vec<String>,
    pub user: String,
    pub character: String,
    pub reviewed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationWorldBookEntry {
    pub key: String,
    pub secondary_keys: Vec<String>,
    pub content: String,
    pub priority: i32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ImportedCharacterCard {
    pub id: String,
    pub name: String,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub first_message: String,
    pub alternate_greetings: Vec<String>,
    pub style_examples: Vec<ConversationStyleExample>,
    pub world_book: Vec<ConversationWorldBookEntry>,
    pub system_prompt: String,
    pub post_history_instructions: String,
    pub prompt_instructions_reviewed: bool,
    pub quarantined_fields: Vec<String>,
    pub reviewed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationAlternative {
    pub id: String,
    pub turn_id: String,
    pub user_input: String,
    pub beats: Vec<ConversationBeat>,
    pub scene_before: ConversationSceneState,
    pub scene_deltas: Vec<ConversationSceneDelta>,
    pub selected: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationBranch {
    pub id: String,
    pub parent_branch_id: Option<String>,
    pub fork_turn_id: Option<String>,
    pub selected_alternative_ids: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ConversationSession {
    pub id: String,
    pub director: ConversationDirectorSettings,
    pub scene: ConversationSceneState,
    pub active_character_id: String,
    pub active_branch_id: String,
    pub branches: Vec<ConversationBranch>,
    pub alternatives: Vec<ConversationAlternative>,
    pub imported_cards: Vec<ImportedCharacterCard>,
    pub last_prompt_trace: Option<ConversationPromptTrace>,
    pub updated_at: String,
}

impl Default for ConversationSession {
    fn default() -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        Self {
            id: "stardust.default".into(),
            director: ConversationDirectorSettings::default(),
            scene: ConversationSceneState::default(),
            active_character_id: "elaina".into(),
            active_branch_id: "main".into(),
            branches: vec![ConversationBranch {
                id: "main".into(),
                parent_branch_id: None,
                fork_turn_id: None,
                selected_alternative_ids: Vec::new(),
                created_at: now.clone(),
            }],
            alternatives: Vec::new(),
            imported_cards: Vec::new(),
            last_prompt_trace: None,
            updated_at: now,
        }
    }
}

impl ConversationSession {
    /// Bind finalization to the complete authoritative preparation snapshot.
    /// Struct field order and BTreeMap content produce stable serialized bytes.
    pub fn snapshot_hash(&self) -> crate::Result<String> {
        use sha2::{Digest, Sha256};
        Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(self)?)))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationPromptTraceEntry {
    pub source: String,
    pub trust: String,
    pub token_estimate: usize,
    pub activation_reason: String,
    pub included: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationPromptTrace {
    pub session_id: String,
    pub turn_id: String,
    pub entries: Vec<ConversationPromptTraceEntry>,
    pub total_token_estimate: usize,
    pub assembly_hash: String,
}

/// Platform-owned conversation persistence. Daily memory and LifeState are not
/// part of this port; callers receive only conversation content and branches.
pub trait ConversationStore: Send + Sync {
    fn get_or_create(&self, session_id: &str) -> crate::Result<ConversationSession>;
    fn prepare_turn(
        &self,
        session_id: &str,
        director: ConversationDirectorSettings,
    ) -> crate::Result<ConversationSession>;
    fn record_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        user_input: &str,
        beats: Vec<ConversationBeat>,
        scene_deltas: Vec<ConversationSceneDelta>,
        alternative_of_turn_id: Option<&str>,
        prompt_trace: Option<ConversationPromptTrace>,
    ) -> crate::Result<ConversationSession>;
    /// The guard is checked in the same transaction as the turn write. Stores
    /// without conditional publication must refuse instead of weakening it.
    fn record_turn_checked(
        &self,
        _session_id: &str,
        _prepared_branch_id: &str,
        _prepared_snapshot_hash: &str,
        _turn_id: &str,
        _user_input: &str,
        _beats: Vec<ConversationBeat>,
        _scene_deltas: Vec<ConversationSceneDelta>,
        _alternative_of_turn_id: Option<&str>,
        _prompt_trace: Option<ConversationPromptTrace>,
    ) -> crate::Result<ConversationSession> {
        Err(crate::AppError::Unsupported(
            "Conditional conversation publication is unavailable".into(),
        ))
    }
    fn select_alternative(
        &self,
        session_id: &str,
        alternative_id: &str,
    ) -> crate::Result<ConversationSession>;
    fn create_branch(
        &self,
        session_id: &str,
        fork_turn_id: Option<&str>,
    ) -> crate::Result<ConversationSession>;
    fn import_character_card(
        &self,
        session_id: &str,
        raw: &serde_json::Value,
    ) -> crate::Result<ConversationSession>;
    fn review_character_card(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
    ) -> crate::Result<ConversationSession>;
    fn review_character_card_prompts(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
        prompt_instructions_reviewed: Option<bool>,
    ) -> crate::Result<ConversationSession> {
        if prompt_instructions_reviewed.is_some() {
            return Err(crate::AppError::Unsupported(
                "Character prompt instruction review is unavailable".into(),
            ));
        }
        self.review_character_card(session_id, card_id, approved)
    }
    /// Approve exactly the previewed prompt text in the same transaction as
    /// the review mutation. Stores without this guarantee must refuse it.
    fn review_character_card_prompts_checked(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
        prompt_instructions_reviewed: Option<bool>,
        expected_prompts: Option<(&str, &str)>,
    ) -> crate::Result<ConversationSession> {
        if expected_prompts.is_some() && prompt_instructions_reviewed == Some(true) {
            return Err(crate::AppError::Unsupported(
                "Conditional character prompt instruction review is unavailable".into(),
            ));
        }
        self.review_character_card_prompts(
            session_id,
            card_id,
            approved,
            prompt_instructions_reviewed,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_scene_delta_is_bounded_and_monotonic() {
        let mut scene = ConversationSceneState::default();
        scene.apply_delta(ConversationSceneDelta {
            location: Some("魔法学院图书馆".into()),
            tension: Some(240),
            add_open_threads: vec!["寻找失踪的魔导书".into()],
            ..ConversationSceneDelta::default()
        });
        assert_eq!(scene.revision, 1);
        assert_eq!(scene.location, "魔法学院图书馆");
        assert_eq!(scene.tension, 100);
        assert_eq!(scene.open_threads, vec!["寻找失踪的魔导书"]);
    }
}
