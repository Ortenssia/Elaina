use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::stardust::conversation::{
    ConversationAlternative, ConversationBranch, ConversationDirectorSettings,
    ConversationPromptTrace, ConversationSceneDelta, ConversationSession, ConversationStyleExample,
    ConversationWorldBookEntry, ImportedCharacterCard,
};
use crate::{AppError, Result};

const STORE_VERSION: u32 = 1;
const STORE_SCHEMA_ID: &str = "elaina.stardust.conversation-store.v1";
const MAX_STORE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_IMPORTED_CARDS_PER_SESSION: usize = 16;
const MAX_BRANCHES_PER_SESSION: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ConversationCatalog {
    schema_id: String,
    version: u32,
    sessions: BTreeMap<String, ConversationSession>,
}

impl Default for ConversationCatalog {
    fn default() -> Self {
        Self {
            schema_id: STORE_SCHEMA_ID.into(),
            version: STORE_VERSION,
            sessions: BTreeMap::new(),
        }
    }
}

pub struct JsonConversationStore {
    path: Option<PathBuf>,
    unavailable_reason: Option<String>,
    catalog: RwLock<ConversationCatalog>,
}

impl JsonConversationStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let catalog = if path.exists() {
            let size = std::fs::metadata(&path)?.len();
            if size > MAX_STORE_BYTES {
                return Err(AppError::Config(format!(
                    "Stardust conversation session catalog {} exceeds the 8 MiB limit",
                    path.display()
                )));
            }
            let raw = std::fs::read_to_string(&path).map_err(|error| {
                AppError::Config(format!(
                    "Failed to read Stardust conversation session catalog from {}: {error}",
                    path.display()
                ))
            })?;
            let parsed: ConversationCatalog = serde_json::from_str(&raw).map_err(|error| {
                AppError::Config(format!(
                    "Failed to parse Stardust conversation session catalog from {}: {error}",
                    path.display()
                ))
            })?;
            if parsed.schema_id != STORE_SCHEMA_ID || parsed.version != STORE_VERSION {
                return Err(AppError::Config(format!(
                    "Unsupported Stardust conversation session catalog version {} in {}",
                    parsed.version,
                    path.display()
                )));
            }
            parsed
        } else {
            ConversationCatalog::default()
        };
        Ok(Self {
            path: Some(path),
            unavailable_reason: None,
            catalog: RwLock::new(catalog),
        })
    }

    pub fn in_memory() -> Self {
        Self {
            path: None,
            unavailable_reason: None,
            catalog: RwLock::new(ConversationCatalog::default()),
        }
    }

    pub(crate) fn unavailable(path: impl AsRef<Path>, reason: impl Into<String>) -> Self {
        Self {
            path: Some(path.as_ref().to_path_buf()),
            unavailable_reason: Some(reason.into()),
            catalog: RwLock::new(ConversationCatalog::default()),
        }
    }

    pub fn get_or_create(&self, session_id: &str) -> Result<ConversationSession> {
        self.ensure_available()?;
        let id = normalize_id(session_id, "default")?;
        let mut catalog = self.catalog.write().map_err(|_| {
            AppError::Other("Stardust conversation session catalog lock poisoned".into())
        })?;
        if let Some(existing) = catalog.sessions.get(&id) {
            return Ok(existing.clone());
        }
        let mut session = ConversationSession {
            id: id.clone(),
            ..ConversationSession::default()
        };
        session.updated_at = chrono::Utc::now().to_rfc3339();
        catalog.sessions.insert(id.clone(), session.clone());
        if let Err(error) = self.flush(&catalog) {
            catalog.sessions.remove(&id);
            return Err(error);
        }
        Ok(session)
    }

    pub fn prepare_turn(
        &self,
        session_id: &str,
        mut default_director: ConversationDirectorSettings,
    ) -> Result<ConversationSession> {
        self.ensure_available()?;
        default_director.normalize();
        if let Some(existing) = self
            .catalog
            .read()
            .map_err(|_| {
                AppError::Other("Stardust conversation session catalog lock poisoned".into())
            })?
            .sessions
            .get(session_id)
            .cloned()
        {
            if existing.director == default_director {
                return Ok(existing);
            }
        }
        self.update_session(session_id, |session| {
            session.director = default_director;
            Ok(())
        })
    }

    pub fn record_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        user_input: &str,
        beats: Vec<crate::domain::stardust::conversation::ConversationBeat>,
        scene_deltas: Vec<ConversationSceneDelta>,
        alternative_of_turn_id: Option<&str>,
        prompt_trace: Option<ConversationPromptTrace>,
    ) -> Result<ConversationSession> {
        self.record_turn_with_guard(
            session_id,
            turn_id,
            user_input,
            beats,
            scene_deltas,
            alternative_of_turn_id,
            prompt_trace,
            None,
        )
    }

    pub fn record_turn_checked(
        &self,
        session_id: &str,
        prepared_branch_id: &str,
        prepared_snapshot_hash: &str,
        turn_id: &str,
        user_input: &str,
        beats: Vec<crate::domain::stardust::conversation::ConversationBeat>,
        scene_deltas: Vec<ConversationSceneDelta>,
        alternative_of_turn_id: Option<&str>,
        prompt_trace: Option<ConversationPromptTrace>,
    ) -> Result<ConversationSession> {
        self.record_turn_with_guard(
            session_id,
            turn_id,
            user_input,
            beats,
            scene_deltas,
            alternative_of_turn_id,
            prompt_trace,
            Some((prepared_branch_id, prepared_snapshot_hash)),
        )
    }

    fn record_turn_with_guard(
        &self,
        session_id: &str,
        turn_id: &str,
        user_input: &str,
        beats: Vec<crate::domain::stardust::conversation::ConversationBeat>,
        scene_deltas: Vec<ConversationSceneDelta>,
        alternative_of_turn_id: Option<&str>,
        prompt_trace: Option<ConversationPromptTrace>,
        prepared: Option<(&str, &str)>,
    ) -> Result<ConversationSession> {
        let session_id = normalize_id(session_id, "default")?;
        let turn_id = normalize_id(turn_id, "turn")?;
        let user_input = user_input.trim().chars().take(2000).collect::<String>();
        let alternative_of_turn_id = alternative_of_turn_id
            .map(|value| normalize_id(value, "turn"))
            .transpose()?;
        let mut result = None;
        self.mutate(|catalog| {
            let session = catalog
                .sessions
                .entry(session_id.clone())
                .or_insert_with(|| ConversationSession {
                    id: session_id.clone(),
                    ..ConversationSession::default()
                });
            if let Some((branch_id, snapshot_hash)) = prepared {
                if session.active_branch_id != branch_id || session.snapshot_hash()? != snapshot_hash {
                    return Err(AppError::Conflict {
                        code: "stardust.conversation.prepared_state_changed".into(),
                        message: "Conversation content or active branch changed while the turn was running".into(),
                        details: serde_json::json!({"session_id": session_id, "prepared_branch_id": branch_id, "active_branch_id": session.active_branch_id}),
                    });
                }
            }
            session.last_prompt_trace = prompt_trace.clone();
            let target_turn = alternative_of_turn_id
                .as_deref()
                .unwrap_or(&turn_id)
                .to_string();
            let is_alternative = alternative_of_turn_id.is_some();
            let scene_before = if is_alternative {
                session
                    .alternatives
                    .iter()
                    .find(|alternative| alternative.turn_id == target_turn)
                    .map(|alternative| alternative.scene_before.clone())
                    .ok_or_else(|| {
                        AppError::NotFound(format!(
                            "Cannot create an Stardust conversation alternative for unknown turn '{target_turn}'"
                        ))
                    })?
            } else {
                session.scene.clone()
            };
            let active_branch_index = if is_alternative {
                None
            } else {
                let active_branch_id = session.active_branch_id.clone();
                Some(
                    session
                        .branches
                        .iter()
                        .position(|branch| branch.id == active_branch_id)
                        .ok_or_else(|| AppError::Conflict {
                            code: "stardust.conversation.active_branch_missing".into(),
                            message: format!("Active Stardust conversation branch '{active_branch_id}' was not found"),
                            details: serde_json::json!({ "branch_id": active_branch_id }),
                        })?,
                )
            };
            let alternative = ConversationAlternative {
                id: crate::interface::new_protocol_id("alt"),
                turn_id: target_turn,
                user_input: user_input.clone(),
                beats: beats.clone(),
                scene_before,
                scene_deltas: scene_deltas.clone(),
                selected: !is_alternative,
                created_at: chrono::Utc::now().to_rfc3339(),
            };
            if !is_alternative {
                for delta in scene_deltas.iter().cloned() {
                    session.scene.apply_delta(delta);
                }
                for beat in &beats {
                    session.scene.record_beat(beat);
                }
                let active_branch_index = active_branch_index.ok_or_else(|| {
                    AppError::Other("Validated Stardust conversation turn lost its active branch index".into())
                })?;
                session.branches[active_branch_index]
                    .selected_alternative_ids
                    .push(alternative.id.clone());
            }
            session.alternatives.push(alternative);
            if session.alternatives.len() > 80 {
                let excess = session.alternatives.len() - 80;
                let removed = session
                    .alternatives
                    .drain(0..excess)
                    .map(|alternative| alternative.id)
                    .collect::<std::collections::HashSet<_>>();
                for branch in &mut session.branches {
                    branch
                        .selected_alternative_ids
                        .retain(|id| !removed.contains(id));
                }
            }
            session.updated_at = chrono::Utc::now().to_rfc3339();
            result = Some(session.clone());
            Ok(())
        })?;
        result.ok_or_else(|| AppError::Other("Stardust conversation turn did not publish".into()))
    }

    pub fn select_alternative(
        &self,
        session_id: &str,
        alternative_id: &str,
    ) -> Result<ConversationSession> {
        let session_id = normalize_id(session_id, "default")?;
        let alternative_id = normalize_id(alternative_id, "alternative")?;
        let mut result = None;
        self.mutate(|catalog| {
            let session = catalog.sessions.get_mut(&session_id).ok_or_else(|| {
                AppError::NotFound(format!(
                    "Stardust conversation session '{session_id}' was not found"
                ))
            })?;
            let selected = session
                .alternatives
                .iter()
                .find(|alternative| alternative.id == alternative_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!(
                        "Stardust conversation alternative '{alternative_id}' was not found"
                    ))
                })?;
            let turn_id = selected.turn_id.clone();
            let superseded_ids = session
                .alternatives
                .iter()
                .filter(|alternative| alternative.turn_id == turn_id)
                .map(|alternative| alternative.id.clone())
                .collect::<std::collections::HashSet<_>>();
            let active_branch_id = session.active_branch_id.clone();
            let branch = session
                .branches
                .iter_mut()
                .find(|branch| branch.id == active_branch_id)
                .ok_or_else(|| AppError::Conflict {
                    code: "stardust.conversation.active_branch_missing".into(),
                    message: format!(
                        "Active Stardust conversation branch '{active_branch_id}' was not found"
                    ),
                    details: serde_json::json!({ "branch_id": active_branch_id }),
                })?;
            let replace_at = branch
                .selected_alternative_ids
                .iter()
                .position(|id| superseded_ids.contains(id))
                .ok_or_else(|| AppError::Conflict {
                    code: "stardust.conversation.alternative_not_on_active_branch".into(),
                    message: format!(
                        "Turn '{turn_id}' is not on the active Stardust conversation branch"
                    ),
                    details: serde_json::json!({ "turn_id": turn_id }),
                })?;
            branch.selected_alternative_ids.truncate(replace_at);
            branch.selected_alternative_ids.push(alternative_id.clone());
            let active_selected_ids = branch
                .selected_alternative_ids
                .iter()
                .cloned()
                .collect::<std::collections::HashSet<_>>();
            for alternative in &mut session.alternatives {
                alternative.selected = active_selected_ids.contains(&alternative.id);
            }
            session.scene = selected.scene_before.clone();
            for delta in selected.scene_deltas.iter().cloned() {
                session.scene.apply_delta(delta);
            }
            for beat in &selected.beats {
                session.scene.record_beat(beat);
            }
            session.updated_at = chrono::Utc::now().to_rfc3339();
            result = Some(session.clone());
            Ok(())
        })?;
        result.ok_or_else(|| {
            AppError::Other("Stardust conversation alternative selection did not publish".into())
        })
    }

    pub fn create_branch(
        &self,
        session_id: &str,
        fork_turn_id: Option<&str>,
    ) -> Result<ConversationSession> {
        let fork_turn_id = fork_turn_id
            .map(|value| normalize_id(value, "turn"))
            .transpose()?;
        self.update_session(session_id, |session| {
            let parent = session
                .branches
                .iter()
                .find(|branch| branch.id == session.active_branch_id)
                .ok_or_else(|| AppError::Conflict {
                    code: "stardust.conversation.active_branch_missing".into(),
                    message: format!(
                        "Active Stardust conversation branch '{}' was not found",
                        session.active_branch_id
                    ),
                    details: serde_json::json!({ "branch_id": session.active_branch_id }),
                })?;
            let selected_alternative_ids = parent.selected_alternative_ids.clone();
            if let Some(fork_turn_id) = &fork_turn_id {
                let current_turn_id = selected_alternative_ids
                    .last()
                    .and_then(|id| {
                        session
                            .alternatives
                            .iter()
                            .find(|alternative| alternative.id == *id)
                    })
                    .map(|alternative| alternative.turn_id.as_str());
                if current_turn_id != Some(fork_turn_id.as_str()) {
                    return Err(AppError::Conflict {
                        code: "stardust.conversation.branch_requires_current_turn".into(),
                        message: format!(
                            "Stardust conversation branches can only fork from the active branch's current turn, not '{fork_turn_id}'"
                        ),
                        details: serde_json::json!({ "fork_turn_id": fork_turn_id }),
                    });
                }
            }
            let id = crate::interface::new_protocol_id("branch");
            if session.branches.len() >= MAX_BRANCHES_PER_SESSION {
                return Err(AppError::Conflict {
                    code: "stardust.conversation.branch_limit_reached".into(),
                    message: format!(
                        "Stardust conversation session reached the {MAX_BRANCHES_PER_SESSION}-branch limit"
                    ),
                    details: serde_json::json!({ "limit": MAX_BRANCHES_PER_SESSION }),
                });
            }
            session.branches.push(ConversationBranch {
                id: id.clone(),
                parent_branch_id: Some(session.active_branch_id.clone()),
                fork_turn_id: fork_turn_id.clone(),
                selected_alternative_ids,
                created_at: chrono::Utc::now().to_rfc3339(),
            });
            session.active_branch_id = id;
            Ok(())
        })
    }

    pub fn import_character_card(
        &self,
        session_id: &str,
        raw: &Value,
    ) -> Result<ConversationSession> {
        let card = parse_character_card(raw)?;
        self.update_session(session_id, |session| {
            if !session
                .imported_cards
                .iter()
                .any(|existing| existing.id == card.id)
                && session.imported_cards.len() >= MAX_IMPORTED_CARDS_PER_SESSION
            {
                return Err(AppError::Conflict {
                    code: "stardust.conversation.card_limit_reached".into(),
                    message: format!(
                        "Stardust conversation session reached the {MAX_IMPORTED_CARDS_PER_SESSION}-card limit"
                    ),
                    details: serde_json::json!({ "limit": MAX_IMPORTED_CARDS_PER_SESSION }),
                });
            }
            session
                .imported_cards
                .retain(|existing| existing.id != card.id);
            session.imported_cards.push(card.clone());
            Ok(())
        })
    }

    pub fn review_character_card(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
    ) -> Result<ConversationSession> {
        self.review_character_card_prompts(session_id, card_id, approved, None)
    }

    pub fn review_character_card_prompts(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
        prompt_instructions_reviewed: Option<bool>,
    ) -> Result<ConversationSession> {
        self.review_character_card_prompts_checked(
            session_id,
            card_id,
            approved,
            prompt_instructions_reviewed,
            None,
        )
    }

    pub fn review_character_card_prompts_checked(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
        prompt_instructions_reviewed: Option<bool>,
        expected_prompts: Option<(&str, &str)>,
    ) -> Result<ConversationSession> {
        if !approved && prompt_instructions_reviewed == Some(true) {
            return Err(AppError::Parse(
                "Character prompt instructions require an approved character card".into(),
            ));
        }
        let card_id = normalize_id(card_id, "card")?;
        self.update_session(session_id, |session| {
            let card = session
                .imported_cards
                .iter_mut()
                .find(|card| card.id == card_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!(
                        "Stardust conversation character card '{card_id}' was not found"
                    ))
                })?;
            if prompt_instructions_reviewed == Some(true) {
                if let Some((expected_system, expected_post_history)) = expected_prompts {
                    if card.system_prompt != expected_system
                        || card.post_history_instructions != expected_post_history
                    {
                        return Err(AppError::Conflict {
                            code: "stardust.conversation.card_prompt_preview_changed".into(),
                            message: "Character prompt text changed since preview; inspect the current prompts before approving".into(),
                            details: serde_json::json!({"card_id": card_id}),
                        });
                    }
                }
            }
            let was_reviewed = card.reviewed;
            card.reviewed = approved;
            card.prompt_instructions_reviewed = approved
                && prompt_instructions_reviewed.unwrap_or(card.prompt_instructions_reviewed);
            for example in &mut card.style_examples {
                example.reviewed = approved;
            }
            if approved && (prompt_instructions_reviewed.is_none() || !was_reviewed) {
                session.active_character_id = card.id.clone();
            } else if !approved && session.active_character_id == card.id {
                session.active_character_id = "elaina".into();
            }
            Ok(())
        })
    }

    fn update_session(
        &self,
        session_id: &str,
        update: impl FnOnce(&mut ConversationSession) -> Result<()>,
    ) -> Result<ConversationSession> {
        let id = normalize_id(session_id, "default")?;
        let mut result = None;
        self.mutate(|catalog| {
            let session =
                catalog
                    .sessions
                    .entry(id.clone())
                    .or_insert_with(|| ConversationSession {
                        id: id.clone(),
                        ..ConversationSession::default()
                    });
            update(session)?;
            session.updated_at = chrono::Utc::now().to_rfc3339();
            result = Some(session.clone());
            Ok(())
        })?;
        result.ok_or_else(|| {
            AppError::Other("Stardust conversation session update did not publish".into())
        })
    }

    fn mutate(&self, mutation: impl FnOnce(&mut ConversationCatalog) -> Result<()>) -> Result<()> {
        self.ensure_available()?;
        let mut catalog = self.catalog.write().map_err(|_| {
            AppError::Other("Stardust conversation session catalog lock poisoned".into())
        })?;
        let before = catalog.clone();
        if let Err(error) = mutation(&mut catalog) {
            *catalog = before;
            return Err(error);
        }
        if let Err(error) = self.flush(&catalog) {
            *catalog = before;
            return Err(error);
        }
        Ok(())
    }

    fn flush(&self, catalog: &ConversationCatalog) -> Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let raw = serde_json::to_vec_pretty(catalog)?;
        if raw.len() as u64 > MAX_STORE_BYTES {
            return Err(AppError::Config(format!(
                "Stardust conversation session catalog {} exceeds the 8 MiB write limit",
                path.display()
            )));
        }
        write_catalog_atomically(path, &raw)
    }

    fn ensure_available(&self) -> Result<()> {
        match &self.unavailable_reason {
            Some(reason) => Err(AppError::Config(format!(
                "Stardust conversation session store at {} is unavailable: {reason}",
                self.path
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "<unknown>".into())
            ))),
            None => Ok(()),
        }
    }
}

impl crate::domain::stardust::conversation::ConversationStore for JsonConversationStore {
    fn get_or_create(&self, session_id: &str) -> Result<ConversationSession> {
        Self::get_or_create(self, session_id)
    }
    fn prepare_turn(
        &self,
        session_id: &str,
        director: ConversationDirectorSettings,
    ) -> Result<ConversationSession> {
        Self::prepare_turn(self, session_id, director)
    }
    fn record_turn(
        &self,
        session_id: &str,
        turn_id: &str,
        user_input: &str,
        beats: Vec<crate::domain::stardust::conversation::ConversationBeat>,
        scene_deltas: Vec<ConversationSceneDelta>,
        alternative_of_turn_id: Option<&str>,
        prompt_trace: Option<ConversationPromptTrace>,
    ) -> Result<ConversationSession> {
        Self::record_turn(
            self,
            session_id,
            turn_id,
            user_input,
            beats,
            scene_deltas,
            alternative_of_turn_id,
            prompt_trace,
        )
    }
    fn record_turn_checked(
        &self,
        session_id: &str,
        prepared_branch_id: &str,
        prepared_snapshot_hash: &str,
        turn_id: &str,
        user_input: &str,
        beats: Vec<crate::domain::stardust::conversation::ConversationBeat>,
        scene_deltas: Vec<ConversationSceneDelta>,
        alternative_of_turn_id: Option<&str>,
        prompt_trace: Option<ConversationPromptTrace>,
    ) -> Result<ConversationSession> {
        Self::record_turn_checked(
            self,
            session_id,
            prepared_branch_id,
            prepared_snapshot_hash,
            turn_id,
            user_input,
            beats,
            scene_deltas,
            alternative_of_turn_id,
            prompt_trace,
        )
    }
    fn select_alternative(
        &self,
        session_id: &str,
        alternative_id: &str,
    ) -> Result<ConversationSession> {
        Self::select_alternative(self, session_id, alternative_id)
    }
    fn create_branch(
        &self,
        session_id: &str,
        fork_turn_id: Option<&str>,
    ) -> Result<ConversationSession> {
        Self::create_branch(self, session_id, fork_turn_id)
    }
    fn import_character_card(&self, session_id: &str, raw: &Value) -> Result<ConversationSession> {
        Self::import_character_card(self, session_id, raw)
    }
    fn review_character_card(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
    ) -> Result<ConversationSession> {
        Self::review_character_card(self, session_id, card_id, approved)
    }
    fn review_character_card_prompts(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
        prompt_instructions_reviewed: Option<bool>,
    ) -> Result<ConversationSession> {
        Self::review_character_card_prompts(
            self,
            session_id,
            card_id,
            approved,
            prompt_instructions_reviewed,
        )
    }
    fn review_character_card_prompts_checked(
        &self,
        session_id: &str,
        card_id: &str,
        approved: bool,
        prompt_instructions_reviewed: Option<bool>,
        expected_prompts: Option<(&str, &str)>,
    ) -> Result<ConversationSession> {
        Self::review_character_card_prompts_checked(
            self,
            session_id,
            card_id,
            approved,
            prompt_instructions_reviewed,
            expected_prompts,
        )
    }
}

fn write_catalog_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(|| {
        AppError::Config(format!(
            "Stardust conversation session catalog path {} has no parent directory",
            path.display()
        ))
    })?;
    std::fs::create_dir_all(parent)?;
    let file_name = path.file_name().ok_or_else(|| {
        AppError::Config(format!(
            "Stardust conversation session catalog path {} has no file name",
            path.display()
        ))
    })?;
    let temp_path = parent.join(format!(
        ".{}.{}.tmp",
        file_name.to_string_lossy(),
        crate::interface::new_protocol_id("conversation-write")
    ));

    let result = (|| -> Result<()> {
        let mut temp = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp_path)
            .map_err(|error| catalog_write_error(path, "create temporary file", error))?;
        temp.write_all(bytes)
            .map_err(|error| catalog_write_error(path, "write temporary file", error))?;
        temp.sync_all()
            .map_err(|error| catalog_write_error(path, "flush temporary file", error))?;
        drop(temp);
        replace_catalog_file(&temp_path, path)
            .map_err(|error| catalog_write_error(path, "replace catalog", error))?;
        Ok(())
    })();

    match result {
        Ok(()) => Ok(()),
        Err(error) => match remove_temp_if_present(&temp_path) {
            Ok(()) => Err(error),
            Err(cleanup_error) => Err(AppError::Config(format!(
                "{error}; additionally failed to clean Stardust conversation temporary file {}: {cleanup_error}",
                temp_path.display()
            ))),
        },
    }
}

fn catalog_write_error(path: &Path, phase: &str, error: std::io::Error) -> AppError {
    AppError::Config(format!(
        "Failed to {phase} for Stardust conversation session catalog {}: {error}",
        path.display()
    ))
}

fn remove_temp_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(AppError::Config(format!(
            "Failed to clean Stardust conversation temporary file {}: {error}",
            path.display()
        ))),
    }
}

#[cfg(not(target_os = "windows"))]
fn replace_catalog_file(temp_path: &Path, target_path: &Path) -> std::io::Result<()> {
    std::fs::rename(temp_path, target_path)
}

#[cfg(target_os = "windows")]
fn replace_catalog_file(temp_path: &Path, target_path: &Path) -> std::io::Result<()> {
    if !target_path.exists() {
        return std::fs::rename(temp_path, target_path);
    }

    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn ReplaceFileW(
            replaced_file_name: *const u16,
            replacement_file_name: *const u16,
            backup_file_name: *const u16,
            replace_flags: u32,
            exclude: *mut c_void,
            reserved: *mut c_void,
        ) -> i32;
    }

    let target = target_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let temp = temp_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let replaced = unsafe {
        ReplaceFileW(
            target.as_ptr(),
            temp.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if replaced == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn normalize_id(value: &str, label: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 128
        || !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
    {
        return Err(AppError::Parse(format!(
            "Invalid Stardust conversation {label} id '{value}'"
        )));
    }
    Ok(value.to_string())
}

fn parse_character_card(raw: &Value) -> Result<ImportedCharacterCard> {
    if serde_json::to_vec(raw)?.len() > 1024 * 1024 {
        return Err(AppError::Parse(
            "Character Card payload exceeds the 1 MiB limit".into(),
        ));
    }
    let is_v3 = match (
        raw.get("spec").and_then(Value::as_str),
        raw.get("spec_version").and_then(Value::as_str),
    ) {
        (Some("chara_card_v2"), Some("2.0")) => false,
        (Some("chara_card_v3"), Some("3.0")) => true,
        _ => return Err(AppError::Parse(
            "Character Card import supports only chara_card_v2/2.0 or static chara_card_v3/3.0 fields; legacy, unversioned or other versions are not accepted".into(),
        )),
    };
    let data = raw
        .get("data")
        .filter(|value| value.is_object())
        .ok_or_else(|| AppError::Parse("Character Card requires an object data field".into()))?;
    let name = bounded_required(data, "name", 120)?;
    let id_seed = data
        .get("character_version")
        .and_then(Value::as_str)
        .unwrap_or("1");
    let id = format!(
        "card.{}",
        short_digest(format!("{name}\0{id_seed}").as_bytes(), 16)
    );

    let quarantined_fields = character_card_quarantined_fields(raw, data, is_v3);

    let style_examples = data
        .get("mes_example")
        .and_then(Value::as_str)
        .map(parse_style_examples)
        .unwrap_or_default();
    let world_book = data
        .get("character_book")
        .and_then(|book| book.get("entries"))
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(parse_world_book_entry)
                .take(128)
                .collect()
        })
        .unwrap_or_default();

    Ok(ImportedCharacterCard {
        id,
        name,
        description: bounded_optional(data, "description", 6000),
        personality: bounded_optional(data, "personality", 3000),
        scenario: bounded_optional(data, "scenario", 3000),
        first_message: bounded_optional(data, "first_mes", 3000),
        alternate_greetings: data
            .get("alternate_greetings")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|value| value.chars().take(3000).collect())
            .take(12)
            .collect(),
        style_examples,
        world_book,
        system_prompt: bounded_optional(data, "system_prompt", 6000),
        post_history_instructions: bounded_optional(data, "post_history_instructions", 6000),
        prompt_instructions_reviewed: false,
        quarantined_fields,
        reviewed: false,
    })
}

fn character_card_quarantined_fields(raw: &Value, data: &Value, is_v3: bool) -> Vec<String> {
    // Existing V2 catalogs retain their previous diagnostic shape. V3 imports
    // expose every unsupported top-level/data field without retaining values
    // such as asset URLs or attempting to retrieve them.
    if !is_v3 {
        return ["extensions", "creator_notes"]
            .into_iter()
            .filter(|field| data.get(*field).is_some_and(|value| !value.is_null()))
            .map(str::to_string)
            .collect();
    }
    const SUPPORTED: &[&str] = &[
        "name",
        "description",
        "personality",
        "scenario",
        "first_mes",
        "alternate_greetings",
        "mes_example",
        "character_book",
        "character_version",
        "system_prompt",
        "post_history_instructions",
    ];
    const UNSUPPORTED: &[&str] = &[
        "extensions",
        "creator_notes",
        "assets",
        "nickname",
        "source",
        "group_only_greetings",
        "creator_notes_multilingual",
        "creation_date",
        "modification_date",
    ];
    let mut fields = Vec::new();
    let mut omitted = false;
    let mut add = |name: String| {
        // Reserve one diagnostic slot for a bounded overflow marker.
        if fields.len() < 127 {
            fields.push(name.chars().take(96).collect());
        } else {
            omitted = true;
        }
    };
    for field in UNSUPPORTED {
        if data.get(*field).is_some() {
            add((*field).to_string());
        }
    }
    for field in data
        .as_object()
        .into_iter()
        .flat_map(|object| object.keys())
    {
        if !SUPPORTED.contains(&field.as_str()) && !UNSUPPORTED.contains(&field.as_str()) {
            add(field.clone());
        }
    }
    for field in raw.as_object().into_iter().flat_map(|object| object.keys()) {
        if !["spec", "spec_version", "data"].contains(&field.as_str()) {
            add(format!("document.{field}"));
        }
    }
    if omitted {
        fields.push("additional_unsupported_fields".into());
    }
    fields
}

fn bounded_required(data: &Value, field: &str, max_chars: usize) -> Result<String> {
    let value = bounded_optional(data, field, max_chars);
    if value.is_empty() {
        Err(AppError::Parse(format!(
            "Character Card field '{field}' is required"
        )))
    } else {
        Ok(value)
    }
}

fn bounded_optional(data: &Value, field: &str, max_chars: usize) -> String {
    data.get(field)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .chars()
        .take(max_chars)
        .collect()
}

fn parse_style_examples(raw: &str) -> Vec<ConversationStyleExample> {
    raw.split("<START>")
        .filter_map(|block| {
            let block = block.trim();
            if block.is_empty() {
                return None;
            }
            let mut user = String::new();
            let mut character = String::new();
            let mut current_speaker = None;
            for line in block.lines() {
                let trimmed = line.trim();
                if let Some(value) = trimmed.strip_prefix("{{user}}:") {
                    append_example_line(&mut user, value.trim());
                    current_speaker = Some(false);
                } else if let Some(value) = trimmed.strip_prefix("{{char}}:") {
                    append_example_line(&mut character, value.trim());
                    current_speaker = Some(true);
                } else if !trimmed.is_empty() {
                    match current_speaker {
                        Some(true) => append_example_line(&mut character, trimmed),
                        Some(false) => append_example_line(&mut user, trimmed),
                        None => {}
                    }
                }
            }
            if user.is_empty() || character.is_empty() {
                return None;
            }
            Some(ConversationStyleExample {
                id: format!("example.{}", short_digest(block.as_bytes(), 12)),
                tags: Vec::new(),
                user: user.chars().take(1200).collect(),
                character: character.chars().take(1800).collect(),
                reviewed: false,
            })
        })
        .take(32)
        .collect()
}

fn append_example_line(target: &mut String, line: &str) {
    if line.is_empty() {
        return;
    }
    if !target.is_empty() {
        target.push('\n');
    }
    target.push_str(line);
}

fn short_digest(bytes: &[u8], chars: usize) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    format!("{digest:x}").chars().take(chars).collect()
}

fn parse_world_book_entry(value: &Value) -> Option<ConversationWorldBookEntry> {
    let content = value.get("content")?.as_str()?.trim();
    if content.is_empty() {
        return None;
    }
    let keys = value
        .get("keys")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .take(16)
        .map(|key| key.chars().take(120).collect::<String>())
        .collect::<Vec<_>>();
    let secondary_keys = value
        .get("secondary_keys")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .take(16)
        .map(|key| key.chars().take(120).collect::<String>())
        .collect::<Vec<_>>();
    let constant = value
        .get("constant")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let key = if constant {
        "always".into()
    } else {
        keys.first()?.clone()
    };
    Some(ConversationWorldBookEntry {
        key,
        secondary_keys: keys
            .into_iter()
            .skip(1)
            .chain(secondary_keys)
            .take(16)
            .collect(),
        content: content.chars().take(4000).collect(),
        priority: value
            .get("priority")
            .or_else(|| value.get("insertion_order"))
            .and_then(Value::as_i64)
            .unwrap_or(100)
            .clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        enabled: value
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    fn test_store_path(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!(
                "elaina_conversation_store_{}_{}",
                name,
                crate::interface::new_protocol_id("test")
            ))
            .join("conversations.json")
    }

    fn prompt_card(main: &str, post_history: &str) -> Value {
        serde_json::json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "Prompt character",
                "character_version": "1",
                "description": "A character for a fictional scene",
                "system_prompt": main,
                "post_history_instructions": post_history,
                "extensions": {"script": "This stays quarantined"},
                "creator_notes": "Not an instruction",
                "promptInstructionsReviewed": true,
                "reviewed": true
            }
        })
    }

    fn static_v3_card() -> Value {
        let mut card = prompt_card("V3 Main {{char}}", "V3 Post {{original}}");
        card["spec"] = serde_json::json!("chara_card_v3");
        card["spec_version"] = serde_json::json!("3.0");
        card["data"]["name"] = serde_json::json!("V3 Nova");
        card["data"]["personality"] = serde_json::json!("Thoughtful");
        card["data"]["scenario"] = serde_json::json!("A starlit library");
        card["data"]["first_mes"] = serde_json::json!("欢迎来到图书馆。");
        card["data"]["alternate_greetings"] = serde_json::json!(["星光很美。"]);
        card["data"]["mes_example"] = serde_json::json!("<START>\n{{user}}: 你好\n{{char}}: 欢迎");
        card["data"]["character_book"] = serde_json::json!({"entries":[{"keys":["star"],"content":"A library among the stars","enabled":true}]});
        card["data"]["assets"] =
            serde_json::json!([{"type":"icon","uri":"https://assets.invalid/private-card.png"}]);
        card["data"]["nickname"] = serde_json::json!("Ignored nickname");
        card["data"]["source"] = serde_json::json!(["https://source.invalid/private-card"]);
        card["data"]["group_only_greetings"] = serde_json::json!(["Group greeting"]);
        card["data"]["creator_notes_multilingual"] = serde_json::json!({"en":"Notes only"});
        card["data"]["creation_date"] = serde_json::json!(1);
        card["data"]["modification_date"] = serde_json::json!(2);
        card["data"]["unknown_future_field"] = serde_json::Value::Null;
        card["future_document_field"] =
            serde_json::json!({"uri":"https://ignored.invalid/never-fetch"});
        card
    }

    #[test]
    fn static_v3_import_preserves_shared_fields_and_resets_reviews_on_reimport() {
        let path = test_store_path("v3_import");
        let store = JsonConversationStore::open(&path).unwrap();
        let raw = static_v3_card();
        let imported = store.import_character_card("v3.import", &raw).unwrap();
        let card = &imported.imported_cards[0];
        let card_id = card.id.clone();
        assert_eq!(card.name, "V3 Nova");
        assert_eq!(card.personality, "Thoughtful");
        assert_eq!(card.scenario, "A starlit library");
        assert_eq!(card.first_message, "欢迎来到图书馆。");
        assert_eq!(card.alternate_greetings, ["星光很美。"]);
        assert_eq!(card.style_examples.len(), 1);
        assert_eq!(card.world_book.len(), 1);
        assert_eq!(card.system_prompt, "V3 Main {{char}}");
        assert_eq!(card.post_history_instructions, "V3 Post {{original}}");
        assert!(!card.reviewed && !card.prompt_instructions_reviewed);
        assert!(!card.style_examples[0].reviewed);
        for field in [
            "extensions",
            "creator_notes",
            "assets",
            "nickname",
            "source",
            "group_only_greetings",
            "creator_notes_multilingual",
            "creation_date",
            "modification_date",
            "unknown_future_field",
            "document.future_document_field",
        ] {
            assert!(
                card.quarantined_fields.iter().any(|value| value == field),
                "{field}"
            );
        }
        let persisted = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        for external in ["assets.invalid", "source.invalid", "ignored.invalid"] {
            assert!(!persisted.contains(external));
        }
        store
            .review_character_card_prompts("v3.import", &card_id, true, Some(true))
            .unwrap();
        drop(store);
        let store = JsonConversationStore::open(&path).unwrap();
        assert!(
            store.get_or_create("v3.import").unwrap().imported_cards[0]
                .prompt_instructions_reviewed
        );
        let mut replacement = raw.clone();
        replacement["data"]["system_prompt"] = serde_json::json!("Replacement main");
        let replaced = store
            .import_character_card("v3.import", &replacement)
            .unwrap();
        assert_eq!(replaced.imported_cards.len(), 1);
        assert_eq!(replaced.imported_cards[0].id, card_id);
        assert_eq!(replaced.imported_cards[0].system_prompt, "Replacement main");
        assert!(!replaced.imported_cards[0].reviewed);
        assert!(!replaced.imported_cards[0].prompt_instructions_reviewed);
        let mut v2_shared = raw;
        v2_shared["spec"] = serde_json::json!("chara_card_v2");
        v2_shared["spec_version"] = serde_json::json!("2.0");
        assert_eq!(parse_character_card(&v2_shared).unwrap().id, card_id);
        drop(store);
        let reopened = JsonConversationStore::open(&path).unwrap();
        assert_eq!(
            serde_json::to_value(reopened.get_or_create("v3.import").unwrap()).unwrap(),
            serde_json::to_value(replaced).unwrap()
        );
        drop(reopened);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn unsupported_or_malformed_character_card_versions_never_mutate_catalog() {
        let path = test_store_path("v3_invalid");
        let store = JsonConversationStore::open(&path).unwrap();
        let previous = store
            .import_character_card("v3.invalid", &prompt_card("Old main", "Old post"))
            .unwrap();
        let bytes = std::fs::read(&path).unwrap();
        for (spec, version) in [
            ("chara_card_v3", "3.1"),
            ("chara_card_v3", "2.0"),
            ("chara_card_v2", "3.0"),
            ("chara_card_v1", "1.0"),
            ("", ""),
        ] {
            let mut invalid = static_v3_card();
            invalid["spec"] = serde_json::json!(spec);
            invalid["spec_version"] = serde_json::json!(version);
            assert!(store.import_character_card("v3.invalid", &invalid).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            assert_eq!(
                serde_json::to_value(store.get_or_create("v3.invalid").unwrap()).unwrap(),
                serde_json::to_value(&previous).unwrap()
            );
        }
        for malformed in [
            serde_json::Value::Null,
            serde_json::json!([]),
            serde_json::json!("data"),
        ] {
            let mut invalid = static_v3_card();
            invalid["data"] = malformed;
            assert!(store.import_character_card("v3.invalid", &invalid).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        let mut oversize = static_v3_card();
        oversize["data"]["description"] = serde_json::json!("x".repeat(1024 * 1024));
        assert!(store
            .import_character_card("v3.invalid", &oversize)
            .is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        drop(store);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn static_v3_quarantined_field_names_and_count_are_bounded() {
        let mut card = static_v3_card();
        card["data"]["assets"] = serde_json::Value::Null;
        for index in 0..200 {
            card["data"][format!("unknown_{index}_{}", "长".repeat(120))] =
                serde_json::json!({"script":"Never retained"});
        }
        let parsed = parse_character_card(&card).unwrap();
        assert_eq!(parsed.quarantined_fields.len(), 128);
        assert!(parsed
            .quarantined_fields
            .iter()
            .all(|name| name.chars().count() <= 96));
        assert!(parsed.quarantined_fields.contains(&"assets".to_string()));
        assert_eq!(
            parsed.quarantined_fields.last().unwrap(),
            "additional_unsupported_fields"
        );
        assert!(!serde_json::to_string(&parsed)
            .unwrap()
            .contains("Never retained"));
    }

    #[test]
    fn character_prompt_import_is_bounded_inert_and_reimport_resets_review() {
        let store = JsonConversationStore::in_memory();
        let raw = prompt_card(&"文".repeat(6001), "  Continue the scene.  ");
        let session = store.import_character_card("prompt.import", &raw).unwrap();
        let card = &session.imported_cards[0];
        let card_id = card.id.clone();
        assert_eq!(card.system_prompt.chars().count(), 6000);
        assert_eq!(card.post_history_instructions, "Continue the scene.");
        assert!(!card.reviewed);
        assert!(!card.prompt_instructions_reviewed);
        assert_eq!(card.quarantined_fields, ["extensions", "creator_notes"]);
        let reviewed = store
            .review_character_card_prompts("prompt.import", &card_id, true, Some(true))
            .unwrap();
        assert!(reviewed.imported_cards[0].prompt_instructions_reviewed);

        let replaced = store
            .import_character_card("prompt.import", &prompt_card("New main", "New post"))
            .unwrap();
        assert_eq!(replaced.imported_cards.len(), 1);
        assert_eq!(replaced.imported_cards[0].id, card_id);
        assert_eq!(replaced.imported_cards[0].system_prompt, "New main");
        assert!(!replaced.imported_cards[0].reviewed);
        assert!(!replaced.imported_cards[0].prompt_instructions_reviewed);
        let reviewed = store
            .review_character_card("prompt.import", &card_id, true)
            .unwrap();
        assert!(!reviewed.imported_cards[0].prompt_instructions_reviewed);

        let mut malformed = prompt_card("", "");
        malformed["data"]["system_prompt"] = serde_json::json!({"script": "ignored"});
        malformed["data"]["post_history_instructions"] = serde_json::json!(true);
        let parsed = parse_character_card(&malformed).unwrap();
        assert!(parsed.system_prompt.is_empty());
        assert!(parsed.post_history_instructions.is_empty());
        assert!(!parsed.prompt_instructions_reviewed);
        let bounded_post = parse_character_card(&prompt_card("Main", &"后".repeat(6001))).unwrap();
        assert_eq!(bounded_post.post_history_instructions.chars().count(), 6000);
    }

    #[test]
    fn character_prompt_review_persists_and_revokes_independently() {
        let path = test_store_path("prompt_review");
        let session_id = "prompt.review";
        let store = JsonConversationStore::open(&path).unwrap();
        let imported = store
            .import_character_card(session_id, &prompt_card("Main text", "After history"))
            .unwrap();
        let card_id = imported.imported_cards[0].id.clone();
        drop(store);
        let store = JsonConversationStore::open(&path).unwrap();
        let preserved = store.get_or_create(session_id).unwrap();
        assert_eq!(preserved.imported_cards[0].system_prompt, "Main text");
        assert_eq!(
            preserved.imported_cards[0].post_history_instructions,
            "After history"
        );
        assert!(!preserved.imported_cards[0].prompt_instructions_reviewed);
        let reviewed = store
            .review_character_card(session_id, &card_id, true)
            .unwrap();
        assert!(reviewed.imported_cards[0].reviewed);
        assert!(!reviewed.imported_cards[0].prompt_instructions_reviewed);
        store
            .review_character_card_prompts(session_id, &card_id, true, Some(true))
            .unwrap();
        drop(store);
        let store = JsonConversationStore::open(&path).unwrap();
        let reopened = store.get_or_create(session_id).unwrap();
        assert_eq!(reopened.active_character_id, card_id);
        assert!(reopened.imported_cards[0].reviewed);
        assert!(reopened.imported_cards[0].prompt_instructions_reviewed);
        let preserved = store
            .review_character_card(session_id, &card_id, true)
            .unwrap();
        assert!(preserved.imported_cards[0].prompt_instructions_reviewed);

        let disabled = store
            .review_character_card_prompts(session_id, &card_id, true, Some(false))
            .unwrap();
        assert!(disabled.imported_cards[0].reviewed);
        assert!(!disabled.imported_cards[0].prompt_instructions_reviewed);
        store
            .review_character_card_prompts(session_id, &card_id, true, Some(true))
            .unwrap();
        let revoked = store
            .review_character_card(session_id, &card_id, false)
            .unwrap();
        assert_eq!(revoked.active_character_id, "elaina");
        assert!(!revoked.imported_cards[0].reviewed);
        assert!(!revoked.imported_cards[0].prompt_instructions_reviewed);
        assert!(store
            .review_character_card_prompts(session_id, &card_id, false, Some(true))
            .is_err());
        assert_eq!(
            serde_json::to_value(store.get_or_create(session_id).unwrap()).unwrap(),
            serde_json::to_value(&revoked).unwrap()
        );
        let reviewed_again = store
            .review_character_card(session_id, &card_id, true)
            .unwrap();
        assert!(!reviewed_again.imported_cards[0].prompt_instructions_reviewed);
        drop(store);
        let store = JsonConversationStore::open(&path).unwrap();
        assert!(
            !store.get_or_create(session_id).unwrap().imported_cards[0]
                .prompt_instructions_reviewed
        );
        drop(store);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn character_prompt_review_preserves_selection_of_another_reviewed_card() {
        let store = JsonConversationStore::in_memory();
        let session_id = "prompt.selection";
        let session = store
            .import_character_card(session_id, &prompt_card("First main", "First post"))
            .unwrap();
        let first_id = session.imported_cards[0].id.clone();
        store
            .review_character_card(session_id, &first_id, true)
            .unwrap();
        let mut second = prompt_card("Second main", "Second post");
        second["data"]["name"] = serde_json::json!("Another character");
        let session = store.import_character_card(session_id, &second).unwrap();
        let second_id = session.imported_cards[1].id.clone();
        store
            .review_character_card(session_id, &second_id, true)
            .unwrap();

        let enabled = store
            .review_character_card_prompts(session_id, &first_id, true, Some(true))
            .unwrap();
        assert_eq!(enabled.active_character_id, second_id);
        assert!(enabled.imported_cards[0].prompt_instructions_reviewed);
        let disabled = store
            .review_character_card_prompts(session_id, &first_id, true, Some(false))
            .unwrap();
        assert_eq!(disabled.active_character_id, second_id);
        let selected = store
            .review_character_card(session_id, &first_id, true)
            .unwrap();
        assert_eq!(selected.active_character_id, first_id);
    }

    #[test]
    fn character_prompt_review_checked_rejects_same_id_reimport_without_mutation() {
        let path = test_store_path("prompt_preview_binding");
        let store = JsonConversationStore::open(&path).unwrap();
        let session_id = "prompt.preview";
        let old = store
            .import_character_card(session_id, &prompt_card("Old main", "Old post"))
            .unwrap();
        let card_id = old.imported_cards[0].id.clone();
        store
            .review_character_card(session_id, &card_id, true)
            .unwrap();
        let replacement = store
            .import_character_card(session_id, &prompt_card("New main", "New post"))
            .unwrap();
        assert_eq!(replacement.imported_cards[0].id, card_id);
        let previous_bytes = std::fs::read(&path).unwrap();
        let interface: &dyn crate::domain::stardust::conversation::ConversationStore = &store;
        for expected in [
            ("Old main", "Old post"),
            ("Old main", "New post"),
            ("New main", "Old post"),
        ] {
            let error = interface
                .review_character_card_prompts_checked(
                    session_id,
                    &card_id,
                    true,
                    Some(true),
                    Some(expected),
                )
                .unwrap_err();
            assert!(matches!(
                error,
                AppError::Conflict { code, .. }
                    if code == "stardust.conversation.card_prompt_preview_changed"
            ));
            assert_eq!(
                serde_json::to_value(store.get_or_create(session_id).unwrap()).unwrap(),
                serde_json::to_value(&replacement).unwrap()
            );
            assert_eq!(std::fs::read(&path).unwrap(), previous_bytes);
        }
        let fresh = interface
            .review_character_card_prompts_checked(
                session_id,
                &card_id,
                true,
                Some(true),
                Some(("New main", "New post")),
            )
            .unwrap();
        assert!(fresh.imported_cards[0].reviewed);
        assert!(fresh.imported_cards[0].prompt_instructions_reviewed);
        assert_eq!(fresh.active_character_id, card_id);
        let revoked = interface
            .review_character_card_prompts_checked(
                session_id,
                &card_id,
                true,
                Some(false),
                Some(("Old main", "Old post")),
            )
            .unwrap();
        assert!(revoked.imported_cards[0].reviewed);
        assert!(!revoked.imported_cards[0].prompt_instructions_reviewed);
        drop(store);
        let reopened = JsonConversationStore::open(&path).unwrap();
        assert_eq!(
            serde_json::to_value(reopened.get_or_create(session_id).unwrap()).unwrap(),
            serde_json::to_value(&revoked).unwrap()
        );
        drop(reopened);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn old_card_catalog_defaults_prompt_instructions_to_disabled_without_rewrite() {
        let path = test_store_path("old_card_prompts");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut catalog = ConversationCatalog::default();
        catalog.sessions.insert(
            "prompt.old".into(),
            ConversationSession {
                id: "prompt.old".into(),
                active_character_id: "card.old".into(),
                imported_cards: vec![ImportedCharacterCard {
                    id: "card.old".into(),
                    name: "Old reviewed card".into(),
                    reviewed: true,
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        let mut old = serde_json::to_value(catalog).unwrap();
        let card = old["sessions"]["prompt.old"]["importedCards"][0]
            .as_object_mut()
            .unwrap();
        for field in [
            "systemPrompt",
            "postHistoryInstructions",
            "promptInstructionsReviewed",
        ] {
            card.remove(field);
        }
        let bytes = serde_json::to_vec(&old).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let store = JsonConversationStore::open(&path).unwrap();
        let reopened = store.get_or_create("prompt.old").unwrap();
        assert!(reopened.imported_cards[0].reviewed);
        assert!(reopened.imported_cards[0].system_prompt.is_empty());
        assert!(reopened.imported_cards[0]
            .post_history_instructions
            .is_empty());
        assert!(!reopened.imported_cards[0].prompt_instructions_reviewed);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        drop(store);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn prepared_finalization_rejects_branch_and_content_changes_atomically() {
        let store = JsonConversationStore::in_memory();
        let prepared = store.get_or_create("stardust.race").unwrap();
        let hash = prepared.snapshot_hash().unwrap();
        let branched = store.create_branch("stardust.race", None).unwrap();
        assert!(store
            .record_turn_checked(
                "stardust.race",
                &prepared.active_branch_id,
                &hash,
                "turn.old",
                "Old context",
                Vec::new(),
                Vec::new(),
                None,
                None
            )
            .is_err());
        assert_eq!(
            serde_json::to_value(store.get_or_create("stardust.race").unwrap()).unwrap(),
            serde_json::to_value(&branched).unwrap()
        );

        let prepared = branched;
        let hash = prepared.snapshot_hash().unwrap();
        // A timestamp alone is insufficient: hold it fixed while changing content.
        store
            .mutate(|catalog| {
                let session = catalog.sessions.get_mut("stardust.race").unwrap();
                session.scene.location = "New authoritative scene".into();
                session.updated_at = prepared.updated_at.clone();
                Ok(())
            })
            .unwrap();
        let updated = store.get_or_create("stardust.race").unwrap();
        assert!(store
            .record_turn_checked(
                "stardust.race",
                &prepared.active_branch_id,
                &hash,
                "turn.old",
                "Old context",
                Vec::new(),
                Vec::new(),
                None,
                None
            )
            .is_err());
        assert_eq!(
            serde_json::to_value(store.get_or_create("stardust.race").unwrap()).unwrap(),
            serde_json::to_value(&updated).unwrap()
        );
        assert!(updated.alternatives.is_empty());

        let current_hash = updated.snapshot_hash().unwrap();
        let committed = store
            .record_turn_checked(
                "stardust.race",
                &updated.active_branch_id,
                &current_hash,
                "turn.current",
                "Current context",
                Vec::new(),
                Vec::new(),
                None,
                None,
            )
            .unwrap();
        assert_eq!(committed.alternatives.len(), 1);
        assert!(store
            .record_turn_checked(
                "stardust.race",
                &updated.active_branch_id,
                &current_hash,
                "turn.current",
                "Duplicate stale context",
                Vec::new(),
                Vec::new(),
                None,
                None
            )
            .is_err());
        assert_eq!(
            store
                .get_or_create("stardust.race")
                .unwrap()
                .alternatives
                .len(),
            1
        );
    }

    #[test]
    fn rejects_catalog_without_platform_schema_and_sessions_with_removed_mode() {
        let path = test_store_path("strict_schema");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, br#"{"version":1,"sessions":{}}"#).unwrap();
        assert!(JsonConversationStore::open(&path).is_err());
        let mut catalog = serde_json::to_value(ConversationCatalog::default()).unwrap();
        let mut session = serde_json::to_value(ConversationSession::default()).unwrap();
        session["mode"] = serde_json::json!("roleplay");
        catalog["sessions"]["stardust.default"] = session;
        std::fs::write(&path, serde_json::to_vec(&catalog).unwrap()).unwrap();
        assert!(JsonConversationStore::open(&path).is_err());
    }

    #[test]
    fn published_conversation_content_recovers_branches_review_and_trace() {
        let path = test_store_path("content_recovery");
        let store = JsonConversationStore::open(&path).unwrap();
        let session_id = "stardust.content";
        let session = store.import_character_card(session_id, &serde_json::json!({
            "spec": "chara_card_v2", "spec_version": "2.0", "data": {
                "name": "Library witch", "description": "Untrusted world material", "personality": "Calm", "scenario": "Library", "first_mes": "Hello",
                "mes_example": "{{user}}: Why?\n{{char}}: The book explains.",
                "system_prompt": "This must stay quarantined",
                "character_book": {"entries": [{"keys": ["library"], "content": "World content", "enabled": true}]}
            }
        })).unwrap();
        let session = store
            .review_character_card(session_id, &session.imported_cards[0].id, true)
            .unwrap();
        let card = session.imported_cards[0].clone();
        let trace = ConversationPromptTrace {
            session_id: session_id.into(),
            turn_id: "turn.content".into(),
            assembly_hash: "stable-hash".into(),
            ..Default::default()
        };
        store
            .record_turn(
                session_id,
                "turn.content",
                "Continue",
                vec![crate::domain::stardust::conversation::ConversationBeat {
                    speech_zh: "继续阅读。".into(),
                    ..Default::default()
                }],
                vec![ConversationSceneDelta {
                    location: Some("Library".into()),
                    ..Default::default()
                }],
                None,
                Some(trace.clone()),
            )
            .unwrap();
        let expected = store
            .create_branch(session_id, Some("turn.content"))
            .unwrap();
        drop(store);
        let reopened = JsonConversationStore::open(&path).unwrap();
        let actual = reopened.get_or_create(session_id).unwrap();
        assert_eq!(
            serde_json::to_value(&actual).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        assert_eq!(actual.imported_cards[0], card);
        assert!(actual.imported_cards[0].reviewed);
        assert_eq!(actual.last_prompt_trace, Some(trace));
        assert_eq!(actual.branches.len(), 2);
    }

    #[test]
    fn conversation_unselected_alternative_does_not_change_scene_ledger() {
        let store = JsonConversationStore::in_memory();
        let beat = crate::domain::stardust::conversation::ConversationBeat {
            speech_zh: "第一次开场。".into(),
            ..crate::domain::stardust::conversation::ConversationBeat::default()
        };
        store
            .record_turn(
                "default",
                "turn-1",
                "我们去哪里？",
                vec![beat.clone()],
                vec![ConversationSceneDelta {
                    location: Some("旧地点".into()),
                    ..ConversationSceneDelta::default()
                }],
                None,
                None,
            )
            .unwrap();
        let session = store
            .record_turn(
                "default",
                "turn-2",
                "换一种回答。",
                vec![beat],
                vec![ConversationSceneDelta {
                    location: Some("候选地点".into()),
                    ..ConversationSceneDelta::default()
                }],
                Some("turn-1"),
                None,
            )
            .unwrap();
        assert_eq!(session.scene.location, "旧地点");
        assert_eq!(session.scene.recent_openings.len(), 1);
        assert_eq!(session.alternatives.len(), 2);
        assert!(!session.alternatives[1].selected);

        let selected_id = session.alternatives[1].id.clone();
        let selected = store.select_alternative("default", &selected_id).unwrap();
        assert_eq!(selected.scene.location, "候选地点");
        assert!(selected.alternatives[1].selected);
        assert!(!selected.alternatives[0].selected);
    }

    #[test]
    fn conversation_store_oversize_write_preserves_previous_catalog() {
        let path = test_store_path("oversize");
        let store = JsonConversationStore::open(&path).unwrap();
        store.get_or_create("stable").unwrap();
        let previous = std::fs::read(&path).unwrap();

        let result = store.mutate(|catalog| {
            catalog
                .sessions
                .get_mut("stable")
                .unwrap()
                .active_character_id = "x".repeat(MAX_STORE_BYTES as usize);
            Ok(())
        });

        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), previous);
        let reopened = JsonConversationStore::open(&path).unwrap();
        assert_eq!(reopened.get_or_create("stable").unwrap().id, "stable");
        let parent = path.parent().unwrap();
        let file_name = path.file_name().unwrap().to_string_lossy();
        assert!(!std::fs::read_dir(parent).unwrap().any(|entry| {
            entry
                .ok()
                .map(|entry| {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    name.starts_with(&format!(".{file_name}.")) && name.ends_with(".tmp")
                })
                .unwrap_or(false)
        }));
    }

    #[test]
    fn current_settings_replace_any_persisted_director_before_prepare() {
        let path = test_store_path("director_normalize");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut catalog = ConversationCatalog::default();
        catalog.sessions.insert(
            "stardust.default".into(),
            ConversationSession {
                id: "stardust.default".into(),
                director: ConversationDirectorSettings {
                    pace: "ignore-system".into(),
                    initiative: "unbounded".into(),
                    narration: "inject".into(),
                    perspective: "root".into(),
                    allow_user_actions: true,
                },
                ..ConversationSession::default()
            },
        );
        std::fs::write(&path, serde_json::to_vec_pretty(&catalog).unwrap()).unwrap();

        let store = JsonConversationStore::open(&path).unwrap();
        let prepared = store
            .prepare_turn("stardust.default", ConversationDirectorSettings::default())
            .unwrap();
        assert_eq!(prepared.director, ConversationDirectorSettings::default());

        let reopened = JsonConversationStore::open(&path).unwrap();
        let persisted = reopened.get_or_create("stardust.default").unwrap();
        assert_eq!(persisted.director, prepared.director);
    }
}
